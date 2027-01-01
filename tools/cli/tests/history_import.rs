#![cfg(feature = "server")]
//! An existing plaintext history reserves its namespace in a disposable database.
//! This probe never replaces tables in the database named by the caller.
mod projects;
use postgres::{Client, NoTls};
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::tempdir;

const FIRST: &str = r#"{"id":"old-0","key":"keep-private","version":0,"value":{"amount":1}}"#;
const SECOND: &str = r#"{"id":"old-1","key":"keep-private","version":1,"value":{"amount":2}}"#;
const KIT: &str = env!("CARGO_BIN_EXE_aivk");

struct Sandbox {
    admin: Client,
    name: String,
    role: String,
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = self.admin.batch_execute(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        ));
        let _ = self
            .admin
            .batch_execute(&format!("DROP ROLE IF EXISTS {}", self.role));
    }
}

// Inspect both namespaces independently of the Kit. Include tuple versions to catch
// a rewrite even if the command restored the old contents.
fn histories(db: &mut Client) -> Value {
    let row = db
        .query_one(
            "SELECT to_regnamespace('aiv_tx_history') IS NULL
                    AND to_regnamespace('aiv_tx_other') IS NULL,
                jsonb_build_object(
                    'contracts', (SELECT jsonb_agg(jsonb_build_array(c.xmin::text, c)
                                      ORDER BY c.namespace) FROM public.aiv_contract_v1 c),
                    'ledger', (SELECT jsonb_agg(jsonb_build_array(l.xmin::text, l)
                                   ORDER BY l.namespace, l.revision) FROM public.aiv_ledger_v1 l))",
            &[],
        )
        .unwrap();
    assert!(row.get::<_, bool>(0), "a new namespace hid an existing history");
    row.get(1)
}

#[test]
fn plaintext_history_cannot_be_imported_or_shadowed() {
    let source = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
    let mut admin = Client::connect(&source, NoTls).unwrap();
    let row=admin.query_one("SELECT replace(gen_random_uuid()::text,'-',''),replace(gen_random_uuid()::text,'-','')",&[]).unwrap();
    let id: String = row.get(0);
    let pass: String = row.get(1);
    let name = format!("history_{id}");
    let role = format!("app_{id}");
    admin
        .batch_execute(&format!("CREATE DATABASE {name}"))
        .unwrap();
    let mut sandbox = Sandbox {
        admin,
        name: name.clone(),
        role: role.clone(),
    };
    sandbox
        .admin
        .batch_execute(&format!(
            "CREATE ROLE {role} LOGIN NOINHERIT PASSWORD '{pass}'"
        ))
        .unwrap();
    let url = format!("{}/{name}", source.rsplit_once('/').unwrap().0);
    let app_url = format!(
        "postgresql://{role}:{pass}@{}",
        url.rsplit_once('@').unwrap().1
    );
    let mut db = Client::connect(&url, NoTls).unwrap();
    db.batch_execute("CREATE TABLE public.aiv_contract_v1(namespace text COLLATE \"C\" PRIMARY KEY,shape text NOT NULL);
        CREATE TABLE public.aiv_ledger_v1(namespace text COLLATE \"C\" NOT NULL REFERENCES public.aiv_contract_v1(namespace),
        request_id text COLLATE \"C\" NOT NULL,entity_key text COLLATE \"C\" NOT NULL,revision bigint NOT NULL CHECK(revision>0),
        frame bytea NOT NULL CHECK(octet_length(frame) BETWEEN 1 AND 1048576),checksum bigint NOT NULL,
        PRIMARY KEY(namespace,request_id),UNIQUE(namespace,entity_key,revision));
        INSERT INTO public.aiv_contract_v1 VALUES ('history','raw'),('other','raw')").unwrap();
    // Both histories are valid. A damaged row must not be the reason for refusal.
    for (ns, request, revision, bytes, crc) in [
        ("history", "old-0", 1_i64, FIRST, 3449953907_i64),
        ("history", "old-1", 2, SECOND, 1279105178),
        ("other", "old-0", 1, FIRST, 3449953907),
    ] {
        db.execute(
            "INSERT INTO public.aiv_ledger_v1 VALUES ($1,$2,'keep-private',$3,$4,$5)",
            &[&ns, &request, &revision, &bytes.as_bytes(), &crc],
        )
        .unwrap();
    }
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    projects::modules(&dir.path(), &include_str!("projects/reservation.toml").replace("aiv_reservation", &role));
    fs::write(
        dir.path().join("src/main.aivl"),
        include_str!("../../../examples/reservation/src/main.aivl"),
    )
    .unwrap();
    let kit = |cmd: &str, namespace: &str, key: &projects::RootKey| {
        let mut c = Command::new(KIT);
        c.arg(cmd)
            .arg(dir.path())
            .env("AIV_KEY_FILE", key)
            .env("AIV_PRIVATE_TERMS", "none")
            .env("ERL_FLAGS", "+S 1")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_DATABASE_URL");
        c.args(["--postgres", namespace]);
        if cmd == "audit" {
            c.env("AIV_DATABASE_URL", &app_url);
        } else {
            c.env("AIV_ADMIN_DATABASE_URL", &url);
        }
        c
    };

    let before = histories(&mut db);
    assert_eq!(before["contracts"].as_array().unwrap().len(), 2);
    assert_eq!(before["ledger"].as_array().unwrap().len(), 3);

    let history = projects::RootKey::new("history");
    let import = kit("migrate", "history", &history).arg("--import-v1").output().unwrap();
    assert_eq!(import.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&import.stderr).contains("--import-v1"));
    assert_eq!(histories(&mut db), before);

    let blocked = kit("deploy", "history", &history).output().unwrap();
    assert!(!blocked.status.success());
    let reason = String::from_utf8_lossy(&blocked.stderr);
    assert!(reason.contains("P407") && reason.contains("plaintext history"), "{reason}");
    assert_eq!(histories(&mut db), before);

    // A different name still works on this database with the same project and logins.
    let key = projects::RootKey::new("fresh");
    let fresh = kit("deploy", "fresh", &key).output().unwrap();
    assert!(fresh.status.success(), "{fresh:?}");
    let audit = kit("audit", "fresh", &key).args(["--deep", "--json"]).output().unwrap();
    assert!(audit.status.success(), "{audit:?}");
    assert_eq!(serde_json::from_slice::<Value>(&audit.stdout).unwrap()["history_rows"], 0);
    assert_eq!(histories(&mut db), before);
}
