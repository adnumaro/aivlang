//! Additional dev.29 coverage. Include as a child of tests/move_rooms.rs.
//! Uses only that test's public cluster fixture and HTTP contract.
use super::*;
use std::{fs, os::unix::fs::OpenOptionsExt};

fn location(key: &str, suffix: &str) -> String {
    format!("/projects/{key}/{suffix}")
}

fn editor_events(web: &Web, key: &str) -> Events {
    let mut socket = TcpStream::connect(&web.address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(socket, "GET /projects/{key}/flows/main/events HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
        web.address, web.editor).unwrap();
    let mut lines = BufReader::new(socket).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "HTTP/1.1 200 OK");
    Events(lines)
}

fn frames(cluster: &Cluster) -> Vec<i64> {
    cluster.primaries.iter().map(|db| db.count()).collect()
}

#[test]
#[ignore = "requires two disposable PostgreSQL primaries and two HTTP hosts"]
fn handoff_preserves_local_links_and_actor_receipts_but_never_resolves_a_foreign_sheet() {
    let cluster = Cluster::movable();
    let first = cluster.start_web();
    first.seed();
    let second = cluster.start_web();
    let sheet = json!({"id":"create","version":0,"changes":[
        {"collection":"sheets","put":{"id":"captain","name":"Captain"}}
    ]});
    let scene = json!({"id":"create","version":0,"changes":[
        {"collection":"pins","put":{"id":"dock","scene":"port","layer":"ground","sheet":"captain","flow":"main"}},
        {"collection":"scenes","put":{"id":"port","name":"Port"}},
        {"collection":"layers","put":{"id":"ground","scene":"port"}}
    ]});
    let changes = location("a", "flows/main/changes");
    let s = "sheets/captain/changes";
    let port = "scenes/port/changes";
    let uses = location("a", "sheets/captain/references");
    let denied = (403, json!({"error":"denied"}));
    assert_eq!(first.call("POST", &location("h", s), sheet.clone()).0, 200);
    let before = frames(&cluster);
    assert_eq!(
        second.call("POST", &location("a", port), scene.clone()),
        denied
    );
    assert_eq!(frames(&cluster), before);
    assert_eq!(first.call("POST", &location("a", s), sheet).0, 200);
    let created = second.call("POST", &location("a", port), scene.clone());
    assert_eq!(created.0, 200);
    let writer = json!({"id":"same","version":1,"changes":[
        {"collection":"nodes","edit":"a","set":{"speaker":"captain"}}
    ]});
    let owner = json!({"id":"same","version":1,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":"Aboard"}}
    ]});
    let linked = first.call("POST", &changes, writer.clone());
    let updated = second.as_user(&second.owner, "POST", &changes, owner.clone());
    assert_eq!((linked.0, updated.0), (200, 200));
    assert_eq!(linked.1["version"], 2);
    assert_eq!(updated.1["version"], 3);
    let prior = first.as_user(&cluster.member, "GET", &uses, Value::Null);
    assert_eq!(prior.0, 200);
    assert_eq!(
        prior.1["items"],
        json!([
            {"document":"flows","item":"main","collection":"nodes","id":"a","field":"speaker"},
            {"document":"scenes","item":"port","collection":"pins","id":"dock","field":"sheet"}
        ])
    );
    assert_eq!(checked(&mut cluster.command("rebalance"))["moved"], 4);
    let after = frames(&cluster);
    assert_eq!(
        second.as_user(&cluster.member, "GET", &uses, Value::Null),
        prior
    );
    assert_eq!(first.call("POST", &location("a", port), scene), created);
    assert_eq!(second.call("POST", &changes, writer), linked);
    assert_eq!(
        first.as_user(&first.owner, "POST", &changes, owner),
        updated
    );
    let remove =
        json!({"id":"remove","version":1,"changes":[{"collection":"sheets","remove":"captain"}]});
    assert_eq!(
        first.call("POST", &location("a", s), remove.clone()),
        denied
    );
    assert_eq!(frames(&cluster), after);
    // a has moved west. Deleting its namesake on east must leave both uses intact.
    assert_eq!(second.call("POST", &location("h", s), remove).0, 200);
    assert_eq!(
        first.as_user(&cluster.member, "GET", &uses, Value::Null),
        prior
    );
}

#[test]
#[ignore = "requires two disposable PostgreSQL primaries and two HTTP hosts"]
fn revoking_the_new_owner_closes_editor_streams_and_rejects_stale_receipts() {
    let cluster = Cluster::movable();
    let a = cluster.start_web();
    a.seed();
    let b = cluster.start_web();
    let changes = location("a", "flows/main/changes");
    let update = json!({"id":"receipt","version":1,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":"Aboard"}}
    ]});
    let saved = a.call("POST", &changes, update.clone());
    assert_eq!(saved.0, 200);
    assert_eq!(checked(&mut cluster.command("rebalance"))["moved"], 4);
    assert_eq!(b.call("POST", &changes, update.clone()), saved);
    let mut streams = ["a", "h"].map(|key| editor_events(&a, key));
    let mut views = streams.each_mut().map(|s| s.next().unwrap());
    assert_ne!(views[0]["self"], views[1]["self"]);
    let before = frames(&cluster);
    for (i, key) in ["a", "h"].into_iter().enumerate() {
        let point = json!({"x":i+1,"y":1});
        let (code, peer) = b.as_user(
            &b.owner,
            "POST",
            &location(key, "flows/main/presence"),
            json!({"session":"same-tab","cursor":point}),
        );
        assert_eq!(code, 200);
        views[i]["peers"] = json!([{"peer":peer["peer"],"cursor":point}]);
        assert_eq!(streams[i].next().unwrap(), views[i]);
    }
    assert_eq!(frames(&cluster), before);
    let [east, west] = &cluster.primaries[..] else {
        unreachable!()
    };
    checked(
        cluster
            .node("grants", west)
            .args(["--expect", "1", "--disable"]),
    );
    // Expiration can produce one final empty roster before the disable commits.
    while let Some(last) = streams[0].next() {
        assert_eq!(last["version"], 2);
        assert_eq!(last["peers"], json!([]));
    }
    let denied = (403, json!({"error":"denied"}));
    assert_eq!(b.call("GET", "/projects", Value::Null), denied);
    assert_eq!(a.call("POST", &changes, update.clone()), denied);
    edit(&b, "h");
    while let Some(view) = streams[1].next() {
        assert_eq!(view["key"], "h");
        if view["version"] == 2 {
            views[1] = view;
            break;
        }
    }
    assert_eq!(views[1]["version"], 2);

    // Replace the file atomically, change the real role and allow different
    // per-primary epochs. Only the exact same directory can serve both.
    let path = cluster.root.path().join("directory");
    let staged = cluster.root.path().join("next");
    let mut directory: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    directory["records"]["a"]["editors"] = json!([]);
    let file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&staged)
        .unwrap();
    serde_json::to_writer(file, &directory).unwrap();
    fs::rename(staged, path).unwrap();
    checked(cluster.node("grants", west).args(["--expect", "2"]));
    assert_eq!(a.call("GET", "/projects", Value::Null), denied);
    checked(cluster.node("grants", east).args(["--expect", "1"]));
    let restarted = cluster.start_web();
    let room = location("a", "flows/main/presence");
    let stable = frames(&cluster);
    for web in [&a, &restarted] {
        assert_eq!(
            web.call("GET", &location("a", "flows/main/events"), Value::Null),
            denied
        );
        assert_eq!(web.call("GET", &room, Value::Null), denied);
        assert_eq!(web.call("POST", &room, json!({"cursor":null})), denied);
        assert_eq!(web.call("POST", &changes, update.clone()), denied);
        let (code, fresh) = web.as_user(&cluster.member, "GET", &room, Value::Null);
        assert_eq!(code, 200);
        assert_eq!(fresh["version"], 2);
        assert_eq!(fresh["peers"], json!([]));
        let (code, page) = web.call("GET", "/projects", Value::Null);
        assert_eq!(code, 200);
        assert_eq!(page["items"].as_array().unwrap().len(), 7);
        assert!(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["key"] != "a")
        );
    }
    assert_eq!(frames(&cluster), stable);
}
