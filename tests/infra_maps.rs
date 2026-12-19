//! Check the generated maps from a fresh project, including the SQLite boundary.
use std::{fs, path::Path, process::Command};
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
    let out = Command::new("python3")
        .current_dir(dir.path())
        .env("PYTHONPATH", Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime"))
        .args(["-B", "-c", r#"
import sqlite3
from pathlib import Path
from build.aiv_infra import maps
db = sqlite3.connect(':memory:')
db.row_factory = sqlite3.Row
db.executescript(Path('build/aiv_infra/schema.sql').read_text())
key = "a'); DROP TABLE cards; --"
item = dict(text=dict(title='One'), rows=[
    dict(label='Start', weight=3, location=None, tags=['a', 'b']),
    dict(label='End', weight=4.5, location=dict(x='x', y=None), tags=[]),
], id=key)
def reject(value):
    try:
        maps.insert(db, 'cards', value, owner='host')
    except ValueError:
        return
    raise AssertionError(value)
reject(item)
db.execute('BEGIN')
assert maps.insert(db, 'cards', item, owner='host') == key
card = dict(db.execute('SELECT * FROM cards').fetchone())
assert card['owner'] == 'host' and card['pinned'] == 0
card['rows'] = []
for number, entry in enumerate(db.execute('SELECT * FROM entries ORDER BY ordinal'), 1):
    assert entry['ordinal'] == number and entry['card_id'] == key
    labels = [r[0] for r in db.execute("SELECT tag FROM tags WHERE entry_id=? AND kind='topic' ORDER BY id", (entry['id'],))]
    card['rows'].append(dict(entry, labels=labels))
wire = maps.project('cards', card)
assert wire == item and list(wire) == ['id', 'text', 'rows']
assert type(wire['rows'][0]['weight']) is float
assert maps.project('cards', dict(card, pinned=1, note='N'))['pinned'] is True
reject(dict(item, id='other', pinned=1))
reject(dict(item, id='other', text=dict(title='B', private='leak')))
reject(dict(item, id='other', rows=item['rows']+[dict(item['rows'][0], weight=float('inf'))]))
reject(dict(item, id='other', rows=item['rows']+[dict(item['rows'][0], tags=['ok', 42])]))
assert db.in_transaction
assert [db.execute('SELECT count(*) FROM '+t).fetchone()[0] for t in ('cards','entries','tags')] == [1,2,2]
db.rollback()
assert db.execute('SELECT count(*) FROM cards').fetchone()[0] == 0
"#]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}
