#![cfg(feature = "server")]
//! Compile generic read plans and exercise the emitted adapter on a PostgreSQL schema.
use serde_json::Value;
mod infra_support;
use std::{fs, process::Command};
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
        "edition = 2\nentry = \"main\"\n\n[encryption.visible]\nbooks = 'id title hidden author cover'\npages = 'id book position title body weight'\nremarks = 'id page message'\n[modules.main]\nexports = [\"main\"]\n",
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
    assert!(!dir.path().join("build/aiv_infra/reads.json").exists());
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
    use aivlang::{Plans, Query};
    use serde_json::json;
    let pg = infra_support::Database::fresh();
    let mut db = pg.connect();
    let plans = Plans::load(dir.path()).unwrap();
    plans.initialize(&mut db, &pg.name).unwrap();
    db.batch_execute("INSERT INTO books VALUES ('a','CAFÉ',0,'A',NULL),('b','Notes',0,NULL,NULL),('c','Hidden',1,NULL,NULL);
        INSERT INTO pages VALUES(2,'a',2,'Last','private',NULL),(3,'a',1,'First','private',5.0);
        INSERT INTO remarks VALUES(1,2,'OK')").unwrap();
    let mut tx = db.build_transaction().read_only(true).start().unwrap();
    assert_eq!(
        plans.counts(&mut tx, "summary").unwrap(),
        json!({"books":3,"pages":2})
    );
    let books = plans
        .query(
            &mut tx,
            "books",
            Query {
                filters: &[("visible", json!(""))],
                limit: Some(2),
                count: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(books.total, Some(2));
    assert_eq!(books.statements.len(), 4);
    assert!(
        books
            .statements
            .iter()
            .all(|s| !s.contains("body") && !s.contains("cover") && !s.contains("SELECT *"))
    );
    assert_eq!(
        plans.names("books", None).unwrap(),
        ["id", "name", "hidden", "byline", "pages"]
    );
    assert_eq!(plans.names("books", Some("byline")).unwrap(), ["name"]);
    assert!(
        books.json.starts_with(
            r#"[{"id":"a","name":"CAFÉ","hidden":false,"byline":{"name":"A"},"pages":["#
        )
    );
    let expected = json!([
        {"id":"a","name":"CAFÉ","hidden":false,"byline":{"name":"A"},"pages":[
          {"title":"First","weight":5,"remarks":[]},{"title":"Last","weight":null,"remarks":["OK"]}]},
        {"id":"b","name":"Notes","hidden":false,"byline":null,"pages":[]}]);
    let parse = |wire: &str| serde_json::from_str::<Value>(wire).unwrap();
    assert_eq!(parse(&books.json), expected);
    let partial = plans
        .query(
            &mut tx,
            "books",
            Query {
                limit: Some(1),
                only: Some(&["byline"]),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(partial.statements.len(), 1);
    assert_eq!(parse(&partial.json), json!([{"byline":{"name":"A"}}]));
    let page = plans
        .query(
            &mut tx,
            "books",
            Query {
                limit: Some(1),
                offset: 1,
                count: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(page.total, Some(3));
    assert_eq!(parse(&page.json), json!([expected[1]]));
    let notes = json!([{"id":"a","description":null},{"id":"b","description":"Notes"}]);
    let rows = tx
        .query(
            "SELECT to_jsonb(b) FROM books b WHERE hidden=0 ORDER BY id",
            &[],
        )
        .unwrap()
        .iter()
        .map(|r| r.get::<_, Value>(0))
        .collect::<Vec<_>>();
    assert_eq!(
        parse(&plans.project(&mut tx, "books", &rows).unwrap()),
        expected
    );
    assert_eq!(
        parse(&plans.project(&mut tx, "notes", &rows).unwrap()),
        notes
    );
    for (name, filters, want) in [
        (
            "books",
            vec![("search", json!("%café%")), ("page", json!("Last"))],
            json!([expected[0]]),
        ),
        ("books", vec![("by", json!("b"))], json!([])),
        ("books", vec![("by", json!("a' OR 1=1 --"))], json!([])),
        (
            "contents",
            vec![("id", json!("02"))],
            json!([{"id":2,"book":{"title":"CAFÉ"}}]),
        ),
        ("notes", vec![("keys", json!([]))], json!([])),
        (
            "notes",
            vec![("keys", json!(["b", "a", "a"]))],
            notes.clone(),
        ),
        ("notes", vec![("attributed", json!(""))], json!([notes[0]])),
        ("notes", vec![("written", json!(""))], json!([notes[0]])),
    ] {
        let result = plans
            .query(
                &mut tx,
                name,
                Query {
                    filters: &filters,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(parse(&result.json), want, "{name} {filters:?}");
    }
    for (name, key, value) in [
        ("notes", "keys", json!("a")),
        ("notes", "keys", json!([1])),
        ("contents", "id", json!(true)),
        ("contents", "id", json!("1+1")),
        ("contents", "invalid", json!("a")),
    ] {
        assert!(
            plans
                .query(
                    &mut tx,
                    name,
                    Query {
                        filters: &[(key, value)],
                        ..Default::default()
                    }
                )
                .is_err()
        );
    }
    for spec in [
        Query {
            limit: Some(u64::MAX),
            ..Default::default()
        },
        Query {
            offset: 1,
            ..Default::default()
        },
        Query {
            only: Some(&["not_declared"]),
            ..Default::default()
        },
    ] {
        assert!(plans.query(&mut tx, "contents", spec).is_err())
    }
    tx.commit().unwrap();
    // PostgreSQL rejects malformed UTF-8 before storage. Exercise SQL masking with real text and bytes.
    assert!(
        db.execute(
            "UPDATE books SET title=convert_from(decode('80','hex'),'UTF8') WHERE id='a'",
            &[]
        )
        .is_err()
    );
    db.batch_execute("UPDATE books SET title='hidden content' WHERE id='a'; UPDATE books SET cover=decode('80','hex') WHERE id='b'").unwrap();
    let hidden = plans
        .query(
            &mut db,
            "notes",
            Query {
                filters: &[("keys", json!(["a", "b"]))],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        parse(&hidden.json),
        json!([{"id":"a","description":null},{"id":"b","description":null}])
    );
    assert_eq!(hidden.statements.len(), 1);
    assert!(hidden.statements[0].contains("CASE WHEN"));
}
