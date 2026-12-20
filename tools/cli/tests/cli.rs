//! Tests through the real CLI, with no dependency on a running BEAM instance.
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::{TempDir, tempdir};

const CLI: &str = env!("CARGO_BIN_EXE_aivk");
const MAIN: &str = "pub fn main() -> Nil ! {} { Nil }";
const CONSOLE: &str = "imports = [\"aiv/console\"]\ngrants = [\"Print\"]";

fn project(policy: &str, main: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n{policy}\n"),
    )
    .unwrap();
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
fn forbidden_import_keeps_its_identity_through_an_alias() {
    let dir = project(
        "grants = [\"Print\"]",
        "import aiv/console as log\npub fn main() -> Nil ! {Print} { log.println(\"hi\") }",
    );
    rejects(&dir, "A002");
}

#[test]
fn grant_is_required_even_for_renamed_unqualified_imports() {
    let dir = project(
        "imports = [\"aiv/console\"]",
        "import aiv/console.{println as log}\npub fn main() -> Nil ! {Print} { log(\"hi\") }",
    );
    rejects(&dir, "E301");
}

#[test]
fn foreign_functions_are_forbidden() {
    let dir = project(
        "",
        &format!("@external(erlang, \"erlang\", \"abs\")\nfn abs(n: Int) -> Int\n{MAIN}"),
    );
    rejects(&dir, "A003");
}

#[test]
fn gleam_type_errors_survive_translation() {
    let dir = project("", "pub fn main() -> Nil ! {} { 42 }");
    rejects(&dir, "T001");
}

#[test]
fn exports_and_public_contracts_are_checked_separately() {
    let dir = project("", "pub fn main() -> Nil { Nil }");
    rejects(&dir, "E202");
    module(
        &dir,
        "main",
        &format!("{MAIN}\npub fn extra() -> Nil ! {{}} {{ Nil }}"),
    );
    rejects(&dir, "A006");
}

#[test]
fn pure_function_cannot_hide_print_in_a_recursive_helper() {
    let dir = project(
        CONSOLE,
        r#"import aiv/console
pub fn main() -> Nil ! {} { first(1) }
fn first(n: Int) -> Nil { second(n) }
fn second(n: Int) -> Nil {
  case n {
    0 -> console.println("done")
    _ -> first(n - 1)
  }
}"#,
    );
    let error = rejects(&dir, "E201").to_string();
    for symbol in [
        "main.main",
        "main.first",
        "main.second",
        "aiv/console.println",
    ] {
        assert!(error.contains(symbol), "{error}");
    }
}

const TWO_MODULES: &str = r#"
imports = ["printer"]
[modules.printer]
imports = ["aiv/console"]
exports = ["say"]
grants = ["Print"]
"#;

#[test]
fn callers_inherit_effects_but_do_not_need_the_adapters_grants() {
    let source = "import printer as p\npub fn main() -> Nil ! {Print} { p.say() }";
    let dir = project(TWO_MODULES, source);
    module(
        &dir,
        "printer",
        "import aiv/console\npub fn say() -> Nil ! {Print} { console.println(\"hello\") }",
    );
    result(dir.path(), true);
    module(&dir, "main", &source.replace("{Print}", "{}"));
    rejects(&dir, "E201");
}

#[test]
fn callers_observe_the_public_contract_even_if_the_body_is_pure() {
    let dir = project(
        TWO_MODULES,
        "import printer\npub fn main() -> Nil ! {} { printer.say() }",
    );
    module(&dir, "printer", "pub fn say() -> Nil ! {Print} { Nil }");
    rejects(&dir, "E201");
}

#[test]
fn returning_an_operation_in_a_tuple_cannot_bypass_grants() {
    let dir = project(TWO_MODULES, MAIN);
    module(
        &dir,
        "printer",
        "import aiv/console\npub fn say() ! {} { #(Nil, console.println) }",
    );
    rejects(&dir, "E203");
}

#[test]
fn cycles_between_modules_fail_before_codegen() {
    let dir = project(
        "imports = [\"other\"]\n[modules.other]\nexports = [\"go\"]\nimports = [\"main\"]",
        "import other\npub fn main() -> Nil ! {} { other.go() }",
    );
    module(
        &dir,
        "other",
        "import main\npub fn go() -> Nil ! {} { main.main() }",
    );
    let error = result(dir.path(), false);
    assert!(
        error["code"]
            .as_str()
            .is_some_and(|code| code.starts_with('A')),
        "{error}"
    );
}

#[test]
fn annotation_lookalikes_in_strings_and_comments_are_ignored() {
    let dir = project(
        CONSOLE,
        r#"import aiv/console
// pub fn fake() ! {Clock} { todo }
pub fn main() -> Nil ! {Print} {
  console.println("Hello! ! {Write} // @external(erlang)")
}"#,
    );
    result(dir.path(), true);
}

#[test]
fn keyword_contracts_work_with_private_helpers() {
    let dir = project(
        CONSOLE,
        r#"import aiv/console
pure greeting(name: String) -> String { "Hello " <> name }
pub command main() -> Nil ! {
  Print,
} {
  console.println(greeting("Ada"))
}"#,
    );
    result(dir.path(), true);
}

#[test]
fn query_cannot_authorize_or_hide_a_write() {
    let dir = project("", "pub query main() -> Nil ! {Write} { Nil }");
    rejects(&dir, "E205");
    module(
        &dir,
        "main",
        "pub query main() -> Nil { save() }\nfn save() -> Nil { Nil }",
    );
    result(dir.path(), true);
    module(
        &dir,
        "main",
        "pub query main() -> Nil { save() }\npub command save() -> Nil ! {Write} { Nil }",
    );
    fs::write(
        dir.path().join("aiv.toml"),
        "entry = \"main\"\n[modules.main]\nexports = [\"main\", \"save\"]\n",
    )
    .unwrap();
    rejects(&dir, "E201");
}

#[test]
fn invalid_contracts_fail_in_the_language_front_end() {
    for source in [
        "pub fn main() -> Nil ! {Pritn} { Nil }",
        "pub fn main() -> Nil ! {Print, Print} { Nil }",
        "pub fn main() -> Nil ! {Clock Print} { Nil }",
        "pub command main() -> Nil { Nil }",
    ] {
        let dir = project("", source);
        rejects(&dir, "P002");
    }
}

#[test]
fn operation_allowlist_checks_original_name_through_aliases() {
    let manifest = r#"
imports = ["catalog"]
calls = ["catalog.title"]
[modules.catalog]
exports = ["title", "edit"]
"#;
    let dir = project(
        manifest,
        "import catalog.{edit as go}\npub pure main() { go() }",
    );
    module(
        &dir,
        "catalog",
        "pub pure title() { 1 }\npub pure edit() { 2 }",
    );
    rejects(&dir, "A010");
    module(
        &dir,
        "main",
        "import catalog\npub pure main() { catalog.title() }",
    );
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
    module(&dir, "extra", "pub pure example() { Nil }");
    rejects(&dir, "A001");
    fs::write(dir.path().join("src/extra.erl"), "-module(extra).").unwrap();
    rejects(&dir, "A004");
}

#[test]
fn a_rejected_program_has_source_positions_and_effect_trace() {
    let data = result(Path::new("../../examples/rejected"), false);
    assert_eq!(data["code"], "E201");
    assert_eq!(data["line"], 5);
    assert_eq!(data["column"], 3);
    assert_eq!(data["file"], "src/main.aivl");
    assert!(
        data["message"]
            .as_str()
            .unwrap()
            .contains("main.main → main.remember → aiv/store.put")
    );
}
