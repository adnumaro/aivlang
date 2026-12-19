//! Exercise the real Kit commands and apply the result to a disposable database.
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
        "edition = 2\nentry = \"main\"\n[modules.main]\nexports = [\"main\"]\n",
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
    let out = Command::new("python3")
        .args(["-I", "-B", "-c", r#"
import sqlite3, sys
from pathlib import Path
db = sqlite3.connect(':memory:')
db.executescript(Path(sys.argv[1]).read_text())
assert db.execute('PRAGMA foreign_keys').fetchone() == (1,)
assert db.execute('SELECT name FROM users').fetchone() == ("O'Brien'); DROP TABLE users; --",)
assert db.execute('SELECT * FROM notes').fetchone() == (2, 1, 3, 'Draft', "editor's copy", 1.5, bytes([0, 255]))
assert [r[2] for r in db.execute('PRAGMA index_info(by_title)')] == ['title', 'owner']
assert [r[3] for r in db.execute('PRAGMA table_info(notes)')] == [0, 0, 1, 1, 1, 1, 0]
assert db.execute('PRAGMA table_info(sessions)').fetchone()[3:] == (1, None, 1)
db.execute('INSERT INTO events(owner, position) VALUES (1, 8)')
for pair in [(1, 8), (2, 5), (1, None)]:
    try:
        db.execute('INSERT INTO events(owner, position) VALUES (?, ?)', pair)
    except sqlite3.IntegrityError:
        continue
    raise AssertionError(pair)
db.execute('UPDATE users SET id = 4')
assert db.execute('SELECT owner FROM events').fetchone() == (4,)
db.execute('DELETE FROM users')
assert db.execute('SELECT owner FROM notes').fetchone() == (None,)
assert db.execute('SELECT * FROM sessions').fetchall() == []
assert db.execute('PRAGMA foreign_key_check').fetchall() == []
"#])
        .arg(schema)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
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
        ("by_title", "sqlite_reserved", "reserved"),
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
