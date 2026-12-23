//! Error constructs a Result. Its payload can itself be a qualified Error constructor.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const MAIN: &str = include_str!("../../../examples/errors/src/main.aivl");

fn project(source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        include_str!("../../../examples/errors/aiv.toml"),
    )
    .unwrap();
    fs::write(
        dir.path().join("src/domain.aivl"),
        include_str!("../../../examples/errors/src/domain.aivl"),
    )
    .unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    dir
}

fn kit(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.current_dir(dir.path()).env("ERL_FLAGS", "+S 1");
    cmd
}

#[test]
fn an_error_is_a_typed_value_and_execution_continues() {
    let dir = project(MAIN);
    let out = kit(&dir)
        .args(["describe", "main.username", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let info: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(info["inferred"]["returns"], "Result(String, SignupError)");
    assert_eq!(info["inferred"]["effects"], json!([]));

    let out = kit(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        out.stdout,
        b"Choose a username.\nUsername is reserved.\nWelcome, Ada!\n"
    );
    assert!(out.stderr.is_empty(), "{out:?}");
}

#[test]
fn a_list_payload_preserves_its_elements() {
    let dir = project(
        r#"main!Print = case username("")
  Error([1, 2]) -> print("both")
  _ -> print("unexpected")
username name =
  name == "" -> Error([1, 2])
  _ -> Ok(name)"#,
    );
    let out = kit(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"both\n");
}

fn reject(before: &str, after: &str, code: &str) -> Value {
    let source = MAIN.replacen(before, after, 1);
    assert_ne!(source, MAIN);
    let dir = project(&source);
    let out = kit(&dir).args(["check", "--json"]).output().unwrap();
    assert!(!out.status.success(), "{source} {out:?}");
    let diagnostic: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(diagnostic["code"], code, "{source} {diagnostic}");
    diagnostic
}

#[test]
fn error_payloads_and_fields_must_match_the_domain_type() {
    reject("Error(Missing)", r#"Error("missing")"#, "T001");
    reject("Error(Missing)", "Error(404)", "T001");
    reject(r#""reserved""#, "403", "T001");
}

#[test]
fn rendering_requires_success_and_every_error_constructor() {
    for (pattern, missing) in [
        ("Ok(name)", "\n  Ok(_) -> ?"),
        ("Error(Missing)", "\n  Error(Missing) -> ?"),
        (
            "Error(domain.Error(",
            "\n  Error(domain.Error(field, reason)) -> ?",
        ),
    ] {
        let arm = MAIN
            .lines()
            .find(|line| line.trim_start().starts_with(pattern))
            .unwrap();
        let diagnostic = reject(arm, "", "T001");
        let message = diagnostic["message"].as_str().unwrap();
        assert!(message.contains("This case lacks rows"), "{message}");
        assert!(message.contains(missing), "{message}");
    }
}

#[test]
fn throwing_is_not_an_error_value_and_aborting_requires_authority() {
    reject("Error(Missing)", "throw Missing", "P003");
    reject("Error(Missing)", "panic", "E301");
}

#[test]
fn replay_nine_domain_error_edits() {
    let root = std::path::Path::new("../../bench/errors");
    let probe = fs::read_to_string(root.join("probe.aivl")).unwrap();
    let enc = tiktoken_rs::o200k_base_singleton();
    let tokens = |s: &str| enc.encode_ordinary(s).len();
    for arm in ["sigil", "value", "positional"] {
        let brief = fs::read_to_string(root.join(format!("{arm}.brief.txt"))).unwrap();
        let initial = brief.split_once("Existing operation\n\n").unwrap().1;
        let old = project(&format!(
            "main!Print = case username(\"root\") {{ Ok(s) -> ~p(s) Error(_) -> ~p\"error\" }}\n{initial}"
        ));
        let out = kit(&old).arg("run").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"root\n");
        for i in 1..=3 {
            let answer = fs::read_to_string(root.join(format!("{arm}{i}.txt"))).unwrap();
            let prediction = fs::read_to_string(root.join(format!("{arm}{i}.prediction"))).unwrap();
            let predicts = prediction.trim() == r#"Ok("root")"#;
            eprintln!(
                "{arm}{i} prediction={predicts} tokens={}+{}+{} total={}",
                tokens(&brief),
                tokens(&prediction),
                tokens(&answer),
                tokens(&brief) + tokens(&prediction) + tokens(&answer)
            );
            assert_eq!(answer.lines().next(), Some("username name ="));
            assert!(
                answer
                    .lines()
                    .skip(1)
                    .all(|s| s.is_empty() || s.starts_with(' '))
            );
            assert_eq!(answer.contains("~e("), arm != "value");
            let candidate = project(&format!("{probe}\n{answer}"));
            let out = kit(&candidate).arg("run").output().unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(out.stdout, b"pass\n");
            assert!(out.stderr.is_empty());
        }
    }
}

#[test]
fn payloads_keep_arity_and_names_so_equal_types_are_never_swapped() {
    const NAMED: &str = r#"domain.Error(field: "Username", reason: "reserved")"#;
    for (payload, code) in [
        (r#"domain.Error("Username")"#, "P009"),
        (r#"domain.Error(field: "Username")"#, "P009"),
        (r#"domain.Error("Username","reserved")"#, "P009"),
        (r#"domain.Error "Username" "reserved""#, "P009"),
    ] {
        reject(NAMED, payload, code);
    }
    let turned = MAIN.replace(
        NAMED,
        r#"domain.Error(reason: "reserved", field: "Username")"#,
    );
    assert_ne!(turned, MAIN);
    let out = kit(&project(&turned)).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        out.stdout,
        b"Choose a username.\nUsername is reserved.\nWelcome, Ada!\n"
    );
}
