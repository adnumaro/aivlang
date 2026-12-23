//! One project serves people over HTTP and sends their decisions through the
//! queue. The service has the storage key and no provider credential. The
//! dispatcher has both and none of the program.
use super::*;
use std::{fs::OpenOptions, net::TcpStream, os::unix::fs::OpenOptionsExt};

pub struct Served {
    pub trial: Trial,
    pub app: PathBuf,
    base: &'static str,
    host: Child,
    address: String,
    owner: String,
    member: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.host.kill();
        let _ = self.host.wait();
    }
}

impl Served {
    fn new() -> Self {
        Self::with(|text| text)
    }

    fn with(edit: impl Fn(String) -> String) -> Self {
        Self::start("checkout", "/payments", edit, None)
    }

    /// With a screen the service has pages, so it answers only over HTTPS.
    pub fn start(
        example: &str,
        base: &'static str,
        edit: impl Fn(String) -> String,
        screen: Option<&str>,
    ) -> Self {
        let trial = Trial::empty();
        let app = trial.copy(example, "app", edit);
        if let Some(screen) = screen {
            fs::write(app.join("src/screen.aivl"), screen).unwrap();
            certificate(trial.dir.path());
        }
        trial.operator("deploy", &app, &[]);
        let (owner, member) = (random(), random());
        directory(&trial, &app, &[(&owner, "alice"), (&member, "reader")]);
        grant(&trial, &app, &["--expect", "0"]);
        assert_eq!(trial.install(&[])["skipped"], 0);
        let mut serve = trial.command("serve", &app);
        if screen.is_some() {
            serve
                .arg("--https")
                .arg(trial.dir.path().join("https.json"));
        }
        let mut host = serve
            .args(["--port", "0"])
            .env_remove("AIV_DISPATCH_DATABASE_URL")
            .env_remove("AIV_DISPATCH_KEY")
            .env_remove("GATEWAY_KEY")
            .env_remove("AIV_OUTBOUND_CA_FILE")
            .env("AIV_IDENTITY_FILE", trial.dir.path().join("directory"))
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(host.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line
            .trim()
            .split_once("://")
            .map(|(_, address)| address)
            .unwrap_or_else(|| panic!("The service did not start"))
            .trim_end_matches('/')
            .to_owned();
        Self {
            trial,
            app,
            base,
            host,
            address,
            owner,
            member,
        }
    }

    fn call(&self, token: &str, method: &str, path: &str, body: &str) -> (u16, Value) {
        let mut socket = TcpStream::connect(&self.address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let length = match body.len() {
            0 => String::new(),
            n => format!("Content-Type: application/json\r\nContent-Length: {n}\r\n"),
        };
        write!(
            socket,
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {token}\r\n{length}\r\n{body}",
            self.address
        )
        .unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        assert!(!reply.contains(TOKEN) && !reply.contains(token));
        let (head, text) = reply.split_once("\r\n\r\n").unwrap();
        let code = head.split(' ').nth(1).unwrap().parse().unwrap();
        (code, serde_json::from_str(text).unwrap())
    }

    /// The owner writes the next revision of one payment.
    pub fn put(&self, key: &str, version: u64, value: Value) -> (u16, Value) {
        self.write(key, &random(), version, value)
    }

    /// The same with an id that the owner chooses.
    pub fn write(&self, key: &str, id: &str, version: u64, value: Value) -> (u16, Value) {
        let body = json!({"id": id, "version": version, "value": value});
        self.call(
            &self.owner,
            "PUT",
            &format!("{}/{key}", self.base),
            &body.to_string(),
        )
    }

    pub fn get(&self, key: &str) -> Value {
        let path = format!("{}/{key}", self.base);
        let (code, reply) = self.call(&self.owner, "GET", &path, "");
        assert_eq!(code, 200, "{reply}");
        reply
    }

    /// Draft a payment and decide to send it.
    pub fn decide(&self, key: &str, order: &str) {
        for (version, stage) in [(0, "Draft"), (1, "Pending")] {
            let (code, reply) = self.put(key, version, payment(stage, order));
            assert_eq!(code, 200, "{reply}");
        }
    }

    pub fn pass(&self) -> Value {
        self.trial.dispatch(&self.app)
    }
}

fn certificate(dir: &Path) {
    let made = Command::new("openssl")
        .current_dir(dir)
        .args("req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost -addext subjectAltName=DNS:localhost -keyout key.pem -out cert.pem".split(' '))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let config = json!({"host":"localhost","bind":"127.0.0.1","cert_file":dir.join("cert.pem"),"key_file":dir.join("key.pem")});
    fs::write(dir.join("https.json"), config.to_string()).unwrap();
    for file in ["cert.pem", "key.pem", "https.json"] {
        fs::set_permissions(dir.join(file), fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// Who holds a token, and what alice owns.
fn directory(trial: &Trial, app: &Path, tokens: &[(&str, &str)]) {
    let policy = Command::new(KIT)
        .arg("inspect")
        .arg(app)
        .arg("--json")
        .output()
        .unwrap();
    assert!(policy.status.success(), "{policy:?}");
    let policy: Value = serde_json::from_slice(&policy.stdout).unwrap();
    let hash = |token: &str| -> String {
        Sha256::digest(token.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let tokens: BTreeMap<_, _> = tokens.iter().map(|(t, who)| (hash(t), *who)).collect();
    let record =
        json!({"owner":"alice","members":["reader"],"editors":[],"revision":0,"approvals":[]});
    let records: BTreeMap<_, _> = (1..10).map(|n| (format!("p{n}"), record.clone())).collect();
    let next = trial.dir.path().join("next");
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&next)
        .unwrap();
    serde_json::to_writer(
        file,
        &json!({"namespace":trial.ns,"policy":policy["access"]["policy"],"tokens":tokens,"records":records}),
    )
    .unwrap();
    fs::rename(next, trial.dir.path().join("directory")).unwrap();
}

pub fn grant(trial: &Trial, app: &Path, args: &[&str]) {
    let out = trial
        .command("grants", app)
        .args(args)
        .env("AIV_IDENTITY_FILE", trial.dir.path().join("directory"))
        .env("AIV_ADMIN_DATABASE_URL", &trial.owner_url)
        .output()
        .unwrap();
    assert!(trial.quiet(out).status.success());
}

pub fn payment(stage: &str, order: &str) -> Value {
    json!({"stage":stage,"order":order,"amount":1200,"currency":"eur","reference":"","reason":""})
}

/// The whole slice: a person decides over HTTP and the queue delivers it.
#[test]
fn a_web_service_commits_a_decision_and_the_queue_delivers_it() {
    let mut served = Served::new();
    let (code, _) = served.put("p1", 0, payment("Draft", "good-1"));
    assert_eq!(code, 200);
    // A draft is not a decision.
    assert_eq!(counts(&served.pass()), BTreeMap::new());
    let (code, _) = served.put("p1", 1, payment("Pending", "good-1"));
    assert_eq!(code, 200);
    assert_eq!(served.trial.seen()["attempts good-1"], Value::Null);
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    // The running service shows the answer to the owner, and to a member
    // without the field that only the owner may read.
    let mut value = payment("Confirmed", "good-1");
    value["reference"] = json!("ch_good-1");
    assert_eq!(
        served.get("p1"),
        json!({"key":"p1","version":3,"value":value})
    );
    let (code, seen) = served.call(&served.member, "GET", "/payments/p1", "");
    value.as_object_mut().unwrap().remove("reference");
    assert_eq!((code, &seen["value"]), (200, &value));
    assert_eq!(served.trial.seen()["attempts good-1"], 1);
    assert_eq!(counts(&served.pass()), BTreeMap::from([("sent", 1)]));
}

/// The entry accepts these revisions, because the queue has to write them. It
/// cannot see who is asking. The service can, and refuses them from a person.
#[test]
fn a_person_cannot_record_what_the_provider_answered() {
    let mut served = Served::new();
    let claimed = |stage: &str| {
        let mut value = payment(stage, "lost-1");
        value["reference"] = json!("ch_invented");
        value
    };
    served.decide("p1", "lost-1");
    for stage in ["Confirmed", "Failed", "Unknown"] {
        assert_eq!(served.put("p1", 2, claimed(stage)).0, 403, "{stage}");
    }
    // Any other change to a waiting record would be a second request.
    let mut dearer = payment("Pending", "lost-1");
    dearer["amount"] = json!(9900);
    assert_eq!(served.put("p1", 2, dearer).0, 403);
    assert_eq!(served.put("p1", 2, payment("Pending", "lost-1")).0, 403);
    // The provider charged and the reply was lost. That stays the queue's.
    let blind = served.trial.copy("checkout", "blind", without_lookup);
    assert_eq!(
        counts(&served.trial.dispatch(&blind)),
        BTreeMap::from([("claims", 1), ("unknown", 1)])
    );
    assert_eq!(served.get("p1")["value"]["stage"], "Unknown");
    for stage in ["Confirmed", "Failed", "Pending"] {
        assert_eq!(served.put("p1", 3, claimed(stage)).0, 403, "{stage}");
    }
    assert_eq!(counts(&served.pass()), BTreeMap::from([("sent", 1)]));
    assert_eq!(served.get("p1")["value"]["reference"], "ch_lost-1");
    assert_eq!(served.trial.seen()["attempts lost-1"], 1);
}

/// A decision can be taken back until it leaves. Then nothing is sent.
#[test]
fn a_withdrawn_decision_is_not_sent() {
    let mut served = Served::new();
    served.decide("p1", "good-1");
    assert_eq!(served.put("p1", 2, payment("Draft", "good-1")).0, 200);
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("cancelled", 1)])
    );
    assert_eq!(served.trial.seen()["attempts good-1"], Value::Null);
    // Deciding again is a new decision.
    assert_eq!(served.put("p1", 3, payment("Pending", "good-1")).0, 200);
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("sent", 1), ("cancelled", 1)])
    );
    assert_eq!(served.trial.seen()["attempts good-1"], 1);
}

/// An operator who disables the grants stops every writer, also the queue. A
/// decision that was committed stands, even if its author has lost access.
#[test]
fn disabled_grants_stop_the_queue_and_a_committed_decision_stands() {
    let mut served = Served::new();
    served.decide("p1", "good-1");
    grant(&served.trial, &served.app, &["--expect", "1", "--disable"]);
    let stopped = served.trial.quiet(
        served
            .trial
            .command("dispatch", &served.app)
            .output()
            .unwrap(),
    );
    assert!(!stopped.status.success());
    assert!(stopped.stderr.starts_with(b"Q502 "), "{stopped:?}");
    assert_eq!(served.trial.seen()["attempts good-1"], Value::Null);
    // Alice has no token any more.
    let reader = served.member.clone();
    directory(&served.trial, &served.app, &[(&reader, "reader")]);
    grant(&served.trial, &served.app, &["--expect", "2"]);
    assert_eq!(served.put("p1", 2, payment("Draft", "good-1")).0, 403);
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    let (code, seen) = served.call(&reader, "GET", "/payments/p1", "");
    assert_eq!((code, &seen["value"]["stage"]), (200, &json!("Confirmed")));
}

/// A guarded rule may judge the record alone. The service still knows who
/// writes, so the shorter rule opens nothing.
#[test]
fn a_rule_without_history_keeps_the_same_walls() {
    let served = Served::with(|text| {
        match text.find("main key next") {
        Some(_) => "main p:domain.Payment = p.order != \"\" && p.amount > 0 && (p.stage != domain.Confirmed || p.reference != \"\")\n".into(),
        None => text
            .replace("\"aiv/tx\", ", "")
            .replace("base = \"/payments\"\n", "base = \"/payments\"\ncollection = true\n"),
    }
    });
    served.decide("p1", "good-1");
    let mut invented = payment("Confirmed", "good-1");
    invented["reference"] = json!("ch_invented");
    assert_eq!(served.put("p1", 2, invented).0, 403);
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(served.get("p1")["value"]["reference"], "ch_good-1");
    // The list of records shows the conclusion like any other revision.
    let (code, page) = served.call(&served.owner, "GET", "/payments?limit=2", "");
    assert_eq!(code, 200, "{page}");
    assert_eq!(page["items"], json!([{"key":"p1","version":3}]), "{page}");
}

/// A person takes the decision back while the provider is charging. The call
/// cannot be recalled. The record keeps the person's draft, and the delivery
/// ends with a person instead of hiding a charge.
#[test]
fn a_withdrawal_during_the_call_ends_with_a_person() {
    // The provider charges and then says nothing until the call times out.
    let mut served =
        Served::with(|text| text.replacen("timeout_ms = 20000", "timeout_ms = 12000", 1));
    served.decide("p1", "held-1");
    let pass = served
        .trial
        .command("dispatch", &served.app)
        .spawn()
        .unwrap();
    let start = Instant::now();
    while served.trial.seen()["charged held-1"] != 1 {
        assert!(start.elapsed().as_secs() < 90, "The provider saw no call");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(served.put("p1", 2, payment("Draft", "held-1")).0, 200);
    let report = served.trial.report(pass);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("escalated", 1)])
    );
    assert_eq!(review(&report), [("p1", "escalated")]);
    // The lookup found the charge. The person who has to look gets its number.
    let found = json!({"stage":"Confirmed","reference":"ch_held-1"});
    assert_eq!(report["review"][0]["answer"], found);
    assert_eq!(served.get("p1")["value"]["stage"], "Draft");
    assert_eq!(served.trial.seen()["attempts held-1"], 1);
}

/// The answer to a decision that nobody holds any more arrives after a new one.
/// It closes its own delivery and nothing else. On d75208c it settled the new
/// decision, which was then never sent, and nothing named the money that had
/// moved.
#[test]
fn an_answer_settles_only_the_decision_that_asked_for_it() {
    let mut served = Served::new();
    let pay = |stage: &str, order: &str, amount: u64| {
        let mut value = payment(stage, order);
        value["amount"] = amount.into();
        value
    };
    // A charge that went through, and one that the provider declined.
    served.decide("p1", "good-1");
    served.decide("p2", "declined-2");
    let (path, pause) = served.trial.paused_host("Kind = element(1,Outcome),");
    let mut first = served.trial.command("dispatch", &served.app);
    let first = first.env("PATH", path).spawn().unwrap();
    let start = Instant::now();
    while served.trial.seen()["POST /v1/charges"] != 2 {
        assert!(start.elapsed().as_secs() < 90, "The provider saw no call");
        thread::sleep(Duration::from_millis(5));
    }
    pause.wait();
    for (key, old, new) in [("p1", "good-1", "good-1"), ("p2", "declined-2", "good-2")] {
        for (version, value) in [
            (2, pay("Draft", old, 1200)),
            (3, pay("Draft", new, 5000)),
            (4, pay("Pending", new, 5000)),
        ] {
            let (code, reply) = served.put(key, version, value);
            assert_eq!(code, 200, "{reply}");
        }
    }
    pause.open();
    let report = served.trial.report(first);
    // A refusal did nothing, so nobody has to look at it.
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 2), ("escalated", 1), ("refused", 1)])
    );
    let held = json!({"key":"p1","state":"escalated","ticket":report["review"][0]["ticket"],
        "answer":{"stage":"Confirmed","reference":"ch_good-1"}});
    assert_eq!(report["review"], json!([held]));
    for key in ["p1", "p2"] {
        assert_eq!(served.get(key)["value"]["stage"], "Pending");
    }
    // The queue keeps the answer for the next pass, and not in plain text.
    let stored: Vec<u8> = served
        .trial
        .queue()
        .query_one("SELECT answer FROM answers", &[])
        .unwrap()
        .get(0);
    assert!(!stored.windows(4).any(|part| part == b"good"));
    let report = served.pass();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 2), ("sent", 2), ("escalated", 1), ("refused", 1)])
    );
    assert_eq!(report["review"], json!([held]));
    for key in ["p1", "p2"] {
        let record = served.get(key);
        assert_eq!(record["value"]["stage"], "Confirmed", "{record}");
        assert_eq!(record["value"]["amount"], 5000, "{record}");
    }
    let seen = served.trial.seen();
    assert_eq!(seen["attempts good-1"], 2);
    assert_eq!(seen["attempts good-2"], 1);
    assert_eq!(seen["attempts declined-2"], 1);
}

/// The host has the answer and sleeps. Meanwhile the person takes the decision
/// back, another pass calls the outcome unknown and an operator closes it. The
/// answer names money that moved, so it returns to the review, also in a queue
/// that took the place of the first. On 946d301 it was lost.
#[test]
fn an_answer_after_the_closure_returns_to_the_review() {
    for (replaced, renew) in [(false, false), (true, false), (true, true)] {
        let mut served = Served::with(without_lookup);
        let idle = served.trial.copy("checkout", "idle", |text| {
            without_lookup(text).replacen("on = \"stage=Pending\"", "on = \"stage=Failed\"", 1)
        });
        served.decide("p1", "good-1");
        let (path, pause) = served.trial.paused_host("Kind = element(1,Outcome),");
        let mut slow = served.trial.command("dispatch", &served.app);
        let slow = slow.env("PATH", path).spawn().unwrap();
        pause.wait();
        served.trial.expire();
        assert_eq!(served.put("p1", 2, payment("Draft", "good-1")).0, 200);
        let report = served.pass();
        assert_eq!(review(&report), [("p1", "unknown")]);
        let ticket = report["review"][0]["ticket"].clone();
        served.trial.close(&served.app, &ticket);
        assert_eq!(served.pass()["review"], json!([]));
        let mut next = served.app.clone();
        if replaced {
            let former = served.trial.dispatch_key.clone();
            if renew {
                served.trial.dispatch_key = random();
            }
            served.trial.renews(&idle, &former, &[]);
            next = idle;
        }
        pause.open();
        // Without its queue the host has no review of its own to report.
        let out = served.trial.quiet(slow.wait_with_output().unwrap());
        // Under a new key nobody could read what it stored, so it also prints it.
        let said = String::from_utf8_lossy(&out.stderr);
        let end = if renew { "Q505 " } else { "Q502 " };
        assert_eq!(said.starts_with(end), replaced, "{said}");
        assert_eq!(said.contains("ch_good-1"), renew, "{said}");
        let answer = if renew {
            Value::Null
        } else {
            json!({"stage":"Confirmed","reference":"ch_good-1"})
        };
        let back = json!([{"key":"p1","state":"escalated","ticket":ticket,"answer":answer}]);
        let report = served.trial.dispatch(&next);
        assert_eq!(report["review"], back);
        assert_eq!(report["escalated"], 1, "{report}");
        assert_eq!(served.get("p1")["value"]["stage"], "Draft");
        // The delivery is closed, so it does not hold up another queue. The
        // answer goes along, and there it stays until a person closes it.
        let both = served.trial.copy("checkout", "both", |text| {
            text.replacen("on = \"stage=Pending\"", "on = \"stage=Confirmed\"", 1)
        });
        served.trial.installs(&both, &["--include-history"]);
        next = both;
        assert_eq!(served.trial.dispatch(&next)["review"], back);
        served.trial.close(&next, &ticket);
        assert_eq!(served.trial.dispatch(&next)["review"], json!([]));
        assert_eq!(served.trial.seen()["attempts good-1"], 1);
    }
}

/// Seed 102 of the made-up orders. The review shows the answer that a lookup
/// found, and a person closes it. Then the host that made the call wakes up
/// with the same answer. It has been seen, whoever brings it, and it does not
/// return. A different answer does: `twin` gives its lookup another charge.
#[test]
fn seed_102_an_answer_that_was_seen_and_closed_does_not_return() {
    for (order, replaced) in [("good-1", false), ("good-1", true), ("twin-1", false)] {
        let mut served = Served::new();
        let idle = served.trial.copy("checkout", "idle", |text| {
            text.replacen("on = \"stage=Pending\"", "on = \"stage=Failed\"", 1)
        });
        served.decide("p1", order);
        let (path, pause) = served.trial.paused_host("Kind = element(1,Outcome),");
        let mut slow = served.trial.command("dispatch", &served.app);
        let slow = slow.env("PATH", path).spawn().unwrap();
        pause.wait();
        served.trial.expire();
        assert_eq!(served.put("p1", 2, payment("Draft", order)).0, 200);
        let report = served.pass();
        let first = &report["review"][0];
        let found = if order == "twin-1" {
            "ch_twin-1b"
        } else {
            "ch_good-1"
        };
        assert_eq!(first["answer"]["reference"], found, "{report}");
        let ticket = first["ticket"].clone();
        served.trial.close(&served.app, &ticket);
        let mut next = served.app.clone();
        if replaced {
            let former = std::mem::replace(&mut served.trial.dispatch_key, random());
            served.trial.renews(&idle, &former, &[]);
            next = idle;
        }
        pause.open();
        let out = served.trial.quiet(slow.wait_with_output().unwrap());
        // The queue has another key now. An answer that nobody has seen is
        // printed too, and one that a person has closed is not.
        let said = String::from_utf8_lossy(&out.stderr);
        let end = if order == "good-1" { "Q502 " } else { "Q505 " };
        assert_eq!(said.starts_with(end), replaced, "{said}");
        let last = serde_json::from_slice(&out.stdout).ok();
        for report in last.into_iter().chain([served.trial.dispatch(&next)]) {
            let review = report["review"].as_array().unwrap();
            if order == "good-1" {
                assert!(review.is_empty(), "{report}");
                assert_eq!(report["escalated"], 0, "{report}");
            } else {
                assert_eq!(review.len(), 1, "{report}");
                assert_eq!(review[0]["answer"]["reference"], "ch_twin-1");
                assert_eq!(review[0]["ticket"], ticket);
                assert_eq!(report["escalated"], 1, "{report}");
            }
        }
        assert_eq!(served.trial.seen()[format!("attempts {order}")], 1);
    }
}

/// The provider charges, and neither its reply nor its answer to the lookup is
/// what the manifest declares. The program makes nothing of them, so the review
/// shows them as they came. Two such replies may mean two things, so closing
/// the first does not cover the second.
#[test]
fn replies_that_nobody_can_read_are_shown_one_by_one() {
    let mut served = Served::new();
    let blind = served.trial.copy("checkout", "blind", without_lookup);
    served.decide("p1", "garbled-1");
    let sleep = |served: &Served, name: &str, line: &str| {
        let (path, pause) = served.trial.paused_host_in(name, line);
        let mut pass = served.trial.command("dispatch", &served.app);
        let pass = pass.env("PATH", path).spawn().unwrap();
        pause.wait();
        (pass, pause)
    };
    let (call, first) = sleep(&served, "call", "Kind = element(1,Outcome),");
    served.trial.expire();
    let (lookup, second) = sleep(
        &served,
        "lookup",
        "delivery_named(Key,fun() -> delivery_stray(Pool,S,Source,Ticket,Answers) end), none",
    );
    let report = served.trial.dispatch(&blind);
    let review = &report["review"][0];
    assert_eq!(review["state"], "unknown", "{report}");
    assert!(review["reply"].is_null() && review["answer"].is_null());
    let ticket = review["ticket"].clone();
    served.trial.close(&served.app, &ticket);
    for (pass, pause, note) in [
        (call, first, "garbled-1/call"),
        (lookup, second, "garbled-1/lookup-1"),
    ] {
        pause.open();
        let last = served.trial.report(pass);
        for report in [last, served.pass()] {
            let review = report["review"].as_array().unwrap();
            assert_eq!(review.len(), 1, "{report}");
            assert_eq!(review[0]["state"], "escalated");
            assert_eq!(review[0]["ticket"], ticket);
            let reply = &review[0]["reply"];
            let body = reply["body"].as_str().unwrap();
            assert_eq!(reply["status"], 200);
            assert_eq!(reply["bytes"], body.len());
            let body: Value = serde_json::from_str(body).unwrap();
            assert_eq!(body["note"], note);
        }
        served.trial.close(&served.app, &ticket);
        assert_eq!(served.pass()["review"], json!([]));
    }
    let seen = served.trial.seen();
    assert_eq!(seen["attempts garbled-1"], 1);
}

/// A reply that nobody can read goes to the operator's report. It leaves the
/// credential behind, also if the provider spells it with an escape.
#[test]
fn an_unread_reply_does_not_show_the_credential() {
    let served = Served::with(without_lookup);
    served.decide("p1", "leaky-1");
    served.decide("p2", "leaking-2");
    let report = served.pass();
    let review = report["review"].as_array().unwrap();
    assert_eq!(review.len(), 2, "{report}");
    for entry in review {
        assert_eq!(entry["state"], "unknown", "{report}");
        assert_eq!(entry["reply"]["status"], 200, "{report}");
        assert!(entry["reply"]["bytes"].as_u64().unwrap() > 20, "{report}");
        assert_eq!(entry["reply"].get("body"), None, "{report}");
    }
}

/// A pass stores an answer and dies before it can report it. The person knows
/// the ticket from an earlier review, where nobody knew the outcome, and closes
/// it. That covers what they have seen. The answer still comes.
#[test]
fn closing_does_not_cover_an_answer_that_no_review_has_shown() {
    let served = Served::new();
    let blind = served.trial.copy("checkout", "blind", without_lookup);
    served.decide("p1", "lost-1");
    let ticket = served.trial.dispatch(&blind)["review"][0]["ticket"].clone();
    let mut value = served.get("p1")["value"].clone();
    value["stage"] = "Draft".into();
    assert_eq!(served.put("p1", 3, value).0, 200);
    let (path, pause) = served.trial.paused_host("Shown = case Destination of");
    let mut dies = served.trial.command("dispatch", &served.app);
    let mut dies = dies.env("PATH", path).process_group(0).spawn().unwrap();
    pause.wait();
    Command::new("kill")
        .args(["-9", &format!("-{}", dies.id())])
        .status()
        .unwrap();
    dies.wait().unwrap();
    served.trial.close(&served.app, &ticket);
    let report = served.pass();
    let answer = json!({"stage":"Confirmed","reference":"ch_lost-1"});
    let back = json!([{"key":"p1","state":"escalated","ticket":ticket,"answer":answer}]);
    assert_eq!(report["review"], back);
    served.trial.close(&served.app, &ticket);
    assert_eq!(served.pass()["review"], json!([]));
}

/// The same with a lookup that the provider refuses, because it does not see
/// the charge yet. A refused call did nothing. A refused lookup proves nothing,
/// so the delivery stays open for the next one.
#[test]
fn a_lookup_that_finds_nothing_closes_nothing() {
    let mut served =
        Served::with(|text| text.replacen("timeout_ms = 20000", "timeout_ms = 12000", 1));
    let hidden = served.trial.copy("checkout", "hidden", |text| {
        text.replacen("timeout_ms = 20000", "timeout_ms = 12000", 1)
            .replacen(
                "path = \"/v1/charges?delivery={delivery}\"\n",
                "path = \"/v1/charges/hidden?delivery={delivery}\"\nrefuse = [404]\n",
                1,
            )
    });
    served.decide("p1", "held-1");
    let pass = served.trial.command("dispatch", &hidden).spawn().unwrap();
    let start = Instant::now();
    while served.trial.seen()["charged held-1"] != 1 {
        assert!(start.elapsed().as_secs() < 90, "The provider saw no call");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(served.put("p1", 2, payment("Draft", "held-1")).0, 200);
    let report = served.trial.report(pass);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("unknown", 1)])
    );
    assert_eq!(served.trial.seen()["lookups"], 1);
    // The next pass asks again, and now the provider sees it.
    let report = served.pass();
    assert_eq!(counts(&report), BTreeMap::from([("escalated", 1)]));
    assert_eq!(report["review"][0]["answer"]["reference"], "ch_held-1");
    assert_eq!(served.get("p1")["value"]["stage"], "Draft");
}

/// A person writes a remark while the outcome is unknown and leaves the stage
/// alone. That is the same decision, so the lookup still settles it.
#[test]
fn a_remark_does_not_end_the_decision() {
    let served = Served::new();
    let blind = served.trial.copy("checkout", "blind", without_lookup);
    served.decide("p1", "lost-1");
    let report = served.trial.dispatch(&blind);
    assert_eq!(review(&report), [("p1", "unknown")]);
    let mut value = served.get("p1")["value"].clone();
    value["reason"] = "asked the bank".into();
    assert_eq!(served.put("p1", 3, value).0, 200);
    assert_eq!(counts(&served.pass()), BTreeMap::from([("sent", 1)]));
    let record = served.get("p1");
    assert_eq!(record["value"]["stage"], "Confirmed", "{record}");
    assert_eq!(record["value"]["reference"], "ch_lost-1", "{record}");
}

/// The decision is taken back after the host has connected and just before it
/// marks the request. Nothing may leave.
#[test]
fn a_withdrawal_before_the_first_byte_stops_the_call() {
    let mut served = Served::new();
    served.decide("p1", "good-1");
    let line = "delivery_current(State,Source) andalso delivery_mark(Pool,S,Ticket,Owner,Lease)";
    let (path, pause) = served.trial.paused_host(line);
    let mut pass = served.trial.command("dispatch", &served.app);
    let pass = pass.env("PATH", path).spawn().unwrap();
    pause.wait();
    assert_eq!(served.put("p1", 2, payment("Draft", "good-1")).0, 200);
    pause.open();
    assert_eq!(
        counts(&served.trial.report(pass)),
        BTreeMap::from([("claims", 1), ("cancelled", 1)])
    );
    assert_eq!(served.get("p1")["value"]["stage"], "Draft");
    let seen = served.trial.seen();
    assert_eq!(seen["POST /v1/charges"], Value::Null, "{seen}");
}

/// The provider sees the ticket of a call, and the id of a conclusion follows
/// from it. Somebody who knows both can write that id first. It does not count
/// as the queue's word, and it cannot make a delivery look finished.
#[test]
fn nobody_can_sign_as_the_queue() {
    let mut served = Served::new();
    let blind = served.trial.copy("checkout", "blind", without_lookup);
    served.decide("p1", "lost-1");
    let report = served.trial.dispatch(&blind);
    assert_eq!(review(&report), [("p1", "unknown")]);
    let ticket = report["review"][0]["ticket"].as_str().unwrap();
    let ticket: Vec<_> = (0..32)
        .map(|i| u8::from_str_radix(&ticket[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let mut hash = Sha256::new();
    hash.update(b"aiv/delivery/1\0lookup\0");
    hash.update(&ticket);
    let id: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let body = json!({"id": id, "version": 0, "value": payment("Draft", "good-2")});
    let (code, _) = served.call(&served.owner, "PUT", "/payments/p2", &body.to_string());
    assert_eq!(code, 200);
    // The lookup finds the charge, but its conclusion cannot be stored. The
    // delivery stays unknown and visible, and a person gets it in the end.
    assert_eq!(counts(&served.pass()), BTreeMap::from([("unknown", 1)]));
    served
        .trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    assert_eq!(counts(&served.pass()), BTreeMap::from([("escalated", 1)]));
    assert_eq!(served.trial.seen()["attempts lost-1"], 1);
}

/// What `aivk check` accepts, the operator's commands accept too, while the
/// service is running and after the storage key has changed.
#[test]
fn every_operator_command_accepts_a_served_queue() {
    let mut served = Served::new();
    served.decide("p1", "good-1");
    served.decide("p2", "good-2");
    let operate = |served: &Served, action: &str, args: &[&str]| -> Value {
        let out = served.trial.quiet(
            served
                .trial
                .command(action, &served.app)
                .args(args)
                .env(
                    "AIV_IDENTITY_FILE",
                    served.trial.dir.path().join("directory"),
                )
                .output()
                .unwrap(),
        );
        assert!(out.status.success(), "{action} {args:?} {out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert_eq!(operate(&served, "dispatch", &["--status"])["backlog"], 2);
    let staged = operate(&served, "dispatch", &["--stage-only"]);
    assert_eq!(staged["pending"], 2, "{staged}");
    let ticket = staged["tickets"][0].as_str().unwrap().to_owned();
    assert_eq!(
        operate(&served, "dispatch", &["--cancel", &ticket])["cancelled"],
        true
    );
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("sent", 1), ("cancelled", 1)])
    );
    let audit = operate(&served, "audit", &["--deep", "--json"]);
    assert_eq!(audit["history_rows"], 5, "{audit}");
    operate(&served, "audit", &["--active", "--json"]);
    let evidence = served.trial.dir.path().join("evidence.json");
    let args = ["--profile", "soc2", "--out", evidence.to_str().unwrap()];
    let out = served
        .trial
        .command("evidence", &served.app)
        .args(args)
        .env(
            "AIV_IDENTITY_FILE",
            served.trial.dir.path().join("directory"),
        )
        .output()
        .unwrap();
    assert!(served.trial.quiet(out).status.success());
    // A new storage key keeps the tickets, so nothing is sent again.
    let config = fs::read_to_string(served.app.join("aiv.toml")).unwrap();
    let previous = served.trial.dir.path().join("previous.toml");
    fs::write(&previous, config.replace("AIV_PAYMENTS_KEY", "AIV_OLD_KEY")).unwrap();
    fs::write(
        served.app.join("aiv.toml"),
        config.replacen("key_id = \"v1\"", "key_id = \"v2\"", 1),
    )
    .unwrap();
    let old = std::mem::replace(&mut served.trial.key, random());
    let moved = served.trial.quiet(
        served
            .trial
            .command("migrate", &served.app)
            .arg("--from")
            .arg(&previous)
            .env("AIV_OLD_KEY", old)
            .env("AIV_ADMIN_DATABASE_URL", &served.trial.owner_url)
            .env_remove("AIV_DATABASE_URL")
            .output()
            .unwrap(),
    );
    assert!(moved.status.success(), "{moved:?}");
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("sent", 1), ("cancelled", 1)])
    );
    let seen = served.trial.seen();
    let attempts =
        ["good-1", "good-2"].map(|o| seen[format!("attempts {o}")].as_u64().unwrap_or(0));
    assert_eq!(attempts.iter().sum::<u64>(), 1, "{seen}");
}

/// One browser session. curl keeps the cookies, as a browser would.
struct Browser<'a>(&'a Served);

impl Browser<'_> {
    fn curl(&self, args: &[&str]) -> (u16, String) {
        let dir = self.0.trial.dir.path();
        let origin = format!("https://{}", self.0.address);
        let out = Command::new("curl")
            .current_dir(dir)
            .args([
                "--silent",
                "--cacert",
                "cert.pem",
                "--cookie",
                "jar",
                "--cookie-jar",
                "jar",
            ])
            .args(["--resolve", &format!("{}:127.0.0.1", self.0.address)])
            .args(["--header", &format!("Origin: {origin}")])
            .args(["--write-out", "\n%{http_code}"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(!text.contains(TOKEN), "The page shows the credential");
        let (page, code) = text.rsplit_once('\n').unwrap();
        (code.parse().unwrap(), page.to_owned())
    }

    #[track_caller]
    fn page(&self) -> String {
        let (code, page) = self.curl(&[&format!("https://{}/payments/p1/ui", self.0.address)]);
        assert_eq!(code, 200, "{page}");
        page
    }

    /// Submit the first form of the page with these fields.
    fn submit(&self, path: &str, page: &str, fields: &str) -> u16 {
        let value = |name: &str| {
            let input = page
                .split("<input")
                .find(|i| i.contains(&format!("name=\"{name}\"")));
            input
                .and_then(|i| i.split_once("value=\""))
                .map(|(_, rest)| rest.split_once('"').unwrap().0.to_owned())
        };
        let mut body = format!("csrf={}&{fields}", value("csrf").unwrap());
        if let Some(version) = value("version") {
            body += &format!("&version={version}");
        }
        let url = format!("https://{}/payments/p1/ui{path}", self.0.address);
        self.curl(&["--data", &body, &url]).0
    }
}

/// The decision is a button on a page. The page shows the answer, and it
/// refuses a second press while the first decision waits.
#[test]
fn a_button_on_a_page_decides_and_the_page_shows_the_answer() {
    let mut served = Served::start(
        "checkout",
        "/payments",
        |text| {
            text.replacen(
                "base = \"/payments\"\n",
                "base = \"/payments\"\n\n[web.ui]\nrow = \"screen.row\"\nview = \"screen.view\"\nupdate = \"screen.update\"\n",
                1,
            )
            .replacen(
                "[modules.payment]",
                "[modules.screen]\nimports = [\"domain\", \"aiv/ui\"]\nexports = [\"row\", \"view\", \"update\"]\n\n[modules.payment]",
                1,
            )
            .replacen(
                "pub type Payment {",
                "pub type Summary { Summary(order: String, stage: Stage) }\npub type Edit { Edit(order: String) }\npub type Payment {",
                1,
            )
        },
        Some(include_str!("screen.aivl")),
    );
    let browser = Browser(&served);
    let create = json!({"id":"seed","version":0,"value":payment("Draft", "good-1")});
    let (code, _) = browser.curl(&[
        "--request",
        "PUT",
        "--header",
        &format!("Authorization: Bearer {}", served.owner),
        "--json",
        &create.to_string(),
        &format!("https://{}/payments/p1", served.address),
    ]);
    assert_eq!(code, 200);
    let login = browser.page();
    assert_eq!(
        browser.submit("/login", &login, &format!("token={}", served.owner)),
        303
    );
    let page = browser.page();
    assert!(page.contains("Draft"), "{page}");
    assert_eq!(browser.submit("", &page, "order=good-1"), 303);
    let waiting = browser.page();
    assert!(waiting.contains("Waiting"), "{waiting}");
    assert_eq!(browser.submit("", &waiting, "order=good-1"), 403);
    assert_eq!(
        counts(&served.trial.dispatch(&served.app)),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    let answered = browser.page();
    assert!(answered.contains("Confirmed"), "{answered}");
    // The same button asks for a second charge. The rule refuses it.
    assert_eq!(browser.submit("", &answered, "order=good-1"), 403);
    assert_eq!(served.trial.seen()["attempts good-1"], 1);
}

/// A second call has a tag of its own. It is the queue's until the operator
/// gives it to people, and nobody jumps from one waiting call to another.
#[test]
fn a_second_call_is_open_to_people_only_when_the_operator_says_so() {
    let retry = |people: &'static str| {
        move |text: String| {
            text.replacen("Confirmed Failed }", "Confirmed Failed Retrying }", 1)
                .replacen(
                    "domain.Failed -> False",
                    "domain.Failed -> next.stage == domain.Retrying\n  domain.Retrying -> True",
                    1,
                )
                .replacen("people = [\"Draft\"]", people, 1)
                .replacen(
                    "deadline_seconds = 86400\n",
                    "deadline_seconds = 86400\n\n[dispatch.also.Retrying]\nsend = { call = \"gateway.charge\", key = \"key\", request = \"adapter.charge\", settle = \"adapter.charged\" }\n",
                    1,
                )
        }
    };
    for (people, code) in [
        ("people = [\"Draft\"]", 403),
        ("people = [\"Draft\", \"Retrying\"]", 200),
    ] {
        let mut served = Served::with(retry(people));
        served.decide("p1", "declined-1");
        assert_eq!(
            counts(&served.pass()),
            BTreeMap::from([("claims", 1), ("refused", 1)])
        );
        let failed = served.get("p1")["value"].clone();
        assert_eq!(failed["stage"], "Failed");
        let mut again = failed.clone();
        again["stage"] = json!("Retrying");
        assert_eq!(served.put("p1", 3, again.clone()).0, code, "{people}");
        if code != 200 {
            continue;
        }
        again["stage"] = json!("Pending");
        assert_eq!(served.put("p1", 4, again).0, 403);
        assert_eq!(
            counts(&served.pass()),
            BTreeMap::from([("claims", 1), ("refused", 2)])
        );
        assert_eq!(served.trial.seen()["attempts declined-1"], 2);
    }
}
