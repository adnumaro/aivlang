//! A runner controls task assignment and receives either a whole checked
//! candidate or one diagnostic. Authors supply only the proposed body.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::{fs, path::Path};

const POLICY: &str = "entry='app'
[modules.app]
exports=['main','add']
imports=['aiv/console']
grants=['Print']
[modules.other]
exports=['value']
";
const APP: &str = "hidden = \"λ\"\r\nmain = 42\r\nadd n = n + 12345\r\n";
const OTHER: &str = "value = 6";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), POLICY).unwrap();
    fs::write(root.join("src/app.aivl"), APP).unwrap();
    fs::write(root.join("src/other.aivl"), OTHER).unwrap();
    dir
}

fn run(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn success(out: &Output) -> Value {
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn rejected(out: Output, code: &str) -> Value {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["ok"], false);
    assert_eq!(err["code"], code, "{err}");
    err
}

fn ticket(root: &Path, op: &str) -> Value {
    success(&run(root, &["ticket", op], ""))
}

fn propose(base: &Value, op: &str, body: &str) -> Value {
    json!({"operation":op,"base":base,"body":body})
}

fn compose(root: &Path, allow: &[&str], batch: Value) -> Output {
    let mut args = vec!["compose", "."];
    for op in allow {
        args.extend(["--allow", op]);
    }
    run(root, &args, &batch.to_string())
}

fn unchanged(root: &Path) {
    assert_eq!(fs::read_to_string(root.join("aiv.toml")).unwrap(), POLICY);
    assert_eq!(fs::read_to_string(root.join("src/app.aivl")).unwrap(), APP);
    assert_eq!(
        fs::read_to_string(root.join("src/other.aivl")).unwrap(),
        OTHER
    );
    assert!(!root.join("build").exists());
}

#[test]
fn tickets_bind_the_checked_project_to_the_compiler_card() {
    let dir = project();
    let root = dir.path();
    let card = success(&run(root, &["teach", "app.main", "--json"], ""));
    let issued = ticket(root, "app.main");
    let base = issued["base"].as_str().unwrap();
    assert_eq!(base.len(), 64);
    assert!(
        base.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_eq!(
        issued,
        json!({"operation":"app.main","base":base,
        "version":env!("CARGO_PKG_VERSION"),"markdown":card["markdown"]})
    );
    assert!(!issued["markdown"].as_str().unwrap().contains("hidden"));
    assert_eq!(ticket(project().path(), "other.value")["base"], base);
    rejected(run(root, &["ticket", "app.hidden"], ""), "C002");
    unchanged(root);

    fs::write(root.join("src/other.aivl"), OTHER.replace("6", "6 + True")).unwrap();
    rejected(run(root, &["ticket", "app.add"], ""), "T001");
}

// Only for old editions. No header of the one syntax states a result.
#[test]
fn gone_a_header_without_its_result_type_gets_no_ticket() {
    let dir = project();
    let root = dir.path();
    let source = "pub pure main() { 42 }\r\npub pure add(n: Int) -> Int { n + 12345 }\r\n";
    fs::write(root.join("src/app.aivl"), source).unwrap();
    rejected(run(root, &["ticket", "app.main"], ""), "C003");
}

#[test]
fn same_module_edits_preserve_surrounding_bytes_in_either_order() {
    let dir = project();
    let root = dir.path();
    let base = &ticket(root, "app.main")["base"];
    let body = "case \"β }\"\n  \"\" -> 1\n  _ -> add(12)";
    let main = propose(base, "app.main", body);
    let add = propose(base, "app.add", "n");
    let first = compose(root, &["app.main", "app.add"], json!([main, add]));
    let expected = APP
        .replace("42", body)
        .replace("add n = n + 12345", "add n Int = n");
    assert_eq!(
        success(&first),
        json!({"ok":true,"base":base,"modules":{"app":expected}})
    );
    let second = compose(root, &["app.add", "app.main"], json!([add, main]));
    assert_eq!(first.stdout, second.stdout);
    unchanged(root);
}

#[test]
fn stale_manifest_unrelated_source_and_mixed_bases_abort_the_batch() {
    let dir = project();
    let root = dir.path();
    let old = &ticket(root, "app.main")["base"];
    let main = propose(old, "app.main", "1");
    fs::write(root.join("aiv.toml"), format!("{POLICY}# revised\n")).unwrap();
    rejected(compose(root, &["app.main"], json!([main])), "C006");

    fs::write(root.join("aiv.toml"), POLICY).unwrap();
    fs::write(root.join("src/other.aivl"), format!("{OTHER}\n")).unwrap();
    rejected(compose(root, &["app.main"], json!([main])), "C006");
    let current = &ticket(root, "app.add")["base"];
    let add = propose(current, "app.add", "n");
    rejected(
        compose(root, &["app.add", "app.main"], json!([add, main])),
        "C006",
    );
}

#[test]
fn only_exact_distinct_assignments_and_strict_objects_are_accepted() {
    let dir = project();
    let root = dir.path();
    let base = &ticket(root, "app.main")["base"];
    let main = propose(base, "app.main", "1");
    let extra = propose(base, "other.value", "2");
    for allow in [
        &[][..],
        &["app.add"],
        &["app.main", "app.add"],
        &["app.main", "app.main"],
    ] {
        rejected(compose(root, allow, json!([main])), "C007");
    }
    for batch in [
        json!([]),
        json!([main, main]),
        json!([main, extra]),
        json!([["app.main", base, "1"]]),
        json!([{"operation":"app.main","base":base}]),
        json!([{"operation":"app.main","base":base,"body":1}]),
    ] {
        rejected(compose(root, &["app.main"], batch), "C007");
    }
    for field in ["path", "policy", "ok"] {
        let mut forged = main.clone();
        forged[field] = json!(true);
        rejected(compose(root, &["app.main"], json!([forged])), "C007");
    }
    for payload in [
        "{",
        "[] []",
        r#"[{"operation":"app.main","base":"a","body":"1","body":"2"}]"#,
    ] {
        rejected(
            run(root, &["compose", "--allow", "app.main"], payload),
            "C007",
        );
    }
    unchanged(root);
}

#[test]
fn no_partial_output_on_failed_typing_authority_or_body_escape() {
    let dir = project();
    let root = dir.path();
    let base = &ticket(root, "app.main")["base"];
    let add = propose(base, "app.add", "n + 1");
    for (body, code) in [
        ("True", "C008"),
        ("1 + True", "T001"),
        (" ", "C004"),
        ("let _ = print(\"8\")\n8", "E201"),
        ("1\nrogue = 3", "C004"),
        ("1 } fn rogue() -> Int { 3", "C004"),
    ] {
        let bad = propose(base, "app.main", body);
        rejected(
            compose(root, &["app.add", "app.main"], json!([add, bad])),
            code,
        );
    }
    let hidden = propose(base, "app.hidden", "1");
    rejected(compose(root, &["app.hidden"], json!([hidden])), "C002");
    unchanged(root);
}

#[test]
fn reachable_effects_must_hold_both_alone_and_together() {
    let dir = project();
    let root = dir.path();
    let commands = "main!Print = print(\"1\")
add n!Print = print(n)";
    fs::write(root.join("src/app.aivl"), commands).unwrap();
    let base = &ticket(root, "app.main")["base"];
    let main = propose(base, "app.main", "add(\"1\")");
    let add = propose(base, "app.add", "let _ = main()\n\"2\"");
    success(&compose(root, &["app.main"], json!([main])));
    success(&compose(root, &["app.add"], json!([add])));
    // Both authors delegate printing to the other, leaving no reachable print.
    let both = ["app.main", "app.add"];
    rejected(compose(root, &both, json!([main, add])), "C005");

    // The pair would pass together. Changing main alone would drop printing.
    fs::write(
        root.join("src/app.aivl"),
        commands.replace(
            "add n!Print = print(n)",
            "add n String!Print =\n  let _ = main()\n  \"2\"",
        ),
    )
    .unwrap();
    let base = &ticket(root, "app.main")["base"];
    let main = propose(base, "app.main", "add(\"1\")");
    let add = propose(base, "app.add", "print(n)");
    rejected(compose(root, &both, json!([main, add])), "C005");
}

#[test]
fn a_transition_and_an_ordinary_operation_share_one_checked_base() {
    let dir = project();
    let root = dir.path();
    let policy = "entry='app'
[modules.app]
exports=['main','add']
[modules.other]
exports=['step']
[transitions.\"other.step\"]
balances=['free','held']
inputs=['qty']";
    fs::write(root.join("aiv.toml"), policy).unwrap();
    let file = root.join("src/other.aivl");
    fs::write(&file, "").unwrap();
    rejected(run(root, &["ticket", "other.step"], ""), "R009");
    let original = "move qty by 1 invalid 10 short 11\n1: free -> held";
    fs::write(&file, original).unwrap();
    let issued = ticket(root, "other.step");
    assert!(
        issued["markdown"]
            .as_str()
            .unwrap()
            .contains("Balances: free, held")
    );
    let base = &issued["base"];
    let clauses = original.replace("11", "12");
    let step = propose(base, "other.step", &clauses);
    let main = propose(base, "app.main", "(8 + 1) * 2");
    let out = compose(root, &["app.main", "other.step"], json!([step, main]));
    assert_eq!(
        success(&out),
        json!({"ok":true,"base":base,
        "modules":{"app":APP.replace("42", "(8 + 1) * 2"),"other":clauses}})
    );
    assert_eq!(fs::read_to_string(file).unwrap(), original);
}

#[test]
fn gleam_sidecar_controls_ticket_and_compose() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "entry='app'
[modules.app]
exports=['main','add']
grants=['Print']
[modules.app.effects]
main=['Print']
add=[]",
    )
    .unwrap();
    let source = "pub fn main() -> Int { echo 7 }\npub fn add(n: Int) -> Int { n }";
    fs::write(root.join("src/app.gleam"), source).unwrap();
    let issued = success(&run(root, &["ticket", "app.main", ".", "--gleam"], ""));
    assert!(issued["markdown"].as_str().unwrap().contains("Gleam"));
    let args = [
        "compose", "--gleam", "--allow", "app.add", "--allow", "app.main",
    ];
    let batch = |body| {
        json!([
            propose(&issued["base"], "app.add", "n + 1"),
            propose(&issued["base"], "app.main", body),
        ])
        .to_string()
    };
    let out = run(root, &args, &batch("echo 123"));
    assert_eq!(
        success(&out)["modules"]["app"],
        source
            .replace(" echo 7 ", "\necho 123\n")
            .replace(" n ", "\nn + 1\n")
    );
    let err = rejected(run(root, &args, &batch("7")), "C005");
    assert_eq!(err["file"], "src/app.gleam");
    assert_eq!(
        fs::read_to_string(root.join("src/app.gleam")).unwrap(),
        source
    );
}

#[test]
fn edits_cannot_specialize_an_untouched_public_function_through_mutual_recursion() {
    for profile in ["aivl", "gleam"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        let mut config =
            "entry='app'\n[modules.app]\nexports=['main','value','keep']\n".to_string();
        let mut source =
            "main = value(1)\nvalue n Int = n\nkeep x =\n  let _ = value(0)\n  x\n".to_string();
        let mut body = "case n\n  0 -> 0\n  _ -> keep(n)";
        let mut issue = vec!["ticket", "app.value"];
        let mut fill = vec!["fill", "app.value"];
        let mut merge = vec!["compose", "--allow", "app.value"];
        if profile == "gleam" {
            source = "pub fn main() -> Int { value(1) }\npub fn value(n: Int) -> Int { n }\npub fn keep(x) { value(0) x }".to_string();
            body = "case n { 0 -> 0 _ -> keep(n) }";
            config.push_str("[modules.app.effects]\nmain=[]\nvalue=[]\nkeep=[]\n");
            issue.push("--gleam");
            fill.push("--gleam");
            merge.push("--gleam");
        }
        fs::write(root.join("aiv.toml"), config).unwrap();
        fs::write(root.join(format!("src/app.{profile}")), source).unwrap();
        success(&run(root, &fill, "n + 1"));
        let base = success(&run(root, &issue, ""));
        let err = rejected(run(root, &fill, body), "C008");
        assert!(err["message"].as_str().unwrap().contains("app.keep"));
        let payload = json!([propose(&base["base"], "app.value", body)]);
        rejected(run(root, &merge, &payload.to_string()), "C008");
    }
}

#[test]
fn comment_only_replies_cannot_become_implicit_abort_bodies() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "entry='app'\n[modules.app]\nexports=['main']\ngrants=['Abort']",
    )
    .unwrap();
    fs::write(root.join("src/app.aivl"), "main!Abort = panic").unwrap();
    let proposed = "// TODO\n  // no code\n";
    let issued = ticket(root, "app.main");
    rejected(run(root, &["fill", "app.main"], proposed), "C004");
    rejected(
        compose(
            root,
            &["app.main"],
            json!([propose(&issued["base"], "app.main", proposed)]),
        ),
        "C004",
    );
}

#[test]
fn product_and_decision_drift_invalidate_tickets_without_expanding_author_context() {
    let dir = project();
    let root = dir.path();
    let original = ticket(root, "app.main");
    let submit = |prior: &Value| {
        compose(
            root,
            &["app.main"],
            json!([propose(&prior["base"], "app.main", "42")]),
        )
    };
    let spec = include_str!("../../../examples/review/product.toml");
    let product = root.join("product.toml");
    let evidence = root.join("decision.json");
    fs::write(&product, spec).unwrap();
    let one = ticket(root, "app.main");
    assert_eq!(one["markdown"], original["markdown"]);
    rejected(submit(&original), "C006");
    fs::write(&product, spec.replace("Only publish", "Never publish")).unwrap();
    rejected(submit(&one), "C006");
    let two = ticket(root, "app.main");
    fs::write(&evidence, r#"{"revision":"prior-private-evidence"}"#).unwrap();
    rejected(submit(&two), "C006");
    let three = ticket(root, "app.main");
    assert_eq!(three["markdown"], original["markdown"]);
    assert!(!three.to_string().contains("prior-private-evidence"));
    success(&submit(&three));
    fs::write(&evidence, r#"{"revision":"later"}"#).unwrap();
    rejected(submit(&three), "C006");
    let four = ticket(root, "app.main");
    fs::remove_file(&evidence).unwrap();
    rejected(submit(&four), "C006");
    fs::write(&evidence, "null").unwrap();
    rejected(submit(&two), "D005");
    fs::remove_file(&evidence).unwrap();
    fs::write(&product, "incomplete").unwrap();
    rejected(submit(&two), "S001");
    unchanged(root);
}

#[test]
fn a_query_body_cannot_expand_its_view_or_follow_a_changed_selection() {
    let dir = tempfile::tempdir().unwrap();
    let created = run(dir.path(), &["new", "tasks", "--web"], "");
    assert!(created.status.success(), "{created:?}");
    let root = dir.path().join("tasks");
    let op = "task.estimate";
    let card = ticket(&root, op);
    let submit = |body: &str| compose(&root, &[op], json!([propose(&card["base"], op, body)]));
    let body = "task.effort == 0 -> Error(InvalidCapacity(\"effort\"))\n_ -> Ok(Plan(days: 1, completed: False))";
    let ok = success(&submit(body));
    assert_eq!(ok["modules"].as_object().unwrap().len(), 1);
    assert!(
        ok["modules"]["task"]
            .as_str()
            .unwrap()
            .contains("task Summary")
    );
    let wider = body.replace("task.effort == 0", "task.title == \"\"");
    rejected(submit(&wider), "T001");

    let manifest = root.join("aiv.toml");
    let data = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        data.replace("[\"effort\",", "[\"title\", \"effort\","),
    )
    .unwrap();
    rejected(submit(&wider), "C006");
    let fresh = ticket(&root, op);
    success(&compose(
        &root,
        &[op],
        json!([propose(&fresh["base"], op, &wider)]),
    ));
}
