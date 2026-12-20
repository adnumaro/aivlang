//! Exercise the scoped editor on unmodified Gleam files with a fixed policy.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::{fs, path::Path};

const POLICY: &str = "entry='app'
[modules.app]
exports=['main']
grants=['Print']
[modules.app.effects]
main=[]
";
const SOURCE: &str = "// λ\r\npub fn main() -> Int { 42 }\r\nfn hidden() { 1 }\r\n";

fn project(policy: &str, source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), policy).unwrap();
    fs::write(root.join("src/app.gleam"), source).unwrap();
    dir
}

fn edit(root: &Path, args: &[&str], body: Option<&str>) -> Output {
    let path = root.join("src/app.gleam");
    let policy = root.join("aiv.toml");
    let before = fs::read(&path).unwrap();
    let config = fs::read(&policy).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .arg("--gleam")
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = body {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(fs::read(path).unwrap(), before);
    assert_eq!(fs::read(policy).unwrap(), config);
    assert!(!root.join("build").exists());
    out
}

fn rejected(out: Output, code: &str) -> Value {
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["code"], code, "{err}");
    err
}

#[test]
fn gleam_focus_exposes_one_typed_public_function_and_its_policy() {
    let dir = project(POLICY, SOURCE);
    let out = edit(dir.path(), &["focus", "app.main"], None);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        json!({"operation":"app.main","source":"pub fn main() -> Int { 42 }","grants":["Print"],"effects":[],"imports":[],"calls":null})
    );
    rejected(edit(dir.path(), &["focus", "app.hidden"], None), "C002");
    let untyped = project(POLICY, "pub fn main() -> List(_) { [1] }");
    let err = rejected(edit(untyped.path(), &["focus", "app.main"], None), "C003");
    assert_eq!(err["file"], "src/app.gleam");
}

#[test]
fn gleam_teaching_keeps_header_comments_and_private_code_out_of_the_brief() {
    let dir = project(
        POLICY,
        "pub fn main( // internal_note\n) -> Int { private_value() }\nfn private_value() { 97931 }",
    );
    let out = edit(dir.path(), &["teach", "app.main", "--json"], None);
    assert!(out.status.success(), "{out:?}");
    let card: Value = serde_json::from_slice(&out.stdout).unwrap();
    let text = card["markdown"].as_str().unwrap();
    assert!(text.contains("main(") && text.contains("Int"), "{text}");
    for hidden in ["internal_note", "private_value", "97931"] {
        assert!(!text.contains(hidden), "{text}");
    }
}

#[test]
fn gleam_fill_preserves_the_surrounding_source_and_rejects_sibling_declarations() {
    let dir = project(POLICY, SOURCE);
    let body = "{ 9 + 1 } // end }";
    let out = edit(dir.path(), &["fill", "app.main", "--emit"], Some(body));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        out.stdout,
        SOURCE.replace(" 42 ", &format!("\n{body}\n")).as_bytes()
    );
    let out = edit(dir.path(), &["fill", "app.main"], Some("1"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        json!({"operation":"app.main","ok":true})
    );
    for (body, code) in [
        ("1 } fn other() -> Int { 2", "C004"),
        ("True", "T001"),
        ("(3 + 2) * 2", "P001"),
        ("echo 8", "E201"),
        (
            "7 } @external(erlang, \"m\", \"f\") fn other() -> Int { 2",
            "A003",
        ),
    ] {
        let err = rejected(
            edit(dir.path(), &["fill", "app.main", "--emit"], Some(body)),
            code,
        );
        assert_eq!(err["file"], "src/app.gleam");
    }
}

#[test]
fn gleam_fill_checks_reachable_effects_even_when_the_contract_allows_them() {
    let policy = POLICY.replace("main=[]", "main=['Print']");
    let dir = project(
        &policy,
        "pub fn main() -> Int { log() }\nfn log() { echo 7 }",
    );
    rejected(edit(dir.path(), &["fill", "app.main"], Some("7")), "C005");
}

#[test]
fn gleam_fill_rechecks_with_the_pinned_library_and_refuses_library_edits() {
    let policy = POLICY.replace("exports=", "imports=['aiv/dict']\nexports=");
    let dir = project(
        &policy,
        "import aiv/dict\npub fn main() -> Int { dict.size(dict.new()) }",
    );
    let library = dir.path().join("src/aiv");
    fs::create_dir(&library).unwrap();
    let dict = library.join("dict.gleam");
    fs::write(
        &dict,
        include_str!("../../../packages/collections/dict.gleam"),
    )
    .unwrap();
    let out = edit(
        dir.path(),
        &["fill", "app.main"],
        Some("dict.size(dict.new()) + 1"),
    );
    assert!(out.status.success(), "{out:?}");
    rejected(edit(dir.path(), &["focus", "aiv/dict.new"], None), "C002");
    fs::write(dict, "// modified\n").unwrap();
    rejected(edit(dir.path(), &["focus", "app.main"], None), "A004");
}

#[cfg(unix)]
#[test]
fn gleam_editor_refuses_a_symlinked_policy() {
    let dir = project(POLICY, SOURCE);
    let policy = dir.path().join("aiv.toml");
    fs::rename(&policy, dir.path().join("original.toml")).unwrap();
    std::os::unix::fs::symlink("original.toml", policy).unwrap();
    rejected(edit(dir.path(), &["focus", "app.main"], None), "A000");
}
