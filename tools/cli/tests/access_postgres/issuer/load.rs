//! Observe publication under a real revocation queue and a separate issuer
//! outage. Group requests by database ordering, independent of HTTP reply order.
use super::*;
use std::sync::Barrier;

const CLIENTS: usize = 4;
const BURST: usize = 24;

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Accepted,
    Denied,
    Failed,
}

type Sample = (Outcome, u64);

struct Traffic<'a> {
    hosts: [&'a str; 2],
    editor: &'a str,
}

impl Traffic<'_> {
    fn attempt(&self, host: &str, key: &str) -> Sample {
        let request = publish(key);
        let receipt = json!({"commit":true, "id":request["id"], "key":key, "version":2});
        // The shared HTTP helper asserts on a broken transport. Keep the
        // attempt in the sample and fail after reporting the whole burst.
        let sent = Instant::now();
        let response = std::panic::catch_unwind(|| exchange(host, self.editor, &request));
        let elapsed = sent.elapsed().as_micros() as u64;
        let result = response.ok().and_then(|(code, bytes)| {
            serde_json::from_slice::<Value>(&bytes)
                .ok()
                .map(|body| (code, body))
        });
        let outcome = match result {
            Some((200, body)) if body == receipt => Outcome::Accepted,
            Some((403, body)) if body == json!({"error":"denied"}) => Outcome::Denied,
            _ => Outcome::Failed,
        };
        (outcome, elapsed)
    }

    fn batch(&self, keys: &[String]) -> Vec<Sample> {
        let start = Barrier::new(CLIENTS);
        thread::scope(|scope| {
            let workers = (0..CLIENTS)
                .map(|lane| {
                    let host = self.hosts[lane % self.hosts.len()];
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        keys.iter()
                            .skip(lane)
                            .step_by(CLIENTS)
                            .map(|key| self.attempt(host, key))
                            .collect::<Vec<_>>()
                    })
                })
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .flat_map(|job| job.join().unwrap())
                .collect()
        })
    }
}

fn distribution(mut times: Vec<u64>) -> Value {
    times.sort_unstable();
    let p = |n: usize| times[(n * times.len()).div_ceil(100) - 1];
    json!({"n":times.len(),"p50_us":p(50),"p95_us":p(95),"max_us":p(100)})
}

fn results(phase: &str, samples: &[Sample]) -> Value {
    let count = |kind| samples.iter().filter(|(result, _)| *result == kind).count();
    json!({
        "phase":phase, "accepted":count(Outcome::Accepted),
        "denied":count(Outcome::Denied), "failed":count(Outcome::Failed),
        "http":distribution(samples.iter().map(|(_, time)| *time).collect())
    })
}

// Only count sessions actually queued behind every specified blocker.
// An expired SQL statement or a missing client invalidates the run.
fn waiters(
    tx: &mut postgres::Transaction<'_>,
    predicate: &str,
    blockers: &[i32],
    expected: usize,
) -> Vec<i32> {
    let sql = format!(
        "SELECT pid FROM pg_locks WHERE NOT granted AND waitstart IS NOT NULL
         AND pg_blocking_pids(pid) @> $1::integer[] AND {predicate}"
    );
    let start = Instant::now();
    loop {
        let rows = tx.query(&sql, &[&blockers]).unwrap();
        if rows.len() == expected {
            return rows.iter().map(|row| row.get(0)).collect();
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "expected {expected} blocked requests, observed {}",
            rows.len()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

// Snapshot ages immediately before release. These are lower bounds on the
// complete database waits. No cross-machine timestamp comparison is needed.
fn ages(tx: &mut postgres::Transaction<'_>, pids: &[i32]) -> Value {
    let rows = tx
        .query(
            "SELECT (extract(epoch FROM clock_timestamp()-waitstart)*1000000)::bigint
         FROM pg_locks WHERE NOT granted AND pid=ANY($1::integer[])",
            &[&pids],
        )
        .unwrap();
    assert_eq!(rows.len(), pids.len());
    distribution(
        rows.iter()
            .map(|row| u64::try_from(row.get::<_, i64>(0)).unwrap())
            .collect(),
    )
}

fn keys(prefix: &str, count: usize) -> Vec<String> {
    (0..count).map(|i| format!("{prefix}{i}")).collect()
}

#[test]
#[ignore = "requires AIV_TEST_ISSUER, a disposable PostgreSQL 19 primary and the Kit driver"]
fn publication_cutoff_under_load() {
    use Outcome::{Accepted, Denied};

    let mut f = Fixture::new();
    f.root = tempfile::tempdir_in("/tmp").unwrap();
    let (project, policy) = f.generate(2);
    let mut issuer = Issuer::new(&f);
    issuer.deploy(&f, &project, true);

    let active = keys("active", BURST);
    let leading = keys("leading", CLIENTS);
    let revoked = keys("revoked", CLIENTS + BURST);
    let outage = keys("outage", CLIENTS + BURST);
    let all = [&active, &leading, &revoked, &outage].into_iter().flatten();
    let mut snapshot = enrollment(&f, &issuer, &policy);
    snapshot["records"] = json!({});
    for key in all.clone() {
        snapshot["records"][key] = json!({
            "owner":"alice","members":[],"editors":["bob","cam","dan"],
            "revision":1,"approvals":["cam","dan"]
        });
    }
    issuer.issue(&snapshot, true);
    issuer.start();
    f.replace_directory(&snapshot);
    f.activate(&project, 0);
    let cli = f.start(&project);
    let bundle = packaged(&f, &project);
    let editor = f.editor.clone();
    let traffic = Traffic {
        hosts: [&cli.address, &bundle.address],
        editor: &editor,
    };
    let drafts = all.clone().count() as i64;
    for (i, key) in all.enumerate() {
        let reply = post(traffic.hosts[i % 2], &f.owner, &draft(key), 200);
        assert_eq!(reply["version"], 1);
    }
    assert_eq!(f.count(), drafts);
    let mut attempts = Vec::new();
    let mut report = |phase: &str, samples: Vec<Sample>, expected: Outcome| {
        println!("{}", results(phase, &samples));
        assert!(
            samples.iter().all(|(outcome, _)| *outcome == expected),
            "unexpected outcome in {phase}"
        );
        attempts.extend(samples);
    };
    // Keep each JSON record separate from the test harness prefix.
    println!();
    report("active", traffic.batch(&active), Accepted);
    assert_eq!(f.count(), drafts + active.len() as i64);

    let schema = format!("aiv_tx_{}", f.ns);
    let insert = format!("relation='{schema}.ledger'::regclass AND mode='RowExclusiveLock'");
    let mut barrier = Client::connect(&f.admin_url, NoTls).unwrap();
    let blocker = barrier
        .query_one("SELECT pg_backend_pid()", &[])
        .unwrap()
        .get::<_, i32>(0);

    // All four leading requests hold a shared issuer lock. The revoker
    // must wait for them, and four more requests must wait for the revoker.
    let mut lock = ledger_barrier(&mut barrier, &schema);
    let change = issuer.command("revoke");
    thread::scope(|scope| {
        let early = scope.spawn(|| traffic.batch(&leading));
        let writers = waiters(&mut lock, &insert, &[blocker], CLIENTS);
        let revoke_job = scope.spawn(move || revoke(change, 1));
        let operator = waiters(
            &mut lock,
            &format!("locktype='advisory' AND classid={LOCK} AND mode='ExclusiveLock'"),
            &writers,
            1,
        );
        let late = scope.spawn(|| traffic.batch(&revoked[..CLIENTS]));
        let waiting = waiters(
            &mut lock,
            &format!("locktype='advisory' AND classid={LOCK} AND mode='ShareLock'"),
            &operator,
            CLIENTS,
        );
        let queue = json!({
            "writers":ages(&mut lock,&writers), "revoker":ages(&mut lock,&operator),
            "behind_revoker":ages(&mut lock,&waiting)
        });
        lock.commit().unwrap();
        let elapsed = revoke_job.join().unwrap();
        println!(
            "{}",
            json!({"queue_age":queue, "revoke_us":elapsed.as_micros()})
        );
        report("before_revoker", early.join().unwrap(), Accepted);
        report("behind_revoker", late.join().unwrap(), Denied);
    });
    let committed = drafts + (active.len() + leading.len()) as i64;
    assert_eq!(f.count(), committed);
    // The local operator and file remain unchanged across serial 2.
    report("revoked", traffic.batch(&revoked[CLIENTS..]), Denied);
    assert_eq!(f.count(), committed);
    snapshot["issuer"]["serial"] = json!(3);
    issuer.issue(&snapshot, true);
    report("stale_at_3", traffic.batch(&revoked[..CLIENTS]), Denied);
    assert_eq!(f.count(), committed);
    f.replace_directory(&snapshot);
    f.activate(&project, 1);
    report("resumed_at_3", traffic.batch(&revoked), Accepted);
    let committed = committed + revoked.len() as i64;
    assert_eq!(f.count(), committed);

    // Independently cut the socket while the authority is still enabled.
    // A cached admission must not survive the final confirmation.
    let mut lock = ledger_barrier(&mut barrier, &schema);
    thread::scope(|scope| {
        let pending = scope.spawn(|| traffic.batch(&outage[..CLIENTS]));
        let writers = waiters(&mut lock, &insert, &[blocker], CLIENTS);
        let queue = ages(&mut lock, &writers);
        issuer.stop();
        lock.commit().unwrap();
        println!("{}", json!({"queue_age":{"interrupted_writers":queue}}));
        report("interrupted", pending.join().unwrap(), Denied);
    });
    assert_eq!(f.count(), committed);
    report("disconnected", traffic.batch(&outage[CLIENTS..]), Denied);
    assert_eq!(f.count(), committed);

    // Use the same keys and request IDs for every retry after recovery.
    snapshot["issuer"]["serial"] = json!(4);
    issuer.issue(&snapshot, true);
    issuer.start();
    report("stale_at_4", traffic.batch(&outage[..CLIENTS]), Denied);
    assert_eq!(f.count(), committed);
    f.replace_directory(&snapshot);
    f.activate(&project, 2);
    report("resumed_at_4", traffic.batch(&outage), Accepted);
    assert_eq!(f.count(), 2 * drafts);
    // Each retry must produce one new revision for its own document.
    let pairs: i64 = f
        .admin
        .query_one(
            &format!(
                "SELECT count(*) FROM (
            SELECT entity_key FROM {schema}.ledger GROUP BY entity_key
            HAVING array_agg(revision ORDER BY revision)=ARRAY[1,2]::bigint[]
        ) AS complete"
            ),
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(pairs, drafts);
    let audit = output(
        f.cli(&project, "audit")
            .args(["--deep", "--active", "--json"])
            .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
        true,
    );
    assert_eq!(audit["active_directory_match"], true);
    assert_eq!(audit["grants"], json!({"enabled":true,"epoch":3}));
    assert_eq!(audit["history_rows"], 2 * drafts);
    let totals = results("total", &attempts);
    println!("{totals}");
    assert_eq!(totals["accepted"], drafts);
    assert_eq!(totals["denied"], revoked.len() + outage.len() + 2 * CLIENTS);
    println!(
        "{}",
        json!({"drafts":drafts,"revision_pairs":pairs,"history_rows":audit["history_rows"]})
    );
}
