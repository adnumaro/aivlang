//! Compare the two declarations through the CLI without a database or credentials.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const TASKS: &str = r#"edition = 4

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_TASKS_KEY"

[postgres]
role = "aiv_tasks"

[access]
read = { title = "member", status = "member", effort = "member", notes = "owner" }

[web]
base = "/tasks"
service = "task"
queries = ["estimate"]
"#;

const PARCELS: &str = r#"edition = 3

[access]
read = { destination = "member", weight = "member" }

[web]
base = "/parcels"
service = "parcel"
queries = ["quote"]

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_PARCELS_KEY"

[postgres]
role = "aiv_parcels"
"#;

fn project(root: &str, config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("aiv.toml"), config).unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    for file in fs::read_dir(Path::new(root).join("src")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), src.join(file.file_name())).unwrap();
    }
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

#[test]
fn service_and_explicit_modules_agree_on_policy_storage_effects_and_http() {
    for (root, config) in [
        ("../../examples/tasks", TASKS),
        ("../../bench/web/parcels", PARCELS),
    ] {
        let short = project(root, config);
        for args in [
            ["check", "--json"],
            ["inspect", "--json"],
            ["inspect", "--web"],
        ] {
            assert_eq!(
                read(short.path(), &args, true),
                read(Path::new(root), &args, true),
                "{root} {args:?}"
            );
        }
    }
}

fn inspect(config: &str) -> (Value, Value) {
    let dir = project("../../examples/tasks", config);
    (
        read(dir.path(), &["inspect", "--json"], true),
        read(dir.path(), &["inspect", "--web"], true),
    )
}

#[test]
fn collection_is_an_explicit_grant_in_both_manifest_forms() {
    let setting = |config: &str, value: &str| {
        config.replace("[web]", &format!("[web]\ncollection = {value}"))
    };
    let original = inspect(TASKS);
    assert!(original.0["web"].get("collection").is_none());
    assert!(original.1["paths"].get("/tasks").is_none());
    assert_eq!(inspect(&setting(TASKS, "false")), original);

    let explicit = include_str!("../../../examples/tasks/aiv.toml");
    let enabled = inspect(&setting(TASKS, "true"));
    assert_eq!(inspect(&setting(explicit, "true")), enabled);
    let (report, doc) = enabled;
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
fn owned_mode_and_quota_bind_storage_separately_from_routes() {
    let collection = format!("{TASKS}collection = true\n");
    let config = format!("{collection}owned = 2");
    let explicit = include_str!("../../../examples/tasks/aiv.toml")
        .replace("[web]", "[web]\ncollection = true\nowned = 2");
    let private = inspect(&config);
    assert_eq!(inspect(&explicit), private);
    let (report, _) = private;
    assert_eq!(report["access"]["identity"], "operator_owners");
    assert_eq!(report["access"]["delivery"], "owner_only");
    assert_eq!(report["web"]["get"], "owner");
    assert_eq!(report["web"]["put"], "owner_update");
    assert_eq!(
        report["web"]["owned"],
        json!({"method":"POST","path":"/tasks","quota":2,"key":"host","request_ids":"per_owner"})
    );
    let (ordinary, doc) = inspect(&collection);
    assert!(ordinary["web"].get("owned").is_none());
    assert!(doc["paths"]["/tasks"].get("post").is_none());
    assert_eq!(report["web"]["queries"], ordinary["web"]["queries"]);
    for other in [
        ordinary,
        inspect(&format!("{collection}owned = 1")).0,
        inspect(&format!("{collection}owned = 64")).0,
    ] {
        assert_ne!(other["access"]["policy"], report["access"]["policy"]);
        assert_ne!(
            other["transaction"]["namespace_shape"],
            report["transaction"]["namespace_shape"]
        );
    }
    let (renamed, _) = inspect(&config.replace("/tasks", "/private_tasks"));
    assert_ne!(renamed["access"]["policy"], report["access"]["policy"]);
    assert_eq!(renamed["transaction"], report["transaction"]);
}

#[test]
fn owned_openapi_has_host_assigned_keys_and_exact_creation_receipts() {
    let (_, doc) = inspect(&format!("{TASKS}collection = true\nowned = 2"));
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
    assert_eq!(response(put)["properties"]["version"]["minimum"], 2);
    let receipt = response(post);
    assert_eq!(receipt["additionalProperties"], false);
    assert_eq!(
        receipt["required"],
        json!(["commit", "id", "key", "version"])
    );
    assert_eq!(receipt["properties"]["commit"]["const"], true);
    assert_eq!(receipt["properties"]["version"]["const"], 1);
    let key = &receipt["properties"]["key"];
    assert_eq!(key["pattern"], "^[0-9a-f]{64}[.](01|02)$");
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
    assert_eq!(page["properties"]["next"]["anyOf"][0], *key);
    assert_eq!(page["properties"]["items"]["maxItems"], 2);
    // The exclusive lower bound can still be an arbitrary valid web key.
    assert_ne!(collection["get"]["parameters"][1]["schema"], *key);
}

#[test]
fn owned_rejects_implicit_quotas_publication_and_plaintext_projections() {
    let reject = |root, config: &str, code: &str| {
        let dir = project(root, config);
        let issue = read(dir.path(), &["check", "--json"], false);
        assert_eq!(issue["code"], code, "{issue}");
        assert!(issue["message"].as_str().unwrap().contains("web.owned"));
        assert!(!issue.to_string().contains("private_marker"));
    };
    for (setting, code) in [
        ("owned = 2", "H001"),
        ("collection = false\nowned = 2", "H001"),
        ("collection = true\nowned = 0", "H001"),
        ("collection = true\nowned = 65", "H001"),
        ("collection = true\nowned = 256", "A000"),
        ("collection = true\nowned = -1", "A000"),
        ("collection = true\nowned = true", "A000"),
        ("collection = true\nowned = 'private_marker'", "A000"),
    ] {
        reject("../../examples/tasks", &format!("{TASKS}{setting}"), code);
    }
    let quota = "collection = true\nowned = 2";
    let projected = TASKS.replace("notes = \"owner\"", "notes = \"owner Exp\"");
    reject(
        "../../examples/tasks",
        &format!("{projected}{quota}"),
        "H001",
    );
    let publishing =
        include_str!("../../../examples/review/aiv.toml").replace("member Exp", "member");
    reject(
        "../../examples/review",
        &format!("{publishing}\n[web]\nbase = '/docs'\n{quota}"),
        "H001",
    );
}

#[test]
fn collection_rejects_non_boolean_settings_and_unguarded_access() {
    for (config, code) in [
        (format!("{TASKS}collection = 'true'"), "A000"),
        (format!("{TASKS}collection = 'private_marker'"), "A000"),
        (format!("{TASKS}collection = 1"), "A000"),
        (format!("{TASKS}collection = {{ limit = 100 }}"), "A000"),
        (
            "edition = 4\n[web]\nbase = '/tasks'\nservice = 'task'\ncollection = true".into(),
            "H001",
        ),
    ] {
        let dir = project("../../examples/tasks", &config);
        let issue = read(dir.path(), &["check", "--json"], false);
        assert_eq!(issue["code"], code, "{issue}");
        if code == "A000" {
            assert!(
                issue["message"]
                    .as_str()
                    .unwrap()
                    .contains("web.collection")
            );
            assert!(!issue.to_string().contains("private_marker"));
        }
    }
}

#[test]
fn omitted_queries_leave_helpers_private_and_storage_unchanged() {
    let short = project(
        "../../examples/tasks",
        TASKS.split_once("queries").unwrap().0,
    );
    let args = ["inspect", "--json"];
    let report = read(short.path(), &args, true);
    let original = read(Path::new("../../examples/tasks"), &args, true);
    assert_eq!(report["web"]["queries"], json!({}));
    assert_eq!(report["modules"]["task"]["exports"], json!(["main"]));
    assert_eq!(report["transaction"], original["transaction"]);
    assert_ne!(report["access"]["policy"], original["access"]["policy"]);
}

#[test]
fn service_never_infers_authority_from_application_code() {
    let reject = |dir: &tempfile::TempDir, code: &str| {
        let issue = read(dir.path(), &["check", "--json"], false);
        assert_eq!(issue["code"], code, "{issue}");
    };
    for (section, code) in [
        ("access", "H001"),
        ("postgres", "P401"),
        ("encryption", "P401"),
    ] {
        let mut config: toml::Table = TASKS.parse().unwrap();
        config.remove(section).unwrap();
        reject(&project("../../examples/tasks", &config.to_string()), code);
    }
    let dir = project("../../examples/tasks", TASKS);
    let src = dir.path().join("src");
    for (file, before, after, code) in [
        (
            "domain.aivl",
            "Summary(effort:",
            "Summary(notes: String, effort:",
            "H002",
        ),
        (
            "task.aivl",
            "let hours =",
            "let _ = ~p\"leak\"\n  let hours =",
            "A002",
        ),
    ] {
        let path = src.join(file);
        let original = fs::read_to_string(&path).unwrap();
        fs::write(&path, original.replace(before, after)).unwrap();
        reject(&dir, code);
        fs::write(path, original).unwrap();
    }
    fs::write(src.join("rogue.aivl"), "extra = 1\n").unwrap();
    reject(&dir, "A001");
}

#[test]
fn replay_inventory_attempt_and_isolate_the_forbidden_input() {
    let first = "../../bench/web/stock-first";
    let manifest = fs::read_to_string(format!("{first}/aiv.toml")).unwrap();
    assert_eq!(
        manifest,
        fs::read_to_string("../../bench/web/stock/aiv.toml").unwrap()
    );
    let dir = project(first, &manifest);
    let root = dir.path();
    let error = || read(root, &["check", "--json"], false)["code"].clone();
    assert_eq!(error(), "P001");
    let domain = root.join("src/domain.aivl");
    let commas = fs::read_to_string(&domain)
        .unwrap()
        .replace("String units: Int cost", "String, units: Int, cost")
        .replace("Bool left", "Bool, left");
    fs::write(domain, commas).unwrap();
    assert_eq!(error(), "P006");
    let service = fs::read_to_string("../../bench/web/stock/src/stock.aivl").unwrap();
    let wide = service.replace("view:domain.StockView", "view:domain.Stock");
    fs::write(root.join("src/stock.aivl"), wide).unwrap();
    let diagnostic = read(root, &["check", "--json"], false);
    assert_eq!(diagnostic["code"], "H002");
    assert!(diagnostic["message"].as_str().unwrap().contains("cost"));
    let fixed = read(
        Path::new("../../bench/web/stock"),
        &["inspect", "--json"],
        true,
    );
    assert_eq!(fixed["web"]["queries"]["quote"]["read"], json!(["units"]));
}

#[test]
fn compare_complete_programs_with_identical_sources() {
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    for (root, service, config, expected) in [
        (
            "../../examples/tasks",
            "task",
            TASKS,
            ((371, 371), (335, 335)),
        ),
        (
            "../../bench/web/parcels",
            "parcel",
            PARCELS,
            ((320, 319), (287, 286)),
        ),
    ] {
        let source = fs::read_to_string(format!("{root}/src/domain.aivl")).unwrap()
            + &fs::read_to_string(format!("{root}/src/{service}.aivl")).unwrap();
        let count = |s: &str| (o.encode_ordinary(s).len(), c.encode_ordinary(s).len());
        let full = fs::read_to_string(format!("{root}/aiv.toml")).unwrap();
        let explicit = count(&format!("{full}{source}"));
        let compact = count(&format!("{config}{source}"));
        println!("{service} (o200k_base, cl100k_base) {explicit:?} -> {compact:?}");
        println!("manifest alone {:?} -> {:?}", count(&full), count(config));
        assert_eq!((explicit, compact), expected, "{service}");
    }
}
