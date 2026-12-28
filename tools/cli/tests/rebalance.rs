#![cfg(feature = "server")]
//! Force the two real commit boundaries using SQL lock waiters. The worker
//! has no test-only pause switch, administrative credentials or repair path.
#![cfg(unix)]
#[path = "shards/support.rs"]
mod support;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};
use support::{Cluster, PROJECTS, Web, checked, everybody_reads, flow};

const CHANGES: &str = "/projects/a/flows/main/changes";
fn edit(id: &str, version: u64) -> Value {
    json!({"id":id,"version":version,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":id}}
    ]})
}

fn page(host: &Web, expected: &[&str]) {
    let (status, data) = host.call("GET", "/projects", Value::Null);
    assert_eq!(status, 200);
    let rows = expected
        .iter()
        .map(|k| json!({"key":k,"version":1}))
        .collect::<Vec<_>>();
    assert_eq!(data, json!({"items":rows,"next":null}));
}

fn interrupt(cluster: &Cluster, slot: usize) {
    // A shared page lock blocks only the ownership switch. On east it
    // stops the release after staging, on west it stops activation.
    let node = &cluster.primaries[slot];
    let mut db = node.db();
    let mut hold = db.transaction().unwrap();
    let schema = format!("aiv_tx_{}", cluster.ns);
    hold.query_one(
        "select pg_advisory_xact_lock_shared(1095325205, hashtext($1))",
        &[&schema],
    )
    .unwrap();
    let mut controller = cluster
        .command("rebalance")
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        // pg_stat_activity can retain a snapshot from before the worker started.
        hold.query_one("select pg_stat_clear_snapshot()", &[])
            .unwrap();
        if let Some(waiter) = hold
            .query_opt(
                "select l.pid from pg_locks l join pg_stat_activity a on a.pid=l.pid
             where l.locktype='advisory' and l.classid=1095325205 and not l.granted
             and a.usename=$1 and pg_backend_pid()=any(pg_blocking_pids(l.pid))",
                &[&node.login],
            )
            .unwrap()
        {
            let pid: i32 = waiter.get(0);
            let stop: bool = hold
                .query_one("select pg_terminate_backend($1)", &[&pid])
                .unwrap()
                .get(0);
            assert!(stop);
            break;
        }
        if controller.try_wait().unwrap().is_some() {
            let output = controller.wait_with_output().unwrap();
            panic!("unexpected early return {output:?}");
        }
        if start.elapsed() >= Duration::from_secs(40) {
            hold.rollback().unwrap();
            let _ = controller.wait();
            panic!("Expected a blocked handoff on {}", node.id);
        }
        thread::sleep(Duration::from_millis(20));
    }
    let out = controller.wait_with_output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Rebalance incomplete"));
    hold.commit().unwrap();
}

#[test]
#[ignore = "requires two disposable PostgreSQL servers"]
fn everybody_reads_a_project_before_and_after_it_moves() {
    let cluster = Cluster::open(PROJECTS.len(), true);
    let first = cluster.start_web();
    assert_eq!(first.call("GET", "/projects/a", Value::Null).0, 404);
    assert_eq!(first.ask(None, "GET", "/projects/a", Value::Null).0, 403);
    first.seed();
    everybody_reads(&cluster, &first);
    let report = checked(&mut cluster.command("rebalance"));
    assert_eq!(report["counts"], json!({"east":4,"west":4}));
    // This host still asks the old database first, and a new one knows nothing.
    everybody_reads(&cluster, &first);
    everybody_reads(&cluster, &cluster.start_web());
}

#[test]
#[ignore = "requires two disposable PostgreSQL servers"]
fn staged_and_released_handoffs_resume_without_dual_writes() {
    let cluster = Cluster::movable();
    let first = cluster.start_web();
    first.seed();
    let second = cluster.start_web();
    let original = first.call("POST", CHANGES, edit("before", 1));
    assert_eq!(original.0, 200);
    interrupt(&cluster, 0);
    page(&second, &PROJECTS);
    let staging = checked(cluster.command("audit").args(["--active", "--json"]));
    assert_eq!(staging["ownership"]["copying"], 1);
    // Staging is durable but the source still owns the project and its
    // journal. Preserve this edit across the subsequent retry.
    let west = &cluster.primaries[1];
    let prefix = west.count();
    assert!(prefix > 0);
    let later = second.call("POST", CHANGES, edit("during", 2));
    assert_eq!(later.1["version"], 3);
    assert_eq!(west.count(), prefix);
    interrupt(&cluster, 1);
    // No owner while a confirmed release awaits activation. Never fall
    // back to the old copy, and never return an incomplete collection.
    let counts = || {
        cluster
            .primaries
            .iter()
            .map(|n| n.count())
            .collect::<Vec<_>>()
    };
    let frozen = counts();
    assert!(
        !cluster
            .command("audit")
            .args(["--active", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(first.call("POST", CHANGES, edit("gap", 3)).0, 403);
    assert_eq!(second.call("GET", "/projects", Value::Null).0, 403);
    assert_eq!(counts(), frozen);
    assert_eq!(second.call("GET", "/projects/h", Value::Null).0, 200);
    let mut watch = cluster
        .command("rebalance")
        .args(["--watch-seconds", "1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(watch.stdout.take().unwrap()).lines();
    let pass: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(pass["resumed"], 1);
    assert_eq!(pass["moved"], 3);
    let stable = counts();
    let next: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    watch.kill().unwrap();
    watch.wait().unwrap();
    assert_eq!(next["moved"], 0);
    assert_eq!(next["resumed"], 0);
    page(&first, &PROJECTS);
    assert_eq!(first.call("POST", CHANGES, edit("during", 2)), later);
    assert_eq!(second.call("POST", CHANGES, edit("before", 1)), original);
    assert_eq!(second.call("POST", CHANGES, flow()).1["version"], 1);
    assert_eq!(stable, counts());
    assert_eq!(first.call("POST", CHANGES, edit("gap", 3)).1["version"], 4);
    assert_eq!(counts(), [stable[0], stable[1] + 1]);
}

#[test]
#[ignore = "requires two disposable PostgreSQL servers"]
fn grant_changes_move_projects_back_and_retain_receipts_on_both_hosts() {
    let cluster = Cluster::movable();
    let first = cluster.start_web();
    first.seed();
    let second = cluster.start_web();
    let before = first.call("POST", CHANGES, edit("start", 1));
    let report = checked(&mut cluster.command("rebalance"));
    assert_eq!(report["counts"], json!({"east":4,"west":4}));
    assert_eq!(report["frames"], 13);
    let after = second.call("POST", CHANGES, edit("away", 2));
    assert_eq!(after.1["version"], 3);
    let path = cluster.root.path().join("directory");
    let full = fs::read(&path).unwrap();
    let mut data: Value = serde_json::from_slice(&full).unwrap();
    data["records"]
        .as_object_mut()
        .unwrap()
        .retain(|k, _| k.as_str() < "e");
    fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
    let [east, west] = &cluster.primaries[..] else {
        unreachable!()
    };
    checked(cluster.node("grants", east).args(["--expect", "1"]));
    assert!(
        !cluster
            .command("rebalance")
            .output()
            .unwrap()
            .status
            .success()
    );
    checked(cluster.node("grants", west).args(["--expect", "1"]));
    let moved = checked(&mut cluster.command("rebalance"));
    assert_eq!(moved["moved"], 2);
    assert_eq!(moved["counts"], json!({"east":2,"west":2}));
    page(&second, &PROJECTS[..4]);
    assert_eq!(second.call("POST", CHANGES, edit("start", 1)), before);
    assert_eq!(first.call("POST", CHANGES, edit("away", 2)), after);
    let prior = (east.count(), west.count());
    let last = first.call("POST", CHANGES, edit("home", 3));
    assert_eq!(last.1["version"], 4);
    assert_eq!((east.count(), west.count()), (prior.0 + 1, prior.1));
    fs::write(&path, full).unwrap();
    for db in &cluster.primaries {
        checked(cluster.node("grants", db).args(["--expect", "2"]));
    }
    assert_eq!(checked(&mut cluster.command("rebalance"))["moved"], 2);
    page(&first, &PROJECTS);
    assert_eq!(second.call("POST", CHANGES, edit("home", 3)), last);
    let checked_all = checked(
        cluster
            .command("audit")
            .args(["--deep", "--active", "--json"]),
    );
    assert_eq!(checked_all["active_directory_match"], true);
    assert_eq!(
        checked_all["ownership"],
        json!({"projects":8,"copying":0,"counts":{"east":4,"west":4}})
    );
}
