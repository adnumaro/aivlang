#![cfg(feature = "server")]
//! Check the generated maps from a fresh project, including the PostgreSQL boundary.
mod infra_support;
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const STORE: &str = r#"
[[table]]
name = "cards"
primary = "id"
columns = ["String id title owner", "String? note", "Int pinned"]

[[table]]
name = "entries"
primary = "id"
columns = ["Int id ordinal", "String card_id label", "Float weight", "String? x y"]
references.card_id = { to = "cards.id" }

[[table]]
name = "tags"
primary = "id"
columns = ["Int id entry_id", "String kind tag"]
references.entry_id = { to = "entries.id" }
"#;
const MAPS: &str = r#"
[cards]
args = "owner"
fields = "id text.title=title text.note?=note pinned?:Bool rows[]=entries"

[entries]
parent = "card_id"
position = "ordinal"
fields = "label weight location?.x=x location?.y=y tags[]=tags@labels"

[tags]
parent = "entry_id"
fields = "$=tag"
set.kind = "topic"
"#;

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        r#"edition = 2
entry = "main"

[encryption.visible]
cards = 'id title owner note pinned'
entries = 'id ordinal card_id label weight x y'
tags = 'id entry_id kind tag'
[modules.main]
exports = ["main"]
imports = ["aiv/json"]
"#,
    )
    .unwrap();
    fs::write(
        root.join("src/main.aivl"),
        "import aiv/json as j\npub pure main(v: j.Value) -> j.Value { v }",
    )
    .unwrap();
    fs::write(root.join("infra/storage.toml"), STORE).unwrap();
    fs::write(root.join("infra/maps.toml"), MAPS).unwrap();
    dir
}

#[test]
fn rejects_broken_columns_types_paths_and_links() {
    let dir = project();
    for (from, to, reason) in [
        ("title=title", "title=missing", "unknown column"),
        ("title=title", "title:Int=title", "incompatible"),
        ("note?=note", "note?=title", "only once"),
        ("text.note?", "text?", "conflicting"),
        ("title=title", "title?=title", "incompatible"),
        ("rows[]=entries", "rows[]=absent", "unknown child"),
        ("card_id", "id", "matching"),
        ("card_id", "label", "matching"),
        ("ordinal", "label", "position"),
        ("owner", "", "required column"),
        ("@labels", "@labels()", "invalid field"),
        ("set.kind", "sql", "unknown field"),
        ("topic", "topic", ""), // also exercise the valid check
    ] {
        fs::write(dir.path().join("infra/maps.toml"), MAPS.replace(from, to)).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["check", "--json"])
            .arg(dir.path())
            .output()
            .unwrap();
        if reason.is_empty() {
            assert!(out.status.success(), "{out:?}");
        } else {
            assert!(!out.status.success(), "{from} -> {to}");
            let diagnostic: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(diagnostic["code"], "I003", "{diagnostic}");
            assert!(
                diagnostic.to_string().contains(reason),
                "{from}: {diagnostic}"
            );
        }
    }
}

#[test]
fn ordered_projection_typed_inserts_and_failed_child_rollback() {
    let dir = project();
    let build = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    use serde_json::{Value, json};
    let pg = infra_support::Database::fresh();
    let mut db = pg.connect();
    let plans = aivlang::Plans::load(dir.path()).unwrap();
    plans.initialize(&mut db, &pg.name).unwrap();
    let key = "a'); DROP TABLE cards; --";
    let item = json!({"id":key,"text":{"title":"One"},"rows":[
        {"label":"Start","weight":3,"location":null,"tags":["a","b"]},
        {"label":"End","weight":4.5,"location":{"x":"x","y":null},"tags":[]}]});
    let args = json!({"owner":"host"});
    let mut tx = db.transaction().unwrap();
    assert!(plans.insert(&mut tx, "cards", &item, &json!({})).is_err());
    assert_eq!(plans.insert(&mut tx, "cards", &item, &args).unwrap(), key);
    let mut card: Value = tx
        .query_one("SELECT to_jsonb(c) FROM cards c", &[])
        .unwrap()
        .get(0);
    assert_eq!(card["owner"], "host");
    assert_eq!(card["pinned"], 0);
    card["rows"] = json!([]);
    for (i, r) in tx
        .query("SELECT to_jsonb(e) FROM entries e ORDER BY ordinal", &[])
        .unwrap()
        .iter()
        .enumerate()
    {
        let mut row: Value = r.get(0);
        assert_eq!(row["ordinal"], i + 1);
        assert_eq!(row["card_id"], key);
        let id = row["id"].as_i64().unwrap();
        row["labels"] = json!(
            tx.query(
                "SELECT tag FROM tags WHERE entry_id=$1 AND kind='topic' ORDER BY id",
                &[&id]
            )
            .unwrap()
            .into_iter()
            .map(|r| r.get::<_, String>(0))
            .collect::<Vec<_>>()
        );
        card["rows"].as_array_mut().unwrap().push(row);
    }
    let wire = plans.project_map("cards", &card).unwrap();
    let mut normalized = item.clone();
    normalized["rows"][0]["weight"] = json!(3.0);
    assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), normalized);
    assert!(wire.starts_with("{\"id\":") && wire.find("\"text\":") < wire.find("\"rows\":"));
    card["pinned"] = json!(1);
    card["note"] = json!("N");
    assert_eq!(
        serde_json::from_str::<Value>(&plans.project_map("cards", &card).unwrap()).unwrap()["pinned"],
        true
    );
    for failure in 0..5 {
        let mut bad = item.clone();
        bad["id"] = json!("other");
        match failure {
            0 => bad["pinned"] = json!(1),
            1 => bad["text"]["private"] = json!("leak"),
            2 => bad["rows"][1]["weight"] = json!(f64::INFINITY),
            3 => bad["rows"][1]["tags"] = json!(["ok", 42]),
            _ => bad["rows"][1]["weight"] = json!("NaN"),
        }
        assert!(plans.insert(&mut tx, "cards", &bad, &args).is_err());
    }
    for (table, n) in [("cards", 1), ("entries", 2), ("tags", 2)] {
        assert_eq!(
            tx.query_one(&format!("SELECT count(*) FROM {table}"), &[])
                .unwrap()
                .get::<_, i64>(0),
            n
        );
    }
    tx.rollback().unwrap();
    assert!(db.query("SELECT * FROM cards", &[]).unwrap().is_empty());
}
