#![cfg(feature = "server")]
//! Inspect the generated projection and its visibility boundary without a database.
use aivlang::Plans;
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const MANIFEST: &str = "edition=3\nentry='main'\n[modules.main]\nexports=['main']\n";
const CONTRACT: &str = "infra/entities.aivl";
const DOCUMENT: &str = "entity Document
  id Id
  workspace WorkspaceId
  owner UserId
  external_id String
  title String(160) Exp
  notes Bytes
  status Draft | Published Exp
storage
  index workspace

entity Workspace
  id Id(UUID)
entity User
  id Id(Incremental)
";

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(root.join("aiv.toml"), MANIFEST).unwrap();
    fs::write(root.join("src/main.aivl"), "main = Nil\n").unwrap();
    fs::write(root.join(CONTRACT), DOCUMENT).unwrap();
    dir
}

#[track_caller]
fn kit(dir: &TempDir, action: &str, success: bool) -> Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.arg(action).arg(dir.path());
    if action != "generate" {
        cmd.arg("--json");
    }
    let out = cmd.output().unwrap();
    assert_eq!(
        out.status.success(),
        success,
        "{out:?}\n{}",
        fs::read_to_string(dir.path().join(CONTRACT)).unwrap()
    );
    let bytes = if success { &out.stdout } else { &out.stderr };
    let reply: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(reply["ok"], success);
    if !success {
        assert_eq!(reply["code"], "I007", "{reply}");
    }
    reply
}

#[test]
fn forward_references_follow_the_target_identity_and_only_approved_data_is_visible() {
    let dir = project();
    let bundle = dir.path().join("build/aiv_infra");
    kit(&dir, "check", true);
    let info = &kit(&dir, "inspect", true)["infrastructure"];
    assert!(!bundle.exists());
    let entities = &info["entities"];
    assert_eq!(entities["Document"]["generator"], "uuidv7");
    assert_eq!(entities["Workspace"]["generator"], "uuidv4");
    assert_eq!(entities["User"]["generator"], "identity");
    assert_eq!(entities["Document"]["indexes"], json!(["workspace"]));
    let fields = &entities["Document"]["fields"];
    for (name, projection) in [
        ("id", "identity"),
        ("workspace", "reference"),
        ("owner", "reference"),
        ("title", "explicit"),
        ("status", "explicit"),
        ("external_id", "omitted"),
        ("notes", "omitted"),
    ] {
        assert_eq!(fields[name]["projection"], projection, "{name}");
    }
    assert_eq!(
        info["tables"]["document"],
        json!({
            "id":"Id","workspace":"WorkspaceId","owner":"UserId",
            "title":"String(160)","status":"Draft | Published"
        })
    );
    assert_eq!(&kit(&dir, "generate", true)["infrastructure"], info);
    let metadata: Value =
        serde_json::from_slice(&fs::read(bundle.join("entities.json")).unwrap()).unwrap();
    assert_eq!(&metadata, entities);
    let sql = fs::read_to_string(bundle.join("schema.sql")).unwrap();
    for clause in [
        "DEFAULT pg_catalog.uuidv7()",
        "DEFAULT pg_catalog.uuidv4()",
        "BIGINT GENERATED ALWAYS AS IDENTITY",
        r#""workspace" UUID NOT NULL"#,
        r#""owner" BIGINT NOT NULL"#,
        r#"FOREIGN KEY ("workspace") REFERENCES "workspace" ("id")"#,
        r#"FOREIGN KEY ("owner") REFERENCES "user" ("id")"#,
        r#"char_length("title") <= 160"#,
        r#""status" IN ('Draft', 'Published')"#,
    ] {
        assert!(sql.contains(clause), "{clause}\n{sql}");
    }
    assert!(sql.rfind("CREATE TABLE").unwrap() < sql.find("ALTER TABLE").unwrap());
    assert!(!sql.contains("external_id") && !sql.contains("notes"));
}

#[test]
fn generation_is_repeatable_and_changing_visibility_invalidates_the_bundle() {
    let dir = project();
    let root = dir.path();
    let generate = || {
        kit(&dir, "generate", true);
        Plans::load(root).unwrap();
        fs::read(root.join("build/aiv_infra/manifest.json")).unwrap()
    };
    let first = generate();
    assert_eq!(first, generate());
    fs::write(
        root.join(CONTRACT),
        DOCUMENT.replace("notes Bytes", "notes Bytes Exp"),
    )
    .unwrap();
    assert!(Plans::load(root).is_err());
    assert_ne!(first, generate());
    assert!(
        fs::read_to_string(root.join("build/aiv_infra/schema.sql"))
            .unwrap()
            .contains(r#""notes" BYTEA NOT NULL"#)
    );
}

#[test]
fn pii_changes_the_contract_without_widening_the_sql_projection() {
    let dir = project();
    let root = dir.path();
    let bundle = root.join("build/aiv_infra");
    let read = |file: &str| -> Value {
        serde_json::from_slice(&fs::read(bundle.join(file)).unwrap()).unwrap()
    };
    fs::write(
        root.join("aiv.toml"),
        MANIFEST.replace("edition=3", "edition=4"),
    )
    .unwrap();
    let contract = "entity Contact
  id Id
  email String(160) PII
  photo Bytes PII
  channel Phone | Mail PII
  label String
  active Bool Exp
storage
  index active
";
    fs::write(root.join(CONTRACT), contract).unwrap();
    kit(&dir, "check", true);
    let info = &kit(&dir, "inspect", true)["infrastructure"];
    assert!(!bundle.exists());
    let contact = &info["entities"]["Contact"];
    for (name, ty) in [
        ("email", "String(160)"),
        ("photo", "Bytes"),
        ("channel", "Phone | Mail"),
    ] {
        assert_eq!(
            contact["fields"][name],
            json!({"type":ty,"projection":"omitted","classification":"PII"})
        );
    }
    assert_eq!(contact["indexes"], json!(["active"]));
    assert_eq!(
        info["tables"]["contact"],
        json!({"id":"Id","active":"Bool"})
    );
    assert_eq!(&kit(&dir, "generate", true)["infrastructure"], info);
    Plans::load(root).unwrap();
    assert_eq!(read("entities.json"), info["entities"]);
    let ddl = fs::read_to_string(bundle.join("schema.sql")).unwrap();
    for hidden in ["email", "photo", "channel", "Phone", "Mail", "label"] {
        assert!(!ddl.contains(hidden), "{ddl}");
    }
    let before = read("manifest.json");
    fs::write(
        root.join(CONTRACT),
        contract.replace("String(160) PII", "String(160)"),
    )
    .unwrap();
    assert!(Plans::load(root).is_err());
    kit(&dir, "generate", true);
    Plans::load(root).unwrap();
    let after = read("manifest.json");
    assert_ne!(
        before["contracts"]["entities.aivl"],
        after["contracts"]["entities.aivl"]
    );
    assert_ne!(
        before["outputs"]["entities.json"],
        after["outputs"]["entities.json"]
    );
    assert_eq!(fs::read_to_string(bundle.join("schema.sql")).unwrap(), ddl);
    assert_eq!(
        read("entities.json")["Contact"]["fields"]["email"],
        json!({"type":"String(160)","projection":"omitted"})
    );
}

#[test]
fn pii_preserves_existing_entity_names_references_and_enum_tags() {
    let dir = project();
    let source = "entity PII
  id Id
  parent PIIId
  first PII | Internal Exp
  last Internal | PII Exp
  tight Internal| PII
  single Internal|PII
  middle Internal | PII | Closed Exp
";
    fs::write(dir.path().join(CONTRACT), source).unwrap();
    let info = &kit(&dir, "inspect", true)["infrastructure"];
    let fields = &info["entities"]["PII"]["fields"];
    assert_eq!(fields["parent"]["projection"], "reference");
    for name in ["first", "last", "middle"] {
        assert_eq!(fields[name]["projection"], "explicit");
        assert!(fields[name].get("classification").is_none());
    }
    for name in ["tight", "single"] {
        assert_eq!(fields[name]["projection"], "omitted");
        assert!(fields[name].get("classification").is_none());
    }
    fs::write(
        dir.path().join(CONTRACT),
        format!("{source}  kind Internal | PII PII\n"),
    )
    .unwrap();
    let generated = kit(&dir, "generate", true);
    assert_eq!(
        generated["infrastructure"]["entities"]["PII"]["fields"]["kind"],
        json!({"type":"Internal | PII","projection":"omitted","classification":"PII"})
    );
}

#[test]
fn conflicting_or_misplaced_pii_never_generates_a_projection() {
    let dir = project();
    for (fields, line) in [
        ("id Id PII", 2),
        ("id Id(UUID) PII", 2),
        ("id Id(Incremental) PII", 2),
        ("id Id\n  owner ContactId PII", 3),
        ("id Id\n  email PII", 3),
        ("id Id\n  email PII String", 3),
        ("id Id\n  email String PII Exp", 3),
        ("id Id\n  email String Exp PII", 3),
        ("id Id\n  email String PII PII", 3),
        ("id Id\n  kind Phone | Mail PII Exp", 3),
        ("id Id\n  email String | PII", 3),
        ("id Id\n  photo Bytes|PII", 3),
        ("id Id\n  photo Bytes | PII Exp", 3),
        ("id Id\n  kind Phone | Mail Exp PII", 3),
        ("id Id\n  email String(160) PII\nstorage\n  index email", 5),
    ] {
        fs::write(
            dir.path().join(CONTRACT),
            format!("entity Contact\n  {fields}\n"),
        )
        .unwrap();
        let error = kit(&dir, "generate", false);
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(&format!("line {line} ·")), "{error}");
        assert!(message.contains("PII"), "{error}");
    }
    assert!(!dir.path().join("build").exists());
}

#[test]
fn unsupported_or_ambiguous_declarations_cannot_create_a_projection() {
    let dir = project();
    for bad in [
        "",
        "entity Document",
        "entity Document\n id Id",
        "entity Document\n  id String",
        "entity Document\n  id Id(Unknown)",
        "entity Document\n  id Id Exp",
        "entity Document\n  id Id\n  id Id",
        "entity Document\n  id Id\n  owner UnknownId",
        "entity Document\n  id Id\n  ref DocumentId Exp",
        "entity Document\n  id Id\n  title String Exp Exp",
        "entity Document\n  id Id\n  title String Expose",
        "entity Document\n  id Id\n  title String Exps",
        "entity Document\n  id Id\n  title String(0) Exp",
        "entity Document\n  id Id\n  status Draft | Draft Exp",
        "entity Document\n  id Id\n  ctid String Exp",
        "entity Document\n  id Id\n  xmin Int64",
        "entity Document\n  id Id\naccess\n  delete never",
        "entity Document\n  id Id\n  note String\nstorage\n  visible note",
        "entity Document\n  id Id\n  note String\nstorage\n  index note",
    ] {
        fs::write(dir.path().join(CONTRACT), bad).unwrap();
        kit(&dir, "check", false);
    }
    assert!(!dir.path().join("build").exists());
}

#[test]
fn projected_indexes_require_a_bounded_key_and_generated_names_stay_reserved() {
    let dir = project();
    let file = dir.path().join(CONTRACT);
    for (ty, valid) in [
        ("String", false),
        ("Bytes", false),
        ("String(513)", false),
        ("String(512)", true),
        ("Int16", true),
        ("Int32", true),
        ("Int64", true),
        ("Bool", true),
        ("Draft | Published", true),
    ] {
        let fields = format!("entity Document\n  id Id\n  label {ty} Exp\n");
        fs::write(&file, &fields).unwrap();
        kit(&dir, "check", true);
        fs::write(&file, format!("{fields}storage\n  index label\n")).unwrap();
        kit(&dir, "check", valid);
    }
    for name in [
        "DocumentPkey",
        "DocumentIdSeq",
        "DocumentScoreIdx",
        "DocumentScoreIdx1",
    ] {
        fs::write(
            &file,
            format!("entity Document\n  id Id(Incremental)\n  score Int16 Exp\nstorage\n  index score\nentity {name}\n  id Id\n"),
        )
        .unwrap();
        kit(&dir, "check", false);
    }
}

#[test]
fn entity_visibility_cannot_be_combined_with_legacy_plans_or_a_second_policy() {
    let dir = project();
    let root = dir.path();
    fs::write(
        root.join("aiv.toml"),
        format!("{MANIFEST}[encryption.visible]\ndocument='id title'\n"),
    )
    .unwrap();
    kit(&dir, "inspect", false);
    fs::write(root.join("aiv.toml"), MANIFEST).unwrap();
    fs::write(
        root.join("infra/storage.toml"),
        "[[table]]\nname='users'\nprimary='id'\ncolumns=['Int id']\n",
    )
    .unwrap();
    kit(&dir, "generate", false);
    assert!(!root.join("build").exists());
}
