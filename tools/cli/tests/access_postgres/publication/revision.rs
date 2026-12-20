//! Keep both versions of the review service live over a single ledger.
//! Aiv supplies the grants, wire examples, private outcomes and expected appends.
use super::*;
use std::collections::BTreeMap;

fn scenario() -> Value {
    let mut child = aivlang::beam_command(KIT, &[])
        .args(["run", "tests/access_postgres/publication/revision"])
        .env_remove("AIV_TEST_DATABASE_URL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"content": PRIVATE})
    )
    .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    serde_json::from_slice(&result.stdout).unwrap()
}

struct Review {
    f: Fixture,
    credentials: BTreeMap<&'static str, String>,
    receipts: BTreeMap<String, Value>,
    entities: BTreeMap<String, Value>,
    frames: Vec<Value>,
}

impl Review {
    fn new() -> Self {
        let f = Fixture::new();
        let credentials = BTreeMap::from([
            ("author", f.owner.clone()),
            ("eva", f.editor.clone()),
            ("renewed", secret()),
            ("sol", secret()),
        ]);
        Self {
            f,
            credentials,
            receipts: BTreeMap::new(),
            entities: BTreeMap::new(),
            frames: vec![],
        }
    }

    fn stage(&self, name: &str, policy: &Value, grants: &Value) {
        let mut tokens = json!({});
        for (alias, subject) in grants["tokens"].as_object().unwrap() {
            tokens[digest(&self.credentials[alias.as_str()])] = subject.clone();
        }
        self.f.replace_directory(&json!({
            "namespace": self.f.ns, "policy": policy["access"]["policy"],
            "tokens": tokens, "records": grants["records"]
        }));
        let dir = self.f.root.path();
        fs::rename(dir.join("directory"), dir.join(name)).unwrap();
    }

    fn activate(&mut self, project: &Path, name: &str, previous: u64) {
        let result = output(
            self.f
                .grants(project, previous)
                .env("AIV_IDENTITY_FILE", self.f.root.path().join(name)),
            true,
        );
        assert_eq!(
            result,
            json!({"ok":true,"namespace":self.f.ns,"epoch":previous+1,"enabled":true})
        );
        self.history(&Value::Null);
    }

    fn audit(&self, project: &Path, name: &str, epoch: u64) {
        let report = output(
            self.f
                .cli(project, "audit")
                .args(["--deep", "--active", "--json"])
                .env("AIV_IDENTITY_FILE", self.f.root.path().join(name)),
            true,
        );
        assert_eq!(report["ok"], true);
        assert_eq!(report["active_directory_match"], true);
        assert_eq!(report["grants"], json!({"epoch":epoch, "enabled":true}));
        assert_eq!(report["history_rows"], self.frames.len());
    }

    // Learn the opaque entity key from each isolated draft insert. Never print
    // stored frames. Include xmin to detect a rewrite with identical contents.
    fn history(&mut self, step: &Value) {
        let sql = format!(
            "SELECT jsonb_build_array(l,l.xmin) FROM aiv_tx_{}.ledger l ORDER BY entity_key,revision",
            self.f.ns
        );
        let rows: Vec<Value> = self
            .f
            .admin
            .query(&sql, &[])
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();
        if step["append"].is_null() {
            assert!(
                rows == self.frames,
                "unexpected change to publication history"
            );
            return;
        }
        assert_eq!(rows.len(), self.frames.len() + 1);
        assert!(
            self.frames.iter().all(|old| rows.contains(old)),
            "earlier frame changed"
        );
        let row = &rows.iter().find(|r| !self.frames.contains(r)).unwrap()[0];
        let key = step["request"]["key"].as_str().unwrap();
        let entity = &row["entity_key"];
        if let Some(known) = self.entities.get(key) {
            assert!(
                entity == known,
                "publication appended to a different chapter"
            );
        } else {
            assert!(entity.is_string() && !self.entities.values().any(|e| e == entity));
            self.entities.insert(key.into(), entity.clone());
        }
        let visible: Value = serde_json::from_str(row["visible"].as_str().unwrap()).unwrap();
        assert_eq!(row["revision"], step["append"]["revision"]);
        assert!(
            visible == step["append"]["visible"],
            "unexpected ledger projection"
        );
        self.frames = rows;
    }

    fn token(&self, step: &Value) -> &str {
        &self.credentials[step["caller"].as_str().unwrap()]
    }

    fn observe(&mut self, step: &Value, reply: Value) {
        if let Some(id) = step["body"]["id"].as_str() {
            if step["append"].is_null() {
                assert!(
                    self.receipts.get(id) == Some(&reply),
                    "missing or changed receipt"
                );
            } else {
                assert!(self.receipts.insert(id.into(), reply).is_none());
            }
        }
        self.history(step);
    }

    fn send(&mut self, host: &mut Listener, step: &Value) {
        let reply = host.send(self.token(step), &step["request"], step);
        self.observe(step, reply);
    }

    fn batch(&mut self, host: &mut Listener, steps: &Value) {
        for step in steps.as_array().unwrap() {
            self.send(host, step);
        }
    }

    fn lose_reply(&mut self, host: &mut Listener, step: &Value) {
        let reply = loss::after_commit(&host.host.address, self.token(step), &step["request"]);
        assert_eq!(host.expect(step), 200);
        assert!(reply == step["body"], "unexpected discarded receipt");
        self.observe(step, reply);
    }

    fn reject_original(&self, project: &Path) {
        let original = self.f.root.path().join("original");
        let stale = self
            .f
            .grants(project, 1)
            .env("AIV_IDENTITY_FILE", &original)
            .output()
            .unwrap();
        assert!(!stale.status.success() && stale.stdout.is_empty());
        assert!(String::from_utf8_lossy(&stale.stderr).contains("P421"));
        let audit = self
            .f
            .cli(project, "audit")
            .args(["--deep", "--active", "--json"])
            .env("AIV_IDENTITY_FILE", original)
            .output()
            .unwrap();
        assert!(!audit.status.success() && audit.stdout.is_empty());
        let error: Value = serde_json::from_slice(&audit.stderr).unwrap();
        assert_eq!(error["code"], "P422");
    }
}

#[test]
fn live_quorum_round_trip_recovers_a_lost_receipt_only_for_the_authorized_editor() {
    let plan = scenario();
    let mut review = Review::new();
    let (low, two) = review.f.generate(2);
    let (high, three) = review.f.generate(3);
    assert_eq!(two["access"]["minimum"], 2);
    assert_eq!(three["access"]["minimum"], 3);
    assert_ne!(two["access"]["policy"], three["access"]["policy"]);
    assert_eq!(two["history"], three["history"]);
    output(&mut review.f.cli(&low, "deploy"), true);

    review.stage("two", &two, &plan["initial"]);
    review.stage("three", &three, &plan["initial"]);
    review.activate(&low, "two", 0);
    let mut old = Listener::start(&review.f, &low, "two");
    let mut new = Listener::start(&review.f, &high, "three");
    assert_ne!(old.host.child.id(), new.host.child.id());
    assert_ne!(old.host.address, new.host.address);
    review.batch(&mut old, &plan["open"]["drafts"]);
    review.send(&mut new, &plan["open"]["inactive"]);
    review.send(&mut old, &plan["open"]["early"]);
    review.audit(&low, "two", 1);

    // Keep the grants fixed across the policy change. Only the observer
    // receives the second chapter's publication receipt.
    review.activate(&high, "three", 1);
    review.send(&mut old, &plan["raise"]["inactive"]);
    review.batch(&mut new, &plan["raise"]["check"]);
    review.lose_reply(&mut new, &plan["raise"]["lost"]);
    review.audit(&high, "three", 2);

    review.stage("three", &three, &plan["replaced"]);
    review.activate(&high, "three", 2);
    review.batch(&mut new, &plan["replace"]["former"]);
    review.batch(&mut new, &plan["replace"]["next"]);
    review.audit(&high, "three", 3);

    review.stage("three", &three, &plan["current"]);
    review.activate(&high, "three", 3);
    review.batch(&mut new, &plan["restore"]["retry"]);
    review.batch(&mut new, &plan["restore"]["check"]);
    review.audit(&high, "three", 4);

    // Return to the first policy with current permissions and credentials.
    let dir = review.f.root.path();
    fs::copy(dir.join("two"), dir.join("original")).unwrap();
    review.stage("two", &two, &plan["current"]);
    review.activate(&low, "two", 4);
    review.reject_original(&low);
    review.send(&mut new, &plan["lower"]["inactive"]);
    review.batch(&mut old, &plan["lower"]["retry"]);
    review.batch(&mut old, &plan["lower"]["late"]);
    review.batch(&mut old, &plan["lower"]["reads"]);
    review.audit(&low, "two", 5);

    assert!(old.host.child.try_wait().unwrap().is_none());
    assert!(new.host.child.try_wait().unwrap().is_none());
    old.stop();
    new.stop();
}
