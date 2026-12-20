//! Corrected guard semantics require a new grant even for byte-identical source.
use super::*;

#[test]
#[ignore = "requires AIV_TEST_LEGACY_KIT pointing to a trusted dev.33 aivk"]
fn corrected_alias_guard_retires_dev33_but_preserves_its_receipts() {
    let mut f = Fixture::new();
    f.kit = std::env::var_os("AIV_TEST_LEGACY_KIT").unwrap().into();
    let version = Command::new(&f.kit).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(version.stdout, b"aivk 0.2.0-dev.33\n");
    let (project, previous) = records_with(&f, |path| {
        let file = path.join("src/project.aivl");
        let source = fs::read_to_string(&file).unwrap();
        let mut guarded = source.replacen(
            r#"input.title != """#,
            r#"input.title != "" && allowed(input.title)"#,
            1,
        );
        assert_ne!(guarded, source);
        guarded.push_str(
            r#"
allowed s:String = case s
  "X" as prefix <> tail if prefix <> tail == s -> False
  _ -> True
"#,
        );
        fs::write(file, guarded).unwrap();
    });
    let mut command = f.cli(&project, "serve");
    command
        .env("AIV_TEST_RECORD_TIME", "330")
        .env("AIV_TRACE", "1");
    let old = f.start_command(command);
    let a = &old.address;
    parent(a, &f, "a", 0, 3, false);
    let original = r#"{"id":"original","input":{"title":"Xold"}}"#;
    let receipt = request(a, &f.editor, "POST", TASKS, original, 200);
    assert_eq!(receipt["created"], 330);
    assert_eq!(receipt["position"], 1);

    // Change only the Kit. The policy must distinguish the two implementations
    // while both retain access to the same encrypted storage format.
    f.kit = KIT.into();
    let next = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    assert_ne!(
        previous["web"]["records"]["tasks"]["rule"],
        next["web"]["records"]["tasks"]["rule"]
    );
    assert_ne!(previous["access"]["policy"], next["access"]["policy"]);
    assert_eq!(
        previous["transaction"]["namespace_shape"],
        next["transaction"]["namespace_shape"]
    );
    let directory = f.root.path().join("directory");
    let before = fs::read(&directory).unwrap();
    let mut updated: Value = serde_json::from_slice(&before).unwrap();
    updated["policy"] = next["access"]["policy"].clone();
    let staged = f.root.path().join("corrected");
    let file = OpenOptions::new()
        .create_new(true)
        .mode(0o600)
        .write(true)
        .open(&staged)
        .unwrap();
    serde_json::to_writer(file, &updated).unwrap();
    let mut command = f.cli(&project, "serve");
    command
        .env("AIV_IDENTITY_FILE", &staged)
        .env("AIV_TEST_RECORD_TIME", "340")
        .env("AIV_TRACE", "1");
    let new = f.start_command(command);
    let b = &new.address;
    let item = format!("{TASKS}/{}", receipt["key"].as_str().unwrap());
    let old_row = request(a, &f.owner, "GET", &item, "", 200);
    request(b, &f.owner, "GET", &item, "", 403);
    request(b, &f.editor, "POST", TASKS, original, 403);
    let valid = r#"{"id":"valid","input":{"title":"Allowed"}}"#;
    request(b, &f.editor, "POST", TASKS, valid, 403);
    assert_eq!(request(a, &f.editor, "POST", TASKS, original, 200), receipt);

    let activation = output(
        f.grants(&project, 1).env("AIV_IDENTITY_FILE", &staged),
        true,
    );
    assert_eq!(activation["epoch"], 2);
    assert!(
        fs::read(&directory).unwrap() == before,
        "old directory changed"
    );
    request(a, &f.editor, "POST", TASKS, valid, 403);
    request(a, &f.owner, "GET", &item, "", 403);
    request(a, &f.editor, "POST", TASKS, original, 403);

    // There is spare capacity. A fresh intent hits the corrected guard.
    // An authorized replay still recovers the original decision and its row.
    let retry_as_new = r#"{"id":"different","input":{"title":"Xold"}}"#;
    request(b, &f.editor, "POST", TASKS, retry_as_new, 403);
    let accepted = request(b, &f.editor, "POST", TASKS, valid, 200);
    assert_eq!(accepted["created"], 340);
    assert_eq!(accepted["position"], 2);
    assert_eq!(request(b, &f.editor, "POST", TASKS, original, 200), receipt);
    let row = request(b, &f.owner, "GET", &item, "", 200);
    assert_eq!(row, old_row);
    assert_eq!(row["value"], json!({"title":"Xold","approved":false}));
    assert_eq!(row["version"], 1);
    assert_eq!(row["created"], 330);
    let audit = output(
        f.cli(&project, "audit")
            .args(["--active", "--deep", "--json"])
            .env("AIV_IDENTITY_FILE", &staged),
        true,
    );
    assert_eq!(audit["active_directory_match"], true);
    assert_eq!(audit["grants"], json!({"epoch":2,"enabled":true}));
    // One parent and exactly two sets of child, counter and receipt.
    assert_eq!(audit["history_rows"], 7);
    // A public 403 alone could be a failed worker or an unavailable database.
    check_outcomes(
        old,
        &[
            "commit",
            "commit",
            "read",
            "replay",
            "stale_directory",
            "stale_directory",
            "stale_directory",
        ],
    );
    check_outcomes(
        new,
        &[
            "stale_directory",
            "stale_directory",
            "stale_directory",
            "reject",
            "commit",
            "replay",
            "read",
        ],
    );
}

fn check_outcomes(mut host: Host, expected: &[&str]) {
    let events = host.child.stderr.take().unwrap();
    drop(host);
    let outcomes: Vec<String> = BufReader::new(events)
        .lines()
        .filter_map(|line| {
            let event: Value = serde_json::from_str(&line.unwrap()).unwrap();
            assert_eq!(event.as_object().unwrap().len(), 4);
            assert!(event["duration_us"].is_u64());
            match event["event"].as_str().unwrap() {
                "transaction" => Some(event["outcome"].as_str().unwrap().to_owned()),
                "http" => None,
                _ => panic!("unexpected trace event"),
            }
        })
        .collect();
    assert_eq!(outcomes, expected);
}
