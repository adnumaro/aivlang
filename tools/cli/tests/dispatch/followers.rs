//! Exercise an authenticated publication and the receiver through separate logins.
//! The Edition 4 worker judges the observed audience and delivery counts.
use super::*;
use sha2::{Digest, Sha256};
use std::os::unix::fs::OpenOptionsExt;

#[path = "followers/concurrent.rs"]
mod concurrent;

pub(super) struct Followers {
    pub(super) f: Fixture,
    seed: String,
    owner: String,
    editor: String,
}

impl Drop for Followers {
    fn drop(&mut self) {
        if let Ok(mut db) = Client::connect(&self.f.owner_url, NoTls) {
            let done = db.batch_execute(&format!(
                "DROP SCHEMA IF EXISTS aiv_followers_{} CASCADE",
                self.f.ns
            ));
            if !thread::panicking() {
                done.unwrap();
            }
        }
    }
}

fn digest(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Followers {
    pub(super) fn token(&self, label: &str) -> String {
        digest(&format!("{}:{label}", self.seed))
    }

    pub(super) fn identity(&self, label: &str) -> String {
        digest(&self.token(label))
    }

    pub(super) fn new() -> Self {
        Self::draft(["bob", "cam"])
    }

    fn draft(approvals: [&str; 2]) -> Self {
        let fx = Self {
            f: Fixture::configure(
                "[access]\npublish='status'\nminimum=2\nread={status='member Exp'}\n",
            ),
            seed: random(),
            owner: random(),
            editor: random(),
        };
        fx.grant("0", "alice", approvals);
        assert_eq!(fx.run("install")["installed"], true);
        let draft = json!({"id":"r1","key":"k","version":0,"value":{"status":"Draft","text":MARK}});
        assert_eq!(fx.write(&fx.owner, draft)["commit"], true);
        fx
    }

    fn grant(&self, expected: &str, owner: &str, approvals: [&str; 2]) {
        let f = &self.f;
        let mut inspect = f.cmd("inspect");
        inspect.arg("--json");
        let details: Value = serde_json::from_slice(&f.ok(inspect).stdout).unwrap();
        let file = f.project.path().join("actors.json");
        let pending = f.project.path().join("pending.json");
        let writer = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&pending)
            .unwrap();
        serde_json::to_writer(
            writer,
            &json!({
                "namespace":f.ns, "policy":details["access"]["policy"],
                "tokens":{(digest(&self.owner)):"alice", (digest(&self.editor)):"bob"},
                "records":{"k":{"owner":owner,"members":[],"editors":["bob","cam"],
                                "revision":1,"approvals":approvals}}
            }),
        )
        .unwrap();
        fs::rename(pending, &file).unwrap();
        let mut grants = f.cmd("grants");
        grants
            .args(["--expect", expected])
            .env("AIV_IDENTITY_FILE", file)
            .env_remove("AIV_DISPATCH_KEY");
        f.ok(grants);
    }

    fn write(&self, actor: &str, request: Value) -> Value {
        let mut c = self.f.cmd("run");
        c.env(
            "AIV_IDENTITY_FILE",
            self.f.project.path().join("actors.json"),
        )
        .env_remove("AIV_DISPATCH_KEY")
        .env_remove("AIV_DISPATCH_DATABASE_URL");
        self.input(c, &format!("{actor} {request}"), &[actor], true)
    }

    pub(super) fn publish(&self) -> Value {
        self.write(
            &self.editor,
            json!({"id":"r2","key":"k","version":1,"publish":true}),
        )
    }

    pub(super) fn command(&self, action: &str) -> Command {
        let f = &self.f;
        let mut c = f.cmd("dispatch");
        c.args(["--followers", action])
            .env("AIV_FOLLOWERS_KEY", &f.dispatch_key)
            .env_remove("AIV_DISPATCH_KEY")
            .env_remove("AIV_DISPATCH_DATABASE_URL")
            .env_remove("AIV_FOLLOWERS_DATABASE_URL");
        if matches!(action, "install" | "follow" | "unfollow") {
            c.env_remove("AIV_DATABASE_URL")
                .env("AIV_ADMIN_DATABASE_URL", &f.owner_url);
            if action == "install" {
                c.args(["--receiver", &f.sender]);
            }
        } else {
            c.env("AIV_FOLLOWERS_DATABASE_URL", &f.sender_url);
        }
        c
    }

    #[track_caller]
    pub(super) fn run(&self, action: &str) -> Value {
        let out = self.f.ok(self.command(action));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["ok"], true);
        if matches!(action, "status" | "deliver") {
            // Only aggregate counts can leave the receiver.
            assert_eq!(report.as_object().unwrap().len(), 6);
            for name in ["matched", "pending", "sent", "withdrawn", "inserted"] {
                assert!(report[name].is_u64());
            }
        }
        report
    }

    #[track_caller]
    fn input(&self, mut cmd: Command, line: &str, secrets: &[&str], success: bool) -> Value {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{line}").unwrap();
        let out = child.wait_with_output().unwrap();
        for stream in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(stream);
            assert!(
                secrets.iter().all(|s| !text.contains(*s)),
                "Identity leaked"
            );
        }
        let out = self.f.checked_output(out, success, false);
        if success {
            serde_json::from_slice(&out.stdout).unwrap()
        } else {
            Value::Null
        }
    }

    #[track_caller]
    pub(super) fn request(&self, action: &str, label: &str) -> Value {
        self.at(action, label, "k")
    }

    fn at(&self, action: &str, label: &str, chapter: &str) -> Value {
        let token = self.token(label);
        let id = self.identity(label);
        let request = if action == "receipt" {
            json!({"chapter":chapter,"token":token})
        } else {
            json!({"chapter":chapter,"recipient":id})
        };
        let report = self.input(
            self.command(action),
            &request.to_string(),
            &[&id, &token],
            true,
        );
        assert_eq!(report["ok"], true);
        report
    }
}

// Feed real JSON responses over the worker pipe. No identity or credential enters
// the worker. Wrong types and missing fields use failing defaults.
const AUDIENCE: &str = r#"main r:json.Value =
  let before = r@before
  let after = r@after
  let audience = r@stable(False) && r@rejoined(False) && !(r@departed(True) || r@withdrawn(True) || r@late(True))
  let isolated = !(r@elsewhere(True) || r@unknown(True) || r@early(True) || r@forged(True))
  let denied = r@prior@matched(99) == 0 && r@prior@sent(99) == 0 && r@prior@pending(99) == 0
  let queued = before@matched(99) == 1 && before@pending(99) == 2 && before@withdrawn(99) == 1 && before@sent(99) == 0
  let complete = after@matched(99) == 1 && after@pending(99) == 0 && after@withdrawn(99) == 1 && after@sent(99) == 2
  let once = r@first(99) + r@second(99) == 2 && r@rows(99) == 2 && after@inserted(99) == 0
  #{ok:audience && isolated && denied && queued && complete && once}
"#;

pub(super) fn check_observations(fx: &Followers, oracle: &str, observations: Value) {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), oracle).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        "edition=4\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n",
    )
    .unwrap();
    let mut c = Command::new(KIT);
    c.arg("run")
        .arg(dir.path())
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_TEST_DATABASE_URL");
    let verdict = fx.input(c, &observations.to_string(), &[], true);
    assert_eq!(verdict, json!({"ok":true}), "{observations}");
}

#[test]
fn authenticated_publication_recovers_the_committed_audience_after_receiver_outage() {
    let fx = Followers::draft(["bob", "bob"]);
    let f = &fx.f;
    let schema = format!("aiv_followers_{}", f.ns);
    let rows = || f.count(&format!("SELECT count(*) FROM {schema}.inbox"));
    let forbidden = |url: &str, query: String| {
        let mut db = Client::connect(url, NoTls).unwrap();
        let err = db.batch_execute(&query).unwrap_err();
        assert_eq!(err.code().unwrap().code(), "42501");
    };
    forbidden(&f.service_url, format!("SELECT * FROM {schema}.inbox"));
    forbidden(
        &f.sender_url,
        format!("SELECT * FROM aiv_tx_{}.ledger", f.ns),
    );
    forbidden(
        &f.sender_url,
        format!("DELETE FROM {schema}.subscriptions WHERE false"),
    );
    forbidden(
        &f.sender_url,
        format!("DELETE FROM {schema}.inbox WHERE false"),
    );

    for label in ["stable", "departed", "withdrawn", "rejoined"] {
        assert_eq!(fx.request("follow", label)["changed"], true);
    }
    assert_eq!(fx.request("follow", "stable")["changed"], false);
    fx.request("unfollow", "departed");
    fx.request("unfollow", "rejoined");
    fx.request("follow", "rejoined");
    assert_eq!(fx.publish()["error"], "denied");
    let prior = fx.run("deliver");
    fx.grant("1", "alice", ["bob", "cam"]);

    let receiver = |mode: &str| {
        f.owner()
            .batch_execute(&format!("ALTER ROLE {} {mode}", f.sender))
            .unwrap()
    };
    receiver("NOLOGIN");
    let saved = fx.publish();
    assert_eq!(saved["commit"], true);
    assert_eq!(fx.publish(), saved);
    f.exec(fx.command("deliver"), false);
    assert_eq!(rows(), 0);
    receiver("LOGIN");

    let mut impersonate = fx.command("deliver");
    impersonate.env("AIV_FOLLOWERS_DATABASE_URL", &f.service_url);
    f.exec(impersonate, false);
    f.owner()
        .batch_execute(&format!("GRANT UPDATE ON {schema}.inbox TO {}", f.sender))
        .unwrap();
    f.exec(fx.command("deliver"), false);
    f.owner()
        .batch_execute(&format!(
            "REVOKE UPDATE ON {schema}.inbox FROM {}",
            f.sender
        ))
        .unwrap();
    assert_eq!(rows(), 0);

    assert_eq!(fx.request("follow", "stable")["changed"], false);
    fx.request("follow", "late");
    fx.request("unfollow", "withdrawn");
    fx.request("follow", "withdrawn");
    let wrong = random();
    let mut delivery = fx.command("deliver");
    delivery.env("AIV_FOLLOWERS_KEY", &wrong);
    let error = f.exec(delivery, false);
    assert!(!String::from_utf8_lossy(&error.stderr).contains(&wrong));
    let before = fx.run("status");
    let early = fx.request("receipt", "stable");
    assert_eq!(rows(), 0);

    let (a, b) = thread::scope(|s| {
        let other = s.spawn(|| fx.run("deliver"));
        (fx.run("deliver"), other.join().unwrap())
    });
    let after = fx.run("deliver");
    let identity = fx.identity("stable");
    let invalid = json!({"recipient":identity,"chapter":"k"});
    fx.input(
        fx.command("receipt"),
        &invalid.to_string(),
        &[&identity],
        false,
    );
    let forged = fx.input(
        fx.command("receipt"),
        &json!({"token":identity,"chapter":"k"}).to_string(),
        &[&identity],
        true,
    );

    let mut observed = json!({
        "prior":prior, "before":before, "after":after, "rows":rows(),
        "first":a["inserted"], "second":b["inserted"], "early":early["delivered"],
        "elsewhere":fx.at("receipt","stable","other")["delivered"], "forged":forged["delivered"]
    });
    for label in [
        "stable",
        "rejoined",
        "departed",
        "late",
        "withdrawn",
        "unknown",
    ] {
        let receipt = fx.request("receipt", label);
        let delivered = receipt["delivered"].as_bool().unwrap();
        observed[label] = json!(delivered);
        if delivered {
            assert_eq!(receipt["revision"], 2);
            assert_eq!(receipt["reviewed"], 1);
            assert_eq!(receipt["status"], "Published");
            let publication = receipt["publication"].as_str().unwrap();
            assert_eq!(publication.len(), 64);
            assert!(publication.bytes().all(|b| b.is_ascii_hexdigit()));
            let sql = format!(
                "SELECT count(*) FROM {schema}.inbox WHERE revision=2 AND encode(publication,'hex')=$1"
            );
            let exact: i64 = f.owner().query_one(&sql, &[&publication]).unwrap().get(0);
            assert_eq!(exact, rows());
        } else {
            assert_eq!(receipt, json!({"ok":true,"delivered":false}));
        }
    }
    check_observations(&fx, AUDIENCE, observed);

    let delivered = rows();
    f.owner()
        .batch_execute(&format!("UPDATE aiv_tx_{}.ledger SET visible='{{}}'", f.ns))
        .unwrap();
    f.exec(fx.command("deliver"), false);
    assert_eq!(rows(), delivered);
}

// Only follow the wait chain rooted in this fixture's transaction. Other
// namespaces can have waiters in the same advisory class.
pub(super) fn blocked(tx: &mut postgres::Transaction<'_>, filter: &str) -> i32 {
    let sql = format!("SELECT pid FROM pg_locks WHERE NOT granted AND {filter}");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(waiter) = tx.query_opt(&sql, &[]).unwrap() {
            return waiter.get(0);
        }
        assert!(Instant::now() < deadline, "Missing waiter for {filter}");
        thread::sleep(Duration::from_millis(10));
    }
}

const BARRIER: &str = r#"main r:json.Value =
  let aborted = r@aborted
  let published = r@published
  let empty = aborted@matched(99) == 0 && aborted@pending(99) == 0 && aborted@sent(99) == 0 && !(r@phantom(True))
  let delivered = published@matched(99) == 1 && published@sent(99) == 1 && published@inserted(99) == 1
  let eligible = r@existing(False) && !(r@concurrent(True)) && published@pending(99) == 0 && published@withdrawn(99) == 0
  #{ok:empty && delivered && eligible}
"#;

#[test]
fn rollback_leaves_no_obligation_and_a_follow_waiting_on_the_writer_is_late() {
    let fx = Followers::new();
    fx.request("follow", "existing");
    let ledger = format!("aiv_tx_{}.ledger", fx.f.ns);
    let publish = |interrupt: bool| {
        let mut db = fx.f.owner();
        thread::scope(|scope| {
            let mut tx = db.transaction().unwrap();
            tx.batch_execute(&format!("LOCK TABLE {ledger} IN SHARE MODE"))
                .unwrap();
            let attempt = scope.spawn(|| fx.publish());
            let writer = blocked(
                &mut tx,
                &format!(
                    "relation='{ledger}'::regclass AND mode='RowExclusiveLock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
                ),
            );
            if interrupt {
                let stopped: bool = tx
                    .query_one(
                        "SELECT pg_terminate_backend(pid,5000) FROM pg_stat_activity
                         WHERE pid=$1 AND usename=$2 AND datname=current_database()
                         AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
                        &[&writer, &fx.f.service],
                    )
                    .unwrap()
                    .get(0);
                assert!(stopped);
                tx.commit().unwrap();
            } else {
                let follow = scope.spawn(|| fx.request("follow", "concurrent"));
                blocked(
                    &mut tx,
                    &format!(
                        "locktype='advisory' AND classid=1095325202 AND {writer}=ANY(pg_blocking_pids(pid))"
                    ),
                );
                tx.commit().unwrap();
                assert_eq!(follow.join().unwrap()["changed"], true);
            }
            attempt.join().unwrap()
        })
    };

    assert_eq!(publish(true)["error"], "denied");
    assert_eq!(
        fx.f.count(&format!("SELECT count(*) FROM {ledger} WHERE revision=2")),
        0
    );
    let aborted = fx.run("deliver");
    let phantom = fx.request("receipt", "existing");
    assert_eq!(publish(false)["commit"], true);

    // Today's stricter quorum must not invalidate an authenticated publication.
    let manifest = fx.f.project.path().join("aiv.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, original.replace("minimum=2", "minimum=3")).unwrap();
    fx.grant("1", "alice", ["bob", "cam"]);
    let published = fx.run("deliver");
    check_observations(
        &fx,
        BARRIER,
        json!({
            "aborted":aborted, "phantom":phantom["delivered"], "published":published,
            "existing":fx.request("receipt", "existing")["delivered"],
            "concurrent":fx.request("receipt", "concurrent")["delivered"]
        }),
    );
}

#[test]
fn a_plain_replacement_by_a_new_owner_is_not_a_publication_after_policy_restore() {
    let fx = Followers::new();
    fx.request("follow", "existing");
    let manifest = fx.f.project.path().join("aiv.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        original.replace("publish='status'\nminimum=2\n", ""),
    )
    .unwrap();
    fx.grant("1", "bob", ["bob", "cam"]);
    // Same actor, id, revision and value as the authorized publication path.
    // This owner replacement lacks the protected writer's sealed intent.
    let replacement =
        json!({"id":"r2","key":"k","version":1,"value":{"status":"Published","text":MARK}});
    let mut forged = replacement.clone();
    forged["publication"] = json!("status");
    assert_ne!(fx.write(&fx.editor, forged)["commit"], true);
    assert_eq!(fx.write(&fx.editor, replacement)["commit"], true);
    fs::write(&manifest, original).unwrap();
    fx.grant("2", "alice", ["bob", "cam"]);
    assert_eq!(fx.publish()["error"], "denied");
    fx.f.exec(fx.command("deliver"), false);
    assert_eq!(
        fx.f.count(&format!(
            "SELECT count(*) FROM aiv_followers_{}.inbox",
            fx.f.ns
        )),
        0
    );
    // Starting fresh cannot launder the very same ambiguous history.
    fx.f.owner()
        .batch_execute(&format!("DROP SCHEMA aiv_followers_{} CASCADE", fx.f.ns))
        .unwrap();
    fx.f.exec(fx.command("install"), false);
    assert_eq!(
        fx.f.count(&format!(
            "SELECT count(*) FROM pg_namespace WHERE nspname='aiv_followers_{}'",
            fx.f.ns
        )),
        0
    );
}

#[test]
fn publication_and_notification_keep_their_identity_across_ledger_rotation() {
    let mut fx = Followers::new();
    fx.request("follow", "reader");
    let saved = fx.publish();
    assert_eq!(saved["commit"], true);
    assert_eq!(fx.run("deliver")["inserted"], 1);
    let notice = fx.request("receipt", "reader");
    rotate(&mut fx.f);
    assert_eq!(fx.publish(), saved);
    assert_eq!(fx.request("receipt", "reader"), notice);
    let report = fx.run("deliver");
    assert_eq!(report["sent"], 1);
    assert_eq!(report["inserted"], 0);
    let manifest = fx.f.project.path().join("aiv.toml");
    let current = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, current.replace("member Exp", "editor Exp")).unwrap();
    let hidden = fx.f.exec(fx.command("deliver"), false);
    assert!(String::from_utf8_lossy(&hidden.stderr).contains("Q501"));
}
