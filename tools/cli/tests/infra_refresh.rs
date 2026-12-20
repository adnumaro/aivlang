#![cfg(feature = "server")]
//! Exercise the generated refresh boundary with two isolated PostgreSQL schemas.
mod infra_support;
use std::{fs, process::Command};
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

[encryption.visible]
assets = 'id token title alternate'
links = 'id start finish'
notes = 'id body'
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
    use serde_json::{Value, json};
    let target = infra_support::Database::fresh();
    let source = infra_support::Database::fresh();
    let mut db = target.connect();
    let mut incoming = source.connect();
    let plans = aivlang::Plans::load(dir.path()).unwrap();
    plans.initialize(&mut db, &target.name).unwrap();
    plans.initialize(&mut incoming, &source.name).unwrap();
    db.batch_execute(
        "INSERT INTO assets VALUES(2,'keep','old',NULL),(4,'retire','old',NULL);
        INSERT INTO links VALUES('old',2,4);
        INSERT INTO notes VALUES('a','saved');
        CREATE TABLE history(item TEXT);
        INSERT INTO history VALUES('retained');
        CREATE TABLE asset_sequence(slot BIGINT PRIMARY KEY CHECK(slot=1),high BIGINT NOT NULL);
        INSERT INTO asset_sequence VALUES(1,8)",
    )
    .unwrap();
    incoming
        .batch_execute(
            "INSERT INTO assets VALUES(100,'keep','edited',NULL),(2,'new','incoming',NULL);
        INSERT INTO links VALUES('pair',100,2),('single',2,NULL);
        INSERT INTO notes VALUES('a','incoming')",
        )
        .unwrap();
    let rows = |tx: &mut postgres::Transaction<'_>, name: &str| {
        tx.query(
            &format!("SELECT to_jsonb(t) FROM (SELECT * FROM {name} ORDER BY 1) t"),
            &[],
        )
        .unwrap()
        .into_iter()
        .map(|r| r.get::<_, Value>(0))
        .collect::<Vec<_>>()
    };
    let reject = |tx: &mut postgres::Transaction<'_>, src: &mut postgres::Client, reason: &str| {
        let snapshot = |tx: &mut postgres::Transaction<'_>| {
            ["assets", "links", "notes", "history", "asset_sequence"].map(|name| rows(tx, name))
        };
        let before = snapshot(tx);
        let err = plans
            .replace(tx, src, |_, _| -> aivlang::Result<()> {
                panic!("Unexpected refresh")
            })
            .unwrap_err();
        assert!(err.to_string().contains(reason), "{err:?}");
        assert_eq!(snapshot(tx), before);
    };
    let mut tx = db.transaction().unwrap();
    plans
        .replace(&mut tx, &mut incoming, |_, src| {
            assert_eq!(
                src.query_one("SELECT body FROM notes", &[])?
                    .get::<_, String>(0),
                "incoming"
            );
            let mut attempt = src.transaction()?;
            assert_eq!(
                attempt
                    .execute("DELETE FROM notes", &[])
                    .unwrap_err()
                    .code()
                    .unwrap()
                    .code(),
                "25006"
            );
            attempt.rollback()?;
            Ok(())
        })
        .unwrap();
    assert_eq!(rows(&mut tx,"assets"),json!([{"id":2,"token":"keep","title":"edited","alternate":null},{"id":9,"token":"new","title":"incoming","alternate":null}]).as_array().unwrap().clone());
    assert_eq!(
        rows(&mut tx, "links"),
        [
            json!({"id":"pair","start":2,"finish":9}),
            json!({"id":"single","start":9,"finish":null})
        ]
    );
    assert_eq!(rows(&mut tx, "notes"), [json!({"id":"a","body":"saved"})]);
    assert_eq!(rows(&mut tx, "history"), [json!({"item":"retained"})]);
    assert_eq!(
        rows(&mut tx, "asset_sequence"),
        [json!({"slot":1,"high":9})]
    );
    tx.commit().unwrap();
    incoming.batch_execute("DELETE FROM links; DELETE FROM assets; INSERT INTO assets VALUES(9,'next','latest',NULL)").unwrap();
    let mut tx = db.transaction().unwrap();
    let err = plans
        .replace(&mut tx, &mut incoming, |tx, _| -> aivlang::Result<()> {
            assert_eq!(rows(tx, "assets")[0]["id"], 10);
            tx.execute("DELETE FROM notes", &[])?;
            Err("Host rejected".into())
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "Host rejected");
    assert_eq!(rows(&mut tx, "notes"), [json!({"id":"a","body":"saved"})]);
    assert_eq!(
        rows(&mut tx, "asset_sequence"),
        [json!({"slot":1,"high":9})]
    );
    assert_eq!(rows(&mut tx, "links").len(), 2);
    tx.execute("UPDATE asset_sequence SET high=9223372036854775807", &[])
        .unwrap();
    reject(&mut tx, &mut incoming, "Exhausted");
    tx.execute("UPDATE asset_sequence SET high=9", &[]).unwrap();
    // PostgreSQL enforces references at the source, before refresh can read an orphan.
    assert_eq!(
        incoming
            .execute("INSERT INTO links VALUES('orphan',42,NULL)", &[])
            .unwrap_err()
            .code()
            .unwrap()
            .code(),
        "23503"
    );
    tx.batch_execute("CREATE FUNCTION side_effect() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN DELETE FROM history; RETURN OLD; END $$;
        CREATE TRIGGER side_effect AFTER DELETE ON assets FOR EACH ROW EXECUTE FUNCTION side_effect()").unwrap();
    reject(&mut tx, &mut incoming, "trigger");
    tx.batch_execute(
        "DROP TRIGGER side_effect ON assets;
        CREATE TABLE other(asset BIGINT REFERENCES assets(id) ON DELETE CASCADE);
        INSERT INTO other VALUES(2)",
    )
    .unwrap();
    reject(&mut tx, &mut incoming, "depends");
    assert_eq!(rows(&mut tx, "other"), [json!({"asset":2})]);
    incoming
        .batch_execute("ALTER TABLE assets RENAME COLUMN title TO changed")
        .unwrap();
    reject(&mut tx, &mut incoming, "schema");
    tx.rollback().unwrap();
}
