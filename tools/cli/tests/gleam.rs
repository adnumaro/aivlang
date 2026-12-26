//! The Gleam checker reads source unchanged, with contracts in a separate file.
mod projects;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

const POLICY: &str = "\
entry='app'
[modules.app]
exports=['main']
[modules.app.effects]
main=[]
";

// Stock Gleam with the decision of examples/reservation, which is written in Aiv.
const RESERVATION: &str = r#"import aiv/json as j
import aiv/tx

pub fn main(intent: j.Value, state: j.Value) -> tx.Decision {
let action = j.get(intent, "action")
let quantity = j.get(intent, "quantity")
let enabled = j.get(state, "enabled")
let available = j.get(state, "available")
let requested = j.int(quantity, -1)
let stock = j.int(available, -1)
let valid_request = j.kind(action) == "string" && j.text(action, "") == "reserve" && j.kind(quantity) == "number" && requested >= 1 && requested <= 200
let valid_state = j.kind(enabled) == "boolean" && j.kind(available) == "number" && stock >= 0 && stock <= 1000000
case #(valid_request && valid_state, j.bool(enabled, False), requested > stock) {
  #(False, _, _) -> tx.Reject("invalid")
  #(True, False, _) -> tx.Reject("closed")
  #(True, True, True) -> tx.Reject("short")
  #(True, True, False) -> tx.Commit
}

}
"#;

fn project(source: &str, policy: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/app.gleam"), source).unwrap();
    projects::modules(&dir.path(), &policy);
    dir
}

fn check(dir: &Path, error: Option<&str>) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("check-gleam")
        .arg(dir)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), error.is_none(), "{out:?}");
    let json: Value = if let Some(code) = error {
        assert!(out.stdout.is_empty());
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], code, "{d}");
        d
    } else {
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert_eq!(json["ok"], error.is_none(), "{json}");
    json
}

#[test]
fn service_checks_require_exact_library_sources_and_pure_effects() {
    let policy = POLICY.replace(
        "exports=",
        "imports=['aiv/json','aiv/tx']\ngrants=['Print']\nexports=",
    );
    let source = RESERVATION;
    let dir = project(source, &policy);
    let path = dir.path();
    let lib = path.join("src/aiv");
    fs::create_dir(&lib).unwrap();
    check(path, Some("A004"));
    let json = include_str!("../../../packages/json/json.gleam");
    let tx = include_str!("../../../packages/core/tx.gleam");
    fs::write(lib.join("json.gleam"), json).unwrap();
    fs::write(lib.join("tx.gleam"), tx).unwrap();
    assert_eq!(
        check(path, None)["effects"]["app.main"],
        serde_json::json!([])
    );
    for (name, body) in [("tx.gleam", tx), ("json.gleam", json)] {
        fs::write(lib.join(name), format!("{body}\n")).unwrap();
        check(path, Some("A004"));
        fs::write(lib.join(name), body).unwrap();
    }
    let app = path.join("src/app.gleam");
    fs::write(&app, source.replace("let action", "echo 42\nlet action")).unwrap();
    check(path, Some("E201"));
    projects::modules(&path, &policy.replace("main=[]", "main=['Print']"));
    check(path, Some("A009"));
    projects::modules(&path, &policy);
    fs::write(
        &app,
        "import aiv/json as j\npub fn main(x: j.Value) -> j.Value { x }",
    )
    .unwrap();
    check(path, None);
    fs::write(path.join("src/aiv_json.erl"), "untrusted").unwrap();
    check(path, Some("A004"));
}

#[test]
fn unchanged_gleam_sources_share_transitive_effects_and_call_restrictions() {
    let source = "import lib\npub fn main() { lib.run() }\n";
    let sidecar = "\
entry='app'
[modules.app]
imports=['lib']
exports=['main']
calls=['lib.run']
[modules.app.effects]
main=[]
[modules.lib]
grants=['Print']
exports=['run']
[modules.lib.effects]
run=['Print']
";
    let dir = project(source, sidecar);
    let path = dir.path();
    fs::write(path.join("src/lib.gleam"), "pub fn run() { echo 7 }").unwrap();
    let err = check(path, Some("E201"));
    assert_eq!(err["file"], "src/app.gleam");
    assert_eq!(err["line"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("app.main → lib.run")
    );
    let allowed = sidecar.replace("main=[]", "main=['Print']");
    projects::modules(&path, &allowed);
    let ok = check(path, None);
    assert_eq!(ok["effects"]["app.main"], serde_json::json!(["Print"]));
    assert_eq!(ok["modules"], 2);
    projects::modules(&path, &allowed.replace("calls=['lib.run']", "calls=[]"));
    check(path, Some("A010"));
    assert_eq!(
        fs::read_to_string(path.join("src/app.gleam")).unwrap(),
        source
    );
    assert!(!path.join("build").exists());
}

#[test]
fn sidecar_has_exactly_one_valid_contract_per_public_function() {
    let source = "pub fn main() { Nil }\n";
    for (config, code) in [
        // A function without a contract is pure.
        (POLICY.replace("main=[]", ""), None),
        (format!("{POLICY}other=['Print']\n"), Some("A000")),
        (
            POLICY.replace("main=[]", "main=['Unexpected']"),
            Some("A000"),
        ),
        (format!("edition=2\n{POLICY}"), Some("A000")),
    ] {
        check(project(source, &config).path(), code);
    }
    let dir = project(source, POLICY);
    let twice = POLICY.replace("main=[]", "main=['Abort','Abort']");
    let refused = projects::tried(dir.path(), &twice).unwrap_err();
    assert_eq!(refused["code"], "U003");
    projects::modules(dir.path(), POLICY.replace("main=[]", "main=['Print']"));
    fs::rename(
        dir.path().join("src/app.gleam"),
        dir.path().join("src/app.aivl"),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "A000"
    );
}

#[test]
fn gleam_profile_rejects_aiv_extensions_foreign_calls_and_undeclared_effects() {
    for (source, code) in [
        ("pub pure main() { Nil }", "P001"),
        ("pub fn main() ! {} { Nil }", "P001"),
        ("pub fn main() { (5 - 2) * 4 }", "P001"),
        ("pub fn main() { 1 + True }", "T001"),
        ("pub fn main() { echo 7 }", "E301"),
        ("pub fn main() { fn() { Nil } }", "E203"),
        (
            "@external(erlang, \"m\", \"f\")\npub fn main() -> Nil",
            "A003",
        ),
        ("pub fn main() { $ }", "P001"),
    ] {
        let d = check(project(source, POLICY).path(), Some(code));
        assert_eq!(d["file"], "src/app.gleam");
    }
    check(
        project("// @external\npub fn main() { \"@\" }", POLICY).path(),
        None,
    );
}

#[test]
fn library_is_pinned_and_named_steps_must_be_pure_with_permission_to_print() {
    let source = "\
import aiv/flow
fn key(x) { x }
fn gate(_state, _event) { flow.Read }
fn apply(state, _event, _revision) { Ok(state) }
fn render(stock, revision, status) { #(stock, revision, status) }
pub fn main() { flow.run([1], 0, key, gate, apply, render, flow.Codes(0, 11, 12)) }
";
    let policy = POLICY
        .replace(
            "exports=",
            "imports=['aiv/flow']\ngrants=['Print']\nexports=",
        )
        .replace("main=[]", "main=['Print']");
    let dir = project(source, &policy);
    let path = dir.path();
    let library = path.join("src/aiv");
    fs::create_dir(&library).unwrap();
    check(path, Some("A004"));
    fs::write(
        library.join("flow.gleam"),
        include_str!("../../../packages/core/flow.gleam"),
    )
    .unwrap();
    check(path, Some("A004"));
    fs::write(
        library.join("dict.gleam"),
        include_str!("../../../packages/collections/dict.gleam"),
    )
    .unwrap();
    check(path, None);
    fs::write(
        path.join("src/app.gleam"),
        source.replace("key(x) { x }", "key(x) { echo x }"),
    )
    .unwrap();
    check(path, Some("E207"));
    fs::write(library.join("dict.gleam"), "// modified\n").unwrap();
    check(path, Some("A004"));
}

#[test]
fn unknown_builtin_and_non_gleam_files_are_rejected() {
    let dir = project("pub fn main() { Nil }", POLICY);
    let path = dir.path();
    fs::create_dir(path.join("src/aiv")).unwrap();
    for file in ["aiv/other.gleam", "helper.erl", "helper.aivl"] {
        let file = path.join("src").join(file);
        fs::write(&file, "").unwrap();
        check(path, Some("A004"));
        fs::remove_file(file).unwrap();
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("app.gleam", path.join("src/link.gleam")).unwrap();
        check(path, Some("A004"));
    }
}

/// `exports` names what other modules can use, and `calls` what this one can. Both hold for
/// a constant too, wherever it stands.
#[test]
fn a_public_constant_needs_an_export_and_a_call() {
    let sidecar = "\
entry='app'
[modules.app]
imports=['lib']
exports=['main']
calls=[]
[modules.app.effects]
main=[]
[modules.lib]
exports=['size']
";
    let dir = project("import lib\npub fn main() { lib.size }\n", sidecar);
    let path = dir.path();
    fs::write(path.join("src/lib.gleam"), "pub const size = 8\n").unwrap();
    let write = |source: &str| fs::write(path.join("src/app.gleam"), source).unwrap();
    for source in [
        "import lib\npub fn main() { lib.size }\n",
        "import lib.{size}\npub fn main() { size }\n",
        "import lib\npub fn main() { case 8 { n if n == lib.size -> 1 _ -> 0 } }\n",
        "import lib.{size}\npub fn main() { case 8 { n if n == size -> 1 _ -> 0 } }\n",
        "import lib.{size}\npub fn main() { case <<1>> { <<n:size(size)>> -> n _ -> 0 } }\n",
        "import lib\nconst own = lib.size\npub fn main() { own }\n",
        "import lib.{size}\nconst own = #(size, 1)\npub fn main() { own.1 }\n",
    ] {
        projects::modules(&path, sidecar);
        write(source);
        let refused = check(path, Some("A010"));
        let command = "aivk form modules/app calls+=lib.size";
        assert_eq!(refused["command"], command, "{source}");
        projects::modules(&path, &sidecar.replace("calls=[]", "calls=['lib.size']"));
        check(path, None);
    }
    write("pub fn main() { 1 }\n");
    projects::modules(&path, &sidecar.replace("exports=['size']", "exports=[]"));
    check(path, Some("A006"));
}

/// Run `aivk generate --gleam`, and give the report or the refusal.
fn generate(root: &Path) -> (bool, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["generate", "--gleam"])
        .arg(root)
        .output()
        .unwrap();
    let text = if out.status.success() { &out.stdout } else { &out.stderr };
    (out.status.success(), serde_json::from_slice(text).unwrap())
}

/// aiv.toml has the same settings as for a program in Aiv, and the columns that SQL can
/// see are in a form.
#[test]
fn a_storage_table_beside_gleam_sources_becomes_a_plan() {
    let dir = project("pub fn main() { Nil }", POLICY);
    let root = dir.path();
    fs::create_dir(root.join("infra")).unwrap();
    let table = "[[table]]\nname = \"books\"\nprimary = \"id\"\ncolumns = [\"String id title\"]\n";
    fs::write(root.join("infra/storage.toml"), table).unwrap();
    let (good, refused) = generate(root);
    assert!(!good && refused["code"] == "P401", "{refused}");
    projects::fill(root, "visible/books", &["columns=id"]);
    let (good, refused) = generate(root);
    assert!(!good && refused["code"] == "P401", "{refused}");
    projects::fill(root, "visible/books", &["columns=id,title"]);
    let (good, report) = generate(root);
    assert!(good, "{report}");
    assert_eq!(report["infrastructure"]["tables"]["books"]["title"], "String", "{report}");
    let plan = |file: &str| fs::read_to_string(root.join("build/aiv_infra").join(file)).unwrap();
    assert!(plan("schema.sql").contains("CREATE TABLE \"books\""), "{}", plan("schema.sql"));
    // The plan is of this aiv.toml and of these forms, so a program can load it.
    let manifest: Value = serde_json::from_str(&plan("manifest.json")).unwrap();
    assert_eq!(manifest["visible"].as_object().unwrap().len(), 1, "{manifest}");
    #[cfg(feature = "server")]
    {
        assert!(aivlang::Plans::load(root).is_ok());
        projects::fill(root, "visible/books", &["columns=title"]);
        assert!(aivlang::Plans::load(root).is_err());
    }
}

/// The entities say themselves what SQL can see, so they need no form and stand alone.
#[test]
fn entities_beside_gleam_sources_become_a_plan() {
    let dir = project("pub fn main() { Nil }", POLICY);
    let root = dir.path();
    fs::create_dir(root.join("infra")).unwrap();
    let entities = "entity Book\n  id Id\n  title String(160) Exp\n  note String\n";
    fs::write(root.join("infra/entities.aivl"), entities).unwrap();
    let (good, report) = generate(root);
    assert!(good, "{report}");
    let schema = fs::read_to_string(root.join("build/aiv_infra/schema.sql")).unwrap();
    assert!(schema.contains("\"title\" TEXT") && !schema.contains("note"), "{schema}");
    projects::fill(root, "visible/book", &["columns=id,title"]);
    let (good, refused) = generate(root);
    assert!(!good && refused["code"] == "I007", "{refused}");
}

/// A setting means the same as for a program in Aiv, a value of [encryption] is never
/// repeated, and a form that only an Aiv program can have is refused.
#[test]
fn a_program_in_gleam_reads_the_settings_and_no_form_of_a_service() {
    let config = |more: &str| format!("entry = \"app\"\n{more}");
    let sealed = "[encryption]\ncipher = \"aes-256-gcm\"\nkey_id = \"v1\"\nkey_env = \"AIV_KEY\"\n[postgres]\nrole = \"aiv_app\"\n";
    let dir = project(RESERVATION, POLICY);
    let root = dir.path();
    projects::fill(root, "modules/app", &["imports=aiv/json, aiv/tx"]);
    fs::create_dir(root.join("src/aiv")).unwrap();
    fs::write(root.join("src/aiv/json.gleam"), include_str!("../../../packages/json/json.gleam")).unwrap();
    fs::write(root.join("src/aiv/tx.gleam"), include_str!("../../../packages/core/tx.gleam")).unwrap();
    for more in ["", sealed, "[ui]\ncompatibility = \"modern\"\n"] {
        fs::write(root.join("aiv.toml"), config(more)).unwrap();
        check(root, None);
    }
    for (more, code) in [
        ("[modules.app]\nexports = [\"main\"]\n", "A000"),
        ("[web]\nbase = \"/app\"\n", "A000"),
        ("[ui]\ncompatibility = \"old\"\n", "A000"),
        ("color = \"red\"\n", "A000"),
        ("[encryption]\ncipher = \"none\"\nkey_id = \"v1\"\nkey_env = \"AIV_KEY\"\n[postgres]\nrole = \"aiv_app\"\n", "P401"),
        ("[postgres]\nrole = \"aiv_app\"\nshards = [\"east\", \"west\"]\n", "H001"),
        ("[encryption]\ncipher = \"aes-256-gcm\"\nkey_id = \"v1\"\nkey = \"pasted-secret\"\n", "A000"),
    ] {
        fs::write(root.join("aiv.toml"), config(more)).unwrap();
        let refused = check(root, Some(code));
        assert!(!refused.to_string().contains("pasted-secret"), "{refused}");
    }
    fs::write(root.join("aiv.toml"), config("")).unwrap();
    projects::fill(root, "transitions/pool", &["balances=free, held"]);
    fs::write(root.join("contracts/transitions/pool.aivl"), "State(free Int, held Int)\nStepInput(qty Int)\n").unwrap();
    let refused = check(root, Some("A000"));
    assert!(refused["message"].as_str().unwrap().contains("contracts/visible/"), "{refused}");
}
