#![cfg(feature = "server")]
//! Same operation, one listener per layout. PostgreSQL instances share a machine.
#![cfg(unix)]
#[path = "shards/support.rs"]
mod support;

use serde_json::{Value, json};
use std::{sync::Barrier, thread, time::Instant};
use support::{Cluster, PROJECTS, Web, checked};

const STEPS: usize = 32;

fn edit(key: &str, version: usize) -> Value {
    json!({"id":format!("edit{version}"),"version":version,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":format!("{key}-{version}")}}
    ]})
}

fn measure(web: &Web, start: usize, steps: usize) -> u128 {
    let ready = Barrier::new(PROJECTS.len() + 1);
    let mut timer = Instant::now();
    thread::scope(|scope| {
        let barrier = &ready;
        for key in PROJECTS {
            scope.spawn(move || {
                let path = format!("/projects/{key}/flows/main/changes");
                barrier.wait();
                for v in start..start + steps {
                    let (status, reply) = web.call("POST", &path, edit(key, v));
                    assert_eq!(status, 200, "{reply}");
                    assert_eq!(reply["version"], v + 1);
                }
            });
        }
        timer = Instant::now();
        ready.wait();
    });
    timer.elapsed().as_micros()
}

#[test]
#[ignore = "use just shards-bench with two disposable PostgreSQL servers"]
fn compare_primaries() {
    let clusters = [Cluster::single(), Cluster::start(), Cluster::concentrated()];
    let labels = ["single", "balanced", "concentrated"];
    let listeners = clusters.each_ref().map(Cluster::start_web);
    for web in &listeners {
        web.seed();
        measure(web, 1, 4);
    }
    let before = clusters
        .each_ref()
        .map(|c| c.primaries.iter().map(|p| p.count()).collect::<Vec<_>>());
    let mut version = 5;
    // Each layout runs first, second and third equally often. The last
    // layout pays for routing but still sends all eight writers to east.
    let order = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
        [1, 0, 2],
        [0, 2, 1],
    ];
    for (round, sequence) in order.into_iter().cycle().take(12).enumerate() {
        for i in sequence {
            let us = measure(&listeners[i], version, STEPS);
            eprintln!(
                "round={} layout={} edits={} us={us}",
                round + 1,
                labels[i],
                STEPS * PROJECTS.len()
            );
        }
        version += STEPS;
    }
    drop(listeners);
    for (i, cluster) in clusters.iter().enumerate() {
        let web = cluster.start_web();
        for key in PROJECTS {
            let path = format!("/projects/{key}/flows/main");
            let (code, response) = web.call("GET", &path, Value::Null);
            assert_eq!(code, 200);
            assert_eq!(response["version"], version);
            assert_eq!(
                response["value"]["nodes"][0]["text"],
                format!("{key}-{}", version - 1)
            );
            let (code, replay) =
                web.call("POST", &format!("{path}/changes"), edit(key, version - 1));
            assert_eq!(code, 200);
            assert_eq!(replay["version"], version);
        }
        drop(web);
        if i == 1 {
            let report = checked(
                cluster
                    .command("audit")
                    .env_remove("AIV_SHARD")
                    .args(["--deep", "--active", "--json"]),
            );
            let rows: i64 = cluster.primaries.iter().map(|p| p.count()).sum();
            assert_eq!(report["history_rows"], rows);
            assert_eq!(
                report["primaries"].as_object().unwrap().len(),
                cluster.primaries.len()
            );
            assert_eq!(report["active_directory_match"], true);
            let evidence = checked(cluster.command("evidence").env("AIV_SHARD", "east"));
            let control = &evidence["controls"]["postgres"];
            assert_eq!(
                control,
                &json!({
                    "status":"pass", "history_rows":rows,"active_directory_match":true,
                    "primary_count":2
                })
            );
            assert!(!evidence.to_string().contains(&cluster.ns));
            let missing = cluster
                .command("audit")
                .env_remove("AIV_SHARD")
                .env_remove("AIV_DATABASE_URL_WEST")
                .args(["--deep", "--active", "--json"])
                .output()
                .unwrap();
            assert!(!missing.status.success() && missing.stdout.is_empty());
            let incomplete = cluster
                .command("evidence")
                .env("AIV_SHARD", "east")
                .env_remove("AIV_DATABASE_URL_WEST")
                .output()
                .unwrap();
            assert!(!incomplete.status.success());
            let failed: Value = serde_json::from_slice(&incomplete.stdout).unwrap();
            assert_eq!(failed["controls"]["postgres"]["status"], "fail");
        }
        for (p, db) in cluster.primaries.iter().enumerate() {
            let rows = db.count();
            let owners = PROJECTS
                .iter()
                .filter(|key| {
                    cluster.primaries.len() == 1 || support::placement(&cluster.ns, key) == db.id
                })
                .count();
            assert_eq!(rows - before[i][p], ((version - 5) * owners) as i64);
            let report = checked(
                cluster
                    .node("audit", db)
                    .args(["--deep", "--active", "--json"]),
            );
            assert_eq!(report["history_rows"], rows);
            eprintln!(
                "layout={} id={} committed={} rows={rows} audit=ok",
                labels[i],
                db.id,
                rows - before[i][p]
            );
        }
    }
}
