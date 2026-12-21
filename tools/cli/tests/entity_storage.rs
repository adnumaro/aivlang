#![cfg(feature = "server")]
//! Exercise the generated entity projection in a disposable PostgreSQL schema.
mod infra_support;

use aivlang::Plans;
use infra_support::Database;
use postgres::Client;
use serde_json::{Value, json};
use std::{fs, process::Command};

const ENTITIES: &str = r#"entity Workspace
  id Id(UUID)

entity User
  id Id(Incremental)

entity Document
  id Id
  workspace WorkspaceId
  owner UserId
  title String(4) Exp
  content String Exp
  private_note String
  status Draft | Published Exp
  score Int16 Exp
  rank Int32 Exp
  hits Int64 Exp
  archived Bool Exp

storage
  index workspace
"#;

fn projection() -> Plans {
    generate(ENTITIES).0
}

fn generate(contract: &str) -> (Plans, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition = 3\nentry = 'main'\n[modules.main]\nexports = ['main']\n",
    )
    .unwrap();
    fs::write(root.join("src/main.aivl"), "main = Nil\n").unwrap();
    fs::write(root.join("infra/entities.aivl"), contract).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("generate")
        .arg(root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let ddl = fs::read_to_string(root.join("build/aiv_infra/schema.sql")).unwrap();
    (Plans::load(root).unwrap(), ddl)
}

#[track_caller]
fn rejected(db: &mut Client, sql: &str, state: &str) {
    let err = db.execute(sql, &[]).unwrap_err();
    assert_eq!(err.code().unwrap().code(), state, "{sql} · {err}");
}

#[test]
fn generated_ids_references_and_public_columns_follow_the_entity_contract() {
    let plans = projection();
    let pg = Database::fresh();
    let mut db = pg.connect();
    plans.initialize(&mut db, &pg.name).unwrap();
    let columns = db
        .query_one(
            "SELECT jsonb_object_agg(attname, format_type(atttypid, atttypmod)),
                    bool_and(attnotnull), bool_and(NOT atthasdef) FILTER (WHERE attname <> 'id')
             FROM pg_attribute WHERE attrelid = 'document'::regclass
               AND attnum > 0 AND NOT attisdropped",
            &[],
        )
        .unwrap();
    // The full set excludes private_note. Only the entity's own id gets a default.
    assert_eq!(
        columns.get::<_, Value>(0),
        json!({
            "id": "uuid", "workspace": "uuid", "owner": "bigint",
            "title": "text", "content": "text", "status": "text",
            "score": "smallint", "rank": "integer", "hits": "bigint", "archived": "boolean"
        })
    );
    assert!(columns.get::<_, bool>(1));
    assert!(columns.get::<_, bool>(2));
    let index = db
        .query_one(
            r#"SELECT EXISTS (SELECT FROM pg_indexes
               WHERE schemaname = current_schema() AND tablename = 'document'
               AND replace(indexdef, '"', '') LIKE '%(workspace)')"#,
            &[],
        )
        .unwrap();
    assert!(index.get::<_, bool>(0));

    let workspace = db
        .query_one(
            "INSERT INTO workspace DEFAULT VALUES RETURNING uuid_extract_version(id)",
            &[],
        )
        .unwrap();
    assert_eq!(workspace.get::<_, i16>(0), 4);
    for next in [1i64, 2] {
        let user = db
            .query_one(r#"INSERT INTO "user" DEFAULT VALUES RETURNING id"#, &[])
            .unwrap();
        assert_eq!(user.get::<_, i64>(0), next);
    }
    let document = db
        .query_one(
            "INSERT INTO document (workspace, owner, title, content, status, score, rank, hits, archived)
             SELECT id, 1, 'aé🚀表', repeat('x', 1024), 'Draft', -32768, 2147483647, 9223372036854775807, false
             FROM workspace RETURNING uuid_extract_version(id), title, char_length(content), archived",
            &[],
        )
        .unwrap();
    assert_eq!(document.get::<_, i16>(0), 7);
    assert_eq!(document.get::<_, &str>(1), "aé🚀表");
    assert_eq!(document.get::<_, i32>(2), 1024);
    assert!(!document.get::<_, bool>(3));
    assert_eq!(
        db.execute("UPDATE document SET status = 'Published'", &[])
            .unwrap(),
        1
    );

    // A non-RFC UUID yields a null version. SQL CHECK must reject it explicitly.
    for (sql, state) in [
        (r#"INSERT INTO "user"(id) VALUES (10)"#, "428C9"),
        ("INSERT INTO workspace(id) VALUES (uuidv7())", "23514"),
        ("UPDATE document SET id = uuidv4()", "23514"),
        (
            "UPDATE document SET id = '00000000-0000-0000-0000-000000000000'",
            "23514",
        ),
        ("UPDATE document SET workspace = uuidv4()", "23503"),
        ("UPDATE document SET owner = 42", "23503"),
        ("UPDATE document SET owner = NULL", "23502"),
        ("UPDATE document SET title = 'aé🚀表x'", "23514"),
        ("UPDATE document SET title = 'abcd '", "23514"),
        ("UPDATE document SET status = 'draft'", "23514"),
        ("UPDATE document SET score = 32768", "22003"),
        ("UPDATE document SET rank = -2147483649", "22003"),
        ("UPDATE document SET hits = 9223372036854775808", "22003"),
    ] {
        rejected(&mut db, sql, state);
    }
}

#[test]
fn changing_only_the_id_generator_invalidates_an_existing_schema() {
    let plans = projection();
    let pg = Database::fresh();
    let mut db = pg.connect();
    plans.initialize(&mut db, &pg.name).unwrap();
    plans.initialize(&mut db, &pg.name).unwrap();
    db.batch_execute("ALTER TABLE document ALTER COLUMN id SET DEFAULT uuidv4()")
        .unwrap();
    let error = plans.initialize(&mut db, &pg.name).unwrap_err();
    assert!(error.to_string().contains("Incompatible schema"), "{error}");
}

#[test]
fn pii_changes_require_review_even_with_an_identical_projection() {
    let contract = |fields: &str| {
        generate(&format!(
            "entity Contact\n  id Id\n  active Bool Exp\n  {fields}\n"
        ))
    };
    let approved = "email String PII\n  phone String";
    let (plan, sql) = contract(approved);
    let pg = Database::fresh();
    let mut db = pg.connect();
    plan.initialize(&mut db, &pg.name).unwrap();
    plan.initialize(&mut db, &pg.name).unwrap();
    let catalog = db
        .query_one(
            "SELECT jsonb_agg(attname ORDER BY attnum),
                    NOT EXISTS (SELECT FROM pg_index
                                WHERE indrelid = 'contact'::regclass AND NOT indisprimary)
             FROM pg_attribute WHERE attrelid = 'contact'::regclass
               AND attnum > 0 AND NOT attisdropped",
            &[],
        )
        .unwrap();
    assert_eq!(catalog.get::<_, Value>(0), json!(["id", "active"]));
    assert!(catalog.get::<_, bool>(1));
    for fields in [
        "email String\n  phone String",
        "email String\n  phone String PII",
        "email String(120) PII\n  phone String",
    ] {
        let (changed, ddl) = contract(fields);
        assert_eq!(sql, ddl, "{fields}");
        let error = changed.initialize(&mut db, &pg.name).unwrap_err();
        assert!(
            error.to_string().contains("Incompatible schema"),
            "{fields} · {error}"
        );
    }
    contract(approved).0.initialize(&mut db, &pg.name).unwrap();
}
