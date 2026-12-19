//! Edition 3 sigils preserve source, effect checks and evaluation order.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";
const TRACE: &str = "imports=['aiv/observe']\ngrants=['Trace']";
const BOTH: &str = "imports=['aiv/console','aiv/observe']\ngrants=['Print','Trace']";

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

fn cli(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.current_dir(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .env_remove("AIV_TRACE");
    cmd
}

fn reject(source: &str, policy: &str) -> Value {
    let dir = project(source, policy);
    let out = cli(&dir).args(["check", "--json"]).output().unwrap();
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{source}: {out:?}"
    );
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(d["code"].is_string(), "{source}: {d}");
    d
}

#[test]
fn print_interpolates_strings_and_keeps_the_written_source() {
    let source = r#"main!Print = {
  let name = "海"
  ~print"Hello $name!"
  ~print("Bye " <> name)
}"#;
    let dir = project(source, PRINT);
    let out = cli(&dir).args(["focus", "main.main"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let card: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(card["source"], source);
    let out = cli(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, "Hello 海!\nBye 海\n".as_bytes());
    assert!(out.stderr.is_empty(), "{out:?}");
}

#[test]
fn last_expression_sets_the_callers_result() {
    let source = r#"main!Print = last()
last!Print = { let s = "ok" ~print(s) }
keep!Print = { last() 42 }
wrapper!Print = keep()"#;
    let dir = project(source, PRINT);
    for (name, ty) in [
        ("main", "Nil"),
        ("last", "Nil"),
        ("keep", "Int"),
        ("wrapper", "Int"),
    ] {
        let out = cli(&dir)
            .args(["describe", &format!("main.{name}"), "--json"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let info: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(info["inferred"]["returns"], ty);
        assert_eq!(info["inferred"]["effects"], json!(["Print"]));
    }
    for bad in [
        r#"main!Print = ~print("text") + 1"#,
        r#"main!Print = case true { true -> ~print"ok" false -> false }"#,
    ] {
        assert_eq!(reject(bad, PRINT)["code"], "T001");
    }
}

#[test]
fn error_is_pure_and_both_forms_match_the_builtin_result() {
    let dir = project(r#"main = ~error"missing""#, "");
    let out = cli(&dir).args(["inspect", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["effects"]["main.main"], json!([]));

    let source = r#"main!Print = ~print(render(~error"missing") <> suffix(~error(2 + 3)))
render result:Result(String, String) = case result {
  Error(e) -> e
  Ok(value) -> value
}
suffix result:Result(String, Int) = case result {
  Error(5) -> "_entry"
  _ -> "_unexpected"
}"#;
    let dir = project(source, PRINT);
    let out = cli(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"missing_entry\n");
}

#[test]
fn print_and_error_do_not_bypass_type_checking() {
    for (source, policy) in [
        ("main!Print = ~print(42)", PRINT),
        (r#"main = 1 + ~error"missing""#, ""),
        ("main = take(~error(1))\ntake x:Result(Int, String) = x", ""),
    ] {
        assert_eq!(reject(source, policy)["code"], "T001", "{source}");
    }
}

#[test]
fn taps_evaluate_once_and_log_only_executed_sites_and_shapes() {
    let source = r#"main!Print,Trace = {
  ~print"λ"
  let value = ~trace(probe())
  let failed = failure()
  let passed = ~trace(Ok(value))
  case failed, passed {
    Error(e), Ok(v) if e == v && v == "secret" -> ~print"same"
    _, _ -> ~print(~trace("miss"))
  }
}
probe!Print = { ~print"once" "secret" }
failure!Trace = ~trace(~error"secret")"#;
    let dir = project(source, BOTH);
    let quiet = cli(&dir).arg("run").output().unwrap();
    assert!(quiet.status.success(), "{quiet:?}");
    assert_eq!(quiet.stdout, "λ\nonce\nsame\n".as_bytes());
    assert!(quiet.stderr.is_empty(), "{quiet:?}");

    let traced = cli(&dir).arg("run").env("AIV_TRACE", "1").output().unwrap();
    assert!(traced.status.success(), "{traced:?}");
    assert_eq!(traced.stdout, quiet.stdout);
    let stderr = String::from_utf8(traced.stderr).unwrap();
    assert!(!stderr.contains("secret"));
    let events: Vec<Value> = stderr
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let event = |function: &str, tap: &str, shape: &str| {
        let offset = source.find(tap).unwrap();
        json!({"event":"aiv_trace","site":format!("main.{function}@{offset}"),"shape":shape})
    };
    assert_eq!(
        events,
        vec![
            event("main", "~trace(probe())", "value"),
            event("failure", r#"~trace(~error"secret")"#, "error"),
            event("main", "~trace(Ok(value))", "ok"),
        ]
    );
}

#[test]
fn print_and_trace_need_an_import_a_grant_and_a_declared_effect() {
    for (expr, module, effect) in [
        (r#"~print"hello""#, "aiv/console", "Print"),
        (r#"~print("hello")"#, "aiv/console", "Print"),
        ("~trace(7)", "aiv/observe", "Trace"),
    ] {
        let source = format!("main!{effect} = {expr}");
        let grant = format!("grants=['{effect}']");
        let import = format!("imports=['{module}']");
        assert_eq!(reject(&source, &grant)["code"], "A002", "{source}");
        assert_eq!(reject(&source, &import)["code"], "E301", "{source}");
        let undeclared = format!("main = {expr}");
        let policy = format!("{import}\n{grant}");
        assert_eq!(reject(&undeclared, &policy)["code"], "E201", "{undeclared}");
    }
}

#[test]
fn callers_cannot_supply_a_trace_site() {
    reject(r#"main!Trace = observe.tap("fake", 1)"#, TRACE);
    reject(r#"main!Trace = ~trace("fake", 1)"#, TRACE);
}

#[test]
fn malformed_sigils_are_rejected() {
    for source in [
        r#"main = ~unknown"unknown""#,
        r#"main = ~error"Not a code""#,
        r#"main = ~error"user/$id""#,
        r#"main = ~error "missing""#,
        r#"Reason = Error(String)
main = ~error"missing""#,
        "main = ~error",
        "main = ~error()",
        "main!Print = ~print()",
        "main!Print = ~print(1",
        "main!Trace = ~trace()",
        r#"main!Trace = ~trace"unexpected""#,
    ] {
        reject(source, BOTH);
    }
}

#[test]
fn ordinary_modules_reject_equation_sigils() {
    reject(r#"pub pure main() { ~error"missing" }"#, "");
    reject(
        "import aiv/console\npub command main() ! {Print} { ~print\"ordinary\" }",
        PRINT,
    );
    reject(
        "import aiv/observe\npub command main() ! {Trace} { ~trace(1) }",
        TRACE,
    );
}
