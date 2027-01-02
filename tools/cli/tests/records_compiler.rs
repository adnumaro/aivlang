//! Exercise the wire contract and grant/storage boundaries without a listener.
use serde_json::{Value, json};
use std::{fs, process::Command};

mod projects;

const MANIFEST: &str = include_str!("projects/records.toml");
const DOMAIN: &str = include_str!("../../../examples/records/src/domain.aivl");
const PROJECT: &str = include_str!("../../../examples/records/src/project.aivl");

fn cli(manifest: &str, domain: &str, program: &str, mode: &str, success: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("domain.aivl"), domain).unwrap();
    fs::write(src.join("project.aivl"), program).unwrap();
    if let Err(issue) = projects::offered(dir.path(), manifest) {
        assert!(!success, "{issue}\n{manifest}");
        return issue;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(dir.path())
        .args(["inspect", mode])
        .output()
        .unwrap();
    let stream = if output.status.success() {
        output.stdout
    } else {
        output.stderr
    };
    assert_eq!(
        output.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&stream)
    );
    serde_json::from_slice(&stream).unwrap()
}

fn inspect(manifest: &str, domain: &str, program: &str) -> Value {
    cli(manifest, domain, program, "--json", true)
}

fn reject(manifest: &str, domain: &str, program: &str, reason: &str) {
    let issue = cli(manifest, domain, program, "--json", false);
    assert_eq!(issue["code"], reason, "{issue}");
}

#[test]
fn signatures_select_context_and_bound_requests() {
    let report = inspect(MANIFEST, DOMAIN, PROJECT);
    let tasks = &report["web"]["records"]["tasks"];
    assert_eq!(tasks["operations"]["create"]["context"], json!(["now"]));
    assert_eq!(
        tasks["operations"]["edit"]["context"],
        json!(["actor", "author", "now"])
    );
    assert_eq!(tasks["write"], "editor");
    assert_eq!(tasks["read"], "editor");
    assert_eq!(tasks["capacity"], "quota");
    assert_eq!(report["storage"]["sql_plaintext"], json!([]));
    let api = cli(MANIFEST, DOMAIN, PROJECT, "--web", true);
    let paths = &api["paths"];
    let base = "/projects/{key}/tasks";
    let create = &paths[base]["post"];
    let forms = &create["requestBody"]["content"]["application/json"]["schema"]["oneOf"];
    assert_eq!(forms[0]["required"], json!(["id", "input"]));
    assert_eq!(
        forms[0]["properties"]["input"]["required"],
        json!(["title"])
    );
    assert_eq!(
        forms[0]["properties"]["input"]["additionalProperties"],
        false
    );
    assert_eq!(forms[1]["properties"]["items"]["maxItems"], 512);
    assert_eq!(create["x-aiv-write"], "editor");
    let single = &paths[format!("{base}/{{record}}")];
    assert!(single.get("put").is_none());
    let read = &single["get"]["responses"]["200"]["content"]["application/json"]["schema"];
    assert_eq!(
        read["required"],
        json!(["created", "key", "position", "value", "version"])
    );
    for name in ["edit", "approve"] {
        let single = &paths[format!("{base}/{{record}}/{name}")]["post"];
        let batch = &paths[format!("{base}/{name}")]["post"];
        assert_eq!(
            single["requestBody"]["content"]["application/json"]["schema"]["required"],
            json!(["id", "input", "version"])
        );
        assert_eq!(
            batch["requestBody"]["content"]["application/json"]["schema"]["properties"]["items"]["items"]
                ["required"],
            json!(["input", "key", "version"])
        );
    }
}

#[test]
fn clock_control_requires_an_explicitly_activated_test_policy() {
    let production = inspect(MANIFEST, DOMAIN, PROJECT);
    let changed = MANIFEST.replace(
        "[web.records.tasks]",
        "[web.records.tasks]\ntest_clock = true",
    );
    let test = inspect(&changed, DOMAIN, PROJECT);
    let prod_family = &production["web"]["records"]["tasks"];
    let test_family = &test["web"]["records"]["tasks"];
    assert_eq!(prod_family["test_clock"], false);
    assert_eq!(test_family["test_clock"], true);
    assert_ne!(prod_family["rule"], test_family["rule"]);
    assert_ne!(production["access"]["policy"], test["access"]["policy"]);
}

#[test]
fn every_source_byte_is_bound_to_the_write_policy_but_not_to_the_storage_layout() {
    let before = inspect(MANIFEST, DOMAIN, PROJECT);
    for after in [
        inspect(
            MANIFEST,
            DOMAIN,
            &PROJECT.replace("now < project.closes_at", "now <= project.closes_at"),
        ),
        inspect(MANIFEST, &format!("{DOMAIN}\n"), PROJECT),
        inspect(
            &MANIFEST.replace("write = \"editor\"", "write = \"owner\""),
            DOMAIN,
            PROJECT,
        ),
    ] {
        assert_ne!(
            before["web"]["records"]["tasks"]["rule"],
            after["web"]["records"]["tasks"]["rule"]
        );
        assert_ne!(before["access"]["policy"], after["access"]["policy"]);
        assert_eq!(
            before["transaction"]["namespace_shape"],
            after["transaction"]["namespace_shape"]
        );
    }
    let renamed = inspect(
        &MANIFEST.replace("records.tasks", "records.jobs"),
        DOMAIN,
        PROJECT,
    );
    assert_ne!(
        before["transaction"]["namespace_shape"],
        renamed["transaction"]["namespace_shape"]
    );
}

#[test]
fn storage_is_stable_only_for_declared_additions() {
    let before = inspect(MANIFEST, DOMAIN, PROJECT);
    let expanded = DOMAIN.replace(
        "approved Bool)",
        "approved Bool, note Result(String, Nil), priority Int)",
    );
    let program = PROJECT.replace(
        "Task(title: input.title, approved: False)",
        "Task(title: input.title, approved: False, note: Error(Nil), priority: 3)",
    );
    let config = MANIFEST.replace(
        "[web.records.tasks]",
        "[web.records.tasks]\nnullable = ['note']\ndefaults = { priority = 3 }",
    );
    let after = inspect(&config, &expanded, &program);
    assert_eq!(
        after["web"]["records"]["tasks"]["defaults"],
        json!({"note":null,"priority":3})
    );
    assert_ne!(before["access"]["policy"], after["access"]["policy"]);
    assert_eq!(
        before["transaction"]["namespace_shape"],
        after["transaction"]["namespace_shape"]
    );
    let undeclared = inspect(MANIFEST, &expanded, &program);
    assert_ne!(
        before["transaction"]["namespace_shape"],
        undeclared["transaction"]["namespace_shape"]
    );
    for bad in [
        config.replace("priority = 3", "priority = '3'"),
        config.replace("priority = 3", "unknown = 3"),
        config.replace("priority = 3", "note = 3"),
        config.replace("['note']", "['approved']"),
    ] {
        reject(&bad, &expanded, &program, "H001");
    }
    let twice = config.replace("['note']", "['note','note']");
    reject(&twice, &expanded, &program, "U003");
}

#[test]
fn upgrades_never_omit_nested_fields_with_the_same_name() {
    let domain = DOMAIN.replace(
        "approved Bool)",
        "approved Bool, details Details, priority Int)",
    ) + "\nDetails(priority Int)\n";
    let program = PROJECT.replace(
        "Task(title: input.title, approved: False)",
        "Task(title: input.title, approved: False, details: Details(1), priority: 0)",
    );
    let manifest = MANIFEST.replace(
        "[web.records.tasks]",
        "[web.records.tasks]\ndefaults = { priority = 0 }",
    );
    let before = inspect(&manifest, &domain, &program);
    let after = inspect(
        &manifest,
        &domain.replace("Details(priority Int)", "Details(priority Bool)"),
        &program.replace("Details(1)", "Details(True)"),
    );
    assert_ne!(
        before["transaction"]["namespace_shape"],
        after["transaction"]["namespace_shape"]
    );
}

#[test]
fn reject_ambiguous_authority_and_invalid_commands() {
    // A role that writes and a name that the Kit takes are refused by the form.
    for bad in [
        MANIFEST.replace("write = \"editor\"", "write = \"member\""),
        MANIFEST.replace("edit = \"project.edit\"", "create = \"project.edit\""),
    ] {
        reject(&bad, DOMAIN, PROJECT, "U003");
    }
    for bad in [
        MANIFEST.replace("base =", "collection = true\nbase ="),
        MANIFEST.replace("base =", "post = { open = \"project.open\" }\nbase ="),
        MANIFEST.replace("quota = \"editor\"", "quota = \"owner\""),
        MANIFEST.replace("quota = \"editor\"", "quota = \"editor Exp\""),
        MANIFEST.replace("capacity = \"quota\"", "capacity = \"archived\""),
        MANIFEST.replace("project.create", "project.open"),
        MANIFEST.replace("project.edit", "project.create"),
        MANIFEST.replace("project.approve", "project.missing"),
    ] {
        reject(&bad, DOMAIN, PROJECT, "H001");
    }
    let two = format!("{MANIFEST}\n[web.records.extra]\ncreate = 'project.create'");
    reject(&two, DOMAIN, PROJECT, "U017");
}

#[test]
fn context_is_closed_and_cannot_be_submitted_by_the_client() {
    for bad in [
        DOMAIN.replace("Time(now Int)", "Time(now Int, role String)"),
        DOMAIN.replace("actor String, author String", "actor Int, author Int"),
        DOMAIN.replace("Title(title String)", "Title(title String, actor String)"),
    ] {
        reject(MANIFEST, &bad, PROJECT, "H001");
    }
    let all = DOMAIN.replace(
        "Time(now Int)",
        "Time(now Int, actor String, author String, key String, created Int, position Int)",
    );
    let report = inspect(MANIFEST, &all, PROJECT);
    assert_eq!(
        report["web"]["records"]["tasks"]["operations"]["create"]["context"],
        json!(["actor", "author", "created", "key", "now", "position"])
    );
}

#[test]
fn nominally_distinct_records_cannot_replace_the_stored_type() {
    let domain = format!("{DOMAIN}\nCopy(title String, approved Bool)\n");
    // Both producers still type-check, but the edit cannot change the
    // nominal type even when its wire representation would be identical.
    let different_output = PROJECT.replace(
        "Task(..old, title: input.title)",
        "Copy(title: input.title, approved: old.approved)",
    );
    reject(MANIFEST, &domain, &different_output, "H001");
    let different_prior = PROJECT.replacen("old Task", "old Copy", 1).replace(
        "Task(..old, title: input.title)",
        "Task(title: input.title, approved: old.approved)",
    );
    reject(MANIFEST, &domain, &different_prior, "H001");
    let different_failure = PROJECT.replacen("Error(Nil)", "Error(3)", 1);
    reject(MANIFEST, DOMAIN, &different_failure, "H001");
}

#[test]
fn record_lessons_are_selective_composable_and_match_the_compiler() {
    let dir = tempfile::tempdir().unwrap();
    let teach = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .env_clear()
            .current_dir(dir.path())
            .arg("teach")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let topics = [
        "start", "types", "context", "capacity", "clock", "request", "batch", "evolve",
    ];
    let cards = topics.map(|name| teach(&[&format!("--records={name}")]));
    let [
        start,
        types,
        context,
        capacity,
        clock,
        request,
        batch,
        evolve,
    ] = &cards;
    assert!(start.contains("aivk prepare app\naivk dev app"));
    assert!(capacity.contains("whole batch"));
    assert_eq!(teach(&["--records"]), cards.concat());
    assert_eq!(
        teach(&["--records=context,clock", "--records=clock,evolve"]),
        format!("{context}{clock}{evolve}")
    );
    assert!(context.contains("ctx.actor == ctx.author"));
    assert!(clock.contains("test_clock=true") && clock.contains("AIV_TEST_RECORD_TIME="));
    assert!(request.contains("/{record}/edit"));
    assert!(batch.contains("1–512") && batch.contains("/tasks/edit"));
    assert!(evolve.contains("priority 3"));
    for (card, marker) in cards.iter().zip([
        "new app --records",
        "project.create",
        "ctx.actor",
        "units=",
        "AIV_TEST_RECORD_TIME",
        "/{record}/edit",
        "512",
        "defaults+=",
    ]) {
        assert!(card.contains(marker));
        assert_eq!(
            cards.iter().filter(|other| other.contains(marker)).count(),
            1
        );
    }
    // The command of the lesson fills the form of the example.
    let example = projects::example("records");
    let form = "contracts/records/tasks.aivf";
    let filled = fs::read(example.path().join(form)).unwrap();
    fs::remove_file(example.path().join(form)).unwrap();
    projects::command(example.path(), types.lines().next().unwrap());
    assert_eq!(fs::read(example.path().join(form)).unwrap(), filled);
    let sample = inspect(MANIFEST, DOMAIN, PROJECT);
    let operations = &sample["web"]["records"]["tasks"]["operations"];
    assert_eq!(operations["edit"]["operation"], "project.edit");
    assert_eq!(operations["approve"]["operation"], "project.approve");
    assert_eq!(operations["edit"]["requires"], "author");
    assert_eq!(operations["approve"]["requires"], "other-actor");
    assert!(context.contains("ctx.actor != ctx.author"));
}

#[test]
fn units_bind_the_original_weight_and_capacity_fields_to_the_storage_contract() {
    let domain = DOMAIN.replace("approved Bool)", "approved Bool, weight Int, size Int)");
    let program = PROJECT.replace("approved: False)", "approved: False, weight: 1, size: 2)");
    let counted = inspect(MANIFEST, &domain, &program);
    let config = MANIFEST.replace(
        "capacity = \"quota\"",
        "capacity = \"quota\"\nunits = \"weight\"",
    );
    let weighted = inspect(&config, &domain, &program);
    assert_eq!(weighted["web"]["records"]["tasks"]["units"], "weight");
    assert_eq!(
        counted["access"]["sql_plaintext"],
        weighted["access"]["sql_plaintext"]
    );
    let api = cli(&config, &domain, &program, "--web", true);
    assert_eq!(api["x-aiv-capacity"]["sum"], "weight");
    assert_eq!(api["x-aiv-capacity"]["parent"], "quota");
    assert_eq!(api["x-aiv-capacity"]["checked"], "final_batch");
    for other in [
        counted,
        inspect(&config.replace("weight", "size"), &domain, &program),
        inspect(
            &config.replace("capacity = \"quota\"", "capacity = \"closes_at\""),
            &domain,
            &program,
        ),
    ] {
        assert_ne!(
            other["transaction"]["namespace_shape"],
            weighted["transaction"]["namespace_shape"]
        );
    }
    for bad in [
        config.replace("weight", "approved"),
        config.replace("weight", "missing"),
        config.replace("units =", "defaults={weight=0}\nunits ="),
    ] {
        reject(&bad, &domain, &program, "H001");
    }
    let alone = config.replace("capacity = \"quota\"", "");
    reject(&alone, &domain, &program, "U018");
}

#[test]
fn only_emitted_alias_guards_change_the_source_based_rule_version() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/domain.aivl"), DOMAIN).unwrap();
    fs::write(dir.path().join("src/project.aivl"), PROJECT).unwrap();
    projects::manifest(dir.path(), MANIFEST);
    let config = projects::joined(dir.path());
    let baseline = inspect(MANIFEST, DOMAIN, PROJECT);
    for (guard, changed) in [
        ("prefix <> tail == s", true),
        ("tail <> prefix == s", true),
        (r#"prefix == "X" && tail != """#, false),
        (r#""X" <> tail == s && prefix == "X""#, false),
    ] {
        let program = format!(
            "{}\nallowed s = case s\n  \"X\" as prefix <> tail if {guard} -> False\n  _ -> True\n",
            PROJECT.replacen(r#"input.title != """#, "allowed(input.title)", 1)
        );
        let report = inspect(MANIFEST, DOMAIN, &program);
        // Recreate the dev.33 fingerprint with the same manifest and raw source bytes.
        let sources = json!({"domain": DOMAIN, "project": program});
        let bytes = serde_json::to_vec(&("aiv/records/v1", &config, sources)).unwrap();
        let previous: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let rule = &report["web"]["records"]["tasks"]["rule"];
        assert_eq!(rule != &previous, changed, "{guard} {rule} {previous}");
        let features = &report["web"]["rule_features"];
        if changed {
            assert_eq!(features, &json!(["guard_alias_utf8"]));
        } else {
            assert!(features.is_null());
        }
        assert_eq!(
            report["transaction"]["namespace_shape"],
            baseline["transaction"]["namespace_shape"]
        );
    }
}

/// Whoever runs a service activates its rules. What its pages look like is none of them.
#[test]
fn the_look_of_the_pages_changes_no_rule_of_the_service() {
    let dir = projects::example("records");
    let root = dir.path();
    projects::write(root, "src/sitemap.aivl", "Page = Home\n");
    projects::write(root, "src/site.aivl", "view page = case page\n  Home -> Html(lang: \"en\", title: \"Tasks\", head: [], before: [], main: html.h1(\"Tasks\"), after: [])\n");
    projects::fill(root, "modules/sitemap", &["exports=none"]);
    projects::fill(root, "modules/site", &["exports=view", "imports=aiv/html,sitemap"]);
    projects::fill(root, "pages/sitemap", &["view=site.view", "Home.path=/"]);
    let rules = || {
        let out = Command::new(projects::KIT).args(["inspect", "--json"]).arg(root).output().unwrap();
        let report: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"));
        [report["access"]["policy"].clone(), report["web"]["records"]["tasks"]["rule"].clone()]
    };
    let before = rules();
    assert!(before.iter().all(Value::is_string), "{before:?}");
    let file = root.join("aiv.toml");
    let config = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{config}\n[design]\ncontrast = 5\nlow_contrast = [\"#777777 on #ffffff\"]\n")).unwrap();
    assert_eq!(rules(), before);
    // Another setting of the same file is a decision, as before.
    fs::write(&file, config.replace("key_id = \"v1\"", "key_id = \"v2\"")).unwrap();
    assert_ne!(rules(), before);
}
