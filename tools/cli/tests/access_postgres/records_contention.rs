//! Compare one shared parent with one parent per client on a single primary.
//! Each loopback HTTP request opens a connection. Clients wait for each reply.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Barrier;

const CLIENTS: usize = 8;
const WRITES: usize = 64;
const CLOCKS: [i64; 2] = [401, 402];
// Fresh, equal-length project keys per sample. All grants are active throughout.
const SAMPLES: [(&str, usize, usize); 6] = [
    ("warm_A", 1, 4),
    ("warm_B", CLIENTS, 4),
    ("AB_A", 1, WRITES),
    ("AB_B", CLIENTS, WRITES),
    ("BA_B", CLIENTS, WRITES),
    ("BA_A", 1, WRITES),
];

struct Write {
    host: usize,
    path: String,
    id: String,
    body: String,
    weight: usize,
}

struct Observation {
    write: Write,
    receipt: Value,
    elapsed: Duration,
    finished: Instant,
}

fn project(sample: usize, index: usize) -> String {
    format!("p{sample}_{index}")
}

fn queue(sample: usize, lane: usize) -> Vec<Write> {
    let (_, projects, count) = SAMPLES[sample];
    let root = project(sample, lane % projects);
    (0..count)
        .map(|step| {
            let id = format!("write_{sample}_{lane}_{step:03}");
            let weight = 1 + step % 4;
            Write {
                host: (lane + step) % 2,
                path: format!("/pools/{root}/loads"),
                body: json!({"id":id,"input":{"amount":weight}}).to_string(),
                id,
                weight,
            }
        })
        .collect()
}

fn measure(
    sample: usize,
    urls: [&str; 2],
    editor: &str,
    deadline: Instant,
) -> (Duration, Vec<Observation>) {
    let gate = Barrier::new(CLIENTS + 1);
    let (start, results) = thread::scope(|scope| {
        let workers: Vec<_> = (0..CLIENTS)
            .map(|lane| {
                let writes = queue(sample, lane);
                let gate = &gate;
                scope.spawn(move || {
                    let mut replies = Vec::with_capacity(writes.len());
                    gate.wait();
                    gate.wait();
                    let cutoff = deadline.min(Instant::now() + Duration::from_secs(45));
                    for write in writes {
                        let before = Instant::now();
                        assert!(before < cutoff, "write sample exceeded its time budget");
                        let receipt = request(
                            urls[write.host],
                            editor,
                            "POST",
                            &write.path,
                            &write.body,
                            200,
                        );
                        let finished = Instant::now();
                        replies.push(Observation {
                            write,
                            receipt,
                            elapsed: finished - before,
                            finished,
                        });
                    }
                    replies
                })
            })
            .collect();
        // Exclude thread startup, request construction, joining and verification.
        gate.wait();
        let start = Instant::now();
        gate.wait();
        let results: Vec<_> = workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect();
        (start, results)
    });
    let end = results.iter().map(|r| r.finished).max().unwrap();
    assert!(end <= deadline && end - start <= Duration::from_secs(45));
    (end - start, results)
}

fn verify(urls: [&str; 2], editor: &str, owner: &str, results: &[Observation], deadline: Instant) {
    // Reissue every intent on the other host and read the actual stored value.
    thread::scope(|scope| {
        for chunk in results.chunks(results.len() / CLIENTS) {
            scope.spawn(move || {
                for obs in chunk {
                    assert!(
                        Instant::now() < deadline,
                        "verification exceeded its time budget"
                    );
                    let w = &obs.write;
                    let peer = urls[1 - w.host];
                    let reply = &obs.receipt;
                    assert_eq!(request(peer, editor, "POST", &w.path, &w.body, 200), *reply);
                    let key = reply["key"].as_str().unwrap();
                    let path = format!("{}/{key}", w.path);
                    assert_eq!(
                        request(peer, owner, "GET", &path, "", 200),
                        json!({"key":key, "version":1, "created":CLOCKS[w.host],
                               "position":reply["position"], "value":{"weight":w.weight}})
                    );
                }
            });
        }
    });
}

// Count statements fetching the latest entity revisions, excluding receipt
// checks and locks. Snapshot outside the timed interval, before any retries.
fn latest_calls(f: &mut Fixture) -> i64 {
    f.admin
        .query_one(
            "SELECT coalesce(sum(calls),0)::bigint FROM measurement.pg_stat_statements
             WHERE userid=(SELECT oid FROM pg_roles WHERE rolname=$1)
             AND query LIKE 'SELECT %' AND query LIKE '%.ledger %'
             AND query LIKE '%ORDER BY revision DESC%'",
            &[&f.login],
        )
        .unwrap()
        .get(0)
}

#[test]
#[ignore = "timed PostgreSQL comparison of shared and independent record parents"]
fn weighted_creates_one_project_vs_many() {
    let mut f = Fixture::new();
    if let Some(path) = std::env::var_os("AIV_TEST_RECORD_KIT") {
        f.kit = path.into();
        assert!(f.kit.is_absolute(), "use an absolute path to a trusted Kit");
    }
    let version = Command::new(&f.kit).arg("--version").output().unwrap();
    assert!(version.status.success());
    eprintln!(
        "Testing {}",
        String::from_utf8(version.stdout).unwrap().trim()
    );
    let app = units::pool(&f);
    let report = output(
        Command::new(&f.kit).arg("inspect").arg(&app).arg("--json"),
        true,
    );
    let family = &report["web"]["records"]["loads"];
    assert_eq!(family["capacity"], "quota");
    assert_eq!(family["units"], "weight");
    let directory = f.root.path().join("directory");
    let mut grants: Value = serde_json::from_slice(&fs::read(&directory).unwrap()).unwrap();
    let grant = grants["records"]["a"].clone();
    grants["records"] = json!({});
    let mut limits = BTreeMap::new();
    for (sample, (_, projects, count)) in SAMPLES.into_iter().enumerate() {
        assert_eq!(count % 4, 0);
        assert_eq!(CLIENTS % projects, 0);
        for index in 0..projects {
            let root = project(sample, index);
            grants["records"][&root] = grant.clone();
            let rows = CLIENTS * count / projects;
            // Every four writes charge 1 + 2 + 3 + 4 units. Fill each quota exactly.
            limits.insert(format!("/pools/{root}/loads"), (rows, rows / 4 * 10));
        }
    }
    f.replace_directory(&grants);
    f.activate(&app, 1);
    let hosts = CLOCKS.map(|now| launch(&f, &app, now));
    let urls = hosts.each_ref().map(|h| h.address.as_str());
    let deadline = Instant::now() + Duration::from_secs(180);
    for (i, (path, (_, quota))) in limits.iter().enumerate() {
        assert!(Instant::now() < deadline, "setup exceeded its time budget");
        let root = path.strip_suffix("/loads").unwrap();
        let init = json!({"id":format!("root_{i}"),"version":0,"value":{"quota":quota}});
        request(urls[i % 2], &f.owner, "PUT", root, &init.to_string(), 200);
    }

    // Run all timed windows before doing any replay or read traffic.
    let before = latest_calls(&mut f);
    let runs: Vec<_> = (0..SAMPLES.len())
        .map(|sample| measure(sample, urls, &f.editor, deadline))
        .collect();
    let calls = latest_calls(&mut f) - before;
    let creates = runs.iter().map(|(_, rows)| rows.len() as i64).sum::<i64>();
    eprintln!("Latest entity statements={calls} creates={creates}");
    if std::env::var_os("AIV_TEST_RECORD_KIT").is_none() {
        assert_eq!(calls, creates);
    } else {
        assert!(calls > 0);
    }
    let mut keys = BTreeSet::new();
    let mut totals: BTreeMap<&str, (BTreeSet<usize>, usize)> = BTreeMap::new();
    for (_, results) in &runs {
        verify(urls, &f.editor, &f.owner, results, deadline);
        for obs in results {
            let w = &obs.write;
            let key = obs.receipt["key"].as_str().unwrap();
            assert!(key.parse::<u128>().unwrap() > 0 && keys.insert(key));
            let pos = usize::try_from(obs.receipt["position"].as_u64().unwrap()).unwrap();
            assert_eq!(
                obs.receipt,
                json!({"commit":true, "id":w.id, "key":key, "version":1,
                       "created":CLOCKS[w.host], "position":pos})
            );
            let (positions, used) = totals.entry(w.path.as_str()).or_default();
            assert!(positions.insert(pos), "duplicate position in {}", w.path);
            *used += w.weight;
        }
    }
    for (path, &(rows, limit)) in &limits {
        let (positions, used) = totals.get(path.as_str()).unwrap();
        assert!(positions.iter().copied().eq(1..=rows));
        assert_eq!(*used, limit);
        // A correct total in child rows alone cannot rule out a lost charge.
        let extra = json!({"id":"overflow","input":{"amount":1}}).to_string();
        let denial = request(urls[0], &f.editor, "POST", path, &extra, 403);
        assert_eq!(denial, json!({"error":"denied"}));
    }
    // Independent of the timed traffic. A zero-weight batch can still
    // allocate positions on a full project without changing its usage.
    let path = "/pools/p0_0/loads";
    let items = vec![json!({"amount":0}); 300];
    let body = json!({"id":"batch","items":items}).to_string();
    let before = latest_calls(&mut f);
    let batch = request(urls[0], &f.editor, "POST", path, &body, 200);
    let batch_calls = latest_calls(&mut f) - before;
    eprintln!("Latest entity statements={batch_calls} items=300");
    if std::env::var_os("AIV_TEST_RECORD_KIT").is_none() {
        assert_eq!(batch_calls, 38);
    } else {
        assert!(batch_calls > 0);
    }
    assert_eq!(batch["items"].as_array().unwrap().len(), 300);
    for (i, row) in batch["items"].as_array().unwrap().iter().enumerate() {
        assert_eq!(row["position"], limits[path].0 + i + 1);
    }
    assert_eq!(request(urls[1], &f.editor, "POST", path, &body, 200), batch);

    let audit = output(
        f.cli(&app, "audit")
            .args(["--active", "--deep", "--json"])
            .env("AIV_IDENTITY_FILE", &directory),
        true,
    );
    // One frame per parent and child, one counter and receipt per command.
    assert_eq!(audit["history_rows"], limits.len() + 3 * keys.len() + 302);
    assert_eq!(audit["grants"], json!({"epoch":2,"enabled":true}));
    eprintln!(
        "Verified {} creates, peer replays and reads across {} parents",
        keys.len(),
        limits.len()
    );
    for ((label, projects, count), (duration, results)) in SAMPLES.into_iter().zip(&runs) {
        let mut latency: Vec<_> = results.iter().map(|r| r.elapsed).collect();
        latency.sort_unstable();
        let n = latency.len();
        assert_eq!(n, CLIENTS * count);
        let percentile = |p: usize| latency[(p * n).div_ceil(100) - 1].as_micros();
        eprintln!(
            "{label} hosts=2 clients={CLIENTS} projects={projects} commits={n} elapsed_s={:.6} commits_per_s={:.2} http_p50_us={} http_p95_us={}",
            duration.as_secs_f64(),
            n as f64 / duration.as_secs_f64(),
            percentile(50),
            percentile(95)
        );
    }
}
