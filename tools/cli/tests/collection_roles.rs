//! Who reads and writes the lists of a record, through the offline compiler.
use serde_json::Value;
use std::{path::Path, process::Command};
use tempfile::TempDir;

mod projects;

const SHARED: &str = "narrative";
const DOCUMENTS: &str = "documents";

/// An example with some values of its forms changed.
fn changed(example: &str, forms: &[(&str, &[&str])]) -> TempDir {
    let dir = projects::example(example);
    for (form, values) in forms {
        projects::fill(dir.path(), form, values);
    }
    dir
}

fn inspect(root: &Path, flag: &str, ok: bool) -> Value {
    let out = Command::new(projects::KIT)
        .env_clear()
        .current_dir(root)
        .args(["inspect", flag])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn reject(example: &str, forms: &[(&str, &[&str])], code: &str, hint: &str) {
    let issue = inspect(changed(example, forms).path(), "--json", false);
    assert_eq!(issue["code"], code, "{issue}");
    assert!(issue["message"].as_str().unwrap().contains(hint), "{issue}");
}

#[test]
fn shared_queries_cannot_use_editor_fields_or_span_document_revisions() {
    // Keep referring connections as restricted as their target nodes.
    let restricted: &[&str] = &["nodes=editor", "connections=editor"];
    reject(SHARED, &[("access/project", restricted)], "H002", "nodes");
    let own: &[&str] = &["document=true"];
    let documents = ["flows", "scenes", "sheets", "notes"].map(|list| format!("collections/{list}"));
    let mut forms: Vec<_> = documents.iter().map(|form| (&**form, own)).collect();
    forms.push(("collections/pins", &["within=scene"]));
    reject(SHARED, &forms, "H001", "document=true");
    let exposed: &[&str] = &["sql.plaintext=title"];
    reject(SHARED, &[("access/project", exposed)], "H001", "plaintext");
    let alone: &[&str] = &["rooms=false"];
    let owned: [(&str, &[&str]); 3] = [
        ("collections/flows", alone),
        ("collections/scenes", alone),
        ("web/projects", &["owned=2"]),
    ];
    reject(SHARED, &owned, "H001", "owner");
    // Refusing a deletion could reveal a private incoming reference.
    let hidden: [(&str, &[&str]); 2] = [
        ("access/project", &["pins=owner"]),
        ("collections/pins", &["write=owner"]),
    ];
    reject(SHARED, &hidden, "H001", "referring collection pins");
}

#[test]
fn document_children_share_root_grants_and_rooms_never_confer_edit_rights() {
    let query: &[&str] = &["operation=project.main", "reads=nodes, sheets"];
    reject(DOCUMENTS, &[("queries/dialogue", query)], "H001", "document=true");
    let mismatch: &[&str] = &["pins=editor"];
    reject(DOCUMENTS, &[("access/project", mismatch)], "H001", "identical");
    let writes: &[&str] = &["write=owner"];
    reject(DOCUMENTS, &[("collections/nodes", writes)], "H001", "identical");
    let rooms: &[&str] = &["rooms=true"];
    reject(DOCUMENTS, &[("collections/notes", rooms)], "H001", "only the owner can read");

    let original = inspect(projects::example(DOCUMENTS).path(), "--json", true);
    let lists = original["web"]["collections"].as_object().unwrap();
    let lists: Vec<_> = lists.keys().map(|list| format!("collections/{list}")).collect();
    let forms: Vec<_> = lists.iter().map(|form| (&**form, writes)).collect();
    let dir = changed(DOCUMENTS, &forms);
    let report = inspect(dir.path(), "--json", true);
    assert_eq!(report["transaction"], original["transaction"]);
    assert_eq!(report["storage"], original["storage"]);
    assert_eq!(report["access"]["read"], original["access"]["read"]);
    assert_eq!(report["web"]["collaborate"], original["web"]["collaborate"]);
    assert_ne!(report["access"]["policy"], original["access"]["policy"]);
    let api = inspect(dir.path(), "--web", true);
    let post = &api["paths"]["/projects/{key}/flows/{item}/changes"]["post"];
    assert_eq!(post["x-aiv-read"], "member");
    assert_eq!(post["x-aiv-write"], "owner");
}
