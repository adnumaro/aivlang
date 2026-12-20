//! Exercise a complete cutover with two service logins and independent keys.
//! The deployer never receives a directory or a service credential.
use super::*;

struct Pair {
    old: Fixture,
    new: Fixture,
    aggregate: PathBuf,
    documents: PathBuf,
    policy: Value,
    receipt: Value,
}

impl Pair {
    fn new() -> Self {
        let old = Fixture::new();
        let new = Fixture::new();
        let (aggregate, _) = narrative(&old);
        let host = old.start(&aggregate);
        let create = json!({"id":"start","version":0,"value":seed()});
        for path in [ROOT, "/projects/b"] {
            request(
                &host.address,
                &old.owner,
                "PUT",
                path,
                &create.to_string(),
                200,
            );
        }
        let receipt = change(&host.address, &old.editor, &graph(), 200);
        drop(host);

        let documents = new.root.path().join("documents");
        fs::create_dir_all(documents.join("src")).unwrap();
        for file in ["src/domain.aivl", "src/project.aivl"] {
            fs::copy(
                Path::new("../../examples/documents").join(file),
                documents.join(file),
            )
            .unwrap();
        }
        let config = fs::read_to_string("../../examples/documents/aiv.toml")
            .unwrap()
            .replace("aiv_documents", &new.login)
            .replace("AIV_DOCUMENTS_KEY", "AIV_EDITORIAL_KEY");
        fs::write(documents.join("aiv.toml"), config).unwrap();
        let policy = output(
            Command::new(KIT)
                .arg("inspect")
                .arg(&documents)
                .arg("--json"),
            true,
        );
        Self {
            old,
            new,
            aggregate,
            documents,
            policy,
            receipt,
        }
    }

    fn command(&self, source_epoch: i64, rollback: Option<i64>) -> Command {
        // The two service fixtures both use AIV_EDITORIAL_KEY. Give the
        // old environment reference a separate name for the combined tool.
        let from = self.old.root.path().join("original");
        fs::create_dir_all(from.join("src")).unwrap();
        for file in ["src/domain.aivl", "src/project.aivl"] {
            fs::copy(self.aggregate.join(file), from.join(file)).unwrap();
        }
        let config = fs::read_to_string(self.aggregate.join("aiv.toml"))
            .unwrap()
            .replace("AIV_EDITORIAL_KEY", "AIV_ORIGINAL_KEY");
        fs::write(from.join("aiv.toml"), config).unwrap();
        let mut cmd = Command::new(KIT);
        cmd.arg("repartition")
            .arg(from)
            .arg(&self.documents)
            .args([
                "--postgres",
                &self.old.ns,
                "--into",
                &self.new.ns,
                "--expect",
                &source_epoch.to_string(),
            ])
            .env("AIV_ADMIN_DATABASE_URL", &self.old.admin_url)
            .env("AIV_EDITORIAL_KEY", &self.new.key)
            .env("AIV_ORIGINAL_KEY", &self.old.key)
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_IDENTITY_FILE");
        if let Some(epoch) = rollback {
            cmd.args(["--rollback", "--expect-documents", &epoch.to_string()]);
        }
        cmd
    }

    fn split(&self) -> Value {
        output(&mut self.command(2, None), true)
    }

    fn serve_documents(&self) -> Host {
        activate_narrative(&self.new, self.documents.clone(), self.policy.clone());
        self.new.start(&self.documents)
    }

    fn absent(&mut self) {
        let exists: bool = self
            .new
            .admin
            .query_one(
                "SELECT EXISTS(SELECT FROM pg_namespace WHERE nspname=$1)",
                &[&format!("aiv_tx_{}", self.new.ns)],
            )
            .unwrap()
            .get(0);
        assert!(!exists);
    }
}

fn disable(f: &Fixture, project: &Path) {
    output(
        f.cli(project, "grants")
            .args(["--expect", "1", "--disable"]),
        true,
    );
}

fn assert_fenced(f: &mut Fixture, project: &Path, epoch: u64) {
    let audit = output(f.cli(project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["split_fenced"], true);
    assert_eq!(audit["grants"], json!({"epoch":epoch, "enabled":false}));
    output(&mut f.grants(project, epoch), false);
    output(f.grants(project, epoch).arg("--disable"), false);
    let bypass = format!(
        "UPDATE aiv_tx_{}.contract SET grant_digest=repeat('a',64)",
        f.ns
    );
    let rejection = f.admin.execute(&bypass, &[]).unwrap_err();
    assert_eq!(
        rejection.as_db_error().unwrap().constraint(),
        Some("aiv_split_fence")
    );
}

fn history(f: &mut Fixture) -> [u8; 32] {
    let sql = format!(
        "SELECT request_id,entity_key,revision,frame FROM aiv_tx_{}.ledger ORDER BY request_id",
        f.ns
    );
    let mut sha = Sha256::new();
    for row in f.admin.query(&sql, &[]).unwrap() {
        let frame = row.get::<_, Vec<u8>>(3);
        assert!(
            !frame
                .windows(PRIVATE.len())
                .any(|part| part == PRIVATE.as_bytes())
        );
        sha.update(row.get::<_, Vec<u8>>(0));
        sha.update(row.get::<_, Vec<u8>>(1));
        sha.update(row.get::<_, i64>(2).to_be_bytes());
        sha.update(frame);
    }
    sha.finalize().into()
}

#[test]
fn split_and_rollback_keep_every_receipt_and_fence_both_grants() {
    let mut p = Pair::new();
    let before = history(&mut p.old);
    output(&mut p.command(1, None), false); // active grant
    p.absent();
    disable(&p.old, &p.aggregate);
    output(&mut p.command(1, None), false); // stale epoch
    p.absent();
    let report = p.split();
    assert_eq!(report["projects"], 2);
    assert_eq!(report["document_count"], 7);
    assert_eq!(report["links"], 3);
    assert_eq!(
        report["aggregate"],
        json!({"namespace":p.old.ns,"epoch":3,"enabled":false,"rows":3})
    );
    // A has six documents, four catalogs, three link buckets and metadata.
    // B only has its metadata, private note and one catalog.
    assert_eq!(
        report["documents"],
        json!({"namespace":p.new.ns,"epoch":0,"enabled":false,"rows":17})
    );
    assert_eq!(report["receipts"], "retained_in_aggregate");
    assert_eq!(before, history(&mut p.old));
    let copied = history(&mut p.new);
    assert_fenced(&mut p.old, &p.aggregate, 3);
    p.new.assert_grants(&p.documents, 0, false);
    output(&mut p.old.grants(&p.aggregate, 2), false);
    output(&mut p.command(3, None), false); // already fenced
    let deep = output(
        p.new.cli(&p.documents, "audit").args(["--deep", "--json"]),
        true,
    );
    assert_eq!(deep["history_rows"], 17);

    let host = p.serve_documents();
    let get = |path| request(&host.address, &p.new.member, "GET", path, "", 200);
    assert_eq!(get(ROOT)["value"], json!({"title":"Harbour"}));
    assert_eq!(
        get("/projects/a/flows/main")["value"]["nodes"],
        json!([graph()["changes"][3]["put"], graph()["changes"][5]["put"]])
    );
    assert_eq!(
        get("/projects/a/flows/side")["value"]["nodes"][0]["id"],
        "d"
    );
    assert_eq!(get(CAPTAIN_USES)["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        get("/projects/a/flows/main/references")["items"][0]["id"],
        "dock"
    );
    request(
        &host.address,
        &p.new.member,
        "GET",
        "/projects/a/notes/memo",
        "",
        403,
    );
    let note = request(
        &host.address,
        &p.new.owner,
        "GET",
        "/projects/b/notes/memo",
        "",
        200,
    );
    assert_eq!(note["value"]["notes"][0]["text"], PRIVATE);
    output(&mut p.command(3, Some(1)), false); // active destination
    drop(host);
    disable(&p.new, &p.documents);
    output(&mut p.command(3, Some(1)), false); // stale destination epoch
    let restored = output(&mut p.command(3, Some(2)), true);
    assert_eq!(restored["action"], "rollback");
    p.old.assert_grants(&p.aggregate, 4, false);
    assert_fenced(&mut p.new, &p.documents, 3);
    assert_eq!(before, history(&mut p.old));
    assert_eq!(copied, history(&mut p.new));
    output(&mut p.new.grants(&p.documents, 2), false);
    p.old.activate(&p.aggregate, 4);
    let host = p.old.start(&p.aggregate);
    check_reads(&p.old, &host.address);
    assert_eq!(
        change(&host.address, &p.old.editor, &graph(), 200),
        p.receipt
    );
    assert_eq!(before, history(&mut p.old));
    // The catalog permits the exact restriction, never a lookalike.
    let forged = format!(
        "ALTER TABLE aiv_tx_{}.contract DROP CONSTRAINT aiv_split_fence,
                          ADD CONSTRAINT aiv_split_fence CHECK (grant_epoch >= 0)",
        p.new.ns
    );
    p.new.admin.batch_execute(&forged).unwrap();
    output(p.new.cli(&p.documents, "audit").arg("--json"), false);
}

#[test]
fn rollback_refuses_new_writes_even_when_the_original_content_returns() {
    let mut p = Pair::new();
    disable(&p.old, &p.aggregate);
    p.split();
    let host = p.serve_documents();
    let flow = "/projects/a/flows/main/changes";
    let write = |text, version, id| {
        json!({"id":id,"version":version,"changes":[
            {"collection":"nodes","edit":"a","set":{"text":text}}
        ]})
        .to_string()
    };
    let first = write("Edited", 1, "edit");
    let edit = |body: &str| request(&host.address, &p.new.editor, "POST", flow, body, 200);
    let receipt = edit(&first);
    assert_eq!(receipt["version"], 2);
    assert_eq!(edit(&write("Welcome", 2, "undo"))["version"], 3);
    drop(host);
    disable(&p.new, &p.documents);
    let original = history(&mut p.old);
    let changed = history(&mut p.new);
    output(&mut p.command(3, Some(2)), false);
    assert_eq!(original, history(&mut p.old));
    assert_eq!(changed, history(&mut p.new));
    p.old.assert_grants(&p.aggregate, 3, false);
    p.new.assert_grants(&p.documents, 2, false);
    p.new.activate(&p.documents, 2);
    let current = p.new.start(&p.documents);
    assert_eq!(
        request(&current.address, &p.new.editor, "POST", flow, &first, 200),
        receipt
    );
}

#[test]
fn both_votes_and_superseded_source_frames_are_checked_before_commit() {
    let mut p = Pair::new();
    disable(&p.old, &p.aggregate);
    output(p.command(2, None).env("AIV_ORIGINAL_KEY", secret()), false);
    p.absent();
    for (project, first, replacement) in [
        (
            p.aggregate.clone(),
            "next.title != \"\"",
            "next.flows != []",
        ),
        (
            p.documents.clone(),
            "next.title != \"\"",
            "next.nodes == []",
        ),
    ] {
        let path = project.join("src/project.aivl");
        let text = fs::read_to_string(&path).unwrap();
        let changed = text.replace(first, replacement);
        assert_ne!(text, changed);
        fs::write(&path, changed).unwrap();
        let rejection = p.command(2, None).output().unwrap();
        assert!(!rejection.status.success());
        assert!(rejection.stdout.is_empty());
        p.old
            .assert_redacted(&rejection.stderr, &p.new.key, &p.new.db);
        assert!(String::from_utf8_lossy(&rejection.stderr).contains("P426"));
        fs::write(path, text).unwrap();
        p.absent();
    }
    let table = format!("aiv_tx_{}.ledger", p.old.ns);
    let sql = format!(
        "UPDATE {table} AS l SET frame=set_byte(frame,12,255-get_byte(frame,12))
         WHERE revision=1 AND EXISTS(SELECT FROM {table} AS r
             WHERE r.entity_key=l.entity_key AND r.revision=2)"
    );
    assert_eq!(p.old.admin.execute(&sql, &[]).unwrap(), 1);
    output(&mut p.command(2, None), false);
    p.absent();
    p.old.assert_grants(&p.aggregate, 2, false);
}

// Include both visible and private content. Every flow links to a sheet,
// each scene to the same sheet and flow, and each edge stays in its flow.
fn loaded_project() -> Value {
    let mut value = seed();
    value["notes"] = json!([]);
    for i in 0..32 {
        let id = format!("item-{i}");
        let a = format!("a-{i}");
        let b = format!("b-{i}");
        let mut add = |name: &str, item| value[name].as_array_mut().unwrap().push(item);
        for name in ["sheets", "flows", "scenes"] {
            add(name, json!({"id":id,"name":format!("Harbour {i}")}));
        }
        for node in [&a, &b] {
            add(
                "nodes",
                json!({"id":node,"flow":id,"speaker":id,"text":"Welcome aboard. ".repeat(256)}),
            );
        }
        add(
            "connections",
            json!({"id":id,"flow":id,"source":a,"target":b,"source_port":"next","target_port":"start"}),
        );
        add("layers", json!({"id":id,"scene":id}));
        add(
            "pins",
            json!({"id":id,"scene":id,"layer":id,"sheet":id,"flow":id}),
        );
        add("notes", json!({"id":id,"text":PRIVATE.repeat(128)}));
    }
    value
}

#[test]
#[ignore = "Requires a disposable PostgreSQL 19 cluster and permission to interrupt the migration session"]
fn timed_cutover() {
    let mut p = Pair::new();
    let host = p.old.start(&p.aggregate);
    let aggregate = loaded_project();
    let mut input_bytes = 0;
    for (path, version) in [(ROOT, 2), ("/projects/b", 1)] {
        let body = json!({"id":"load","version":version,"value":aggregate}).to_string();
        input_bytes += body.len();
        request(&host.address, &p.old.owner, "PUT", path, &body, 200);
    }
    drop(host);
    disable(&p.old, &p.aggregate);
    let before = history(&mut p.old);

    // Locate only this pair's backend. A target read authenticates a row
    // just inserted by the transaction, before DDL and data can commit.
    let mut cmd = p.command(2, None);
    let mut monitor = Client::connect(&p.old.admin_url, NoTls).unwrap();
    let needle = format!("FROM aiv_tx_{}.ledger WHERE entity_key=", p.new.ns);
    let start = Instant::now();
    thread::scope(|scope| {
        let pending = scope.spawn(move || cmd.output().unwrap());
        loop {
            let killed = monitor
                .query_opt(
                    "SELECT pg_terminate_backend(pid,5000) FROM pg_stat_activity AS a
                 WHERE datname=current_database() AND usename=current_user
                    AND state IN ('active','idle in transaction') AND strpos(query,$3)>0
                    AND 2=(SELECT count(*) FROM pg_locks WHERE pid=a.pid
                           AND granted AND locktype='advisory' AND classid=1095325200
                           AND objid IN (hashtext($1)::oid,hashtext($2)::oid))",
                    &[&p.old.ns, &p.new.ns, &needle],
                )
                .unwrap();
            if let Some(row) = killed {
                assert!(row.get::<_, bool>(0));
                break;
            }
            assert!(
                !pending.is_finished() && start.elapsed() < Duration::from_secs(60),
                "did not observe the in-flight destination verification"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let stopped = pending.join().unwrap();
        assert!(!stopped.status.success() && stopped.stdout.is_empty());
        p.old
            .assert_redacted(&stopped.stderr, &p.new.key, &p.new.db);
    });
    let interruption_ms = start.elapsed().as_millis();
    p.absent();
    p.old.assert_grants(&p.aggregate, 2, false);
    assert_eq!(before, history(&mut p.old));

    let start = Instant::now();
    let split = p.split();
    let split_ms = start.elapsed().as_millis();
    assert_eq!(split["aggregate"]["rows"], 5);
    assert_eq!(split["document_count"], 256);
    assert_eq!(split["links"], 256);
    assert_eq!(split["documents"]["rows"], 458);
    let copy = history(&mut p.new);
    let start = Instant::now();
    let rollback = output(&mut p.command(3, Some(0)), true);
    let rollback_ms = start.elapsed().as_millis();
    assert_eq!(rollback["documents"]["rows"], split["documents"]["rows"]);
    assert_eq!(copy, history(&mut p.new));
    assert_eq!(before, history(&mut p.old));
    println!(
        "{}",
        json!({
            "scope":"single disposable primary, CLI wall time including compilation",
            "projects":2,"last_request_bytes":input_bytes,"source_rows":5,
            "documents":256,"links":256,"target_rows":458,"interruption_ms":interruption_ms,
            "split_ms":split_ms,"rollback_ms":rollback_ms,"source_unchanged":true
        })
    );
}

#[test]
fn aggregate_links_must_still_resolve_inside_the_new_document() {
    let mut p = Pair::new();
    // In this source application a graph edge may reach a node in a
    // sibling flow. Both endpoint IDs exist in the aggregate's node list.
    let path = p.aggregate.join("src/project.aivl");
    let source = fs::read_to_string(&path).unwrap().replace(
        "in_flow(edge.target, edge.flow, nodes)",
        "in_flow(edge.target, \"side\", nodes) || in_flow(edge.target, edge.flow, nodes)",
    );
    fs::write(&path, source).unwrap();
    let host = p.old.start(&p.aggregate);
    let cross = json!({"id":"cross","version":2,"changes":[edge("second","d","go","entry")]});
    assert_eq!(
        change(&host.address, &p.old.editor, &cross, 200)["version"],
        3
    );
    drop(host);
    disable(&p.old, &p.aggregate);
    let before = history(&mut p.old);
    let rejection = p.command(2, None).output().unwrap();
    assert!(!rejection.status.success());
    assert!(String::from_utf8_lossy(&rejection.stderr).contains("Document partition"));
    p.absent();
    assert_eq!(before, history(&mut p.old));
    p.old.assert_grants(&p.aggregate, 2, false);
}
