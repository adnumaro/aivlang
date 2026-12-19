//! Independent observations for a protected document profile. Credentials are
//! ephemeral, mutually distinct and never logged or committed to a fixture.
#![cfg(unix)]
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
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Fixture {
    root: TempDir,
    admin: Client,
    admin_url: String,
    db: String,
    login: String,
    ns: String,
    owner: String,
    editor: String,
    member: String,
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
        let admin_url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (_, endpoint) = admin_url.split_once('@').unwrap();
        assert!(
            !endpoint.contains(['@', ',', '?', '#'])
                && matches!(endpoint.split(':').next(), Some("localhost" | "127.0.0.1"))
        );
        let mut admin = Client::connect(&admin_url, NoTls).unwrap();
        let ns = format!("doc_{}", &secret()[..12]);
        let login = format!("reader_{ns}");
        let password = secret();
        admin
            .batch_execute(&format!(
                "CREATE ROLE {login} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        let db = format!("postgresql://{login}:{password}@{endpoint}");
        Self {
            root: tempdir().unwrap(),
            admin,
            admin_url,
            db,
            login,
            ns,
            owner: secret(),
            editor: secret(),
            member: secret(),
            key: secret(),
        }
    }
    fn generate(&self, revision: u8) -> (PathBuf, Value) {
        let project = self.root.path().join(revision.to_string());
        let make = || {
            let mut c = Command::new(KIT);
            c.args(["derive", "examples/review", "--role", &self.login]);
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
        let mut tokens = json!({(token(&self.owner)):"alice",(token(&self.editor)):"bob",(token(&self.member)):"reader"});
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
        fs::write(
            path,
            config
                .replace("v1", "v2")
                .replace("aes-256-gcm", "chacha20-poly1305"),
        )
        .unwrap();
        let old_key = std::mem::replace(&mut self.key, secret());
        let mut command = self.cli(project, "migrate");
        command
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
        let mut c = Command::new(KIT);
        c.arg(action)
            .arg(project)
            .args(["--postgres", &self.ns])
            .env("AIV_EDITORIAL_KEY", &self.key)
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_IDENTITY_FILE");
        if matches!(action, "deploy" | "migrate") {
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
    fn start(&self, path: &Path) -> Host {
        let mut child = self
            .cli(path, "serve")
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
    assert!(
        response.starts_with(&format!("HTTP/1.1 {code} ")),
        "Unexpected status {}",
        response.lines().next().unwrap_or("EOF")
    );
    assert!(token.is_empty() || !response.contains(token));
    let out: Value = serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
    if code == 403 {
        assert_eq!(out, json!({"error":"denied"}));
    }
    out
}
fn draft(k: &str) -> Value {
    json!({"id":format!("draft-{k}"),"key":k,"version":0,"value":{"title":"First","content":PRIVATE,"status":"Draft"}})
}
fn publish(k: &str) -> Value {
    json!({"id":format!("publish-{k}"),"key":k,"version":1,"publish":true})
}

#[test]
fn guarded_http_revalidates_current_authority_replays_receipts_and_rotates_projection() {
    let mut f = Fixture::new();
    let (a, two) = f.generate(2);
    let (b, three) = f.generate(3);
    assert_eq!(two["history"], three["history"]);
    output(&mut f.cli(&a, "deploy"), true);
    f.directory(&two, 1, &["bob", "bob", "alice"], false);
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
    post(url, &f.editor, &publish("a"), 403);
    f.directory(&two, 1, &["bob", "cam"], false);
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
    post(url, &f.editor, &publish("b"), 403);
    let current = f.start(&b);
    let url = &current.address;
    assert_eq!(post(url, &f.editor, &publish("a"), 200), receipt);
    post(url, &f.editor, &publish("b"), 403);
    f.directory(&three, 1, &["bob", "cam", "dan"], false);
    assert_eq!(post(url, &f.editor, &publish("b"), 200)["version"], 2);
    assert_eq!(f.count(), 5);
    // Pause a real insert after the initial permission check. Revoke the
    // session before unblocking the query, then observe rollback externally.
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    lock.batch_execute(&format!("LOCK TABLE aiv_tx_{}.ledger IN SHARE MODE", f.ns))
        .unwrap();
    let pending = thread::scope(|scope| {
        let attempt = scope.spawn(|| post(url, &f.editor, &publish("c"), 403));
        let start = Instant::now();
        let query = format!(
            "SELECT EXISTS(SELECT FROM pg_locks WHERE relation='aiv_tx_{}.ledger'::regclass AND mode='RowExclusiveLock' AND NOT granted)",
            f.ns
        );
        while !lock.query_one(&query, &[]).unwrap().get::<_, bool>(0) {
            assert!(
                start.elapsed() < Duration::from_secs(4),
                "No insert reached the barrier"
            );
            thread::sleep(Duration::from_millis(10));
        }
        f.directory(&three, 1, &["bob", "cam", "dan"], true);
        lock.commit().unwrap();
        attempt.join().unwrap()
    });
    assert_eq!(pending["error"], "denied");
    assert_eq!(f.count(), 5);
    post(url, &f.editor, &publish("a"), 403);
    drop(old);
    drop(current);
    f.rotate_and_audit(&b, 5);
    f.directory(&three, 1, &["bob", "cam", "dan"], false);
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

#[test]
fn catalog_and_history_audits_report_the_same_plaintext_contract_without_values() {
    let f = Fixture::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 1, &[], false);
    let service = f.start(&project);
    post(&service.address, &f.owner, &draft("a"), 200);
    drop(service);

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
    post(url, &dana, &draft("a"), 403); // A new owner cannot collect Alice's receipt.
    post(url, &alice, &draft("a"), 403); // The original actor also needs the current grant.
    post(url, &bob, &publish("a"), 403); // Alice authored this draft.
    directory["records"]["a"]["approvals"] = json!(["dana", "bob"]);
    f.replace_directory(&directory);
    post(url, &bob, &publish("a"), 403); // Dana currently owns it.
    directory["records"]["a"]["approvals"] = json!(["bob", "cam"]);
    f.replace_directory(&directory);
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
    post(url, &bob, &publish("a"), 403);
    post(url, &bob, &json!({"key":"a"}), 403);
    assert_eq!(post(url, &renewed_alice, &publish_b, 200), receipt_b);
    assert_eq!(f.count(), 5);
}
