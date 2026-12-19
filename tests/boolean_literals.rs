//! Lowercase Boolean literals belong to equation expressions and patterns.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

fn project(edition: u8, source: &str, policy: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\n{policy}\n"),
    )
    .unwrap();
    dir
}

fn signatures(dir: &TempDir) -> Value {
    let out = Command::new(KIT)
        .current_dir(dir.path())
        .args(["context", "main", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    report["local"].clone()
}

fn reject(dir: &TempDir, code: &str) -> Value {
    let out = Command::new(KIT)
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{d}");
    d
}

#[test]
fn expressions_patterns_guards_and_json_keys_run_on_beam() {
    let source = r#"main r =
  let enabled = r@enabled(false)
  #{ok:true, active:enabled && !false, visible:r@visible(true),
    label:label(enabled), guard:guarded(enabled), true:r@true, false:r@false}
label flag = case flag { true -> "true" false -> "false" }
guarded flag = case flag { value if value == true -> False _ -> true }"#;
    let dir = project(3, source, "imports=['aiv/json']");
    let mut child = Command::new(KIT)
        .current_dir(dir.path())
        .arg("run")
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = br#"{"enabled":true,"visible":false,"true":1,"false":"value"}
{"enabled":"true","visible":0}
"#;
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let rows: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        rows,
        vec![
            json!({"ok":true,"active":true,"visible":false,"label":"true","guard":false,
                "true":1,"false":"value"}),
            json!({"ok":true,"active":false,"visible":true,"label":"false","guard":true,
                "true":null,"false":null}),
        ]
    );
}

#[test]
fn parameters_and_function_calls_keep_their_types() {
    let source = "main = true(f(2))
f true = true
true n = n + 1
choose false =
  false -> 1
  _ -> 0";
    let local = signatures(&project(3, source, ""));
    assert_eq!(local["main.f"]["signature"], "fn(a) -> a");
    assert_eq!(local["main.choose"]["signature"], "fn(Bool) -> Int");
    assert_eq!(local["main.true"]["signature"], "fn(Int) -> Int");
    assert_eq!(local["main.main"]["signature"], "fn() -> Int");

    let local = signatures(&project(3, "main = true()\ntrue = 42", ""));
    assert_eq!(local["main.true"]["signature"], "fn() -> Int");
    assert_eq!(local["main.main"]["signature"], "fn() -> Int");
}

#[test]
fn pattern_aliases_and_nested_let_types_keep_their_names() {
    let source = "main = case 3 { _ as true -> true }
identity values = { let items:List(true) = values items }";
    let local = signatures(&project(3, source, ""));
    assert_eq!(local["main.main"]["signature"], "fn() -> Int");
    assert_eq!(
        local["main.identity"]["signature"],
        "fn(List(true)) -> List(true)"
    );
}

#[test]
fn qualified_module_and_function_names_remain_identifiers() {
    let policy = "imports=['true']\ncalls=['true.false']\n[modules.true]\nexports=['false']";
    let dir = project(3, r#"main = true.false("ok")"#, policy);
    fs::write(dir.path().join("src/true.aivl"), "false text:String = text").unwrap();
    assert_eq!(signatures(&dir)["main.main"]["signature"], "fn() -> String");
}

#[test]
fn decisions_reject_literal_and_repeated_conditions_after_normalization() {
    for guard in ["true", "((false))"] {
        let source = format!("main =\n  {guard} -> 1\n  _ -> 0");
        let d = reject(&project(3, &source, ""), "P003");
        assert_eq!(d["line"], 2);
        assert!(d["message"].as_str().unwrap().contains("literal Boolean"));
    }
    for (a, b) in [("true", "True"), ("False", "false")] {
        let source = format!("main =\n  1 < 2 && {a} -> 1\n  1 < 2 && {b} -> 2\n  _ -> 0");
        let d = reject(&project(3, &source, ""), "P003");
        assert_eq!(d["line"], 3);
        assert!(d["message"].as_str().unwrap().contains("Repeated"));
    }
}

#[test]
fn literals_require_bool_in_expressions_and_patterns() {
    for (source, column) in [
        ("main = 3 + false", 12),
        ("main = case 3 { true -> 1 false -> 0 }", 17),
    ] {
        let d = reject(&project(3, source, ""), "T001");
        assert_eq!(d["column"], column);
        let message = d["message"].as_str().unwrap();
        assert!(message.contains("Int") && message.contains("Bool"), "{d}");
    }
}

#[test]
fn unreachable_branches_still_need_declared_and_granted_effects() {
    let body = r#"case false { true -> console.println("no") false -> Nil }"#;
    let source = format!("main!Print = {body}");
    let d = reject(&project(3, &source, "imports=['aiv/console']"), "E301");
    assert_eq!(d["column"], 35);
    let source = format!("main = {body}");
    let policy = "imports=['aiv/console']\ngrants=['Print']";
    let d = reject(&project(3, &source, policy), "E201");
    assert_eq!(d["column"], 29);
}

#[test]
fn legacy_names_keep_pipeline_and_string_binding_semantics() {
    let source = r#"main = 41 |> true
true n = n + 1
suffix s = case s { "ok" <> false -> false _ -> "" }
extract s!Abort = { let assert "ok" <> false = s false }"#;
    let local = signatures(&project(3, source, "grants=['Abort']"));
    assert_eq!(local["main.main"]["signature"], "fn() -> Int");
    for key in ["main.suffix", "main.extract"] {
        assert_eq!(local[key]["signature"], "fn(String) -> String");
    }
    reject(&project(3, "main = true\ntrue = 42", ""), "E203");
    let local = signatures(&project(3, "main =\n  let x = true\n  (x)", ""));
    assert_eq!(local["main.main"]["signature"], "fn() -> Bool");
}

#[test]
fn ordinary_modules_keep_their_original_name_resolution() {
    for edition in [1, 2, 3] {
        let source = "pure f(true) { true }\npub pure main() { f(1) }";
        let local = signatures(&project(edition, source, ""));
        assert_eq!(local["main.f"]["signature"], "fn(a) -> a");
        let dir = project(edition, "pub pure main() { false }", "");
        let d = reject(&dir, "T001");
        assert!(d["message"].as_str().unwrap().contains("Unknown variable"));
    }
}
