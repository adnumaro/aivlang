#![cfg(feature = "server")]
//! Use the same statements against a database and reject incorrect column roles.
mod infra_support;
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SPEC: &str = r#"
table = "articles"
partition = "category"
draft = "working"
live = "published"
revision = "version"
owned = "edited"
created = "created"
updated = "updated"
kinds = ["posts"]
references.posts = ["units label retired", "fixed =item retired"]
"#;

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(root.join("src/main.aivl"), "pub pure main() { Nil }").unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition = 2\nentry = \"main\"\n\n[encryption.visible]\narticles = 'slug category working version published created updated edited'\nunits = 'id label retired'\nfixed = 'id retired'\n[modules.main]\nexports = [\"main\"]\n",
    )
    .unwrap();
    fs::write(
        root.join("infra/storage.toml"),
        r#"
[[table]]
name = "articles"
primary = "slug"
columns = ["String slug category working version","String? published created updated","Int edited"]

[[table]]
name = "units"
primary = "id"
columns = ["String id label","Int retired"]
seed = [{id = "leaf", label = "gram", retired = 0}]

[[table]]
name = "fixed"
primary = "id"
columns = ["String id","Int retired"]
seed = [{id = "other", retired = 0}, {id = "hidden", retired = 1}]
"#,
    )
    .unwrap();
    fs::write(root.join("infra/documents.toml"), SPEC).unwrap();
    dir
}

#[test]
fn rejects_mistyped_or_ambiguous_documents() {
    let dir = project();
    for invalid in [
        SPEC.replace("published", "edited"),
        SPEC.replace("working", "version"),
        SPEC.replace("label", "typo"),
        SPEC.replace("=item", "=bad'"),
        SPEC.replace("posts =", "missing ="),
        SPEC.replace("retired", "label"),
    ] {
        fs::write(dir.path().join("infra/documents.toml"), invalid).unwrap();
        let out = Command::new(KIT)
            .arg("generate")
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .contains("I005"),
            "{out:?}"
        );
        assert!(!dir.path().join("build").exists());
    }
}

#[test]
fn applies_only_the_expected_revision_and_preserves_bytes() {
    let dir = project();
    let out = Command::new(KIT)
        .arg("generate")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    use aivlang::{Document, Plans};
    use serde_json::{Value, json};
    let pg = infra_support::Database::fresh();
    let mut db = pg.connect();
    let plans = Plans::load(dir.path()).unwrap();
    plans.initialize(&mut db, &pg.name).unwrap();
    let save = |tx: &mut postgres::Transaction<'_>,
                action: &str,
                expected: Option<&str>,
                fields: &[(&str, Value)]| {
        plans.save(
            tx,
            Document {
                kind: "posts",
                key: "p",
                action,
                expected,
                fields,
            },
        )
    };
    let live = |tx: &mut postgres::Transaction<'_>| {
        tx.query_one("SELECT published FROM articles", &[])
            .unwrap()
            .get::<_, Option<String>>(0)
    };
    let mut tx = db.transaction().unwrap();
    assert_eq!(
        plans.references(&mut tx, "posts").unwrap(),
        json!({"leaf":"gram","other":"item"})
    );
    let first = save(&mut tx, "start", None, &[("b", json!(2)), ("a", json!(1))]).unwrap();
    assert_eq!(
        plans.state(&mut tx, "posts", "p").unwrap().unwrap()["expected"],
        first
    );
    assert_eq!(
        save(&mut tx, "start", None, &[]).unwrap_err().to_string(),
        "stale"
    );
    assert_eq!(
        save(&mut tx, "publish", Some(&first), &[("id", json!("other"))])
            .unwrap_err()
            .to_string(),
        "invalid_document"
    );
    assert_eq!(
        save(
            &mut tx,
            "publish",
            Some(&first),
            &[("a", json!(1)), ("a", json!(2))]
        )
        .unwrap_err()
        .to_string(),
        "invalid_document"
    );
    assert_eq!(
        save(&mut tx, "unknown", Some(&first), &[])
            .unwrap_err()
            .to_string(),
        "bad_action"
    );
    let second = save(
        &mut tx,
        "publish",
        Some(&first),
        &[("a", json!(1)), ("b", json!(2))],
    )
    .unwrap();
    assert_ne!(first, second);
    let original = Some(r#"{"id":"p","b":2,"a":1}"#.to_owned());
    assert_eq!(live(&mut tx), original);
    assert_eq!(
        save(&mut tx, "withdraw", Some(&first), &[])
            .unwrap_err()
            .to_string(),
        "stale"
    );
    let third = save(
        &mut tx,
        "save",
        Some(&second),
        &[("a", json!(true)), ("b", json!(2))],
    )
    .unwrap();
    assert_eq!(
        plans.state(&mut tx, "posts", "p").unwrap().unwrap()["fields"]["a"],
        true
    );
    assert_eq!(live(&mut tx), original);
    tx.commit().unwrap();
    let mut tx = db.transaction().unwrap();
    save(&mut tx, "withdraw", Some(&third), &[]).unwrap();
    assert_eq!(live(&mut tx), None);
    tx.execute("INSERT INTO fixed VALUES('leaf',0)", &[])
        .unwrap();
    assert_eq!(
        plans.references(&mut tx, "posts").unwrap_err().to_string(),
        "ambiguous_reference"
    );
    for invalid in ["[]", r#"{"id":"p","id":"p"}"#] {
        tx.execute("UPDATE articles SET working=$1", &[&invalid])
            .unwrap();
        assert_eq!(
            plans.state(&mut tx, "posts", "p").unwrap_err().to_string(),
            "invalid_document"
        );
    }
    tx.rollback().unwrap();
    assert_eq!(live(&mut db.transaction().unwrap()), original);
    plans.initialize(&mut db, &pg.name).unwrap();
    db.batch_execute("ALTER TABLE articles ADD COLUMN unrelated INTEGER")
        .unwrap();
    assert!(plans.initialize(&mut db, &pg.name).is_err());
}

#[test]
fn draft_cannot_be_renamed_filtered_or_used_to_order_a_read_view() {
    let dir = project();
    let path = dir.path().join("infra/reads.toml");
    let run = |view: &str| {
        fs::write(&path, format!("[read.articles]\n{view}")).unwrap();
        Command::new(KIT)
            .args(["check", "--json"])
            .arg(dir.path())
            .output()
            .unwrap()
    };
    assert!(run("fields='slug published'").status.success());
    let schema = dir.path().join("infra/storage.toml");
    let text = fs::read_to_string(&schema).unwrap();
    fs::write(
        &schema,
        text.replace(
            "primary = \"slug\"",
            "primary = \"slug\"\nreferences.working = {to='articles.slug'}",
        ),
    )
    .unwrap();
    assert!(run("fields='slug published'").status.success());
    for view in [
        "fields='slug'\nfilter.leak='exists articles.working'",
        "fields='published=working'",
        "fields='slug'\nfilter.leak='working'",
        "fields='slug'\norder='working'",
        "fields='alias'\nobject.alias='safe=working'",
        "fields='body'\nfallback.body='working published'",
    ] {
        let out = run(view);
        assert!(!out.status.success());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains("I002") && error.contains("private draft"),
            "{out:?}"
        );
    }
}

#[test]
fn concurrent_initializers_share_one_logged_schema_and_one_seed() {
    let dir = project();
    assert!(
        Command::new(KIT)
            .arg("generate")
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );
    let plans = aivlang::Plans::load(dir.path()).unwrap();
    for _ in 0..10 {
        let pg = infra_support::Database::fresh();
        let ready = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let mut db = pg.connect();
                    ready.wait();
                    plans.initialize(&mut db, &pg.name).unwrap();
                });
            }
        });
        let mut db = pg.connect();
        for table in ["units", "aiv_contract"] {
            assert_eq!(
                db.query_one(&format!("SELECT count(*) FROM {table}"), &[])
                    .unwrap()
                    .get::<_, i64>(0),
                1
            );
        }
        assert_eq!(
            db.query_one(
                "SELECT relpersistence::text FROM pg_class WHERE oid='units'::regclass",
                &[]
            )
            .unwrap()
            .get::<_, String>(0),
            "p"
        );
        assert!(
            db.query(
                "SELECT FROM pg_index WHERE indrelid='units'::regclass AND NOT indisvalid",
                &[]
            )
            .unwrap()
            .is_empty()
        );
    }
}
