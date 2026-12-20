#![cfg(feature = "server")]
//! Two long-lived HTTP hosts. One writer and one reader per project run
//! continuously through redistribution, loss of a primary and its recovery.
#![cfg(unix)]
#[path = "shards/support.rs"]
mod support;

use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Barrier, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
use support::{Cluster, PROJECTS, Web, checked};

const N: usize = PROJECTS.len();

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Read,
    Edit,
    Replay,
}

struct Sample {
    project: usize,
    op: Op,
    start: Instant,
    end: Instant,
    ok: bool,
}

// The planner moves the first four keys in lexical order.
fn owner(project: usize) -> &'static str {
    if project < N / 2 { "west" } else { "east" }
}

// Require requests that both started and ended inside this window. A pending
// replay also exercises the write path while a primary is down. On live projects
// require a fresh edit so that receipts alone cannot establish progress.
fn covered(
    samples: &[Sample],
    from: Instant,
    to: Instant,
    outage: Option<&str>,
) -> Option<Instant> {
    let mut first = [[None; 2]; N];
    for s in samples.iter().filter(|s| s.start >= from && s.end < to) {
        let offline = outage == Some(owner(s.project));
        if s.ok != offline && (offline || s.op != Op::Replay) {
            first[s.project][usize::from(s.op == Op::Read)].get_or_insert(s.end);
        }
    }
    let mut last = from;
    for completion in first.into_iter().flatten() {
        last = last.max(completion?);
    }
    Some(last)
}

fn edit(key: &str, version: usize) -> Value {
    json!({"id":format!("edit{version}"),"version":version,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":format!("{key}-{version}")}}
    ]})
}

fn receipt(key: &str, base: usize) -> Value {
    json!({"key":key, "id":format!("edit{base}"), "version":base+1, "commit":true})
}

fn version(key: &str, reply: Value) -> usize {
    let v = reply["version"].as_u64().unwrap() as usize;
    let text = if v == 1 {
        "Welcome".into()
    } else {
        format!("{key}-{}", v - 1)
    };
    assert_eq!(reply["key"], key);
    assert_eq!(reply["value"]["nodes"][0]["text"], text);
    v
}

struct Load {
    hosts: [Web; 2],
    acknowledged: [AtomicUsize; N],
    samples: Mutex<Vec<Sample>>,
    ready: Barrier,
    stop: AtomicBool,
}

impl Load {
    fn wait_for_coverage(&self, from: Instant, outage: Option<&str>) {
        // A pool timeout can straddle the crash. Allow another full attempt
        // before restarting, and give reconnect backoff time to settle.
        while from.elapsed() < Duration::from_secs(30) {
            if covered(&self.samples.lock().unwrap(), from, Instant::now(), outage).is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        // Report all phase measurements before failing the coverage check.
    }

    fn worker(&self, project: usize, mut op: Op) {
        let key = PROJECTS[project];
        let path = format!("/projects/{key}/flows/main");
        let changes = format!("{path}/changes");
        let ack = &self.acknowledged[project];
        let mut previous = 1;
        let mut host = (project + usize::from(op == Op::Read)) % 2;
        self.ready.wait();
        while !self.stop.load(SeqCst) {
            let known = ack.load(SeqCst);
            let base = known - usize::from(op == Op::Replay);
            let start = Instant::now();
            let (code, reply) = match op {
                Op::Read => self.hosts[host].call("GET", &path, Value::Null),
                _ => self.hosts[host].call("POST", &changes, edit(key, base)),
            };
            let end = Instant::now();
            self.samples.lock().unwrap().push(Sample {
                project,
                op,
                start,
                end,
                ok: code == 200,
            });
            host ^= 1;
            if code == 403 {
                // In this fixture all clients are authorized. Keep the same
                // request ID and payload until we receive the original receipt.
                assert_eq!(reply, json!({"error":"denied"}));
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            assert_eq!(code, 200, "{key} {reply}");
            if op == Op::Read {
                let v = version(key, reply);
                // At most one edit can be committed but not yet acknowledged.
                assert!(
                    v >= previous && v >= known && v <= ack.load(SeqCst) + 1,
                    "{key} read {v}, previous {previous}, acknowledged {known}"
                );
                previous = v;
            } else {
                assert_eq!(reply, receipt(key, base));
                if op == Op::Edit {
                    ack.store(base + 1, SeqCst);
                }
                op = if op == Op::Edit && base.is_multiple_of(8) {
                    Op::Replay
                } else {
                    Op::Edit
                };
            }
        }
    }

    fn verify(&self) {
        // Outside the timed run, require the exact receipt for *every* edit.
        // Old requests must still be replayable after the copy and the crash.
        thread::scope(|s| {
            for (i, key) in PROJECTS.into_iter().enumerate() {
                s.spawn(move || {
                    let path = format!("/projects/{key}/flows/main");
                    let changes = format!("{path}/changes");
                    let expected = self.acknowledged[i].load(SeqCst);
                    for host in &self.hosts {
                        let (code, doc) = host.call("GET", &path, Value::Null);
                        assert_eq!(code, 200);
                        assert_eq!(version(key, doc), expected);
                    }
                    for v in 1..expected {
                        let response = self.hosts[v % 2].call("POST", &changes, edit(key, v));
                        assert_eq!(response, (200, receipt(key, v)));
                    }
                });
            }
        });
    }
}

// Release all workers on controller failure as well as normal completion.
struct Stop<'a>(&'a AtomicBool);
impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, SeqCst);
    }
}

fn signal(dir: &Path, command: &str, reply: &str) {
    fs::write(dir.join(command), b"").unwrap();
    let start = Instant::now();
    while !dir.join(reply).exists() {
        assert!(
            start.elapsed() < Duration::from_secs(45),
            "no {reply} after {command}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn latency(mut us: Vec<u128>) -> Value {
    if us.is_empty() {
        return Value::Null;
    }
    us.sort_unstable();
    let percentile = |p: usize| us[(us.len() * p).div_ceil(100) - 1];
    json!({"p50":percentile(50), "p95":percentile(95), "p99":percentile(99), "max":percentile(100)})
}

// Count completions, including calls begun in an earlier phase. Latencies
// are per HTTP attempt. Denials never contribute to successful throughput.
fn report(phase: &str, start: Instant, end: Instant, samples: &[Sample]) {
    let duration = end - start;
    let finished: Vec<_> = samples
        .iter()
        .filter(|s| s.end >= start && s.end < end)
        .collect();
    let mut pending = json!({});
    let mut refusals = json!({});
    for (i, key) in PROJECTS.into_iter().enumerate() {
        let inflight = samples
            .iter()
            .filter(|s| s.project == i && s.start < end && s.end >= end)
            .count();
        let denied = finished.iter().filter(|s| s.project == i && !s.ok).count();
        if inflight > 0 {
            pending[key] = json!(inflight);
        }
        if denied > 0 {
            refusals[key] = json!(denied);
        }
    }
    let mut row = json!({"phase":phase, "duration_ms":duration.as_millis(),
        "pending_at_end":pending, "denied_by_project":refusals});
    for (name, op) in [
        ("reads", Op::Read),
        ("edits", Op::Edit),
        ("replays", Op::Replay),
    ] {
        let mut ok = Vec::new();
        let mut failed = Vec::new();
        for s in finished.iter().filter(|s| s.op == op) {
            let bucket = if s.ok { &mut ok } else { &mut failed };
            bucket.push((s.end - s.start).as_micros());
        }
        row[name] = json!({"ok":ok.len(),"denied":failed.len(),
            "ok_per_s":(ok.len() as f64 / duration.as_secs_f64() * 100.).round() / 100.,
            "ok_us":latency(ok), "denied_us":latency(failed)});
    }
    println!("{row}");
}

#[test]
#[ignore = "just moves-bench owns and crashes one of two disposable PostgreSQL servers"]
fn continuous_load_during_moves_and_primary_crash() {
    let dir = std::env::var_os("AIV_TEST_MOVES").expect("use just moves-bench");
    let dir = Path::new(&dir);
    let crashed = std::env::var("AIV_TEST_CRASH").unwrap();
    assert!(matches!(crashed.as_str(), "east" | "west"));
    let cluster = Cluster::movable();
    let hosts = [cluster.start_web(), cluster.start_web()];
    hosts[0].seed();
    let load = Load {
        hosts,
        acknowledged: [const { AtomicUsize::new(1) }; N],
        samples: Mutex::default(),
        ready: Barrier::new(2 * N + 1),
        stop: AtomicBool::new(false),
    };
    let seconds = |n| thread::sleep(Duration::from_secs(n));
    let (start, moving, balanced, killing, down, restarting, ready) = thread::scope(|s| {
        let load = &load;
        for i in 0..N {
            s.spawn(move || load.worker(i, Op::Read));
            s.spawn(move || load.worker(i, Op::Edit));
        }
        let _stop = Stop(&load.stop);
        let start = Instant::now();
        load.ready.wait();
        seconds(8);
        let moving = Instant::now();
        let moved = checked(&mut cluster.command("rebalance"));
        let balanced = Instant::now();
        println!("{moved}");
        assert_eq!(moved["projects"], N);
        assert_eq!(moved["moved"], N / 2);
        assert_eq!(moved["counts"], json!({"east":4, "west":4}));
        seconds(8);
        let killing = Instant::now();
        signal(dir, "kill", "down");
        let down = Instant::now();
        seconds(6);
        load.wait_for_coverage(down, Some(&crashed));
        let restarting = Instant::now();
        signal(dir, "restart", "ready");
        let ready = Instant::now();
        seconds(10);
        load.wait_for_coverage(restarting, None);
        (start, moving, balanced, killing, down, restarting, ready)
    });
    let end = Instant::now();
    let samples = load.samples.lock().unwrap();
    for (label, from, to) in [
        ("concentrated", start, moving),
        ("moving", moving, balanced),
        ("balanced", balanced, killing),
        ("killing", killing, down),
        ("outage", down, restarting),
        ("recovery", restarting, end),
    ] {
        report(label, from, to, &samples);
    }
    for sample in samples.iter() {
        let node = owner(sample.project);
        let key = PROJECTS[sample.project];
        if sample.start < balanced && sample.end >= moving && node == "east" {
            assert!(sample.ok, "unmoved project {key} denied during rebalance");
        }
        if sample.start >= down && sample.end < restarting {
            assert_eq!(sample.ok, node != crashed, "outage response for {key}");
        }
    }
    covered(&samples, start, moving, None).expect("missing activity before move");
    covered(&samples, moving, balanced, None).expect("missing activity during move");
    covered(&samples, balanced, killing, None).expect("missing activity after move");
    covered(&samples, down, restarting, Some(&crashed)).expect("missing activity during outage");
    let recovered = covered(&samples, restarting, end, None).expect("incomplete recovery");
    drop(samples);
    // Replays must not repair a lost write or add a new revision.
    let rows = || {
        cluster
            .primaries
            .iter()
            .map(|db| db.count())
            .collect::<Vec<_>>()
    };
    let before = rows();
    load.verify();
    assert_eq!(rows(), before);
    let audit = checked(
        cluster
            .command("audit")
            .args(["--deep", "--active", "--json"]),
    );
    assert_eq!(audit["active_directory_match"], true);
    assert_eq!(audit["primaries"].as_object().unwrap().len(), 2);
    assert_eq!(audit["ownership"]["counts"], json!({"east":4, "west":4}));
    let edits = load
        .acknowledged
        .iter()
        .map(|ack| ack.load(SeqCst) - 1)
        .sum::<usize>();
    println!(
        "{}",
        json!({"crashed":crashed,"elapsed_ms":(end-start).as_millis(),
        "postgres_ready_ms":(ready-restarting).as_millis(),
        "all_projects_resumed_ms":(recovered-restarting).as_millis(),
        "verified_receipts":edits,"history_rows":audit["history_rows"],"deep_audit":"ok"})
    );
}
