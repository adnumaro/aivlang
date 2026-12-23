//! Check project-local serialization, atomic rollback and additive record upgrades.
use super::*;
use std::collections::BTreeSet;
use std::sync::Barrier;

const CREATED: i64 = 1234;

// Check the actual committed history independently of the HTTP projection.
fn ledger(f: &mut Fixture, expected: i64) {
    let sql = format!(
        "SELECT count(*), bool_and(position('private-content-marker'::bytea IN frame)=0)
         FROM aiv_tx_{}.ledger",
        f.ns
    );
    let row = f.admin.query_one(&sql, &[]).unwrap();
    assert_eq!(row.get::<_, i64>(0), expected);
    assert!(row.get::<_, bool>(1));
}

pub(super) fn request_status(
    url: &str,
    token: &str,
    method: &str,
    path: &str,
    body: &str,
) -> (u16, Value) {
    // The losing request ID is deliberately unknown until all clients return.
    let mut socket = TcpStream::connect(url).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    write!(socket, "{method} {path} HTTP/1.1\r\nHost: {url}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    assert!(!response.contains(token));
    let (headers, text) = response.split_once("\r\n\r\n").unwrap();
    let code = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, serde_json::from_str(text).unwrap())
}

#[test]
fn ten_concurrent_creates_compete_for_ten_then_nine_slots() {
    let mut f = Fixture::new();
    let (project, _) = records(&f);
    let hosts = [launch(&f, &project, CREATED), launch(&f, &project, CREATED)];
    let [a, b] = hosts.each_ref().map(|h| h.address.as_str());
    let mut rows = 0;
    for (project_key, capacity) in [("a", 10), ("b", 9)] {
        let path = format!("/projects/{project_key}/tasks");
        parent(a, &f, project_key, 0, capacity, false);
        rows += 1;
        let gate = Barrier::new(10);
        let bodies: Vec<_> = (0..10)
            .map(|i| {
                json!({
                    "id":format!("slot{i}"),"input":{"title":format!("{PRIVATE}{i}")}
                })
                .to_string()
            })
            .collect();
        let outcomes = thread::scope(|s| {
            let jobs: Vec<_> = bodies
                .iter()
                .enumerate()
                .map(|(i, body)| {
                    let (gate, path, token) = (&gate, &path, &f.editor);
                    s.spawn(move || {
                        gate.wait();
                        request_status([a, b][i % 2], token, "POST", path, body)
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|j| j.join().unwrap())
                .collect::<Vec<_>>()
        });
        let mut positions = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let mut losers = Vec::new();
        for (i, (status, reply)) in outcomes.into_iter().enumerate() {
            if status == 403 {
                assert_eq!(reply, json!({"error":"denied"}));
                losers.push(&bodies[i]);
                continue;
            }
            assert_eq!(status, 200);
            assert_eq!(reply["commit"], true);
            assert_eq!(reply["id"], format!("slot{i}"));
            assert_eq!(reply["created"], CREATED);
            assert_eq!(reply["version"], 1);
            let key = reply["key"].as_str().unwrap();
            assert!(keys.insert(key.to_owned()));
            assert!(positions.insert(reply["position"].as_i64().unwrap()));
            let peer = [b, a][i % 2];
            assert_eq!(
                request(peer, &f.editor, "POST", &path, &bodies[i], 200),
                reply
            );
            let row = request(peer, &f.owner, "GET", &format!("{path}/{key}"), "", 200);
            assert_eq!(row["position"], reply["position"]);
            assert_eq!(row["value"]["title"], format!("{PRIVATE}{i}"));
        }
        assert_eq!(positions, (1..=capacity).collect());
        assert_eq!(losers.len() as i64, 10 - capacity);
        rows += 3 * capacity;
        ledger(&mut f, rows);
        for body in losers {
            request(b, &f.editor, "POST", &path, body, 403);
            parent(b, &f, project_key, 1, capacity + 1, false);
            let receipt = request(a, &f.editor, "POST", &path, body, 200);
            assert_eq!(receipt["position"], capacity + 1);
            rows += 4;
            ledger(&mut f, rows);
        }
    }
}

fn seed(url: &str, f: &Fixture, start: usize, n: usize) -> (String, Value) {
    let items = (start..start + n)
        .map(|i| json!({"title":format!("{PRIVATE}{i}")}))
        .collect::<Vec<_>>();
    let body = json!({"id":format!("seed{start}"),"items":items}).to_string();
    let receipt = request(url, &f.editor, "POST", TASKS, &body, 200);
    assert_eq!(receipt["commit"], true);
    assert_eq!(receipt["id"], format!("seed{start}"));
    let rows = receipt["items"].as_array().unwrap();
    assert_eq!(rows.len(), n);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["created"], CREATED);
        assert_eq!(row["position"], start + i + 1);
        assert_eq!(row["version"], 1);
    }
    (body, receipt)
}

fn read(url: &str, token: &str, key: &str) -> Value {
    request(url, token, "GET", &format!("{TASKS}/{key}"), "", 200)
}

#[test]
fn three_hundred_edits_remain_invisible_at_the_halfway_failure() {
    let mut f = Fixture::new();
    let (project, _) = records(&f);
    let first = launch(&f, &project, CREATED);
    let peer = launch(&f, &project, CREATED);
    let (a, b) = (&first.address, &peer.address);
    parent(a, &f, "a", 0, 300, false);
    let (_, created) = seed(a, &f, 0, 300);
    let keys: Vec<_> = created["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["key"].as_str().unwrap())
        .collect();
    let edits = keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            json!({
                "key":key,"version":1,"input":{"title":format!("edited{i}")}
            })
        })
        .collect::<Vec<_>>();
    let body = json!({"id":"change","items":edits});
    let path = format!("{TASKS}/edit");
    ledger(&mut f, 303);
    // Pause only the disposable fixture after its 150th successful INSERT.
    // The next item's empty title will be rejected by the actual Aiv rule.
    let schema = format!("aiv_tx_{}", f.ns);
    f.admin
        .batch_execute(&format!(
            "CREATE FUNCTION {schema}.pause_batch() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF (SELECT count(*) FROM {schema}.ledger WHERE revision=2) = 150 THEN
             PERFORM pg_advisory_xact_lock(1095325208, hashtext('{schema}'));
           END IF;
           RETURN NEW;
         END $$;
         CREATE TRIGGER pause_batch AFTER INSERT ON {schema}.ledger
         FOR EACH ROW WHEN (NEW.revision=2) EXECUTE FUNCTION {schema}.pause_batch()"
        ))
        .unwrap();
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    lock.query_one(
        "SELECT pg_advisory_xact_lock(1095325208,hashtext($1))",
        &[&schema],
    )
    .unwrap();
    let mut bad = body.clone();
    bad["items"][150]["input"]["title"] = json!("");
    thread::scope(|scope| {
        let token = f.editor.clone();
        let pending = scope.spawn(move || {
            request(
                a,
                &token,
                "POST",
                &format!("{TASKS}/edit"),
                &bad.to_string(),
                403,
            )
        });
        blocked(
            &mut lock,
            "locktype='advisory' AND classid=1095325208 AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
        );
        ledger(&mut f, 303);
        for i in [0, 149, 150, 299] {
            let row = read(b, &f.owner, keys[i]);
            assert_eq!(row["version"], 1);
            assert_eq!(row["value"]["title"], format!("{PRIVATE}{i}"));
        }
        lock.commit().unwrap();
        pending.join().unwrap();
    });
    f.admin
        .batch_execute(&format!(
            "DROP TRIGGER pause_batch ON {schema}.ledger; DROP FUNCTION {schema}.pause_batch()"
        ))
        .unwrap();
    ledger(&mut f, 303);
    for (i, key) in keys.iter().enumerate() {
        let row = read(b, &f.owner, key);
        assert_eq!(row["version"], 1);
        assert_eq!(row["value"]["title"], format!("{PRIVATE}{i}"));
    }
    // The failed request did not consume its ID or any child revision.
    let receipt = request(b, &f.editor, "POST", &path, &body.to_string(), 200);
    assert_eq!(receipt["items"].as_array().unwrap().len(), 300);
    assert_eq!(
        request(a, &f.editor, "POST", &path, &body.to_string(), 200),
        receipt
    );
    ledger(&mut f, 604);
    for (i, key) in keys.iter().enumerate() {
        let row = read(a, &f.owner, key);
        assert_eq!(row["version"], 2);
        assert_eq!(row["value"]["title"], format!("edited{i}"));
    }
}

const RECORDS: usize = 10_000;
const GROUP: usize = 250;
const SAMPLES: usize = 32;

// No other client touches this fixture. Wait until PostgreSQL has published
// the last INSERTs before comparing work, independently of request latency.
fn activity(f: &mut Fixture, committed: i64) -> [i64; 3] {
    let start = Instant::now();
    loop {
        let row = f
            .admin
            .query_one(
                "SELECT n_tup_ins, seq_tup_read, idx_scan, idx_tup_fetch
            FROM pg_stat_user_tables WHERE schemaname=$1 AND relname='ledger'",
                &[&format!("aiv_tx_{}", f.ns)],
            )
            .unwrap();
        let observed: i64 = row.get(0);
        if observed == committed {
            return [row.get(1), row.get(2), row.get(3)];
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "PostgreSQL stats saw {observed} inserts, expected {committed}"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

// Measure exactly the same 32 keys twice. Each write changes one record
// and adds its receipt. Keep monitoring and seed traffic outside the window.
fn sample(
    f: &mut Fixture,
    path: &Path,
    keys: &[String],
    version: i64,
    history: &mut i64,
) -> [i64; 3] {
    f.admin
        .batch_execute(&format!("ANALYZE aiv_tx_{}.ledger", f.ns))
        .unwrap();
    let before = activity(f, *history);
    let host = launch(f, path, CREATED);
    let mut latency = Vec::new();
    for (i, key) in keys.iter().take(SAMPLES).enumerate() {
        let request_path = format!("{TASKS}/{key}/edit");
        let body = json!({"id":format!("probe{version}_{i}"),"version":version,
            "input":{"title":format!("probe{version}_{i}")}})
        .to_string();
        let start = Instant::now();
        let reply = request(&host.address, &f.editor, "POST", &request_path, &body, 200);
        latency.push(start.elapsed().as_micros());
        assert_eq!(reply["key"], *key);
        assert_eq!(reply["version"], version + 1);
        *history += 2;
    }
    drop(host);
    latency.sort_unstable();
    let after = activity(f, *history);
    let work = std::array::from_fn(|i| after[i] - before[i]);
    eprintln!(
        "{} records, {SAMPLES} edits, HTTP p50={} us p95={} us, sequential tuples={}, index scans={}, fetched tuples={}",
        keys.len(),
        latency[(SAMPLES - 1) / 2],
        latency[(95 * SAMPLES).div_ceil(100) - 1],
        work[0],
        work[1],
        work[2]
    );
    assert_eq!(work[0], 0);
    assert!(work[1] > 0 && work[2] > 0);
    work
}

pub(super) fn upgrade(f: &Fixture, path: &Path, prior: &Value) {
    for (file, from, to) in [
        (
            "src/domain.aivl",
            "approved Bool)",
            "approved Bool, note Result(String, Nil), priority Int)",
        ),
        (
            "src/project.aivl",
            "Task(title: input.title, approved: False)",
            "Task(title: input.title, approved: False, note: Error(Nil), priority: 3)",
        ),
        (
            "aiv.toml",
            "[web.records.tasks]",
            "[web.records.tasks]\nnullable = ['note']\ndefaults = { priority = 3 }",
        ),
    ] {
        let file = path.join(file);
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches(from).count(), 1);
        fs::write(file, text.replace(from, to)).unwrap();
    }
    let next = output(
        Command::new(KIT).arg("inspect").arg(path).arg("--json"),
        true,
    );
    assert_eq!(
        next["transaction"]["namespace_shape"],
        prior["transaction"]["namespace_shape"]
    );
    assert_ne!(next["access"]["policy"], prior["access"]["policy"]);
    assert_eq!(next["access"]["sql_plaintext"], json!([]));
    f.directory(&next, 0, &[], false);
    f.activate(path, 1);
}

fn verify_all(host: &Host, token: &str, keys: &[String], edited: bool) {
    thread::scope(|s| {
        for lane in 0..4 {
            s.spawn(move || {
                for i in (lane..keys.len()).step_by(4) {
                    let key = &keys[i];
                    let title = if edited {
                        format!("final{i}")
                    } else if i < SAMPLES {
                        format!("probe2_{i}")
                    } else {
                        format!("{PRIVATE}{i}")
                    };
                    let old = if i < SAMPLES { 3 } else { 1 };
                    let expected = json!({"key":key, "version":old+i32::from(edited),
                        "position":i+1, "created":CREATED,
                        "value":{"title":title,"approved":false,"note":null,"priority":3}});
                    assert_eq!(read(&host.address, token, key), expected);
                }
            });
        }
    });
}

#[test]
#[ignore = "10,000 encrypted records and two full read passes on disposable PostgreSQL"]
fn ten_thousand_records_retain_values_and_receipts_after_additive_change() {
    let mut f = Fixture::new();
    let (project, policy) = records(&f);
    let mut keys = Vec::new();
    let mut batches = Vec::new();
    let mut work = Vec::new();
    let mut history = 0_i64;
    let start = Instant::now();
    for (limit, version) in [(500, 1), (RECORDS, 2)] {
        let host = launch(&f, &project, CREATED);
        if keys.is_empty() {
            parent(&host.address, &f, "a", 0, RECORDS as i64, false);
            history += 1;
        }
        while keys.len() < limit {
            let (body, receipt) = seed(&host.address, &f, keys.len(), GROUP);
            keys.extend(
                receipt["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["key"].as_str().unwrap().to_owned()),
            );
            batches.push((body, receipt));
            history += GROUP as i64 + 2; // each child, one counter, one receipt
        }
        drop(host);
        assert_eq!(keys.len(), limit);
        assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), limit);
        work.push(sample(&mut f, &project, &keys, version, &mut history));
    }
    assert_eq!(work[0], work[1]);
    ledger(&mut f, history);
    let seeded = start.elapsed();
    upgrade(&f, &project, &policy);
    history += 1; // Namespace-wide adoption of the additive defaults.
    ledger(&mut f, history);
    let host = launch(&f, &project, CREATED + 1);
    let upgraded = start.elapsed();
    verify_all(&host, &f.editor, &keys, false);
    let read_back = start.elapsed();
    for (chunk, group) in keys.chunks(GROUP).enumerate() {
        let edits=group.iter().enumerate().map(|(offset,key)| {
            let i=chunk*GROUP+offset;
            json!({"key":key,"version":if i<SAMPLES {3} else {1},"input":{"title":format!("final{i}")}})
        }).collect::<Vec<_>>();
        let body = json!({"id":format!("final{chunk}"),"items":edits});
        let receipt = request(
            &host.address,
            &f.editor,
            "POST",
            &format!("{TASKS}/edit"),
            &body.to_string(),
            200,
        );
        assert_eq!(receipt["items"].as_array().unwrap().len(), GROUP);
        history += GROUP as i64 + 1; // each changed child and one receipt
    }
    let changed = start.elapsed();
    verify_all(&host, &f.owner, &keys, true);
    let verified = start.elapsed();
    ledger(&mut f, history);
    for (body, receipt) in &batches {
        assert_eq!(
            request(&host.address, &f.editor, "POST", TASKS, body, 200),
            *receipt
        );
    }
    ledger(&mut f, history);
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["history_rows"], history);
    eprintln!(
        "{RECORDS} records, {} original batch receipts, {history} frames, seed+sample={seeded:?} upgrade+start={:?} first GETs={:?} edits={:?} second GETs={:?} replay+audit={:?}",
        batches.len(),
        upgraded - seeded,
        read_back - upgraded,
        changed - read_back,
        verified - changed,
        start.elapsed() - verified
    );
}
