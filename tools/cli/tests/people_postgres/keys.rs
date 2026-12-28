//! Another key for a namespace with its people in the database: what is sealed again
//! after a leak, and what a service, a client and an old copy of a row get after it.
use super::rows::waiting;
use super::service::{App, creation, done, hex, token};
use crate::projects;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

/// Give the project another root key and every row other keys. The command still has to run.
pub(super) fn renew(app: &mut App) -> (Command, String) {
    let (mut command, key) = another_root(app);
    command.arg("--leaked");
    (command, key)
}

/// Give the project another root key. The command still has to run.
pub(super) fn another_root(app: &mut App) -> (Command, String) {
    let root = app.project().to_owned();
    let previous = root.join("previous.toml");
    let config = fs::read_to_string(root.join("aiv.toml")).unwrap();
    let old = config.replace("AIV_TASKS_KEY", "AIV_OLD_TASKS_KEY");
    fs::write(&previous, old).unwrap();
    if config.contains("\"v1\"") {
        projects::edit(&root, "aiv.toml", "\"v1\"", "\"v2\"");
    }
    // The other way round it is another key, and twice the first one again.
    let next = app.key.chars().rev().collect();
    let key = std::mem::replace(&mut app.key, next);
    let mut command = app.kit("migrate");
    command
        .arg("--from")
        .arg(previous)
        .env("AIV_OLD_TASKS_KEY", &key);
    (command, key)
}

/// A way to PostgreSQL that stops the first message with `needle`.
pub(super) struct Between {
    pub(super) port: u16,
    pub(super) stopped: Receiver<()>,
    pub(super) go: Sender<bool>,
}

pub(super) fn between(app: &App, needle: &'static str) -> Between {
    let place = app.space.url("serve");
    let place = place.split_once('@').unwrap().1.split_once('/').unwrap().0;
    let place = place.to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop, stopped) = channel();
    let (go, going) = channel::<bool>();
    let going = std::sync::Arc::new(std::sync::Mutex::new(Some(going)));
    thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let mut server = TcpStream::connect(&place).unwrap();
            let (mut back, mut answer) = (server.try_clone().unwrap(), client.try_clone().unwrap());
            thread::spawn(move || {
                let _ = std::io::copy(&mut back, &mut answer);
                let _ = answer.shutdown(Shutdown::Both);
            });
            let (stop, going) = (stop.clone(), going.clone());
            thread::spawn(move || {
                let mut bytes = vec![0; 1 << 16];
                while let Ok(size @ 1..) = client.read(&mut bytes) {
                    let sent = &bytes[..size];
                    let found = sent
                        .windows(needle.len())
                        .any(|part| part == needle.as_bytes());
                    if found && let Some(going) = going.lock().unwrap().take() {
                        stop.send(()).unwrap();
                        if !going.recv().unwrap_or(false) {
                            break;
                        }
                    }
                    if server.write_all(sent).is_err() {
                        break;
                    }
                }
                let _ = server.shutdown(Shutdown::Both);
            });
        }
    });
    Between { port, stopped, go }
}

pub(super) const WAIT: Duration = Duration::from_secs(30);

#[test]
fn another_key_keeps_tokens_roles_records_and_receipts() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    app.add("alice", "second");
    let old = app.serve();
    let (one, two) = (old.create("alice", "one"), old.create("alice", "two"));
    let (path, people) = (format!("/{one}"), format!("/{one}/people"));
    assert_eq!(old.ask("alice", "PUT", &path, &done("end", "one")).0, 200);
    old.share("alice", &one, "bob", "editor");
    old.share("alice", &two, "bob", "member");
    old.share("alice", &two, "bob", "none");
    old.share("alice", &two, "bob", "member");
    // Carol has a role and never had a token.
    old.share("alice", &one, "carol", "member");
    let place = |host: &super::service::Host| host.get("bob", "?limit=1")["next"].clone();
    let (list, all) = (
        place(&old),
        old.get("alice", &format!("{people}?limit=1"))["next"].clone(),
    );
    let seen = old.get("bob", &path);
    // Somebody keeps a copy of the rows, and sets back the count of Alice.
    app.space.run(
        "CREATE SCHEMA kept_$S;
         CREATE TABLE kept_$S.keys AS SELECT * FROM $S.keys;
         CREATE TABLE kept_$S.tokens AS SELECT * FROM $S.tokens;
         CREATE TABLE kept_$S.grants AS SELECT * FROM $S.grants;
         UPDATE $S.people SET owned = 0",
    );
    let (mut migrate, key) = renew(&mut app);
    assert_eq!(app.ok(&mut migrate, None)["rows"], 3);

    // The old service gets nothing, and an old Kit adds nobody.
    old.denied("alice", "GET", "", &Value::Null);
    old.denied("alice", "PUT", &format!("/{two}"), &done("late", "two"));
    old.denied("alice", "POST", "", &creation("late"));
    old.denied(
        "alice",
        "POST",
        &people,
        &json!({"person":"eve","role":"member"}),
    );
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.ledger"), 3);
    let digest = hex(token("eve").as_bytes());
    let add = &mut app.command(&["people", "add", "eve"]);
    let (ok, _, _) = app.told(add.env("AIV_TASKS_KEY", &key), Some(&digest));
    assert!(!ok);
    drop(old);

    // The old key and the table of the keys from before open nothing of today.
    let swap = "WITH k AS (SELECT * FROM kept_$S.keys) UPDATE $S.keys n SET mark = k.mark, sealed = k.sealed FROM k WHERE k.holder = n.holder";
    app.space.run("CREATE TABLE kept_$S.now AS SELECT * FROM $S.keys");
    app.space.run(swap);
    app.refused(app.kit("audit").env("AIV_TASKS_KEY", &key), "P404", "");
    app.space.run(&swap.replace(".keys)", ".now)"));

    // Nobody has to activate the forms again.
    let report = app.ok(
        app.kit("audit").args(["--json", "--deep", "--active"]),
        None,
    );
    assert_eq!(
        (&report["history_rows"], &report["key_id"]),
        (&json!(3), &json!("v2"))
    );
    let host = app.serve();
    assert_eq!(host.keys("alice"), [one.as_str(), &two]);
    assert_eq!(host.keys("second"), host.keys("alice"));
    assert_eq!(host.get("bob", &path), seen);
    let names = |page: Value| {
        let items = page["items"].as_array().unwrap().clone();
        let mut names: Vec<_> = items
            .iter()
            .map(|item| item["person"].to_string())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names(host.get("alice", &people)),
        ["\"alice\"", "\"bob\"", "\"carol\""]
    );
    // A repetition of an old request still has its receipt.
    assert_eq!(host.create("alice", "one"), one);
    let again = host.ask("alice", "PUT", &path, &done("end", "one"));
    assert_eq!((again.0, &again.1["version"]), (200, &json!(2)));
    // The same id with another content is no repetition.
    host.denied("alice", "PUT", &path, &done("end", "other"));
    let mut other = creation("one");
    other["value"]["notes"] = json!("Other");
    host.denied("alice", "POST", "", &other);
    assert_eq!(
        host.ask("alice", "PUT", &format!("/{two}"), &done("end", "two"))
            .0,
        200
    );
    // Everybody has the number that they had, and another key beside it.
    let same = "SELECT NOT EXISTS (SELECT holder FROM $S.keys EXCEPT SELECT holder FROM kept_$S.keys) AND NOT EXISTS (SELECT sealed FROM $S.keys INTERSECT SELECT sealed FROM kept_$S.keys)";
    assert!(app.space.one::<bool>(same));
    // The count is the number of records again, so the limit holds.
    assert_eq!(app.space.one::<i32>("SELECT max(owned) FROM $S.people"), 2);
    for id in ["three", "four", "five"] {
        host.create("alice", id);
    }
    host.denied("alice", "POST", "", &creation("six"));

    // A page that somebody left open has to start again, and is told so.
    let unknown = (400, json!({"error":"position"}));
    let after = |next: &Value| format!("?limit=1&after={}", next.as_str().unwrap());
    assert_eq!(host.ask("bob", "GET", &after(&list), &Value::Null), unknown);
    assert_eq!(
        host.ask(
            "alice",
            "GET",
            &format!("{people}{}", after(&all)),
            &Value::Null
        ),
        unknown
    );
    host.denied(
        "bob",
        "GET",
        &format!("{people}{}", after(&all)),
        &Value::Null,
    );
    assert_eq!(
        host.get("bob", &after(&place(&host)))["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Only somebody who has created records has a row with their number.
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.people"), 1);
    app.add("carol", "carol");
    assert_eq!(host.keys("carol"), [one.as_str()]);
    let remove = &mut app.command(&["people", "remove", "bob"]);
    assert_eq!(app.ok(remove, None)["removed"], 1);
    host.share("alice", &one, "carol", "none");

    // The old copies are of no use: Bob's token and both roles stay away.
    app.space.run(
        "INSERT INTO $S.tokens SELECT * FROM kept_$S.tokens;
         INSERT INTO $S.grants SELECT entity_key, person, kind, parent, role, seq + 1000, sealed FROM kept_$S.grants;
         DROP SCHEMA kept_$S CASCADE",
    );
    host.denied("bob", "GET", "", &Value::Null);
    assert!(host.keys("carol").is_empty());
    host.denied("carol", "GET", &path, &Value::Null);
    app.refused(
        app.kit("audit").arg("--deep"),
        "P404",
        "tokens WHERE token='\\x",
    );
}

/// Somebody who knew the root leaves. Every token, role and place in a list stays as it is, and only
/// the new root opens the namespace. A service that still has the old one answers nobody.
#[test]
fn another_root_leaves_everything_as_it_is() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let old = app.serve();
    let (one, two) = (old.create("alice", "one"), old.create("alice", "two"));
    for key in [&one, &two] {
        old.share("alice", key, "bob", "editor");
    }
    assert_eq!(old.ask("alice", "PUT", &format!("/{one}"), &done("end", "one")).0, 200);
    let next = old.get("bob", "?limit=1")["next"].as_str().unwrap().to_owned();
    app.space.run("CREATE SCHEMA kept_$S");
    app.space.run("CREATE TABLE kept_$S.keys AS SELECT * FROM $S.keys");
    let tables = ["contract", "ledger", "kinds", "records", "people", "tokens", "grants", "grant_history"];
    for table in tables {
        app.space.run(&format!("CREATE TABLE kept_$S.{table} AS SELECT ctid AS place, * FROM $S.{table}"));
    }
    let (mut migrate, key) = another_root(&mut app);
    assert_eq!(app.ok(&mut migrate, None)["rows"], 0);
    for table in tables {
        let (now, kept) = (format!("$S.{table}"), format!("kept_$S.{table}"));
        let same = format!("SELECT NOT EXISTS (SELECT ctid, * FROM {now} EXCEPT SELECT * FROM {kept}) AND (SELECT count(*) FROM {now}) = (SELECT count(*) FROM {kept})");
        assert!(app.space.one::<bool>(&same), "{table}");
    }
    assert_eq!(app.space.one::<i64>("SELECT count(DISTINCT mark) FROM $S.keys"), 1);
    // The service with the old root opens the row of nobody and stores nothing. One that starts with
    // the new root goes on where that one stopped.
    let new = app.serve();
    old.denied("bob", "GET", &format!("?limit=1&after={next}"), &Value::Null);
    old.denied("alice", "PUT", &format!("/{two}"), &done("end", "two"));
    assert_eq!(new.get("bob", &format!("?limit=1&after={next}"))["items"][0]["key"], *two);
    assert_eq!(new.create("alice", "one"), one);
    assert_eq!(new.ask("alice", "PUT", &format!("/{two}"), &done("end", "two")).1["version"], 2);
    new.share("alice", &two, "bob", "none");
    new.denied("bob", "GET", &format!("/{two}"), &Value::Null);
    app.ok(app.kit("audit").args(["--deep", "--active", "--json"]), None);
    app.add("carol", "carol");
    // The old root opens nothing any more.
    for command in [&["audit"][..], &["people", "list"], &["migrate", "--from", "aiv.toml"]] {
        let mut command = app.command(command);
        app.refused(command.env("AIV_TASKS_KEY", &key), "P40", "");
    }
    // Only the table of the keys from before brings it back. That is the way out if the new key is
    // lost, and also what somebody who writes the tables does. So the refusal of the new key warns.
    // Whoever came after the change is not in it.
    app.space.run("UPDATE $S.keys n SET mark = k.mark, sealed = k.sealed FROM kept_$S.keys k WHERE k.holder = n.holder; DROP SCHEMA kept_$S CASCADE");
    app.refused(&mut app.kit("audit"), "P40", "somebody has put older tables in the place of yours");
    app.ok(app.kit("audit").args(["--active", "--json"]).env("AIV_TASKS_KEY", &key), None);
    app.refused(app.kit("audit").arg("--deep").env("AIV_TASKS_KEY", &key), "P404", "keys WHERE holder='\\x02");
}

#[test]
fn a_request_during_the_change_is_refused_and_a_lost_change_leaves_the_old_key() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let old = app.serve();
    let one = old.create("alice", "one");
    old.share("alice", &one, "bob", "member");
    let write = |host: &super::service::Host| {
        host.denied("alice", "PUT", &format!("/{one}"), &done("end", "one"));
        host.denied("alice", "POST", "", &creation("two"));
        host.denied("bob", "GET", &format!("/{one}"), &Value::Null);
    };
    for commits in [false, true] {
        let way = between(&app, "aiv_commit");
        app.through = Some(way.port);
        let (mut migrate, key) = renew(&mut app);
        app.through = None;
        let mut migrate = migrate
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // Everything is sealed again, and only the COMMIT is missing.
        way.stopped.recv_timeout(WAIT).unwrap();
        write(&old);
        if !commits {
            migrate.kill().unwrap();
        }
        way.go.send(commits).unwrap();
        assert_eq!(migrate.wait().unwrap().success(), commits);
        if commits {
            write(&old);
            app.ok(app.kit("audit").args(["--deep", "--json"]), None);
            continue;
        }
        app.key = key;
        projects::edit(app.project(), "aiv.toml", "\"v2\"", "\"v1\"");
        waiting(&mut app.space, 0);
        app.ok(app.kit("audit").args(["--deep", "--json"]), None);
        assert_eq!(old.get("bob", &format!("/{one}"))["version"], 1);
    }
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.ledger"), 1);
}

#[test]
fn a_write_that_began_with_the_old_key_does_not_end_after_the_change() {
    let mut app = App::new("owner", "5", &["alice"]);
    // The first statement of the write has gone, and the second one stops here.
    let way = between(&app, "aiv_people_write");
    app.through = Some(way.port);
    let old = app.serve();
    app.through = None;
    let one = old.create("alice", "one");
    thread::scope(|scope| {
        let old = &old;
        let path = format!("/{one}");
        let asked = scope.spawn(move || old.denied("alice", "PUT", &path, &done("end", "one")));
        way.stopped.recv_timeout(WAIT).unwrap();
        let (mut migrate, _) = renew(&mut app);
        assert_eq!(app.ok(&mut migrate, None)["rows"], 1);
        way.go.send(true).unwrap();
        asked.join().unwrap();
    });
    thread::sleep(Duration::from_millis(500));
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.ledger"), 1);
    app.ok(app.kit("audit").args(["--deep", "--json"]), None);
}

#[test]
fn a_row_that_does_not_open_is_named_and_removed_and_then_the_key_changes() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let host = app.serve();
    let one = host.create("alice", "one");
    host.share("alice", &one, "bob", "member");
    let junk = "decode(repeat('ab', 212), 'hex')";
    let id = "decode(repeat('cd', 32), 'hex')";
    let person = "decode(repeat('cd', 16), 'hex')";
    app.space.run(&format!(
        "INSERT INTO $S.tokens VALUES ({id}, {person}, {junk});
         INSERT INTO $S.grants VALUES ({id}, {person}, (SELECT min(kind) FROM $S.kinds), '', 3, 1000, {junk});
         INSERT INTO $S.grant_history VALUES (now(), {id}, {person}, 1, {person}, {junk});
         UPDATE $S.grant_history SET at = at - interval '1 second' WHERE role = 1 AND sealed <> {junk};
         INSERT INTO $S.ledger VALUES ({id}, {id}, 1, {junk})"
    ));
    let named = |err: &str| -> Vec<String> {
        let rows = err
            .lines()
            .filter_map(|line| line.trim().strip_prefix("| "));
        rows.map(str::to_owned).collect()
    };
    let (ok, _, err) = app.told(app.kit("audit").arg("--deep"), None);
    let tables = |rows: &[String]| -> Vec<String> {
        rows.iter()
            .map(|row| row.split(' ').next().unwrap().into())
            .collect()
    };
    assert!(!ok && err.contains("P404"), "{err}");
    // The service login cannot read the history of the grants.
    assert_eq!(
        tables(&named(&err)),
        ["tokens", "grants", "ledger"],
        "{err}"
    );
    let (mut migrate, _) = renew(&mut app);
    let (ok, _, err) = app.told(&mut migrate, None);
    assert!(
        !ok && err.contains("P405") && err.contains("Nothing was changed"),
        "{err}"
    );
    let rows = named(&err);
    assert_eq!(
        tables(&rows),
        ["tokens", "grants", "grant_history", "grant_history", "ledger"],
        "{err}"
    );
    // One of them is the change that gave Bob his role, which somebody has moved by a second.
    app.space.run("UPDATE $S.grant_history SET at = at + interval '1 second' WHERE role = 1 AND octet_length(sealed) <> 212");
    assert_eq!(host.get("bob", &format!("/{one}"))["version"], 1);
    for row in rows {
        app.space.run(&format!("DELETE FROM $S.{row}"));
    }
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.grants"), 2);
    // Nothing says that the same change is there twice.
    app.space.run("INSERT INTO $S.grant_history SELECT * FROM $S.grant_history WHERE role = 1");
    assert_eq!(app.ok(&mut migrate, None)["rows"], 1);
    drop(host);
    assert_eq!(app.serve().get("bob", &format!("/{one}"))["version"], 1);
}

#[test]
fn an_operator_lists_the_people() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    app.add("alice", "second");
    let host = app.serve();
    let one = host.create("alice", "one");
    host.share("alice", &one, "bob", "member");
    host.share("alice", &one, "carol", "member");
    let list = |app: &App| {
        let (ok, out, err) = app.told(&mut app.command(&["people", "list"]), None);
        assert!(ok, "{err}");
        let mut lines: Vec<Value> = out
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        lines.sort_by_key(|line| line["person"].to_string());
        lines
    };
    let all = [
        json!({"person":"alice","records":1,"tokens":2}),
        json!({"person":"bob","records":0,"tokens":1}),
        // An operator sees everybody who has a role, also without a token.
        json!({"person":"carol","records":0,"tokens":0}),
    ];
    assert_eq!(list(&app), all);
    let (mut migrate, _) = renew(&mut app);
    app.ok(&mut migrate, None);
    assert_eq!(list(&app), all);
    // Without a token the name comes from a role.
    app.ok(&mut app.command(&["people", "remove", "bob"]), None);
    assert_eq!(
        list(&app)[1],
        json!({"person":"bob","records":0,"tokens":0})
    );
    app.key = "00".repeat(32);
    app.refused(&mut app.command(&["people", "list"]), "P403", "The key in AIV_TASKS_KEY is not the one");
}

fn sized(id: &str, bytes: usize) -> Value {
    let mut value = creation(id);
    value["value"]["notes"] = json!("n".repeat(bytes));
    value
}

/// Six records of almost a megabyte are more than one batch holds, and 1,100 small
/// ones are more rows than one has.
#[test]
fn records_of_every_size_change_their_key_in_batches() {
    let mut app = App::new("owner", "2000", &["alice"]);
    let host = app.serve();
    let mut keys = Vec::new();
    for n in 0..1106 {
        let id = n.to_string();
        // The large ones lie among the others, because their keys are hashes.
        let bytes = if n % 200 == 0 { 1_000_000 } else { 10 };
        let (code, made) = host.ask("alice", "POST", "", &sized(&id, bytes));
        assert_eq!(code, 200, "{made}");
        keys.push((made["key"].as_str().unwrap().to_owned(), id, bytes));
    }
    for (key, id, bytes) in keys.iter().step_by(100) {
        let mut next = done("end", id);
        next["value"]["notes"] = json!("n".repeat(*bytes));
        assert_eq!(host.ask("alice", "PUT", &format!("/{key}"), &next).0, 200);
    }
    drop(host);
    let rows = 1106 + 12;
    // Before the change, a version that is missing stops it.
    let last = "(SELECT entity_key FROM $S.ledger WHERE revision = 2 LIMIT 1)";
    app.space.run(&format!(
        "CREATE SCHEMA kept_$S;
         CREATE TABLE kept_$S.ledger AS SELECT * FROM $S.ledger WHERE revision = 1 AND entity_key = {last};
         DELETE FROM $S.ledger WHERE revision = 1 AND entity_key = {last}"
    ));
    let (mut migrate, _) = renew(&mut app);
    let (ok, _, err) = app.told(&mut migrate, None);
    assert!(!ok && err.contains("P405"), "{err}");
    app.space
        .run("INSERT INTO $S.ledger SELECT * FROM kept_$S.ledger; DROP SCHEMA kept_$S CASCADE");
    assert_eq!(app.ok(&mut migrate, None)["rows"], rows);
    let report = app.ok(app.kit("audit").args(["--deep", "--json"]), None);
    assert_eq!(report["history_rows"], rows);
    let host = app.serve();
    for (key, _, bytes) in keys.iter().step_by(50) {
        let value = host.get("alice", &format!("/{key}"))["value"].clone();
        assert_eq!(value["notes"].as_str().unwrap().len(), *bytes);
    }
}

/// A way to PostgreSQL that changes one byte of what it says it has stored.
fn flipping(app: &App) -> u16 {
    let place = app.space.url("serve");
    let place = place.split_once('@').unwrap().1.split_once('/').unwrap().0;
    let place = place.to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let mut server = TcpStream::connect(&place).unwrap();
            let (mut back, mut answer) = (server.try_clone().unwrap(), client.try_clone().unwrap());
            let stored = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let seen = stored.clone();
            thread::spawn(move || {
                let mut bytes = vec![0; 1 << 16];
                while let Ok(size @ 1..) = back.read(&mut bytes) {
                    // The description of the statement is short, and the row is long.
                    if size > 4000 && seen.swap(false, std::sync::atomic::Ordering::SeqCst) {
                        bytes[size / 2] ^= 1;
                    }
                    if answer.write_all(&bytes[..size]).is_err() {
                        break;
                    }
                }
                let _ = answer.shutdown(Shutdown::Both);
            });
            thread::spawn(move || {
                let mut bytes = vec![0; 1 << 16];
                while let Ok(size @ 1..) = client.read(&mut bytes) {
                    let sent = &bytes[..size];
                    if sent.windows(9).any(|part| part == b"aiv_rekey") {
                        stored.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    if server.write_all(sent).is_err() {
                        break;
                    }
                }
                let _ = server.shutdown(Shutdown::Both);
            });
        }
    });
    port
}

#[test]
fn a_record_that_comes_back_changed_stops_the_change() {
    let mut app = App::new("owner", "5", &["alice"]);
    let host = app.serve();
    assert_eq!(host.ask("alice", "POST", "", &sized("one", 20_000)).0, 200);
    drop(host);
    app.through = Some(flipping(&app));
    let (mut migrate, key) = renew(&mut app);
    app.through = None;
    let (ok, _, err) = app.told(&mut migrate, None);
    assert!(!ok && err.contains("P405"), "{err}");
    app.key = key;
    projects::edit(app.project(), "aiv.toml", "\"v2\"", "\"v1\"");
    app.ok(app.kit("audit").args(["--deep", "--json"]), None);
}
