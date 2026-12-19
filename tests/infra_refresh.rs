//! Exercise the generated refresh boundary with two independent databases.
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const STORE: &str = r#"
[[table]]
name = "assets"
primary = "id"
columns = ["Int id", "String token title", "String? alternate"]
unique = [["token"], ["alternate"]]

[[table]]
name = "links"
primary = "id"
columns = ["String id", "Int start", "Int? finish"]
references.start = { to = "assets.id" }
references.finish = { to = "assets.id", delete = "set_null" }

[[table]]
name = "notes"
primary = "id"
columns = ["String id body"]
"#;
const PLAN: &str = r#"
source = "links assets"
stable = "assets.token"
cursor = "asset_sequence"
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
    fs::write(root.join("infra/refresh.toml"), PLAN).unwrap();
    dir
}

#[test]
fn rejects_ambiguous_ownership_and_unstable_identity() {
    let dir = project();
    for (from, to, reason) in [
        ("links assets", "links assets assets", "repeated"),
        ("links assets", "links typo", "Unknown"),
        ("links assets", "assets", "children"),
        ("assets.token", "assets.alternate", "unique"),
        ("assets.token", "assets.title", "unique"),
        ("assets.token", "assets.id", "distinct"),
        ("assets.token", "notes.body", "source"),
        ("asset_sequence", "notes", "separate"),
        ("asset_sequence", "seq;DELETE", "separate"),
        ("cursor =", "statement =", "unknown field"),
        ("cursor = \"asset_sequence\"", "", "together"),
    ] {
        fs::write(
            dir.path().join("infra/refresh.toml"),
            PLAN.replace(from, to),
        )
        .unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["check", "--json"])
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success(), "{from} -> {to}");
        let d: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], "I006", "{d}");
        assert!(d.to_string().contains(reason), "{from}: {d}");
    }
}

#[test]
fn refresh_preserves_keys_and_isolates_retained_tables() {
    let dir = project();
    let build = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = Command::new("python3")
        .current_dir(dir.path())
        .env("PYTHONPATH", Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime"))
        .args(["-B", "-c", r#"
from contextlib import closing
from pathlib import Path
import sqlite3
from build.aiv_infra import refresh

ddl = Path("build/aiv_infra/schema.sql").read_text()
db = sqlite3.connect(":memory:")
db.executescript(ddl)
db.executescript("""
    INSERT INTO assets VALUES(2,'keep','old',NULL),(4,'retire','old',NULL);
    INSERT INTO links VALUES('old',2,4);
    INSERT INTO notes VALUES('a','saved');
    CREATE TABLE history(item TEXT);
    INSERT INTO history VALUES('retained');
    CREATE TABLE asset_sequence(slot INTEGER PRIMARY KEY CHECK(slot=1),high INTEGER NOT NULL);
    INSERT INTO asset_sequence VALUES(1,8);
""")
with closing(sqlite3.connect("in.db")) as source:
    source.executescript(ddl)
    source.executescript("""
        INSERT INTO assets VALUES(100,'keep','edited',NULL),(2,'new','incoming',NULL);
        INSERT INTO links VALUES('pair',100,2),('single',2,NULL);
        INSERT INTO notes VALUES('a','incoming');
    """)

def rows(name):
    return db.execute('SELECT * FROM '+name+' ORDER BY 1').fetchall()

def reject(path, reason):
    before = tuple(map(rows, ('assets','links','notes','history','asset_sequence')))
    try:
        with refresh.replace(db, path):
            raise AssertionError("Unexpected refresh")
    except ValueError as exc:
        assert reason in str(exc), exc
    assert tuple(map(rows, ('assets','links','notes','history','asset_sequence'))) == before

reject("in.db","transaction")
db.execute("BEGIN")
with refresh.replace(db, "in.db") as incoming:
    assert incoming.execute("SELECT * FROM notes").fetchone()["body"] == "incoming"
    try:
        incoming.execute("DELETE FROM notes")
    except sqlite3.OperationalError:
        pass
    else:
        raise AssertionError("Writable source")
assert rows("assets") == [(2,'keep','edited',None),(9,'new','incoming',None)]
assert rows("links") == [('pair',2,9),('single',9,None)]
assert rows("notes") == [('a','saved')] and rows("history") == [('retained',)]
assert rows("asset_sequence") == [(1,9)]
db.commit()

with closing(sqlite3.connect("in.db")) as source:
    source.executescript("DELETE FROM links; DELETE FROM assets; INSERT INTO assets VALUES(9,'next','latest',NULL);")
db.execute("BEGIN")
try:
    with refresh.replace(db, "in.db"):
        assert rows("assets")[0][0] == 10
        db.execute("DELETE FROM notes")
        raise RuntimeError("Host rejected")
except RuntimeError as err:
    assert str(err) == "Host rejected"
assert db.in_transaction and rows("notes") == [('a','saved')]
assert rows("asset_sequence") == [(1,9)] and len(rows("links")) == 2

db.execute("UPDATE asset_sequence SET high=9223372036854775807")
reject("in.db", "Exhausted")
db.execute("UPDATE asset_sequence SET high=9")
with closing(sqlite3.connect("in.db")) as source:
    source.executescript("INSERT INTO links VALUES('orphan',42,NULL);")
reject("in.db", "Unknown incoming identity")
with closing(sqlite3.connect("wrong.db")) as source:
    source.executescript(ddl.replace('"token" TEXT NOT NULL,\n    "title"', '"title" TEXT NOT NULL,\n    "token"'))
reject("wrong.db","schema")
db.execute("CREATE TRIGGER side_effect AFTER DELETE ON assets BEGIN DELETE FROM history; END")
reject("in.db","trigger")
db.execute("DROP TRIGGER side_effect")
db.execute("CREATE TABLE other(asset INTEGER REFERENCES assets(id) ON DELETE CASCADE)")
db.execute("INSERT INTO other VALUES(2)")
reject("in.db","depends")
assert rows("other") == [(2,)]
db.rollback()
"#]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}
