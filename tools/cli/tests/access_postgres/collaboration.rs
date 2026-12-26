//! Two independent hosts share a PostgreSQL ledger and transient room updates.
use super::*;

const ROOM: &str = "/projects/a/flows/main/presence";
const EVENTS: &str = "/projects/a/flows/main/events";

fn establish(f: &Fixture, url: &str, key: &str) {
    let path = format!("/projects/{key}");
    let start = json!({"id":"start","version":0,"value":seed()});
    request(url, &f.owner, "PUT", &path, &start.to_string(), 200);
    let write = format!("{path}/changes");
    let result = request(url, &f.owner, "POST", &write, &graph().to_string(), 200);
    assert_eq!(result["version"], 2);
}

fn edit(id: &str, version: i64, node: &str, fields: Value) -> Value {
    json!({"id":id,"version":version,"changes":[
        {"collection":"nodes","edit":node,"set":fields}
    ]})
}

fn conflict(url: &str, token: &str, body: &Value, current: i64) {
    assert_eq!(
        change(url, token, body, 409),
        json!({"error":"conflict","version":current})
    );
}

#[test]
fn concurrent_edits_merge_separate_fields_and_preserve_the_rebased_receipt() {
    let f = Fixture::new();
    let (project, mut grants) = narrative(&f);
    let left = f.start(&project);
    let right = f.start(&project);
    let (a, b) = (&left.address, &right.address);
    establish(&f, a, "a");
    let text = edit("say", 2, "a", json!({"text":"Good morning"}));
    let speaker = edit("narrate", 2, "a", json!({"speaker":null}));
    let (first, rebased) = compete(&f, a, b, &text, &speaker, 200);
    assert_eq!(
        first,
        json!({"key":"a","id":"say","version":3,"commit":true})
    );
    assert_eq!(
        rebased,
        json!({"key":"a","id":"narrate","version":4,"commit":true})
    );
    assert_eq!(
        request(b, &f.member, "GET", "/projects/a/nodes/a", "", 200),
        json!({"key":"a","version":4,"value":{"id":"a","flow":"main","speaker":null,"text":"Good morning"}})
    );

    // A conflict on the last operation must not commit the first one.
    let win = edit("rename", 4, "a", json!({"text":"Afternoon"}));
    let lose = json!({"id":"draft","version":4,"changes":[
        {"collection":"nodes","edit":"c","set":{"text":"Wait"}},
        {"collection":"nodes","edit":"a","set":{"text":"Evening"}}
    ]});
    let (winner, failed) = compete(&f, a, b, &win, &lose, 409);
    assert_eq!(winner["version"], 5);
    assert_eq!(failed, json!({"error":"conflict","version":5}));
    let read = |path| request(b, &f.member, "GET", path, "", 200);
    assert_eq!(read("/projects/a/nodes/a")["value"]["text"], "Afternoon");
    assert_eq!(read("/projects/a/nodes/c")["value"]["text"], "Departure");

    // The value has returned to its original spelling. Comparing only the
    // endpoints would incorrectly accept this stale edit (ABA).
    let restore = edit("restore", 5, "a", json!({"text":"Good morning"}));
    assert_eq!(change(a, &f.editor, &restore, 200)["version"], 6);
    conflict(b, &f.owner, &lose, 6);
    let opening = edit("opening", 6, "a", json!({"text":"Hello"}));
    let closing = edit("closing", 6, "c", json!({"text":"Goodbye"}));
    let (_, last) = compete(&f, a, b, &opening, &closing, 200);
    assert_eq!(last["version"], 8);
    assert_eq!(read("/projects/a/nodes/a")["value"]["text"], "Hello");
    assert_eq!(read("/projects/a/nodes/c")["value"]["text"], "Goodbye");
    drop((left, right));

    let host = f.start(&project);
    let url = &host.address;
    assert_eq!(change(url, &f.owner, &speaker, 200), rebased);
    assert_eq!(change(url, &f.editor, &text, 200), first);
    let modified = edit("narrate", 2, "a", json!({"speaker":"captain"}));
    change(url, &f.owner, &modified, 403);
    let mut new_base = speaker.clone();
    new_base["version"] = json!(3);
    change(url, &f.owner, &new_base, 403);
    grants["records"]["a"]["owner"] = json!("bob");
    grants["records"]["a"]["editors"] = json!([]);
    f.replace_directory(&grants);
    f.activate(&project, 1);
    change(url, &f.owner, &speaker, 403);
    assert_eq!(
        output(f.cli(&project, "audit").args(["--deep", "--json"]), true)["history_rows"],
        8
    );
}

#[test]
fn edits_require_authority_valid_fields_and_at_most_sixteen_intervening_versions() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    let host = f.start(&project);
    let url = &host.address;
    establish(&f, url, "a");
    for fields in [
        json!({}),
        json!({"id":"a"}),
        json!({"title":"Other"}),
        json!({"text":17}),
        json!({"text":null}),
        json!({"text":""}),
        json!({"speaker":"unknown"}),
        json!({"flow":"side"}),
    ] {
        change(url, &f.editor, &edit("bad", 2, "a", fields), 403);
    }
    let private = json!({"id":"memo","version":2,"changes":[
        {"collection":"notes","edit":"memo","set":{"text":"Private"}}
    ]});
    change(url, &f.editor, &private, 403);
    let missing = edit("absent", 2, "missing", json!({"text":"No such node"}));
    change(url, &f.member, &missing, 403);
    conflict(url, &f.editor, &missing, 2);
    conflict(
        url,
        &f.editor,
        &edit("future", 3, "a", json!({"text":"Later"})),
        2,
    );

    for version in 2..18 {
        let next = edit(
            &format!("step-{version}"),
            version,
            "b",
            json!({"text":format!("Page {version}")}),
        );
        assert_eq!(change(url, &f.editor, &next, 200)["version"], version + 1);
    }
    let mixed = json!({"id":"mixed","version":2,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":"Stale"}},
        {"collection":"scenes","put":{"id":"coast","name":"Coast"}}
    ]});
    change(url, &f.editor, &mixed, 403);
    let allowed = json!({"id":"boundary","version":2,"changes":[
        {"collection":"nodes","edit":"a","set":{"speaker":null}},
        {"collection":"sheets","edit":"captain","set":{"name":"Captain Smith"}}
    ]});
    let saved = change(url, &f.editor, &allowed, 200);
    assert_eq!(saved["version"], 19);
    let stale = edit("old", 2, "a", json!({"text":"Until later"}));
    conflict(url, &f.editor, &stale, 19);
    assert_eq!(change(url, &f.editor, &allowed, 200), saved);
    assert_eq!(
        request(url, &f.member, "GET", "/projects/a/sheets/captain", "", 200)["value"]["name"],
        "Captain Smith"
    );
    request(url, &f.member, "GET", "/projects/a/scenes/coast", "", 404);

    // Reusing a local ID does not give a new node its predecessor's edits.
    let remove =
        json!({"id":"remove","version":19,"changes":[{"collection":"nodes","remove":"d"}]});
    let restore = json!({"id":"restore","version":20,"changes":[graph()["changes"][2]]});
    assert_eq!(change(url, &f.editor, &remove, 200)["version"], 20);
    assert_eq!(change(url, &f.editor, &restore, 200)["version"], 21);
    let previous = edit("previous", 19, "d", json!({"text":"Wrong node"}));
    conflict(url, &f.editor, &previous, 21);
    assert_eq!(
        request(url, &f.member, "GET", "/projects/a/nodes/d", "", 200)["value"]["text"],
        "Wait"
    );
}

fn presence(url: &str, token: &str, path: &str) -> Value {
    request(url, token, "GET", path, "", 200)
}

fn identity(url: &str, token: &str, path: &str) -> String {
    let reply = presence(url, token, path);
    let id = reply["self"].as_str().unwrap();
    assert_eq!(id.len(), 64);
    assert!(
        id.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert!(id != token && id != digest(token));
    id.to_owned()
}

fn announce(url: &str, token: &str, peer: &str, body: Value) {
    assert_eq!(
        request(url, token, "POST", ROOM, &body.to_string(), 200),
        json!({"key":"a","version":2,"peer":peer})
    );
}

fn wait_for_peers(url: &str, token: &str, viewer: &str, peers: Value) {
    let expected = json!({"key":"a","version":2,"self":viewer,"peers":peers});
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let reply = presence(url, token, ROOM);
        if reply == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "Room updates did not converge: {reply}"
        );
        thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn presence_is_transient_room_scoped_and_tracks_sessions_across_hosts() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    let left = f.start(&project);
    let right = f.start(&project);
    let (a, b) = (&left.address, &right.address);
    establish(&f, a, "a");
    establish(&f, a, "b");
    let owner = identity(a, &f.owner, ROOM);
    let member = identity(b, &f.member, ROOM);
    let editor = identity(a, &f.editor, ROOM);
    assert!(owner != editor && member != editor && owner != member);
    assert_eq!(
        presence(a, &f.owner, ROOM),
        json!({"key":"a","version":2,"self":owner,"peers":[]})
    );

    for (token, path) in [
        ("", ROOM),
        (f.editor.as_str(), "/projects/b/flows/main/presence"),
        (f.owner.as_str(), "/projects/a/flows/missing/presence"),
    ] {
        request(a, token, "GET", path, "", 403);
        request(a, token, "POST", path, r#"{"cursor":null}"#, 403);
    }
    for path in ["/projects/a/nodes/a/presence", "/projects/a/nodes/a/events"] {
        request(a, &f.owner, "GET", path, "", 404);
    }
    for body in [
        json!({}),
        json!({"cursor":false}),
        json!({"cursor":{"x":1}}),
        json!({"cursor":{"x":"0","y":0}}),
        json!({"cursor":{"x":1.5,"y":0}}),
        json!({"cursor":{"x":1_000_001,"y":0}}),
        json!({"cursor":{"x":0,"y":-1_000_001}}),
        json!({"cursor":{"x":1,"y":1,"peer":editor}}),
        json!({"cursor":null,"peer":editor}),
        json!({"cursor":null,"session":".."}),
        json!({"leave":false}),
        json!({"cursor":null,"leave":true}),
    ] {
        request(a, &f.member, "POST", ROOM, &body.to_string(), 400);
    }
    // Unknown departures must not use up the four active tab slots.
    for i in 0..4 {
        announce(
            b,
            &f.member,
            &member,
            json!({"leave":true,"session":format!("absent-{i}")}),
        );
    }
    let position = json!({"x":-1_000_000,"y":1_000_000});
    let reader = json!({"peer":member,"cursor":position});
    announce(
        b,
        &f.member,
        &member,
        json!({"cursor":position,"session":"one"}),
    );
    wait_for_peers(a, &f.owner, &owner, json!([reader]));
    for path in [
        "/projects/a/flows/side/presence",
        "/projects/a/scenes/port/presence",
        "/projects/b/flows/main/presence",
    ] {
        assert_ne!(identity(a, &f.owner, path), owner);
        assert_eq!(presence(a, &f.owner, path)["peers"], json!([]));
    }

    // A second tab shares the room identity. Leaving that tab restores the
    // prior cursor, even when the first tab is connected to another host.
    let second = json!({"x":13,"y":-8});
    announce(
        a,
        &f.member,
        &member,
        json!({"cursor":second,"session":"two"}),
    );
    wait_for_peers(
        b,
        &f.owner,
        &owner,
        json!([{"peer":member,"cursor":second}]),
    );
    announce(a, &f.member, &member, json!({"leave":true,"session":"two"}));
    wait_for_peers(b, &f.owner, &owner, json!([reader]));

    let other = json!({"peer":editor,"cursor":null});
    let mut peers = [reader, other.clone()];
    peers.sort_by(|x, y| x["peer"].as_str().cmp(&y["peer"].as_str()));
    announce(a, &f.editor, &editor, json!({"cursor":null}));
    wait_for_peers(b, &f.member, &member, json!(peers));
    announce(b, &f.member, &member, json!({"leave":true,"session":"one"}));
    wait_for_peers(a, &f.owner, &owner, json!([other]));

    // GET does not renew the 15 second lease. Observe expiry remotely.
    let start = Instant::now();
    announce(a, &f.editor, &editor, json!({"cursor":position}));
    wait_for_peers(
        b,
        &f.editor,
        &editor,
        json!([{"peer":editor,"cursor":position}]),
    );
    while presence(b, &f.editor, ROOM)["peers"] != json!([]) {
        assert!(
            start.elapsed() < Duration::from_secs(21),
            "Room presence did not expire"
        );
        thread::sleep(Duration::from_millis(250));
    }
    assert!(start.elapsed() >= Duration::from_secs(14));
    assert_eq!(presence(b, &f.owner, ROOM)["version"], 2);
    assert_eq!(
        output(f.cli(&project, "audit").args(["--deep", "--json"]), true)["history_rows"],
        4
    );
}

// Keep the stream open while sending writes through the other host. Read
// event boundaries, including comments and repeated heartbeats, under one
// deadline so even a stream of unrelated events cannot stall the test.
pub(super) struct Events {
    reader: BufReader<TcpStream>,
    last: Option<Value>,
}

impl Events {
    pub(super) fn open(url: &str, token: &str) -> Self {
        let mut socket =
            TcpStream::connect_timeout(&url.parse().unwrap(), Duration::from_secs(3)).unwrap();
        write!(socket, "GET {EVENTS} HTTP/1.1\r\nHost: {url}\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\n\r\n").unwrap();
        let mut stream = Self {
            reader: BufReader::new(socket),
            last: None,
        };
        let deadline = Instant::now() + Duration::from_secs(6);
        assert!(stream.line(deadline).unwrap().starts_with("HTTP/1.1 200 "));
        let mut headers = Vec::new();
        loop {
            let header = stream.line(deadline).unwrap();
            if header.is_empty() {
                break;
            }
            assert!(!header.contains(token));
            headers.push(header.to_ascii_lowercase());
        }
        assert!(
            headers
                .iter()
                .any(|h| h.starts_with("content-type: text/event-stream"))
        );
        assert!(headers.iter().any(|h| h == "cache-control: no-store"));
        stream
    }

    fn line(&mut self, deadline: Instant) -> Option<String> {
        let budget = deadline
            .checked_duration_since(Instant::now())
            .expect("SSE timed out");
        self.reader
            .get_ref()
            .set_read_timeout(Some(budget))
            .unwrap();
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => None,
            Ok(_) => Some(line.trim_end_matches(['\r', '\n']).to_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => None,
            Err(e) => panic!("Failed to read the event stream: {e}"),
        }
    }

    fn snapshot(&mut self, deadline: Instant) -> Option<Value> {
        let mut event = false;
        let mut data = None;
        while let Some(line) = self.line(deadline) {
            if let Some(name) = line.strip_prefix("event:") {
                assert_eq!(name.trim_start(), "snapshot");
                event = true;
            } else if let Some(body) = line.strip_prefix("data:") {
                assert!(data.is_none());
                data = Some(serde_json::from_str(body).unwrap());
            } else if line.is_empty() {
                if event || data.is_some() {
                    assert!(event && data.is_some());
                    return data;
                }
            } else {
                assert!(
                    line.starts_with(':') || line.starts_with("retry:") || line.starts_with("id:")
                );
            }
        }
        assert!(!event && data.is_none());
        None
    }

    pub(super) fn expect(&mut self, target: &Value) {
        self.expect_before(target, Instant::now() + Duration::from_secs(6));
    }

    fn expect_before(&mut self, target: &Value, deadline: Instant) {
        loop {
            let next = self.snapshot(deadline).expect("SSE closed early");
            if self.last.as_ref() != Some(&next) {
                assert_eq!(&next, target);
                self.last = Some(next);
                return;
            }
        }
    }

    pub(super) fn expect_closed(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(6);
        while let Some(pending) = self.snapshot(deadline) {
            assert_eq!(
                Some(&pending),
                self.last.as_ref(),
                "New data after invalidation"
            );
        }
    }
}

#[test]
fn events_stream_presence_and_commits_reconnect_at_current_version_and_close_on_revocation() {
    let f = Fixture::new();
    let (project, mut grants) = narrative(&f);
    let listener = f.start(&project);
    let writer = f.start(&project);
    let (a, b) = (&listener.address, &writer.address);
    establish(&f, b, "a");
    request(a, "", "GET", EVENTS, "", 403);
    request(
        a,
        &f.member,
        "GET",
        "/projects/a/flows/missing/events",
        "",
        403,
    );
    let mut snapshot = presence(a, &f.member, ROOM);
    let mut stream = Events::open(a, &f.member);
    stream.expect(&snapshot);

    let editor = identity(b, &f.editor, ROOM);
    let cursor = json!({"x":7,"y":12});
    announce(b, &f.editor, &editor, json!({"cursor":cursor}));
    snapshot["peers"] = json!([{"peer":editor,"cursor":cursor}]);
    stream.expect(&snapshot);
    let update = edit("say", 2, "c", json!({"text":"Welcome aboard"}));
    assert_eq!(change(b, &f.editor, &update, 200)["version"], 3);
    snapshot["version"] = json!(3);
    stream.expect(&snapshot);
    drop(stream);

    let next = edit("away", 3, "a", json!({"text":"Let's go"}));
    assert_eq!(change(b, &f.owner, &next, 200)["version"], 4);
    let mut stream = Events::open(a, &f.member);
    snapshot["version"] = json!(4);
    stream.expect(&snapshot);

    grants["records"]["a"]["members"] = json!([]);
    f.replace_directory(&grants);
    f.activate(&project, 1);
    let hidden = edit("after", 4, "a", json!({"text":"After revocation"}));
    assert_eq!(change(b, &f.owner, &hidden, 200)["version"], 5);
    stream.expect_closed();
    request(a, &f.member, "GET", EVENTS, "", 403);
    request(a, &f.member, "GET", ROOM, "", 403);
    request(b, &f.member, "POST", ROOM, r#"{"cursor":null}"#, 403);
}

/// One person with a loop could take the streams of everybody.
#[test]
fn a_ninth_stream_of_a_token_ends_its_first_one() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    let host = f.start(&project);
    let url = &host.address;
    establish(&f, url, "a");
    let open = |token: &str| {
        let snapshot = presence(url, token, ROOM);
        let mut stream = Events::open(url, token);
        stream.expect(&snapshot);
        (stream, snapshot)
    };
    let mut other = open(&f.editor);
    let mut own: Vec<_> = (0..9).map(|_| open(&f.member)).collect();
    own.remove(0).0.expect_closed();
    let update = edit("say", 2, "c", json!({"text":"Welcome aboard"}));
    assert_eq!(change(url, &f.editor, &update, 200)["version"], 3);
    for (stream, snapshot) in own.iter_mut().chain([&mut other]) {
        snapshot["version"] = json!(3);
        stream.expect(snapshot);
    }
}

#[test]
fn recreating_a_room_clears_its_roster_and_closes_the_previous_stream() {
    recreate_room(false)
}

#[test]
fn a_listener_missing_the_deletion_never_shows_old_cursors_on_a_reused_room() {
    recreate_room(true)
}

fn recreate_room(miss_reset: bool) {
    let mut f = Fixture::new();
    let (project, _) = narrative(&f);
    let listener = f.start(&project);
    let listener_pid = miss_reset.then(|| {
        f.admin
            .query_one(
                "SELECT pid FROM pg_stat_activity WHERE usename=$1 AND query ILIKE 'LISTEN %'",
                &[&f.login],
            )
            .unwrap()
            .get::<_, i32>(0)
    });
    let writer = f.start(&project);
    let (a, b) = (&listener.address, &writer.address);
    let create = json!({"id":"start","version":0,"value":seed()});
    request(b, &f.owner, "PUT", ROOT, &create.to_string(), 200);
    let flow = json!({"collection":"flows","put":{"id":"main","name":"Crossing"}});
    let add = json!({"id":"add","version":1,"changes":[flow]});
    change(b, &f.editor, &add, 200);
    let member = identity(a, &f.member, ROOM);
    let editor = identity(b, &f.editor, ROOM);
    announce(b, &f.editor, &editor, json!({"cursor":null}));
    wait_for_peers(
        a,
        &f.member,
        &member,
        json!([{"peer":editor,"cursor":null}]),
    );
    let mut old = Events::open(a, &f.member);
    old.expect(&presence(a, &f.member, ROOM));

    // Disconnect only the first host's LISTEN session. Keep both database
    // pools and the second listener alive while the first cannot reconnect.
    if let Some(pid) = listener_pid {
        f.admin
            .batch_execute(&format!("ALTER ROLE {} NOLOGIN", f.login))
            .unwrap();
        assert!(
            f.admin
                .query_one("SELECT pg_terminate_backend($1, 5000)", &[&pid])
                .unwrap()
                .get::<_, bool>(0)
        );
    }

    // Recreate the exact same item immediately. A periodic existence check
    // alone could miss the intervening deletion and leak a new snapshot.
    let remove =
        json!({"id":"remove","version":2,"changes":[{"collection":"flows","remove":"main"}]});
    let restore = json!({"id":"restore","version":3,"changes":[flow]});
    assert_eq!(change(b, &f.editor, &remove, 200)["version"], 3);
    assert_eq!(change(b, &f.editor, &restore, 200)["version"], 4);
    if miss_reset {
        f.admin
            .batch_execute(&format!("ALTER ROLE {} LOGIN", f.login))
            .unwrap();
    }
    old.expect_closed();
    let current = presence(a, &f.member, ROOM);
    assert_eq!(current["version"], 4);
    assert_eq!(current["peers"], json!([]));
    assert_eq!(presence(b, &f.editor, ROOM)["peers"], json!([]));
    let mut fresh = Events::open(a, &f.member);
    fresh.expect(&current);
    if miss_reset {
        // LISTEN reconnects independently of the read pool. Keep sending
        // a heartbeat until one reaches the subscriber on the first host.
        let mut joined = current;
        joined["peers"] = json!([{"peer":editor,"cursor":{"x":8,"y":3}}]);
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            request(
                b,
                &f.editor,
                "POST",
                ROOM,
                r#"{"cursor":{"x":8,"y":3}}"#,
                200,
            );
            thread::sleep(Duration::from_millis(150));
            let roster = presence(a, &f.member, ROOM);
            if roster == joined {
                break;
            }
            assert_eq!(roster["peers"], json!([]));
            assert!(Instant::now() < deadline, "listener did not reconnect");
        }
        fresh.expect(&joined);
    }
}

#[test]
fn one_room_refresh_serves_twenty_four_readers_of_a_large_project() {
    let f = Fixture::new();
    let (project, mut grants) = narrative(&f);
    let readers = (0..24).map(|_| secret()).collect::<Vec<_>>();
    for (i, token) in readers.iter().enumerate() {
        let subject = json!(format!("reader-{i}"));
        grants["tokens"][digest(token)] = subject.clone();
        grants["records"]["a"]["members"]
            .as_array_mut()
            .unwrap()
            .push(subject);
    }
    f.replace_directory(&grants);
    f.activate(&project, 1);
    let writer = f.start(&project);
    let b = &writer.address;
    let mut start = json!({"id":"start","version":0,"value":seed()});
    start["value"]["notes"][0]["text"] = json!(format!(
        "{PRIVATE}{}",
        "p".repeat(400 * 1024 - PRIVATE.len())
    ));
    request(b, &f.owner, "PUT", ROOT, &start.to_string(), 200);
    change(b, &f.editor, &graph(), 200);
    let editor = identity(b, &f.editor, ROOM);

    let mut listener = f.start_with_trace(&project, true);
    let a = &listener.address;
    let mut stderr = listener.child.stderr.take().unwrap();
    let (send, trace) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).unwrap();
        let _ = send.send(bytes);
    });
    let mut streams = Vec::new();
    let mut identities = std::collections::HashSet::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    for reader in &readers {
        let viewer = identity(a, reader, ROOM);
        assert!(identities.insert(viewer.clone()));
        let initial = json!({"key":"a","version":2,"self":viewer,"peers":[]});
        let mut stream = Events::open(a, reader);
        stream.expect_before(&initial, deadline);
        streams.push((stream, initial));
    }

    // Ordinary item reads bracket the measured trace interval. They also
    // require a free HTTP acceptor while all 24 streams are connected.
    let marker = || request(a, &f.member, "GET", "/projects/a/nodes/a", "", 200);
    assert_eq!(marker()["version"], 2);
    let mut deliver = |start: Instant, label: &str, version: u8, cursor: &Value| {
        let deadline = start + Duration::from_secs(12);
        for (stream, expected) in &mut streams {
            expected["version"] = json!(version);
            expected["peers"] = json!([{"peer":editor,"cursor":cursor}]);
            stream.expect_before(expected, deadline);
        }
        eprintln!(
            "24 SSE readers, 400 KiB private note, {label} reached the last reader in {} ms",
            start.elapsed().as_millis()
        );
    };
    let mut cursor = Value::Null;
    for step in 1..=3 {
        cursor = json!({"x":step,"y":-step});
        let start = Instant::now();
        announce(b, &f.editor, &editor, json!({"cursor":cursor}));
        deliver(start, &format!("cursor {step}"), 2, &cursor);
    }
    let body = edit("say", 2, "a", json!({"text":"All aboard"}));
    let start = Instant::now();
    assert_eq!(change(b, &f.editor, &body, 200)["version"], 3);
    deliver(start, "edit", 3, &cursor);
    assert_eq!(marker()["value"]["text"], "All aboard");
    drop(streams);
    drop(listener);

    let bytes = trace.recv_timeout(Duration::from_secs(6)).unwrap();
    f.assert_redacted(&bytes, "All aboard", "Captain");
    let log = std::str::from_utf8(&bytes).unwrap();
    assert!(readers.iter().all(|token| !log.contains(token)));
    let mut markers = 0;
    let mut refreshes = 0;
    for line in log.lines() {
        let event: Value = serde_json::from_str(line).unwrap();
        if event["event"] == "http" && event["route"] == "item" {
            markers += 1;
        } else if markers == 1 && event["event"] == "transaction" && event["outcome"] == "refresh" {
            refreshes += 1;
        }
    }
    assert_eq!(markers, 2);
    eprintln!(
        "24 SSE readers, three cursor updates and one edit used {refreshes} room refresh transactions"
    );
    assert!((1..20).contains(&refreshes));
}
