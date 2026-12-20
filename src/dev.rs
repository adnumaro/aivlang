//! Local development with the same generated service and PostgreSQL policy
//! used in deployment. Never inherit a deployment URL, identity file or key.
use crate::{
    Diagnostic, database,
    devdb::{self, DevDb},
    infra, project, runtime,
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Diagnostic>;
const NAMESPACE: &str = "dev";
static STOP: AtomicBool = AtomicBool::new(false);

pub(crate) fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}

fn fail(message: &str) -> Diagnostic {
    Diagnostic::project("P425", message)
}

fn private(path: &Path, contents: &str) -> Result<()> {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(contents.as_bytes())?;
    Ok(())
}

fn credential(path: &Path) -> Result<String> {
    let token = devdb::random_hex(32)?;
    private(
        path,
        &format!(
            "noproxy = \"*\"\nproto = \"=http\"\nsilent\nshow-error\nmax-time = 10\nheader = \"Authorization: Bearer {token}\"\nheader = \"Content-Type: application/json\"\n"
        ),
    )?;
    Ok(runtime::shape_id(&token))
}

fn identity(dir: &Path, policy: &str, owned: bool) -> Result<()> {
    let owner = credential(&dir.join("owner.curl"))?;
    let binding = if owned {
        let second = credential(&dir.join("second_owner.curl"))?;
        // Subject identifiers are independent of the two bearer credentials.
        let (a, b) = (devdb::random_hex(32)?, devdb::random_hex(32)?);
        json!({
            "namespace": NAMESPACE, "policy": policy,
            "tokens": { (owner): a, (second): b }, "owners": [a,b]
        })
    } else {
        let member = credential(&dir.join("member.curl"))?;
        json!({
            "namespace": NAMESPACE, "policy": policy,
            "tokens": { (owner): "alice", (member): "bob" },
            "records": { "demo": { "owner":"alice", "members":["bob"], "editors":[],
                                    "revision":0, "approvals":[] } }
        })
    };
    private(&dir.join("identity.json"), &binding.to_string())
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn bound_address(line: &str) -> Option<String> {
    let port = line
        .strip_prefix("http://127.0.0.1:")?
        .strip_suffix("/\n")?
        .parse::<u16>()
        .ok()?;
    (port > 0).then(|| format!("http://127.0.0.1:{port}"))
}

fn serve(mut server: Server, dir: &Path, base: &str, owned: bool) -> Result<()> {
    let output = server.0.stdout.take().expect("piped server stdout");
    let (send, ready) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut line = String::new();
        if BufReader::new(output.take(128))
            .read_line(&mut line)
            .is_ok()
            && let Some(address) = bound_address(&line)
        {
            let _ = send.send(address);
        }
    });
    let started = Instant::now();
    let mut listening = false;
    while !stopped() {
        if server.0.try_wait()?.is_some() {
            if stopped() {
                break;
            }
            return Err(fail(
                "The development service exited. Check OTP and the installed PostgreSQL driver.",
            ));
        }
        if listening {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        match ready.recv_timeout(Duration::from_millis(100)) {
            Ok(address) => {
                let (suffix, client) = if owned {
                    ("", "second_owner")
                } else {
                    ("/demo", "member")
                };
                let info = json!({
                    "disposable": true, "url":format!("{address}{base}{suffix}"),
                    "owner":dir.join("owner.curl"), (client):dir.join(format!("{client}.curl"))
                });
                writeln!(std::io::stdout().lock(), "{info}")?;
                listening = true;
            }
            Err(mpsc::RecvTimeoutError::Timeout) if started.elapsed() < Duration::from_secs(30) => {
            }
            _ => {
                return Err(fail(
                    "The development service did not report a loopback address.",
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn run(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<()> {
    *sources = project::load(root)?;
    let app = project::check(root, sources)?;
    let (Some(web), Some(gate)) = (&app.web, &app.gate) else {
        return Err(fail(
            "Use a guarded [web] project. Start one with aivk new NAME --web.",
        ));
    };
    if !infra::inputs(root)?.is_empty() {
        return Err(fail(
            "Development mode requires a single [web] service without separate infrastructure.",
        ));
    }
    let base = web.report["base"]
        .as_str()
        .ok_or_else(|| fail("Missing web route."))?;
    let (seal, role) = database::contract(&app)?;
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))
        .map_err(|_| fail("Could not install the development shutdown handler."))?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let work = builder.prefix("aiv-dev-").tempdir()?;
    let dir = work.path().canonicalize()?;
    let program = runtime::compile(&app, &dir)?;
    let service = crate::bundle::link(&dir)?;
    let owned = gate.owned.is_some();
    identity(&dir, &gate.digest, owned)?;
    let file = dir.join("identity.json");
    let key = devdb::random_hex(32)?;
    if stopped() {
        return Ok(());
    }
    let db = DevDb::start(role)?;
    let result = (|| {
        let target = database::Target {
            path: root.to_owned(),
            postgres: NAMESPACE.into(),
        };
        target.prepare_dev(&app, &program, &db, &key, &file)?;
        if stopped() {
            return Ok(());
        }
        let mut cmd = aivlang::beam_command("escript", &[]);
        cmd.env_remove("ERL_LIBS")
            .arg(service)
            .args(["--postgres", NAMESPACE, "--port", "0"])
            .current_dir(&dir)
            .env("AIV_DATABASE_URL", db.service_url())
            .env("AIV_IDENTITY_FILE", &file)
            .env(&seal.key_env, key)
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        serve(Server(cmd.spawn()?), &dir, base, owned)
    })();
    db.close()?;
    work.close()?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_requires_one_assigned_loopback_port() {
        assert_eq!(
            bound_address("http://127.0.0.1:3333/\n").as_deref(),
            Some("http://127.0.0.1:3333")
        );
        for address in [
            "http://localhost:80/\n",
            "http://127.0.0.1:0/\n",
            "http://0.0.0.0:80/\n",
            "http://127.0.0.1:1/path\n",
        ] {
            assert_eq!(bound_address(address), None);
        }
    }

    fn client_digest(dir: &Path, role: &str, directory: &str) -> String {
        let config = std::fs::read_to_string(dir.join(format!("{role}.curl"))).unwrap();
        let token = config
            .split_once("Bearer ")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        assert!(!directory.contains(token));
        runtime::shape_id(token)
    }

    #[test]
    fn private_directory_contains_digests_and_unique_clients() {
        let home = tempfile::tempdir().unwrap();
        identity(home.path(), "policy", false).unwrap();
        let contents = std::fs::read_to_string(home.path().join("identity.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&contents).unwrap();
        assert_eq!(doc["tokens"].as_object().unwrap().len(), 2);
        for (role, actor) in [("owner", "alice"), ("member", "bob")] {
            assert_eq!(
                doc["tokens"][client_digest(home.path(), role, &contents)],
                actor
            );
        }
        assert!(identity(home.path(), "new", false).is_err());
    }

    #[test]
    fn owned_directory_authorizes_two_independent_subjects_without_record_grants() {
        let home = tempfile::tempdir().unwrap();
        identity(home.path(), "policy", true).unwrap();
        let contents = std::fs::read_to_string(home.path().join("identity.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&contents).unwrap();
        assert!(doc.get("records").is_none());
        assert_eq!(doc["tokens"].as_object().unwrap().len(), 2);
        let owners = doc["owners"].as_array().unwrap();
        assert_eq!(owners.len(), 2);
        assert!(owners[0] != owners[1]);
        for (i, role) in ["owner", "second_owner"].iter().enumerate() {
            let subject = owners[i].as_str().unwrap();
            assert_eq!(subject.len(), 64);
            assert!(
                subject
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            );
            let digest = client_digest(home.path(), role, &contents);
            assert!(digest != subject && doc["tokens"][digest] == subject);
        }
    }
}
