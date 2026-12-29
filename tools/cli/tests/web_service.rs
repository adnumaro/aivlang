//! What a web service offers, through the CLI and without a database or credentials.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

mod projects;

/// The service of the example with some values of its form changed.
fn tasks(web: &[&str]) -> tempfile::TempDir {
    let dir = projects::example("tasks");
    projects::fill(dir.path(), "web/tasks", web);
    dir
}

fn read(root: &Path, args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .env_clear()
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    let (json, empty) = if success {
        (out.stdout, out.stderr)
    } else {
        (out.stderr, out.stdout)
    };
    assert!(empty.is_empty());
    serde_json::from_slice(&json).unwrap()
}

fn reports(root: &Path) -> (Value, Value) {
    (
        read(root, &["inspect", "--json"], true),
        read(root, &["inspect", "--web"], true),
    )
}

fn inspect(web: &[&str]) -> (Value, Value) {
    reports(tasks(web).path())
}

#[test]
fn a_list_of_the_records_is_an_explicit_grant() {
    let original = inspect(&[]);
    assert!(original.0["web"].get("collection").is_none());
    assert!(original.1["paths"].get("/tasks").is_none());
    let (report, doc) = inspect(&["list=true"]);
    assert_ne!(report["access"]["policy"], original.0["access"]["policy"]);
    assert_eq!(report["transaction"], original.0["transaction"]);
    assert_eq!(report["web"]["queries"], original.0["web"]["queries"]);
    assert_eq!(
        report["web"]["collection"],
        json!({"method":"GET","path":"/tasks","read":["key","version"],
               "default_limit":20,"max_limit":100})
    );
    assert_eq!(doc["security"], json!([{"bearer":[]}]));
    let route = &doc["paths"]["/tasks"];
    assert_eq!(route.as_object().unwrap().len(), 1);
    let get = &route["get"];
    assert!(get.get("requestBody").is_none());
    assert!(get.get("security").is_none());
    let params = get["parameters"].as_array().unwrap();
    assert_eq!(params.len(), 2);
    assert!(
        params
            .iter()
            .all(|p| p["in"] == "query" && p["required"] != true)
    );
    assert_eq!(params[0]["name"], "limit");
    assert_eq!(
        params[0]["schema"],
        json!({"type":"integer","minimum":1,"maximum":100,"default":20})
    );
    assert_eq!(params[1]["name"], "after");
    let key = &doc["paths"]["/tasks/{key}"]["get"]["parameters"][0]["schema"];
    assert_eq!(params[1]["schema"], *key);
    let page = &get["responses"]["200"]["content"]["application/json"]["schema"];
    assert_eq!(page["required"], json!(["items", "next"]));
    assert_eq!(page["additionalProperties"], false);
    let props = &page["properties"];
    assert_eq!(props["next"]["anyOf"], json!([key,{"type":"null"}]));
    assert_eq!(props["items"]["maxItems"], 100);
    let item = &props["items"]["items"];
    assert_eq!(item["required"], json!(["key", "version"]));
    assert_eq!(item["additionalProperties"], false);
    assert_eq!(
        item["properties"],
        json!({"key":key,"version":{"type":"integer","minimum":1,"maximum":i64::MAX}})
    );
}

#[test]
fn owned_mode_and_quota_bind_the_forms_separately_from_the_types() {
    let (report, _) = inspect(&["list=true", "owned=2"]);
    let records = &report["records"];
    assert_eq!((&records["identity"], &records["request_ids"]), (&json!("database"), &json!("per_person_and_record")));
    let task = &records["kinds"][0];
    assert_eq!((&task["owned"], &task["write"], &task["address"]), (&json!(2), &json!("owner"), &json!("/tasks")));
    let (ordinary, doc) = inspect(&["list=true"]);
    assert_eq!(ordinary["records"], Value::Null);
    assert!(doc["paths"]["/tasks"].get("post").is_none());
    assert_ne!(ordinary["transaction"]["namespace_shape"], report["transaction"]["namespace_shape"]);
    // What a person may do is in the forms, which an operator activates. The namespace stays.
    for other in ["owned=1", "owned=100000"] {
        let (other, _) = inspect(&["list=true", other]);
        assert_ne!(other["records"]["policy"], records["policy"]);
        assert_eq!(other["transaction"], report["transaction"]);
    }
    // The form has the name of the address.
    let dir = projects::example("tasks");
    fs::remove_file(dir.path().join("contracts/web/tasks.aivf")).unwrap();
    projects::fill(dir.path(), "web/private_tasks", &["list=true", "owned=2"]);
    let (renamed, _) = reports(dir.path());
    assert_eq!(renamed["records"]["kinds"][0]["address"], "/private_tasks");
    assert_eq!(renamed["transaction"], report["transaction"]);
}

#[test]
fn owned_openapi_has_host_assigned_keys_and_exact_creation_receipts() {
    let (_, doc) = inspect(&["list=true", "owned=2"]);
    let routes = &doc["paths"];
    let collection = &routes["/tasks"];
    let record = &routes["/tasks/{key}"];
    let query = &routes["/tasks/{key}/estimate"]["post"];
    let post = &collection["post"];
    let put = &record["put"];
    let body = |v: &Value| v["content"]["application/json"]["schema"].clone();
    let response = |op: &Value| body(&op["responses"]["200"]);
    assert_eq!(doc["security"], json!([{"bearer":[]}]));
    assert!(post.get("security").is_none());
    assert!(post.get("parameters").is_none());
    assert_eq!(post["x-aiv-owner-quota"], 2);
    assert_eq!(post["requestBody"]["required"], true);
    let create = body(&post["requestBody"]);
    let update = body(&put["requestBody"]);
    assert_eq!(create["additionalProperties"], false);
    assert_eq!(create["required"], json!(["id", "value"]));
    assert_eq!(create["properties"]["value"], update["properties"]["value"]);
    assert_eq!(update["properties"]["version"]["minimum"], 1);
    // Saving the first value again is a successful write at reader version 1.
    // Every route that carries this number must describe that same range.
    let version = &update["properties"]["version"];
    assert_eq!(version["maximum"], (1_u64 << 53) - 1);
    for op in [&record["get"], put, query] {
        assert_eq!(response(op)["properties"]["version"], *version);
    }
    let receipt = response(post);
    assert_eq!(receipt["additionalProperties"], false);
    assert_eq!(
        receipt["required"],
        json!(["commit", "id", "key", "version"])
    );
    assert_eq!(receipt["properties"]["commit"]["const"], true);
    assert_eq!(receipt["properties"]["version"]["const"], 1);
    let key = &receipt["properties"]["key"];
    assert_eq!(key["pattern"], "^[0-9a-f]{32}$");
    for op in [&record["get"], put, query] {
        assert_eq!(op["parameters"][0]["schema"], *key);
        assert_eq!(response(op)["properties"]["key"], *key);
    }
    let views = &response(&record["get"])["properties"]["value"]["anyOf"];
    assert_eq!(views.as_array().unwrap().len(), 1);
    assert_eq!(views[0]["x-aiv-role"], "owner");
    assert_eq!(views[0]["properties"]["notes"]["type"], "string");
    let page = response(&collection["get"]);
    assert_eq!(
        page["properties"]["items"]["items"]["properties"]["key"],
        *key
    );
    // A position is no key. With the people in the database it says nothing.
    assert_eq!(page["properties"]["next"]["anyOf"][0]["pattern"], "^[A-Za-z0-9._:-]{1,128}$");
    assert_eq!(page["properties"]["items"]["maxItems"], 2);
    // The exclusive lower bound can still be an arbitrary valid web key.
    assert_ne!(collection["get"]["parameters"][1]["schema"], *key);
}

fn refused(root: &Path, code: &str, hint: &str) {
    let issue = read(root, &["check", "--json"], false);
    assert_eq!(issue["code"], code, "{issue}");
    assert!(issue["message"].as_str().unwrap().contains(hint), "{issue}");
}

#[test]
fn owned_rejects_publication_and_plaintext_projections() {
    let dir = tasks(&["list=true", "owned=2"]);
    projects::fill(dir.path(), "access/task", &["sql.plaintext=notes"]);
    refused(dir.path(), "U017", "sql.plaintext");
    let dir = projects::example("review");
    projects::fill(dir.path(), "access/document", &["sql.plaintext=none"]);
    projects::fill(dir.path(), "web/docs", &["list=true", "owned=2"]);
    refused(dir.path(), "U017", "publish.field");
}

#[test]
fn a_helper_stays_private_without_a_form_of_a_query() {
    let dir = projects::example("tasks");
    let (original, _) = reports(dir.path());
    fs::remove_dir_all(dir.path().join("contracts/queries")).unwrap();
    let (report, doc) = reports(dir.path());
    assert_eq!(report["web"]["queries"], json!({}));
    assert!(doc["paths"].get("/tasks/{key}/estimate").is_none());
    assert_eq!(report["transaction"], original["transaction"]);
    assert_ne!(report["access"]["policy"], original["access"]["policy"]);
}

#[test]
fn a_service_never_infers_authority_from_application_code() {
    let dir = projects::example("tasks");
    fs::remove_dir_all(dir.path().join("contracts/access")).unwrap();
    refused(dir.path(), "U015", "aivk form access/RECORD");
    for (section, code) in [("postgres", "P401"), ("encryption", "P401")] {
        let dir = projects::example("tasks");
        let file = dir.path().join("aiv.toml");
        let mut config: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
        config.remove(section).unwrap();
        fs::write(file, config.to_string()).unwrap();
        refused(dir.path(), code, "");
    }
    for (file, before, after, code) in [
        (
            "src/domain.aivl",
            "Summary(effort ",
            "Summary(notes String, effort ",
            "H005",
        ),
        (
            "src/task.aivl",
            "hours =",
            "_ = print(\"leak\")\n  hours =",
            "A002",
        ),
    ] {
        let dir = projects::example("tasks");
        projects::edit(dir.path(), file, before, after);
        refused(dir.path(), code, "");
    }
    let dir = projects::example("tasks");
    fs::write(dir.path().join("src/rogue.aivl"), "extra = 1\n").unwrap();
    refused(dir.path(), "A001", "");
}
