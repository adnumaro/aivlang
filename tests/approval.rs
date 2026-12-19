//! Public record inputs have nominal identity. Only the result is inferred.
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const PROGRAM: &str = include_str!("../examples/approval/src/main.aivl");
const DOMAIN: &str = include_str!("../examples/approval/src/domain.aivl");

fn candidate(source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        include_str!("../examples/approval/aiv.toml"),
    )
    .unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("src/domain.aivl"),
        format!(
            "{DOMAIN}
pub type OtherPolicy {{ OtherPolicy(minimum: Int) }}
pub type ViewerId {{ ViewerId(String) }}
pub type OtherChapter {{ OtherChapter(approvers: List(ApproverId)) }}"
        ),
    )
    .unwrap();
    dir
}

fn kit(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.current_dir(dir.path()).env("ERL_FLAGS", "+S 1");
    cmd
}

#[test]
fn approval_rule_accepts_distinct_ids_and_rejects_duplicate_votes() {
    for (id, expected) in [("b", "allowed\n"), ("a", "denied\n")] {
        let source = PROGRAM.replace("\"b\"", &format!("\"{id}\""));
        let dir = candidate(&source);
        let out = kit(&dir).arg("run").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, expected.as_bytes());
    }
}

fn rejected(before: &str, after: &str) {
    let source = PROGRAM.replacen(before, after, 1);
    assert_ne!(source, PROGRAM);
    let dir = candidate(&source);
    let out = kit(&dir).args(["check", "--json"]).output().unwrap();
    assert!(!out.status.success(), "{before} => {after}: {out:?}");
    let info: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(info["code"], "T001", "{before} => {after}: {info}");
}

#[test]
fn nominal_inputs_cannot_be_substituted_by_identical_shapes() {
    rejected("domain.Policy(", "domain.OtherPolicy(");
    rejected("domain.Chapter(", "domain.OtherChapter(");
    rejected("domain.ApproverId(", "domain.ViewerId(");
    rejected("allowed(chapter, policy)", "allowed(policy, chapter)");
}

#[test]
fn malformed_fields_do_not_coerce_or_default() {
    for (before, after) in [
        ("minimum: 2", r#"minimum: "2""#),
        ("minimum: 2", "minimum: 2.0"),
        ("minimum: 2", "minimum: Nil"),
        ("minimum: 2", ""),
        ("minimum: 2", "limit: 2"),
        ("minimum: 2", "minimum: 2, extra: 1"),
        ("minimum: 2", "minimum: 2, minimum: 3"),
        ("[a, a, b]", "[1, 1, 2]"),
        ("[a, a, b]", r#"["a", "a", "b"]"#),
        ("[a, a, b]", r#"[a, "b"]"#),
        ("policy.minimum", "true"),
    ] {
        rejected(before, after);
    }
}

#[test]
fn missing_contract_requires_the_original_nominal_annotations() {
    let dir = candidate(PROGRAM);
    let path = dir.path().join("aiv.toml");
    let config = fs::read_to_string(&path).unwrap();
    fs::write(&path, config.split_once("[inputs]").unwrap().0).unwrap();
    let out = kit(&dir).args(["check", "--json"]).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "T001"
    );
    let partial = PROGRAM.replace(
        "allowed chapter policy =",
        "allowed chapter policy:domain.Policy =",
    );
    fs::write(dir.path().join("src/main.aivl"), partial).unwrap();
    let out = kit(&dir).args(["check", "--json"]).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "T001"
    );
    let annotated = PROGRAM.replace(
        "allowed chapter policy =",
        "allowed chapter:domain.Chapter policy:domain.Policy =",
    );
    fs::write(dir.path().join("src/main.aivl"), annotated).unwrap();
    let out = kit(&dir).arg("check").output().unwrap();
    assert!(out.status.success(), "{out:?}");
}
