#![cfg(all(unix, feature = "server"))]
//! Exercise the embedded OTP driver without installing any adapter or changing
//! the user's trust store. The database starts without TLS, then reloads its
//! test-only certificate. No external database URL is used.
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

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
    for name in ["server.pem", "server.key"] {
        let file = dir.path().join(name);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        docker(&["cp", file.to_str().unwrap(), &format!("{id}:/tmp/{name}")]);
        docker(&[
            "exec",
            id,
            "chown",
            "postgres:postgres",
            &format!("/tmp/{name}"),
        ]);
    }
    db.provision(
        b"ALTER SYSTEM SET ssl_cert_file = '/tmp/server.pem';
        ALTER SYSTEM SET ssl_key_file = '/tmp/server.key';
        ALTER SYSTEM SET ssl = on;
        SELECT pg_reload_conf();",
        "",
    );
    probe("tls");
}
