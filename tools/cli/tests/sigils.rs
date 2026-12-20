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
  ~p"Hello $name!"
  ~p("Bye " <> name)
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
last!Print = { let s = "ok" ~p(s) }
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
        r#"main!Print = ~p("text") + 1"#,
        r#"main!Print = case true { true -> ~p"ok" false -> false }"#,
    ] {
        assert_eq!(reject(bad, PRINT)["code"], "T001");
    }
}

#[test]
fn error_is_pure_and_both_forms_match_the_builtin_result() {
    let dir = project(r#"main = ~e"missing""#, "");
    let out = cli(&dir).args(["inspect", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["effects"]["main.main"], json!([]));

    let source = r#"main!Print = ~p(render(~e"missing") <> suffix(~e(2 + 3)))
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
        ("main!Print = ~p(42)", PRINT),
        (r#"main = 1 + ~e"missing""#, ""),
        ("main = take(~e(1))\ntake x:Result(Int, String) = x", ""),
    ] {
        assert_eq!(reject(source, policy)["code"], "T001", "{source}");
    }
}

#[test]
fn taps_evaluate_once_and_log_only_executed_sites_and_shapes() {
    let source = r#"main!Print,Trace = {
  ~p"λ"
  let value = ~t(probe())
  let failed = failure()
  let passed = ~t(Ok(value))
  case failed, passed {
    Error(e), Ok(v) if e == v && v == "secret" -> ~p"same"
    _, _ -> ~p(~t("miss"))
  }
}
probe!Print = { ~p"once" "secret" }
failure!Trace = ~t(~e"secret")"#;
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
            event("main", "~t(probe())", "value"),
            event("failure", r#"~t(~e"secret")"#, "error"),
            event("main", "~t(Ok(value))", "ok"),
        ]
    );
}

#[test]
fn print_and_trace_need_an_import_a_grant_and_a_declared_effect() {
    for (expr, module, effect) in [
        (r#"~p"hello""#, "aiv/console", "Print"),
        (r#"~p("hello")"#, "aiv/console", "Print"),
        ("~t(7)", "aiv/observe", "Trace"),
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
    reject(r#"main!Trace = ~t("fake", 1)"#, TRACE);
}

#[test]
fn malformed_sigils_are_rejected() {
    for source in [
        r#"main = ~unknown"unknown""#,
        r#"main = ~e"Not a code""#,
        r#"main = ~e"user/$id""#,
        r#"main = ~e "missing""#,
        r#"Reason = Error(String)
main = ~e"missing""#,
        "main = ~e",
        "main = ~e()",
        "main!Print = ~p()",
        "main!Print = ~p(1",
        "main!Trace = ~t()",
        r#"main!Trace = ~t"unexpected""#,
    ] {
        reject(source, BOTH);
    }
}

#[test]
fn ordinary_modules_reject_equation_sigils() {
    reject(r#"pub pure main() { ~e"missing" }"#, "");
    reject(
        "import aiv/console\npub command main() ! {Print} { ~p\"ordinary\" }",
        PRINT,
    );
    reject(
        "import aiv/observe\npub command main() ! {Trace} { ~t(1) }",
        TRACE,
    );
}

#[test]
fn old_names_are_diagnostics_only_and_do_not_change_literal_text() {
    for (long, short) in [("print", "p"), ("trace", "t"), ("error", "e")] {
        let d = reject(&format!("main!Print,Trace = ~{long}(\"input\")"), BOTH);
        assert_eq!(d["code"], "P005");
        assert!(
            d["message"]
                .as_str()
                .unwrap()
                .contains(&format!("~{long} with ~{short}."))
        );
    }
    for spelling in ["ln", "pr", "pp", "tt", "err", "printer", "output"] {
        assert_eq!(
            reject(&format!("main!Print = ~{spelling}(\"x\")"), PRINT)["code"],
            "P005"
        );
    }
    let dir = project(r#"main!Print = ~p"~print ~trace ~error""#, PRINT);
    let out = cli(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"~print ~trace ~error\n");
}

#[test]
fn compare_the_same_module_with_long_and_short_sigils() {
    let old = include_str!("../../../bench/sigils/compact.aivl");
    let new = include_str!("../../../examples/sigils/src/main.aivl");
    assert_eq!(
        old.replace("~print", "~p")
            .replace("~trace", "~t")
            .replace("~error", "~e"),
        new
    );
    let enc = tiktoken_rs::o200k_base_singleton();
    let cost = |text: &str| enc.encode_ordinary(text).len();
    eprintln!(
        "sigils bytes {} -> {}, tokens {} -> {}, alternative ln {}",
        old.len(),
        new.len(),
        cost(old),
        cost(new),
        cost(&new.replace("~p", "~ln"))
    );
}

#[test]
fn short_form_authors_preserve_results_and_trace_shape() {
    let path = std::path::Path::new("../../bench/sigils");
    let brief = fs::read_to_string(path.join("short.brief.txt")).unwrap();
    let starter = include_str!("../../../examples/sigils/src/main.aivl");
    assert_eq!(
        brief,
        format!(
            "{}{starter}",
            include_str!("../../../bench/sigils/task.txt")
        )
    );
    let costs = |s: &str| tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len();
    for trial in 1..=3 {
        let dir = path.join(format!("short{trial}"));
        let source = fs::read_to_string(dir.join("answer.txt")).unwrap();
        let prediction = fs::read_to_string(dir.join("predictions.txt")).unwrap();
        eprintln!(
            "short {trial} · {} + {} + {}",
            costs(&brief),
            costs(&source),
            costs(&prediction)
        );
        assert_eq!(
            serde_json::from_str::<String>(&prediction).unwrap(),
            "rejected\n"
        );
        assert_eq!(source.lines().next(), starter.lines().next());
        let candidate = project(&source, BOTH);
        let result = cli(&candidate)
            .env("AIV_TRACE", "1")
            .arg("run")
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"empty\n");
        assert_eq!(
            serde_json::from_slice::<Value>(&result.stderr).unwrap(),
            json!({"event":"aiv_trace","site":"main.main@29","shape":"error"})
        );
        let body = source.split_once('\n').unwrap().1;
        let probe = format!(
            r#"main!Print = {{
  show(-99)
  show(-1)
  show(0)
  show(1)
  show(2)
  show(3)
  show(4)
  show(5)
  show(6)
  show(99)
}}
show n!Print =
  let result = validate(n)
  let code = case result
    Ok(original) -> original == n
    Error(reason) -> render(result) == reason
  case code
    True -> ~p(render(result))
    False -> ~p"wrong_payload"
{body}"#
        );
        let result = cli(&project(&probe, BOTH)).arg("run").output().unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(result.stderr.is_empty());
        assert_eq!(result.stdout,b"empty\nempty\nempty\naccepted\naccepted\naccepted\naccepted\naccepted\nover_limit\nover_limit\n");
    }
}

#[test]
fn typed_payloads_take_values_instead_of_annotations() {
    for spelling in [
        r#"~e::CustomError"missing""#,
        r#"~e:Module::Error"missing""#,
    ] {
        let error = reject(&format!("main = {spelling}"), "");
        assert_eq!(error["code"], "P005");
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("~e(domain.Missing)")
        );
    }
    let dir = project("main = 0", "");
    let out = cli(&dir).args(["teach", "--payload"]).output().unwrap();
    let lesson = String::from_utf8(out.stdout).unwrap();
    assert!(lesson.contains("~e(Invalid(s))"));
    let checked = cli(&project(&format!("main = case parse(\"\") {{ Ok(_) -> 0 Error(Missing) -> 1 Error(Invalid(_)) -> 2 }}\n{lesson}"), ""))
        .arg("check")
        .output()
        .unwrap();
    assert!(checked.status.success(), "{checked:?}");
}

#[test]
fn a_result_cannot_disappear_in_a_statement_sequence() {
    for source in [
        r#"main = { ~e"missing" 42 }"#,
        r#"main = { let _ = ~e"missing" 42 }"#,
        r#"main = { let unused = ~e"missing" 42 }"#,
        r#"main = { let r = Error(1) let r = Ok(42) r }"#,
        "main = { helper(1) Ok(2) }\nhelper n = Ok(n)",
        "main = case True { True -> { Ok(12) 42 } False -> 0 }",
        "main = { let _ignored = helper() 42 }\nhelper = Error(1)",
        "main!Trace = { ~t(~e(1)) 42 }",
        "main = { let _ as r = Error(1) 42 }",
        "main = { let r as z = Error(1) 42 }",
        "main = { let r as z = Error(1) let z = 2 z }",
    ] {
        let error = reject(source, BOTH);
        assert_eq!(error["code"], "T004", "{source}: {error}");
        assert!(error["line"].is_number());
    }
}

#[test]
fn returning_matching_and_forwarding_remain_valid() {
    for source in [
        "main = { let value = Error(1) value }",
        "main = { let _ as r = Error(1) r }",
        "main = { let r as z = Error(1) r }",
        "main = { let r as z = Error(1) z }",
        "main = { let r as z = Ok(1) case 0 { _ if z == z -> 1 _ -> 0 } }",
        "main = { let r = Ok(1) case r { Error(_) -> 0 Ok(n) -> n } }",
        "main = { let r = Ok(1) handle(r) }\nhandle r = case r { Ok(n) -> n Error(_) -> 0 }",
        "main = { let r = Ok(1) case 0 { _ if r == r -> 1 _ -> 0 } }",
        "main = case True { True -> { let x = 1 Error(x) } False -> Ok(0) }",
    ] {
        let out = cli(&project(source, "")).arg("check").output().unwrap();
        assert!(out.status.success(), "{source}: {out:?}");
    }
}
