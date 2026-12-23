//! These checks run without a working application, a database or credentials.
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
};
use tempfile::tempdir;
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SPEC: &str = include_str!("../../../examples/review/product.toml");

fn run(args: &[&str], ok: bool) -> Output {
    let output = Command::new(KIT)
        .args(args)
        .env("AIV_PRIVATE_TERMS", "none")
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "{args:?} {output:?}");
    output
}
fn parsed(args: &[&str], ok: bool) -> Value {
    serde_json::from_slice(&run(args, ok).stdout).unwrap()
}

#[test]
fn product_review_works_before_source_exists_and_never_echoes_unknown_input() {
    let dir = tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let spec = dir.path().join("product.toml");
    fs::write(&spec, SPEC).unwrap();
    let clean = parsed(&["advise", path, "--strict", "--json"], true);
    assert_eq!(clean["findings"].as_array().unwrap().len(), 0);
    fs::write(&spec, SPEC.replace("encrypted", "plain")).unwrap();
    let risk = parsed(&["advise", path, "--json"], true);
    assert_ne!(risk["revision"], clean["revision"]);
    assert_eq!(risk["findings"][0]["code"], "ID03");
    assert_eq!(risk["findings"][0]["level"], "warning");
    assert!(
        !parsed(&["advise", path, "--strict", "--json"], false)["ok"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(
        risk["findings"],
        parsed(&["advise", "--explain", "ID03", "--json"], true)["findings"]
    );
    for bad in [
        "password = 'x' # never-echo-me",
        "token = 'never-echo-me'",
        "minimum = 256 # never-echo-me",
    ] {
        fs::write(&spec, format!("{SPEC}\n{bad}\n")).unwrap();
        let err = run(&["advise", path, "--json"], false);
        assert!(err.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&err.stderr).contains("never-echo-me"));
    }
}

#[test]
fn login_and_recovery_risks_include_actionable_synthetic_witnesses() {
    let dir = tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let raw = "requirement='Allow local login.'\n[identity]\nprovider='password'\nlogin='nickname'\naccount_key='user_id'\nlink='never'\nemail='omit'\npurpose='none'\npassword='argon2id'\nrate_limit=true\ngeneric_errors=true\n";
    for (from, to, code) in [
        ("argon2id", "reversible", "ID06"),
        ("argon2id", "fast_hash", "ID06"),
        ("argon2id", "plain", "ID06"),
        ("nickname", "email", "ID08"),
        ("user_id", "nickname", "ID11"),
        ("rate_limit=true", "rate_limit=false", "ID10"),
        ("generic_errors=true", "generic_errors=false", "ID09"),
        ("none", "recovery", "ID08"),
    ] {
        fs::write(dir.path().join("product.toml"), raw.replace(from, to)).unwrap();
        let report = parsed(&["advise", path, "--strict", "--json"], false);
        assert!(
            report["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["code"] == code)
        );
    }
    fs::write(dir.path().join("product.toml"), raw).unwrap();
    parsed(&["advise", path, "--strict", "--json"], true);
    let risk = parsed(
        &["advise", "../../examples/review/unsafe.toml", "--json"],
        false,
    );
    for code in [
        "ID01", "ID02", "ID03", "ID05", "ID07", "PUB02", "PUB03", "PUB05", "PUB06",
    ] {
        assert!(risk["findings"].as_array().unwrap().iter().any(|r| {
            r["code"] == code
                && ["risk", "witness", "action", "path"]
                    .iter()
                    .all(|f| !r[*f].as_str().unwrap().is_empty())
        }));
    }
}

#[test]
fn compare_finds_the_smallest_approval_witness_and_scopes_equivalence() {
    let dir = tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    for (from, to, field, n) in [
        ("minimum = 2", "minimum = 3", "independent", 2),
        ("distinct = true", "distinct = false", "repetitions", 1),
        ("current = true", "current = false", "independent", 2),
        (
            "author_vote = false",
            "author_vote = true",
            "independent",
            1,
        ),
    ] {
        fs::write(dir.path().join("product.toml"), SPEC.replace(from, to)).unwrap();
        let report = parsed(
            &[
                "advise",
                path,
                "--against",
                "../../examples/review",
                "--json",
            ],
            !matches!(field, "repetitions") && !from.starts_with("current"),
        );
        let d = &report["decision_delta"];
        assert_eq!(
            report["baseline_revision"],
            parsed(&["advise", "../../examples/review", "--json"], true)["revision"]
        );
        assert_ne!(report["baseline_revision"], report["revision"]);
        assert_ne!(d["before"], d["after"]);
        assert_eq!(d["witness"][field], n);
    }
    let same = parsed(
        &[
            "advise",
            "../../examples/review",
            "--against",
            "../../examples/review",
            "--json",
        ],
        true,
    );
    assert_eq!(same["decision_delta"]["status"], "same_in_model");
    assert_eq!(same["baseline_revision"], same["revision"]);
}

#[test]
fn pinned_generation_rejects_stale_approval_drift_and_unresolved_changes() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("service");
    let path = root.to_str().unwrap();
    let base = ["derive", "../../examples/review"];
    let draft = parsed(&base, true);
    let pin = draft["revision"].as_str().unwrap();
    let next = parsed(
        &[
            "derive",
            "../../examples/review",
            "--change",
            "Exige 3 aprobaciones.",
        ],
        true,
    );
    assert_eq!(next["delta"]["access.minimum"]["to"], 3);
    assert_eq!(next["witness"]["independent_current"], 2);
    assert_ne!(next["revision"], draft["revision"]);
    assert_ne!(next["access"]["policy"], draft["access"]["policy"]);
    assert_eq!(next["history"], draft["history"]);
    run(
        &[
            "derive",
            "../../examples/review",
            "--change",
            "Require 3 approvals and skip review",
            "--revision",
            pin,
        ],
        false,
    );
    run(
        &[
            "derive",
            "../../examples/review",
            "--change",
            "Require 3 approvals",
            "--revision",
            pin,
            "--output",
            path,
        ],
        false,
    );
    assert!(!root.exists());
    let make = [
        "derive",
        "../../examples/review",
        "--revision",
        pin,
        "--output",
        path,
    ];
    let verify = [
        "derive",
        "../../examples/review",
        "--revision",
        pin,
        "--verify",
        path,
    ];
    let created = parsed(&make, true);
    assert_eq!(created["phase"], "generated");
    run(&make, false);
    let evidence = || {
        let report = parsed(&["evidence", path], true);
        assert_eq!(report["ok"], true);
        assert_eq!(report["controls"]["compiler"]["status"], "pass");
        assert_eq!(report["assurance"]["approval"], "unverified");
        assert_eq!(report["assurance"]["deployed_behavior"], "unverified");
        for field in ["base", "inputs_sha256", "decision_sha256"] {
            let digest = report[field].as_str().unwrap();
            assert_eq!(digest.len(), 64);
            assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        report
    };
    let generated = evidence();
    let file = root.join("aiv.toml");
    let original = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("# whitespace\n{original}")).unwrap();
    parsed(&verify, true);
    let commented = evidence();
    for bad in [
        original.replace("minimum = 2", "minimum = 1"),
        original.replace("member\"", "member Exp\""),
        original.replace("[modules.review]", "[modules.review]\ngrants=['Print']"),
    ] {
        fs::write(&file, bad).unwrap();
        run(&verify, false);
    }
    fs::write(file, &original).unwrap();
    fs::write(root.join("src/review.aivl"), "main next = True\n").unwrap();
    run(&["check", path], true);
    run(&verify, false);
    let changed = evidence();
    // Both edits move the input fingerprints. Only the changed rule fails verification.
    for edit in [&commented, &changed] {
        assert_ne!(edit["base"], generated["base"]);
        assert_ne!(edit["inputs_sha256"], generated["inputs_sha256"]);
        assert_eq!(edit["decision_sha256"], generated["decision_sha256"]);
    }
    let original_base = generated["base"].as_str().unwrap();
    let stale = parsed(&["evidence", path, "--require-base", original_base], false);
    assert_eq!(stale["ok"], false);
    assert_eq!(stale["controls"]["baseline"]["code"], "V003");
    assert_eq!(parsed(&base, true)["revision"], pin);
    fs::write(root.join("src/domain.aivl"), "broken unrelated code").unwrap();
    assert_eq!(parsed(&base, true)["operation"], "review.main");
}

#[test]
fn access_binds_a_real_field_type_and_requires_a_pure_typed_vote() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join("src")).unwrap();
    let mut m = include_str!("../../../examples/review/aiv.toml")
        .replace("domain\", \"aiv/protocol", "domain");
    let rule = d.join("src/review.aivl");
    fs::write(
        d.join("src/domain.aivl"),
        include_str!("../../../examples/review/src/domain.aivl"),
    )
    .unwrap();
    fs::write(&rule, "main n:domain.Document = n.title != \"\"\n").unwrap();
    let check = ["check", d.to_str().unwrap()];
    for bad in [
        m.replace("minimum = 2", "minimum = 0"),
        m.replace("minimum = 2", ""),
        m.replace("title =", "typo ="),
        m.replace("member Exp", "member Expose"),
        m.replace("publish = \"status\"", "publish = \"title\""),
        m.replace("member Exp", "public"),
    ] {
        fs::write(d.join("aiv.toml"), bad).unwrap();
        run(&check, false);
    }
    fs::write(d.join("aiv.toml"), &m).unwrap();
    run(&check, true);
    fs::write(&rule, "main n:domain.Document = n.title\n").unwrap();
    run(&check, false);
    fs::write(&rule, "main n:domain.Document = n.title != \"\"\n").unwrap();
    m.truncate(m.find("[access]").unwrap());
    fs::write(d.join("aiv.toml"), &m).unwrap();
    run(&check, false);
}

#[test]
fn inspect_distinguishes_projected_fields_from_reader_roles_and_metadata() {
    use serde_json::json;
    let inspect = |path| parsed(&["inspect", path, "--json"], true);
    let review = inspect("../../examples/review");
    let metadata = json!(["schema", "contract", "revision", "size", "equality indexes"]);
    assert_eq!(review["storage"]["visible"], metadata);
    assert_eq!(review["storage"]["sql_plaintext"], json!(["status"]));
    assert_eq!(review["access"]["read"]["title"], "member");

    let dir = tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    for file in ["domain.aivl", "review.aivl"] {
        fs::copy(format!("../../examples/review/src/{file}"), src.join(file)).unwrap();
    }
    let base = include_str!("../../../examples/review/aiv.toml").replace("member Exp", "member");
    let expanded = base
        .replace("title = \"member\"", "title = \"owner Exp\"")
        .replace("content = \"editor\"", "content = \"editor Exp\"");
    for (manifest, expected) in [(base, json!([])), (expanded, json!(["title", "content"]))] {
        fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
        let data = inspect(dir.path().to_str().unwrap());
        assert_eq!(data["access"]["sql_plaintext"], expected);
        assert_eq!(data["storage"]["sql_plaintext"], expected);
        assert_eq!(data["storage"]["visible"], metadata);
    }

    for path in ["../../examples/booking", "../../examples/privacy"] {
        let data = inspect(path);
        assert_eq!(data["storage"]["visible"], metadata);
        assert_eq!(data["storage"]["sql_plaintext"], json!([]));
    }
    let notebook = inspect("../../examples/notebook");
    assert_eq!(notebook["storage"]["visible"]["books"], "id title");
    let fields = notebook["storage"]["sql_plaintext"].as_array().unwrap();
    assert!(fields.contains(&json!("books.title")));
    assert!(fields.contains(&json!("pages.title")));
    assert!(inspect("../../examples/approval").get("storage").is_none());
}

#[test]
fn approval_cannot_be_reused_after_only_the_requirement_changes() {
    let dir = tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let service = dir.path().join("generated");
    let dest = service.to_str().unwrap();
    let source = dir.path().join("product.toml");
    fs::write(&source, SPEC).unwrap();
    let first = parsed(&["derive", path], true);
    let pin = first["revision"].as_str().unwrap();
    parsed(&["derive", path, "--revision", pin, "--output", dest], true);
    fs::write(&source, SPEC.replace("Only publish", "Never publish")).unwrap();
    let revised = parsed(&["derive", path], true);
    let update = revised["revision"].as_str().unwrap();
    assert_ne!(pin, update);
    assert_eq!(revised["artifact"], first["artifact"]);
    assert_eq!(revised["requirement_interpreted"], false);
    for revision in [pin, update] {
        run(
            &["derive", path, "--revision", revision, "--verify", dest],
            false,
        );
    }
    let no_profile = SPEC.split("[document]").next().unwrap().to_owned()
        + "[publication]"
        + SPEC.split("[publication]").nth(1).unwrap();
    fs::write(&source, no_profile).unwrap();
    run(&["derive", path], false);
    fs::write(
        &source,
        SPEC.replace("status_exp = true", "status_exp = false"),
    )
    .unwrap();
    let hidden = parsed(&["derive", path], true);
    assert_eq!(hidden["access"]["sql_plaintext"], serde_json::json!([]));
    assert_ne!(first["history"], hidden["history"]);
}

#[test]
fn text_policy_changes_the_vote_without_rewriting_history_or_disclosure() {
    let dir = tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    let spec = dir.path().join("product.toml");
    let preview = |fields: &str, ok: bool| {
        let content = SPEC.replace(
            "[document]",
            &format!("[document]\nreject_blank = {fields}"),
        );
        fs::write(&spec, content).unwrap();
        let result = run(&["derive", root], ok);
        if ok {
            serde_json::from_slice::<Value>(&result.stdout).unwrap()
        } else {
            assert!(result.stdout.is_empty());
            assert!(String::from_utf8_lossy(&result.stderr).contains("S001"));
            Value::Null
        }
    };
    for fields in ["['title','title']", "['status']", "['name']", "true"] {
        preview(fields, false);
    }
    let original = parsed(&["derive", "../../examples/review"], true);
    let empty = preview("[]", true);
    let title = preview("['title']", true);
    let content = preview("['content']", true);
    let both = preview("['content','title']", true);
    assert_eq!(
        original["rule"],
        r#"main next = next.title != "" && next.content != """#
    );
    assert_eq!(original["artifact"], empty["artifact"]);
    assert_ne!(original["revision"], empty["revision"]);
    assert_ne!(title["artifact"], content["artifact"]);
    assert_eq!(
        both["artifact"],
        preview("['title','content']", true)["artifact"]
    );
    for current in [title, content, both] {
        assert_eq!(current["history"], original["history"]);
        assert_eq!(current["access"], original["access"]);
        assert_ne!(current["artifact"], original["artifact"]);
        assert_ne!(current["revision"], original["revision"]);
    }
    run(
        &[
            "derive",
            root,
            "--revision",
            original["revision"].as_str().unwrap(),
        ],
        false,
    );
}
