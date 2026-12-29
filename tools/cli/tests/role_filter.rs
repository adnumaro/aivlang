#![cfg(feature = "server")]
//! Check product witnesses against the field filter and policy emitted together by aivk.
use serde_json::{Value, json};
use std::{fs, process::Command};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FIELDS: [&str; 3] = ["title", "content", "status"];

fn output(cmd: &mut Command) -> Vec<u8> {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

fn service(roles: [&str; 3]) -> (tempfile::TempDir, Value) {
    let root = tempfile::tempdir().unwrap();
    let mut spec: toml::Table =
        toml::from_str(include_str!("../../../examples/review/product.toml")).unwrap();
    spec["document"]["status_exp"] = false.into();
    for (field, role) in FIELDS.into_iter().zip(roles) {
        spec["document"][field] = role.into();
    }
    fs::write(
        root.path().join("product.toml"),
        toml::to_string(&spec).unwrap(),
    )
    .unwrap();
    let mut derive = aivlang::beam_command(KIT, &[]);
    derive.current_dir(root.path()).args(["derive", "."]);
    let preview: Value = serde_json::from_slice(&output(&mut derive)).unwrap();
    output(derive.args([
        "--revision",
        preview["revision"].as_str().unwrap(),
        "--output",
        "service",
    ]));
    // Keep the abstract forms in this temporary package only.
    output(
        aivlang::beam_command(KIT, &[])
            .current_dir(root.path())
            .env(
                "ERL_FLAGS",
                "+S 1:1 +A 1 -env ERL_COMPILER_OPTIONS [debug_info]",
            )
            .args(["build", "service"]),
    );
    let rows = output(
        aivlang::beam_command("escript", &[])
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .arg("tests/fixtures/role_filter.escript")
            .arg(root.path().join("service/build/document.escript")),
    );
    (root, serde_json::from_slice(&rows).unwrap())
}

#[test]
fn read_witnesses_match_observed_changes_in_the_compiled_filter() {
    // Three rotations cover every directed role change on each field.
    let services = [
        service(["owner", "editor", "member"]),
        service(["editor", "member", "owner"]),
        service(["member", "owner", "editor"]),
    ];
    for (old, before) in &services {
        for (new, after) in &services {
            if old.path() == new.path() {
                continue;
            }
            let report: Value = serde_json::from_slice(&output(
                aivlang::beam_command(KIT, &[])
                    .arg("advise")
                    .arg(new.path())
                    .arg("--against")
                    .arg(old.path())
                    .arg("--json"),
            ))
            .unwrap();
            let witnesses = report["document_delta"]["witnesses"].as_array().unwrap();
            let mut observed = vec![];
            for role in ["member", "editor"] {
                for field in FIELDS {
                    let visible = |rows: &Value| rows[role].get(field).is_some();
                    if visible(before) != visible(after) {
                        observed.push(json!({"surface":"read","field":field,"input":role,
                            "before":visible(before),"after":visible(after)}));
                    }
                }
            }
            assert!(!observed.is_empty());
            assert_eq!(observed.len(), witnesses.len(), "{report}");
            for change in observed {
                assert!(witnesses.contains(&change), "missing {change} in {report}");
            }
        }
    }
}
