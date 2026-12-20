#![cfg(feature = "server")]
//! Exercise the real Kit commands and apply the result to a disposable database.
mod infra_support;
use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const CONTRACT: &str = r#"
[shape.ordered]
primary = "id"
columns = ["Int id", "Int? owner", "Int position"]
references.owner = { to = "users.id", delete = "set_null", update = "cascade" }
unique = [["owner", "position"]]

[[table]]
name = "users"
primary = "id"
columns = ["Int id", "String name"]
seed = [{id = 1, name = "O'Brien'); DROP TABLE users; --"}]

[[table]]
name = "notes"
shape = "ordered"
columns = ["String title body", "Float weight", "Bytes? data"]
indexes.by_title = ["title", "owner"]
defaults = { body = "editor's copy", weight = 1.5 }
seed = [{id = 2, owner = 1, position = 3, title = "Draft", data = [0, 255]}]

[[table]]
name = "events"
shape = "ordered"
columns = ["String? label"]

[[table]]
name = "sessions"
primary = "token"
columns = ["String token", "Int user_id"]
references.user_id = { to = "users.id", delete = "cascade", update = "cascade" }
seed = [{token = "first", user_id = 1}]
"#;

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition = 2\nentry = \"main\"\n\n[encryption.visible]\nusers = 'id name'\nnotes = 'id owner position title body weight data'\nevents = 'id owner position label'\nsessions = 'token user_id'\n[modules.main]\nexports = [\"main\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.aivl"), "pub pure main() { Nil }").unwrap();
    dir
}

#[test]
fn build_preserves_order_values_keys_and_referential_actions() {
    let dir = project();
    let root = dir.path();
    let schema = root.join("build/aiv_infra/schema.sql");
    fs::write(root.join("infra/storage.toml"), CONTRACT).unwrap();
    let check = Command::new(KIT).arg("check").arg(root).output().unwrap();
    assert!(check.status.success(), "{check:?}");
    assert!(!schema.exists());
    let build = || {
        let out = Command::new(KIT).arg("build").arg(root).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        fs::read(&schema).unwrap()
    };
    let first = build();
    fs::remove_file(&schema).unwrap();
    assert_eq!(build(), first);
    let pg = infra_support::Database::fresh();
    let mut db = pg.connect();
    let plans = aivlang::Plans::load(root).unwrap();
    plans.initialize(&mut db, &pg.name).unwrap();
    let text =
        |db: &mut postgres::Client, sql: &str| db.query_one(sql, &[]).unwrap().get::<_, String>(0);
    assert_eq!(
        text(&mut db, "SELECT name FROM users"),
        "O'Brien'); DROP TABLE users; --"
    );
    let row = db.query_one("SELECT * FROM notes", &[]).unwrap();
    assert_eq!(
        (
            row.get::<_, i64>(0),
            row.get::<_, i64>(1),
            row.get::<_, i64>(2)
        ),
        (2, 1, 3)
    );
    assert_eq!(row.get::<_, &str>(3), "Draft");
    assert_eq!(row.get::<_, &str>(4), "editor's copy");
    assert_eq!(row.get::<_, f64>(5), 1.5);
    assert_eq!(row.get::<_, Vec<u8>>(6), [0, 255]);
    assert!(
        text(&mut db, "SELECT pg_get_indexdef('by_title'::regclass)").contains("(title, owner)")
    );
    let required:Vec<bool>=db.query_one("SELECT array_agg(attnotnull ORDER BY attnum) FROM pg_attribute WHERE attrelid='notes'::regclass AND attnum>0",&[]).unwrap().get(0);
    assert_eq!(required, [true, false, true, true, true, true, false]);
    assert!(db.query_one("SELECT attidentity::text='' AND attnotnull AND NOT atthasdef FROM pg_attribute WHERE attrelid='sessions'::regclass AND attname='token'",&[]).unwrap().get::<_,bool>(0));
    assert_eq!(
        text(
            &mut db,
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid='sessions'::regclass AND contype='p'"
        ),
        "PRIMARY KEY (token)"
    );
    assert_eq!(
        db.query_one("INSERT INTO users(name) VALUES('second') RETURNING id", &[])
            .unwrap()
            .get::<_, i64>(0),
        2
    );
    db.execute("DELETE FROM users WHERE id=2", &[]).unwrap();
    db.execute("INSERT INTO events(owner,position) VALUES (1,8)", &[])
        .unwrap();
    for (owner, position, code) in [
        (1_i64, Some(8_i64), "23505"),
        (2, Some(5), "23503"),
        (1, None, "23502"),
    ] {
        let err = db
            .execute(
                "INSERT INTO events(owner,position) VALUES ($1,$2)",
                &[&owner, &position],
            )
            .unwrap_err();
        assert_eq!(err.code().unwrap().code(), code);
    }
    db.execute("UPDATE users SET id=4", &[]).unwrap();
    assert_eq!(
        db.query_one("SELECT owner FROM events", &[])
            .unwrap()
            .get::<_, i64>(0),
        4
    );
    db.execute("DELETE FROM users", &[]).unwrap();
    assert!(
        db.query_one("SELECT owner IS NULL FROM notes", &[])
            .unwrap()
            .get::<_, bool>(0)
    );
    assert!(db.query("SELECT * FROM sessions", &[]).unwrap().is_empty());
    assert!(db.query("SELECT FROM pg_constraint WHERE contype='f' AND connamespace=current_schema()::regnamespace AND NOT convalidated",&[]).unwrap().is_empty());
}

fn rejects(cases: &[(&str, &str, &str)]) {
    let dir = project();
    for (before, after, reason) in cases {
        let bad = CONTRACT.replacen(before, after, 1);
        assert_ne!(bad, CONTRACT);
        fs::write(dir.path().join("infra/storage.toml"), bad).unwrap();
        let out = Command::new(KIT)
            .args(["check", "--json"])
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success(), "{after}");
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], "I001", "{d}");
        assert!(
            d["message"].as_str().unwrap().contains(reason),
            "{after} · {d}"
        );
    }
}

#[test]
fn invalid_objects_constraints_and_sql_fragments_are_rejected() {
    rejects(&[
        ("String name", "TEXT name", "Unknown column type"),
        ("String name", "String id", "duplicate column"),
        ("Int id", "Int? id", "required column"),
        ("Int id", "Int", "Missing column"),
        ("String name", "String name);", "Invalid"),
        (
            "[\"owner\", \"position\"]",
            "[\"owner\", \"position\"], [\"owner\", \"position\"]",
            "Duplicate unique constraint",
        ),
        ("by_title", "pg_reserved", "reserved"),
        ("by_title", "users", "Duplicate table or index"),
        ("\"title\", \"owner\"", "\"title\", \"typo\"", "typo"),
        (
            "\"owner\", \"position\"",
            "\"owner\", \"owner\"",
            "repeated",
        ),
        ("ordered\"", "typo\"", "shape"),
        ("users.id", "users.name", "declared primary"),
        ("users.id", "unknown.id", "declared primary"),
        ("Int? owner", "String? owner", "does not match"),
        ("Int? owner", "Int owner", "optional column"),
        ("cascade", "cascade; DROP TABLE users", "Unknown UPDATE"),
        ("indexes.by_title", "sql", "unknown field"),
    ]);
}

#[test]
fn seeds_and_defaults_must_satisfy_the_declared_types_and_keys() {
    rejects(&[
        ("weight = 1.5", "weight = 1", "Float"),
        ("weight = 1.5", "weight = nan", "Float"),
        (
            "weight = 1.5",
            "weight = 1.5, id = 4",
            "integer primary key default",
        ),
        ("weight = 1.5", "missing = 1.5", "missing"),
        ("[0, 255]", "[256]", "Bytes"),
        ("owner = 1", "owner = 10", "Missing referenced seed"),
        ("title = \"Draft\",", "", "Missing required column"),
        ("id = 2", "id = \"2\"", "Int"),
        (
            "[0, 255]}]",
            "[0]}, {id=2, position=4, title='x'}]",
            "Duplicate primary",
        ),
        (
            "[0, 255]}]",
            "[0]}, {id=4, owner=1, position=3, title='x'}]",
            "Duplicate unique",
        ),
    ]);
}
