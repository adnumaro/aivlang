//! Compile generic read plans and exercise the emitted adapter on an in-memory database.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const STORAGE: &str = r#"
[[table]]
name = "books"
primary = "id"
columns = ["String id title", "Int hidden", "String? author", "Bytes? cover"]
[[table]]
name = "pages"
primary = "id"
columns = ["Int id", "String book", "Int position", "String title body", "Float? weight"]
references.book = {to = "books.id"}
unique = [["book", "position"]]
[[table]]
name = "remarks"
primary = "id"
columns = ["Int id page", "String message"]
references.page = {to = "pages.id"}
"#;
const READS: &str = r#"
[count]
summary = "books pages"
[read.books]
fields = "id name=title hidden:bool byline pages"
object.byline = "?author name=author"
filter = { visible="zero hidden", search="like title author", by="present author id", page="has pages title" }
many.pages = "@pages.book position"
[read.pages]
fields = "title weight:number remarks"
many.remarks = "remarks.page id :message"
[read.contents]
table = "pages"
fields = "id book"
one.book = "books.id book title"
filter.id = "id"
[read.notes]
table = "books"
fields = "id description"
fallback.description = "title author cover"
filter = { keys="in id", attributed="present author", written="exists pages.book" }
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
    fs::write(root.join("infra/storage.toml"), STORAGE).unwrap();
    dir
}

#[test]
fn rejects_bad_paths_incompatible_types_cycles_and_unchecked_expressions() {
    let dir = project();
    for (before, after, diagnostic) in [
        ("?author name=author", "?author name=typo", "books.typo"),
        ("name=title", "name=title:bool", "expected Int"),
        ("weight:number", "title:number", "duplicate output field"),
        (
            "weight:number",
            "amount=title:number",
            "expected Int or Float",
        ),
        ("hidden:bool", "cover", "books.cover"),
        ("@pages.book", "@pages.id", "expected String"),
        ("@pages.book", "@pages.title", "declared reference"),
        (
            "books.id book title",
            "books.title book title",
            "primary or unique key",
        ),
        (
            "books.id book title",
            "books.id title title",
            "declared reference",
        ),
        ("@pages.book", "@unknown.book", "unknown read"),
        ("@pages.book position", "@pages.book gone", "pages.gone"),
        (
            "books.id book title",
            "books.id missing title",
            "pages.missing",
        ),
        ("remarks.page id :message", "@pages.id id", "cyclic"),
        ("like title author", "like title hidden", "expected String"),
        ("has pages title", "has papers title", "unknown relation"),
        ("has pages title", "has pages gone", "pages.gone"),
        (
            "exists pages.book",
            "exists pages.title",
            "must reference books.id",
        ),
        ("in id", "in cover", "books.cover"),
        ("present author\"", "present unknown\"", "books.unknown"),
        ("title author cover", "cover author", "books.cover"),
        ("title author cover", "title missing", "books.missing"),
        ("title author cover", "title hidden", "expects nullable"),
        ("title author cover", "title", "needs other nullable"),
        ("fallback.description", "fallback.author", "distinct output"),
        ("zero hidden", "hidden OR 1 = 1", "unknown filter"),
        ("name=title", "name=lower(title)", "books.lower(title)"),
        (
            "pages\"\nobject",
            "pages\"\norder = \"id DESC\"\nobject",
            "books.id DESC",
        ),
        ("books pages", "books unknown", "count.summary"),
        ("filter.id", "script.id", "unknown field"),
    ] {
        let source = READS.replace(before, after);
        assert_ne!(source, READS);
        fs::write(dir.path().join("infra/reads.toml"), &source).unwrap();
        let out = Command::new(KIT)
            .args(["check", "--json"])
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success(), "{source}");
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], "I002", "{d}");
        assert!(
            d["message"].as_str().unwrap().contains(diagnostic),
            "{after}: {d}"
        );
    }
    assert!(!dir.path().join("build/aiv_infra/reads.py").exists());
}

#[test]
fn compiled_reads_preserve_shape_bind_parameters_and_batch_child_queries() {
    let dir = project();
    fs::write(dir.path().join("infra/reads.toml"), READS).unwrap();
    let build = Command::new(KIT)
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = Command::new("python3")
        .args(["-B", "-c", r#"
from pathlib import Path
import sqlite3
from build.aiv_infra import reads

db = sqlite3.connect(':memory:')
db.executescript(Path('build/aiv_infra/schema.sql').read_text())
db.executemany("INSERT INTO books VALUES (?, ?, ?, ?, NULL)",
               [('a', 'CAFÉ', 0, 'A'), ('b', 'Notes', 0, None), ('c', 'Hidden', 1, None)])
db.executemany("INSERT INTO pages VALUES (?, ?, ?, ?, ?, ?)",
               [(2, 'a', 2, 'Last', 'private', None), (3, 'a', 1, 'First', 'private', 5.0)])
db.execute("INSERT INTO remarks VALUES (1, 2, 'OK')")
db.execute("PRAGMA query_only=ON")
assert reads.counts(db, 'summary') == {'books': 3, 'pages': 2}
trace = []
db.set_trace_callback(trace.append)
total, books = reads.query(db, 'books', [('visible', '')], limit=2, count=True)
assert total == 2 and len(trace) == 4, trace
assert all('body' not in sql and 'cover' not in sql and 'SELECT *' not in sql for sql in trace)
assert list(books[0]) == reads.names('books') == ['id', 'name', 'hidden', 'byline', 'pages']
assert reads.names('books', 'byline') == ['name']
assert books == [
    {'id':'a', 'name':'CAFÉ', 'hidden':False, 'byline':{'name':'A'}, 'pages':[
        {'title':'First', 'weight':5, 'remarks':[]},
        {'title':'Last', 'weight':None, 'remarks':['OK']}]},
    {'id':'b', 'name':'Notes', 'hidden':False, 'byline':None, 'pages':[]}]
assert type(books[0]['pages'][0]['weight']) is int
assert books[0]['hidden'] is False
trace.clear()
assert reads.query(db, 'books', limit=1, only=['byline'])[1] == [{'byline': {'name':'A'}}]
assert len(trace) == 1, trace
assert reads.query(db, 'books', [('search', '%café%'), ('page', 'Last')])[1] == books[:1]
assert reads.query(db, 'books', [('by', 'b')])[1] == []
assert reads.query(db, 'books', [('by', "a' OR 1=1 --")])[1] == []
assert reads.query(db, 'books', limit=1, offset=1, count=True) == (3, books[1:])
assert reads.query(db, 'contents', [('id', '02')])[1] == [{'id':2, 'book':{'title':'CAFÉ'}}]
db.row_factory = sqlite3.Row
assert reads.project(db, 'books', db.execute('SELECT * FROM books WHERE hidden=0 ORDER BY id')) == books
assert reads.query(db, 'notes', [('keys', [])])[1] == []
notes = [{'id':'a', 'description':None}, {'id':'b', 'description':'Notes'}]
assert reads.query(db, 'notes', [('keys', ['b', 'a', 'a'])])[1] == notes
assert reads.project(db, 'notes', db.execute('SELECT * FROM books ORDER BY id LIMIT 2')) == notes
assert reads.query(db, 'notes', [('attributed', '')])[1] == notes[:1]
assert reads.query(db, 'notes', [('written', '')])[1] == notes[:1]
for value in ['a', [1]]:
    try:
        reads.query(db, 'notes', [('keys', value)])
    except ValueError:
        pass
    else:
        raise AssertionError(value)
# A hidden source containing undecodable text must never reach the Python codec.
db.execute('PRAGMA query_only=OFF')
db.execute("UPDATE books SET title=CAST(X'80' AS TEXT) WHERE id='a'")
db.execute("UPDATE books SET cover=X'01' WHERE id='b'")
trace.clear()
assert reads.query(db, 'notes', [('keys', ['a', 'b'])])[1] == [
    {'id':'a', 'description':None}, {'id':'b', 'description':None}]
assert len(trace) == 1 and 'CASE WHEN' in trace[0], trace
db.rollback()
for params in [dict(filters=[('id', True)]), dict(filters=[('id', '1+1')]),
               dict(filters=[('invalid', 'a')]), dict(limit=-1), dict(limit=1, offset=1.5),
               dict(only=['not_declared'])]:
    try:
        reads.query(db, 'contents', **params)
    except (ValueError, KeyError):
        pass
    else:
        raise AssertionError(params)
"#])
        .env("PYTHONPATH", Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
