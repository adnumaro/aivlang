//! Compare reviewed collection contracts through the offline compiler.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const SHARED: &str = "../../examples/narrative";
const DOCUMENTS: &str = "../../examples/documents";

fn grouped(example: &str) -> (TempDir, Value) {
    let source = Path::new(example);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::copy(source.join("src/project.aivl"), src.join("project.aivl")).unwrap();
    let mut domain = fs::read_to_string(source.join("src/domain.aivl")).unwrap();
    let mut config: Value =
        toml::from_str(&fs::read_to_string(source.join("aiv.toml")).unwrap()).unwrap();
    config["access"] = json!({
        "member": ["title", "sheets", "flows", "nodes", "connections", "scenes", "layers", "pins"],
        "owner": ["notes"]
    });
    if example == SHARED {
        let view = "pub type Script { Script(nodes: List(Node), sheets: List(Sheet)) }\n";
        assert!(domain.contains(view));
        domain = domain.replace(view, "");
        config["web"]["queries"] = json!({"dialogue":["nodes", "sheets"]});
    }
    fs::write(src.join("domain.aivl"), domain).unwrap();
    (dir, config)
}

fn inspect(root: &Path, flag: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(root)
        .args(["inspect", flag])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn install(dir: &TempDir, config: &Value) {
    fs::write(
        dir.path().join("aiv.toml"),
        toml::to_string(config).unwrap(),
    )
    .unwrap();
}

fn reject(dir: &TempDir, config: &Value, code: &str, hint: &str) {
    install(dir, config);
    let issue = inspect(dir.path(), "--json", false);
    assert_eq!(issue["code"], code, "{issue}");
    assert!(issue["message"].as_str().unwrap().contains(hint), "{issue}");
}

#[test]
fn grouping_preserves_grants_layout_and_openapi_at_both_revision_scopes() {
    for example in [SHARED, DOCUMENTS] {
        let (dir, config) = grouped(example);
        install(&dir, &config);
        for flag in ["--json", "--web"] {
            assert_eq!(
                inspect(dir.path(), flag, true),
                inspect(Path::new(example), flag, true),
                "{example} {flag}"
            );
        }
    }
}

#[test]
fn shared_queries_cannot_use_editor_fields_or_span_document_revisions() {
    let (dir, config) = grouped(SHARED);
    // Keep referring connections as restricted as their target nodes.
    let mut restricted = config.clone();
    restricted["access"]["member"] =
        json!(["title", "sheets", "flows", "scenes", "layers", "pins"]);
    restricted["access"]["editor"] = json!(["nodes", "connections"]);
    reject(&dir, &restricted, "H002", "nodes");

    let mut documents = config.clone();
    documents["web"]["documents"] = json!(["flows", "scenes", "sheets", "notes"]);
    documents["web"]["collections"]["pins"]["within"] = json!("scene");
    reject(&dir, &documents, "H001", "web.documents");

    let mut exposed = config.clone();
    exposed["access"]["sql_plaintext"] = json!(["title"]);
    reject(&dir, &exposed, "H001", "plaintext");

    let mut owned = config.clone();
    owned["web"].as_object_mut().unwrap().remove("collaborate");
    owned["web"]["owned"] = json!(2);
    reject(&dir, &owned, "H001", "owner");

    // Refusing a deletion could reveal a private incoming reference.
    let mut hidden = config;
    hidden["access"]["member"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v != "pins");
    hidden["access"]["owner"] = json!(["notes", "pins"]);
    hidden["web"]["collections"]["pins"]["write"] = json!("owner");
    reject(&dir, &hidden, "H001", "referring collection pins");
}

#[test]
fn document_children_share_root_grants_and_rooms_never_confer_edit_rights() {
    let (dir, config) = grouped(DOCUMENTS);
    let mut named = config.clone();
    named["web"]["queries"] = json!({"dialogue":["nodes","sheets"]});
    reject(&dir, &named, "H001", "web.documents");
    let mut mismatch = config.clone();
    mismatch["access"]["member"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v != "pins");
    mismatch["access"]["editor"] = json!(["pins"]);
    reject(&dir, &mismatch, "H001", "identical");
    let mut writes = config.clone();
    writes["web"]["collections"]["nodes"]["write"] = json!("owner");
    reject(&dir, &writes, "H001", "identical");
    let mut rooms = config.clone();
    rooms["web"]["collaborate"] = json!(["flows", "notes"]);
    reject(&dir, &rooms, "H001", "Owner-only");

    let original = inspect(Path::new(DOCUMENTS), "--json", true);
    let mut restricted = config;
    for list in restricted["web"]["collections"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        list.as_object_mut().unwrap().remove("write");
    }
    install(&dir, &restricted);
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
