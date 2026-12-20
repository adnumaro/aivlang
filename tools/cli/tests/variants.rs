//! Exercise private variant declarations through the edition 3 project interface.
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SIGNAL: &str = "Signal = Idle | Sample(String, Int) | End";

fn project(source: &str, policy: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition=3\nentry='main'\n[modules.main]\nexports=['main']\n{policy}\n"),
    )
    .unwrap();
    dir
}

fn check(dir: &TempDir, code: Option<&str>) -> Value {
    let out = Command::new(KIT)
        .args(["inspect", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), code.is_none(), "{out:?}");
    let result: Value = serde_json::from_slice(if code.is_some() {
        &out.stderr
    } else {
        &out.stdout
    })
    .unwrap();
    if let Some(expected) = code {
        assert_eq!(result["code"], expected, "{result}");
    }
    result
}

#[test]
fn constructors_and_patterns_run_on_beam() {
    let dir = project(
        &format!(
            r#"{SIGNAL}
main!Print = console.println(label(Sample("ok", 1)))
label signal:Signal = case signal {{
  Idle -> "idle"
  Sample(name, _) -> name
  End -> "end"
}}
"#
        ),
        "imports=['aiv/console']\ngrants=['Print']",
    );
    let info = check(&dir, None);
    assert_eq!(info["effects"].as_object().unwrap().len(), 2);
    let out = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"ok\n");
}

#[test]
fn continuations_accept_closed_nested_and_qualified_types() {
    for declaration in [
        "Batch =\n  | Empty\n  | Rows(List(json.Value),List(String))",
        "Batch = Empty\r\n  Rows(List(json.Value), List(String))",
        "Batch =\n  Empty\n  | Rows(\n    List(json.Value), List(String)\n  )",
    ] {
        let source = format!(
            "{declaration}\nmain = size(Rows([], []))\nsize batch = case batch {{ Empty -> 0 Rows(_, _) -> 1 }}"
        );
        check(&project(&source, "imports=['aiv/json']"), None);
    }
    let source = "Signal = Idle\n  | Sample(json.Value)\nmain = 1";
    let err = check(&project(source, ""), Some("T001"));
    assert_eq!(err["line"], 2);
    assert_eq!(err["column"], 12);
}

#[test]
fn core_checks_exhaustiveness_and_constructor_fields() {
    for body in [
        "main = score(Idle)\nscore signal:Signal = case signal { Idle -> 0 Sample(_, x) -> x }",
        "main = drop(Sample(1, 2))\ndrop _value:Signal = 0",
        "main = drop(Sample(\"name\"))\ndrop _value:Signal = 0",
        "main = drop(Idle)\ndrop _value:Int = 0",
        "main = Idle",
        "Payload = Data(NoSuchType)\nmain = 0",
        "Payload = Data(Int) | Data(String)\nmain = 0",
        "Signal = Other\nmain = 0",
        "Payload = Data(List(Int, Int))\nmain = 0",
    ] {
        check(&project(&format!("{SIGNAL}\n{body}"), ""), Some("T001"));
    }
}

#[test]
fn variants_are_private_across_modules_and_cannot_be_exported() {
    let dir = project(
        "main = signals.score()",
        "imports=['signals']\ncalls=['signals.score']\n[modules.signals]\nexports=['score']",
    );
    fs::write(
        dir.path().join("src/signals.aivl"),
        format!("{SIGNAL}\nscore = 1"),
    )
    .unwrap();
    check(&dir, None);
    for source in ["main = signals.Idle", "main value:signals.Signal = 1"] {
        fs::write(dir.path().join("src/main.aivl"), source).unwrap();
        check(&dir, Some("T001"));
    }
    fs::write(dir.path().join("src/main.aivl"), "main = signals.score()").unwrap();
    let policy = dir.path().join("aiv.toml");
    let text = fs::read_to_string(&policy).unwrap();
    fs::write(&policy, text.replace("['score']", "['score','Idle']")).unwrap();
    check(&dir, Some("A006"));
}

#[test]
fn malformed_rows_and_injected_declarations_are_rejected() {
    for bad in [
        "Signal",
        "Signal(a) = Idle",
        "Signal =",
        "Signal = | Idle",
        "Signal = Idle |",
        "Signal = Idle | | End",
        "Signal = Idle End",
        "Signal = Idle\n  |",
        "Signal = Idle\n  | | End",
        "Signal = idle",
        "Signal = Sample()",
        "Signal = Sample(a)",
        "Signal = Sample(Int,)",
        "Signal = Sample(List())",
        "Signal = Sample(List(String)",
        "Signal = Sample(json.value)",
        "Signal = Sample(label: String)",
        "Signal = Sample(Int String)",
        "Signal = True | False",
        "Signal = Idle } pub fn hidden() { 1",
        "Signal = Idle\n  pub fn hidden() { 1 }",
        "Signal = Idle\n  Other = Hidden",
        "Signal = Idle | hidden = 1",
        "Signal = Idle } type Other { Hidden",
        "Signal = Sample(Int) } import other type Other { Hidden",
    ] {
        check(&project(&format!("{bad}\nmain = 1"), ""), Some("P003"));
    }
    let source = "Signal = Idle\r\n  | Sample(Int,)\r\nmain = 1";
    let err = check(&project(source, ""), Some("P003"));
    assert_eq!(err["line"], 2);
    assert_eq!(err["column"], 16);
}
