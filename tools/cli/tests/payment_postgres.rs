#![cfg(all(feature = "server", unix))]
//! Lose provider replies and kill the host around a real encrypted ledger.
//! Needs a disposable PostgreSQL in AIV_TEST_DATABASE_URL and loopback sockets.
//! All payments, credentials and certificates are synthetic.
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const TOKEN: &str = "synthetic-provider-token";
const WEBHOOK: &str = "synthetic-webhook-secret";

fn random() -> String {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Trial {
    provider: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    dir: TempDir,
    owner_url: String,
    service_url: String,
    service: String,
    ns: String,
    key: String,
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = self.provider.kill();
        let _ = self.provider.wait();
        if let Ok(mut db) = Client::connect(&self.owner_url, NoTls) {
            let done = db.batch_execute(&format!(
                "DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {};",
                self.ns, self.service
            ));
            if !thread::panicking() {
                done.unwrap();
            }
        }
    }
}

impl Trial {
    fn new() -> Self {
        let owner_url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (_, endpoint) = owner_url.split_once('@').unwrap();
        assert!(!endpoint.contains(['@', ',', '?', '#']));
        assert!(endpoint.starts_with("127.0.0.1:") || endpoint.starts_with("localhost:"));
        let ns = format!("pay_{}", &random()[..12]);
        let service = format!("payer_{ns}");
        let password = random();
        Client::connect(&owner_url, NoTls)
            .unwrap()
            .batch_execute(&format!(
                "CREATE ROLE {service} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        let dir = tempdir().unwrap();
        let mut provider = Command::new("escript")
            .arg("tests/outbound_tls/double.escript")
            .arg(dir.path().join("roots.pem"))
            .args([TOKEN, WEBHOOK])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut trial = Self {
            input: provider.stdin.take().unwrap(),
            output: BufReader::new(provider.stdout.take().unwrap()),
            provider,
            service_url: format!("postgresql://{service}:{password}@{endpoint}"),
            owner_url,
            service,
            ns,
            key: random(),
            dir,
        };
        let port = trial.line()["honest"].to_string();
        // Two revisions of one policy. The second expires keys at once.
        for (name, seconds) in [("app", "86400"), ("brief", "1")] {
            let root = trial.dir.path().join(name);
            fs::create_dir_all(root.join("src")).unwrap();
            let example = Path::new("../../examples/payments");
            for file in ["domain", "payment", "gateway"] {
                let file = format!("src/{file}.aivl");
                fs::copy(example.join(&file), root.join(&file)).unwrap();
            }
            let manifest = fs::read_to_string(example.join("aiv.toml"))
                .unwrap()
                .replacen("port = 8443", &format!("port = {port}"), 1)
                .replacen(
                    "key_seconds = 86400",
                    &format!("key_seconds = {seconds}"),
                    1,
                )
                .replacen("aiv_payments", &trial.service, 1);
            fs::write(root.join("aiv.toml"), manifest).unwrap();
        }
        let out = Command::new(KIT)
            .arg("deploy")
            .arg(trial.dir.path().join("app"))
            .args(["--postgres", &trial.ns])
            .env("AIV_PAYMENTS_KEY", &trial.key)
            .env("AIV_ADMIN_DATABASE_URL", &trial.owner_url)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        trial
    }

    fn line(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn seen(&mut self) -> Value {
        self.input.write_all(b"report\n").unwrap();
        self.line()
    }

    /// An event as the provider would sign it, `age` seconds ago.
    fn event(&mut self, age: i64, id: &str, key: &str, status: &str) -> Value {
        let body = json!({"id":id,"key":key,"status":status,"reference":"ch_event"});
        writeln!(self.input, "sign {age} {body}").unwrap();
        self.line()
    }

    fn command(&self, app: &str, step: &str) -> Command {
        let mut command = Command::new(KIT);
        command
            .args(["pay", step])
            .arg(self.dir.path().join(app))
            .args(["--postgres", &self.ns])
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env("AIV_DATABASE_URL", &self.service_url)
            .env("AIV_PAYMENTS_KEY", &self.key)
            .env("PROVIDER_TOKEN", TOKEN)
            .env("PROVIDER_WEBHOOK_SECRET", WEBHOOK)
            .env("AIV_OUTBOUND_CA_FILE", self.dir.path().join("roots.pem"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    #[track_caller]
    fn pay(&self, app: &str, step: &str, input: &[Value]) -> Vec<Value> {
        self.finish(self.start(app, step, input))
    }

    fn start(&self, app: &str, step: &str, input: &[Value]) -> Child {
        let mut child = self.command(app, step).process_group(0).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for line in input {
            writeln!(stdin, "{line}").unwrap();
        }
        child
    }

    #[track_caller]
    fn finish(&self, child: Child) -> Vec<Value> {
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8([out.stdout.clone(), out.stderr.clone()].concat()).unwrap();
        for secret in [TOKEN, WEBHOOK, &self.key, &self.service_url] {
            assert!(!text.contains(secret), "The host exposed a credential");
        }
        assert!(out.status.success() && out.stderr.is_empty(), "{text}");
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// The provider key of a payment, as the provider received it.
    fn provider_key(&mut self) -> String {
        self.seen()["key /v1/charges"].as_str().unwrap().into()
    }
}

fn intent(key: &str, order: &str) -> Value {
    json!({"key":key,"value":{"stage":"Pending","order":order,"amount":1200,"currency":"EUR","reference":""}})
}

/// (key, result, stage) of each reply line.
fn outline(rows: &[Value]) -> Vec<(&str, &str, &str)> {
    rows.iter()
        .map(|row| {
            let text = |name: &str| row[name].as_str().unwrap_or("");
            (text("key"), text("result"), text("stage"))
        })
        .collect()
}

#[test]
fn a_lost_reply_is_unknown_and_reconciles_to_one_charge() {
    let mut trial = Trial::new();
    let batch = [
        intent("p1", "good-1"),
        intent("p2", "lost-2"),
        intent("p3", "declined-3"),
        intent("p4", "unrecorded-4"),
        intent("p5", "broke-5"),
    ];
    let first = trial.pay("app", "submit", &batch);
    assert_eq!(
        outline(&first),
        [
            ("p1", "commit", "Confirmed"),
            ("p2", "commit", "Unknown"),
            ("p3", "commit", "Failed"),
            ("p4", "commit", "Unknown"),
            ("p5", "commit", "Unknown"),
        ]
    );
    // The same request returns the recorded outcome. Another payload conflicts.
    let mut again = batch.to_vec();
    again.push(intent("p2", "good-2"));
    let mut supplied = intent("p6", "good-6");
    supplied["value"]["expires"] = json!(1);
    let mut settled = intent("p7", "good-7");
    settled["value"]["stage"] = json!("Confirmed");
    again.extend([supplied, settled, json!("p8")]);
    let replies = trial.pay("app", "submit", &again);
    assert_eq!(
        outline(&replies),
        [
            ("p1", "replay", "Confirmed"),
            ("p2", "replay", "Unknown"),
            ("p3", "replay", "Failed"),
            ("p4", "replay", "Unknown"),
            ("p5", "replay", "Unknown"),
            ("p2", "conflict", "Unknown"),
            ("", "", ""),
            ("p7", "reject", ""),
            ("", "", ""),
        ]
    );
    assert_eq!(replies[6]["error"], "invalid");
    // A new process reads the unknown outcome from the ledger.
    let durable = trial.pay("app", "status", &[]);
    assert_eq!(durable[1]["stage"], "Unknown");
    assert_eq!(durable[1]["open"], true);
    assert_eq!(durable[2]["open"], false);

    // The lookup settles what the provider knows. A missing charge stays open.
    let settled = trial.pay("app", "reconcile", &[]);
    assert_eq!(
        outline(&settled),
        [
            ("p2", "commit", "Confirmed"),
            ("p4", "unchanged", "Unknown"),
            ("p5", "commit", "Failed"),
        ]
    );
    let seen = trial.seen();
    for order in ["good-1", "lost-2", "broke-5"] {
        assert_eq!(seen[format!("charged {order}")], 1, "{seen}");
    }
    for order in ["good-1", "lost-2", "declined-3", "unrecorded-4", "broke-5"] {
        assert_eq!(seen[format!("attempts {order}")], 1, "{seen}");
    }
    assert_eq!(seen["POST /v1/charges"], 5);
    assert_eq!(seen["authorized"], seen["honest requests"]);

    // The database stores no order, reference or credential in plaintext.
    let mut db = Client::connect(&trial.owner_url, NoTls).unwrap();
    let rows: i64 = db
        .query_one(
            &format!("SELECT count(*) FROM aiv_tx_{}.ledger", trial.ns),
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(rows, 12);
    for text in ["lost-2", "ch_lost-2", TOKEN, WEBHOOK] {
        let found: i64 = db
            .query_one(
                &format!(
                    "SELECT count(*) FROM aiv_tx_{}.ledger l WHERE position($1::text IN l::text) > 0 OR position(convert_to($1,'UTF8') IN l.frame) > 0",
                    trial.ns
                ),
                &[&text],
            )
            .unwrap()
            .get(0);
        assert_eq!(found, 0, "{text}");
    }
}

#[test]
fn verified_events_are_deduplicated_and_never_overwrite_an_outcome() {
    let mut trial = Trial::new();
    let sent = trial.pay("app", "submit", &[intent("p1", "lost-1")]);
    assert_eq!(outline(&sent), [("p1", "commit", "Unknown")]);
    let key = trial.provider_key();
    let (payment, digest) = key.split_once('.').unwrap();
    assert_eq!((payment, digest.len()), ("p1", 64));

    let waiting = trial.event(0, "evt_1", &key, "processing");
    let paid = trial.event(0, "evt_2", &key, "paid");
    // Older news arrives last, under its own identifier.
    let late = trial.event(120, "evt_0", &key, "failed");
    let stale = trial.event(3600, "evt_3", &key, "paid");
    let other_payload = trial.event(0, "evt_4", &format!("p1.{}", "0".repeat(64)), "paid");
    let other_payment = trial.event(0, "evt_5", &format!("p9.{digest}"), "paid");
    let mut forged = paid.clone();
    forged["body"] = json!(paid["body"].as_str().unwrap().replace("paid", "failed"));
    let events = [
        stale,
        forged,
        other_payload,
        other_payment,
        json!({"signature":"t=1,v1=00","body":"{}"}),
        waiting,
        paid.clone(),
        paid.clone(),
        late.clone(),
        paid,
        late,
    ];
    let replies = trial.pay("app", "events", &events);
    let errors: Vec<_> = replies[..5].iter().map(|r| r["error"].clone()).collect();
    assert_eq!(
        errors,
        [
            "unverified",
            "unverified",
            "unknown_payment",
            "unknown_payment",
            "unverified"
        ]
    );
    assert_eq!(
        outline(&replies[5..]),
        [
            ("p1", "unchanged", "Unknown"),
            ("p1", "commit", "Confirmed"),
            ("p1", "duplicate", "Confirmed"),
            ("p1", "reject", "Confirmed"),
            ("p1", "duplicate", "Confirmed"),
            ("p1", "reject", "Confirmed"),
        ]
    );
    assert!(trial.pay("app", "reconcile", &[]).is_empty());
    let status = trial.pay("app", "status", &[]);
    assert_eq!(status[0]["version"], 3);
    assert_eq!(trial.seen()["attempts lost-1"], 1);
}

#[test]
fn a_killed_host_recovers_without_a_second_charge() {
    let mut trial = Trial::new();
    let mut child = trial.start("app", "submit", &[intent("p1", "held-1")]);
    let limit = Instant::now() + Duration::from_secs(20);
    while trial.seen()["charged held-1"] != 1 {
        assert!(Instant::now() < limit, "The provider saw no charge");
        thread::sleep(Duration::from_millis(50));
    }
    // The money moved. No process survives to record it.
    let killed = Command::new("kill")
        .args(["-9", &format!("-{}", child.id())])
        .status()
        .unwrap();
    assert!(killed.success());
    child.wait().unwrap();
    let status = trial.pay("app", "status", &[]);
    assert_eq!(outline(&status), [("p1", "status", "Pending")]);
    assert_eq!(status[0]["open"], true);
    // A retry from the client must not charge again.
    let retry = trial.pay("app", "submit", &[intent("p1", "held-1")]);
    assert_eq!(outline(&retry), [("p1", "replay", "Pending")]);
    let settled = trial.pay("app", "reconcile", &[]);
    assert_eq!(outline(&settled), [("p1", "commit", "Confirmed")]);
    let seen = trial.seen();
    assert_eq!(seen["charged held-1"], 1);
    assert_eq!(seen["attempts held-1"], 1);
}

#[test]
fn competing_hosts_send_one_charge() {
    let mut trial = Trial::new();
    let hosts: Vec<_> = (0..4)
        .map(|_| trial.start("app", "submit", &[intent("p1", "good-1")]))
        .collect();
    let results: Vec<_> = hosts
        .into_iter()
        .map(|child| trial.finish(child)[0]["result"].clone())
        .collect();
    assert_eq!(
        results.iter().filter(|r| *r == "commit").count(),
        1,
        "{results:?}"
    );
    assert_eq!(results.iter().filter(|r| *r == "replay").count(), 3);
    let seen = trial.seen();
    assert_eq!(seen["attempts good-1"], 1);
    assert_eq!(seen["charged good-1"], 1);
}

#[test]
fn an_expired_key_escalates_an_unresolved_payment() {
    let mut trial = Trial::new();
    let sent = trial.pay("brief", "submit", &[intent("p1", "unrecorded-1")]);
    assert_eq!(outline(&sent), [("p1", "commit", "Unknown")]);
    thread::sleep(Duration::from_millis(1500));
    let review = trial.pay("brief", "reconcile", &[]);
    assert_eq!(outline(&review), [("p1", "commit", "Review")]);
    // A person decides from here. The host neither retries nor looks it up.
    assert!(trial.pay("brief", "reconcile", &[]).is_empty());
    let retry = trial.pay("brief", "submit", &[intent("p1", "unrecorded-1")]);
    assert_eq!(outline(&retry), [("p1", "replay", "Review")]);
    assert_eq!(trial.seen()["attempts unrecorded-1"], 1);
    // Verified evidence can still settle it.
    let key = trial.provider_key();
    let paid = trial.event(0, "evt_1", &key, "paid");
    let settled = trial.pay("brief", "events", &[paid]);
    assert_eq!(outline(&settled), [("p1", "commit", "Confirmed")]);
}
