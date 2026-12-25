//! Tests through the real CLI, with no dependency on a running BEAM instance.
mod projects;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::{TempDir, tempdir};

const CLI: &str = env!("CARGO_BIN_EXE_aivk");
const MAIN: &str = "main = Nil";
const CONSOLE: &str = "imports = [\"aiv/console\"]\ngrants = [\"Print\"]";

fn project(policy: &str, main: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    projects::modules(&dir.path(), &format!("entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n{policy}\n"));
    module(&dir, "main", main);
    dir
}

fn module(dir: &TempDir, name: &str, source: &str) {
    fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
}

fn check(dir: &Path) -> Output {
    Command::new(CLI)
        .arg("check")
        .arg(dir)
        .arg("--json")
        .output()
        .unwrap()
}

fn result(dir: &Path, expect_ok: bool) -> Value {
    let out = check(dir);
    assert_eq!(out.status.success(), expect_ok, "{out:?}");
    let data = if expect_ok { &out.stdout } else { &out.stderr };
    let report: Value = serde_json::from_slice(data)
        .unwrap_or_else(|e| panic!("Expected a single JSON document: {e}\n{out:?}"));
    assert_eq!(report["ok"], expect_ok, "{report}");
    report
}

fn rejects(dir: &TempDir, code: &str) -> Value {
    let report = result(dir.path(), false);
    assert_eq!(report["code"], code, "{report}");
    report
}

#[test]
fn project_tool_runs_inside_a_new_aiv_application() {
    let version = Command::new(CLI).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        concat!("aivk ", env!("CARGO_PKG_VERSION"))
    );

    let tmp = tempdir().unwrap();
    let created = Command::new(CLI)
        .current_dir(tmp.path())
        .args(["new", "chapters"])
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    let root = tmp.path().join("chapters");
    assert!(root.join("aiv.toml").is_file());
    assert!(root.join("src/main.aivl").is_file());
    let output = Command::new(CLI)
        .current_dir(root)
        .args(["check", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["entry"], "main");
    assert_eq!(report["ok"], true);
}

#[test]
fn new_creates_a_valid_project_and_preserves_existing_work() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("demo");
    let new = || Command::new(CLI).arg("new").arg(&root).output().unwrap();
    let out = new();
    assert!(out.status.success(), "{out:?}");
    result(&root, true);
    let manifest = root.join("aiv.toml");
    fs::write(&manifest, "# local edits").unwrap();
    assert!(!new().status.success());
    assert_eq!(fs::read_to_string(manifest).unwrap(), "# local edits");
}

#[test]
fn print_needs_both_its_import_and_its_grant() {
    let main = "main!Print = print(\"hi\")";
    rejects(&project("grants = [\"Print\"]", main), "A002");
    rejects(&project("imports = [\"aiv/console\"]", main), "E301");
}

#[test]
fn foreign_functions_are_forbidden() {
    let dir = project(
        "",
        &format!("@external(erlang, \"erlang\", \"abs\")\nfn abs(n: Int) -> Int\n{MAIN}"),
    );
    rejects(&dir, "P007");
}

#[test]
fn gleam_type_errors_survive_translation() {
    let dir = project("", "main = 1 + True");
    rejects(&dir, "T001");
}

#[test]
fn pure_function_cannot_hide_print_in_a_recursive_helper() {
    let dir = project(
        CONSOLE,
        r#"main = first(1)
first n!Print = second(n)
second n!Print = case n
  0 -> print("done")
  _ -> first(n - 1)"#,
    );
    let error = rejects(&dir, "E201").to_string();
    for symbol in ["main.main", "main.first", "main.second", "→ print"] {
        assert!(error.contains(symbol), "{error}");
    }
}

const TWO_MODULES: &str = r#"
imports = ["printer"]
calls = ["any"]
[modules.printer]
imports = ["aiv/console"]
exports = ["say"]
grants = ["Print"]
"#;

#[test]
fn callers_inherit_effects_but_do_not_need_the_adapters_grants() {
    let source = "main!Print = printer.say()";
    let dir = project(TWO_MODULES, source);
    module(&dir, "printer", "say!Print = print(\"hello\")");
    result(dir.path(), true);
    module(&dir, "main", &source.replace("!Print", ""));
    rejects(&dir, "E201");
}

#[test]
fn callers_observe_the_public_contract_even_if_the_body_is_pure() {
    let dir = project(TWO_MODULES, "main = printer.say()");
    module(&dir, "printer", "say!Print = Nil");
    rejects(&dir, "E201");
}

#[test]
fn returning_an_operation_in_a_tuple_cannot_bypass_grants() {
    let dir = project(TWO_MODULES, MAIN);
    module(&dir, "printer", "say = #(Nil, print)");
    rejects(&dir, "E203");
}

#[test]
fn cycles_between_modules_fail_before_codegen() {
    let dir = project(
        "imports = [\"other\"]\ncalls = [\"any\"]\n[modules.other]\nexports = [\"go\"]\nimports = [\"main\"]\ncalls = [\"any\"]",
        "main = other.go",
    );
    module(&dir, "other", "go = main.main");
    let error = result(dir.path(), false);
    assert!(
        error["code"]
            .as_str()
            .is_some_and(|code| code.starts_with('A')),
        "{error}"
    );
}

#[test]
fn annotation_lookalikes_in_strings_are_ignored() {
    let dir = project(
        CONSOLE,
        r#"main!Print = print("Hello! !Write // @external(erlang)")"#,
    );
    result(dir.path(), true);
}

#[test]
fn invalid_contracts_fail_in_the_language_front_end() {
    for (source, code) in [
        ("main!Pritn = Nil", "P002"),
        ("main!Print,Pritn = Nil", "P002"),
    ] {
        rejects(&project("", source), code);
    }
    // The order, the commas and a second time say nothing about the effects.
    for source in ["main!Print,Print = Nil", "main!Print Clock = Nil"] {
        result(project("", source).path(), true);
    }
}

#[test]
fn operation_allowlist_checks_each_call() {
    let manifest = r#"
imports = ["catalog"]
calls = ["catalog.title"]
[modules.catalog]
exports = ["title", "edit"]
"#;
    let dir = project(manifest, "main = catalog.edit");
    module(&dir, "catalog", "title = 1\nedit = 2");
    rejects(&dir, "A010");
    module(&dir, "main", "main = catalog.title");
    let data = Command::new(CLI)
        .args(["context", "main"])
        .arg(dir.path())
        .arg("--json")
        .output()
        .unwrap();
    assert!(data.status.success(), "{data:?}");
    let info: Value = serde_json::from_slice(&data.stdout).unwrap();
    assert_eq!(
        info["available"]["catalog.title"]["signature"],
        "fn() -> Int"
    );
    assert!(info["available"].get("catalog.edit").is_none());
}

#[test]
fn context_omits_unauthorized_primitives() {
    let dir = project("imports = [\"aiv/store\"]\ngrants = [\"Read\"]", MAIN);
    let data = Command::new(CLI)
        .args(["context", "main"])
        .arg(dir.path())
        .arg("--json")
        .output()
        .unwrap();
    assert!(data.status.success(), "{data:?}");
    let info: Value = serde_json::from_slice(&data.stdout).unwrap();
    assert_eq!(info["available"]["aiv/store.get"]["effects"][0], "Read");
    assert!(info["available"].get("aiv/store.put").is_none());
}

#[test]
fn undeclared_modules_and_non_language_sources_are_rejected() {
    let dir = project("", MAIN);
    module(&dir, "extra", "example = Nil");
    rejects(&dir, "A001");
    fs::write(dir.path().join("src/extra.erl"), "-module(extra).").unwrap();
    rejects(&dir, "A004");
}

#[test]
fn a_rejected_program_has_source_positions_and_effect_trace() {
    let data = result(Path::new("../../examples/rejected"), false);
    assert_eq!(data["code"], "E201");
    assert_eq!(data["line"], 1);
    assert_eq!(data["column"], 8);
    assert_eq!(data["file"], "src/main.aivl");
    assert!(
        data["message"]
            .as_str()
            .unwrap()
            .contains("main.main → main.remember → aiv/store.put")
    );
}

#[test]
fn no_unusual_way_to_use_an_operation_passes_the_contract() {
    let price = "each = 8\ntotal n = n * each\n";
    let policy = |calls: &str| {
        format!(
            "imports = [\"aiv/console\", \"price\"]\ncalls = [{calls}]\n[modules.price]\nexports = [\"each\", \"total\"]\n"
        )
    };
    for (calls, main, code) in [
        // Without the grant.
        ("", "main = print(\"x\")", "E301"),
        (
            "",
            "main = go(1)\ngo n = case n\n  1 -> \"a\"\n  _ -> print(\"x\")\n",
            "E301",
        ),
        // As a value, in a record, and as a parameter.
        ("", "main =\n  p = print\n  p(\"x\")\n", "E203"),
        (
            "",
            "Box(run fn(String) -> String)\nmain = Box(print).run(\"x\")\n",
            "E203",
        ),
        ("", "main = go(print)\ngo f = f(\"x\")\n", "E203"),
        // Calls of another module: a value, a guard, a stage and a helper.
        ("", "main = price.each", "A010"),
        (
            "\"price.total\"",
            "main = f(8)\nf n = case n\n  x if x == price.each -> 1\n  _ -> price.total(n)\n",
            "A010",
        ),
        (
            "\"price.each\"",
            "main = 3 |> price.total f\nf n = n + price.each\n",
            "A010",
        ),
        (
            "\"price.total\"",
            "main = price.total(1)\nunused = price.each\n",
            "A010",
        ),
    ] {
        let dir = project(&policy(calls), main);
        module(&dir, "price", price);
        let report = result(dir.path(), false);
        assert_eq!(report["code"], code, "{main}\n{report}");
    }
}

/// The rows of a decision and the operators of an expression make one deep tree.
#[test]
fn a_long_equation_is_read_or_refused_and_never_ends_the_kit() {
    let rows = |n: usize| -> String {
        let rows = (0..n).map(|n| format!("  x == {n} -> \"{n}\"\n"));
        format!("f x =\n{}  _ -> \"\"\n", rows.collect::<String>())
    };
    let joined = |n: usize| format!("f _ = {}\n", vec!["\"a\""; n].join(" <> "));
    let grouped = |n: usize| format!("f _ = {}\"a\"{}\n", "(".repeat(n), ")".repeat(n));
    for (long, line) in [
        (&rows as &dyn Fn(usize) -> String, Some(3)),
        (&joined, Some(2)),
        (&grouped, Some(2)),
    ] {
        let program = |n| format!("main!Print = print(f(1))\n{}", long(n));
        result(project(CONSOLE, &program(4_900)).path(), true);
        let report = rejects(&project(CONSOLE, &program(6_000)), "P003");
        let message = report["message"].as_str().unwrap();
        assert!(message.starts_with("This equation is too long."), "{report}");
        assert!(report["line"].as_u64() >= line, "{report}");
    }
}
