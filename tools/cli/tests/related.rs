//! Check the related collection contract offline, without identities or a database.
use serde_json::{Value, json};
use std::{fs, process::Command};

mod projects;

const DOMAIN: &str = r#"Status = Draft | Published
Shelf(id String, label String)
Book(id String, shelf String, parent Result(String, Nil), pages Int)
Catalog(title String, status Status, books List(Book), shelves List(Shelf))
Summary(title String)
"#;

const SERVICE: &str = r#"main key next Catalog prior =
  next.title == "" -> Reject("empty")
  _ -> Commit

books view Summary request Summary = view
changes view Summary request Summary = view
"#;

const CONFIG: &str = r#"[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_CATALOG_KEY"
[postgres]
role = "aiv_catalog"
[access]
read = { title = "member", books = "editor", shelves = "member" }
[web]
service = "catalog"
base = "/catalogs"
collection = true
[web.collections.books]
limit = 64
write = "editor"
refs = { shelf = "shelves", parent = "books" }
[web.collections.shelves]
limit = 256
"#;

fn inspect(config: &str, domain: &str, flag: &str, ok: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("domain.aivl"), domain).unwrap();
    fs::write(src.join("catalog.aivl"), SERVICE).unwrap();
    if let Err(issue) = projects::offered(dir.path(), config) {
        assert!(!ok, "{issue}\n{config}");
        return issue;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(dir.path())
        .args(["inspect", flag])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}\n{config}\n{domain}");
    let data = if ok { out.stdout } else { out.stderr };
    serde_json::from_slice(&data).unwrap()
}

fn report(config: &str) -> Value {
    inspect(config, DOMAIN, "--json", true)
}

#[test]
fn narrative_exposes_the_join_inputs_and_keeps_private_notes_out_of_dialogue() {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .args(["inspect", "../../examples/narrative", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let app: Value = serde_json::from_slice(&out.stdout).unwrap();
    let web = &app["web"];
    assert_eq!(
        web["queries"]["dialogue"],
        json!({"operation":"project.dialogue","read":["nodes","sheets"]})
    );
    assert_eq!(app["access"]["read"]["notes"], "owner");
    assert_eq!(web["collections"]["notes"]["write"], "owner");
    assert_eq!(
        web["collections"]["pins"]["refs"],
        json!({"layer":"layers","scene":"scenes","sheet":"sheets","flow":"flows"})
    );
}

fn denied(config: &str, domain: &str, code: &str) {
    let issue = inspect(config, domain, "--json", false);
    assert_eq!(issue["code"], code, "{issue}\n{config}\n{domain}");
    assert!(!issue.to_string().contains("private_marker"));
}

#[test]
fn both_manifest_forms_bind_structure_and_roles_separately() {
    let explicit = format!(
        "entry = 'catalog'\n[modules.domain]\ncalls = []\n[modules.catalog]\nimports = ['domain', 'aiv/tx']\nexports = ['main']\ncalls = []\n{}",
        CONFIG.replace("service = \"catalog\"", "")
    );
    let original = report(CONFIG);
    assert_eq!(original["access"]["request_ids"], "per_actor_and_record");
    assert_eq!(report(&explicit), original);
    assert_eq!(report(&format!("{CONFIG}write = 'owner'")), original);
    assert_eq!(
        original["web"]["collections"],
        json!({
            "books":{"limit":64,"write":"editor","refs":{"shelf":"shelves","parent":"books"}},
            "shelves":{"limit":256,"write":"owner","refs":{}}
        })
    );
    let owner = CONFIG.replace("write = \"editor\"", "");
    let restricted = report(&owner);
    assert_eq!(original["transaction"], restricted["transaction"]);
    assert_ne!(original["access"]["policy"], restricted["access"]["policy"]);
    let ordinary = CONFIG.split("[web.collections.").next().unwrap();
    assert!(report(ordinary)["web"].get("collections").is_none());
    for changed in [
        ordinary.into(),
        CONFIG.replace("limit = 64", "limit = 63"),
        CONFIG.replace("shelf = \"shelves\"", "shelf = \"books\""),
        owner.replace("collection = true", "collection = true\nowned = 2"),
    ] {
        let next = report(&changed);
        assert_ne!(original["transaction"], next["transaction"]);
        assert_ne!(original["access"]["policy"], next["access"]["policy"]);
    }
}

fn body(schema: &Value) -> &Value {
    &schema["content"]["application/json"]["schema"]
}

fn response(op: &Value) -> &Value {
    body(&op["responses"]["200"])
}

#[test]
fn openapi_reuses_closed_items_and_the_parent_revision() {
    let spec = inspect(CONFIG, DOMAIN, "--web", true);
    assert_eq!(
        spec["x-aiv-record-limits"]["editor_visible_json_bytes"],
        523264
    );
    let paths = &spec["paths"];
    let parent = &paths["/catalogs/{key}"];
    let books = &body(&parent["put"]["requestBody"])["properties"]["value"]["properties"]["books"];
    assert_eq!(books["maxItems"], 64);
    let item = &books["items"];
    assert_eq!(item["required"], json!(["id", "pages", "parent", "shelf"]));
    assert_eq!(item["additionalProperties"], false);
    let id = &item["properties"]["id"];
    assert_eq!(id["not"]["enum"], json!([".", ".."]));
    assert_eq!(item["properties"]["shelf"]["x-aiv-ref"], "shelves");
    assert_eq!(
        item["properties"]["parent"]["anyOf"],
        json!([id,{"type":"null"}])
    );
    let views = &response(&parent["get"])["properties"]["value"]["anyOf"];
    assert!(views[0]["properties"].get("books").is_none());
    assert_eq!(views[1]["properties"]["books"], *books);
    let list = &paths["/catalogs/{key}/books"]["get"];
    assert_eq!(list["x-aiv-read"], "editor");
    assert_eq!(
        paths["/catalogs/{key}/shelves"]["get"]["x-aiv-read"],
        "member"
    );
    let params = &list["parameters"];
    assert_eq!(params.as_array().unwrap().len(), 5);
    assert_eq!(params[1]["schema"]["maximum"], 100);
    assert_eq!(params[2]["name"], "after");
    assert_eq!(params[3]["name"], "parent");
    assert_eq!(params[4]["name"], "shelf");
    assert_eq!(params[4]["schema"], *id);
    let page = response(list);
    assert_eq!(page["required"], json!(["items", "key", "next", "version"]));
    assert_eq!(page["properties"]["items"]["items"], *item);
    assert_eq!(page["properties"]["items"]["maxItems"], 64);
    assert_eq!(page["properties"]["next"]["anyOf"][0], *id);
    let read = &paths["/catalogs/{key}/books/{item}"]["get"];
    assert_eq!(read["parameters"][1]["schema"], *id);
    assert_eq!(response(read)["properties"]["value"], *item);
    let post = &paths["/catalogs/{key}/changes"]["post"];
    assert_eq!(post["x-aiv-request-scope"], "per_actor_and_record");
    let write = body(&post["requestBody"]);
    assert_eq!(write["additionalProperties"], false);
    assert_eq!(write["required"], json!(["changes", "id", "version"]));
    assert_eq!(write["properties"]["version"]["minimum"], 1);
    let changes = &write["properties"]["changes"];
    assert_eq!(changes["minItems"], 1);
    assert_eq!(changes["maxItems"], 64);
    let variants = &changes["items"]["oneOf"];
    assert_eq!(variants.as_array().unwrap().len(), 4);
    assert_eq!(variants[0]["properties"]["put"], *item);
    assert_eq!(variants[0]["properties"]["collection"]["const"], "books");
    assert_eq!(variants[0]["x-aiv-write"], "editor");
    assert_eq!(variants[1]["properties"]["remove"], *id);
    assert_eq!(variants[2]["x-aiv-write"], "owner");
    assert_eq!(response(post)["properties"]["version"]["minimum"], 2);
    assert_eq!(
        response(post)["required"],
        json!(["commit", "id", "key", "version"])
    );
}

#[test]
fn incoming_references_use_the_item_read_role_and_a_distinct_cursor() {
    let ordinary = CONFIG.split("[web.collections.").next().unwrap();
    let path = "/catalogs/{key}/books/{item}/references";
    assert!(
        inspect(ordinary, DOMAIN, "--web", true)["paths"]
            .get(path)
            .is_none()
    );
    let spec = inspect(CONFIG, DOMAIN, "--web", true);
    for collection in ["books", "shelves"] {
        let route = format!("/catalogs/{{key}}/{collection}/{{item}}");
        let item = &spec["paths"][&route]["get"];
        let references = &spec["paths"][format!("{route}/references")];
        assert_eq!(references.as_object().unwrap().len(), 1);
        let get = &references["get"];
        assert!(get.get("requestBody").is_none());
        assert_eq!(get["x-aiv-read"], item["x-aiv-read"]);
        let params = get["parameters"].as_array().unwrap();
        assert_eq!(params.len(), 4);
        assert_eq!(&params[..2], &item["parameters"].as_array().unwrap()[..]);
        assert_eq!(params[2]["name"], "limit");
        assert_eq!(
            params[2]["schema"],
            json!({"type":"integer","minimum":1,"maximum":100,"default":20})
        );
        assert_eq!(params[3]["name"], "after");
        let cursor = &params[3]["schema"];
        assert_eq!(
            cursor["pattern"],
            "^[a-z][a-z0-9_]{0,63}[.][a-z][a-z0-9_]{0,63}[.][A-Za-z0-9._:-]{1,128}$"
        );
        assert_eq!(cursor["not"]["pattern"], "^[^.]+[.][^.]+[.][.]{1,2}$");
        let page = response(get);
        assert_eq!(page["required"], json!(["items", "key", "next", "version"]));
        assert_eq!(page["additionalProperties"], false);
        let props = &page["properties"];
        assert_eq!(props["key"], params[0]["schema"]);
        assert_eq!(props["version"], response(item)["properties"]["version"]);
        assert_eq!(props["next"]["anyOf"], json!([cursor,{"type":"null"}]));
        assert_eq!(props["items"]["maxItems"], 100);
        let usage = &props["items"]["items"];
        assert_eq!(usage["required"], json!(["collection", "field", "id"]));
        assert_eq!(usage["additionalProperties"], false);
        assert_eq!(usage["properties"]["id"], params[1]["schema"]);
    }
}

#[test]
fn owned_slots_apply_to_the_parent_only() {
    let owned = CONFIG
        .replace("write = \"editor\"", "")
        .replace("collection = true", "collection = true\nowned = 2");
    let spec = inspect(&owned, DOMAIN, "--web", true);
    assert!(spec.get("x-aiv-record-limits").is_none());
    assert_eq!(report(&owned)["access"]["request_ids"], "per_owner");
    let paths = &spec["paths"];
    let create = &paths["/catalogs"]["post"];
    let parent = &response(create)["properties"]["key"];
    let read = &paths["/catalogs/{key}/books/{item}"]["get"];
    assert_eq!(read["parameters"][0]["schema"], *parent);
    assert_eq!(read["x-aiv-read"], "owner");
    assert_ne!(read["parameters"][1]["schema"], *parent);
    let usages = &paths["/catalogs/{key}/books/{item}/references"]["get"];
    assert_eq!(usages["x-aiv-read"], "owner");
    assert_eq!(usages["parameters"][0]["schema"], *parent);
    assert_eq!(
        response(usages)["properties"]["items"]["items"]["properties"]["id"],
        read["parameters"][1]["schema"]
    );
    assert_eq!(
        paths["/catalogs/{key}/changes"]["post"]["parameters"][0]["schema"],
        *parent
    );
    assert_eq!(
        body(&create["requestBody"])["properties"]["value"]["properties"]["books"]["items"],
        response(read)["properties"]["value"]
    );
}

#[test]
fn reject_ambiguous_routes_unsafe_grants_and_malformed_references() {
    let without = CONFIG.replace("collection = true", "collection = false\nowned = 4");
    denied(&without, DOMAIN, "U018");
    for (from, to) in [
        ("limit = 64", "limit = 0"),
        ("limit = 256", "limit = 257"),
        ("write = \"editor\"", "write = 'private_marker'"),
        ("write = \"editor\"", "write = 'member'"),
    ] {
        denied(&CONFIG.replace(from, to), DOMAIN, "U003");
    }
    let named = CONFIG.replace("web.collections.books", "web.collections.'bad/route'");
    denied(&named, DOMAIN, "U013");
    for (from, to) in [
        ("collection = true", "collection = false"),
        ("web.collections.books", "web.collections.changes"),
        ("web.collections.books", "web.collections.publish"),
        ("web.collections.books", "web.collections.title"),
        ("books = \"editor\"", "books = 'owner'"),
        ("shelves = \"member\"", "shelves = 'owner'"),
        ("title = \"member\"", "title = 'member Exp'"),
        ("[access]", "[access]\npublish = 'status'\nminimum = 1"),
        ("collection = true", "collection = true\nowned = 4"),
        ("shelf = \"shelves\"", "shelf = 'missing'"),
        ("shelf = \"shelves\"", "id = 'shelves'"),
        ("shelf = \"shelves\"", "pages = 'shelves'"),
        ("shelf = \"shelves\"", "missing = 'shelves'"),
    ] {
        denied(&CONFIG.replace(from, to), DOMAIN, "H001");
    }
    let hidden = CONFIG
        .replace("books = \"editor\"", "books = 'owner'")
        .replace("write = \"editor\"", "");
    denied(&format!("{hidden}write = 'editor'"), DOMAIN, "H001");
    for query in ["books", "changes"] {
        let config = CONFIG.replace("[web]", &format!("[web]\nqueries = ['{query}']"));
        let ordinary = config.split("[web.collections.").next().unwrap();
        assert!(report(ordinary)["web"]["queries"].get(query).is_some());
        denied(&config, DOMAIN, "H001");
    }
    for field in ["limit", "after"] {
        denied(
            &CONFIG.replace("shelf =", &format!("{field} =")),
            &DOMAIN.replace("shelf String", &format!("{field} String")),
            "H001",
        );
    }
}

#[test]
fn reject_invalid_declarations_and_list_shapes() {
    let mut excessive = CONFIG.to_string();
    for n in 0..15 {
        excessive.push_str(&format!("[web.collections.extra{n}]\nlimit = 1\n"));
    }
    denied(&excessive, DOMAIN, "H001");
    for (bad, code) in [
        ("", "U001"),
        ("limit = -1", "U003"),
        ("limit = 'private_marker'", "U003"),
        ("limit = 1\nunknown = 3", "U002"),
    ] {
        denied(&CONFIG.replace("limit = 64", bad), DOMAIN, code);
    }
    for (from, to, code) in [
        ("List(Book)", "List(String)", "D004"),
        ("List(Book)", "List(Status)", "D004"),
        ("Book(id String", "Book(no_id String", "H001"),
        ("Book(id String", "Book(id Int", "H001"),
        ("Book(id String", "Book(id Result(String, Nil)", "H001"),
        ("parent Result(String", "parent Result(Int", "H001"),
    ] {
        denied(CONFIG, &DOMAIN.replace(from, to), code);
    }
}
