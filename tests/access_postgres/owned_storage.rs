//! Exercise the private storage binding independently of the directory policy.
use super::*;

fn inspect(project: &Path) -> Value {
    output(
        Command::new(KIT).arg("inspect").arg(project).arg("--json"),
        true,
    )
}

#[test]
fn private_history_survives_route_and_key_rotation_but_rejects_reinterpretation() {
    let mut f = Fixture::new();
    let (project, policy) = owned::project(&f);
    let mut directory = owned::directory(&f, &policy);
    f.replace_directory(&directory);
    f.activate(&project, 0);
    let body = json!({"id":"example","value":{"title":"First","status":"Open","effort":9,"notes":PRIVATE}}).to_string();
    let mut original = f.start_with_trace(&project, true);
    let create = |token| request(&original.address, token, "POST", "/tasks", &body, 200);
    // Both owners may create concurrently with the same request ID, even
    // when the application values are identical.
    let owner = f.owner.as_str();
    let (receipt, other) = thread::scope(|scope| {
        let first = scope.spawn(|| create(owner));
        let second = create(&f.editor);
        (first.join().unwrap(), second)
    });
    let key = receipt["key"].as_str().unwrap();
    assert_ne!(other["key"], key);
    assert_eq!(create(owner), receipt);
    request(
        &original.address,
        &f.editor,
        "GET",
        &format!("/tasks/{key}"),
        "",
        403,
    );
    let path = project.join("aiv.toml");
    let config = fs::read_to_string(&path).unwrap();

    // Try to assign the known private key to a different subject using
    // an otherwise valid per-record directory for the same application.
    fs::write(&path, config.replace("owned = 2", "")).unwrap();
    let ordinary = inspect(&project);
    f.replace_directory(&json!({
        "namespace":f.ns, "policy":ordinary["access"]["policy"],
        "tokens":{(digest(&f.editor)):"bob"},
        "records":{(key):{"owner":"bob","members":[],"editors":[],"revision":0,"approvals":[]}}
    }));
    output(&mut f.grants(&project, 1), false);
    output(f.cli(&project, "audit").arg("--json"), false);

    fs::write(&path, config.replace("owned = 2", "owned = 3")).unwrap();
    let expanded = inspect(&project);
    directory["policy"] = expanded["access"]["policy"].clone();
    f.replace_directory(&directory);
    output(&mut f.grants(&project, 1), false);
    output(f.cli(&project, "audit").arg("--json"), false);

    // A route change can be approved in place. The previous host will
    // lose access even if it is later handed its old local directory.
    fs::write(&path, config.replace("/tasks", "/private_tasks")).unwrap();
    let renamed = inspect(&project);
    directory["policy"] = renamed["access"]["policy"].clone();
    f.replace_directory(&directory);
    f.activate(&project, 1);
    let mut stale = directory.clone();
    stale["policy"] = policy["access"]["policy"].clone();
    f.replace_directory(&stale);
    request(&original.address, &f.owner, "POST", "/tasks", &body, 403);
    let mut trace = original.child.stderr.take().unwrap();
    drop(original);
    let mut bytes = vec![];
    trace.read_to_end(&mut bytes).unwrap();
    f.assert_redacted(&bytes, key, directory["owners"][0].as_str().unwrap());
    // An unavailable host cannot stand in for a live policy rejection.
    let events = serde_json::Deserializer::from_slice(&bytes).into_iter::<Value>();
    let outcomes: Vec<_> = events
        .map(|event| event.unwrap())
        .inspect(|event| assert_eq!(event.as_object().unwrap().len(), 4))
        .filter_map(|event| event["outcome"].as_str().map(String::from))
        .collect();
    assert_eq!(
        outcomes,
        ["commit", "commit", "replay", "denied", "stale_directory"]
    );
    f.replace_directory(&directory);
    f.rotate_and_audit(&project, 2);
    let audit = output(
        f.cli(&project, "audit")
            .args(["--active", "--deep", "--json"])
            .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
        true,
    );
    assert_eq!(audit["active_directory_match"], true);
    assert_eq!(audit["grants"]["epoch"], 2);
    let rotated = f.start(&project);
    assert_eq!(
        request(
            &rotated.address,
            &f.owner,
            "POST",
            "/private_tasks",
            &body,
            200
        ),
        receipt
    );
    assert_eq!(
        request(&rotated.address, &f.owner, "GET", "/private_tasks", "", 200),
        json!({"items":[{"key":key,"version":1}],"next":null})
    );
    assert_eq!(
        request(
            &rotated.address,
            &f.editor,
            "POST",
            "/private_tasks",
            &body,
            200
        ),
        other
    );
    request(
        &rotated.address,
        &f.editor,
        "GET",
        &format!("/private_tasks/{key}"),
        "",
        403,
    );
    let rows = f
        .admin
        .query_one(&format!("SELECT count(*) FROM aiv_tx_{}.ledger", f.ns), &[])
        .unwrap();
    assert_eq!(rows.get::<_, i64>(0), 2);
}
