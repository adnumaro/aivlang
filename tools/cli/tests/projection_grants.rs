#![cfg(feature = "server")]
//! Exercise the packaged directory check without sockets, a database or credentials.
#![cfg(unix)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

mod projects;

fn kit(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[])
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?} {out:?}");
    out.stdout
}

fn workshop() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    kit(dir.path(), &["new", "workshop", "--web"]);
    dir
}

fn fill(root: &Path, form: &str, value: &str) {
    projects::fill(&root.join("workshop"), form, &[value]);
}

fn inspect(root: &Path) -> Value {
    serde_json::from_slice(&kit(root, &["inspect", "workshop", "--json"])).unwrap()
}

fn directory(report: &Value) -> String {
    json!({
        "namespace":"demo", "policy":report["access"]["policy"].as_str().unwrap(),
        "tokens":{}, "records":{"a":{"owner":"alice","members":["bob"],"editors":["cam"],
                                     "revision":0,"approvals":[]}}
    })
    .to_string()
}

// Reuse the same directory contents except for the policy. Require both the
// denial and a successful check of the exact approved bytes on the same host.
fn verify(root: &Path, previous: &Value, current: &Value) {
    assert_ne!(previous["access"]["policy"], current["access"]["policy"]);
    kit(root, &["build", "workshop"]);
    let file = tempfile::NamedTempFile::new_in(root).unwrap();
    for (report, code) in [(previous, 1), (current, 0)] {
        let bytes = directory(report);
        fs::write(file.path(), &bytes).unwrap();
        let out = aivlang::beam_command("escript", &[])
            .current_dir(root)
            .args(["workshop/build/task.escript", "--grant-check", "demo"])
            .env("AIV_IDENTITY_FILE", file.path().canonicalize().unwrap())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        if code == 0 {
            let hash: String = Sha256::digest(bytes.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(out.stdout, hash.as_bytes());
        } else {
            assert!(out.stdout.is_empty());
        }
    }
}

#[test]
fn widening_a_generated_query_requires_a_new_directory_policy() {
    let dir = workshop();
    let root = dir.path();
    let old = inspect(root);
    fill(root, "queries/estimate", "reads+=title");
    let new = inspect(root);
    assert_eq!(
        new["web"]["queries"]["estimate"]["read"],
        json!(["effort", "status", "title"])
    );
    assert_eq!(old["access"]["read"], new["access"]["read"]);
    verify(root, &old, &new);
}

#[test]
fn a_directory_of_a_stricter_role_is_refused_and_the_first_one_fits_again() {
    let dir = workshop();
    let root = dir.path();
    let first = inspect(root);
    fill(root, "access/task", "title=editor");
    let restricted = inspect(root);
    assert_eq!(restricted["access"]["read"]["title"], "editor");
    assert_eq!(first["access"]["read"]["title"], "member");
    assert_eq!(restricted["web"], first["web"]);
    assert_eq!(restricted["transaction"], first["transaction"]);
    fill(root, "access/task", "title=member");
    assert_eq!(inspect(root), first);
    verify(root, &restricted, &first);
}

#[test]
fn sql_disclosure_needs_a_new_policy_even_for_a_named_owner_field() {
    let dir = workshop();
    let root = dir.path();
    let old = inspect(root);
    fill(root, "access/task", "sql.plaintext=notes");
    let exposed = inspect(root);
    assert_eq!(old["access"]["read"], exposed["access"]["read"]);
    assert_eq!(old["web"], exposed["web"]);
    assert_eq!(exposed["storage"]["sql_plaintext"], json!(["notes"]));
    verify(root, &old, &exposed);
}

#[test]
fn adding_a_member_field_and_renaming_its_nested_type_each_require_new_grants() {
    let dir = workshop();
    let root = dir.path();
    let original = inspect(root);
    let domain = root.join("workshop/src/domain.aivl");
    let extended = fs::read_to_string(&domain).unwrap().replace(
        "notes String",
        "notes String, events List(Result(Scan, Nil))",
    ) + "Scan(time Int)\n";
    fs::write(&domain, &extended).unwrap();
    let implicit = inspect(root);
    assert_eq!(implicit["access"]["read"]["events"], "owner");
    assert_ne!(original["access"]["policy"], implicit["access"]["policy"]);
    assert_eq!(original["web"]["queries"], implicit["web"]["queries"]);

    fill(root, "access/task", "events=member");
    let added = inspect(root);
    assert_eq!(added["access"]["read"]["events"], "member");
    assert_eq!(original["web"]["queries"], added["web"]["queries"]);
    assert_ne!(original["transaction"], added["transaction"]);
    assert_eq!(implicit["transaction"], added["transaction"]);
    verify(root, &implicit, &added);

    // Keep the constructor tag, fields, nested wrappers and all roles unchanged.
    let renamed = extended
        .replace("Scan(time", "Receipt = Scan(time")
        .replace("Result(Scan,", "Result(Receipt,");
    fs::write(domain, renamed).unwrap();
    let changed = inspect(root);
    assert_eq!(added["access"]["read"], changed["access"]["read"]);
    assert_eq!(added["web"], changed["web"]);
    assert_ne!(added["transaction"], changed["transaction"]);
    verify(root, &added, &changed);
}

#[test]
fn extending_a_selected_nested_record_requires_new_grants() {
    let dir = workshop();
    let root = dir.path();
    let domain = root.join("workshop/src/domain.aivl");
    let initial = fs::read_to_string(&domain).unwrap().replace(
        "notes String",
        "notes String, events List(Result(Scan, Nil))",
    ) + "Scan(time Int)\n";
    fs::write(&domain, &initial).unwrap();
    fill(root, "access/task", "events=member");
    fill(root, "queries/estimate", "reads+=events");
    let before = inspect(root);

    // The owner-only label at the root does not restrict a field of Scan.
    fs::write(
        &domain,
        initial.replace("time Int", "time Int, notes String"),
    )
    .unwrap();
    let after = inspect(root);
    assert_eq!(before["access"]["read"], after["access"]["read"]);
    assert_eq!(after["access"]["read"]["notes"], "owner");
    assert_eq!(before["web"]["queries"], after["web"]["queries"]);
    assert_eq!(
        after["web"]["queries"]["estimate"]["read"],
        json!(["effort", "events", "status"])
    );
    let api: Value = serde_json::from_slice(&kit(root, &["inspect", "workshop", "--web"])).unwrap();
    let schema = &api["paths"]["/tasks/{key}"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"];
    let member = &schema["properties"]["value"]["anyOf"][0];
    assert_eq!(member["x-aiv-role"], "member");
    assert!(member["properties"].get("notes").is_none());
    let scan = &member["properties"]["events"]["items"]["anyOf"][0];
    assert_eq!(scan["properties"]["notes"]["type"], "string");
    assert_ne!(
        before["transaction"]["namespace_shape"],
        after["transaction"]["namespace_shape"]
    );
    verify(root, &before, &after);
}
