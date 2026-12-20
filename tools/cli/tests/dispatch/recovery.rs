//! A bounded producer and two real dispatch commands share the same growing
//! ledger. Only the interrupted process uses the test scheduler.
use super::*;

const ROUNDS: usize = 4;
const BATCH: usize = 260;
const INTERRUPTED: usize = 4;
const COMMITTED: usize = 4;
const BUDGET: usize = (BATCH - INTERRUPTED - COMMITTED) / 2;

// Sum RSS for direct children of the two Kit processes, which run the BEAM
// dispatchers. Sampling can miss peaks and shared pages can be counted twice.
// Neither the publisher nor PostgreSQL is included. No arguments are read.
fn sample_rss(parents: [u32; 2]) -> Option<u64> {
    let rows = Command::new("ps")
        .args(["-axo", "ppid=,rss="])
        .output()
        .ok()?;
    let mut rss = [0; 2];
    for row in std::str::from_utf8(&rows.stdout).ok()?.lines() {
        let mut fields = row.split_whitespace();
        let parent = fields.next()?.parse::<u32>().ok()?;
        if let Some(i) = parents.iter().position(|&p| p == parent) {
            rss[i] += fields.next()?.parse::<u64>().ok()?;
        }
    }
    (rss[0] > 0 && rss[1] > 0).then_some(rss[0] + rss[1])
}

fn compete(f: &Fixture) -> Value {
    let start = Instant::now();
    let mut children = [(); 2].map(|_| {
        f.run(&["--workers", "4", "--limit", &BUDGET.to_string()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    });
    let parents = children.each_ref().map(|c| c.id());
    let mut peak = None;
    let mut samples = 0;
    while children.iter_mut().any(|c| c.try_wait().unwrap().is_none()) {
        if start.elapsed() > Duration::from_secs(90) {
            for child in &mut children {
                let _ = child.kill();
                let _ = child.wait();
            }
            panic!("competing dispatch commands timed out");
        }
        if let Some(rss) = sample_rss(parents) {
            peak = peak.max(Some(rss));
            samples += 1;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let elapsed = start.elapsed();
    let scans = children.map(|c| {
        let out = f.checked_output(c.wait_with_output().unwrap(), true, false);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report["claims"], BUDGET);
        assert_eq!(report["staged"], 0);
        assert_eq!(report["worker_failures"], 0);
        report["scanned"].as_u64().unwrap()
    });
    json!({"pair_ms":elapsed.as_millis(),"scanned":scans,
        "claims_each":BUDGET,"paired_rss_samples":samples,"max_sampled_pair_child_rss_kib":peak})
}

// Capture the exact ticket set and first grants before allowing any retries.
// Keep this independent witness in the observer's session only.
fn snapshot(db: &mut Client) {
    let row = db
        .query_one(
            "WITH added AS (
             INSERT INTO expected
             SELECT j.ticket,j.owner,j.state,i.owner,i.received
             FROM jobs j LEFT JOIN inbox i USING(ticket)
             WHERE NOT EXISTS (SELECT FROM expected e WHERE e.ticket=j.ticket)
             RETURNING *
         )
         SELECT count(*),
             count(*) FILTER(WHERE state='active' AND first_owner IS NOT NULL AND received IS NULL),
             count(*) FILTER(WHERE state='sent' AND first_owner=recipient AND received IS NOT NULL),
             count(*) FILTER(WHERE state='pending' AND first_owner IS NULL AND received IS NULL)
         FROM added",
            &[],
        )
        .unwrap();
    for (i, n) in [BATCH, INTERRUPTED, COMMITTED, 2 * BUDGET]
        .into_iter()
        .enumerate()
    {
        assert_eq!(row.get::<_, i64>(i), n as i64);
    }
}

fn verify(db: &mut Client, round: usize) {
    let row = db.query_one(
        "SELECT (SELECT count(*) FROM jobs), (SELECT count(*) FROM inbox),
             (SELECT count(*) FROM ownership), (SELECT count(DISTINCT owner) FROM ownership),
             count(*)
         FROM expected e
         JOIN jobs j USING(ticket)
         JOIN inbox i ON i.ticket=j.ticket AND i.owner=j.owner
         JOIN ownership first ON first.ticket=j.ticket AND first.attempt=1
         JOIN ownership last ON last.ticket=j.ticket AND last.attempt=j.attempt AND last.owner=j.owner
         WHERE j.state='sent' AND j.expires IS NULL
             AND (e.first_owner IS NULL OR e.first_owner=first.owner)
             AND ((e.state='active' AND j.attempt=2 AND j.owner<>first.owner)
                 OR (e.state<>'active' AND j.attempt=1))
             AND (e.received IS NULL OR (e.recipient=i.owner AND e.received=i.received))",
        &[]).unwrap();
    let tickets = round * BATCH;
    let attempts = tickets + round * INTERRUPTED;
    for (i, n) in [tickets, tickets, attempts, attempts, tickets]
        .into_iter()
        .enumerate()
    {
        assert_eq!(row.get::<_, i64>(i), n as i64);
    }
    // Future waves and a final idle replay must preserve each prior receipt.
    db.execute(
        "UPDATE expected e SET recipient=i.owner,received=i.received
                FROM inbox i WHERE e.ticket=i.ticket AND e.received IS NULL",
        &[],
    )
    .unwrap();
}

pub(super) fn run() {
    let f = Fixture::new();
    f.install();
    let mut db = f.owner();
    db.batch_execute(
        "SET statement_timeout = '10s';
        CREATE TEMP TABLE expected(ticket bytea PRIMARY KEY, first_owner bytea,
            state text NOT NULL, recipient bytea, received timestamptz)",
    )
    .unwrap();
    let mut first_ack = f.publish_range(0..BATCH);
    let mut samples = Vec::new();
    for round in 1..=ROUNDS {
        let total = round * BATCH;
        let oldest = first_ack.elapsed();
        let stage = f.dispatch(&["--stage-only", "--limit", &BATCH.to_string()]);
        assert_eq!(stage["staged"], BATCH);
        assert_eq!(stage["pending"], BATCH);
        assert_eq!(stage["matched"], total);
        assert_eq!(stage["backlog"], 0);
        interrupt(&f, "partial");
        let killed = Instant::now();
        snapshot(&mut db);

        // Two fixed budgets leave four live jobs even when the interrupted
        // leases expire during the drains. Neither scan can stage a new batch.
        let (pair, next_ack) = thread::scope(|s| {
            let producer =
                (round < ROUNDS).then(|| s.spawn(|| f.publish_range(total..total + BATCH)));
            (compete(&f), producer.map(|p| p.join().unwrap()))
        });
        // Observe actual lease expiry in the database, without modifying it.
        while db
            .query_one(
                "SELECT EXISTS(SELECT FROM jobs WHERE state='active'
                AND expires>clock_timestamp())",
                &[],
            )
            .unwrap()
            .get::<_, bool>(0)
        {
            assert!(
                killed.elapsed() < Duration::from_secs(100),
                "leases did not expire"
            );
            thread::sleep(Duration::from_millis(20));
        }
        let tail = f.dispatch(&["--limit", &INTERRUPTED.to_string(), "--workers", "4"]);
        let recovered = killed.elapsed();
        let backlog = if next_ack.is_some() { BATCH } else { 0 };
        assert_eq!(tail["claims"], INTERRUPTED);
        assert_eq!(tail["worker_failures"], 0);
        assert_eq!(tail["staged"], 0);
        assert_eq!(tail["sent"], total);
        assert_eq!(tail["backlog"], backlog);
        let status = f.dispatch(&["--status"]);
        assert_eq!(status["scanned"], total + backlog + 1); // One draft, even on retry.
        assert_eq!(status["matched"], total + backlog);
        assert_eq!(status["backlog"], backlog);
        assert_eq!(status["sent"], total);
        assert_eq!(status["retries"], round * INTERRUPTED);
        for field in ["pending", "active", "expired", "cancelled", "dead"] {
            assert_eq!(status[field], 0, "{field}");
        }
        verify(&mut db, round);
        samples.push(json!({"round":round, "drain":pair,
            "oldest_unstaged_ack_before_stage_ms":oldest.as_millis(),
            "kill_to_tail_confirmation_ms":recovered.as_millis(),
            "unstaged_after":backlog,"sent":total,"retries":round*INTERRUPTED}));
        if let Some(next) = next_ack {
            first_ack = next;
        }
    }
    let replay = f.dispatch(&[]);
    assert_eq!(replay["staged"], 0);
    assert_eq!(replay["claims"], 0);
    assert_eq!(replay["sent"], ROUNDS * BATCH);
    verify(&mut db, ROUNDS);
    println!(
        "{}",
        json!({"process_kills":ROUNDS,"batch":BATCH,"interrupted_per_kill":INTERRUPTED,
        "committed_per_kill":COMMITTED,"attempts":ROUNDS*(BATCH+INTERRUPTED),"rounds":samples})
    );
}
