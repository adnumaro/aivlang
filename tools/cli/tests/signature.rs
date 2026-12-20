//! A type query for one operation need not include its intent or call graph.
use std::{fs, path::Path, process::Command};

fn signature(project: &Path, operation: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["describe", operation])
        .arg(project)
        .arg("--signature")
        .output()
        .unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn private_json_helper_has_a_signature_without_becoming_an_edit_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=3\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.aivl"),
        "main r = pick(r, \"label\")\npick record key = json.get(record, key)\n",
    )
    .unwrap();
    assert_eq!(
        signature(root, "main.pick"),
        "main.pick(record:json.Value,key:String)->json.Value\n"
    );
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(["teach", "main.pick"])
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(String::from_utf8(out.stderr).unwrap().contains("C002"));
}

#[test]
fn nominal_inputs_and_effect_rows_use_the_checked_types() {
    assert_eq!(
        signature(Path::new("../../examples/approval"), "main.allowed"),
        "main.allowed(chapter:domain.Chapter,policy:domain.Policy)->Bool\n"
    );
    assert_eq!(
        signature(Path::new("../../examples/sigils"), "main.main"),
        "main.main()->Nil!Print,Trace\n"
    );
}

#[test]
fn signature_and_json_are_exclusive_before_loading_the_project() {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["describe", "main.main", "--json", "--signature"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(out.stdout.is_empty());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains("--signature") && error.contains("--json"));
}
