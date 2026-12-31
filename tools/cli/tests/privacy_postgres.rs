#![cfg(feature = "server")]
//! A protected reply resolves its value from PostgreSQL, never from the caller.
#![cfg(unix)]

mod projects;
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    process::{Command, Output, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const FIRST: &str = "private-marker@example.invalid";
const NEXT: &str = "changed-marker@example.invalid";
const FALLBACK: &str = "plaintext-marker@example.invalid";

const DENIED: &str = "{\"error\":\"denied\"}\n";

fn request(token: &str, owner: &str) -> String {
    json!({"token":token, "owner":owner}).to_string()
}

fn random_hex() -> String {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Fixture {
    dir: TempDir,
    admin: Client,
    owner_url: String,
    service_url: String,
    namespace: String,
    role: String,
    key: String,
    alice: String,
    bob: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let result = self.admin.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {};",
            self.namespace, self.role
        ));
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

impl Fixture {
    fn new() -> Self {
        let owner_url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (scheme, address) = owner_url.split_once("://").unwrap();
        let (_, endpoint) = address.split_once('@').unwrap();
        assert!(matches!(scheme, "postgres" | "postgresql"));
        assert!(!endpoint.contains(['@', ',', '?', '#']));
        assert!(matches!(
            endpoint.split([':', '/']).next(),
            Some("127.0.0.1" | "localhost")
        ));
        let mut admin = Client::connect(&owner_url, NoTls).unwrap();
        let nonce = random_hex();
        let namespace = format!("p_{}", &nonce[..32]);
        let role = format!("reader_{}", &nonce[..32]);
        let password = random_hex();
        let service_url = format!("{scheme}://{role}:{password}@{endpoint}");
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/main.aivl"),
            "main viewer email = privacy.reply(viewer,email)\n",
        )
        .unwrap();
        projects::modules(&root, &format!(
                r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/privacy"]
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SECRET"
[postgres]
role = "{role}"
"#
            ));
        let alice = random_hex();
        let bob = random_hex();
        let tokens = json!({ (digest(&alice)): "alice", (digest(&bob)): "bob" });
        for (name, data) in [
            ("tokens.json", json!({"tokens":tokens})),
            (
                "local.json",
                json!({"tokens":tokens, "emails":{"alice":FALLBACK}}),
            ),
        ] {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dir.path().join(name))
                .unwrap();
            serde_json::to_writer(file, &data).unwrap();
        }
        assert!(
            admin
                .query_one(
                    "SELECT to_regnamespace($1) IS NULL",
                    &[&format!("aiv_tx_{namespace}")]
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
            dir,
            admin,
            owner_url,
            service_url,
            namespace,
            role,
            key: random_hex(),
            alice,
            bob,
        }
    }

    fn command(&self, action: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
        cmd.arg(action)
            .arg(self.dir.path().join("project"))
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env("AIV_SECRET", &self.key)
            .env("AIV_PRIVATE_TERMS", "none")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_IDENTITY_FILE")
            .env_remove("AIV_TRACE");
        if matches!(action, "deploy" | "provision" | "migrate") {
            cmd.env("AIV_ADMIN_DATABASE_URL", &self.owner_url);
        } else {
            cmd.env("AIV_DATABASE_URL", &self.service_url);
        }
        if matches!(action, "run" | "serve") {
            cmd.env("AIV_IDENTITY_FILE", self.dir.path().join("tokens.json"))
                .env("AIV_TRACE", "1");
        }
        cmd
    }

    fn pg(&self, action: &str) -> Command {
        let mut cmd = self.command(action);
        cmd.args(["--postgres", &self.namespace]);
        cmd
    }

    #[track_caller]
    fn execute(&self, cmd: &mut Command, input: &str, success: bool) -> Output {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        // A regression in the protected entry must not leave a listener running.
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Protected command timed out");
            }
            thread::sleep(Duration::from_millis(20));
        }
        let out = child.wait_with_output().unwrap();
        for stream in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(stream);
            let password = self
                .service_url
                .split_once('@')
                .unwrap()
                .0
                .rsplit(':')
                .next()
                .unwrap();
            for secret in [
                self.key.as_str(),
                &self.alice,
                &self.bob,
                &digest(&self.alice),
                &digest(&self.bob),
                &self.service_url,
                &self.owner_url,
                password,
            ] {
                assert!(!text.contains(secret), "Leaked a credential");
            }
            if !success || cmd.get_args().next().unwrap() != "run" {
                for value in [FIRST, NEXT, FALLBACK] {
                    assert!(!text.contains(value), "Leaked a protected value");
                }
            }
        }
        assert_eq!(
            out.status.success(),
            success,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if success {
            assert!(out.stderr.is_empty());
        } else {
            assert!(out.stdout.is_empty());
        }
        out
    }

    fn provision(&self, frame: &Value, version: u64) {
        let out = self.execute(&mut self.pg("provision"), &format!("{frame}\n"), true);
        let receipt: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(receipt, json!({"ok":true, "version":version}));
    }

    fn verify(&mut self, version: i64, expected: &str) {
        let calls = format!(
            "{}\n{}\n{}\n{}\n",
            request(&self.bob, "alice"),
            request(&self.alice, "bob"),
            request(&self.bob, "bob"),
            request(&self.alice, "alice")
        );
        let out = self.execute(&mut self.pg("run"), &calls, true);
        let expected = format!("{}{}\n", DENIED.repeat(3), json!({"email":expected}));
        assert!(
            out.stdout == expected.as_bytes(),
            "Unexpected protected response"
        );
        let out = self.execute(self.pg("audit").args(["--deep", "--json"]), "", true);
        let audit: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(audit["ok"], true);
        assert_eq!(audit["history_rows"], version);
        let row = self
            .admin
            .query_one(
                "SELECT count(*), bool_and(position('private-marker'::bytea IN frame) = 0
                  AND position('changed-marker'::bytea IN frame) = 0) FROM ledger",
                &[],
            )
            .unwrap();
        assert_eq!(row.get::<_, i64>(0), version);
        assert!(row.get::<_, bool>(1));
    }
}

#[test]
fn only_the_owner_can_provision_an_encrypted_address_and_only_self_can_read_it() {
    let mut app = Fixture::new();
    app.execute(&mut app.pg("deploy"), "", true);
    app.admin
        .batch_execute(&format!(
            "SET search_path TO aiv_tx_{}, pg_temp",
            app.namespace
        ))
        .unwrap();
    let first = json!({"id":"first", "key":"alice", "version":0, "value":{"email":FIRST}});
    let next = json!({"id":"next", "key":"alice", "version":1, "value":{"email":NEXT}});
    app.provision(&first, 1);
    app.provision(&first, 1);
    app.verify(1, FIRST);

    // Test the login directly, independently of the CLI's role checks.
    let mut service = Client::connect(&app.service_url, NoTls).unwrap();
    let table = format!("aiv_tx_{}.ledger", app.namespace);
    let grants = service.query_one(
        "SELECT has_table_privilege($1::text, 'SELECT') AND NOT has_table_privilege($1::text, 'INSERT,UPDATE,DELETE,TRUNCATE')",
        &[&table],
    ).unwrap();
    assert!(grants.get::<_, bool>(0));
    let denied = service
        .execute(
            &format!("INSERT INTO {table} SELECT * FROM {table} LIMIT 0"),
            &[],
        )
        .unwrap_err();
    assert_eq!(denied.code().unwrap().code(), "42501");
    drop(service);

    // A grant alone breaks the contract even when RLS still blocks inserts.
    app.admin
        .batch_execute(&format!("GRANT INSERT ON {table} TO {}", app.role))
        .unwrap();
    app.execute(app.pg("audit").arg("--json"), "", false);
    app.admin
        .batch_execute(&format!("REVOKE INSERT ON {table} FROM {}", app.role))
        .unwrap();
    app.execute(app.pg("audit").arg("--json"), "", true);

    for rejected in [
        json!({"key":"alice"}),
        json!({"id":"first", "key":"alice", "version":1, "value":{"email":NEXT}}),
        json!({"id":"stale", "key":"alice", "version":0, "value":{"email":NEXT}}),
        json!({"id":"bad", "key":"alice", "version":1, "value":{"email":"invalid"}}),
        json!({"id":"extra", "key":"alice", "version":1, "value":{"email":NEXT, "owner":"alice"}}),
        json!({"id":"extra", "key":"alice", "version":1, "value":{"email":NEXT}, "admin":true}),
    ] {
        app.execute(&mut app.pg("provision"), &format!("{rejected}\n"), false);
    }
    app.execute(
        app.pg("provision")
            .env("AIV_ADMIN_DATABASE_URL", &app.service_url),
        &format!("{next}\n"),
        false,
    );
    // Both lines would be valid commands alone. A second envelope invalidates the batch.
    app.execute(
        &mut app.pg("provision"),
        &format!("{next}\n{first}\n"),
        false,
    );
    assert_eq!(
        app.admin
            .query_one("SELECT count(*) FROM ledger", &[])
            .unwrap()
            .get::<_, i64>(0),
        1,
        "Rejected provisioning must leave the ledger unchanged"
    );
    app.provision(&next, 2);
    // Even after the value changes, retrying an earlier command recovers only its receipt.
    app.provision(&first, 1);
    app.verify(2, NEXT);

    let request = format!("{}\n", json!({"token":app.alice, "owner":"alice"}));
    app.execute(
        app.command("run")
            .env("AIV_IDENTITY_FILE", app.dir.path().join("local.json")),
        &request,
        false,
    );
    app.execute(&mut app.pg("serve"), "", false);
    app.execute(
        app.pg("audit")
            .args(["--deep", "--json"])
            .env("AIV_SECRET", random_hex()),
        "",
        false,
    );
}

#[test]
fn protected_history_survives_rotation_with_the_same_owner_and_read_only_login() {
    let mut app = Fixture::new();
    app.execute(&mut app.pg("deploy"), "", true);
    app.admin
        .batch_execute(&format!(
            "SET search_path TO aiv_tx_{}, pg_temp",
            app.namespace
        ))
        .unwrap();
    let first = json!({"id":"first", "key":"alice", "version":0, "value":{"email":FIRST}});
    app.provision(&first, 1);
    let path = app.dir.path().join("project/aiv.toml");
    let previous = app.dir.path().join("previous.toml");
    let old = fs::read_to_string(&path).unwrap();
    fs::write(&previous, old.replace("AIV_SECRET", "AIV_PREVIOUS_SECRET")).unwrap();
    fs::write(&path, old.replace("v1", "v2")).unwrap();
    let old_key = std::mem::replace(&mut app.key, random_hex());
    let missing = app.execute(&mut app.pg("migrate"), "", false);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--from"));
    let migration = app.execute(
        app.pg("migrate")
            .arg("--leaked")
            .arg("--from")
            .arg(&previous)
            .env("AIV_PREVIOUS_SECRET", &old_key),
        "",
        true,
    );
    let reply: Value = serde_json::from_slice(&migration.stdout).unwrap();
    assert_eq!(reply["rows"], 1);
    assert_eq!(reply["key_id"], "v2");
    assert!(reply["note"].as_str().unwrap().starts_with("Every record has new keys"));
    assert!(!String::from_utf8_lossy(&migration.stdout).contains(&old_key));
    app.execute(app.pg("run").env("AIV_SECRET", old_key), "", false);
    app.provision(&first, 1);
    app.verify(1, FIRST);
}

#[test]
fn protected_requests_check_the_operator_file_and_honor_revocation_and_denial() {
    let app = Fixture::new();
    app.execute(&mut app.pg("deploy"), "", true);
    for (actor, email) in [("alice", FIRST), ("bob", NEXT)] {
        app.provision(
            &json!({"id":actor, "key":actor, "version":0, "value":{"email":email}}),
            1,
        );
    }
    let tokens = app.dir.path().join("tokens.json");
    app.execute(app.pg("run").env_remove("AIV_IDENTITY_FILE"), "", false);
    app.execute(
        app.pg("run")
            .env("AIV_IDENTITY_FILE", app.dir.path().join("local.json")),
        "",
        false,
    );
    fs::set_permissions(&tokens, fs::Permissions::from_mode(0o644)).unwrap();
    app.execute(&mut app.pg("run"), "", false);
    fs::set_permissions(&tokens, fs::Permissions::from_mode(0o600)).unwrap();

    let alice = &app.alice;
    let bob = &app.bob;
    let denied = [
        request(alice, "bob"),
        request(bob, "alice"),
        request(alice, "unknown"),
        request(&random_hex(), "alice"),
        request(&digest(alice), "alice"),
        request("alice", "alice"),
        request("", "alice"),
        json!({"token":alice, "owner":"alice", "email":"b@x"}).to_string(),
        json!({"token":alice, "owner":"alice", "viewer":"alice"}).to_string(),
        json!({"token":alice, "owner":null}).to_string(),
        json!({"token":alice}).to_string(),
        json!({"owner":"alice"}).to_string(),
        format!(r#"{{"token":"{alice}","owner":"alice","owner":"alice"}}"#),
        format!(r#"{{"token":"{alice}","token":"{alice}","owner":"alice"}}"#),
        format!(r#"{{"token":"{alice}","owner":"alice","ow\u006eer":"alice"}}"#),
        format!("{}{}", request(alice, "alice"), " ".repeat(4096)),
        format!("{} extra", request(alice, "alice")),
        "{".into(),
        "null".into(),
        String::new(),
    ];

    let before = request(alice, "alice");
    let after = request(bob, "bob");
    let input = format!("{before}\n{}\n{after}\n", denied.join("\n"));
    let out = app.execute(&mut app.pg("run"), &input, true);
    let expected = format!(
        "{}\n{}{}\n",
        json!({"email":FIRST}),
        DENIED.repeat(denied.len()),
        json!({"email":NEXT})
    );
    assert!(
        out.stdout == expected.as_bytes(),
        "Unexpected release or diagnostic on stdout"
    );

    // Revoke only Alice between requests on the same live pipe.
    let mut child = app
        .pg("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut first = String::new();
        output.read_line(&mut first).unwrap();
        sender.send(first).unwrap();
        let mut rest = String::new();
        output.read_to_string(&mut rest).unwrap();
        rest
    });
    writeln!(input, "{before}").unwrap();
    let Ok(first) = receiver.recv_timeout(Duration::from_secs(30)) else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("The protected entry did not answer on an open pipe");
    };
    let pending = app.dir.path().join("pending");
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&pending)
        .unwrap();
    serde_json::to_writer(file, &json!({"tokens":{(digest(bob)):"bob"}})).unwrap();
    fs::rename(pending, tokens).unwrap();
    writeln!(input, "{before}\n{after}").unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    assert_eq!(first, format!("{}\n", json!({"email":FIRST})));
    assert_eq!(
        reader.join().unwrap(),
        format!("{DENIED}{}\n", json!({"email":NEXT}))
    );

    // Bob still has a valid token and a stored address. His Aiv rule may deny release.
    fs::write(
        app.dir.path().join("project/src/main.aivl"),
        "main viewer Principal email Email = privacy.deny\n",
    )
    .unwrap();
    let out = app.execute(&mut app.pg("run"), &format!("{after}\n"), true);
    assert_eq!(out.stdout, DENIED.as_bytes());
}

#[test]
#[ignore = "timing only, requires AIV_TEST_DATABASE_URL and OTP"]
fn postgres_privacy_measurement() {
    const WARMUP: usize = 32;
    const SAMPLES: usize = 512;

    let app = Fixture::new();
    app.execute(&mut app.pg("deploy"), "", true);
    app.provision(
        &json!({"id":"first", "key":"alice", "version":0, "value":{"email":FIRST}}),
        1,
    );
    let requests = [
        format!("{}\n", request(&app.alice, "alice")),
        format!("{}\n", request(&app.bob, "alice")),
    ];
    let expected = [format!("{}\n", json!({"email": FIRST})), DENIED.to_owned()];
    let mut child = app
        .pg("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut errors = child.stderr.take().unwrap();
    let stderr = thread::spawn(move || std::io::copy(&mut errors, &mut std::io::sink()));
    // Keep channel scheduling outside the measured round trips. Bound the
    // whole exchange, including the first response and closing both pipes.
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut times = [Vec::with_capacity(SAMPLES), Vec::with_capacity(SAMPLES)];
        let mut reply = Vec::with_capacity(128);
        for round in 0..WARMUP + SAMPLES {
            for i in 0..2 {
                reply.clear();
                let start = Instant::now();
                input.write_all(requests[i].as_bytes()).unwrap();
                output
                    .by_ref()
                    .take(4096)
                    .read_until(b'\n', &mut reply)
                    .unwrap();
                let elapsed = start.elapsed().as_micros();
                assert!(
                    reply == expected[i].as_bytes(),
                    "Unexpected protected response"
                );
                if round >= WARMUP {
                    times[i].push(elapsed);
                }
            }
        }
        drop(input);
        assert!(
            output.fill_buf().unwrap().is_empty(),
            "Extra protected output"
        );
        assert_eq!(stderr.join().unwrap().unwrap(), 0, "Unexpected diagnostics");
        let _ = sender.send(times);
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    let Ok(times) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("Protected measurement failed or timed out");
    };
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Protected reader did not exit");
        }
        thread::yield_now();
    }
    for (operation, mut samples) in ["owner", "cross_owner_denied"].into_iter().zip(times) {
        samples.sort_unstable();
        let quantile = |p: usize| samples[(samples.len() * p).div_ceil(100) - 1];
        println!(
            "{}",
            json!({
                "transport":"pipe", "cipher":"aes-256-gcm", "clients":1, "operation":operation,
                "warmup":WARMUP, "requests":samples.len(),
                "p50_us":quantile(50), "p95_us":quantile(95), "p99_us":quantile(99)
            })
        );
    }
}
