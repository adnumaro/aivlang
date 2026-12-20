//! Inspect the public document contract without a database or credentials.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const PROJECT: &str = "/projects/{key}";
const FLOW: &str = "/projects/{key}/flows/{item}";

fn inspect(project: impl AsRef<Path>) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(project)
        .args(["inspect", "--web"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn body(message: &Value) -> &Value {
    &message["content"]["application/json"]["schema"]
}

fn response(op: &Value) -> &Value {
    body(&op["responses"]["200"])
}

#[test]
fn metadata_cannot_replace_independent_documents() {
    let api = inspect("../../examples/documents");
    let paths = &api["paths"];
    assert_eq!(api["security"], json!([{"bearer":[]}]));
    assert!(paths.get(format!("{PROJECT}/changes")).is_none());
    for collection in ["nodes", "connections", "pins", "layers"] {
        assert!(
            paths
                .as_object()
                .unwrap()
                .keys()
                .all(|path| !path.starts_with(&format!("{PROJECT}/{collection}")))
        );
    }
    let parent = &paths[PROJECT];
    let put = &parent["put"];
    let write = &body(&put["requestBody"])["properties"];
    assert_eq!(write["version"]["const"], 0);
    assert_eq!(put["x-aiv-write"], "owner");
    assert_eq!(response(put)["properties"]["version"]["const"], 1);
    let read = &response(&parent["get"])["properties"];
    assert_eq!(read["version"]["const"], 1);
    assert_eq!(
        response(&paths["/projects"]["get"])["properties"]["items"]["items"]["properties"]["version"],
        read["version"]
    );
    assert_eq!(write["value"]["properties"]["title"]["type"], "string");
    assert_eq!(write["value"]["required"], json!(["title"]));
    for name in [
        "sheets",
        "flows",
        "nodes",
        "connections",
        "scenes",
        "layers",
        "pins",
        "notes",
    ] {
        assert!(write["value"]["properties"].get(name).is_none());
        for view in read["value"]["anyOf"].as_array().unwrap() {
            assert!(view["properties"].get(name).is_none());
        }
    }
    let aggregate = inspect("../../examples/narrative");
    assert!(aggregate["paths"][format!("{PROJECT}/changes")]["post"].is_object());
    assert!(aggregate["paths"].get(format!("{FLOW}/changes")).is_none());
}

#[test]
fn document_reads_changes_and_events_agree_on_scope_and_permissions() {
    let api = inspect("../../examples/documents");
    let paths = &api["paths"];
    for (root, fields, room) in [
        ("flows", json!(["connections", "flows", "nodes"]), true),
        ("scenes", json!(["layers", "pins", "scenes"]), true),
        ("sheets", json!(["sheets"]), false),
        ("notes", json!(["notes"]), false),
    ] {
        let route = format!("{PROJECT}/{root}");
        let detail = format!("{route}/{{item}}");
        let (reader, writer) = if root == "notes" {
            ("owner", "owner")
        } else {
            ("member", "editor")
        };
        let list = &paths[&route]["get"];
        assert_eq!(list["x-aiv-read"], reader);
        assert_eq!(list["parameters"].as_array().unwrap().len(), 3);
        let page = response(list);
        assert_eq!(page["required"], json!(["items", "next"]));
        let entry = &page["properties"]["items"]["items"];
        assert_eq!(entry["required"], json!(["id", "version"]));
        assert_eq!(list["parameters"][2]["schema"], entry["properties"]["id"]);
        let get = &paths[&detail]["get"];
        assert_eq!(get["x-aiv-read"], reader);
        assert_eq!(get["x-aiv-revision-scope"], "document");
        assert_eq!(
            response(get)["properties"]["version"],
            entry["properties"]["version"]
        );
        let value = &response(get)["properties"]["value"];
        assert_eq!(value["additionalProperties"], false);
        assert_eq!(value["required"], fields);
        assert_eq!(value["properties"][root]["minItems"], 1);
        assert_eq!(value["properties"][root]["maxItems"], 1);
        let post = &paths[format!("{detail}/changes")]["post"];
        assert_eq!(post["parameters"], get["parameters"]);
        assert_eq!(post["x-aiv-write"], writer);
        assert_eq!(
            post["x-aiv-request-scope"],
            "per_actor_project_and_document"
        );
        assert_eq!(post["x-aiv-edit-window"], 16);
        assert_eq!(post["x-aiv-max-changed-targets"], 64);
        assert_eq!(post["x-aiv-max-uses-per-source-root"], 1024);
        assert_eq!(
            response(post)["properties"]["version"],
            entry["properties"]["version"]
        );
        let schema = body(&post["requestBody"]);
        assert_eq!(schema["if"]["properties"]["version"]["const"], 0);
        let create = &schema["then"]["properties"]["changes"];
        assert_eq!(create["items"]["required"], json!(["put"]));
        assert_eq!(
            create["contains"]["properties"]["collection"]["const"],
            root
        );
        assert_eq!(create["minContains"], 1);
        assert_eq!(create["maxContains"], 1);
        let request = &schema["properties"];
        assert_eq!(request["version"]["minimum"], 0);
        assert_eq!(request["changes"]["maxItems"], 64);
        let variants = request["changes"]["items"]["oneOf"].as_array().unwrap();
        assert_eq!(variants.len(), 3 * fields.as_array().unwrap().len());
        for variant in variants {
            assert_eq!(variant["x-aiv-write"], writer);
            let props = &variant["properties"];
            let name = &props["collection"]["const"];
            assert!(fields.as_array().unwrap().contains(name));
            if let Some(item) = props.get("put") {
                assert_eq!(*item, value["properties"][name.as_str().unwrap()]["items"]);
            }
        }
        for suffix in ["events", "presence"] {
            let op = &paths[format!("{detail}/{suffix}")]["get"];
            assert_eq!(op.is_object(), room);
            if room {
                assert_eq!(op["x-aiv-revision-scope"], "document");
                assert_eq!(op["x-aiv-read"], reader);
                assert_eq!(op["parameters"], get["parameters"]);
            }
        }
    }
    for (path, operations) in paths.as_object().unwrap() {
        let allow = if path == PROJECT {
            "GET, PUT"
        } else if path.ends_with("/presence") {
            "GET, POST"
        } else if path.ends_with("/changes") {
            "POST"
        } else {
            "GET"
        };
        for op in operations.as_object().unwrap().values() {
            assert_eq!(
                op["responses"]["405"]["headers"]["Allow"]["schema"]["const"],
                allow
            );
        }
    }
}

#[test]
fn references_locate_the_source_document_without_borrowing_its_revision() {
    let api = inspect("../../examples/documents");
    let paths = &api["paths"];
    let nodes = &response(&paths[FLOW]["get"])["properties"]["value"]["properties"]["nodes"];
    assert_eq!(nodes["x-aiv-within"], "flow");
    assert_eq!(
        nodes["items"]["properties"]["speaker"]["x-aiv-ref"],
        "sheets"
    );
    let pins = &response(&paths[format!("{PROJECT}/scenes/{{item}}")]["get"])["properties"]["value"]
        ["properties"]["pins"];
    assert_eq!(pins["x-aiv-within"], "scene");
    assert_eq!(pins["items"]["properties"]["sheet"]["x-aiv-ref"], "sheets");
    let refs = &paths[format!("{PROJECT}/sheets/{{item}}/references")]["get"];
    assert_eq!(refs["x-aiv-revision-scope"], "references");
    let page = &response(refs)["properties"];
    assert_eq!(page["version"]["minimum"], 0);
    let usage = &page["items"]["items"];
    assert_eq!(
        usage["required"],
        json!(["collection", "document", "field", "id", "item"])
    );
    assert_eq!(usage["additionalProperties"], false);
    assert_eq!(refs["parameters"][3]["name"], "after");
    assert_eq!(refs["parameters"][3]["schema"], page["next"]["anyOf"][0]);
    assert_eq!(refs["parameters"][3]["schema"]["maxLength"], 604);
    assert_eq!(
        refs["parameters"][3]["schema"]["pattern"],
        "^[A-Za-z0-9_-]+$"
    );
}

#[test]
fn independent_versions_work_without_rooms_or_partial_edits() {
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new("../../examples/documents");
    let config = fs::read_to_string(source.join("aiv.toml")).unwrap();
    let strict = config
        .lines()
        .filter(|line| !line.trim_start().starts_with("collaborate"))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(dir.path().join("aiv.toml"), strict).unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in ["src/domain.aivl", "src/project.aivl"] {
        fs::copy(source.join(file), dir.path().join(file)).unwrap();
    }
    let api = inspect(dir.path());
    let paths = &api["paths"];
    assert!(paths.get(format!("{FLOW}/events")).is_none());
    let post = &paths[format!("{FLOW}/changes")]["post"];
    assert!(post.get("x-aiv-edit-window").is_none());
    let conflict = body(&post["responses"]["409"]);
    assert_eq!(conflict["required"], json!(["error", "version"]));
    assert_eq!(conflict["properties"]["version"]["minimum"], 0);
    let changes = &body(&post["requestBody"])["properties"]["changes"];
    assert!(
        changes["items"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["properties"].get("edit").is_none())
    );
}
