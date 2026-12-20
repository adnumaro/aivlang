#![cfg(feature = "server")]
//! Room identities and subscriptions across an online ownership change.
#![cfg(unix)]
#[path = "shards/continuity.rs"]
mod continuity;
#[path = "shards/support.rs"]
mod support;

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Lines, Write},
    net::TcpStream,
    time::{Duration, Instant},
};
use support::{Cluster, Web, checked};

struct Events(Lines<BufReader<TcpStream>>);

impl Events {
    fn open(web: &Web, key: &str) -> Self {
        Self::open_as(web, key, &web.owner)
    }

    fn open_as(web: &Web, key: &str, token: &str) -> Self {
        let mut socket = TcpStream::connect(&web.address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            socket,
            "GET /projects/{key}/flows/main/events HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
            web.address, token
        )
        .unwrap();
        let mut lines = BufReader::new(socket).lines();
        assert_eq!(lines.next().unwrap().unwrap(), "HTTP/1.1 200 OK");
        Self(lines)
    }

    fn next(&mut self) -> Option<Value> {
        self.next_before(Instant::now() + Duration::from_secs(5))
    }

    fn next_before(&mut self, deadline: Instant) -> Option<Value> {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for a room event"
        );
        for line in self.0.by_ref() {
            assert!(Instant::now() < deadline, "only keepalives received");
            if let Some(data) = line.unwrap().strip_prefix("data: ") {
                return Some(serde_json::from_str(data).unwrap());
            }
        }
        None
    }
}

fn cursor(web: &Web, x: i32) -> Value {
    let point = json!({"x":x, "y":1});
    let (status, reply) = web.call(
        "POST",
        "/projects/a/flows/main/presence",
        json!({"cursor":point}),
    );
    assert_eq!(status, 200);
    json!({"peer":reply["peer"], "cursor":point})
}

fn edit(web: &Web, key: &str) {
    let (status, reply) = web.call(
        "POST",
        &format!("/projects/{key}/flows/main/changes"),
        json!({"id":"edit","version":1,"changes":[
            {"collection":"nodes","edit":"a","set":{"text":"After the move"}}
        ]}),
    );
    assert_eq!(status, 200);
    assert_eq!(reply["version"], 2);
}

#[test]
#[ignore = "requires two disposable PostgreSQL primaries and two HTTP hosts"]
fn handoff_closes_only_moved_rooms_and_reconnects_without_old_cursors() {
    let cluster = Cluster::movable();
    let writer = cluster.start_web();
    writer.seed();
    let reader = cluster.start_web();
    let mut old = Events::open(&reader, "a");
    let mut steady = Events::open(&reader, "h");
    let mut before = old.next().unwrap();
    let mut retained = steady.next().unwrap();
    let prior = cursor(&writer, 1);
    before["peers"] = json!([prior]);
    assert_eq!(old.next().unwrap(), before);

    let report = checked(&mut cluster.command("rebalance"));
    assert_eq!(report["moved"], 4);
    assert_eq!(old.next(), None);
    edit(&writer, "h");
    retained["version"] = json!(2);
    assert_eq!(steady.next().unwrap(), retained);

    let mut current = Events::open(&reader, "a");
    let mut after = current.next().unwrap();
    assert_eq!(after["version"], 1);
    assert_eq!(after["peers"], json!([]));
    assert_ne!(before["self"], after["self"]);

    // The former owner loses its grant binding. Refresh and presence must
    // still authenticate on the active owner before publishing an update.
    let east = &cluster.primaries[0];
    checked(
        cluster
            .node("grants", east)
            .args(["--expect", "1", "--disable"]),
    );
    assert_eq!(steady.next(), None);
    let peer = cursor(&writer, 2);
    assert_ne!(prior["peer"], peer["peer"]);
    after["peers"] = json!([peer]);
    assert_eq!(current.next().unwrap(), after);
    edit(&writer, "a");
    after["version"] = json!(2);
    assert_eq!(current.next().unwrap(), after);
}
