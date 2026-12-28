//! A person is a random number with one row in `keys`: another name, a name that is free again,
//! and what somebody who writes the tables gets from the rows of other people.
use super::keys::{WAIT, another_root, between, renew};
use super::service::{App, creation, done, hex, token};
use serde_json::{Value, json};
use std::{fs, thread, time::Duration};

const OWNER: &str = "(SELECT person FROM $S.grants WHERE role = 3)";
const MEMBER: &str = "(SELECT person FROM $S.grants WHERE role < 3)";

/// The rows that the audit names.
fn named(app: &App) -> Vec<String> {
    let (ok, _, err) = app.told(app.kit("audit").arg("--deep"), None);
    let rows: Vec<_> = err.lines().filter_map(|line| line.trim().strip_prefix("| ")).map(str::to_owned).collect();
    assert_eq!(ok, rows.is_empty(), "{err}");
    rows
}

impl App {
    /// A command about people with this input, and what it says.
    fn people(&self, args: &[&str], input: Option<&str>) -> Result<Value, String> {
        let (ok, out, err) = self.told(&mut self.command(&[&["people"], args].concat()), input);
        if ok { Ok(serde_json::from_str(&out).unwrap()) } else { Err(err) }
    }

    fn list(&self) -> Vec<Value> {
        let (ok, out, err) = self.told(&mut self.command(&["people", "list"]), None);
        assert!(ok, "{err}");
        let mut lines: Vec<Value> = out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        lines.sort_by_key(|line| line["person"].to_string());
        lines
    }

    /// Where a test keeps the tables as they are now.
    fn keep(&mut self) {
        self.space.run("CREATE SCHEMA kept_$S");
        for table in ["contract", "keys", "ledger", "kinds", "records", "people", "tokens", "grants", "grant_history"] {
            self.space.run(&format!("CREATE TABLE kept_$S.{table} AS SELECT ctid AS place, * FROM $S.{table}"));
        }
    }

    /// How many rows of a table are not what they were.
    fn changed(&mut self, table: &str) -> i64 {
        self.space.one(&format!("SELECT count(*) FROM (SELECT ctid, * FROM $S.{table} EXCEPT SELECT * FROM kept_$S.{table}) AS x"))
    }
}

/// One row changes. Whoever gets the old name later is somebody else.
#[test]
fn somebody_gets_another_name_and_keeps_everything() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let host = app.serve();
    let one = host.create("alice", "one");
    let path = format!("/{one}");
    host.share("alice", &one, "bob", "member");
    assert_eq!(host.ask("alice", "PUT", &path, &done("end", "one")).0, 200);
    app.keep();
    app.space.run("CREATE SCHEMA first_$S; CREATE TABLE first_$S.keys AS SELECT * FROM $S.keys");
    let renamed = app.people(&["rename", "alice", "alice.gil"], None).unwrap();
    assert_eq!(renamed, json!({"ok":true,"namespace":app.space.ns,"person":"alice.gil","before":"alice"}));
    for table in ["contract", "ledger", "kinds", "records", "people", "tokens", "grants", "grant_history"] {
        assert_eq!(app.changed(table), 0, "{table}");
    }
    assert_eq!(app.changed("keys"), 1);

    // The running service has the new name at once, and everything of hers is there.
    let people = host.get("bob", &path);
    assert_eq!(people["version"], 2);
    let listed = host.get("alice", &format!("{path}/people"));
    assert!(listed.to_string().contains("alice.gil") && !listed.to_string().contains("\"alice\""), "{listed}");
    // Her requests are still the same ones, and the next one is as good.
    assert_eq!(host.create("alice", "one"), one);
    assert_eq!(host.ask("alice", "PUT", &path, &done("end", "one")).1["version"], 2);
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.ledger"), 2);

    // Somebody new is called alice. The report says nothing about anybody before them.
    let digest = hex(token("newcomer").as_bytes());
    assert_eq!(app.people(&["add", "alice"], Some(&digest)), Ok(json!({"ok":true,"namespace":app.space.ns,"person":"alice","added":1})));
    assert!(host.keys("newcomer").is_empty());
    host.denied("newcomer", "GET", &path, &Value::Null);
    host.denied("newcomer", "PUT", &path, &done("end", "one"));
    assert_ne!(host.create("newcomer", "one"), one);
    // A role for that name is theirs.
    host.share("alice", &one, "alice", "editor");
    assert_eq!(host.get("newcomer", &path)["version"], 2);
    assert_eq!(app.list(), [
        json!({"person":"alice","records":1,"tokens":1}),
        json!({"person":"alice.gil","records":1,"tokens":1}),
        json!({"person":"bob","records":0,"tokens":1}),
    ]);

    // Nothing changes if the name is taken, if nobody has the old one, or if it is no name.
    app.space.run("DROP SCHEMA kept_$S CASCADE");
    app.keep();
    for (names, part) in [
        (["alice.gil", "bob"], "Somebody here is called bob already"),
        (["bob", "bob"], "Somebody here is called bob already"),
        (["carol", "dora"], "Nobody here is called carol"),
        (["bob", "not a name"], "A name has 1 to 128"),
        (["bob", ""], "A name has 1 to 128"),
    ] {
        let why = app.people(&[&["rename"], &names[..]].concat(), None).unwrap_err();
        assert!(why.contains("P430") && why.contains(part), "{why}");
    }
    assert_eq!(app.changed("keys"), 0);
    // Whoever adds a token to somebody who is there reads what they have, and what to do if they
    // mean somebody else.
    let digest = hex(token("second").as_bytes());
    let note = app.people(&["add", "bob"], Some(&digest)).unwrap()["note"].as_str().unwrap().to_owned();
    for part in ["bob is here already, with 0 own records, 1 other role and 1 other token.", "aivk people remove bob --one-token", "aivk people rename bob NEW"] {
        assert!(note.contains(part), "{note}");
    }
    assert!(named(&app).is_empty());
    // An older copy of her row gives her the name of that day, which is free again if the new alice
    // has gone on to another one. No seal says that a newer row was there.
    app.people(&["rename", "alice", "alice.new"], None).unwrap();
    app.space.run("UPDATE $S.keys n SET mark = k.mark, sealed = k.sealed, name = k.name FROM first_$S.keys k WHERE k.holder = n.holder AND n.name <> k.name");
    assert!(host.get("alice", &format!("{path}/people")).to_string().contains("\"alice\"") && named(&app).is_empty());
    app.space.run("DROP SCHEMA kept_$S CASCADE; DROP SCHEMA first_$S CASCADE");
}

/// Whoever shares hears the same about a name that nobody has, and only a role makes it somebody.
#[test]
fn a_role_can_come_before_the_person() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let host = app.serve();
    let one = host.create("alice", "one");
    let share = |name: &str, person: &str, role: &str| host.ask(name, "POST", &format!("/{one}/people"), &json!({"person":person,"role":role}));
    let there = "SELECT count(*) FROM $S.keys";
    assert_eq!(app.space.one::<i64>(there), 3);
    // Neither a role that is taken away nor a refusal leaves anybody there.
    assert_eq!(share("alice", "carol", "none"), (200, json!({"key":one,"person":"carol","role":"none"})));
    assert_eq!(share("bob", "carol", "member").0, 403);
    assert_eq!(app.space.one::<i64>(there), 3);
    for name in ["bob", "carol"] {
        assert_eq!(share("alice", name, "editor"), (200, json!({"key":one,"person":name,"role":"editor"})));
    }
    assert_eq!(app.space.one::<i64>(there), 4);
    assert_eq!(app.list()[2], json!({"person":"carol","records":0,"tokens":0}));
    app.add("carol", "carol");
    assert_eq!(host.keys("carol"), [one.as_str()]);
    assert_eq!(app.space.one::<i64>(there), 4);

    // Two people bring the same new name at the same moment. The second one stops here, sees that
    // the name is taken, and gives the role to whoever has it by then.
    let two = host.create("bob", "two");
    let way = between(&app, "aiv_people_share");
    app.through = Some(way.port);
    let slow = app.serve();
    app.through = None;
    thread::scope(|scope| {
        let late = scope.spawn(|| slow.share("bob", &two, "dora", "member"));
        way.stopped.recv_timeout(WAIT).unwrap();
        host.share("alice", &one, "dora", "member");
        way.go.send(true).unwrap();
        late.join().unwrap();
    });
    assert_eq!(app.space.one::<i64>(there), 5);
    app.add("dora", "dora");
    let mut both = [one.clone(), two];
    both.sort();
    let mut hers = host.keys("dora");
    hers.sort();
    assert_eq!(hers, both);
    assert!(named(&app).is_empty());
}

/// The digest by which PostgreSQL finds a name has no seal. With two of them exchanged, a role or
/// a token for one person never goes to the other.
#[test]
fn two_exchanged_digests_make_nobody_somebody_else() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let told = app.project().join("told.txt");
    app.told = Some(told.clone());
    let host = app.serve();
    let one = host.create("alice", "one");
    host.share("alice", &one, "bob", "member");
    let exchange = format!(
        "CREATE TABLE public.names_$S AS SELECT holder, name FROM $S.keys WHERE octet_length(name) = 32;
         UPDATE $S.keys SET name = '' WHERE octet_length(name) = 32;
         UPDATE $S.keys k SET name = n.name FROM public.names_$S n WHERE octet_length(k.name) = 0 AND k.holder <> n.holder
           AND k.holder IN ('\\x02' || {OWNER}, '\\x02' || {MEMBER});
         DROP TABLE public.names_$S"
    );
    app.keep();
    app.space.run(&exchange);
    assert_eq!(app.changed("keys"), 2);
    // Their tokens lead to their own numbers, so both are who they were.
    assert_eq!(host.keys("alice"), [one.as_str()]);
    assert_eq!(host.get("bob", &format!("/{one}"))["value"].get("notes"), None);
    host.denied("bob", "PUT", &format!("/{one}"), &done("end", "one"));
    // Whoever looks for a name gets nobody, and the operator reads which row it is.
    for person in ["alice", "bob"] {
        let body = json!({"person":person,"role":"editor"});
        host.denied("alice", "POST", &format!("/{one}/people"), &body);
    }
    let said = fs::read_to_string(&told).unwrap();
    assert!(said.contains("\"event\":\"changed_row\"") && said.contains("keys WHERE holder='\\\\x02"), "{said}");
    let digest = hex(token("second").as_bytes());
    for (args, input) in [(&["add", "bob"][..], Some(digest.as_str())), (&["remove", "bob"], None), (&["rename", "alice", "eve"], None)] {
        let why = app.people(args, input).unwrap_err();
        assert!(why.contains("P404") && why.contains("keys WHERE holder='\\x02"), "{why}");
    }
    for table in ["tokens", "grants", "grant_history"] {
        assert_eq!(app.changed(table), 0, "{table}");
    }
    let rows = named(&app);
    assert!(rows.len() == 2 && rows.iter().all(|row| row.starts_with("keys WHERE holder='\\x02")), "{rows:?}");
    // No other key is given to them as they are.
    let (mut migrate, key) = renew(&mut app);
    let (ok, _, err) = app.told(&mut migrate, None);
    assert!(!ok && err.contains("P405") && err.contains("Nothing was changed") && err.contains(&rows[0]), "{err}");
    app.key = key;
    app.space.run(&exchange);
    assert!(named(&app).is_empty());
    host.share("alice", &one, "bob", "editor");
    assert!(host.get("alice", &format!("/{one}/people")).to_string().contains(r#"{"person":"bob","role":"editor"}"#));

    // Without a digest nobody finds him by his name, and a role for it goes to somebody new. He is
    // still who he was, and the audit names his row.
    app.space.run(&format!("UPDATE $S.keys SET name = '' WHERE holder = '\\x02' || {MEMBER}"));
    let two = host.create("alice", "two");
    host.share("alice", &two, "bob", "member");
    assert_eq!(host.keys("bob"), [one.as_str()]);
    let rows = named(&app);
    assert!(rows.len() == 1 && rows[0].starts_with("keys WHERE holder='\\x02"), "{rows:?}");
    app.space.run("DROP SCHEMA kept_$S CASCADE");
}

/// A row that somebody has changed, moved or removed gives its person nothing, nobody else gets
/// anything by it, and the audit names what is wrong.
#[test]
fn a_row_of_a_person_opens_only_for_them() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let told = app.project().join("told.txt");
    app.told = Some(told.clone());
    let host = app.serve();
    let one = host.create("alice", "one");
    let path = format!("/{one}");
    host.share("alice", &one, "bob", "member");
    // Another service with the same root key, and a bob of its own.
    let other = App::new("owner", "5", &["bob"]);
    let from = other.schema();
    app.keep();
    let bob = format!("holder = '\\x02' || {MEMBER}");
    let damage = [
        ("the keys of alice", format!("UPDATE $S.keys b SET mark = a.mark, sealed = a.sealed FROM $S.keys a WHERE a.holder = '\\x02' || {OWNER} AND b.{bob}"), "changed_row"),
        ("the keys of the service", format!("UPDATE $S.keys b SET sealed = a.sealed FROM $S.keys a WHERE a.holder = '\\x01' || decode(repeat('00', 16), 'hex') AND b.{bob}"), "changed_row"),
        ("the bob of another service", format!("UPDATE $S.keys b SET mark = a.mark, sealed = a.sealed FROM {from}.keys a WHERE substr(a.holder, 1, 1) = '\\x02' AND b.{bob}"), "other_root"),
        ("the same under the right mark", format!("UPDATE $S.keys b SET sealed = a.sealed FROM {from}.keys a WHERE substr(a.holder, 1, 1) = '\\x02' AND b.{bob}"), "changed_row"),
        ("one byte", format!("UPDATE $S.keys SET sealed = set_byte(sealed, 40, get_byte(sealed, 40) # 1) WHERE {bob}"), "changed_row"),
    ];
    for (what, change, event) in &damage {
        app.space.run(change);
        fs::write(&told, "").unwrap();
        host.denied("bob", "GET", &path, &Value::Null);
        host.denied("bob", "GET", "", &Value::Null);
        host.denied("bob", "POST", "", &creation("late"));
        let said = fs::read_to_string(&told).unwrap();
        assert!(said.contains(&format!("\"event\":\"{event}\"")) && said.contains("keys WHERE holder='\\\\x02"), "{what} {said}");
        // Alice is still alice, and her list leaves out whoever it cannot name.
        assert_eq!(host.get("alice", &format!("{path}/people"))["items"], json!([{"person":"alice","role":"owner"}]), "{what}");
        let rows = named(&app);
        assert!(rows.len() == 1 && rows[0].starts_with("keys WHERE holder='\\x02"), "{what} {rows:?}");
        assert!(app.list().contains(&json!({"person":null,"records":0,"tokens":1})), "{what}");
        app.space.run("UPDATE $S.keys n SET mark = k.mark, sealed = k.sealed FROM kept_$S.keys k WHERE k.holder = n.holder");
        assert_eq!(host.get("bob", &path)["version"], 1, "{what}");
    }

    // Without the row nobody has the number any more. His token and his role say so.
    app.space.run(&format!("DELETE FROM $S.keys WHERE {bob}"));
    host.denied("bob", "GET", &path, &Value::Null);
    let rows = named(&app);
    assert_eq!(rows.len(), 2, "{rows:?}");
    for (row, table) in rows.iter().zip(["tokens WHERE token=", "grants WHERE entity_key="]) {
        assert!(row.starts_with(table) && row.contains("The row of this person in keys is gone"), "{row}");
    }
    // Somebody new called bob has none of it.
    let digest = hex(token("newcomer").as_bytes());
    assert_eq!(app.people(&["add", "bob"], Some(&digest)).unwrap().get("note"), None);
    host.denied("newcomer", "GET", &path, &Value::Null);
    host.denied("bob", "GET", &path, &Value::Null);
    app.space.run("DELETE FROM $S.keys k WHERE NOT EXISTS (SELECT FROM kept_$S.keys o WHERE o.holder = k.holder);
        INSERT INTO $S.keys (holder, mark, sealed, name) SELECT holder, mark, sealed, name FROM kept_$S.keys o WHERE NOT EXISTS (SELECT FROM $S.keys k WHERE k.holder = o.holder)");
    assert_eq!(host.get("bob", &path)["version"], 1);
    app.space.run("DROP SCHEMA kept_$S CASCADE");
}

/// Another root wraps the row of each person again. A service that still has the old one opens
/// none of them, and brings nobody in under a root that is gone.
#[test]
fn a_new_name_that_waits_for_another_root_is_not_lost_in_the_old_one() {
    let mut app = App::new("owner", "5", &["alice"]);
    let way = between(&app, "aiv_people_share");
    app.through = Some(way.port);
    let old = app.serve();
    app.through = None;
    let one = old.create("alice", "one");
    let body = json!({"person":"carol","role":"member"});
    thread::scope(|scope| {
        let late = scope.spawn(|| old.denied("alice", "POST", &format!("/{one}/people"), &body));
        way.stopped.recv_timeout(WAIT).unwrap();
        let (mut migrate, _) = another_root(&mut app);
        app.ok(&mut migrate, None);
        way.go.send(true).unwrap();
        late.join().unwrap();
    });
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.keys"), 2);
    assert_eq!(app.space.one::<i64>("SELECT count(DISTINCT mark) FROM $S.keys"), 1);
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.grants"), 1);
    let new = app.serve();
    new.share("alice", &one, "carol", "member");
    assert_eq!(app.list().len(), 2);
    assert!(named(&app).is_empty());
}

/// There are 2,000 other people. A request reads the row of whoever asks and of whoever it names,
/// and no other one. In a plain join PostgreSQL reads all of them each time, whatever index is there.
#[test]
fn a_request_passes_no_row_of_other_people() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    app.space.run(
        "INSERT INTO $S.keys (holder, mark, sealed, name) SELECT '\\x02' || substr(sha256(n::text::bytea), 1, 16), k.mark, k.sealed, sha256(('name ' || n)::bytea)
         FROM (SELECT * FROM $S.keys LIMIT 1) k, generate_series(1, 2000) n;
         ANALYZE $S.keys",
    );
    let host = app.serve();
    let one = host.create("alice", "one");
    let read = |app: &mut App| {
        app.space.one::<i64>(
            "SELECT (SELECT coalesce(seq_tup_read, 0) FROM pg_stat_user_tables WHERE schemaname = '$S' AND relname = 'keys')
                + (SELECT sum(idx_tup_read) FROM pg_stat_user_indexes WHERE schemaname = '$S' AND relname = 'keys')::bigint",
        )
    };
    // PostgreSQL adds up what each connection has read, about once a second.
    let settled = |app: &mut App| {
        thread::sleep(Duration::from_millis(1200));
        host.get("alice", "");
        thread::sleep(Duration::from_millis(200));
        read(app)
    };
    let before = settled(&mut app);
    for _ in 0..10 {
        host.get("alice", &format!("/{one}"));
        host.share("alice", &one, "bob", "member");
        host.get("alice", &format!("/{one}/people"));
        host.share("alice", &one, "bob", "none");
    }
    let all = settled(&mut app) - before;
    assert!((40..500).contains(&all), "{all}");
}
