//! Exercise real Aiv voters in packaged escripts. Rust is only the client.
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Barrier, RwLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::{TempDir, tempdir};

const VOTER: &str = r#"main intent:json.Value state:json.Value =
  let n = intent@value@amount(0)
  n < 0 -> spin(n)
  n > state@amount(0) -> tx.Commit
  _ -> tx.Reject("increase required")

spin n =
  n == 0 -> tx.Reject("zero")
  _ -> spin(n)"#;

const TYPED_VOTER: &str = r#"import aiv/tx
pub type Row { Row(amount: Int) }
pub pure main(key: String, next: Row, previous: Result(Row, Nil)) -> tx.Decision {
  case next.amount > 0 {
    True -> tx.Commit
    False -> tx.Reject("positive amount required")
  }
}"#;

fn build(source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.aivl"), source).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=3\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/tx']\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(root)
        .env("ERL_FLAGS", "+S 1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    dir
}

fn ledger(dir: &TempDir) -> Command {
    let mut cmd = Command::new("escript");
    cmd.current_dir(dir.path()).env("ERL_FLAGS", "+S 1").args([
        "build/main.escript",
        "--ledger",
        "store",
    ]);
    cmd
}

fn postgres(dir: &TempDir, namespace: &str) -> Command {
    let mut command = Command::new("escript");
    command
        .current_dir(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .env("AIV_DATABASE_URL", test_database_url())
        .args(["build/main.escript", "--postgres", namespace]);
    command
}

struct Host(Child, BufReader<ChildStdout>);

impl Host {
    fn start(dir: &TempDir, args: &[&str]) -> Self {
        Self::spawn(ledger(dir).args(args))
    }

    fn postgres(dir: &TempDir, namespace: &str, port: bool) -> Self {
        let mut command = postgres(dir, namespace);
        if port {
            command.args(["--port", "0"]);
        }
        Self::spawn(&mut command)
    }

    fn spawn(command: &mut Command) -> Self {
        let mut child = command
            .stdout(Stdio::piped())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        Self(child, BufReader::new(out))
    }

    fn send(&mut self, line: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    fn receive(&mut self) -> String {
        let mut line = String::new();
        assert_ne!(self.1.read_line(&mut line).unwrap(), 0, "host exited");
        line.trim().to_owned()
    }

    fn ask(&mut self, data: Value) -> Value {
        self.send(&data.to_string());
        serde_json::from_str(&self.receive()).unwrap()
    }

    fn address(&mut self) -> String {
        let url = self.receive();
        assert!(url.starts_with("http://127.0.0.1:"), "{url}");
        url.strip_prefix("http://")
            .unwrap()
            .strip_suffix('/')
            .unwrap()
            .to_owned()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn write(id: &str, version: u64, amount: i32) -> Value {
    json!({"key":"item","id":id,"version":version,"value":{"amount":amount}})
}

fn read() -> Value {
    json!({"key":"item"})
}

fn receipt(id: &str, version: u64) -> Value {
    json!({"commit":true,"id":id,"key":"item","version":version})
}

#[test]
fn pure_vote_sees_previous_value_and_replays_original_receipt() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &[]);
    assert_eq!(
        app.ask(read()),
        json!({"key":"item","version":0,"value":{}})
    );
    let first = json!({"key":"item","version":0,"id":"a","value":{"amount":5,"note":"añadir 📚"}});
    assert_eq!(app.ask(first.clone()), receipt("a", 1));
    assert_eq!(app.ask(read())["value"], first["value"]);
    assert_eq!(
        app.ask(write("b", 1, 4)),
        json!({"reject":"increase required"})
    );
    assert_eq!(app.ask(write("b", 1, 7)), receipt("b", 2));
    drop(app);
    let mut app = Host::start(&dir, &[]);
    app.send(r#"{"value":{"note":"añadir 📚","amount":5},"key":"item","id":"a","version":0}"#);
    assert_eq!(
        serde_json::from_str::<Value>(&app.receive()).unwrap(),
        receipt("a", 1)
    );
    for (field, changed) in [
        ("key", json!("other")),
        ("version", json!(2)),
        ("value", json!({"amount":5})),
    ] {
        let mut different = first.clone();
        different[field] = changed;
        assert_eq!(app.ask(different), json!({"error":"conflict"}));
    }
    assert_eq!(app.ask(write("c", 1, 8)), json!({"error":"stale"}));
    assert_eq!(
        app.ask(read()),
        json!({"key":"item","version":2,"value":{"amount":7}})
    );
}

#[test]
fn malformed_frames_cannot_write_or_bypass_the_voter() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &[]);
    for raw in [
        "null",
        "garbage",
        r#"{"key":"item"}null"#,
        r#"{"id":"a","key":"item","version":0,"value":{"amount":1,"amount":2}}"#,
        r#"{"id":"a","key":"item","version":0,"state":{},"value":{"amount":1}}"#,
        r#"{"id":"a","key":"item","version":0,"value":[]}"#,
        r#"{"id":"","key":"item","version":0,"value":{"amount":1}}"#,
        r#"{"id":"a","key":"../item","version":0,"value":{"amount":1}}"#,
        r#"{"id":"a","key":"item","version":0.0,"value":{"amount":1}}"#,
    ] {
        app.send(raw);
        assert_eq!(app.receive(), r#"{"error":"invalid"}"#, "{raw}");
    }
    assert_eq!(app.ask(read())["version"], 0);
    assert_eq!(app.ask(write("a", 0, 3)), receipt("a", 1));
}

#[test]
fn kill_before_install_and_after_install_without_reading_acknowledgement() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &[]);
    assert_eq!(app.ask(read())["version"], 0);
    // A non-terminating vote cannot install its input.
    app.send(&write("a", 0, -1).to_string());
    thread::sleep(Duration::from_millis(50));
    drop(app);
    fs::write(dir.path().join("store/.pending.orphan"), b"torn write").unwrap();
    let mut app = Host::start(&dir, &[]);
    assert_eq!(app.ask(read())["version"], 0);
    app.send(&write("a", 0, 1).to_string());
    let start = Instant::now();
    while !dir.path().join("store/1.commit").exists() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(1));
    }
    drop(app); // SIGKILL before the client consumes any receipt
    let mut app = Host::start(&dir, &[]);
    assert_eq!(app.ask(write("a", 0, 1)), receipt("a", 1));
    assert_eq!(app.ask(read())["version"], 1);
    assert!(!dir.path().join("store/2.commit").exists());
}

#[test]
fn exclusive_owner_and_corrupt_history_fail_closed() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &[]);
    assert_eq!(app.ask(write("first", 0, 1)), receipt("first", 1));
    assert_eq!(ledger(&dir).output().unwrap().status.code(), Some(74));
    assert_eq!(app.ask(write("second", 1, 2)), receipt("second", 2));
    drop(app);
    let first = dir.path().join("store/1.commit");
    let bytes = fs::read(&first).unwrap();
    fs::write(&first, &bytes[..bytes.len() - 1]).unwrap();
    assert_eq!(ledger(&dir).output().unwrap().status.code(), Some(74));
    fs::remove_file(first).unwrap();
    assert_eq!(ledger(&dir).output().unwrap().status.code(), Some(74));
}

#[test]
fn typed_host_checks_exact_records_and_binds_the_directory_to_the_schema() {
    let dir = build(TYPED_VOTER);
    let mut app = Host::start(&dir, &[]);
    let mut malformed = write("first", 0, 1);
    malformed["value"]["amount"] = json!("1");
    assert_eq!(app.ask(malformed), json!({"reject":"invalid_record"}));
    assert_eq!(app.ask(write("first", 0, 1)), receipt("first", 1));
    assert_eq!(
        app.ask(write("second", 1, 0)),
        json!({"reject":"positive amount required"})
    );
    drop(app);
    let other = build(VOTER);
    let output = Command::new("escript")
        .env("ERL_FLAGS", "+S 1")
        .arg(other.path().join("build/main.escript"))
        .arg("--ledger")
        .arg(dir.path().join("store"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(74));
    let mut app = Host::start(&dir, &[]);
    assert_eq!(app.ask(write("second", 1, 2)), receipt("second", 2));
}

fn post(host: &str, body: &Value, extra: &str, code: u16) -> String {
    let mut socket = TcpStream::connect(host).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let body = body.to_string();
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {host}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {code} ")),
        "{response}"
    );
    response.split_once("\r\n\r\n").unwrap().1.to_owned()
}

fn race(hosts: &[&str], inputs: &[Value]) -> Vec<String> {
    let barrier = &Barrier::new(inputs.len());
    thread::scope(|scope| {
        inputs
            .iter()
            .enumerate()
            .map(|(i, request)| {
                scope.spawn(move || {
                    barrier.wait();
                    post(hosts[i % hosts.len()], request, "", 200)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|task| task.join().unwrap())
            .collect()
    })
}

#[test]
fn http_concurrent_retries_competing_writes_and_timeout_recovery() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &["--port", "0"]);
    let host = &app.address();
    for extra in [
        "Content-Length: 1\r\n",
        "Transfer-Encoding: chunked\r\n",
        "Host: attacker.invalid\r\n",
    ] {
        assert_eq!(
            post(host, &write("a", 0, 1), extra, 400),
            r#"{"error":"invalid"}"#
        );
    }
    assert_eq!(
        post(host, &write("a", 0, -1), "", 503),
        r#"{"error":"unavailable"}"#
    );
    competing_clients(&[host]);
    drop(app);
    let mut app = Host::start(&dir, &[]);
    assert_eq!(app.ask(read())["version"], 2);
    assert_eq!(app.ask(write("a", 0, 1)), receipt("a", 1));
}

fn competing_clients(hosts: &[&str]) {
    let responses = race(hosts, &vec![write("a", 0, 1); 48]);
    assert!(
        responses.iter().all(|body| body == &responses[0]),
        "{responses:?}"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&responses[0]).unwrap(),
        receipt("a", 1)
    );
    let different: Vec<_> = (0..12).map(|i| write(&format!("b{i}"), 1, i + 2)).collect();
    let responses = race(hosts, &different);
    assert_eq!(
        responses
            .iter()
            .filter(|body| body.contains("\"commit\":true"))
            .count(),
        1
    );
    assert_eq!(
        responses
            .iter()
            .filter(|body| *body == r#"{"error":"stale"}"#)
            .count(),
        11
    );
}

#[test]
fn non_transaction_entries_cannot_start_a_ledger() {
    for source in ["main = 0", "main value:json.Value = value"] {
        let dir = build(source);
        assert_eq!(ledger(&dir).output().unwrap().status.code(), Some(64));
        assert!(!dir.path().join("store").exists());
    }
}

fn test_database_url() -> String {
    std::env::var("AIV_TEST_DATABASE_URL")
        .expect("Set AIV_TEST_DATABASE_URL to a disposable local PostgreSQL database")
}

// Only the deferred failure test needs to install DDL on the shared ledger.
// Keep its table locks out of the other hosts' timing and concurrency checks.
static LEDGER_TESTS: RwLock<()> = RwLock::new(());

fn wait_for(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "condition timed out"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn postgres_two_independent_hosts_serialize_and_recover_around_kills() {
    let _shared = LEDGER_TESTS.read().unwrap_or_else(|e| e.into_inner());
    let dir = build(VOTER);
    let namespace = format!(
        "test_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let mut a = Host::postgres(&dir, &namespace, true);
    let mut b = Host::postgres(&dir, &namespace, true);
    let hosts = [&*a.address(), &*b.address()];
    assert_eq!(
        post(hosts[0], &write("a", 0, -1), "", 503),
        r#"{"error":"unavailable"}"#
    );
    competing_clients(&hosts);
    assert_eq!(
        post(hosts[0], &write("a", 0, 2), "", 200),
        r#"{"error":"conflict"}"#
    );
    assert_eq!(
        post(hosts[1], &write("c", 2, 1), "", 200),
        r#"{"reject":"increase required"}"#
    );
    drop((a, b));

    // Observe the database from an independent connection. Wait until the
    // worker holds the key lock before killing a non-terminating vote.
    let mut db = Client::connect(&test_database_url(), NoTls).unwrap();
    let mut app = Host::postgres(&dir, &namespace, false);
    assert_eq!(app.ask(read())["version"], 2);
    app.send(&write("c", 2, -1).to_string());
    let key = format!("{namespace} item");
    let held = |db: &mut Client| {
        db.query_one(
            "SELECT EXISTS(SELECT FROM pg_locks WHERE locktype='advisory'
         AND classid=1095325202 AND objid=hashtext($1)::oid AND granted)",
            &[&key],
        )
        .unwrap()
        .get::<_, bool>(0)
    };
    wait_for(|| held(&mut db));
    drop(app);
    wait_for(|| !held(&mut db));

    let mut app = Host::postgres(&dir, &namespace, false);
    assert_eq!(app.ask(read())["version"], 2);
    app.send(&write("c", 2, 20).to_string());
    let count = |db: &mut Client| {
        db.query_one(
            "SELECT count(*) FROM public.aiv_ledger_v1 WHERE namespace=$1",
            &[&namespace],
        )
        .unwrap()
        .get::<_, i64>(0)
    };
    // Kill after PostgreSQL exposes the commit but before the client reads.
    wait_for(|| count(&mut db) == 3);
    drop(app);
    let mut app = Host::postgres(&dir, &namespace, false);
    assert_eq!(app.ask(write("c", 2, 20)), receipt("c", 3));
    assert_eq!(app.ask(write("a", 0, 1)), receipt("a", 1));
    assert_eq!(
        app.ask(read()),
        json!({"key":"item","version":3,"value":{"amount":20}})
    );
    assert_eq!(count(&mut db), 3);
    // A corrupted row must abort the DB transaction. Both the vote and an
    // idempotent retry must fail closed until the storage fault is fixed.
    let toggle = |db: &mut Client| {
        assert_eq!(db.execute(
            "UPDATE public.aiv_ledger_v1 SET checksum=checksum # 1 WHERE namespace=$1 AND revision=3",
            &[&namespace],
        ).unwrap(), 1);
    };
    toggle(&mut db);
    for data in [read(), write("c", 2, 20), write("d", 3, 21)] {
        assert_eq!(app.ask(data), json!({"error":"unavailable"}));
    }
    toggle(&mut db);
    assert_eq!(app.ask(write("c", 2, 20)), receipt("c", 3));
    assert_eq!(app.ask(read())["version"], 3);
    drop(app);
    let typed = build(TYPED_VOTER);
    assert_eq!(
        postgres(&typed, &namespace).output().unwrap().status.code(),
        Some(74)
    );
    assert_eq!(count(&mut db), 3);
    db.execute(
        "DELETE FROM public.aiv_ledger_v1 WHERE namespace=$1",
        &[&namespace],
    )
    .unwrap();
    db.execute(
        "DELETE FROM public.aiv_contract_v1 WHERE namespace=$1",
        &[&namespace],
    )
    .unwrap();
}

#[test]
fn unavailable_database_does_not_start_a_listener_or_echo_credentials() {
    let dir = build(VOTER);
    // Hold a local port without speaking PostgreSQL. The pool must fail
    // startup instead of serving requests from an empty in-memory fallback.
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    let mut command = Command::new("escript");
    let mut app = command
        .current_dir(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .env(
            "AIV_DATABASE_URL",
            format!("postgresql://test:sentinel@{address}/db"),
        )
        .args(["build/main.escript", "--postgres", "test", "--port", "0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while app.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(12) {
            let _ = app.kill();
            let _ = app.wait();
            panic!("database unavailable but host kept running");
        }
        thread::sleep(Duration::from_millis(25));
    }
    let output = app.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(74));
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("sentinel"));
}

fn unique_namespace() -> String {
    format!(
        "bench_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

#[test]
fn postgres_failed_commit_returns_no_receipt_and_another_host_can_retry() {
    let dir = build(TYPED_VOTER);
    let _exclusive = LEDGER_TESTS.write().unwrap_or_else(|e| e.into_inner());
    let ns = format!("fail_{}", unique_namespace());
    let mut a = Host::postgres(&dir, &ns, true);
    let mut b = Host::postgres(&dir, &ns, true);
    let (first, second) = (a.address(), b.address());
    let mut db = Client::connect(&test_database_url(), NoTls).unwrap();
    let proposal = write("retry", 0, 7);

    // The trigger is queued only for this test's namespace. Sequence advances
    // survive rollback, proving that the INSERT reached the deferred check.
    db.batch_execute(&format!(
        "CREATE SEQUENCE public.{ns};
         CREATE FUNCTION public.{ns}() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM nextval('public.{ns}');
             RAISE EXCEPTION 'injected commit failure';
         END; $$;
         CREATE CONSTRAINT TRIGGER {ns} AFTER INSERT ON public.aiv_ledger_v1
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW
         WHEN (NEW.namespace = '{ns}') EXECUTE FUNCTION public.{ns}();"
    ))
    .unwrap();
    // Remove the injected fault even if the HTTP status assertion panics.
    struct Fault<'a>(&'a mut Client, &'a str);
    impl Drop for Fault<'_> {
        fn drop(&mut self) {
            let ns = self.1;
            let result = self.0.batch_execute(&format!(
                "DROP TRIGGER {ns} ON public.aiv_ledger_v1;
                 DROP FUNCTION public.{ns}();
                 DROP SEQUENCE public.{ns};"
            ));
            if !thread::panicking() {
                result.unwrap();
            }
        }
    }
    let fault = Fault(&mut db, &ns);
    assert_eq!(
        post(&first, &proposal, "", 503),
        r#"{"error":"unavailable"}"#
    );
    let check = fault
        .0
        .query_one(
            &format!(
                "SELECT is_called, (SELECT count(*) FROM public.aiv_ledger_v1
                  WHERE namespace=$1) FROM public.{ns}"
            ),
            &[&ns],
        )
        .unwrap();
    assert!(check.get::<_, bool>(0));
    assert_eq!(check.get::<_, i64>(1), 0);
    drop(fault);

    let ack = post(&second, &proposal, "", 200);
    assert_eq!(
        serde_json::from_str::<Value>(&ack).unwrap(),
        receipt("retry", 1)
    );
    assert_eq!(post(&first, &proposal, "", 200), ack);
    let row = db
        .query_one(
            "SELECT revision, frame FROM public.aiv_ledger_v1 WHERE namespace=$1",
            &[&ns],
        )
        .unwrap();
    assert_eq!(row.get::<_, i64>(0), 1);
    assert_eq!(row.get::<_, Vec<u8>>(1), proposal.to_string().as_bytes());
    drop((a, b));
    db.execute(
        "DELETE FROM public.aiv_ledger_v1 WHERE namespace=$1",
        &[&ns],
    )
    .unwrap();
    db.execute(
        "DELETE FROM public.aiv_contract_v1 WHERE namespace=$1",
        &[&ns],
    )
    .unwrap();
}

#[test]
fn postgres_trace_only_reports_settled_outcomes_and_timings() {
    let _shared = LEDGER_TESTS.read().unwrap_or_else(|e| e.into_inner());
    let dir = build(TYPED_VOTER);
    let mut child = postgres(&dir, &unique_namespace())
        .env("AIV_TRACE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for frame in [
        write("private_id", 0, 15),
        write("private_id", 0, 15),
        write("bad", 1, 0),
        read(),
        write("late", 0, 2),
    ] {
        writeln!(stdin, "{frame}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let stderr = String::from_utf8(out.stderr).unwrap();
    let traces = stderr
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(traces.len(), 5);
    for (row, expected) in traces
        .iter()
        .zip(["commit", "replay", "reject", "read", "stale"])
    {
        assert_eq!(row.as_object().unwrap().len(), 4);
        assert_eq!(row["event"], "transaction");
        assert_eq!(row["outcome"], expected);
        assert_eq!(row["status"], 200);
        assert!(row["duration_us"].is_u64());
    }
    assert_eq!(String::from_utf8(out.stdout).unwrap().lines().count(), 5);
}

#[test]
#[ignore = "timing only, requires AIV_TEST_DATABASE_URL and the BEAM driver"]
fn postgres_http_measurement() {
    let _shared = LEDGER_TESTS.read().unwrap_or_else(|e| e.into_inner());
    let dir = build(TYPED_VOTER);
    let ns = unique_namespace();
    let mut host = Host::spawn(
        Command::new(env!("CARGO_BIN_EXE_aivk"))
            .env("AIV_DATABASE_URL", test_database_url())
            .env_remove("AIV_TRACE")
            .env("ERL_FLAGS", "+S 2:2 +A 2")
            .arg("serve")
            .arg(dir.path())
            .args(["--postgres", &ns, "--port", "0"]),
    );
    let addr = &host.address();
    for n in 0..32 {
        let frame = write(&format!("warm{n}"), n, 1);
        assert_eq!(
            serde_json::from_str::<Value>(&post(addr, &frame, "", 200)).unwrap()["version"],
            n + 1
        );
    }
    for clients in [1, 8] {
        let rounds = 512 / clients;
        for kind in ["commit", "replay", "read"] {
            let begin = Instant::now();
            let mut times = thread::scope(|scope| {
                (0..clients)
                    .map(|i| {
                        scope.spawn(move || {
                            let mut times = Vec::new();
                            for j in 0..rounds {
                                let key = format!("k{clients}_{i}_{j}");
                                let frame = if kind == "read" {
                                    json!({"key":key})
                                } else {
                                    json!({"key":key,"id":key,"version":0,"value":{"amount":1}})
                                };
                                let start = Instant::now();
                                let result = post(addr, &frame, "", 200);
                                times.push(start.elapsed().as_micros());
                                let reply: Value = serde_json::from_str(&result).unwrap();
                                let want = if kind == "read" {
                                    json!({"key":key,"version":1,"value":{"amount":1}})
                                } else {
                                    json!({"commit":true,"id":key,"key":key,"version":1})
                                };
                                assert_eq!(reply, want);
                            }
                            times
                        })
                    })
                    .collect::<Vec<_>>()
                    .into_iter()
                    .flat_map(|job| job.join().unwrap())
                    .collect::<Vec<_>>()
            });
            let duration = begin.elapsed().as_secs_f64();
            times.sort_unstable();
            let quantile = |p: usize| times[(times.len() * p).div_ceil(100) - 1];
            println!(
                "{}",
                json!({"clients":clients,"operation":kind,"requests":times.len(),"rps":(times.len() as f64/duration).round() as u64,"p50_us":quantile(50),"p95_us":quantile(95),"p99_us":quantile(99)})
            );
        }
    }
    let mut db = Client::connect(&test_database_url(), NoTls).unwrap();
    let n: i64 = db
        .query_one(
            "select count(*) from public.aiv_ledger_v1 where namespace=$1",
            &[&ns],
        )
        .unwrap()
        .get(0);
    assert_eq!(n, 1056);
}
