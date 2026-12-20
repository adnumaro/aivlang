//! Each process serves one sequential reader so its private traces can be
//! matched to individual replies, even while the other reader is active.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError},
};

const LIMIT: Duration = Duration::from_secs(5);
type Reader = (Host, Receiver<Value>);

fn reader(f: &Fixture, project: &Path) -> Reader {
    let mut host = f.start_with_trace(project, true);
    let pipe = host.child.stderr.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(4);
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines() {
            let event = line.ok().and_then(|s| serde_json::from_str(&s).ok());
            if tx.send(event.unwrap_or(Value::Null)).is_err() {
                break;
            }
        }
    });
    (host, rx)
}

fn evidence(reader: &Reader, status: u16, outcome: &str) {
    let e = reader.1.recv_timeout(LIMIT).expect("missing private trace");
    assert!(e.as_object().unwrap().len() == 4 && e["duration_us"].is_u64());
    assert!(e["event"] == "transaction" && e["status"] == status && e["outcome"] == outcome);
}

fn read(reader: &Reader, token: &str) -> (Instant, Instant, bool) {
    let body = json!({"key":"a"});
    let start = Instant::now();
    let (code, bytes) = exchange(&reader.0.address, token, &body);
    let end = Instant::now();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    if code == 200 {
        let view = json!({"title":"First","status":"Draft"});
        assert!(value == json!({"key":"a","version":1,"value":view}));
        evidence(reader, code, "read");
    } else {
        assert!(code == 403 && value == json!({"error":"denied"}));
        evidence(reader, code, "denied");
    }
    (start, end, code == 403)
}

#[test]
#[ignore = "timing only, requires AIV_TEST_DATABASE_URL and the BEAM driver"]
fn postgres_grant_measurement() {
    const SAMPLES: usize = 128;
    let mut f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 1, &[], false);
    f.activate(&project, 0);
    let first = reader(&f, &project);
    post(&first.0.address, &f.owner, &draft("a"), 200);
    evidence(&first, 200, "commit");
    let token = f.member.as_str();
    let mut times = Vec::new();
    let warm = Instant::now();
    for i in 0..8 + SAMPLES {
        assert!(warm.elapsed() < Duration::from_secs(45));
        let (start, end, denied) = read(&first, token);
        assert!(!denied);
        if i >= 8 {
            times.push((end - start).as_micros());
        }
    }
    times.sort_unstable();
    let p = |n: usize| times[(n * SAMPLES).div_ceil(100) - 1];

    let second = reader(&f, &project);
    assert!(!read(&second, token).2);
    let mut command = f.grants(&project, 1);
    command
        .arg("--disable")
        .env_remove("AIV_IDENTITY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let done = &AtomicBool::new(false);
    let launch = Instant::now();
    let mut child = command.spawn().unwrap();
    let (ack, replies) = thread::scope(|scope| {
        let clients = [first, second].map(|client| {
            scope.spawn(move || {
                let mut rows = Vec::new();
                let mut remaining = 8;
                while remaining > 0 {
                    assert!(launch.elapsed() < Duration::from_secs(45));
                    if done.load(Ordering::Acquire) {
                        remaining -= 1;
                    }
                    rows.push(read(&client, token));
                    thread::sleep(Duration::from_millis(2));
                }
                drop(client.0);
                assert!(matches!(
                    client.1.recv_timeout(LIMIT),
                    Err(RecvTimeoutError::Disconnected)
                ));
                rows
            })
        });
        while child.try_wait().unwrap().is_none() {
            if launch.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                done.store(true, Ordering::Release);
                panic!("disable timed out");
            }
            thread::sleep(Duration::from_millis(1));
        }
        let out = child.wait_with_output().unwrap();
        let ack = Instant::now();
        done.store(true, Ordering::Release);
        assert!(out.status.success() && out.stderr.is_empty());
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(reply == json!({"ok":true,"namespace":f.ns,"epoch":2,"enabled":false}));
        (ack, clients.map(|c| c.join().unwrap()))
    });
    let (mut total, mut denied, mut late) = ([0usize; 2], [0usize; 2], 0usize);
    for client in replies {
        assert!(client[0].0 < ack, "no concurrent probes");
        for (start, end, refused) in client {
            let phase = usize::from(start >= ack);
            total[phase] += 1;
            denied[phase] += usize::from(refused);
            late += usize::from(start < ack && end >= ack && !refused);
        }
    }
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert!(audit["grants"] == json!({"epoch":2,"enabled":false}));
    assert!(audit["history_rows"] == 1 && f.count() == 1);
    println!(
        "{}",
        json!({
            "transport":"http","member":{"warmup":8,"requests":SAMPLES,"denied":0,
            "p50_us":p(50),"p95_us":p(95),"p99_us":p(99)},
            "disable_cli_us":(ack-launch).as_micros(),"poll_ms":1,"readers":2,
            "during":{"requests":total[0],"denied":denied[0],"late_200":late},
            "after":{"requests":total[1],"denied":denied[1],"unexpected_200":total[1]-denied[1]},
            "history_rows":audit["history_rows"]
        })
    );
    assert_eq!(total[1], denied[1], "read started after confirmed disable");
}
