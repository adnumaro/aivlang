#![cfg(feature = "server")]
//! Import the exact dev.12 wire representation in a separate disposable database.
//! This probe never replaces tables in the database named by the caller.
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use tempfile::tempdir;

const FIRST: &str = r#"{"id":"old-0","key":"keep-private","version":0,"value":{"amount":1}}"#;
const SECOND: &str = r#"{"id":"old-1","key":"keep-private","version":1,"value":{"amount":2}}"#;
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const KEY: &str = "1112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f30";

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

#[test]
fn legacy_import_is_atomic_preserves_receipts_and_retires_plaintext() {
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
    // Alter the final CRC to test rollback of both the schema and the first row.
    for (ns, request, revision, bytes, crc) in [
        ("history", "old-0", 1_i64, FIRST, 3449953907_i64),
        ("history", "old-1", 2, SECOND, 0),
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
    fs::write(
        dir.path().join("aiv.toml"),
        include_str!("../../../examples/reservation/aiv.toml").replace("aiv_reservation", &role),
    )
    .unwrap();
    fs::write(
        dir.path().join("src/main.aivl"),
        include_str!("../../../examples/reservation/src/main.aivl"),
    )
    .unwrap();
    let kit = |cmd: &str| {
        let mut c = Command::new(KIT);
        c.arg(cmd)
            .arg(dir.path())
            .env("AIV_SECRET", KEY)
            .env("AIV_PRIVATE_TERMS", "none")
            .env("ERL_FLAGS", "+S 1")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_DATABASE_URL");
        if cmd != "build" {
            c.args(["--postgres", "history"]);
            if cmd == "audit" {
                c.env("AIV_DATABASE_URL", &app_url);
            } else {
                c.env("AIV_ADMIN_DATABASE_URL", &url);
            }
        }
        c
    };
    let import = || kit("migrate").arg("--import-v1").output().unwrap();
    assert!(!kit("deploy").output().unwrap().status.success());
    assert!(!import().status.success());
    let r = db
        .query_one(
            "SELECT to_regnamespace('aiv_tx_history') IS NULL, count(*) FROM public.aiv_ledger_v1",
            &[],
        )
        .unwrap();
    assert!(r.get::<_, bool>(0));
    assert_eq!(r.get::<_, i64>(1), 3);
    db.execute(
        "UPDATE public.aiv_ledger_v1 SET checksum=1279105178 WHERE request_id='old-1'",
        &[],
    )
    .unwrap();
    let done = import();
    assert!(done.status.success(), "{done:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&done.stdout).unwrap()["rows"],
        2
    );
    assert!(!import().status.success());
    let r = db
        .query_one(
            "SELECT (SELECT shape FROM public.aiv_contract_v1 WHERE namespace='history'),
        (SELECT array_agg(namespace) FROM public.aiv_ledger_v1),
        (SELECT bool_and(position('keep-private'::bytea IN frame)=0) FROM aiv_tx_history.ledger)",
            &[],
        )
        .unwrap();
    assert_eq!(r.get::<_, String>(0), "aiv-retired");
    assert_eq!(r.get::<_, Vec<String>>(1), ["other"]);
    assert!(r.get::<_, bool>(2));
    let out = kit("audit").args(["--deep", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["history_rows"],
        2
    );
    assert!(kit("build").output().unwrap().status.success());
    let mut child = Command::new("escript")
        .arg(dir.path().join("build/main.escript"))
        .args(["--postgres", "history"])
        .env_remove("AIV_TEST_DATABASE_URL")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .env("AIV_DATABASE_URL", &app_url)
        .env("AIV_SECRET", KEY)
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{FIRST}\n{{\"key\":\"keep-private\"}}"
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let rows = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            json!({"commit":true,"id":"old-0","key":"keep-private","version":1}),
            json!({"key":"keep-private","version":2,"value":{"amount":2}})
        ]
    );
}
