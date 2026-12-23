#![cfg(feature = "server")]
//! PostgreSQL 19 regression for the original guarded contract. Only the SQL
//! binding changes. The old history format, seal and receipts must survive.
#![cfg(unix)]
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    process::{Command, Stdio},
};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
// Observed in the deployed contract for examples/review at ab0907b on PG 19.0.
const OLD_SHAPE: &str = "7b9506c747905aa548e02e14b9b94a31c8b8fd489568e061fdcf15e129cb4129";

fn secret() -> String {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Sandbox {
    db: Client,
    schema: String,
    role: String,
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let result = self.db.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS {} CASCADE; DROP ROLE {}",
            self.schema, self.role
        ));
        if !std::thread::panicking() {
            result.unwrap();
        }
    }
}

impl Sandbox {
    fn snapshot(&mut self) -> (String, String, String) {
        let row = self
            .db
            .query_one(
                &format!(
                    "SELECT shape, json_build_array(cipher,key_id,proof)::text,
               (SELECT row_to_json(l)::text FROM {}.ledger l)
             FROM {}.contract WHERE singleton",
                    self.schema, self.schema
                ),
                &[],
            )
            .unwrap();
        (row.get(0), row.get(1), row.get(2))
    }

    fn restore_old_contract(&mut self) {
        // Recreate the five-column header verbatim. Dropping the new columns
        // would leave catalog tombstones and would not represent a dev.15 DB.
        // Reuse a real key confirmation and the unchanged sealed history.
        let s = &self.schema;
        let role = &self.role;
        let mut tx = self.db.transaction().unwrap();
        tx.batch_execute(&format!(r#"
            CREATE TEMP TABLE old_binding ON COMMIT DROP AS
                SELECT singleton, cipher, key_id, proof FROM {s}.contract;
            DROP TABLE {s}.contract;
            CREATE TABLE {s}.contract (
                singleton boolean NOT NULL CHECK (singleton),
                shape text COLLATE "C" NOT NULL CHECK (shape = 'raw' OR shape ~ '^[0-9a-f]{{64}}$'),
                cipher text COLLATE "C" NOT NULL CHECK (cipher = 'aes-256-gcm' OR cipher = 'chacha20-poly1305'),
                key_id text COLLATE "C" NOT NULL CHECK (key_id ~ '^[A-Za-z0-9][A-Za-z0-9._-]{{0,62}}$'),
                proof text COLLATE "C" NOT NULL CHECK (proof ~ '^[0-9a-f]{{64}}$'),
                CONSTRAINT contract_pkey PRIMARY KEY (singleton)
            );
            REVOKE ALL ON TABLE {s}.contract FROM PUBLIC;
            ALTER TABLE {s}.contract ENABLE ROW LEVEL SECURITY;
            ALTER TABLE {s}.contract FORCE ROW LEVEL SECURITY;
            CREATE POLICY deployment ON {s}.contract FOR ALL TO CURRENT_USER
                USING (CURRENT_USER = SESSION_USER) WITH CHECK (CURRENT_USER = SESSION_USER);
            CREATE POLICY service_read ON {s}.contract FOR SELECT TO "{role}"
                USING ((CURRENT_USER = SESSION_USER) AND (CURRENT_USER = '{role}'::name));
            GRANT SELECT ON TABLE {s}.contract TO "{role}";
            INSERT INTO {s}.contract SELECT singleton, '{OLD_SHAPE}', cipher, key_id, proof FROM old_binding;
        "#)).unwrap();
        tx.commit().unwrap();
    }
}

#[track_caller]
fn check(cmd: &mut Command, ok: bool) -> Value {
    let out = cmd.output().unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if ok {
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        assert!(out.stdout.is_empty());
        Value::Null
    }
}

#[test]
fn old_guarded_ledger_requires_explicit_upgrade_and_fresh_activation() {
    let admin = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
    let (_, endpoint) = admin.split_once('@').unwrap();
    assert!(
        !endpoint.contains(['@', ',', '?', '#'])
            && matches!(endpoint.split(':').next(), Some("127.0.0.1" | "localhost"))
    );
    let mut db = Client::connect(&admin, NoTls).unwrap();
    let version: String = db.query_one("SHOW server_version_num", &[]).unwrap().get(0);
    assert_eq!(version.parse::<u32>().unwrap() / 10000, 19);
    let ns = format!("upgrade_{}", &secret()[..12]);
    let role = format!("reader_{ns}");
    let password = secret();
    db.batch_execute(&format!(
        "CREATE ROLE {role} LOGIN NOINHERIT PASSWORD '{password}'"
    ))
    .unwrap();
    let service = format!("postgresql://{role}:{password}@{endpoint}");
    let mut fixture = Sandbox {
        db,
        schema: format!("aiv_tx_{ns}"),
        role,
    };
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("src")).unwrap();
    for file in ["src/domain.aivl", "src/review.aivl"] {
        fs::copy(
            format!("../../examples/review/{file}"),
            root.path().join(file),
        )
        .unwrap();
    }
    fs::write(
        root.path().join("aiv.toml"),
        include_str!("../../../examples/review/aiv.toml").replace("aiv_review", &fixture.role),
    )
    .unwrap();
    let inspect = check(
        aivlang::beam_command(KIT, &[])
            .arg("inspect")
            .arg(root.path())
            .arg("--json"),
        true,
    );
    assert_eq!(inspect["transaction"]["namespace_shape"], OLD_SHAPE);
    let key = secret();
    let token = secret();
    let digest: String = Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let directory = root.path().join("actors.json");
    let writer = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&directory)
        .unwrap();
    serde_json::to_writer(writer,&json!({
        "namespace":ns,"policy":inspect["access"]["policy"],"tokens":{(digest):"alice"},
        "records":{"doc":{"owner":"alice","members":[],"editors":[],"revision":0,"approvals":[]}}
    })).unwrap();
    let kit = |action: &str| {
        let mut command = aivlang::beam_command(KIT, &[]);
        command
            .arg(action)
            .arg(root.path())
            .args(["--postgres", &ns])
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env("AIV_PRIVATE_TERMS", "none")
            .env("AIV_EDITORIAL_KEY", &key);
        if matches!(action, "deploy" | "grants") {
            command.env("AIV_ADMIN_DATABASE_URL", &admin);
        } else {
            command.env("AIV_DATABASE_URL", &service);
        }
        if matches!(action, "grants" | "run") {
            command.env("AIV_IDENTITY_FILE", &directory);
        }
        command
    };
    let request = |body: Value| {
        let mut child = kit("run")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{token} {body}").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let activate = || check(kit("grants").args(["--expect", "0"]), true);
    let audit = || check(kit("audit").args(["--deep", "--json"]), true);
    check(&mut kit("deploy"), true);
    assert_eq!(activate()["epoch"], 1);
    let doc = json!({"status":"Draft","title":"Review","content":"Synthetic draft"});
    let draft = json!({"id":"first","key":"doc","version":0,"value":doc});
    let receipt = request(draft.clone());
    assert_eq!(
        receipt,
        json!({"commit":true,"id":"first","key":"doc","version":1})
    );
    let before = fixture.snapshot();
    assert_ne!(before.0, OLD_SHAPE);
    fixture.restore_old_contract();
    assert_eq!(fixture.snapshot().0, OLD_SHAPE);
    check(&mut kit("deploy"), false);
    check(
        kit("deploy")
            .arg("--upgrade-access")
            .env("AIV_EDITORIAL_KEY", secret()),
        false,
    );
    assert_eq!(fixture.snapshot().0, OLD_SHAPE);
    check(kit("deploy").arg("--upgrade-access"), true);
    assert!(
        fixture.snapshot() == before,
        "SQL shape, key confirmation or sealed history changed"
    );
    let disabled = audit();
    assert_eq!(disabled["grants"], json!({"epoch":0,"enabled":false}));
    assert_eq!(disabled["history_rows"], 1);
    assert_eq!(request(json!({"key":"doc"})), json!({"error":"denied"}));
    assert_eq!(request(draft.clone()), json!({"error":"denied"}));
    assert_eq!(activate()["epoch"], 1);
    check(kit("deploy").arg("--upgrade-access"), false);
    assert_eq!(request(draft), receipt);
    assert_eq!(
        request(json!({"key":"doc"})),
        json!({"key":"doc","version":1,"value":doc})
    );
    assert!(fixture.snapshot() == before, "Replay changed history");
}
