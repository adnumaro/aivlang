//! A contract fixes nominal inputs independently of the body and its callers.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const POLICY: &str = r#"edition = 3
entry = "main"
[modules.main]
exports = ["main", "allowed"]
imports = ["domain"]
[modules."domain"]
exports = []
"#;
const INPUTS: &str = r#"[inputs]
"main.allowed" = ["chapter:domain.Chapter", "policy:domain.Policy"]
"#;
const DOMAIN: &str = r#"pub type Chapter { Chapter(limit: Int) }
pub type Policy { Policy(limit: Int) }
pub type Box(a) { Box(value: a) }
pub type Scalar = Int
pub type Alias = Chapter"#;
const UNUSED: &str = "main = 0\nallowed chapter policy = true";
const READ: &str = "main = 0\nallowed chapter policy = chapter.limit >= policy.limit";

fn project(source: &str, config: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.aivl"), source).unwrap();
    fs::write(root.join("src/domain.aivl"), DOMAIN).unwrap();
    fs::write(root.join("aiv.toml"), config).unwrap();
    dir
}

fn ask(dir: &TempDir, args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir.path())
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{args:?} {output:?}");
    let report: Value = if success {
        serde_json::from_slice(&output.stdout).unwrap()
    } else {
        assert!(output.stdout.is_empty(), "{output:?}");
        serde_json::from_slice(&output.stderr).unwrap()
    };
    assert_eq!(report["ok"], success, "{report}");
    report
}

#[track_caller]
fn reject(source: &str, config: &str, code: &str) {
    let report = ask(&project(source, config), &["check"], false);
    assert_eq!(report["code"], code, "{source}\n{config}\n{report}");
}

#[test]
fn contract_supplies_the_same_signature_as_full_annotations() {
    let explicit = READ.replace(
        "chapter policy",
        "chapter:domain.Chapter policy:domain.Policy",
    );
    let describe = |source: &str, config: &str| {
        ask(
            &project(source, config),
            &["describe", "main.allowed"],
            true,
        )["inferred"]
            .clone()
    };
    let baseline = describe(&explicit, POLICY);
    assert_eq!(
        baseline["params"],
        json!(["chapter:domain.Chapter", "policy:domain.Policy"])
    );
    assert_eq!(baseline["returns"], "Bool");
    for source in [
        READ,
        UNUSED,
        &explicit,
        &explicit.replace(":domain.Policy", ""),
    ] {
        assert_eq!(
            describe(source, &format!("{POLICY}{INPUTS}")),
            baseline,
            "{source}"
        );
    }
    // Neither field labels nor the existence of an authorized import choose a receiver.
    reject(READ, POLICY, "T001");
}

#[test]
fn identical_fields_do_not_make_unused_inputs_interchangeable() {
    let config = format!("{POLICY}{INPUTS}");
    let source = UNUSED.replace(
        "main = 0",
        "main = allowed(domain.Chapter(1), domain.Policy(2))",
    );
    ask(&project(&source, &config), &["check"], true);
    reject(
        &source.replace("domain.Chapter(1)", "domain.Policy(1)"),
        &config,
        "T001",
    );
    reject(
        &source.replace("domain.Policy(2)", "domain.Chapter(2)"),
        &config,
        "T001",
    );
    for params in ["chapter:domain.Policy policy", "chapter policy:Int"] {
        reject(&UNUSED.replace("chapter policy", params), &config, "D002");
    }
}

#[test]
fn input_order_arity_and_operation_identity_are_fixed() {
    for entries in [
        r#""main.allowed" = ["chapter:domain.Chapter", "chapter:domain.Policy"]"#,
        r#""main.allowed" = ["policy:domain.Policy", "chapter:domain.Chapter"]"#,
        r#""main.allowed" = ["chapter:domain.Chapter"]"#,
        r#""main.allowed" = ["chapter:domain.Chapter", "policy:domain.Policy", "other:domain.Policy"]"#,
        r#""main.removed" = ["chapter:domain.Chapter"]"#,
        r#""missing.allowed" = ["chapter:domain.Chapter"]"#,
    ] {
        reject(UNUSED, &format!("{POLICY}[inputs]\n{entries}"), "D002");
    }
    let config = format!("{POLICY}{INPUTS}");
    for params in [
        "policy chapter",
        "chapter renamed",
        "chapter",
        "chapter policy other",
    ] {
        reject(&UNUSED.replace("chapter policy", params), &config, "D002");
    }
}

#[test]
fn changing_the_declaration_style_cannot_drop_the_contract() {
    let source = "pub pure main() { 0 }\npub pure allowed(chapter, policy) { True }";
    ask(&project(source, POLICY), &["check"], true);
    reject(source, &format!("{POLICY}{INPUTS}"), "D002");
}

#[test]
fn only_concrete_nominal_inputs_can_be_bound() {
    for (name, code) in [
        ("Scalar", "D002"),
        ("Alias", "D002"),
        ("Box(Int)", "D002"),
        ("Box", "T001"),
    ] {
        let inputs = INPUTS.replace("domain.Chapter", &format!("domain.{name}"));
        reject(UNUSED, &format!("{POLICY}{inputs}"), code);
    }
}

#[test]
fn a_contract_can_select_a_nested_import_but_cannot_grant_it() {
    let config = format!("{POLICY}{INPUTS}");
    reject(
        UNUSED,
        &config.replace("edition = 3", "edition = 2"),
        "D002",
    );
    reject(
        UNUSED,
        &config.replace("imports = [\"domain\"]", "imports = []"),
        "A002",
    );
    let dir = project(READ, &config.replace("domain", "model/domain"));
    let src = dir.path().join("src");
    fs::create_dir(src.join("model")).unwrap();
    fs::rename(src.join("domain.aivl"), src.join("model/domain.aivl")).unwrap();
    let card = ask(&dir, &["teach", "main.allowed"], true);
    let text = card["markdown"].as_str().unwrap();
    assert!(
        text.contains("chapter.limit:Int") && text.contains("policy.limit:Int"),
        "{card}"
    );
}
