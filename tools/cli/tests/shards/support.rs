//! Shared two-server fixture for correctness and opt-in load measurements.
//! No fallback to a developer's deployment or regular test database.
#![allow(dead_code)]
#[path = "../projects/mod.rs"]
mod projects;

use postgres::{Client, NoTls};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::OpenOptionsExt,
    process::{Child, Command, Stdio},
    time::Duration,
};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
pub const PROJECTS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
pub const SHARDS: [&str; 2] = ["east", "west"];

pub fn placement(ns: &str, key: &str) -> &'static str {
    SHARDS
        .into_iter()
        .max_by_key(|id| {
            let hash = Sha256::digest(format!("aiv/shards/v1\0{ns}\0{key}\0{id}"));
            (hash, *id)
        })
        .unwrap()
}

pub fn secret() -> String {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(secret: &str) -> String {
    Sha256::digest(secret)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn checked(command: &mut Command) -> Value {
    let result = command.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

pub struct Primary {
    pub id: &'static str,
    pub service: String,
    admin: String,
    ns: String,
    pub login: String,
}
impl Primary {
    fn new(id: &'static str, ns: &str, login: &str) -> Self {
        let admin = std::env::var(format!("AIV_TEST_SHARD_{}", id.to_ascii_uppercase()))
            .expect("Two disposable PostgreSQL servers required");
        let (_, endpoint) = admin.split_once('@').unwrap();
        assert!(
            !endpoint.contains(['@', ',', '?', '#'])
                && matches!(endpoint.split(':').next(), Some("localhost" | "127.0.0.1"))
        );
        let password = secret();
        let mut db = Client::connect(&admin, NoTls).unwrap();
        db.batch_execute(&format!(
            "CREATE ROLE {login} LOGIN NOINHERIT PASSWORD '{password}'"
        ))
        .unwrap();
        Self {
            id,
            service: format!("postgresql://{login}:{password}@{endpoint}"),
            admin,
            ns: ns.into(),
            login: login.into(),
        }
    }

    pub fn db(&self) -> Client {
        Client::connect(&self.admin, NoTls).unwrap()
    }

    pub fn count(&self) -> i64 {
        self.db()
            .query_one(
                &format!("SELECT count(*) FROM aiv_tx_{}.ledger", self.ns),
                &[],
            )
            .unwrap()
            .get(0)
    }
}
impl Drop for Primary {
    fn drop(&mut self) {
        let result = Client::connect(&self.admin, NoTls).and_then(|mut db| {
            db.batch_execute(&format!(
                "DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {};",
                self.ns, self.login
            ))
        });
        if !std::thread::panicking() {
            result.unwrap()
        }
    }
}

pub struct Cluster {
    pub root: TempDir,
    pub ns: String,
    pub primaries: Vec<Primary>,
    pub member: String,
    pub key: projects::RootKey,
    owner: String,
    editor: String,
}

impl Cluster {
    pub fn single() -> Self {
        Self::create(false, 4, false, false)
    }
    pub fn start() -> Self {
        Self::create(true, 4, false, false)
    }
    pub fn concentrated() -> Self {
        Self::create(true, PROJECTS.len(), false, false)
    }
    pub fn movable() -> Self {
        Self::create(true, PROJECTS.len(), true, false)
    }

    /// Everybody may read the title of a project, also without a token.
    pub fn open(on_east: usize, rebalance: bool) -> Self {
        Self::create(true, on_east, rebalance, true)
    }

    fn create(sharded: bool, on_east: usize, rebalance: bool, open: bool) -> Self {
        // Keep the project keys fixed while controlling the distribution.
        let ns = loop {
            let name = format!("sh_{}", &secret()[..12]);
            if PROJECTS
                .iter()
                .filter(|key| placement(&name, key) == "east")
                .count()
                == on_east
            {
                break name;
            }
        };
        let login = format!("reader_{ns}");
        let root = tempfile::tempdir().unwrap();
        projects::place("documents", root.path());
        let mut config = fs::read_to_string(root.path().join("aiv.toml"))
            .unwrap()
            .replace("aiv_documents", &login);
        if sharded {
            config = config.replace("[postgres]", "[postgres]\nshards = ['east', 'west']");
        }
        if rebalance {
            config = config.replace("[postgres]", "[postgres]\nrebalance = true");
        }
        fs::write(root.path().join("aiv.toml"), config).unwrap();
        if open {
            projects::command(root.path(), "aivk form access/project title=public");
        }
        let report = checked(
            Command::new(KIT)
                .arg("inspect")
                .arg(root.path())
                .arg("--json"),
        );
        let (owner, editor, member) = (secret(), secret(), secret());
        let mut records = json!({});
        for key in PROJECTS {
            let members = if ["a", "c", "e", "g"].contains(&key) {
                vec!["reader"]
            } else {
                vec![]
            };
            records[key] = json!({"owner":"author","members":members,"editors":["writer"],
                                  "revision":0,"approvals":[]});
        }
        let identity = json!({"namespace":ns,"policy":report["access"]["policy"],
            "tokens":{(digest(&owner)):"author",(digest(&editor)):"writer",(digest(&member)):"reader"},
            "records":records});
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(root.path().join("directory"))
            .unwrap();
        serde_json::to_writer(file, &identity).unwrap();
        let primaries = SHARDS
            .into_iter()
            .take(if sharded { 2 } else { 1 })
            .map(|id| Primary::new(id, &ns, &login))
            .collect();
        let fixture = Self {
            root,
            key: projects::RootKey::new(&ns),
            ns,
            primaries,
            owner,
            editor,
            member,
        };
        for db in &fixture.primaries {
            checked(&mut fixture.node("deploy", db));
            checked(fixture.node("grants", db).args(["--expect", "0"]));
        }
        fixture
    }

    fn base(&self, action: &str) -> Command {
        let mut cmd = Command::new(KIT);
        cmd.env_clear();
        for name in ["PATH", "HOME", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                cmd.env(name, value);
            }
        }
        cmd.arg(action)
            .arg(self.root.path())
            .args(["--postgres", &self.ns])
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env("AIV_PRIVATE_TERMS", "none")
            .env("AIV_KEY_FILE", &self.key)
            .env("AIV_IDENTITY_FILE", self.root.path().join("directory"));
        cmd
    }

    pub fn node(&self, action: &str, db: &Primary) -> Command {
        let mut cmd = self.base(action);
        if self.primaries.len() > 1 {
            cmd.env("AIV_SHARD", db.id);
        }
        if action == "audit" {
            cmd.env("AIV_DATABASE_URL", &db.service);
        } else {
            cmd.env("AIV_ADMIN_DATABASE_URL", &db.admin);
        }
        cmd
    }

    pub fn command(&self, action: &str) -> Command {
        let mut cmd = self.base(action);
        for db in &self.primaries {
            let var = if self.primaries.len() == 1 {
                "AIV_DATABASE_URL".into()
            } else {
                format!("AIV_DATABASE_URL_{}", db.id.to_ascii_uppercase())
            };
            cmd.env(var, &db.service);
        }
        cmd
    }

    pub fn start_web(&self) -> Web {
        let child = self
            .command("serve")
            .args(["--port", "0"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut web = Web {
            child,
            address: String::new(),
            owner: self.owner.clone(),
            editor: self.editor.clone(),
        };
        let mut line = String::new();
        BufReader::new(web.child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        web.address = line
            .strip_prefix("http://")
            .and_then(|s| s.strip_suffix("/\n"))
            .expect("Service did not report a loopback address")
            .to_owned();
        assert!(web.address.starts_with("127.0.0.1:"));
        web
    }
}

pub struct Web {
    child: Child,
    pub address: String,
    pub owner: String,
    pub editor: String,
}
impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Web {
    pub fn call(&self, method: &str, path: &str, input: Value) -> (u16, Value) {
        let token = if method == "PUT" {
            &self.owner
        } else {
            &self.editor
        };
        self.as_user(token, method, path, input)
    }

    pub fn as_user(&self, token: &str, method: &str, path: &str, input: Value) -> (u16, Value) {
        self.ask(Some(token), method, path, input)
    }

    /// Without a token this is somebody who has not signed in.
    pub fn ask(&self, token: Option<&str>, method: &str, path: &str, input: Value) -> (u16, Value) {
        let mut socket = TcpStream::connect(&self.address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let body = if input.is_null() {
            String::new()
        } else {
            input.to_string()
        };
        let who = token.map_or(String::new(), |token| format!("Authorization: Bearer {token}\r\n"));
        write!(socket, "{method} {path} HTTP/1.1\r\nHost: {}\r\n{who}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", self.address, body.len()).unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        assert!(token.is_none_or(|token| !response.contains(token)));
        let (head, text) = response.split_once("\r\n\r\n").unwrap();
        let status = head
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (status, serde_json::from_str(text).unwrap())
    }

    pub fn seed(&self) {
        for key in PROJECTS {
            let path = format!("/projects/{key}");
            assert_eq!(
                self.call(
                    "PUT",
                    &path,
                    json!({"id":"init","version":0,"value":{"title":key}})
                )
                .0,
                200
            );
            assert_eq!(
                self.call("POST", &format!("{path}/flows/main/changes"), flow())
                    .0,
                200
            );
        }
    }
}

/// Each project has one title for whoever has a role in it and for everybody else, and the host
/// asks the database that has the project.
pub fn everybody_reads(cluster: &Cluster, web: &Web) {
    for key in PROJECTS {
        let path = format!("/projects/{key}");
        let title = json!({"key":key,"version":1,"value":{"title":key}});
        // The member has a role in every other project.
        for who in [Some(&web.editor), Some(&cluster.member), None] {
            let answer = web.ask(who.map(String::as_str), "GET", &path, Value::Null);
            assert_eq!(answer, (200, title.clone()), "{path}");
        }
        assert_eq!(web.as_user(&secret(), "GET", &path, Value::Null).0, 403);
        // The documents of a project are for the people of it.
        let flow = format!("{path}/flows/main");
        assert_eq!(web.ask(None, "GET", &flow, Value::Null).0, 403);
    }
    assert_eq!(web.ask(None, "GET", "/projects/nowhere", Value::Null).0, 403);
}

pub fn flow() -> Value {
    json!({"id":"create","version":0,"changes":[
        {"collection":"flows","put":{"id":"main","name":"Crossing"}},
        {"collection":"nodes","put":{"id":"a","flow":"main","speaker":null,"text":"Welcome"}}
    ]})
}
