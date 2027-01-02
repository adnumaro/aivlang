//! A seat in a shop. No timer runs. The operator can record ends in batches.
//! The test controls two samples in a disposable copy of the generated host.
use super::{keys::WAIT, kinds::Site, rows::Space};
use crate::{leaks, projects::seats};
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Stdio},
    sync::Barrier,
    thread,
    time::{Duration, Instant},
};

const END: i64 = 2_000_000_000;
const ROWS: &str = "SELECT count(*) FROM $S.ledger";
const LAST: &str = "SELECT (extract(epoch FROM pg_catalog.clock_timestamp())*1000000)::bigint";
const WALL: &str = "people_wall() -> erlang:system_time(microsecond).";

fn shop() -> Site {
    Site::new("shop", json!({"name":"Tickets","open":true}), &[], seats)
}

fn patched(site: &Site, mut command: Command, edits: &[(&str, &str)]) -> Command {
    let tools = leaks::faulty(&site.app.project().join("tools"), edits, "");
    command.env("PATH", format!("{}:{}", tools.display(), std::env::var("PATH").unwrap()));
    command
}

// PostgreSQL reads this one-row table in place of its two clock functions.
// The post-lock statement sees an advance committed while a request waited.
// This table is present only between startup and the end of the experiment.
fn controlled(site: &mut Site, second: i64) {
    clocks(site, second, END, None)
}

fn clocks(site: &mut Site, second: i64, wall_time: i64, fault: Option<(&str, &str)>) {
    let read = "(extract(epoch FROM pg_catalog.statement_timestamp())*1000000)::bigint";
    // A sequence counts samples even when PostgreSQL rolls back both writes.
    let schema = site.app.schema();
    let sample = |what| format!(
        "SELECT tick + 0 * nextval('{schema}.test_{what}') FROM {schema}.test_clock"
    );
    let first = format!("({})", sample("reads"));
    let last = sample("checks");
    let wall = format!("people_wall() -> {}.", wall_time * 1_000_000);
    let mut edits: Vec<(&str, &str)> = vec![(read, &first), (LAST, &last), (WALL, &wall)];
    edits.extend(fault);
    let command = patched(site, site.app.kit("serve"), &edits);
    site.app.told = Some(site.app.project().join("clock.log"));
    site.host = site.app.launch(command, &[]);
    let role = site.app.space.role();
    site.app.space.run(&format!(
        "CREATE TABLE $S.test_clock(tick bigint NOT NULL);
         CREATE SEQUENCE $S.test_reads;
         CREATE SEQUENCE $S.test_checks;
         GRANT USAGE ON SEQUENCE $S.test_reads, $S.test_checks TO {role};
         GRANT SELECT ON $S.test_clock TO {role};
         INSERT INTO $S.test_clock VALUES ({})", second * 1_000_000
    ));
}

fn at(space: &mut Space, second: i64) {
    space.run(&format!("UPDATE $S.test_clock SET tick = {}", second * 1_000_000));
}

fn samples(space: &mut Space) -> [i64; 2] {
    ["reads", "checks"].map(|what| space.one(&format!(
        "SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM $S.test_{what}"
    )))
}

fn remove_clock(space: &mut Space) {
    space.run("DROP TABLE $S.test_clock; DROP SEQUENCE $S.test_reads, $S.test_checks");
}

fn audit(site: &mut Site) {
    remove_clock(&mut site.app.space);
    deep_audit(site);
}

fn deep_audit(site: &mut Site) {
    let rows = site.app.space.one::<i64>(ROWS);
    let report = site.app.ok(site.app.kit("audit").args(["--deep", "--active", "--json"]), None);
    assert_eq!(report["history_rows"], rows, "{report}");
    assert_eq!(report["active_forms_match"], true, "{report}");
}

fn seat(state: &str, ends: Option<i64>, note: &str) -> Value {
    json!({"shop":"main","state":state,"ends":ends,"note":note})
}

fn hold(site: &Site, id: &str, ends: Option<i64>) -> String {
    site.done("editor", "POST", "/seats", json!({"id":id,"value":seat("Held", ends, id)}))
}

fn book(id: &str, version: u64, until: i64) -> Value {
    json!({"id":id,"version":version,"input":{"until":until,"note":id}})
}

#[track_caller]
fn visible(site: &Site, key: &str, version: u64, value: Value) {
    visible_to(site, "editor", key, version, value);
}

#[track_caller]
fn visible_to(site: &Site, who: &str, key: &str, version: u64, value: Value) {
    let path = format!("/seats/{key}");
    let expected = json!({"key":key,"version":version,"value":value});
    assert_eq!(site.ask(who, "GET", &path, &Value::Null), (200, expected));
    let (status, list) = site.ask(who, "GET", "/seats?within=main", &Value::Null);
    assert_eq!(status, 200, "{list}");
    let listed = list["items"].as_array().unwrap().iter().find(|row| row["key"] == key);
    assert_eq!(listed, Some(&json!({"key":key,"version":version})), "{list}");
}

// The newest record is the seat just created for this trial. Both of the
// following versions must be present, once each, in the same transaction.
fn committed_pair(space: &mut Space) {
    assert!(space.one::<bool>(
        "SELECT array_agg(revision ORDER BY revision) = ARRAY[2,3]::bigint[]
                AND count(DISTINCT xmin::text) = 1
         FROM $S.ledger WHERE revision > 1 AND entity_key = (
           SELECT entity_key FROM $S.records ORDER BY seq DESC LIMIT 1)"
    ));
}

#[test]
fn the_next_person_can_book_at_the_deadline_without_a_runner() {
    let mut site = shop();
    controlled(&mut site, END - 1);
    // A reply in time must work. Leaving Held clears the old deadline,
    // even when the confirmation changes only the state.
    for (op, state) in [("confirm", "Confirmed"), ("refuse", "Available")] {
        let earlier = hold(&site, op, Some(END));
        site.done("editor", "POST", &format!("/seats/{earlier}/{op}"), json!({"id":op,"version":1}));
        visible(&site, &earlier, 2, seat(state, None, op));
    }
    let open = hold(&site, "indefinite", None);
    let key = hold(&site, "old", Some(END));
    let rows = site.app.space.one::<i64>(ROWS);
    visible(&site, &key, 1, seat("Held", Some(END), "old"));
    let path = format!("/seats/{key}");
    site.denied("editor", "POST", &format!("{path}/book"), book("early", 1, END + 30));
    for second in [END, END + 1] {
        at(&mut site.app.space, second);
        visible(&site, &key, 2, seat("Available", None, "old"));
        if second == END {
            clock_fault(&mut site, &key, -10, "backward");
            clock_fault(&mut site, &key, -120, "skew");
        }
        visible(&site, &open, 1, seat("Held", None, "indefinite"));
        // Simulate late success and refusal callbacks. Neither the stale
        // version nor the current one can make them apply to an ended hold.
        for op in ["confirm", "refuse"] {
            for version in [1, 2] {
                site.denied("editor", "POST", &format!("{path}/{op}"), json!({"id":op,"version":version}));
            }
        }
        assert_eq!(site.app.space.one::<i64>(ROWS), rows);
    }
    let ask = book("new", 2, END + 30);
    let url = format!("{path}/book");
    let receipt = site.ask("owner", "POST", &url, &ask);
    assert_eq!(receipt, (200, json!({"commit":true,"key":key,"id":"new","version":3})));
    assert_eq!(site.ask("owner", "POST", &url, &ask), receipt);
    site.denied("owner", "POST", &url, book("new", 2, END + 31));
    for op in ["confirm", "refuse"] {
        site.denied("editor", "POST", &format!("{path}/{op}"), json!({"id":op,"version":1}));
    }
    visible(&site, &key, 3, seat("Held", Some(END + 30), "new"));
    committed_pair(&mut site.app.space);
    assert_eq!(site.app.space.one::<i64>(ROWS), rows + 2);
    audit(&mut site);
}

#[test]
fn a_new_end_replaces_the_old_one_and_a_refused_end_never_shows_a_stale_hold() {
    let mut site = Site::new("shop", json!({"name":"Tickets","open":true}), &[], |root| {
        seats(root);
        crate::projects::edit(root, "src/seat.aivl", "next.ends == Error(Nil)",
            "next.ends == Error(Nil) && next.note != \"blocked\"");
    });
    controlled(&mut site, END - 1);
    let key = hold(&site, "old", Some(END));
    let path = format!("/seats/{key}/renew");
    site.denied("owner", "POST", &path, book("too_soon", 1, END - 1));
    site.done("editor", "POST", &path, book("longer", 1, END + 1));
    at(&mut site.app.space, END);
    visible(&site, &key, 2, seat("Held", Some(END + 1), "longer"));
    let refused = hold(&site, "blocked", Some(END + 1));
    let rows = site.app.space.one::<i64>(ROWS);
    at(&mut site.app.space, END + 1);
    site.denied("editor", "GET", &format!("/seats/{refused}"), Value::Null);
    site.denied("editor", "POST", &path, book("late", 2, END + 2));
    site.denied("editor", "POST", &path, book("later", 3, END + 2));
    let (status, record) = site.ask("editor", "GET", &format!("/seats/{key}"), &Value::Null);
    assert_eq!((status, record), (200, json!({"key":key,"version":3,"value":seat("Available", None, "longer")})));
    let log = fs::read_to_string(site.app.told.as_ref().unwrap()).unwrap();
    assert!(log.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .any(|event| event["event"] == "deadline_refused" && event["kind"] == "seat"), "{log}");
    assert_eq!(site.app.space.one::<i64>(ROWS), rows);
    audit(&mut site);
}

// Hold precisely the lock taken by the write function in policy/people.rs.
// The seat created last is the only one under test in each sample.
fn block(site: &Site) -> Client {
    let schema = site.app.schema();
    let mut admin = Client::connect(&std::env::var("AIV_TEST_DATABASE_URL").unwrap(), NoTls).unwrap();
    admin.batch_execute("BEGIN").unwrap();
    admin.query_one(&format!(
        "SELECT pg_advisory_xact_lock(1095325202, substr(entity_key, 1, 4)::integer)
           FROM {schema}.records ORDER BY seq DESC LIMIT 1"
    ), &[]).unwrap();
    admin
}

fn blocked(space: &mut Space, minimum: usize) -> i64 {
    let role = space.role();
    let start = Instant::now();
    loop {
        let count = space.one::<i64>(&format!(
            "SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING(pid)
               WHERE NOT l.granted AND l.locktype='advisory' AND l.classid=1095325202
                 AND a.usename='{role}'"
        ));
        if count >= minimum as i64 {
            return count;
        }
        assert!(start.elapsed() < Duration::from_secs(1), "only {count} waiting");
        thread::sleep(Duration::from_millis(2));
    }
}

// One request goes as far as the record lock. Only the clock changes while
// it waits. No other request can cause a retry by writing another version.
fn after_lock(site: &mut Site, path: &str, body: Value, second: i64) -> ((u16, Value), i64, i64) {
    let mut blocker = block(site);
    let host = &site.host;
    let space = &mut site.app.space;
    let rows = space.one::<i64>(ROWS);
    let [reads, checks] = samples(space);
    let reply = thread::scope(|scope| {
        let attempt = scope.spawn(|| host.to("editor", "POST", path, &body));
        assert_eq!(blocked(space, 1), 1);
        at(space, second);
        blocker.batch_execute("COMMIT").unwrap();
        attempt.join().unwrap()
    });
    let [after, final_checks] = samples(space);
    assert_eq!(final_checks, checks + 1, "one attempt reached the final check");
    (reply, after - reads, space.one::<i64>(ROWS) - rows)
}

fn cross(site: &mut Site, path: &str, body: Value, second: i64) {
    let (reply, reads, changes) = after_lock(site, path, body, second);
    assert_eq!(reply, (403, json!({"error":"denied"})));
    assert!(reads >= 2, "the retry must read again");
    assert_eq!(changes, 0);
}

#[test]
fn the_clock_crosses_the_deadline_while_the_record_is_locked() {
    let mut site = shop();
    controlled(&mut site, END - 1);
    let key = hold(&site, "old", Some(END));
    let path = format!("/seats/{key}");
    cross(&mut site, &format!("{path}/confirm"), json!({"id":"paid","version":1}), END);
    visible(&site, &key, 2, seat("Available", None, "old"));

    // The automatic end and a new hold have both been written when the
    // service learns the new end was reached too. Roll back both.
    cross(&mut site, &format!("{path}/book"), book("brief", 2, END + 1), END + 1);
    visible(&site, &key, 2, seat("Available", None, "old"));
    site.done("editor", "POST", &format!("{path}/book"), book("later", 2, END + 30));
    committed_pair(&mut site.app.space);
    visible(&site, &key, 3, seat("Held", Some(END + 30), "later"));
    audit(&mut site);
}

// The target here has no deadline. The only time bound comes from a second
// seat, supplied by the Kit as an input to the operation.
#[test]
fn a_confirmation_cannot_outlive_a_hold_that_it_reads() {
    let mut site = Site::new("shop", json!({"name":"Tickets","open":true}), &[], |root| {
        seats(root);
        crate::projects::fill(root, "modules/domain", &["imports+=aiv/store/seat"]);
        leaks::add(root, "src/domain.aivl", "\nCompanion(other seat.Key)\n");
        leaks::add(root, "src/seat.aivl", r#"
together input Companion old Seat other Seat =
  old.state == Held && other.state == Held -> Ok(Seat(..old, state: Confirmed))
  _ -> Error("not_held")
"#);
        crate::projects::fill(root, "modules/seat", &["exports+=together"]);
        crate::projects::fill(root, "web/seats", &["update=together seat.together, book seat.book, confirm seat.confirm, refuse seat.refuse, renew seat.renew"]);
    });
    controlled(&mut site, END - 1);
    let target = hold(&site, "first", None);
    let other = hold(&site, "second", Some(END));
    let path = format!("/seats/{target}/together");
    cross(&mut site, &path, json!({"id":"both","version":1,"input":{"other":other}}), END);
    visible(&site, &target, 1, seat("Held", None, "first"));
    visible(&site, &other, 2, seat("Available", None, "second"));
    audit(&mut site);
}

// Negative controls for the same reads and blocked confirmation as above.
// Only the two disposable copies of the generated host have these faults.
#[test]
fn faulty_hosts_return_an_ended_hold_and_commit_a_late_confirmation() {
    let mut site = shop();
    let effective = "New#{seen := people_counted(Record, New)}";
    let stale = format!("_ = {effective}, Record");
    clocks(&mut site, END - 1, END, Some((effective, &stale)));
    let key = hold(&site, "old", Some(END));
    let before = site.app.space.one::<i64>(ROWS);
    at(&mut site.app.space, END + 1);
    visible(&site, &key, 1, seat("Held", Some(END), "old"));
    assert_eq!(site.app.space.one::<i64>(ROWS), before);
    remove_clock(&mut site.app.space);

    // Keep sampling the database after the lock, but ignore the bounds.
    let check = "people_checked_time(Conn, Lower, Upper)\n    end,";
    let unchecked = "_ = {Lower, Upper}, people_checked_time(Conn, none, none)\n    end,";
    clocks(&mut site, END - 1, END, Some((check, unchecked)));
    let key = hold(&site, "late", Some(END));
    let path = format!("/seats/{key}/confirm");
    let (reply, _, changes) = after_lock(&mut site, &path, json!({"id":"paid","version":1}), END);
    assert_eq!(reply, (200, json!({"commit":true,"key":key,"id":"paid","version":2})));
    assert_eq!(changes, 1);
    visible(&site, &key, 2, seat("Confirmed", None, "late"));
    audit(&mut site);
}

// Count actual PostgreSQL waiters separately from HTTP clients: a service
// admits sixteen requests and has four database slots. All contenders share
// one seat. The second round starts only when the first one has ended.
#[derive(Clone, Copy, PartialEq)]
enum Race {
    Cross,
    Book,
    Replay,
}

fn contenders(site: &mut Site, key: &str, people: &[&str], end: i64, race: Race) {
    let clients = people.len();
    let crossing = race == Race::Cross;
    let op = if crossing { "confirm" } else { "book" };
    let path = format!("/seats/{key}/{op}");
    let mut blocker = block(site);
    let gate = Barrier::new(clients + 1);
    let host = &site.host;
    let space = &mut site.app.space;
    let before = space.one::<i64>(ROWS);
    let [reads, checks] = samples(space);
    let (started, released, waiting, replies) = thread::scope(|scope| {
        let workers: Vec<_> = people.iter().map(|&person| {
            let (gate, path) = (&gate, &path);
            let body = if crossing {
                json!({"id":format!("pay{person}"),"version":1})
            } else {
                book(&format!("hold{person}"), 2, end + 30)
            };
            scope.spawn(move || {
                gate.wait();
                gate.wait();
                let mut retries = 0usize;
                let reply = loop {
                    let reply = host.to(person, "POST", path, &body);
                    if reply.0 != 503 || retries == 2 {
                        break reply;
                    }
                    retries += 1;
                    thread::sleep(Duration::from_millis(10));
                };
                (person, body, reply, Instant::now(), retries)
            })
        }).collect();
        gate.wait();
        let start = Instant::now();
        gate.wait();
        let waiting = blocked(space, clients.min(4));
        if crossing {
            at(space, end);
        }
        let released = Instant::now();
        blocker.batch_execute("COMMIT").unwrap();
        let replies: Vec<_> = workers.into_iter().map(|one| one.join().unwrap()).collect();
        (start, released, waiting, replies)
    });
    let [after, final_checks] = samples(space);
    let rows = space.one::<i64>(ROWS);
    let success: Vec<_> = replies.iter().filter(|row| row.2.0 == 200).collect();
    for (_, _, reply, _, _) in &replies {
        if reply.0 != 200 {
            assert_eq!(reply, &(403, json!({"error":"denied"})));
        }
    }
    if crossing {
        assert!(success.is_empty(), "{replies:?}");
        assert_eq!(rows, before);
        assert!(final_checks - checks >= waiting, "blocked attempts reached the final check");
        assert!(after - reads >= clients as i64 + waiting, "blocked attempts must retry");
        visible(site, key, 2, seat("Available", None, &format!("old{clients}")));
    } else {
        assert_eq!(success.len(), if race == Race::Replay {clients} else {1}, "{replies:?}");
        assert_eq!(rows, before + 2);
        committed_pair(space);
        let (winner, request, receipt, _, _) = success[0];
        let id = format!("hold{winner}");
        assert_eq!(receipt.1, json!({"commit":true,"id":id,"key":key,"version":3}));
        assert!(success.iter().all(|reply| &reply.2 == receipt));
        assert_eq!(&host.to(winner, "POST", &path, request), receipt);
        assert_eq!(space.one::<i64>(ROWS), rows);
        visible(site, key, 3, seat("Held", Some(end + 30), &id));
    }
    if race != Race::Replay {
        let finished = replies.iter().map(|r| r.3).max().unwrap();
        let retries: usize = replies.iter().map(|r| r.4).sum();
        println!("{}", json!({
            "trial":"M3", "phase":op, "people":clients, "attempts":clients + retries,
            "retries_503":retries, "blocked_in_postgres":waiting,
            "elapsed_us":(finished - started).as_micros(), "lock_held_us":(released - started).as_micros(),
            "clock_reads":after - reads, "final_checks":final_checks - checks,
            "committed":success.len(), "refused":clients - success.len(),
            "history_rows_before":before, "history_rows_after":rows,
            "seat_version":if crossing {2} else {3}
        }));
    }
}

#[test]
fn concurrent_retries_store_one_end_and_one_new_hold() {
    let mut site = shop();
    controlled(&mut site, END - 1);
    let key = hold(&site, "old", Some(END));
    at(&mut site.app.space, END);
    contenders(&mut site, &key, &["editor", "editor"], END, Race::Replay);
    audit(&mut site);
}

#[test]
#[ignore = "M3 measures contention with a disposable PostgreSQL primary"]
fn m3_contenders_for_one_seat() {
    let mut site = shop();
    let people: Vec<_> = (0..32).map(|id| format!("buyer{id}")).collect();
    let people: Vec<_> = people.iter().map(String::as_str).collect();
    for &person in &people {
        site.app.add(person, person);
        let share = json!({"person":person,"role":"editor"});
        let (code, granted) = site.ask("owner", "POST", "/shops/main/people", &share);
        assert_eq!((code, &granted["role"]), (200, &json!("editor")), "{granted}");
    }
    controlled(&mut site, END - 1);
    for (i, clients) in [1, 8, 32].into_iter().enumerate() {
        let end = END + i as i64;
        let key = hold(&site, &format!("old{clients}"), Some(end));
        for &person in &people[..clients] {
            let (code, seen) = site.ask(person, "GET", &format!("/seats/{key}"), &Value::Null);
            assert_eq!((code, &seen["version"]), (200, &json!(1)), "{seen}");
        }
        contenders(&mut site, &key, &people[..clients], end, Race::Cross);
        contenders(&mut site, &key, &people[..clients], end, Race::Book);
    }
    audit(&mut site);
}

// An earlier reading would revive the hold in the still-current ledger row.
// Both the GET and the attempted confirmation must fail closed, and the log
// must distinguish a rollback from a clock too far from the service's clock.
fn clock_fault(site: &mut Site, key: &str, difference: i64, reason: &str) -> Value {
    let path = format!("/seats/{key}");
    let rows = site.app.space.one::<i64>(ROWS);
    let [reads, checks] = samples(&mut site.app.space);
    at(&mut site.app.space, END + difference);
    let start = Instant::now();
    site.denied("editor", "GET", &path, Value::Null);
    site.denied("editor", "POST", &format!("{path}/confirm"), json!({"id":"late","version":1}));
    let elapsed = start.elapsed();
    let [after, final_checks] = samples(&mut site.app.space);
    assert!(after >= reads + 2);
    assert_eq!(final_checks, checks);
    let log = fs::read_to_string(site.app.told.as_ref().unwrap()).unwrap();
    let events = log.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|event| event["event"] == "database_clock" && event["why"] == reason)
        .count();
    assert!(events >= 2, "{reason}: {log}");
    at(&mut site.app.space, END);
    visible(site, key, 2, seat("Available", None, "old"));
    assert_eq!(site.app.space.one::<i64>(ROWS), rows);
    json!({
        "trial":"M4", "offset_seconds":difference, "why":reason, "diagnostics":events,
        "requests_refused":2, "elapsed_us":elapsed.as_micros(), "clock_reads":after - reads,
        "history_rows":rows, "recovered_version":2
    })
}

#[test]
#[ignore = "M4 compares an earlier reading with a fresh host's first skewed reading"]
fn m4_clock_discontinuities() {
    let mut site = shop();
    controlled(&mut site, END - 1);
    let key = hold(&site, "old", Some(END));
    at(&mut site.app.space, END);
    visible(&site, &key, 2, seat("Available", None, "old"));
    println!("{}", clock_fault(&mut site, &key, -10, "backward"));

    // This host has never seen the later sample. Only the skew guard can help.
    remove_clock(&mut site.app.space);
    controlled(&mut site, END - 120);
    println!("{}", clock_fault(&mut site, &key, -120, "skew"));
    site.done("editor", "POST", &format!("/seats/{key}/book"), book("new", 2, END + 30));
    committed_pair(&mut site.app.space);
    audit(&mut site);
}

// Both clocks straddle the end. The operator is 300 ms ahead of PostgreSQL,
// well within tolerance. Only PostgreSQL may decide the second of expiry.
fn fast_operator(site: &Site, end: i64, cursor: i64) {
    let expire = || site.app.command(&["people", "expire", "seat"]);
    let database = format!("SELECT {}::bigint", end * 1_000_000 - 150_000);
    let local = format!("people_wall() -> {}.", end * 1_000_000 + 150_000);
    let mut command = patched(site, expire(), &[(LAST, &database), (WALL, &local)]);
    let result = site.app.ok(command.args(["--limit", "2"]), None);
    assert_eq!(result, json!({"checked":2,"expired":0,"next":cursor}));

    // A two-minute lead is outside tolerance even on the first reading.
    let ahead = "people_wall() -> erlang:system_time(microsecond) + 120000000.";
    let mut command = patched(site, expire(), &[(WALL, ahead)]);
    site.app.refused(&mut command, "P430", "PostgreSQL time");
}

// Terminate only the deployment session belonging to this disposable
// namespace, once PostgreSQL says it is waiting on our own seat lock.
fn interrupt_operator(site: &mut Site, cursor: i64) {
    let mut blocker = block(site);
    let pid: i32 = blocker.query_one("SELECT pg_backend_pid()", &[]).unwrap().get(0);
    let mut child = site.app.command(&["people", "expire", "seat"])
        .args(["--after", &cursor.to_string(), "--limit", "2"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().unwrap();
    let space = &mut site.app.space;
    let interrupt = format!(
        "SELECT (SELECT pg_terminate_backend(pid) FROM pg_stat_activity
            WHERE usename='deploy_{}' AND wait_event_type='Lock'
              AND {pid}=ANY(pg_blocking_pids(pid)))", space.ns
    );
    let start = Instant::now();
    let stopped = loop {
        if let Some(sent) = space.one::<Option<bool>>(&interrupt) {
            break sent;
        }
        if child.try_wait().unwrap().is_some() || start.elapsed() >= WAIT {
            break false;
        }
        thread::sleep(Duration::from_millis(10));
    };
    blocker.batch_execute("COMMIT").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(stopped && !out.status.success() && out.stdout.is_empty(), "{out:?}");
}

#[test]
fn the_operator_expires_only_the_seats_in_each_batch() {
    let mut site = shop();
    // Create holds in the past. After the clock controls, the operator
    // and the host that checks each batch use the actual PostgreSQL clock.
    let now = site.app.space.one::<i64>("SELECT floor(extract(epoch FROM clock_timestamp()))::bigint");
    clocks(&mut site, now - 60, now - 60, None);
    let first = hold(&site, "first", Some(now - 30));
    let first_seq = site.app.space.one::<i64>("SELECT max(seq) FROM $S.records");
    let open = hold(&site, "indefinite", None);
    let cursor = site.app.space.one::<i64>("SELECT max(seq) FROM $S.records");
    let future = hold(&site, "future", Some(now + 3600));
    let last = hold(&site, "last", Some(now - 10));
    remove_clock(&mut site.app.space);
    site.host = site.app.serve();

    // The operator cannot rely on the person who created the hold.
    let revoke = json!({"person":"editor","role":"none"});
    let (status, answer) = site.ask("owner", "POST", "/shops/main/people", &revoke);
    assert_eq!((status, &answer["role"]), (200, &json!("none")), "{answer}");
    site.denied("editor", "GET", &format!("/seats/{first}"), Value::Null);
    let before = site.app.space.one::<i64>(ROWS);
    fast_operator(&site, now - 30, cursor);
    assert_eq!(site.app.space.one::<i64>(ROWS), before);
    let expire = |site: &Site, options: &[&str]| {
        site.app.ok(site.app.command(&["people", "expire", "seat"]).args(options), None)
    };
    site.app.refused(&mut site.app.command(&["people", "expire", "shop"]), "P430", "deadline.at");
    for limit in ["0", "101"] {
        let mut command = site.app.command(&["people", "expire", "seat"]);
        let (ok, _, why) = site.app.told(command.args(["--limit", limit]), None);
        assert!(!ok && why.contains("--limit"), "{why}");
    }
    visible_to(&site, "owner", &first, 2, seat("Available", None, "first"));
    visible_to(&site, "owner", &last, 2, seat("Available", None, "last"));
    assert_eq!(site.app.space.one::<i64>(ROWS), before);
    assert_eq!(expire(&site, &["--limit","2"]), json!({"checked":2,"expired":1,"next":cursor}));
    assert_eq!(site.app.space.one::<i64>(ROWS), before + 1);
    // Inspect the actual stored rows. Effective reads alone would pass even
    // if the command had stored the wrong seat's expiry in the first batch.
    let saved = "SELECT count(*) FROM $S.ledger l JOIN $S.records r USING(entity_key)
                 WHERE l.revision=2 AND r.seq = ";
    assert_eq!(site.app.space.one::<i64>(&format!("{saved}{first_seq}")), 1);
    interrupt_operator(&mut site, cursor);
    assert_eq!(site.app.space.one::<i64>(ROWS), before + 1);
    assert_eq!(expire(&site, &["--after",&cursor.to_string(),"--limit","2"]),
        json!({"checked":2,"expired":1,"next":null}));
    assert_eq!(expire(&site, &[]), json!({"checked":4,"expired":0,"next":null}));
    assert_eq!(site.app.space.one::<i64>(ROWS), before + 2);
    visible_to(&site, "owner", &first, 2, seat("Available", None, "first"));
    visible_to(&site, "owner", &last, 2, seat("Available", None, "last"));
    visible_to(&site, "owner", &open, 1, seat("Held", None, "indefinite"));
    visible_to(&site, "owner", &future, 1, seat("Held", Some(now + 3600), "future"));
    site.done("owner", "POST", &format!("/seats/{first}/book"), book("new", 2, now + 3600));
    // The operation has an input. Its receipt uses the caller's key, but
    // none of the fields do. The operator must still see the new hold.
    assert_eq!(expire(&site, &[]), json!({"checked":4,"expired":0,"next":null}));
    visible_to(&site, "owner", &first, 3, seat("Held", Some(now + 3600), "new"));
    assert_eq!(site.app.space.one::<i64>(ROWS), before + 3);
    deep_audit(&mut site);
}

mod acceptance;
mod repairs;
