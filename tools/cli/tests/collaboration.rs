//! Offline contracts for opt-in presence, subscriptions and partial item edits.
use serde_json::{Value, json};
use std::{fs, process::Command};

const DOMAIN: &str = r#"pub type Label { Label(id: String, name: String) }
pub type Point { Point(x: Int, y: Int) }
pub type Card { Card(id: String, title: String, label: Result(String, Nil), position: Point, done: Bool) }
pub type Note { Note(id: String, text: String) }
pub type Board { Board(title: String, cards: List(Card), labels: List(Label), notes: List(Note)) }
"#;

const SERVICE: &str = r#"main key:String next:domain.Board prior:Result(domain.Board,Nil) =
  next.title == "" -> tx.Reject("empty")
  _ -> tx.Commit
"#;

const BASE: &str = r#"edition = 4
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_BOARD_KEY"
[postgres]
role = "aiv_board"
[access]
read = { cards = "editor", labels = "member" }
[web]
service = "board"
base = "/boards"
collection = true
[web.collections.cards]
limit = 64
write = "editor"
refs = { label = "labels" }
[web.collections.labels]
limit = 64
[web.collections.notes]
limit = 16
"#;

fn rooms(value: &str) -> String {
    BASE.replace("[web]", &format!("[web]\ncollaborate = {value}"))
}

fn inspect(config: &str, flag: &str, ok: bool) -> Value {
    inspect_domain(config, flag, ok, DOMAIN)
}

fn inspect_domain(config: &str, flag: &str, ok: bool, domain: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(dir.path().join("aiv.toml"), config).unwrap();
    fs::write(src.join("domain.aivl"), domain).unwrap();
    fs::write(src.join("board.aivl"), SERVICE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(dir.path())
        .args(["inspect", flag])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}\n{config}");
    let bytes = if ok { out.stdout } else { out.stderr };
    serde_json::from_slice(&bytes).unwrap()
}

fn body(message: &Value) -> &Value {
    &message["content"]["application/json"]["schema"]
}

fn response(op: &Value) -> &Value {
    body(&op["responses"]["200"])
}

fn changes(post: &Value) -> &[Value] {
    body(&post["requestBody"])["properties"]["changes"]["items"]["oneOf"]
        .as_array()
        .unwrap()
}

#[test]
fn delayed_subscriptions_cannot_cross_room_deletion_and_reuse() {
    let result = aivlang::beam_command("escript", &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("tests/fixtures/room_join.escript")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn room_selection_binds_grants_in_both_manifest_forms_without_migrating_records() {
    let config = rooms("['labels','cards']");
    let explicit = config.replace("service = \"board\"", "").replace(
        "edition = 4",
        "edition = 4\nentry = 'board'\n[modules.domain]\n[modules.board]\nimports = ['domain', 'aiv/tx']\nexports = ['main']"
    );
    let report = |config: &str| inspect(config, "--json", true);
    let ordinary = report(BASE);
    assert!(ordinary["web"].get("collaborate").is_none());
    let enabled = report(&config);
    assert_eq!(enabled, report(&rooms("['cards','labels']")));
    assert_eq!(enabled, report(&explicit));
    assert_eq!(
        enabled["web"]["collaborate"],
        json!({
            "rooms":["cards","labels"],"ttl_seconds":15,"max_peers":64,"edit_window":16
        })
    );
    for different in [ordinary, report(&rooms("['cards']"))] {
        assert_eq!(enabled["transaction"], different["transaction"]);
        assert_eq!(
            enabled["web"]["collections"],
            different["web"]["collections"]
        );
        assert_ne!(enabled["access"]["policy"], different["access"]["policy"]);
    }
    let spec = inspect(BASE, "--web", true);
    let paths = spec["paths"].as_object().unwrap();
    assert!(
        paths
            .keys()
            .all(|p| !p.ends_with("/presence") && !p.ends_with("/events"))
    );
    let post = &paths["/boards/{key}/changes"]["post"];
    assert_eq!(changes(post).len(), 6);
    assert!(post.get("x-aiv-edit-window").is_none());
    assert!(post["responses"].get("409").is_none());
}

#[test]
fn diagnostics_explain_invalid_room_selection_without_echoing_input() {
    let reject = |config: &str, code: &str, hint: &str| {
        let error = inspect(config, "--json", false);
        assert_eq!(error["code"], code, "{error}");
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("collaborate") && message.contains(hint),
            "{error}"
        );
        assert!(!message.contains("private_marker"));
    };
    for (value, hint) in [
        ("[]", "at least one"),
        ("['cards','cards']", "duplicate"),
        ("['cards','']", "Entry 2"),
        ("['private_marker']", "declared"),
        ("['cards/a']", "field name"),
        ("['*']", "field name"),
        ("['notes']", "Owner-only"),
    ] {
        reject(&rooms(value), "H001", hint);
    }
    let config = rooms("['cards']");
    reject(
        config.split("[web.collections.").next().unwrap(),
        "H001",
        "web.collections",
    );
    reject(
        &config.replace("[web]", "[web]\nowned = 2"),
        "H001",
        "web.owned",
    );
    for value in ["true", "'private_marker'", "['cards', 3]"] {
        reject(&rooms(value), "A000", "array");
    }
    reject(&format!("{BASE}collaborate = ['labels']"), "A000", "Move");
}

#[test]
fn presence_and_snapshot_events_share_the_detail_read_role_and_hide_tab_keys() {
    let doc = inspect(&rooms("['labels','cards']"), "--web", true);
    let paths = &doc["paths"];
    assert!(paths.get("/boards/{key}/notes/{item}/presence").is_none());
    assert!(paths.get("/boards/{key}/notes/{item}/events").is_none());
    for (name, role) in [("cards", "editor"), ("labels", "member")] {
        let route = format!("/boards/{{key}}/{name}/{{item}}");
        let detail = &paths[&route]["get"];
        let room = &paths[format!("{route}/presence")];
        let events = &paths[format!("{route}/events")]["get"];
        let get = &room["get"];
        let post = &room["post"];
        for (op, allow) in [(get, "GET, POST"), (post, "GET, POST"), (events, "GET")] {
            assert_eq!(op["parameters"], detail["parameters"]);
            assert_eq!(op["x-aiv-read"], role);
            assert_eq!(
                op["responses"]["405"]["headers"]["Allow"]["schema"]["const"],
                allow
            );
        }
        assert!(get.get("requestBody").is_none());
        assert!(events.get("requestBody").is_none());
        for op in [post, events] {
            assert!(
                op["responses"]["503"]["description"]
                    .as_str()
                    .unwrap()
                    .contains("capacity")
            );
        }
        let page = response(get);
        assert_eq!(page["required"], json!(["key", "peers", "self", "version"]));
        assert_eq!(page["additionalProperties"], false);
        let me = &page["properties"]["self"];
        assert_eq!(me["pattern"], "^[0-9a-f]{64}$");
        let peers = &page["properties"]["peers"];
        assert_eq!(peers["maxItems"], 64);
        assert_eq!(peers["items"]["required"], json!(["cursor", "peer"]));
        assert_eq!(peers["items"]["properties"]["peer"], *me);
        let cursor = &peers["items"]["properties"]["cursor"];
        assert_eq!(cursor["anyOf"][1], json!({"type":"null"}));
        let xy = &cursor["anyOf"][0];
        assert_eq!(xy["additionalProperties"], false);
        assert_eq!(xy["required"], json!(["x", "y"]));
        for axis in ["x", "y"] {
            assert_eq!(
                xy["properties"][axis],
                json!({"type":"integer","minimum":-1000000,"maximum":1000000})
            );
        }
        let variants = body(&post["requestBody"])["oneOf"].as_array().unwrap();
        assert_eq!(variants.len(), 2);
        for (variant, field) in variants.iter().zip(["cursor", "leave"]) {
            assert_eq!(variant["additionalProperties"], false);
            assert_eq!(variant["required"], json!([field]));
            assert_eq!(variant["properties"].as_object().unwrap().len(), 2);
            assert_eq!(
                variant["properties"]["session"],
                detail["parameters"][1]["schema"]
            );
        }
        assert_eq!(variants[0]["properties"]["cursor"], *cursor);
        assert_eq!(variants[1]["properties"]["leave"]["const"], true);
        assert_eq!(
            response(post)["required"],
            json!(["key", "peer", "version"])
        );
        assert_eq!(response(post)["properties"]["peer"], *me);
        assert!(!response(post).to_string().contains("session"));
        let media = &events["responses"]["200"]["content"];
        assert!(media.get("application/json").is_none());
        assert_eq!(media["text/event-stream"]["x-aiv-event"], "snapshot");
        assert_eq!(media["text/event-stream"]["x-aiv-data-schema"], *page);
        assert!(!page.to_string().contains("session"));
    }
}

#[test]
fn id_only_rooms_have_presence_without_impossible_edit_operations() {
    let config = rooms("['labels']");
    let config = config
        .split("[web.collections.cards]")
        .next()
        .unwrap()
        .replace("cards = \"editor\", ", "")
        + "[web.collections.labels]\nlimit = 4\n";
    let domain = "pub type Label { Label(id: String) }\npub type Board { Board(title: String, labels: List(Label)) }\n";
    let doc = inspect_domain(&config, "--web", true, domain);
    let paths = &doc["paths"];
    assert!(paths["/boards/{key}/labels/{item}/presence"]["post"].is_object());
    let post = &paths["/boards/{key}/changes"]["post"];
    assert_eq!(changes(post).len(), 2);
    assert!(post.get("x-aiv-edit-window").is_none());
    assert!(post["responses"].get("409").is_none());
}

#[test]
fn partial_edits_reuse_exact_item_fields_on_all_lists_and_describe_conflicts() {
    let doc = inspect(&rooms("['labels']"), "--web", true);
    let paths = &doc["paths"];
    assert!(paths.get("/boards/{key}/cards/{item}/presence").is_none());
    let post = &paths["/boards/{key}/changes"]["post"];
    assert_eq!(post["x-aiv-edit-window"], 16);
    let conflict = body(&post["responses"]["409"]);
    assert_eq!(conflict["additionalProperties"], false);
    assert_eq!(conflict["required"], json!(["error", "version"]));
    assert_eq!(conflict["properties"]["error"]["const"], "conflict");
    assert_eq!(conflict["properties"]["version"]["minimum"], 1);
    let variants = changes(post);
    assert_eq!(variants.len(), 9);
    for (name, writer) in [("cards", "editor"), ("labels", "owner"), ("notes", "owner")] {
        let detail = &paths[format!("/boards/{{key}}/{name}/{{item}}")]["get"];
        let edit = variants
            .iter()
            .find(|c| {
                c["properties"]["collection"]["const"] == name
                    && c["properties"].get("edit").is_some()
            })
            .unwrap();
        assert_eq!(edit["x-aiv-write"], writer);
        assert_eq!(edit["additionalProperties"], false);
        assert_eq!(edit["required"], json!(["collection", "edit", "set"]));
        assert_eq!(
            edit["properties"]["edit"],
            detail["parameters"][1]["schema"]
        );
        let set = &edit["properties"]["set"];
        assert_eq!(set["minProperties"], 1);
        assert_eq!(set["additionalProperties"], false);
        assert!(set.get("required").is_none());
        let mut props = response(detail)["properties"]["value"]["properties"].clone();
        props.as_object_mut().unwrap().remove("id");
        assert_eq!(set["properties"], props);
    }
}
