#![cfg(feature = "server")]
//! Exercise real Aiv voters in packaged escripts. Rust is only the client.
mod projects;
use postgres::{Client, NoTls};
use projects::RootKey;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Child, ChildStdout, Command, Output, Stdio},
    sync::Barrier,
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const NEXT_KEY: &str = "202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f";

const VOTER: &str = r#"main intent state =
  n = intent@value@amount(0)
  n < 0 -> spin(n)
  n > state@amount(0) -> Commit
  _ -> Reject("increase required")

spin n =
  n == 0 -> Reject("zero")
  _ -> spin(n - 1)"#;

const TYPED_VOTER: &str = r#"Row(amount Int)
main _key next Row _previous =
  next.amount > 0 -> Commit
  _ -> Reject("positive amount required")"#;

// A worker must never inherit the test administrator's credentials.
fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_remove("AIV_TEST_DATABASE_URL")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_TRACE")
        .env_remove("AIV_KEY_FILE")
        .env("ERL_FLAGS", "+S 1")
        .env("AIV_PRIVATE_TERMS", "none");
    cmd
}

fn build(source: &str) -> TempDir {
    build_for(source, Some("local_app"))
}

fn build_for(source: &str, role: Option<&str>) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let mut manifest = String::from(
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/tx']\n",
    );
    let mut voter = source;
    // A stored record needs a module that holds only types.
    if source.starts_with("Row(") {
        let (record, equations) = source.split_once('\n').unwrap();
        fs::write(root.join("src/domain.aivl"), record).unwrap();
        manifest = manifest.replace("'aiv/tx'", "'aiv/tx','domain'")
            // The voter uses only the type of the record and calls nothing in its module.
            + "calls=[]\n[modules.domain]\n";
        voter = equations;
    }
    fs::write(root.join("src/main.aivl"), voter).unwrap();
    if let Some(role) = role {
        manifest.push_str(&format!(
            "[postgres]\nrole='{role}'\n"
        ));
    }
    projects::modules(&root, &manifest);
    let output = command(KIT)
        .arg("build")
        .arg(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    // Keep the private mode of the fixture when copying the local ledger key.
    fs::copy(RootKey::of("local", KEY).path(), root.join("root.key")).unwrap();
    dir
}

/// A directory has no name that anybody gave it, so it takes a file for any namespace.
fn ledger(dir: &TempDir) -> Command {
    let mut cmd = command("escript");
    cmd.current_dir(dir.path())
        .env("AIV_KEY_FILE", dir.path().join("root.key"))
        .args(["build/main.escript", "--ledger", "store"]);
    cmd
}

struct Host(Child, BufReader<ChildStdout>);

impl Host {
    fn start(dir: &TempDir, args: &[&str]) -> Self {
        Self::spawn(ledger(dir).args(args))
    }

    fn postgres(database: &Database, port: bool) -> Self {
        let mut command = database.worker();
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

/// The time to write a number grows with the square of its length.
#[test]
fn a_long_integer_is_no_request() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &[]);
    let with = |id: &str, version: u64, digits: &str| {
        let next = write(id, version, 1).to_string();
        next.replace(r#""amount":1"#, &format!(r#""amount":{digits}"#))
    };
    let nines = "9".repeat(2466);
    app.send(&with("long", 0, &"9".repeat(1_000_000)));
    assert_eq!(app.receive(), r#"{"error":"invalid"}"#);
    app.send(&with("a", 0, &nines));
    assert_eq!(
        serde_json::from_str::<Value>(&app.receive()).unwrap(),
        receipt("a", 1)
    );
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
fn file_ledger_rejects_missing_or_incorrect_keys_and_altered_frames() {
    let dir = build(TYPED_VOTER);
    let mut host = Host::start(&dir, &[]);
    let input = write("private_id", 0, 7);
    assert_eq!(host.ask(input.clone()), receipt("private_id", 1));
    drop(host);
    let file = dir.path().join("store/1.commit");
    let mut bytes = fs::read(&file).unwrap();
    assert!(!bytes.windows(10).any(|w| w == b"private_id"));
    for cmd in [
        ledger(&dir).env_remove("AIV_KEY_FILE"),
        ledger(&dir).env("AIV_KEY_FILE", &RootKey::of("local", NEXT_KEY)),
    ] {
        let out = cmd.output().unwrap();
        assert_eq!(out.status.code(), Some(79));
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains(NEXT_KEY));
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
    // The port in the lease keeps a second host of this computer out. With another one, as after a
    // move to a computer where it is taken, every record is still there.
    let lease = dir.path().join("store/lease");
    let mut own = fs::read(&lease).unwrap();
    let free = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    own[4..6].copy_from_slice(&free.to_be_bytes());
    fs::write(lease, own).unwrap();
    let mut host = Host::start(&dir, &[]);
    assert_eq!(host.ask(input), receipt("private_id", 1));
    drop(host);
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(file, bytes).unwrap();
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
    let output = command("escript")
        .arg(other.path().join("build/main.escript"))
        .arg("--ledger")
        .arg(dir.path().join("store"))
        .env("AIV_KEY_FILE", dir.path().join("root.key"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(79));
    assert!(String::from_utf8_lossy(&output.stderr).contains("do not open for this program"), "{output:?}");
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

/// Nobody needs a token to open a connection and say nothing, or to announce a
/// body that never comes. There are 16 turns and more of these clients.
#[test]
fn silent_connections_do_not_delay_a_request() {
    let dir = build(VOTER);
    let mut app = Host::start(&dir, &["--port", "0"]);
    let host = app.address();
    let head = format!(
        "POST / HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: 9\r\n\r\n"
    );
    let silent: Vec<_> = (0..80)
        .map(|i| {
            let mut socket = TcpStream::connect(&host).unwrap();
            if i % 2 == 0 {
                socket.write_all(head.as_bytes()).unwrap();
            }
            socket
        })
        .collect();
    thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    post(&host, &read(), "", 200);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    // Their places come back, and every turn does.
    drop(silent);
    for _ in 0..40 {
        post(&host, &read(), "", 200);
    }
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
fn postgres_dry_run_shows_the_append_only_policy_without_credentials() {
    let dir = build(TYPED_VOTER);
    let inspected = command(KIT).arg("inspect").arg(dir.path()).arg("--json")
        .env_remove("AIV_KEY_FILE").output().unwrap();
    assert!(inspected.status.success(), "{inspected:?}");
    let report: Value = serde_json::from_slice(&inspected.stdout).unwrap();
    assert_eq!(report["required_storage_format"], 1);
    let out = command(KIT)
        .arg("deploy")
        .arg(dir.path())
        .args(["--postgres", "preview", "--dry-run"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let sql = String::from_utf8(out.stdout).unwrap();
    for required in [
        "CREATE SCHEMA aiv_tx_preview",
        "CREATE TABLE aiv_tx_preview.ledger",
        "FORCE ROW LEVEL SECURITY",
        "CURRENT_USER = SESSION_USER",
        "GRANT SELECT ON TABLE aiv_tx_preview.contract TO \"local_app\"",
        "GRANT INSERT ON TABLE aiv_tx_preview.ledger TO \"local_app\"",
        "storage_format integer NOT NULL CONSTRAINT contract_storage_format_1_check CHECK ((storage_format = 1))",
        "VALUES (true, 1, $1, $2)",
        "GRANT SELECT ON TABLE aiv_tx_preview.keys TO \"local_app\"",
        "INSERT INTO aiv_tx_preview.keys (holder, mark, sealed) VALUES ($1, $2, $3)",
    ] {
        assert!(sql.contains(required), "missing {required} in {sql}");
    }
    for forbidden in ["GRANT UPDATE", "GRANT DELETE", "GRANT ALL", "GRANT INSERT ON TABLE aiv_tx_preview.keys", "AIV_KEY_FILE"] {
        assert!(!sql.contains(forbidden));
    }
}

#[test]
fn non_transaction_entries_cannot_start_a_ledger() {
    for source in ["main = 0", "main value Value = value"] {
        let dir = build_for(source, None);
        assert_eq!(ledger(&dir).output().unwrap().status.code(), Some(64));
        assert!(!dir.path().join("store").exists());
    }
}

fn test_database_url() -> String {
    std::env::var("AIV_TEST_DATABASE_URL")
        .expect("Set AIV_TEST_DATABASE_URL to a disposable local PostgreSQL database")
}

// A disposable login and schema per test isolate even the DDL fault cases.
// Only deploy, migrate and independent test probes have administrator access.
struct Database {
    admin: Client,
    dir: TempDir,
    ns: String,
    role: String,
    app_url: String,
    key: RootKey,
}

impl Database {
    fn new(source: &str) -> Self {
        let mut db = Self::empty(source);
        let deploy = db.cli("deploy").output().unwrap();
        db.assert_redacted(&deploy);
        assert!(deploy.status.success(), "{deploy:?}");
        let report: Value = serde_json::from_slice(&deploy.stdout).unwrap();
        assert_eq!(report["storage_format"], 1);
        db.open_schema();
        db
    }

    fn empty(source: &str) -> Self {
        let url = test_database_url();
        let (scheme, address) = url.split_once("://").unwrap();
        let (_, endpoint) = address.split_once('@').unwrap();
        assert!(matches!(scheme, "postgres" | "postgresql"));
        assert!(!endpoint.contains(['@', ',', '?', '#']));
        assert!(matches!(
            endpoint.split([':', '/']).next(),
            Some("127.0.0.1" | "localhost")
        ));
        let mut admin = Client::connect(&url, NoTls).unwrap();
        let ids = admin
            .query_one(
                "SELECT replace(gen_random_uuid()::text, '-', ''),
                        replace(gen_random_uuid()::text, '-', '')",
                &[],
            )
            .unwrap();
        let id: String = ids.get(0);
        let password: String = ids.get(1);
        let ns = format!("t_{id}");
        let role = format!("app_{id}");
        let app_url = format!("{scheme}://{role}:{password}@{endpoint}");
        let dir = build_for(source, Some(&role));
        assert!(
            admin
                .query_one(
                    "SELECT to_regnamespace($1) IS NULL",
                    &[&format!("aiv_tx_{ns}")]
                )
                .unwrap()
                .get::<_, bool>(0)
        );
        admin
            .batch_execute(&format!(
                "CREATE ROLE {role} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        Self {
            admin,
            dir,
            key: RootKey::of(&ns, KEY),
            ns,
            role,
            app_url,
        }
    }

    fn open_schema(&mut self) {
        self.admin
            .batch_execute(&format!("SET search_path TO aiv_tx_{}, pg_temp", self.ns))
            .unwrap();
    }

    fn cli(&self, action: &str) -> Command {
        let mut cmd = command(KIT);
        cmd.arg(action)
            .arg(self.dir.path())
            .env("AIV_KEY_FILE", &self.key)
            .args(["--postgres", &self.ns]);
        if matches!(action, "deploy" | "migrate") {
            cmd.env("AIV_ADMIN_DATABASE_URL", test_database_url());
        } else {
            cmd.env("AIV_DATABASE_URL", &self.app_url);
        }
        cmd
    }

    fn worker(&self) -> Command {
        let mut cmd = command("escript");
        cmd.current_dir(self.dir.path())
            .env("AIV_KEY_FILE", &self.key)
            .env("AIV_DATABASE_URL", &self.app_url)
            .args(["build/main.escript", "--postgres", &self.ns]);
        cmd
    }

    /// The new key in the first line and the old one in the second.
    fn prepare_rotation(&mut self) {
        let old = std::mem::replace(&mut self.key, RootKey::of(&self.ns, NEXT_KEY));
        self.key.write(&(self.key.line() + &old.line()));
    }

    fn migrate(&self) -> Command {
        self.cli("migrate")
    }

    fn rotated_host(&self) -> Host {
        let said = self.assert_refused(self.worker().env("AIV_KEY_FILE", &RootKey::of(&self.ns, KEY)), 79);
        assert!(said.contains("is not the one that wraps the keys"), "{said}");
        self.key.settle();
        Host::spawn(&mut self.worker())
    }

    fn assert_redacted(&self, out: &Output) {
        let app_password = self
            .app_url
            .split_once('@')
            .unwrap()
            .0
            .rsplit(':')
            .next()
            .unwrap();
        for bytes in [&out.stdout, &out.stderr] {
            let message = String::from_utf8_lossy(bytes);
            for secret in [KEY, NEXT_KEY, app_password, &test_database_url()] {
                assert!(
                    !message.contains(secret),
                    "Credential leaked by host or CLI"
                );
            }
        }
    }

    #[track_caller]
    fn assert_refused(&self, cmd: &mut Command, status: i32) -> String {
        let out = cmd.output().unwrap();
        self.assert_redacted(&out);
        assert_eq!(out.status.code(), Some(status), "{out:?}");
        assert!(out.stdout.is_empty());
        String::from_utf8(out.stderr).unwrap()
    }

    // Include tuple versions to catch an audit that rewrites rows in place.
    fn snapshot(&mut self) -> Value {
        self.admin.query_one(
            "SELECT jsonb_build_object(
                'contract', (SELECT jsonb_build_array(c.xmin, c) FROM contract c),
                'keys', (SELECT jsonb_build_array(k.xmin, k) FROM keys k),
                'ledger', (SELECT jsonb_agg(jsonb_build_array(l.xmin, l) ORDER BY revision) FROM ledger l),
                'tables', (SELECT jsonb_agg(jsonb_build_array(oid, xmin, relacl, relrowsecurity,
                               relforcerowsecurity) ORDER BY oid) FROM pg_class
                           WHERE oid IN ('contract'::regclass, 'keys'::regclass, 'ledger'::regclass)),
                'policies', (SELECT jsonb_agg(jsonb_build_array(p.xmin, p) ORDER BY p.oid)
                             FROM pg_policy p WHERE polrelid IN ('contract'::regclass, 'keys'::regclass, 'ledger'::regclass)))",
            &[],
        ).unwrap().get(0)
    }

    fn audit(&mut self, args: &[&str], expect_ok: bool) {
        let before = self.snapshot();
        let out = self
            .cli("audit")
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        self.assert_redacted(&out);
        assert_eq!(out.status.success(), expect_ok, "{out:?}");
        let json = if expect_ok { &out.stdout } else { &out.stderr };
        let report: Value = serde_json::from_slice(json).unwrap_or_else(|_| panic!("{out:?}"));
        assert_eq!(report["ok"], expect_ok, "{report}");
        if expect_ok {
            assert_eq!(report["issues"], json!([]));
            assert_eq!(report["storage_format"], 1);
            if args.contains(&"--deep") {
                assert_eq!(report["history_rows"], self.count());
            } else {
                assert!(report["history_rows"].is_null());
            }
        } else {
            assert_eq!(report["code"], "P404", "{report}");
            if !args.contains(&"--deep") {
                assert!(!report["issues"].as_array().unwrap().is_empty(), "{report}");
            }
        }
        assert_eq!(self.snapshot(), before, "audit changed the database");
    }

    fn count(&mut self) -> i64 {
        self.admin
            .query_one("SELECT count(*) FROM ledger", &[])
            .unwrap()
            .get(0)
    }

    fn toggle_frame(&mut self, version: i64) {
        assert_eq!(
            self.admin.execute(
                "UPDATE ledger SET frame=set_byte(frame,0,get_byte(frame,0) # 1) WHERE revision=$1",
                &[&version],
            ).unwrap(), 1
        );
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        let result = self.admin.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {};",
            self.ns, self.role
        ));
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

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
fn postgres_format_inventory_reads_only_the_declaration_without_a_key() {
    let mut db = Database::new(VOTER);
    let inspect = |db: &mut Database, expected: Option<Value>| {
        let before = db.snapshot();
        let out = db.cli("audit").args(["--format-only", "--json"])
            .env_remove("AIV_KEY_FILE").output().unwrap();
        db.assert_redacted(&out);
        assert_eq!(db.snapshot(), before);
        assert_eq!(out.status.success(), expected.is_some(), "{out:?}");
        if let Some(number) = expected {
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report.get("declared_storage_format"), Some(&number));
            assert!(report.get("ok").is_none());
            assert_eq!(report["namespace"], db.ns);
        }
    };
    inspect(&mut db, Some(json!(1)));
    // A missing contract must never look like an unnumbered table.
    db.admin.batch_execute("ALTER TABLE contract RENAME TO saved_contract").unwrap();
    let missing = db.cli("audit").arg("--format-only")
        .env_remove("AIV_KEY_FILE").output().unwrap();
    db.assert_redacted(&missing);
    assert!(!missing.status.success(), "{missing:?}");
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Missing contract table"), "{missing:?}");
    db.admin.batch_execute("ALTER TABLE saved_contract RENAME TO contract").unwrap();
    inspect(&mut db, Some(json!(1)));
    db.admin.batch_execute("ALTER TABLE contract DROP COLUMN storage_format").unwrap();
    inspect(&mut db, Some(Value::Null));
    db.admin.batch_execute("ALTER TABLE contract ADD COLUMN storage_format integer NOT NULL
        DEFAULT 77 CHECK (storage_format = 77)").unwrap();
    inspect(&mut db, Some(json!(77)));
    db.admin.batch_execute("ALTER TABLE contract DROP CONSTRAINT contract_storage_format_check").unwrap();
    inspect(&mut db, None);
    for mode in ["--deep", "--active", "--erased=missing"] {
        let out = db.cli("audit").args(["--format-only", mode]).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
    }
}

const OTHER_STORAGE_FORMATS: [(&str, &str); 2] = [
    ("ALTER TABLE contract DROP CONSTRAINT contract_storage_format_1_check;
      UPDATE contract SET storage_format=77;
      ALTER TABLE contract ADD CONSTRAINT contract_storage_format_1_check CHECK (storage_format = 77)", "77"),
    ("ALTER TABLE contract DROP COLUMN storage_format", "unnumbered"),
];

#[test]
fn postgres_storage_format_refuses_old_or_unknown_namespaces_without_repair() {
    let mut db = Database::new(TYPED_VOTER);
    let mut host = Host::postgres(&db, false);
    assert_eq!(host.ask(write("initial", 0, 7)), receipt("initial", 1));
    drop(host);
    db.audit(&["--deep"], true);
    for (sql, label) in OTHER_STORAGE_FORMATS {
        db.admin.batch_execute(sql).unwrap();
        let before = db.snapshot();
        let startup = db.assert_refused(&mut db.worker(), 74);
        assert!(startup.contains("storage format") && startup.contains(label), "{startup}");
        db.audit(&[], false);
        let out = db.cli("deploy").output().unwrap();
        db.assert_redacted(&out);
        assert!(!out.status.success());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains("Unsupported storage format") && error.contains(label), "{error}");
        assert_eq!(db.snapshot(), before, "the failed deployment changed data");
    }
}

#[test]
fn postgres_migrate_names_the_wrong_storage_format_before_writing() {
    let mut db = Database::new(TYPED_VOTER);
    let mut host = Host::postgres(&db, false);
    assert_eq!(host.ask(write("initial", 0, 7)), receipt("initial", 1));
    drop(host);
    db.prepare_rotation();
    for (change, label) in OTHER_STORAGE_FORMATS {
        db.admin.batch_execute(change).unwrap();
        let before = db.snapshot();
        // The two-line file must leave the entire P404 diagnostic readable as JSON.
        db.audit(&[], false);
        for leaked in [false, true] {
            let mut command = db.migrate();
            if leaked {
                command.arg("--leaked");
            }
            let out = command.output().unwrap();
            db.assert_redacted(&out);
            assert!(!out.status.success());
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(error.contains("P404 · Nothing was changed. Unsupported storage format") && error.contains(label), "{error}");
            assert!(!error.contains("P405"), "{error}");
            assert_eq!(db.snapshot(), before, "the failed migration changed data");
        }
    }
}

#[test]
fn postgres_two_first_deployments_cannot_replace_the_winner() {
    let mut db = Database::empty(VOTER);
    // Both clients must see an absent namespace before either can create it.
    let mut lock = Client::connect(&test_database_url(), NoTls).unwrap();
    let mut tx = lock.transaction().unwrap();
    tx.query_one("SELECT pg_advisory_xact_lock(1095325200, hashtext($1))", &[&db.ns]).unwrap();
    let start = || db.cli("deploy").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut jobs = [start(), start()];
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let waiting: i64 = tx.query_one("SELECT count(*) FROM pg_locks WHERE locktype='advisory'
            AND classid=1095325200 AND objid=hashtext($1)::oid AND NOT granted", &[&db.ns]).unwrap().get(0);
        if waiting == 2 { break; }
        if jobs.iter_mut().any(|job| job.try_wait().unwrap().is_some()) {
            tx.rollback().unwrap();
            let results = jobs.map(|job| job.wait_with_output().unwrap());
            for result in &results { db.assert_redacted(result); }
            panic!("a client exited before both deployments reached the lock: {results:?}");
        }
        assert!(Instant::now() < deadline, "both clients must reach the deployment lock");
        thread::sleep(Duration::from_millis(20));
    }
    tx.commit().unwrap();
    let results = jobs.map(|job| job.wait_with_output().unwrap());
    assert_eq!(results.iter().filter(|out| out.status.success()).count(), 1);
    for result in &results {
        db.assert_redacted(result);
        if !result.status.success() {
            assert!(String::from_utf8_lossy(&result.stderr).contains("Retry deployment"));
        }
    }
    db.open_schema();
    let before = db.snapshot();
    assert!(db.cli("deploy").output().unwrap().status.success());
    db.audit(&[], true);
    assert_eq!(db.snapshot(), before);
}

#[test]
fn postgres_two_independent_hosts_serialize_and_recover_around_kills() {
    let mut db = Database::new(VOTER);
    let mut a = Host::postgres(&db, true);
    let mut b = Host::postgres(&db, true);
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
    let mut app = Host::postgres(&db, false);
    assert_eq!(app.ask(read())["version"], 2);
    app.send(&write("c", 2, -1).to_string());
    let held = |db: &mut Database| {
        db.admin
            .query_one(
                "SELECT EXISTS(SELECT FROM pg_locks JOIN pg_stat_activity USING (pid)
             WHERE locktype='advisory' AND classid=1095325202 AND usename=$1 AND granted)",
                &[&db.role],
            )
            .unwrap()
            .get::<_, bool>(0)
    };
    wait_for(|| held(&mut db));
    drop(app);
    wait_for(|| !held(&mut db));

    let mut app = Host::postgres(&db, false);
    assert_eq!(app.ask(read())["version"], 2);
    app.send(&write("c", 2, 20).to_string());
    // Kill after PostgreSQL exposes the commit but before the client reads.
    wait_for(|| db.count() == 3);
    drop(app);
    let mut app = Host::postgres(&db, false);
    assert_eq!(app.ask(write("c", 2, 20)), receipt("c", 3));
    assert_eq!(app.ask(write("a", 0, 1)), receipt("a", 1));
    assert_eq!(
        app.ask(read()),
        json!({"key":"item","version":3,"value":{"amount":20}})
    );
    assert_eq!(db.count(), 3);
    // A corrupted row must abort the DB transaction. Both the vote and an
    // idempotent retry must fail closed until the storage fault is fixed.
    db.toggle_frame(3);
    for data in [read(), write("c", 2, 20), write("d", 3, 21)] {
        assert_eq!(app.ask(data), json!({"error":"unavailable"}));
    }
    db.toggle_frame(3);
    assert_eq!(app.ask(write("c", 2, 20)), receipt("c", 3));
    assert_eq!(app.ask(read())["version"], 3);
    drop(app);
    let typed = build_for(TYPED_VOTER, Some(&db.role));
    let said = db.assert_refused(db.worker().current_dir(typed.path()), 79);
    assert!(said.contains("do not open for this program"), "{said}");
    assert_eq!(db.count(), 3);
}

#[test]
fn postgres_audit_detects_policy_and_grant_drift_without_repairing_it() {
    let mut db = Database::new(TYPED_VOTER);
    let mut host = Host::postgres(&db, false);
    assert_eq!(host.ask(write("initial", 0, 7)), receipt("initial", 1));
    drop(host);
    db.audit(&[], true);

    // Test the generated permissions directly through the real application
    // login. A successful read proves a bad connection cannot pass the test.
    let mut app = Client::connect(&db.app_url, NoTls).unwrap();
    app.batch_execute(&format!("SET search_path TO aiv_tx_{}, pg_temp", db.ns))
        .unwrap();
    let row = app.query_one("SELECT revision FROM ledger", &[]).unwrap();
    assert_eq!(row.get::<_, i64>(0), 1);
    for sql in [
        "UPDATE ledger SET revision=2",
        "DELETE FROM ledger",
        "TRUNCATE ledger",
        "UPDATE contract SET proof=shape",
        "INSERT INTO contract SELECT * FROM contract",
        "DELETE FROM contract",
        "UPDATE keys SET sealed=mark",
        "INSERT INTO keys SELECT * FROM keys",
        "DELETE FROM keys",
        "ALTER TABLE ledger DISABLE ROW LEVEL SECURITY",
        "CREATE TABLE another_table (id bigint)",
    ] {
        let error = app.batch_execute(sql).expect_err(sql);
        assert_eq!(
            error.code(),
            Some(&postgres::error::SqlState::INSUFFICIENT_PRIVILEGE),
            "{sql}: {error}"
        );
    }
    drop(app);
    assert_eq!(db.count(), 1);

    // The granted role alone is insufficient. A different session assuming
    // that role sees no rows and cannot append a well-formed opaque row.
    let mut impersonator = db.admin.transaction().unwrap();
    impersonator
        .batch_execute(&format!("SET LOCAL ROLE {}", db.role))
        .unwrap();
    assert!(
        impersonator
            .query("SELECT * FROM ledger", &[])
            .unwrap()
            .is_empty()
    );
    let denied = impersonator
        .execute(
            "INSERT INTO ledger VALUES ($1,$2,1,$3)",
            &[&vec![1u8; 32], &vec![2u8; 32], &vec![3u8; 212]],
        )
        .unwrap_err();
    assert_eq!(
        denied.code(),
        Some(&postgres::error::SqlState::INSUFFICIENT_PRIVILEGE)
    );
    impersonator.rollback().unwrap();

    for (change, restore) in [
        (
            "ALTER TABLE ledger DISABLE ROW LEVEL SECURITY",
            "ALTER TABLE ledger ENABLE ROW LEVEL SECURITY",
        ),
        (
            "CREATE POLICY extra ON ledger USING (true)",
            "DROP POLICY extra ON ledger",
        ),
        (
            "ALTER POLICY service_read ON ledger USING (true)",
            "ALTER POLICY service_read ON ledger USING
                (CURRENT_USER = SESSION_USER AND CURRENT_USER = '$role'::name)",
        ),
        (
            "CREATE FUNCTION extra() RETURNS bool LANGUAGE SQL AS 'SELECT true'",
            "DROP FUNCTION extra()",
        ),
        (
            "GRANT UPDATE ON ledger TO $role",
            "REVOKE UPDATE ON ledger FROM $role",
        ),
        (
            "GRANT UPDATE ON keys TO $role",
            "REVOKE UPDATE ON keys FROM $role",
        ),
        (
            "GRANT UPDATE (frame) ON ledger TO $role",
            "REVOKE UPDATE (frame) ON ledger FROM $role",
        ),
        (
            "REVOKE INSERT ON ledger FROM $role",
            "GRANT INSERT ON ledger TO $role",
        ),
    ] {
        db.admin
            .batch_execute(&change.replace("$role", &db.role))
            .unwrap();
        db.audit(&[], false);
        let failure = db.assert_refused(&mut db.worker(), 74);
        assert!(!failure.contains("Unsupported storage format"), "{failure}");
        db.admin
            .batch_execute(&restore.replace("$role", &db.role))
            .unwrap();
    }
    db.audit(&[], true);
}

#[test]
fn postgres_refuses_missing_invalid_or_wrong_keys_and_admin_login() {
    let mut db = Database::new(TYPED_VOTER);
    let before = db.snapshot();
    let [next, short, other] = [&*db.ns, &db.ns, "desk"].map(|ns| RootKey::of(ns, NEXT_KEY));
    short.write("not-a-key");
    for (cmd, status, says) in [
        (db.worker().env_remove("AIV_KEY_FILE"), 79, "Set AIV_KEY_FILE to the absolute path of the file with the root key of the namespace t_"),
        (db.worker().env("AIV_KEY_FILE", &short), 79, "Line 1 is not the name of the namespace"),
        (db.worker().env("AIV_KEY_FILE", &next), 79, "is not the one that wraps the keys of t_"),
        (db.worker().env("AIV_KEY_FILE", &other), 79, "It is for the namespace desk and not for t_"),
        (db.worker().env("AIV_DATABASE_URL", test_database_url()), 74, "Aiv ledger unavailable."),
    ] {
        let said = db.assert_refused(cmd, status);
        assert!(said.contains(says), "{said}");
        assert_eq!(db.snapshot(), before);
    }
    let mut host = Host::postgres(&db, false);
    assert_eq!(host.ask(write("initial", 0, 7)), receipt("initial", 1));
}

/// Only the row with the wrapped keys is another one. No record is touched, and a host that runs
/// does not notice.
#[test]
fn postgres_another_root_key_touches_one_row_and_no_host_stops() {
    let mut db = Database::new(TYPED_VOTER);
    let mut old = Host::postgres(&db, true);
    let address = old.address();
    let ask = |frame: &Value| serde_json::from_str::<Value>(&post(&address, frame, "", 200)).unwrap();
    assert_eq!(ask(&write("a", 0, 7)), receipt("a", 1));
    assert_eq!(ask(&write("b", 1, 11)), receipt("b", 2));

    db.prepare_rotation();
    let before = db.snapshot();
    let [new, first] = [NEXT_KEY, KEY].map(|key| RootKey::of(&db.ns, key).line());
    let stranger = first.replace("1e1f", "1e20");
    // A single line never establishes that either kind of rotation is complete.
    for line in [&first, &new] {
        db.key.write(line);
        for leaked in [false, true] {
            let mut command = db.migrate();
            if leaked {
                command.arg("--leaked");
            }
            let out = command.output().unwrap();
            db.assert_redacted(&out);
            assert!(!out.status.success() && out.stdout.is_empty());
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(said.contains("P405") && said.contains("aivk migrate needs both root keys"), "{said}");
            assert!(!said.contains("This change is done."), "{said}");
            assert_eq!(db.snapshot(), before);
        }
    }
    for (lines, code, part) in [
        (new.clone() + "short\n", "P403", "Line 2 is not the name of the namespace"),
        (new.clone() + &stranger, "P405", "is not the one that wraps the keys of t_"),
        (first.clone() + &first, "P403", "Both lines have the same key."),
        (first.clone() + &new, "P405", "already wraps the keys of t_"),
    ] {
        db.key.write(&lines);
        let out = db.migrate().output().unwrap();
        db.assert_redacted(&out);
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains(code) && said.contains(part), "{said}");
        assert_eq!(db.snapshot(), before);
    }
    // Between the edit of the file and the command nothing starts with the new key, and it says why.
    db.key.write(&(new + &first));
    let told = "The second line of the file that AIV_KEY_FILE names has the root key that wraps the keys of t_";
    let said = db.assert_refused(&mut db.worker(), 79);
    assert!(said.contains(told) && said.contains("run aivk migrate PROJECT --postgres t_"), "{said}");
    let early = db.cli("audit").output().unwrap();
    let said = String::from_utf8_lossy(&early.stderr);
    assert!(!early.status.success() && said.contains("P403") && said.contains(told), "{said}");
    assert!(said.contains("The file with the root key has a second line."), "{said}");
    let machine = db.cli("audit").arg("--json").output().unwrap();
    db.assert_redacted(&machine);
    assert!(!machine.status.success() && machine.stdout.is_empty());
    let error: Value = serde_json::from_slice(&machine.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert_eq!(error["code"], "P403");
    assert!(error["message"].as_str().unwrap().contains(told), "{error}");
    assert_eq!(db.snapshot(), before);

    let success = db.migrate().output().unwrap();
    db.assert_redacted(&success);
    assert!(success.status.success() && success.stderr.is_empty(), "{success:?}");
    let report: Value = serde_json::from_slice(&success.stdout).unwrap();
    assert_eq!(report["rows"], 0);
    for part in ["No record was touched", "Now take the second line out of the file"] {
        assert!(report["note"].as_str().unwrap().contains(part), "{report}");
    }
    let after = db.snapshot();
    for part in ["contract", "ledger", "tables", "policies"] {
        assert_eq!(after[part], before[part], "{part}");
    }
    assert_ne!(after["keys"], before["keys"]);
    let again = db.migrate().output().unwrap();
    assert!(String::from_utf8_lossy(&again.stderr).contains("already wraps the keys of t_"), "{again:?}");

    // One that starts with both lines takes the first one and says that there is a second.
    let both = db.worker().output().unwrap();
    db.assert_redacted(&both);
    assert!(both.status.success() && String::from_utf8_lossy(&both.stderr).contains("has a second line."), "{both:?}");

    // Both hosts read what the other one writes, each with the root of its own start.
    let mut new = db.rotated_host();
    assert_eq!(new.ask(write("a", 0, 7)), receipt("a", 1));
    assert_eq!(new.ask(write("c", 2, 12)), receipt("c", 3));
    assert_eq!(ask(&read()), json!({"key":"item","version":3,"value":{"amount":12}}));
    assert_eq!(ask(&write("d", 3, 13)), receipt("d", 4));
    assert_eq!(new.ask(read()), json!({"key":"item","version":4,"value":{"amount":13}}));
    assert_eq!(db.count(), 4);
}

/// Without this row nobody opens a record, and a changed one opens nothing.
#[test]
fn postgres_the_row_of_the_keys_is_needed_and_opens_as_it_was_written() {
    let mut db = Database::new(TYPED_VOTER);
    let kept = "CREATE TEMP TABLE kept AS SELECT * FROM keys";
    db.admin.batch_execute(kept).unwrap();
    for (change, status, says) in [
        ("DELETE FROM keys", 74, "The keys of the service are gone"),
        ("UPDATE keys SET sealed = set_byte(sealed, 40, get_byte(sealed, 40) # 1)", 79, "key confirmation"),
        ("UPDATE keys SET mark = set_byte(mark, 0, get_byte(mark, 0) # 1)", 79, "is not the one that wraps the keys"),
    ] {
        db.admin.batch_execute(change).unwrap();
        db.assert_refused(&mut db.worker(), status);
        let out = db.cli("audit").output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains(says), "{change}: {said}");
        if change == "DELETE FROM keys" {
            let before = db.snapshot();
            let retry = db.cli("deploy").output().unwrap();
            assert!(!retry.status.success());
            assert!(String::from_utf8_lossy(&retry.stderr).contains(says));
            assert_eq!(db.snapshot(), before);
        }
        db.admin.batch_execute("DELETE FROM keys; INSERT INTO keys SELECT * FROM pg_temp.kept").unwrap();
    }
    db.audit(&["--deep"], true);
}

/// After a leak every value has another key, in one transaction, and a host with the old ones stops.
#[test]
fn postgres_a_change_after_a_leak_is_atomic_and_retires_open_hosts() {
    let mut db = Database::new(TYPED_VOTER);
    let mut old = Host::postgres(&db, true);
    let address = old.address();
    let ask = |frame: &Value, status| serde_json::from_str::<Value>(&post(&address, frame, "", status)).unwrap();
    let first = write("private_request", 0, 7);
    // Corrupt the first record after a full migration batch.
    let last = write("last", 16, 8);
    assert_eq!(ask(&first, 200), receipt("private_request", 1));
    for version in 1..16 {
        let id = format!("request_{version}");
        assert_eq!(ask(&write(&id, version, 7), 200), receipt(&id, version + 1));
    }
    assert_eq!(ask(&last, 200), receipt("last", 17));
    let rows = |db: &mut Database| {
        db.admin
            .query(
                "SELECT request_id,entity_key,frame FROM ledger ORDER BY revision",
                &[],
            )
            .unwrap()
            .iter()
            .map(|row| [row.get::<_, Vec<u8>>(0), row.get(1), row.get(2)])
            .collect::<Vec<_>>()
    };
    let original = rows(&mut db);
    assert_eq!(original.len(), 17);
    assert_eq!(original[0][1], original[1][1]);
    assert_ne!(original[0][0], original[1][0]);
    for [id, key, frame] in &original {
        assert_eq!((id.len(), key.len(), frame[0]), (32, 32, 1));
        assert!(!frame.windows(15).any(|w| w == b"private_request"));
        assert!(!frame.windows(6).any(|w| w == b"amount"));
    }

    db.toggle_frame(17);
    db.audit(&[], true);
    db.audit(&["--deep"], false);
    db.prepare_rotation();
    let damaged = db.snapshot();
    let failed = db.migrate().arg("--leaked").output().unwrap();
    db.assert_redacted(&failed);
    assert!(!failed.status.success(), "{failed:?}");
    assert_eq!(db.snapshot(), damaged, "migration committed only a prefix");
    db.toggle_frame(17);
    assert_eq!(ask(&last, 200), receipt("last", 17));
    let success = db.migrate().arg("--leaked").output().unwrap();
    db.assert_redacted(&success);
    assert!(success.status.success(), "{success:?}");
    let report: Value = serde_json::from_slice(&success.stdout).unwrap();
    assert_eq!(report["rows"], 17);

    let after = db.snapshot();
    assert_ne!(after["contract"][1]["proof"], damaged["contract"][1]["proof"]);
    assert_eq!(after["contract"][1]["shape"], damaged["contract"][1]["shape"]);
    let rotated = rows(&mut db);
    assert_eq!(rotated.len(), original.len());
    for (before, after) in original.iter().zip(rotated.iter()) {
        for (old, new) in before.iter().zip(after.iter()) {
            assert_ne!(old, new, "unchanged index or frame");
        }
        assert_eq!(after[2][0], 2);
    }
    // A cold key would not encounter any old ciphertext during a lookup.
    // The host must still reject it before inserting under the retired key.
    let fresh = json!({"key":"fresh","id":"fresh","version":0,"value":{"amount":1}});
    for input in [read(), json!({"key":"absent"}), first.clone(), fresh] {
        assert_eq!(ask(&input, 503), json!({"error":"unavailable"}));
    }
    drop(old);
    assert_eq!(db.count(), 17);
    db.audit(&["--deep"], true);

    let mut new = db.rotated_host();
    assert_eq!(new.ask(first), receipt("private_request", 1));
    assert_eq!(new.ask(last), receipt("last", 17));
    assert_eq!(
        new.ask(read()),
        json!({"key":"item","version":17,"value":{"amount":8}})
    );
    assert_eq!(new.ask(write("after", 17, 9)), receipt("after", 18));
    assert_eq!(db.count(), 18);
}

#[test]
fn unavailable_database_does_not_start_a_listener_or_echo_credentials() {
    let dir = build(VOTER);
    // Hold a local port without speaking PostgreSQL. The pool must fail
    // startup instead of serving requests from an empty in-memory fallback.
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    socket.set_nonblocking(true).unwrap();
    let address = socket.local_addr().unwrap();
    let key = RootKey::of("test", KEY);
    let mut app = command("escript")
        .current_dir(dir.path())
        .env("AIV_KEY_FILE", &key)
        .env(
            "AIV_DATABASE_URL",
            format!("postgresql://local_app:sentinel@{address}/db"),
        )
        .args(["build/main.escript", "--postgres", "test", "--port", "0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let mut connection = None;
    while app.try_wait().unwrap().is_none() {
        if connection.is_none() {
            connection = socket.accept().ok();
        }
        if start.elapsed() > Duration::from_secs(12) {
            let _ = app.kill();
            let _ = app.wait();
            panic!("database unavailable but host kept running");
        }
        thread::sleep(Duration::from_millis(25));
    }
    let output = app.wait_with_output().unwrap();
    assert!(connection.is_some(), "host never contacted the database");
    assert_eq!(output.status.code(), Some(74));
    for bytes in [&output.stdout, &output.stderr] {
        let diagnostic = String::from_utf8_lossy(bytes);
        assert!(!diagnostic.contains("sentinel"));
        assert!(!diagnostic.contains(KEY));
    }
    assert!(
        output.stdout.is_empty(),
        "unexpected stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn postgres_failed_commit_returns_no_receipt_and_another_host_can_retry() {
    let mut db = Database::new(TYPED_VOTER);
    let mut a = Host::postgres(&db, true);
    let mut b = Host::postgres(&db, true);
    let (first, second) = (a.address(), b.address());
    let proposal = write("retry", 0, 7);

    // Sequence advances survive rollback, proving that the INSERT reached
    // the deferred check. The login has no privileges on this sequence.
    db.admin
        .batch_execute(&format!(
            "CREATE SEQUENCE attempts;
         CREATE FUNCTION fail_commit() RETURNS trigger LANGUAGE plpgsql
         SECURITY DEFINER SET search_path = pg_catalog AS $$
         BEGIN
             PERFORM nextval('aiv_tx_{}.attempts');
             RAISE EXCEPTION 'injected commit failure';
         END; $$;
         CREATE CONSTRAINT TRIGGER fail_commit AFTER INSERT ON ledger
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION fail_commit();",
            db.ns
        ))
        .unwrap();
    assert_eq!(
        post(&first, &proposal, "", 503),
        r#"{"error":"unavailable"}"#
    );
    let check = db
        .admin
        .query_one("SELECT is_called FROM attempts", &[])
        .unwrap();
    assert!(check.get::<_, bool>(0));
    assert_eq!(db.count(), 0);
    db.admin
        .batch_execute(
            "DROP TRIGGER fail_commit ON ledger;
             DROP FUNCTION fail_commit();
             DROP SEQUENCE attempts;",
        )
        .unwrap();

    let ack = post(&second, &proposal, "", 200);
    assert_eq!(
        serde_json::from_str::<Value>(&ack).unwrap(),
        receipt("retry", 1)
    );
    assert_eq!(post(&first, &proposal, "", 200), ack);
    let row = db
        .admin
        .query_one("SELECT revision, frame FROM ledger", &[])
        .unwrap();
    assert_eq!(row.get::<_, i64>(0), 1);
    let frame: Vec<u8> = row.get(1);
    assert!(!frame.windows(6).any(|w| w == b"amount"));
}

#[test]
fn postgres_trace_only_reports_settled_outcomes_and_timings() {
    let db = Database::new(TYPED_VOTER);
    let mut child = db
        .worker()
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
    db.assert_redacted(&out);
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
#[ignore = "timing only, requires AIV_TEST_DATABASE_URL and OTP"]
fn postgres_migration_measurement() {
    const ROWS: u64 = 1024;
    const VALUE_BYTES: usize = 1024;
    let voter = TYPED_VOTER.replace("amount Int", "amount Int, pad String");
    let mut db = Database::new(&voter);
    let mut old = Host::postgres(&db, true);
    let address = old.address();
    let sample = |version| {
        let id = format!("padded_{version}");
        let mut frame = write(&id, version, 1);
        frame["value"]["pad"] = json!("");
        let pad = VALUE_BYTES - frame["value"].to_string().len();
        frame["value"]["pad"] = json!("x".repeat(pad));
        assert_eq!(frame["value"].to_string().len(), VALUE_BYTES);
        (frame, receipt(&id, version + 1))
    };
    let mut plaintext = 0i64;
    for version in 0..ROWS {
        let (frame, expected) = sample(version);
        plaintext += frame.to_string().len() as i64;
        let ack: Value = serde_json::from_str(&post(&address, &frame, "", 200)).unwrap();
        assert_eq!(ack, expected);
    }
    drop(old);
    let sizes = |db: &mut Database| {
        let row = db
            .admin
            .query_one(
                "SELECT count(*),sum(octet_length(frame)),sum(octet_length(request_id)),
                    sum(octet_length(entity_key)) FROM ledger",
                &[],
            )
            .unwrap();
        assert_eq!(row.get::<_, i64>(0), ROWS as i64);
        [row.get::<_, i64>(1), row.get(2), row.get(3)]
    };
    let [frames, requests, entities] = sizes(&mut db);
    assert_eq!([requests, entities], [32 * ROWS as i64; 2]);

    // Each elapsed time includes CLI startup, compilation and verification.
    // Seeding, storage accounting and receipt checks stay outside the timers.
    db.prepare_rotation();
    let measure = |command: &mut Command, count: &str, rows: u64| {
        let start = Instant::now();
        let out = command.output().unwrap();
        let elapsed = start.elapsed().as_millis();
        db.assert_redacted(&out);
        assert!(out.status.success(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report[count], rows);
        elapsed
    };
    let planned = measure(&mut db.migrate(), "rows", 0);
    // And a third key after a leak.
    let third = db.key.next();
    let leaked = measure(db.migrate().arg("--leaked").env("AIV_KEY_FILE", &third), "rows", ROWS);
    third.settle();
    let deep = measure(db.cli("audit").args(["--deep", "--json"]).env("AIV_KEY_FILE", &third), "history_rows", ROWS);
    assert_eq!(sizes(&mut db), [frames, requests, entities]);
    let mut new = Host::spawn(db.worker().env("AIV_KEY_FILE", &third));
    for version in 0..ROWS {
        let (frame, expected) = sample(version);
        assert_eq!(new.ask(frame), expected);
    }
    assert_eq!(db.count(), ROWS as i64);
    println!(
        "{}",
        json!({
            "rows": ROWS, "value_bytes": VALUE_BYTES,
            "plaintext_frame_bytes": plaintext, "frame_bytes": frames,
            "request_id_bytes": requests, "entity_key_bytes": entities,
            "lookup_bytes": requests + entities, "planned_ms": planned, "leaked_ms": leaked,
            "deep_audit_ms": deep, "receipts_verified": ROWS
        })
    );
}

#[test]
#[ignore = "timing only, requires AIV_TEST_DATABASE_URL and OTP"]
fn postgres_http_measurement() {
    let mut db = Database::new(TYPED_VOTER);
    let mut host = Host::spawn(
        db.cli("serve")
            .env("ERL_FLAGS", "+S 2:2 +A 2")
            .args(["--port", "0"]),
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
    assert_eq!(db.count(), 1056);
}
