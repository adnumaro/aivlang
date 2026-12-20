//! Exercise real lock interleavings against two HTTP hosts sharing one database.
use super::super::collaboration::Events;
use super::*;

const ROOM: &str = "/projects/a/flows/main/presence";

#[test]
fn one_blocked_flow_does_not_stop_a_sibling_and_its_room_stays_at_its_own_revision() {
    let mut f = Fixture::new();
    let (project, mut grants) = documents(&f);
    let left = f.start(&project);
    let right = f.start(&project);
    let (a, b) = (&left.address, &right.address);
    init(&f, a, "a");
    let mut main = flow("main");
    main["changes"][1]["put"]["text"] = json!("x".repeat(8192));
    write(a, &f.editor, MAIN, &main, 200);
    write(b, &f.editor, SIDE, &flow("side"), 200);

    let mut stream = Events::open(b, &f.member);
    let mut snapshot = read(a, &f.member, ROOM);
    assert_eq!(snapshot["version"], 1);
    stream.expect(&snapshot);

    // Locate the only large entity without knowing any plaintext SQL key.
    // Hold its actual advisory lock until the other write has committed.
    let index: Vec<u8> = f
        .admin
        .query_one(
            &format!(
                "SELECT entity_key FROM aiv_tx_{}.ledger WHERE octet_length(frame) > 8192",
                f.ns
            ),
            &[],
        )
        .unwrap()
        .get(0);
    let id = i32::from_be_bytes(index[..4].try_into().unwrap());
    let mut lock = f.admin.transaction().unwrap();
    lock.query_one("SELECT pg_advisory_xact_lock(1095325202, $1)", &[&id])
        .unwrap();
    let main_edit = edit("parallel", 1, json!({"text":"First"}));
    let side_edit = edit("parallel", 1, json!({"text":"Second"}));
    let editor = f.editor.as_str();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| write(a, editor, MAIN, &main_edit, 200));
        blocked(
            &mut lock,
            "classid=1095325202 AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
        );
        let start = Instant::now();
        let other = write(b, editor, SIDE, &side_edit, 200);
        assert_eq!(other["version"], 2);
        eprintln!(
            "Independent sibling write completed in {} ms with the first document locked",
            start.elapsed().as_millis()
        );
        assert_eq!(read(b, &f.member, MAIN)["version"], 1);
        assert_eq!(read(a, &f.member, ROOM), snapshot);
        assert!(!waiting.is_finished());
        lock.commit().unwrap();
        assert_eq!(waiting.join().unwrap()["version"], 2);
    });

    snapshot["version"] = json!(2);
    stream.expect(&snapshot);
    let cursor = json!({"x":17,"y":23});
    let peer = request(
        a,
        editor,
        "POST",
        ROOM,
        &json!({"cursor":cursor}).to_string(),
        200,
    );
    snapshot["peers"] = json!([{"peer":peer["peer"],"cursor":cursor}]);
    stream.expect(&snapshot);
    assert_eq!(
        read(b, &f.member, "/projects/a/flows/side/presence")["peers"],
        json!([])
    );
    assert_eq!(
        read(b, &f.member, MAIN)["value"]["nodes"][0]["text"],
        "First"
    );
    assert_eq!(
        read(a, &f.member, SIDE)["value"]["nodes"][0]["text"],
        "Second"
    );

    // More than the edit window on another document must leave this room
    // and its pending changes intact.
    for version in 2..20 {
        let body = edit(
            &format!("t{version}"),
            version,
            json!({"text":format!("side {version}")}),
        );
        write(b, editor, SIDE, &body, 200);
    }
    let next = edit("change", 2, json!({"text":"Still here"}));
    write(a, editor, MAIN, &next, 200);
    snapshot["version"] = json!(3);
    stream.expect(&snapshot);
    assert_eq!(read(b, &f.member, ROOT)["version"], 1);
    grants["records"]["a"]["members"] = json!([]);
    f.replace_directory(&grants);
    f.activate(&project, 1);
    write(
        a,
        editor,
        MAIN,
        &edit("late", 3, json!({"text":"Later"})),
        200,
    );
    stream.expect_closed();
    request(b, &f.member, "GET", ROOM, "", 403);
    request(a, &f.member, "GET", MAIN, "", 403);
}

// Hold the winning write at its first INSERT. The competing host must
// already be waiting on the same target lock before we allow that INSERT.
// The second check must use a fresh database snapshot after acquiring it.
fn race(f: &Fixture, first: (&str, &str, Value), second: (&str, &str, Value), expected: u16) {
    let mut admin = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = admin.transaction().unwrap();
    let table = format!("aiv_tx_{}.ledger", f.ns);
    lock.batch_execute(&format!("LOCK TABLE {table} IN SHARE MODE"))
        .unwrap();
    let (editor, owner) = (f.editor.as_str(), f.owner.as_str());
    thread::scope(|scope| {
        let first = scope.spawn(|| write(first.0, editor, first.1, &first.2, 200));
        let holder = blocked(
            &mut lock,
            &format!("relation='{table}'::regclass AND mode='RowExclusiveLock'"),
        );
        let second = scope.spawn(|| write(second.0, owner, second.1, &second.2, expected));
        blocked(
            &mut lock,
            &format!(
                "locktype='advisory' AND classid=1095325203 AND {holder}=ANY(pg_blocking_pids(pid))"
            ),
        );
        lock.commit().unwrap();
        first.join().unwrap();
        second.join().unwrap();
    });
}

#[test]
fn linking_and_deleting_a_sheet_serialize_in_both_orders_without_lost_reverse_links() {
    let f = Fixture::new();
    let (project, _) = documents(&f);
    let left = f.start(&project);
    let right = f.start(&project);
    let (a, b) = (&left.address, &right.address);
    init(&f, a, "a");
    write(a, &f.editor, MAIN, &flow("main"), 200);
    write(a, &f.editor, SIDE, &flow("side"), 200);
    write(b, &f.owner, CAPTAIN, &sheet("captain"), 200);
    let remove = json!({"id":"remove","version":1,"changes":[
        {"collection":"sheets","remove":"captain"}
    ]});
    let link = edit("link", 1, json!({"speaker":"captain"}));
    race(
        &f,
        (a, MAIN, link.clone()),
        (b, CAPTAIN, remove.clone()),
        403,
    );
    assert_eq!(read(b, &f.member, CAPTAIN_USES)["items"][0]["item"], "main");
    let unlink = edit("unlink", 2, json!({"speaker":null}));
    // Swapping the referencing flow without losing either index change.
    race(&f, (a, SIDE, link.clone()), (b, MAIN, unlink.clone()), 200);
    let uses = read(a, &f.member, CAPTAIN_USES);
    assert_eq!(uses["items"].as_array().unwrap().len(), 1);
    assert_eq!(uses["items"][0]["item"], "side");
    write(a, &f.editor, SIDE, &unlink, 200);
    assert_eq!(read(b, &f.member, CAPTAIN_USES)["items"], json!([]));
    let attach = edit("attach", 3, json!({"speaker":"captain"}));
    race(&f, (b, CAPTAIN, remove), (a, SIDE, attach), 403);
    request(a, &f.member, "GET", CAPTAIN, "", 404);
    let current = read(b, &f.member, SIDE);
    assert_eq!(current["version"], 3);
    assert_eq!(current["value"]["nodes"][0]["speaker"], Value::Null);
}

const WRITERS: usize = 8;

pub(super) fn parallel_edits(
    a: &str,
    b: &str,
    editor: &str,
    paths: &[String],
    base: i64,
    edits: i64,
) -> Duration {
    use std::sync::Barrier;
    let barrier = Barrier::new(paths.len());
    let start = Instant::now();
    thread::scope(|scope| {
        let ready = &barrier;
        for (i, path) in paths.iter().enumerate() {
            scope.spawn(move || {
                ready.wait();
                for v in base..base + edits {
                    let host = if (i as i64 + v) % 2 == 0 { a } else { b };
                    let body = edit(&format!("v{v}"), v, json!({"text":format!("room{i}-{v}")}));
                    assert_eq!(write(host, editor, path, &body, 200)["version"], v + 1);
                }
            });
        }
    });
    start.elapsed()
}

fn exercise_writers(rounds: &[(usize, i64)]) {
    let mut f = Fixture::new();
    let (project, _) = documents(&f);
    let left = f.start(&project);
    let right = f.start(&project);
    let (a, b) = (left.address.as_str(), right.address.as_str());
    init(&f, a, "a");
    write(a, &f.editor, CAPTAIN, &sheet("captain"), 200);
    let mut paths = Vec::new();
    for i in 0..WRITERS {
        let id = format!("room{i}");
        let mut batch = flow(&id);
        batch["changes"][1]["put"]["speaker"] = json!("captain");
        paths.push(format!("{FLOWS}/{id}"));
        write(b, &f.editor, &paths[i], &batch, 200);
    }
    let links = read(b, &f.member, CAPTAIN_USES);
    assert_eq!(links["items"].as_array().unwrap().len(), WRITERS);
    let rows = history_rows(&mut f);
    let mut version = 1;
    for &(hosts, edits) in rounds {
        let second = if hosts == 2 { b } else { a };
        let elapsed = parallel_edits(a, second, &f.editor, &paths, version, edits);
        eprintln!(
            "{WRITERS} parallel writers, {} edits, {hosts} HTTP host(s), {} ms",
            WRITERS as i64 * edits,
            elapsed.as_millis()
        );
        version += edits;
        for i in 0..WRITERS {
            let current = read(b, &f.member, &format!("{FLOWS}/room{i}"));
            assert_eq!(current["version"], version);
            assert_eq!(
                current["value"]["nodes"][0]["text"],
                format!("room{i}-{}", version - 1)
            );
        }
        assert_eq!(read(a, &f.member, CAPTAIN_USES), links);
        assert_eq!(read(b, &f.member, CAPTAIN)["version"], 1);
        assert_eq!(read(b, &f.member, ROOT)["version"], 1);
        assert_eq!(history_rows(&mut f) - rows, WRITERS as i64 * (version - 1));
    }
}

#[test]
fn eight_writers_advance_only_their_own_documents_even_with_one_shared_sheet() {
    exercise_writers(&[(2, 16)]);
}

#[test]
#[ignore = "Run on an idle disposable PostgreSQL instance for local routing observations"]
fn compare_routing_the_same_writers_to_one_or_two_hosts() {
    // Both listeners stay up throughout. Warm both pools, then alternate
    // the routing order. Check correctness after every measured round.
    let mut rounds = vec![(2, 8)];
    rounds.extend([1, 2, 2, 1, 2, 1, 1, 2].map(|count| (count, 32)));
    exercise_writers(&rounds);
}
