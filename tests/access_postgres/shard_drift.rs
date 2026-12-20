//! Operator failures must never redirect writes or publish a partial page.
use super::*;

#[test]
#[ignore = "Requires two disposable PostgreSQL servers"]
fn startup_pins_shard_names_and_rejects_reuse_as_a_single_database() {
    let c = Cluster::new();
    drop(c.start());
    // Reuse the compiled host for all refusal checks. No request should
    // need to arrive before an invalid deployment is detected.
    let east = &c.service[0][1];
    let west = &c.service[1][1];
    for (set, single) in [
        (json!([["east", west], ["west", east]]), false),
        (json!([["east", east], ["other", west]]), false),
        (json!([["east", east], ["east", west]]), false),
        (json!([["east", east], ["west", east]]), false),
        (json!([["east", east]]), false),
        (
            json!([
                ["east", east],
                ["west", "postgresql://bad@invalid.invalid/db"]
            ]),
            false,
        ),
        (c.admin.clone(), false),
        (c.service.clone(), true),
        (Value::Null, true),
    ] {
        let mut command = aivlang::beam_command("escript", &[]);
        command
            .arg(c.project.join("build/project.escript"))
            .args(["--postgres", &c.f.ns, "--port", "0"])
            .env("AIV_IDENTITY_FILE", c.f.root.path().join("directory"))
            .env("AIV_EDITORIAL_KEY", &c.f.key);
        if !set.is_null() {
            command.env("AIV_DATABASE_SHARDS", set.to_string());
        }
        if single {
            command.env("AIV_DATABASE_URL", &c.f.db);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(12);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Unexpected readiness or startup timeout");
            }
            thread::sleep(Duration::from_millis(20));
        }
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(74));
        assert!(result.stdout.is_empty());
        c.f.assert_redacted(
            &result.stderr,
            west.as_str().unwrap(),
            c.admin[1][1].as_str().unwrap(),
        );
    }
    // After activation, a deploy cannot silently bootstrap a lost shard.
    output(&mut c.cli("deploy"), false);
    output(c.f.cli(&c.project, "audit").arg("--json"), false);
    output(
        c.cli("audit")
            .arg("--json")
            .env("AIV_DATABASE_URL", &c.f.db),
        false,
    );
}

#[test]
#[ignore = "Requires two disposable PostgreSQL servers"]
fn unrelated_shard_keeps_writing_under_lock_and_contract_drift_never_redirects() {
    let mut c = Cluster::new();
    let left = c.start();
    let right = c.reversed();
    let (a, b) = (&left.address, &right.address);
    let keys = c.seed(a);
    let [east, west] = keys
        .each_ref()
        .map(|key| format!("/projects/{key}/flows/main"));
    let contract = format!("aiv_tx_{}.contract", c.f.ns);
    let mut tx = c.f.admin.transaction().unwrap();
    tx.batch_execute(&format!("LOCK TABLE {contract} IN ACCESS EXCLUSIVE MODE"))
        .unwrap();
    let editor = c.f.editor.as_str();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| write(a, editor, &east, &flow("main"), 200));
        blocked(&mut tx, "pg_backend_pid()=ANY(pg_blocking_pids(pid))");
        let start = Instant::now();
        assert_eq!(write(b, editor, &west, &flow("main"), 200)["version"], 1);
        eprintln!(
            "Sibling PostgreSQL write took {} ms while the first contract was locked",
            start.elapsed().as_millis()
        );
        assert!(!waiting.is_finished());
        tx.commit().unwrap();
        assert_eq!(waiting.join().unwrap()["version"], 1);
    });
    let before = c.counts();
    let proof: String = c
        .west
        .query_one(&format!("SELECT proof FROM {contract}"), &[])
        .unwrap()
        .get(0);
    c.west
        .execute(&format!("UPDATE {contract} SET proof=repeat('0',64)"), &[])
        .unwrap();
    let update = edit("parallel", 1, json!({"text":"East"}));
    write(b, &c.f.editor, &west, &update, 403);
    request(a, &c.f.owner, "GET", "/projects?limit=1", "", 403);
    assert_eq!(write(a, &c.f.editor, &east, &update, 200)["version"], 2);
    output(c.cli("grants").args(["--disable", "--expect", "1"]), false);
    assert_eq!(read(b, &c.f.member, &east)["version"], 2);
    assert_eq!(c.counts(), [before[0] + 1, before[1]]);
    c.west
        .execute(&format!("UPDATE {contract} SET proof=$1"), &[&proof])
        .unwrap();
    assert_eq!(write(a, &c.f.editor, &west, &update, 200)["version"], 2);
    assert_eq!(c.counts(), [before[0] + 1, before[1] + 1]);

    // Both shards see the same flow, node and client request IDs. Neither
    // the shared links nor the other project's history should accumulate edits.
    let mut paths = Vec::new();
    for key in &keys {
        write(
            a,
            &c.f.editor,
            &format!("/projects/{key}/sheets/captain"),
            &sheet("captain"),
            200,
        );
        for i in 0..4 {
            let id = format!("room{i}");
            let mut add = flow(&id);
            add["changes"][1]["put"]["speaker"] = json!("captain");
            let path = format!("/projects/{key}/flows/{id}");
            write(b, &c.f.editor, &path, &add, 200);
            paths.push(path);
        }
    }
    let before = c.counts();
    let elapsed = races::parallel_edits(a, b, &c.f.editor, &paths, 1, 16);
    eprintln!(
        "128 edits, 8 concurrent writers, 2 HTTP hosts and 2 primaries in {} ms",
        elapsed.as_millis()
    );
    assert_eq!(c.counts(), [before[0] + 64, before[1] + 64]);
    for (i, path) in paths.iter().enumerate() {
        let current = read(a, &c.f.member, path);
        assert_eq!(current["version"], 17);
        assert_eq!(current["value"]["nodes"][0]["text"], format!("room{i}-16"));
    }
    for key in &keys {
        let sheet = format!("/projects/{key}/sheets/captain");
        assert_eq!(read(b, &c.f.member, &sheet)["version"], 1);
        let refs = read(b, &c.f.member, &format!("{sheet}/references"));
        assert_eq!(refs["items"].as_array().unwrap().len(), 4);
    }
}

#[test]
#[ignore = "Requires two disposable PostgreSQL servers"]
fn a_partial_publish_can_only_resume_its_target_and_stale_hosts_lose_both_shards() {
    let mut c = Cluster::new();
    // An operator active on even the last member vetoes the entire change.
    c.west
        .query_one(
            "SELECT pg_advisory_lock(1095325205,hashtext($1))",
            &[&c.f.ns],
        )
        .unwrap();
    output(c.cli("grants").args(["--expect", "1", "--disable"]), false);
    c.west
        .query_one(
            "SELECT pg_advisory_unlock(1095325205,hashtext($1))",
            &[&c.f.ns],
        )
        .unwrap();
    let stale = c.f.root.path().join("stale");
    fs::copy(c.f.root.path().join("directory"), &stale).unwrap();
    let old =
        c.f.start_command(c.cli("serve").env("AIV_IDENTITY_FILE", &stale));
    let keys = c.seed(&old.address);
    let contract = format!("aiv_tx_{}.contract", c.f.ns);
    // Simulate process loss after revocation on every DB and successful
    // commit of the new directory on just the first one.
    c.grants["tokens"]
        .as_object_mut()
        .unwrap()
        .remove(&digest(&c.f.editor));
    c.f.replace_directory(&c.grants);
    let target = fingerprint(&fs::read(c.f.root.path().join("directory")).unwrap());
    c.west
        .execute(&format!("UPDATE {contract} SET grant_digest=''"), &[])
        .unwrap();
    c.f.admin
        .execute(
            &format!("UPDATE {contract} SET grant_epoch=2,grant_digest=$1"),
            &[&target],
        )
        .unwrap();
    output(c.cli("audit").arg("--json"), false);
    output(
        c.cli("grants")
            .args(["--expect", "1"])
            .env("AIV_IDENTITY_FILE", stale),
        false,
    );
    c.activate(1);
    output(c.cli("grants").args(["--disable", "--expect", "1"]), false);
    let fresh = c.reversed();
    for key in keys {
        let path = format!("/projects/{key}");
        for token in [&c.f.editor, &c.f.owner] {
            request(&old.address, token, "GET", &path, "", 403);
        }
        request(&fresh.address, &c.f.editor, "GET", &path, "", 403);
        assert_eq!(read(&fresh.address, &c.f.member, &path)["version"], 1);
    }
    request(&old.address, &c.f.owner, "GET", "/projects", "", 403);
    let disabled = output(c.cli("grants").args(["--disable", "--expect", "2"]), true);
    assert_eq!(disabled["epoch"], 3);
    request(&fresh.address, &c.f.owner, "GET", "/projects", "", 403);
}

#[test]
#[ignore = "Requires two disposable PostgreSQL servers"]
fn rotation_requires_a_disabled_roster_and_verifies_each_history_before_reopening() {
    let mut c = Cluster::new();
    let live = c.start();
    let keys = c.seed(&live.address);
    let paths = keys.map(|key| format!("/projects/{key}/flows/main"));
    for path in &paths {
        write(&live.address, &c.f.editor, path, &flow("main"), 200);
    }
    let counts = c.counts();
    let path = c.project.join("aiv.toml");
    let old = fs::read_to_string(&path).unwrap();
    let previous = c.f.root.path().join("previous.toml");
    fs::write(
        &previous,
        old.replace("AIV_EDITORIAL_KEY", "AIV_OLD_EDITORIAL_KEY"),
    )
    .unwrap();
    let new = old
        .replace("v1", "v2")
        .replace("aes-256-gcm", "chacha20-poly1305");
    let new_key = secret();
    let migrate = |ok| {
        output(
            c.cli("migrate")
                .arg("--from")
                .arg(&previous)
                .env("AIV_OLD_EDITORIAL_KEY", &c.f.key)
                .env("AIV_EDITORIAL_KEY", &new_key),
            ok,
        )
    };
    fs::write(&path, &new).unwrap();
    migrate(false);
    fs::write(&path, old).unwrap();
    output(c.cli("grants").args(["--expect", "1", "--disable"]), true);
    fs::write(&path, new).unwrap();
    let rotated = migrate(true);
    assert_eq!(rotated["rows"], counts.iter().sum::<i64>());
    assert_eq!(migrate(true), rotated);
    c.f.key = new_key;
    c.activate(2);
    let restored = c.reversed();
    for path in &paths {
        request(&live.address, &c.f.owner, "GET", path, "", 403);
        assert_eq!(
            write(&restored.address, &c.f.editor, path, &flow("main"), 200)["version"],
            1
        );
        assert_eq!(read(&restored.address, &c.f.member, path)["version"], 1);
    }
    assert_eq!(c.counts(), counts);
    let report = output(c.cli("audit").args(["--json", "--deep", "--active"]), true);
    assert_eq!(report["shards"], json!({"count":2,"history_rows":counts}));
}
