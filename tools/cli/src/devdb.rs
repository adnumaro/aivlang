//! A private PostgreSQL cluster for one invocation of `aivk dev`.
//! Only the checked service login comes from the project. The ordinary
//! deploy and grants commands still install and verify the actual policy.
use aiv_transition::show::{self, Name};
use aiv_transition::shown;
use crate::{Diagnostic, database::valid_service_role};
use postgres::{Config, NoTls};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    env, fs,
    io::Read,
    net::Ipv4Addr,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

// Pin the multi-platform index, not the architecture of the build machine.
const POSTGRES: &str =
    "postgres:19-alpine@sha256:c11abae8b93955fd349fc6aa13cb13b950b8dd7a9317ed11d48f87446a2e641b";
const DOCKER: &str = "Start Docker and select a local Unix socket context for aivk dev.";
const PROVISION: &str = "Could not provision the private PostgreSQL 19 development logins.";
const CLEANUP: &str = "Could not confirm removal of the temporary aivk dev container.";
type Result<T> = std::result::Result<T, Diagnostic>;

fn fail(message: &'static str) -> Diagnostic {
    Diagnostic::project("P424", message)
}

fn check_running() -> Result<()> {
    if crate::dev::stopped() {
        return Err(fail("PostgreSQL startup cancelled."));
    }
    Ok(())
}

pub(crate) fn random_hex(bytes: usize) -> Result<String> {
    let mut secret = vec![0; bytes];
    fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut secret))
        .map_err(|_| fail("The operating system random source is unavailable."))?;
    Ok(secret.iter().map(|b| format!("{b:02x}")).collect())
}

fn docker() -> Command {
    let mut cmd = Command::new("docker");
    // Let the parent handle terminal signals. In particular, do not lose the
    // container ID between Docker creating it and the cleanup guard taking it.
    #[cfg(unix)]
    cmd.process_group(0);
    // Never inherit database URLs, keys, or the user's deployment settings.
    cmd.env_clear().stdin(Stdio::null()).stderr(Stdio::null());
    for key in ["PATH", "HOME", "TMPDIR", "XDG_RUNTIME_DIR", "DOCKER_CONFIG"] {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd
}

fn output(cmd: &mut Command, message: &'static str) -> Result<String> {
    let result = cmd.output().map_err(|_| fail(message))?;
    if !result.status.success() {
        return Err(fail(message));
    }
    let text = std::str::from_utf8(&result.stdout).map_err(|_| fail(message))?;
    Ok(text.trim_end().to_owned())
}

fn local_engine() -> Result<String> {
    let mut inspect = docker();
    for key in ["DOCKER_CONTEXT", "DOCKER_HOST"] {
        if let Some(value) = env::var_os(key) {
            inspect.env(key, value);
        }
    }
    let endpoint = output(
        inspect.args([
            "context",
            "inspect",
            "--format",
            "{{.Endpoints.docker.Host}}",
        ]),
        DOCKER,
    )?;
    if !local_socket(&endpoint) {
        return Err(fail(DOCKER));
    }
    // Pin this endpoint for the lifetime of the guard, including removal.
    Ok(endpoint)
}

fn local_socket(endpoint: &str) -> bool {
    endpoint.starts_with("unix:///") && !endpoint.contains(['\n', '\r'])
}

// Keep the potentially slow registry request cancellable and separate from
// the short operation that creates a resource we will need to clean up.
fn ensure_image(endpoint: &str) -> Result<()> {
    let mut cmd = docker();
    cmd.args(["--host", endpoint]).stdout(Stdio::null());
    if cmd
        .args(["image", "inspect", POSTGRES])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(());
    }
    let failed =
        || fail("Could not pull the PostgreSQL 19 image. Check Docker and registry access.");
    let mut pull = docker()
        .args(["--host", endpoint, "pull", "--quiet", POSTGRES])
        .stdout(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    loop {
        if let Some(status) = pull.try_wait().map_err(|_| failed())? {
            return if status.success() {
                Ok(())
            } else {
                Err(failed())
            };
        }
        if let Err(cancelled) = check_running() {
            let _ = pull.kill();
            let _ = pull.wait();
            return Err(cancelled);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn loopback_port(binding: &str) -> Result<u16> {
    binding
        .strip_prefix("127.0.0.1:")
        .and_then(|s| s.parse().ok())
        .filter(|&p| p != 0)
        .ok_or_else(|| fail("Expected one loopback-only PostgreSQL port."))
}

struct Cluster {
    endpoint: String,
    id: String,
}

impl Cluster {
    fn command(&self) -> Command {
        let mut cmd = docker();
        cmd.args(["--host", &self.endpoint]);
        cmd
    }

    fn start(name: &str, password: &str) -> Result<Self> {
        check_running()?;
        let endpoint = local_engine()?;
        ensure_image(&endpoint)?;
        check_running()?;
        let id = output(
            docker()
                .args(["--host", &endpoint, "create", "--pull", "never", "--rm"])
                .args(["--name", &format!("aiv-{name}")])
                .args(["--label", "org.aivlang.dev=true", "--log-driver", "none"])
                .args(["--tmpfs", "/var/lib/postgresql:rw,nosuid,nodev,size=512m"])
                .args(["--publish", "127.0.0.1::5432", "--env", "POSTGRES_PASSWORD"])
                .args(["--env", "POSTGRES_DB", POSTGRES])
                .env("POSTGRES_PASSWORD", password)
                .env("POSTGRES_DB", name),
            "Could not create the disposable database. Check Docker and the PostgreSQL 19 image.",
        )?;
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(fail("Docker did not return a full container ID."));
        }
        // Establish ownership before starting a process or publishing a port.
        let cluster = Self { endpoint, id };
        check_running()?;
        output(
            cluster.command().args(["start", &cluster.id]),
            "Could not start the disposable PostgreSQL container.",
        )?;
        Ok(cluster)
    }

    fn remove(&mut self) -> Result<()> {
        if self.id.is_empty() {
            return Ok(());
        }
        // --rm can already have removed a container that stopped on its own.
        if output(self.command().args(["rm", "-fv", &self.id]), CLEANUP).is_err() {
            let filter = format!("id={}", self.id);
            if !output(
                self.command().args(["ps", "-aq", "--filter", &filter]),
                CLEANUP,
            )?
            .is_empty()
            {
                return Err(fail(CLEANUP));
            }
        }
        self.id.clear();
        Ok(())
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        if self.remove().is_err() {
            show::warn(shown![CLEANUP, " Check docker container ls -a --filter id=", Name(&self.id)]);
        }
    }
}

pub(crate) struct DevDb {
    cluster: Cluster,
    admin: String,
    service: String,
}

impl DevDb {
    pub(crate) fn start(role: &str) -> Result<Self> {
        // The only SQL identifier from outside this launcher. Every other
        // interpolated value is generated here from lowercase hex.
        if !valid_service_role(role) {
            return Err(fail("Expected a dedicated PostgreSQL service login."));
        }
        let name = format!("dev_{}", random_hex(12)?);
        let admin = format!("deploy_{}", random_hex(12)?);
        let bootstrap = random_hex(32)?;
        let admin_password = random_hex(32)?;
        let service_password = random_hex(32)?;
        let cluster = Cluster::start(&name, &bootstrap)?;
        let port = loopback_port(&output(
            cluster.command().args(["port", &cluster.id, "5432/tcp"]),
            "Could not discover the disposable PostgreSQL port.",
        )?)?;
        let mut config = Config::new();
        config
            .hostaddr(Ipv4Addr::LOCALHOST.into())
            .port(port)
            .dbname(&name)
            .user("postgres")
            .password(bootstrap)
            .connect_timeout(Duration::from_secs(2));
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut db = loop {
            check_running()?;
            if let Ok(db) = config.connect(NoTls) {
                break db;
            }
            if Instant::now() >= deadline {
                return Err(fail("PostgreSQL startup timed out after 30 seconds."));
            }
            thread::sleep(Duration::from_millis(150));
        };
        // Invalidate the single-use password in Docker's environment. Neither
        // credential subsequently handed to the Kit belongs to a superuser.
        db.batch_execute(&format!(
            r#"BEGIN;
               SET LOCAL log_min_error_statement = 'panic';
               ALTER ROLE postgres PASSWORD NULL;
               CREATE ROLE {admin} LOGIN NOINHERIT PASSWORD '{admin_password}';
               CREATE ROLE "{role}" LOGIN NOINHERIT PASSWORD '{service_password}';
               REVOKE ALL ON DATABASE postgres, template1, {name} FROM PUBLIC;
               REVOKE ALL ON SCHEMA public FROM PUBLIC;
               GRANT USAGE ON SCHEMA public TO {admin};
               GRANT CREATE, CONNECT ON DATABASE {name} TO {admin};
               GRANT CONNECT ON DATABASE {name} TO "{role}";
               COMMIT;"#
        ))
        .map_err(|_| fail(PROVISION))?;
        // Both logins and hex passwords are already safe URI components.
        let url = |login: &str, password: &str| {
            let auth = format!("{login}:{password}");
            format!("postgresql://{auth}@127.0.0.1:{port}/{name}")
        };
        Ok(Self {
            cluster,
            admin: url(&admin, &admin_password),
            service: url(role, &service_password),
        })
    }

    pub(crate) fn admin_url(&self) -> &str {
        &self.admin
    }

    pub(crate) fn service_url(&self) -> &str {
        &self.service
    }

    pub(crate) fn close(mut self) -> Result<()> {
        self.cluster.remove()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_only_a_local_docker_socket() {
        assert!(local_socket("unix:///var/run/docker.sock"));
        for endpoint in [
            "unix://remote/path",
            "ssh://dev",
            "tcp://127.0.0.1:2376",
            "unix:///a\nunix:///b",
        ] {
            assert!(!local_socket(endpoint));
        }
    }

    #[test]
    fn accept_one_loopback_binding_only() {
        assert_eq!(loopback_port("127.0.0.1:49152").unwrap(), 49152);
        for value in [
            "127.0.0.1:0",
            "127.0.0.1:65536",
            "0.0.0.0:80",
            "127.0.0.1:80\n[::]:80",
        ] {
            assert!(loopback_port(value).is_err());
        }
    }

    #[test]
    fn reject_invalid_identifiers_before_contacting_docker() {
        assert!(valid_service_role("aiv_tasks2"));
        for role in [
            "",
            "postgres",
            "pg_monitor",
            "public",
            "1a",
            "a;select",
            "a\"b",
            &"a".repeat(42),
        ] {
            assert!(DevDb::start(role).is_err());
        }
    }

    #[test]
    fn fresh_secret_for_each_credential() {
        let value = random_hex(32).unwrap();
        assert_eq!(value.len(), 64);
        assert!(value.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(value != random_hex(32).unwrap());
    }
}
