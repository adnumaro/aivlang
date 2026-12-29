#![cfg(feature = "server")]
//! Independent observations for a protected document profile. Credentials are
//! ephemeral, mutually distinct and never logged or committed to a fixture.
#![cfg(unix)]
mod grant_load;
#[path = "access_postgres/issuer.rs"]
mod issuer;
mod observer;
mod projects;
#[path = "access_postgres/publication.rs"]
mod publication;
#[path = "access_postgres/recipient.rs"]
mod recipient;
#[path = "access_postgres/web.rs"]
mod web;
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const PRIVATE: &str = "private-content-marker";

fn secret() -> String {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn digest(s: &str) -> String {
    fingerprint(s.as_bytes())
}
fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Fixture {
    kit: PathBuf,
    root: TempDir,
    admin: Client,
    admin_url: String,
    db: String,
    login: String,
    ns: String,
    owner: String,
    editor: String,
    member: String,
    /// Somebody whom the service knows, without a role on any record.
    stranger: String,
    key: String,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let res = self.admin.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {};",
            self.ns, self.login
        ));
        if !thread::panicking() {
            res.unwrap();
        }
    }
}
impl Fixture {
    fn new() -> Self {
        Self::with_review_role(false)
    }
    fn with_review_role(fixed: bool) -> Self {
        let admin_url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (_, endpoint) = admin_url.split_once('@').unwrap();
        assert!(
            !endpoint.contains(['@', ',', '?', '#'])
                && matches!(endpoint.split(':').next(), Some("localhost" | "127.0.0.1"))
        );
        let mut admin = Client::connect(&admin_url, NoTls).unwrap();
        let ns = format!("doc_{}", &secret()[..12]);
        let login = if fixed {
            "aiv_review".to_owned()
        } else {
            format!("reader_{ns}")
        };
        let password = secret();
        admin
            .batch_execute(&format!(
                "CREATE ROLE {login} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        let db = format!("postgresql://{login}:{password}@{endpoint}");
        Self {
            kit: KIT.into(),
            root: tempdir().unwrap(),
            admin,
            admin_url,
            db,
            login,
            ns,
            owner: secret(),
            editor: secret(),
            member: secret(),
            stranger: secret(),
            key: secret(),
        }
    }
    fn generate(&self, revision: u8) -> (PathBuf, Value) {
        let project = self.root.path().join(revision.to_string());
        let make = || {
            let mut c = Command::new(KIT);
            c.args(["derive", "../../examples/review", "--role", &self.login]);
            if revision == 3 {
                c.args(["--change", "Exige 3 aprobaciones."]);
            }
            c
        };
        let report = output(&mut make(), true);
        let pin = report["revision"].as_str().unwrap();
        for action in ["--output", "--verify"] {
            let checked = output(make().args(["--revision", pin, action]).arg(&project), true);
            assert_eq!(checked["artifact"], report["artifact"]);
        }
        (project, report)
    }
    fn directory(&self, policy: &Value, v: i64, approvals: &[&str], revoke: bool) {
        let token = |token: &str| digest(token);
        let mut tokens = json!({(token(&self.owner)):"alice",(token(&self.editor)):"bob",(token(&self.member)):"reader",(token(&self.stranger)):"eve"});
        if revoke {
            tokens.as_object_mut().unwrap().remove(&token(&self.editor));
        }
        let grant = json!({"owner":"alice","members":["reader"],"editors":["bob","cam","dan","alice"],"revision":v,"approvals":approvals});
        let file = json!({"namespace":self.ns,"policy":policy["access"]["policy"],"tokens":tokens,"records":{"a":grant,"b":grant,"c":grant}});
        self.replace_directory(&file);
    }
    fn replace_directory(&self, file: &Value) {
        let path = self.root.path().join("next");
        let fd = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        serde_json::to_writer(fd, file).unwrap();
        fs::rename(path, self.root.path().join("directory")).unwrap();
    }
    fn rotate_and_audit(&mut self, project: &Path, rows: i64) {
        let previous = self.root.path().join("previous.toml");
        let path = project.join("aiv.toml");
        let config = fs::read_to_string(&path).unwrap();
        fs::write(
            &previous,
            config.replace("AIV_EDITORIAL_KEY", "AIV_OLD_EDITORIAL_KEY"),
        )
        .unwrap();
        fs::write(path, config.replace("v1", "v2")).unwrap();
        let old_key = std::mem::replace(&mut self.key, secret());
        let mut command = self.cli(project, "migrate");
        command
            .arg("--leaked")
            .arg("--from")
            .arg(previous)
            .env("AIV_OLD_EDITORIAL_KEY", old_key);
        assert_eq!(output(&mut command, true)["rows"], rows);
        assert_eq!(
            output(self.cli(project, "audit").args(["--deep", "--json"]), true)["history_rows"],
            rows
        );
    }
    fn cli(&self, project: &Path, action: &str) -> Command {
        let mut c = Command::new(&self.kit);
        c.arg(action)
            .arg(project)
            .args(["--postgres", &self.ns])
            .env("AIV_EDITORIAL_KEY", &self.key)
            .env("AIV_PRIVATE_TERMS", "none")
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_IDENTITY_FILE");
        if matches!(action, "deploy" | "migrate" | "grants") {
            c.env("AIV_ADMIN_DATABASE_URL", &self.admin_url);
        } else {
            c.env("AIV_DATABASE_URL", &self.db);
        }
        if action == "serve" {
            c.args(["--port", "0"])
                .env("AIV_IDENTITY_FILE", self.root.path().join("directory"));
        }
        c
    }
    fn grants(&self, project: &Path, expect: u64) -> Command {
        let mut cmd = self.cli(project, "grants");
        cmd.arg("--expect")
            .arg(expect.to_string())
            .env("AIV_IDENTITY_FILE", self.root.path().join("directory"));
        cmd
    }
    fn activate(&self, project: &Path, expect: u64) {
        let result = output(&mut self.grants(project, expect), true);
        assert_eq!(
            result,
            json!({"ok":true,"namespace":self.ns,"epoch":expect + 1,"enabled":true})
        );
    }
    fn assert_grants(&self, project: &Path, epoch: u64, enabled: bool) {
        let result = output(self.cli(project, "audit").arg("--json"), true);
        assert_eq!(result["grants"], json!({"epoch":epoch, "enabled":enabled}));
    }
    fn assert_redacted(&self, bytes: &[u8], first: &str, second: &str) {
        let text = String::from_utf8_lossy(bytes);
        let password = self
            .db
            .split_once('@')
            .unwrap()
            .0
            .rsplit_once(':')
            .unwrap()
            .1;
        for private in [
            first,
            second,
            &self.owner,
            &self.editor,
            &self.member,
            &digest(&self.owner),
            &digest(&self.editor),
            &digest(&self.member),
            &self.key,
            &self.admin_url,
            &self.db,
            password,
            self.root.path().to_str().unwrap(),
            PRIVATE,
        ] {
            assert!(!text.contains(private), "private observation output");
        }
    }
    fn start(&self, path: &Path) -> Host {
        self.start_with_trace(path, false)
    }
    fn start_with_trace(&self, path: &Path, trace: bool) -> Host {
        let mut command = self.cli(path, "serve");
        command.env("AIV_TRACE", if trace { "1" } else { "0" });
        self.start_command(command)
    }
    fn start_command(&self, mut command: Command) -> Host {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        if !line.starts_with("http://127.0.0.1:") {
            let _ = child.kill();
            let e = child.wait_with_output().unwrap();
            assert!(String::from_utf8_lossy(&e.stderr).contains("P411") || !e.status.success());
            panic!("Guarded service failed to start");
        }
        Host {
            child,
            address: line
                .trim()
                .strip_prefix("http://")
                .unwrap()
                .trim_end_matches('/')
                .to_owned(),
        }
    }
    fn count(&mut self) -> i64 {
        let sql = format!(
            "SELECT count(*),bool_and(visible::jsonb - 'status' = '{{}}'::jsonb AND position('private-content-marker'::bytea IN frame) = 0) FROM aiv_tx_{}.ledger",
            self.ns
        );
        let row = self.admin.query_one(&sql, &[]).unwrap();
        assert!(row.get::<_, bool>(1));
        row.get(0)
    }
}
fn output(cmd: &mut Command, ok: bool) -> Value {
    let out = cmd.output().unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if ok {
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        assert!(out.stdout.is_empty());
        Value::Null
    }
}
struct Host {
    child: Child,
    address: String,
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn post(address: &str, token: &str, body: &Value, code: u16) -> Value {
    let (status, bytes) = exchange(address, token, body);
    assert_eq!(status, code);
    let out: Value = serde_json::from_slice(&bytes).unwrap();
    if code == 403 {
        assert_eq!(out, json!({"error":"denied"}));
    }
    out
}

fn exchange(address: &str, token: &str, body: &Value) -> (u16, Vec<u8>) {
    let mut s = TcpStream::connect(address).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    let auth = if token.is_empty() {
        String::new()
    } else {
        format!("Authorization: Bearer {token}\r\n")
    };
    let text = body.to_string();
    write!(s,"POST / HTTP/1.1\r\nHost: {address}\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}",text.len()).unwrap();
    let mut response = String::new();
    s.read_to_string(&mut response).unwrap();
    let (header, bytes) = response
        .split_once("\r\n\r\n")
        .expect("missing HTTP envelope");
    let status = header
        .strip_prefix("HTTP/1.1 ")
        .unwrap()
        .split_ascii_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(token.is_empty() || !response.contains(token));
    (status, bytes.as_bytes().to_vec())
}
fn draft(k: &str) -> Value {
    json!({"id":format!("draft-{k}"),"key":k,"version":0,"value":{"title":"First","content":PRIVATE,"status":"Draft"}})
}
fn publish(k: &str) -> Value {
    json!({"id":format!("publish-{k}"),"key":k,"version":1,"publish":true})
}

// Observe the actual lock queue. Each filter uses only fixture-created
// schema names, PostgreSQL process IDs and fixed lock names. A command of the operator builds
// the host first, which takes 7 seconds on a busy computer.
fn blocked(tx: &mut postgres::Transaction<'_>, filter: &str) -> i32 {
    wait_for_lock(tx, filter, Duration::from_secs(40))
}

fn wait_for_lock(tx: &mut postgres::Transaction<'_>, filter: &str, budget: Duration) -> i32 {
    let start = Instant::now();
    let sql = format!("SELECT pid FROM pg_locks WHERE NOT granted AND {filter} LIMIT 1");
    loop {
        if let Some(row) = tx.query_opt(&sql, &[]).unwrap() {
            return row.get(0);
        }
        assert!(start.elapsed() < budget, "No waiting lock for {filter}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn guarded_http_revalidates_current_authority_replays_receipts_and_rotates_projection() {
    let mut f = Fixture::new();
    let (a, two) = f.generate(2);
    let (b, three) = f.generate(3);
    assert_eq!(two["history"], three["history"]);
    output(&mut f.cli(&a, "deploy"), true);
    f.directory(&two, 1, &["bob", "bob", "alice"], false);
    f.activate(&a, 0);
    let old = f.start(&a);
    let url = &old.address;
    let read = json!({"key":"a"});
    for token in ["", digest(&f.owner).as_str(), secret().as_str()] {
        post(url, token, &read, 403);
    }
    post(url, &f.owner, &draft("ungranted"), 403);
    post(url, &f.member, &draft("a"), 403);
    let mut invalid = draft("a");
    invalid["value"]["title"] = json!("");
    post(url, &f.owner, &invalid, 403);
    for k in ["a", "b", "c"] {
        assert_eq!(post(url, &f.owner, &draft(k), 200)["version"], 1);
    }
    assert_eq!(
        post(url, &f.member, &read, 200)["value"],
        json!({"status":"Draft","title":"First"})
    );
    assert_eq!(post(url, &f.owner, &read, 200)["value"]["content"], PRIVATE);
    post(url, &f.owner, &publish("a"), 403);
    post(url, &f.editor, &publish("a"), 403);
    f.directory(&two, 0, &["bob", "cam"], false);
    f.activate(&a, 1);
    post(url, &f.editor, &publish("a"), 403);
    f.directory(&two, 1, &["bob", "cam"], false);
    f.activate(&a, 2);
    let mut rewrite = publish("a");
    rewrite["value"] = draft("b")["value"].clone();
    post(url, &f.editor, &rewrite, 403);
    assert_eq!(f.count(), 3);
    let receipt = post(url, &f.editor, &publish("a"), 200);
    assert_eq!(
        receipt,
        json!({"commit":true,"id":"publish-a","key":"a","version":2})
    );
    assert_eq!(f.count(), 4);
    // Activating a new policy invalidates old hosts. The old receipt is still valid.
    f.directory(&three, 1, &["bob", "cam"], false);
    f.activate(&b, 3);
    post(url, &f.editor, &publish("b"), 403);
    let current = f.start(&b);
    let url = &current.address;
    assert_eq!(post(url, &f.editor, &publish("a"), 200), receipt);
    post(url, &f.editor, &publish("b"), 403);
    f.directory(&three, 1, &["bob", "cam", "dan"], false);
    f.activate(&b, 4);
    assert_eq!(post(url, &f.editor, &publish("b"), 200)["version"], 2);
    assert_eq!(f.count(), 5);
    // Stage a replacement while the insert is blocked. The final file
    // check must roll back before the operator activates this directory.
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    lock.batch_execute(&format!("LOCK TABLE aiv_tx_{}.ledger IN SHARE MODE", f.ns))
        .unwrap();
    let pending = thread::scope(|scope| {
        let attempt = scope.spawn(|| post(url, &f.editor, &publish("c"), 403));
        blocked(
            &mut lock,
            &format!(
                "relation='aiv_tx_{}.ledger'::regclass AND mode='RowExclusiveLock'",
                f.ns
            ),
        );
        f.directory(&three, 1, &["bob", "cam", "dan"], true);
        lock.commit().unwrap();
        attempt.join().unwrap()
    });
    assert_eq!(pending["error"], "denied");
    assert_eq!(f.count(), 5);
    f.activate(&b, 5);
    post(url, &f.editor, &publish("a"), 403);
    drop(old);
    drop(current);
    f.rotate_and_audit(&b, 5);
    f.assert_grants(&b, 6, true);
    f.directory(&three, 1, &["bob", "cam", "dan"], false);
    f.activate(&b, 6);
    let new = f.start(&b);
    assert_eq!(post(&new.address, &f.editor, &publish("a"), 200), receipt);
    assert_eq!(
        post(&new.address, &f.member, &read, 200)["value"],
        json!({"title":"First","status":"Published"})
    );
    assert_eq!(f.count(), 5);
    f.admin
        .batch_execute(&format!(
            "UPDATE aiv_tx_{}.ledger SET visible='{{}}' WHERE revision=2",
            f.ns
        ))
        .unwrap();
    post(&new.address, &f.owner, &read, 403);
    output(f.cli(&b, "audit").args(["--deep", "--json"]), false);
}

/// The address is all that a service prints. Whoever fixed the port knows it already, and
/// without a fixed one nobody could find the service.
#[test]
fn a_service_with_a_fixed_port_starts_without_a_reader_of_its_address() {
    let f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 1, &["bob", "cam"], false);
    f.activate(&project, 0);
    let closed = || {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        Stdio::from(writer)
    };
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = free.local_addr().unwrap();
    drop(free);
    let mut serve = f.cli(&project, "serve");
    // The same command with the port that is free now.
    let mut fixed = Command::new(serve.get_program());
    let port = address.port().to_string();
    let args = serve.get_args().map(|arg| match arg == "0" {
        true => port.as_ref(),
        false => arg,
    });
    fixed.args(args);
    for (key, value) in serve.get_envs() {
        match value {
            Some(value) => fixed.env(key, value),
            None => fixed.env_remove(key),
        };
    }
    let child = fixed.stdin(Stdio::null()).stdout(closed());
    let mut host = Host {
        child: child.stderr(Stdio::null()).spawn().unwrap(),
        address: address.to_string(),
    };
    let limit = Instant::now() + Duration::from_secs(20);
    while std::net::TcpStream::connect(address).is_err() {
        assert!(host.child.try_wait().unwrap().is_none(), "it ended");
        assert!(Instant::now() < limit, "it never listened");
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(post(&host.address, &f.owner, &draft("a"), 200)["version"], 1);
    assert!(host.child.try_wait().unwrap().is_none());

    let out = serve.stdin(Stdio::null()).stdout(closed()).output();
    let out = out.unwrap();
    assert_eq!(out.status.code(), Some(74), "{out:?}");
}

#[test]
fn active_audit_requires_a_guarded_entry_before_connecting() {
    let response = Command::new(KIT)
        .args([
            "audit",
            "../../examples/booking",
            "--postgres",
            "chapters",
            "--active",
            "--json",
        ])
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_IDENTITY_FILE")
        .output()
        .unwrap();
    assert!(!response.status.success() && response.stdout.is_empty());
    let error: Value = serde_json::from_slice(&response.stderr).unwrap();
    assert_eq!(error["code"], "P422");
}

#[test]
fn active_audit_requires_the_exact_enabled_directory_and_redacts_both_streams() {
    let mut f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    let directory = f.root.path().join("directory");
    f.directory(&policy, 1, &[], false);
    let first = fingerprint(&fs::read(&directory).unwrap());
    f.activate(&project, 0);
    let host = f.start(&project);
    post(&host.address, &f.owner, &draft("a"), 200);
    drop(host);

    f.directory(&policy, 1, &[], true);
    let second = fingerprint(&fs::read(&directory).unwrap());
    assert!(first != second);
    let check = |epoch: Option<u64>, deep: bool| {
        let mut command = f.cli(&project, "audit");
        command
            .args(["--active", "--json"])
            .env("AIV_IDENTITY_FILE", &directory);
        if deep {
            command.arg("--deep");
        }
        let result = command.output().unwrap();
        for bytes in [&result.stdout, &result.stderr] {
            f.assert_redacted(bytes, &first, &second);
        }
        if let Some(epoch) = epoch {
            assert!(result.status.success() && result.stderr.is_empty());
            let report: Value = serde_json::from_slice(&result.stdout).unwrap();
            assert!(report["ok"] == true && report["active_directory_match"] == true);
            assert!(report["grants"] == json!({"epoch":epoch,"enabled":true}));
            if deep {
                assert!(report["history_rows"] == 1);
            }
        } else {
            assert!(!result.status.success() && result.stdout.is_empty());
            let error: Value = serde_json::from_slice(&result.stderr).unwrap();
            assert!(error["code"] == "P422");
        }
    };

    // Both files are valid. Only the exact bytes activated for this epoch can match.
    check(None, false);
    f.activate(&project, 1);
    check(Some(2), false);
    check(Some(2), true);
    f.directory(&policy, 1, &[], false);
    assert!(fingerprint(&fs::read(&directory).unwrap()) == first);
    check(None, true);
    fs::rename(&directory, f.root.path().join("unavailable")).unwrap();
    check(None, false);
    f.replace_directory(&json!({"namespace":f.ns}));
    check(None, true);
    f.assert_grants(&project, 2, true);

    f.directory(&policy, 1, &[], true);
    check(Some(2), false);
    output(
        f.grants(&project, 2)
            .arg("--disable")
            .env_remove("AIV_IDENTITY_FILE"),
        true,
    );
    check(None, true);
    f.assert_grants(&project, 3, false);
    assert_eq!(f.count(), 1);
}

#[test]
fn evidence_checks_history_and_rejects_a_previously_active_directory() {
    let mut f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    let directory = f.root.path().join("directory");
    f.directory(&policy, 1, &[], false);
    let first = fingerprint(&fs::read(&directory).unwrap());
    f.activate(&project, 0);
    let host = f.start(&project);
    post(&host.address, &f.owner, &draft("a"), 200);
    drop(host);

    f.directory(&policy, 1, &[], true);
    let second = fingerprint(&fs::read(&directory).unwrap());
    assert!(first != second);
    f.activate(&project, 1);
    for (name, current) in [("active.json", true), ("stale.json", false)] {
        if !current {
            f.directory(&policy, 1, &[], false);
            assert!(fingerprint(&fs::read(&directory).unwrap()) == first);
        }
        let path = f.root.path().join(name);
        let out = f
            .cli(&project, "evidence")
            .args(["--profile", "soc2", "--out"])
            .arg(&path)
            .env("AIV_IDENTITY_FILE", &directory)
            .output()
            .unwrap();
        let bytes = fs::read(&path).expect("missing evidence file");
        for stream in [&bytes, &out.stdout, &out.stderr] {
            f.assert_redacted(stream, &first, &second);
        }
        assert_eq!(out.status.success(), current);
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(report["schema"] == "aiv.evidence.v1" && report["ok"] == current);
        let pg = &report["controls"]["postgres"];
        if current {
            assert!(pg["status"] == "pass" && pg["active_directory_match"] == true);
            assert!(pg["history_rows"] == 1 && pg["grant_epoch"] == 2);
        } else {
            assert!(pg["status"] == "fail" && pg["code"] == "P422");
            assert!(pg["active_directory_match"] != true);
        }
    }
    f.assert_grants(&project, 2, true);
    assert_eq!(f.count(), 1);
}

#[test]
fn operator_activation_serializes_with_publication_and_rejects_stale_copies() {
    let mut f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    f.assert_grants(&project, 0, false);

    // A malformed grant cannot enable an initially disabled namespace.
    f.replace_directory(
        &json!({"namespace":f.ns,"policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):"alice"},"records":{"a":{"owner":"alice"}}}),
    );
    output(&mut f.grants(&project, 0), false);
    f.directory(&policy, 1, &["bob", "cam"], false);
    f.activate(&project, 0);
    let mut host = f.start_with_trace(&project, true);
    let address = &host.address;
    let read = json!({"key":"a"});
    let editor = &f.editor;
    let schema = format!("aiv_tx_{}", f.ns);
    for key in ["a", "b"] {
        post(address, &f.owner, &draft(key), 200);
    }

    // Writer first. Pause the winner at INSERT. A different request for
    // the same revision must wait for that record, then fail. Disabling
    // grants must wait for the guarded transactions to finish.
    let mut other = publish("a");
    other["id"] = json!("another-publication");
    let mut disable = f.grants(&project, 1);
    disable.arg("--disable").env_remove("AIV_IDENTITY_FILE");
    let mut barrier = Client::connect(&f.admin_url, NoTls).unwrap();
    // Let the operator finish compilation and key validation before the
    // service starts its five-second transaction. Hold only its namespace
    // lock on a separate connection until both writers are observable.
    let mut setup = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut ready = setup.transaction().unwrap();
    ready
        .query_one(
            "SELECT pg_advisory_xact_lock(1095325200, hashtext($1))",
            &[&f.ns],
        )
        .unwrap();
    let mut lock = barrier.transaction().unwrap();
    lock.batch_execute(&format!("LOCK TABLE {schema}.ledger IN SHARE MODE"))
        .unwrap();
    let receipt = thread::scope(|scope| {
        let change = scope.spawn(move || output(&mut disable, true));
        wait_for_lock(
            &mut ready,
            "locktype='advisory' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
            Duration::from_secs(90),
        );
        let winner = scope.spawn(|| post(address, editor, &publish("a"), 200));
        let writer = blocked(
            &mut lock,
            &format!("relation='{schema}.ledger'::regclass AND mode='RowExclusiveLock'"),
        );
        let contender = scope.spawn(|| post(address, editor, &other, 403));
        blocked(
            &mut lock,
            &format!("locktype='advisory' AND {writer}=ANY(pg_blocking_pids(pid))"),
        );
        ready.commit().unwrap();
        blocked(
            &mut lock,
            &format!(
                "relation='{schema}.contract'::regclass AND mode='AccessExclusiveLock' AND {writer}=ANY(pg_blocking_pids(pid))"
            ),
        );
        lock.commit().unwrap();
        let receipt = winner.join().unwrap();
        contender.join().unwrap();
        assert_eq!(
            change.join().unwrap(),
            json!({"ok":true,"namespace":f.ns,"epoch":2,"enabled":false})
        );
        receipt
    });
    assert_eq!(
        receipt,
        json!({"commit":true,"id":"publish-a","key":"a","version":2})
    );
    f.assert_grants(&project, 2, false);
    assert_eq!(f.count(), 3);
    post(address, &f.owner, &read, 403);
    post(address, &f.owner, &draft("c"), 403);
    post(address, &f.editor, &publish("a"), 403);
    post(address, &f.editor, &publish("b"), 403);

    // A stale operator cannot undo the disable. A fresh enable can reuse
    // the previous directory and the original actor's durable receipt.
    output(&mut f.grants(&project, 1), false);
    f.assert_grants(&project, 2, false);
    f.activate(&project, 2);
    assert_eq!(post(address, &f.editor, &publish("a"), 200), receipt);
    post(address, &f.editor, &other, 403);
    assert_eq!(f.count(), 3);

    // Operator first. Prepare a different snapshot out of band. Keep the
    // host on a valid but stale copy even after activation commits.
    let directory = f.root.path().join("directory");
    let revoked = f.root.path().join("revoked");
    f.directory(&policy, 1, &["bob", "cam"], true);
    fs::rename(&directory, &revoked).unwrap();
    f.directory(&policy, 1, &["bob", "cam"], false);
    assert_eq!(post(address, &f.editor, &publish("a"), 200), receipt);
    let mut revoke = f.grants(&project, 3);
    revoke.env("AIV_IDENTITY_FILE", &revoked);
    let mut lock = barrier.transaction().unwrap();
    lock.batch_execute(&format!(
        "LOCK TABLE {schema}.contract IN ACCESS SHARE MODE"
    ))
    .unwrap();
    let editor = &f.editor;
    thread::scope(|scope| {
        let change = scope.spawn(move || output(&mut revoke, true));
        let operator = wait_for_lock(
            &mut lock,
            &format!("relation='{schema}.contract'::regclass AND mode='AccessExclusiveLock'"),
            Duration::from_secs(90),
        );
        let attempt = scope.spawn(|| post(address, editor, &publish("b"), 403));
        blocked(
            &mut lock,
            &format!(
                "relation='{schema}.contract'::regclass AND mode='AccessShareLock' AND {operator}=ANY(pg_blocking_pids(pid))"
            ),
        );
        lock.commit().unwrap();
        assert_eq!(
            change.join().unwrap(),
            json!({"ok":true,"namespace":f.ns,"epoch":4,"enabled":true})
        );
        attempt.join().unwrap();
    });
    f.assert_grants(&project, 4, true);
    post(address, &f.editor, &publish("a"), 403);
    post(address, &f.owner, &draft("c"), 403);
    post(address, &f.owner, &read, 403);
    fs::rename(revoked, directory).unwrap();
    assert_eq!(post(address, &f.owner, &read, 200)["version"], 2);
    assert_eq!(
        post(address, &f.owner, &json!({"key":"b"}), 200)["version"],
        1
    );
    post(address, &f.editor, &publish("a"), 403);
    assert_eq!(f.count(), 3);
    let trace = host.child.stderr.take().unwrap();
    drop(host);
    let mut outcomes = BufReader::new(trace)
        .lines()
        .map(|line| {
            let event: Value = serde_json::from_str(&line.unwrap()).unwrap();
            event["outcome"].as_str().unwrap().to_owned()
        })
        .collect::<Vec<_>>();
    // Both clients may finish tracing in either order. A timeout cannot
    // stand in for the losing publication or the stale-directory result.
    outcomes[2..4].sort();
    assert_eq!(
        outcomes,
        [
            "commit",
            "commit",
            "commit",
            "denied",
            "denied",
            "denied",
            "denied",
            "denied",
            "replay",
            "denied",
            "replay",
            "stale_directory",
            "stale_directory",
            "stale_directory",
            "stale_directory",
            "read",
            "read",
            "denied",
        ]
    );
    f.admin
        .batch_execute(&format!("UPDATE {schema}.contract SET grant_epoch=0"))
        .unwrap();
    output(f.cli(&project, "audit").arg("--json"), false);
}

#[test]
fn catalog_and_history_audits_report_the_same_plaintext_contract_without_values() {
    let mut f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 1, &[], false);
    f.activate(&project, 0);
    // Same public response, different evidence. Losing the local directory
    // must never satisfy an observer expecting a deliberate denial.
    let mut service = f.start_with_trace(&project, true);
    let directory = f.root.path().join("directory");
    let hidden = f.root.path().join("staged");
    post(&service.address, &f.member, &draft("a"), 403);
    fs::rename(&directory, &hidden).unwrap();
    post(&service.address, &f.member, &draft("a"), 403);
    fs::rename(&hidden, &directory).unwrap();
    let mut invalid = draft("a");
    invalid["value"].as_object_mut().unwrap().remove("status");
    post(&service.address, &f.owner, &invalid, 403);
    let mut wrong_type = draft("a");
    wrong_type["value"]["title"] = json!(false);
    post(&service.address, &f.owner, &wrong_type, 403);
    let mut blank = draft("a");
    blank["value"]["title"] = json!("");
    post(&service.address, &f.owner, &blank, 403);
    post(&service.address, &f.owner, &draft("a"), 200);
    post(&service.address, &f.owner, &draft("a"), 200);
    post(&service.address, &f.member, &json!({"key":"a"}), 200);
    let trace = service.child.stderr.take().unwrap();
    drop(service);
    let mut lines = BufReader::new(trace).lines();
    for (status, outcome) in [
        (403, "denied"),
        (403, "unavailable"),
        (403, "invalid"),
        (403, "invalid"),
        (403, "reject"),
        (200, "commit"),
        (200, "replay"),
        (200, "read"),
    ] {
        let line = lines.next().expect("missing host evidence").unwrap();
        let event: Value = serde_json::from_str(&line).expect("invalid host evidence");
        assert_eq!(event.as_object().unwrap().len(), 4);
        assert_eq!(event["event"], "transaction");
        assert_eq!(event["status"], status);
        assert_eq!(event["outcome"], outcome);
        assert!(event["duration_us"].is_u64());
    }
    assert!(lines.next().is_none());
    assert_eq!(f.count(), 1);

    let mut command = Command::new(KIT);
    command.arg("inspect").arg(&project).arg("--json");
    let inspected = output(&mut command, true);
    let storage = &inspected["storage"];
    assert_eq!(storage["sql_plaintext"], json!(["status"]));
    for deep in [false, true] {
        let audit = || {
            let mut command = f.cli(&project, "audit");
            if deep {
                command.arg("--deep");
            }
            command
        };
        let report = output(audit().arg("--json"), true);
        assert_eq!(&report["storage"], storage);
        assert_eq!(report["grants"], json!({"epoch":1, "enabled":true}));
        assert_eq!(
            report["history_rows"],
            if deep { json!(1) } else { Value::Null }
        );
        let result = audit().output().unwrap();
        assert!(result.status.success());
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(
            text.lines()
                .any(|line| line == "SQL plaintext fields (contract) · status")
        );
        assert!(text.contains("Visible ledger metadata"));
        assert_eq!(text.contains("History contents unchecked"), !deep);
        for value in [PRIVATE, "First", "Draft", &f.key, &f.owner] {
            assert!(!report.to_string().contains(value));
            assert!(!text.contains(value));
        }
    }
}

#[test]
fn authorship_survives_transfer_and_rotation_and_receipts_follow_the_actor() {
    let mut f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 0, &[], false);
    f.activate(&project, 0);
    let host = f.start(&project);
    let url = &host.address;
    let (alice, bob, dana, cam) = (f.owner.clone(), f.editor.clone(), secret(), secret());
    let mut forged = draft("a");
    forged["actor"] = json!(digest("cam"));
    post(url, &alice, &forged, 403);
    let save_a = post(url, &alice, &draft("a"), 200);
    assert_eq!(
        save_a,
        json!({"commit":true,"id":"draft-a","key":"a","version":1})
    );
    post(url, &alice, &draft("b"), 200);

    // Both owners deliberately appear as editors. Transfer the records without editing either.
    let grant = json!({
        "owner":"dana", "members":[], "editors":["alice","dana","bob","cam"],
        "revision":1, "approvals":["alice","bob"]
    });
    let mut directory = json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&alice)):"alice", (digest(&dana)):"dana",
                  (digest(&bob)):"bob", (digest(&cam)):"cam"},
        "records":{"a":grant,"b":grant}
    });
    f.replace_directory(&directory);
    f.activate(&project, 1);
    post(url, &dana, &draft("a"), 403); // A new owner cannot collect Alice's receipt.
    post(url, &alice, &draft("a"), 403); // The original actor also needs the current grant.
    post(url, &bob, &publish("a"), 403); // Alice authored this draft.
    directory["records"]["a"]["approvals"] = json!(["dana", "bob"]);
    f.replace_directory(&directory);
    f.activate(&project, 2);
    post(url, &bob, &publish("a"), 403); // Dana currently owns it.
    directory["records"]["a"]["approvals"] = json!(["bob", "cam"]);
    f.replace_directory(&directory);
    f.activate(&project, 3);
    let mut forged = publish("a");
    forged["actor"] = json!(digest("cam"));
    post(url, &bob, &forged, 403);
    post(url, &alice, &publish("a"), 403);
    post(url, &dana, &publish("a"), 403);
    assert_eq!(f.count(), 2);

    // Only b changes author. Alice may now review and publish that new revision.
    let edit_b = json!({"id":"edit-b","key":"b","version":1,
        "value":{"title":"Second","content":"Revised","status":"Draft"}});
    let save_b = post(url, &dana, &edit_b, 200);
    assert_eq!(save_b["version"], 2);
    let publish_b = json!({"id":"publish-b","key":"b","version":2,"publish":true});
    post(url, &alice, &publish_b, 403); // Reviews still target revision 1.
    directory["records"]["b"]["revision"] = json!(2);
    f.replace_directory(&directory);
    f.activate(&project, 4);
    let receipt_b = post(url, &alice, &publish_b, 200);
    assert_eq!(
        receipt_b,
        json!({"commit":true,"id":"publish-b","key":"b","version":3})
    );
    post(url, &bob, &publish_b, 403);
    drop(host);
    f.rotate_and_audit(&project, 4);

    // New credentials for two actors. Reassign Alice's former token to another active editor.
    let renewed_alice = secret();
    let renewed_dana = secret();
    directory["tokens"] = json!({
        (digest(&renewed_alice)):"alice", (digest(&renewed_dana)):"dana",
        (digest(&alice)):"cam", (digest(&bob)):"bob"
    });
    directory["records"]["b"]["approvals"] = json!([]);
    f.replace_directory(&directory);
    f.activate(&project, 5);
    let host = f.start(&project);
    let url = &host.address;
    post(url, &alice, &publish_b, 403);
    assert_eq!(post(url, &renewed_alice, &publish_b, 200), receipt_b);
    assert_eq!(post(url, &renewed_dana, &edit_b, 200), save_b);
    post(url, &renewed_alice, &publish("a"), 403);
    let receipt_a = post(url, &bob, &publish("a"), 200);
    assert_eq!(
        receipt_a,
        json!({"commit":true,"id":"publish-a","key":"a","version":2})
    );
    assert_eq!(
        post(url, &renewed_dana, &json!({"key":"a"}), 200),
        json!({"key":"a","version":2,"value":{"title":"First","content":PRIVATE,"status":"Published"}})
    );
    assert_eq!(post(url, &bob, &publish("a"), 200), receipt_a);
    post(url, &alice, &publish("a"), 403); // Cam is eligible but Bob published.

    directory["records"].as_object_mut().unwrap().remove("a");
    f.replace_directory(&directory);
    f.activate(&project, 6);
    post(url, &bob, &publish("a"), 403);
    post(url, &bob, &json!({"key":"a"}), 403);
    assert_eq!(post(url, &renewed_alice, &publish_b, 200), receipt_b);
    assert_eq!(f.count(), 5);
}
