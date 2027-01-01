#![cfg(all(unix, feature = "server"))]
//! Exercise the embedded OTP driver without installing any adapter or changing
//! the user's trust store. The database starts without TLS, then reloads its
//! test-only certificate. No external database URL is used.
mod projects;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    thread,
    time::{Duration, Instant},
};

/// The value that an operator gives to a setting of PostgreSQL.
const GROUPS: &str = "X25519MLKEM768:X25519:prime256v1";
/// What a service says about every other fault of its database.
const UNAVAILABLE: &str = "Aiv ledger unavailable. Check ownership, integrity and storage.\n";

fn secret() -> String {
    let mut bytes = [0; 24];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn docker(args: &[&str]) -> String {
    let out = Command::new("docker").args(args).output().unwrap();
    assert!(out.status.success(), "docker {} failed", args[0]);
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

struct Cluster(String);

impl Cluster {
    fn start() -> Self {
        let host = std::env::var("DOCKER_HOST").unwrap_or_default();
        assert!(host.is_empty() || host.starts_with("unix://"));
        let endpoint = "{{.Endpoints.docker.Host}}";
        assert!(docker(&["context", "inspect", "--format", endpoint]).starts_with("unix://"));
        let init = Command::new("docker")
            .env("POSTGRES_PASSWORD", secret())
            .args([
                "run",
                "--rm",
                "-d",
                "--log-driver",
                "none",
                "-e",
                "POSTGRES_PASSWORD",
            ])
            .args(["-p", "127.0.0.1::5432", "postgres:19-alpine"])
            .output()
            .unwrap();
        assert!(
            init.status.success(),
            "Disposable PostgreSQL startup failed"
        );
        let cluster = Self(String::from_utf8(init.stdout).unwrap().trim().to_owned());
        let deadline = Instant::now() + Duration::from_secs(30);
        while !Command::new("docker")
            .args(["exec", &cluster.0, "pg_isready", "-q"])
            .args(["-h", "127.0.0.1", "-U", "postgres"])
            .output()
            .unwrap()
            .status
            .success()
        {
            assert!(Instant::now() < deadline, "Database startup timed out");
            thread::sleep(Duration::from_millis(250));
        }
        cluster
    }

    fn provision(&self, script: &[u8], password: &str) {
        let mut sql = Command::new("docker")
            .env("ROLE_SECRET", password)
            .args(["exec", "-i", "-e", "ROLE_SECRET", &self.0])
            .args(["psql", "-Xq", "-v", "ON_ERROR_STOP=1", "-U", "postgres"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        sql.stdin.take().unwrap().write_all(script).unwrap();
        assert!(sql.wait().unwrap().success(), "Test database setup failed");
    }
}

impl Cluster {
    /// Give the server the certificate for localhost in this folder.
    fn secure(&self, dir: &Path) {
        for name in ["server.pem", "server.key"] {
            let file = dir.join(name);
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
            let there = format!("/tmp/{name}");
            docker(&["cp", file.to_str().unwrap(), &format!("{}:{there}", self.0)]);
            docker(&["exec", &self.0, "chown", "postgres:postgres", &there]);
        }
        self.set("ssl_cert_file", "/tmp/server.pem");
        self.set("ssl_key_file", "/tmp/server.key");
        self.set("ssl", "on");
    }

    fn port(&self) -> String {
        let address = docker(&["port", &self.0, "5432/tcp"]);
        address.rsplit(':').next().unwrap().to_owned()
    }

    /// The login that deploys and the one of the service.
    fn logins(&self, service: &str, owner: &str, password: &str) {
        for (role, secret) in [("installer", owner), (service, password)] {
            let sql = format!(
                "\\getenv pw ROLE_SECRET\nCREATE ROLE {role} LOGIN NOINHERIT PASSWORD :'pw';"
            );
            self.provision(sql.as_bytes(), secret);
        }
        self.provision(b"GRANT CREATE ON DATABASE postgres TO installer;", "");
    }

    /// Change a setting, and wait until a new connection has it.
    fn set(&self, name: &str, value: &str) {
        let sql = |text: &str| docker(&["exec", &self.0, "psql", "-XAtqU", "postgres", "-c", text]);
        sql(&format!("ALTER SYSTEM SET {name} = '{value}'"));
        sql("SELECT pg_reload_conf()");
        let deadline = Instant::now() + Duration::from_secs(10);
        while sql(&format!("SHOW {name}")) != value {
            assert!(Instant::now() < deadline, "{name} did not change");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A certificate for localhost of an invented authority, and another authority that signed nothing.
fn certificates(dir: &Path) {
    let script = r#"
        authority() { openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj "/CN=Invented $1" -keyout "$1.key" -out "$1.pem"; }
        authority ca
        authority another
        openssl req -new -newkey rsa:2048 -nodes -subj /CN=localhost -keyout server.key -out server.csr
        echo subjectAltName=DNS:localhost > names
        openssl x509 -req -in server.csr -CA ca.pem -CAkey ca.key -set_serial 1 -days 1 -extfile names -out server.pem
    "#;
    let made = Command::new("sh")
        .args(["-ec", script])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

/// How often a server behind a relay chose X25519.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

/// Stand on the way to a server. With `change`, the hybrid group in the hello of a client becomes
/// one that nobody knows.
fn relay(server: &str, change: bool) -> String {
    fn pump(mut from: TcpStream, mut to: TcpStream, change: bool) {
        let mut bytes = vec![0; 65536];
        while let Ok(size @ 1..) = from.read(&mut bytes) {
            let data = &mut bytes[..size];
            let hello = data[0] == 0x16;
            for at in 1..size {
                if hello && change && data[at - 1..=at] == [0x11, 0xec] {
                    data[at - 1..=at].fill(0x5a);
                }
            }
            // The field of a server with its key, or with the wish for another key of the client.
            let own = [[0, 0x33, 0, 0x24, 0, 0x1d], [0, 0x33, 0, 2, 0, 0x1d]];
            if hello && data.windows(6).any(|six| own.iter().any(|own| own == six)) {
                CHOSEN.fetch_add(1, Relaxed);
            }
            if to.write_all(data).is_err() {
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let server = format!("127.0.0.1:{server}");
    thread::spawn(move || {
        for client in listener.incoming() {
            let (client, server) = (client.unwrap(), TcpStream::connect(&server).unwrap());
            let ends = (client.try_clone().unwrap(), server.try_clone().unwrap());
            thread::spawn(move || pump(ends.0, ends.1, change));
            thread::spawn(move || pump(server, client, false));
        }
    });
    port
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", &self.0])
            .output();
    }
}

#[test]
#[ignore = "requires Docker and disposable PostgreSQL 19"]
fn scram_parameters_transactions_and_verified_tls() {
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    // Include the production pool and options without the ledger and vote host.
    let server = include_str!("../../../packages/server/postgres.hrl");
    let start = server.find("\npg_driver(Options) ->").unwrap();
    let end = server.find("\npg_binding(").unwrap();
    let host = [
        &server[start..end],
        include_str!("../../../packages/postgres/connect.hrl"),
        include_str!("../../../packages/postgres/query.hrl"),
    ]
    .join("\n");
    let script = include_str!("fixtures/embedded_postgres.escript").replace("%% HOST", &host);
    fs::write(dir.path().join("probe"), script).unwrap();
    let db = Cluster::start();
    let id = db.0.as_str();
    let endpoint = docker(&["port", id, "5432/tcp"]);
    let port: u16 = endpoint
        .strip_prefix("127.0.0.1:")
        .unwrap()
        .parse()
        .unwrap();
    let password = secret();
    let operator = secret();
    // Separate setup and service logins. No credentials in command arguments.
    db.provision(
        br"\getenv pw ROLE_SECRET
        CREATE ROLE installer LOGIN NOINHERIT PASSWORD :'pw';
        GRANT CREATE ON DATABASE postgres TO installer;
        CREATE FUNCTION public.redeploy(change text) RETURNS void
            LANGUAGE plpgsql SECURITY DEFINER AS 'BEGIN EXECUTE change; END';
        REVOKE ALL ON FUNCTION public.redeploy(text) FROM PUBLIC;
        GRANT EXECUTE ON FUNCTION public.redeploy(text) TO installer;",
        &operator,
    );
    db.provision(
        br"\getenv pw ROLE_SECRET
        CREATE ROLE writer LOGIN NOINHERIT PASSWORD :'pw';
        CREATE TABLE public.receipts (id bigint PRIMARY KEY);
        GRANT SELECT, INSERT ON public.receipts TO writer;",
        &password,
    );
    let endpoint = format!("localhost:{port}/postgres");
    let probe = |phase| {
        let out = Command::new("escript")
            .current_dir(dir.path())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env("ERL_CRASH_DUMP_SECONDS", "0")
            .env(
                "DDL_DATABASE",
                format!("postgresql://installer:{operator}@{endpoint}"),
            )
            .env(
                "DATABASE",
                format!("postgresql://writer:{password}@{endpoint}"),
            )
            .args(["probe", phase])
            .output()
            .unwrap();
        for value in [&password, &operator] {
            for bytes in [&out.stdout, &out.stderr] {
                assert!(
                    !String::from_utf8_lossy(bytes).contains(value),
                    "credential disclosed"
                );
            }
        }
        assert!(
            out.status.success(),
            "{phase} failed {}",
            String::from_utf8_lossy(&out.stdout)
        );
    };
    probe("plain");
    db.secure(dir.path());
    db.set("ssl_groups", GROUPS);
    probe("tls");
}

/// Whoever records the traffic with the database today should not read it with a quantum computer
/// later. Both clients agree to the hybrid key exchange wherever the server has it. PostgreSQL does
/// not have it by itself. Then everything works, a command says once what that means, and only an
/// operator who insists is refused.
#[test]
#[ignore = "requires Docker and disposable PostgreSQL 19"]
fn both_clients_prefer_the_hybrid_key_exchange() {
    let dir = projects::example("booking");
    let root = dir.path();
    let db = Cluster::start();
    certificates(root);
    db.secure(root);
    let [owner, password] = [secret(), secret()];
    let key = projects::RootKey::new("shop");
    db.logins("aiv_booking", &owner, &password);
    let port = db.port();
    let file = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let [ours, another] = [file("ca.pem"), file("another.pem")];
    let kit = |port: &str, args: &[&str], trust: &[(&str, &str)]| {
        let mut kit = Command::new(projects::KIT);
        kit.arg(args[0])
            .arg(root)
            .args(["--postgres", "shop"])
            .args(&args[1..]);
        kit.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("ERL_FLAGS", "+S 1:1 +A 1");
        kit.env("AIV_KEY_FILE", &key)
            .env("AIV_DISPATCH_KEY", "7".repeat(64))
            .env("AIV_PRIVATE_TERMS", "none");
        for (name, login) in [
            ("AIV_ADMIN_DATABASE_URL", format!("installer:{owner}")),
            ("AIV_DATABASE_URL", format!("aiv_booking:{password}")),
            ("AIV_DISPATCH_DATABASE_URL", format!("sender:{password}")),
        ] {
            kit.env(
                name,
                format!("postgresql://{login}@localhost:{port}/postgres"),
            );
        }
        kit.envs(trust.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        kit
    };
    let run = |port: &str, args: &[&str], trust: &[(&str, &str)]| {
        let mut child = kit(port, args, trust).spawn().unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut said)
            .unwrap();
        // A service that has started says its address and goes on.
        if said.starts_with("http://") {
            child.kill().unwrap();
        }
        let out = child.wait_with_output().unwrap();
        said.push_str(&String::from_utf8_lossy(&out.stderr));
        assert!(
            [&*owner, &*password, &*key]
                .iter()
                .all(|secret| !said.contains(*secret)),
            "credential disclosed"
        );
        (out.status.code(), said)
    };
    let tls = [("AIV_PG_CA_FILE", ours.as_str())];
    let hybrid = [tls[0], ("AIV_PG_KEY_EXCHANGE", "hybrid")];
    let repaired = |(code, said): (Option<i32>, String), expected: i32| {
        assert_eq!(code, Some(expected), "{said}");
        for repair in ["ssl_groups = 'X25519MLKEM768:", "remove the variable"] {
            assert!(said.contains(repair), "{said}");
        }
    };
    let works = |trust: &[(&str, &str)], exchange: &str| {
        let told = "has a classical key exchange";
        let (code, said) = run(&port, &["audit"], trust);
        let times = usize::from(exchange == "classical");
        assert_eq!(
            (code, said.matches(told).count()),
            (Some(0), times),
            "{said}"
        );
        let (code, said) = run(&port, &["audit", "--json"], trust);
        assert_eq!((code, said.lines().count()), (Some(0), 1), "{said}");
        assert!(
            said.contains(&format!("\"key_exchange\":\"{exchange}\"")),
            "{said}"
        );
        let (_, said) = run(&port, &["serve"], trust);
        assert!(said.starts_with("http://127.0.0.1:"), "{said}");
    };
    let refused = |trust: &[(&str, &str)]| {
        for args in [
            &["deploy"][..],
            &["audit"],
            &["dispatch", "--on", "stage=Paid", "--status"],
        ] {
            let (code, said) = run(&port, args, trust);
            assert!(said.contains("P440"), "{args:?} {said}");
            repaired((code, said), 1);
        }
        // The program itself says it, also where no Kit is.
        repaired(run(&port, &["serve"], trust), 78);
    };

    // As PostgreSQL comes.
    refused(&hybrid);
    let (code, said) = run(&port, &["deploy"], &tls);
    assert!(
        code == Some(0) && said.contains("ssl_groups = 'X25519MLKEM768:"),
        "{said}"
    );
    works(&tls, "classical");
    for value in ["", "Hybrid", "classical"] {
        for args in ["audit", "serve"] {
            let (code, said) = run(&port, &[args], &[tls[0], ("AIV_PG_KEY_EXCHANGE", value)]);
            assert!(
                code != Some(0) && said.contains("AIV_PG_KEY_EXCHANGE"),
                "{value:?} {args} {said}"
            );
        }
    }
    db.set("ssl_groups", GROUPS);
    works(&tls, "X25519MLKEM768");
    works(&hybrid, "X25519MLKEM768");
    // Whoever takes the hybrid group out of a hello gets the server to choose another one. The
    // client notices it, and no connection comes of it.
    let (code, said) = run(&relay(&port, false), &["audit", "--json"], &tls);
    assert!(code == Some(0) && said.contains("X25519MLKEM768"), "{said}");
    let changed = relay(&port, true);
    assert_eq!(CHOSEN.swap(0, Relaxed), 0);
    let (code, said) = run(&changed, &["audit"], &tls);
    assert!(code == Some(1) && said.contains("P402"), "{said}");
    assert_ne!(CHOSEN.swap(0, Relaxed), 0);
    let ended = (Some(74), UNAVAILABLE.to_owned());
    assert_eq!(run(&changed, &["serve"], &tls), ended);
    assert_ne!(CHOSEN.load(Relaxed), 0);
    // A service that runs goes on when its server changes its mind, and tells nobody why.
    let mut service = kit(&port, &["serve"], &hybrid).spawn().unwrap();
    let mut address = String::new();
    BufReader::new(service.stdout.as_mut().unwrap())
        .read_line(&mut address)
        .unwrap();
    let ask = || {
        let host = address
            .trim()
            .trim_start_matches("http://")
            .trim_end_matches('/');
        let mut client = TcpStream::connect(host).unwrap();
        let body = r#"{"key":"a"}"#;
        write!(client, "POST / HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        answer.split_once("\r\n\r\n").unwrap().1.to_owned()
    };
    let known = r#"{"key":"a","value":{},"version":0}"#;
    assert_eq!(ask(), known);
    db.set("ssl_groups", "X25519:prime256v1");
    db.provision(
        b"SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = 'aiv_booking';",
        "",
    );
    assert_eq!(ask(), r#"{"error":"unavailable"}"#);
    db.set("ssl_groups", GROUPS);
    assert_eq!(ask(), known);
    service.kill().unwrap();
    let said = service.wait_with_output().unwrap().stderr;
    assert!(said.is_empty(), "{}", String::from_utf8_lossy(&said));
    // Another fault keeps its own answer.
    for (port, ca) in [(port.as_str(), &another), ("1", &ours)] {
        let trust = [("AIV_PG_CA_FILE", ca.as_str()), hybrid[1]];
        let (code, said) = run(port, &["audit"], &trust);
        assert!(
            code == Some(1) && said.contains("P402") && !said.contains("ssl_groups"),
            "{said}"
        );
        let (code, said) = run(port, &["serve"], &trust);
        assert_eq!((code, said.as_str()), (Some(74), UNAVAILABLE));
    }
    works(&[], "none");
    // The hybrid group needs TLS 1.3.
    db.set("ssl_max_protocol_version", "TLSv1.2");
    refused(&hybrid);
    works(&tls, "classical");
}

/// Each server has a first connection of its own. So the second one can refuse although the first
/// has agreed, and then the program names it.
#[test]
#[ignore = "requires Docker and disposable PostgreSQL 19"]
fn a_service_with_several_databases_names_the_one_that_refuses() {
    let dir = projects::example("documents");
    let root = dir.path();
    let shards = "[postgres]\nshards = ['east', 'west']\nrebalance = true";
    projects::edit(root, "aiv.toml", "[postgres]", shards);
    certificates(root);
    let [east, west] = [Cluster::start(), Cluster::start()];
    let password = secret();
    for db in [&east, &west] {
        db.secure(root);
        db.logins("aiv_documents", &password, &password);
    }
    east.set("ssl_groups", GROUPS);
    let address = |db: &Cluster, role: &str| {
        let login = format!("{role}:{password}");
        format!("postgresql://{login}@localhost:{}/postgres", db.port())
    };
    // Nobody has a record yet. The file only has to fit the forms of the project.
    let shown = Command::new(projects::KIT)
        .arg("inspect")
        .arg(root)
        .arg("--json")
        .output()
        .unwrap();
    let shown: serde_json::Value = serde_json::from_slice(&shown.stdout).unwrap();
    let people = root.canonicalize().unwrap().join("people.json");
    let policy = &shown["access"]["policy"];
    let nobody =
        format!(r#"{{"namespace":"shop","policy":{policy},"tokens":{{}},"records":{{}}}}"#);
    fs::write(&people, nobody).unwrap();
    fs::set_permissions(&people, fs::Permissions::from_mode(0o600)).unwrap();
    let key = projects::RootKey::new("shop");
    let kit = |action: &str| {
        let out = Command::new(projects::KIT)
            .arg(action)
            .arg(root)
            .args(["--postgres", "shop"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env("AIV_PRIVATE_TERMS", "none")
            .env("AIV_KEY_FILE", &key)
            .env("AIV_PG_CA_FILE", root.join("ca.pem"))
            .env("AIV_PG_KEY_EXCHANGE", "hybrid")
            .env("AIV_IDENTITY_FILE", &people)
            .env("AIV_SHARD", "east")
            .env("AIV_ADMIN_DATABASE_URL", address(&east, "installer"))
            .env("AIV_DATABASE_URL_EAST", address(&east, "aiv_documents"))
            .env("AIV_DATABASE_URL_WEST", address(&west, "aiv_documents"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    };
    let (code, said) = kit("deploy");
    // The comparison does not look into a service with several databases.
    let mut others = said
        .lines()
        .filter(|line| !line.starts_with("Nobody has looked at all of what this program tells"));
    assert_eq!((code, others.next()), (Some(0), None), "{said}");
    let (code, said) = kit("serve");
    let refused = "AIV_DATABASE_URL_WEST: PostgreSQL did not agree to the key exchange";
    assert!(
        code == Some(78) && said.starts_with(refused),
        "{code:?} {said}"
    );
    let (code, said) = kit("rebalance");
    let refused = format!("P440 · {refused}");
    assert!(
        code == Some(1) && said.starts_with(&refused),
        "{code:?} {said}"
    );
}
