//! Local development with the same host of pages, or the same generated service and
//! PostgreSQL policy, as in deployment. Never inherit a deployment URL, identity file or key.
use aiv_transition::show;
use crate::{
    Diagnostic, database,
    devdb::{self, DevDb},
    infra, pages, project, runtime,
};
use serde_json::{Value, json};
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

fn fail(message: &'static str) -> Diagnostic {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clients {
    Record,
    WithEditor,
    Owned,
}

impl Clients {
    fn for_service(gate: &crate::access::Gate, web: &crate::web::Service) -> Self {
        if gate.owned.is_some() {
            return Self::Owned;
        }
        // Strict batches can grant editor writes even without live rooms.
        if web.report.get("collaborate").is_some()
            || web.report["records"]
                .as_object()
                .is_some_and(|records| records.values().any(|family| family["write"] == "editor"))
            || web.report["collections"]
                .as_object()
                .is_some_and(|lists| lists.values().any(|list| list["write"] == "editor"))
        {
            Self::WithEditor
        } else {
            Self::Record
        }
    }
}

fn identity(dir: &Path, policy: &str, clients: Clients) -> Result<Value> {
    // Report exactly the private files issued for this service.
    let mut paths = json!({});
    let mut issue = |role: &str| {
        let path = dir.join(format!("{role}.curl"));
        paths[role] = json!(path);
        credential(&path)
    };
    let owner = issue("owner")?;
    let binding = if clients == Clients::Owned {
        let second = issue("second_owner")?;
        // Subject identifiers are independent of the two bearer credentials.
        let (a, b) = (devdb::random_hex(32)?, devdb::random_hex(32)?);
        json!({
            "namespace": NAMESPACE, "policy": policy,
            "tokens": { (owner): a, (second): b }, "owners": [a,b]
        })
    } else {
        let member = issue("member")?;
        let mut tokens = json!({ (owner): "alice", (member): "bob" });
        let mut editors = Vec::new();
        if clients == Clients::WithEditor {
            tokens[issue("editor")?] = json!("carol");
            editors.push("carol");
        }
        json!({
            "namespace": NAMESPACE, "policy": policy,
            "tokens": tokens,
            "records": { "demo": { "owner":"alice", "members":["bob"], "editors":editors,
                                    "revision":0, "approvals":[] } }
        })
    };
    private(&dir.join("identity.json"), &binding.to_string())?;
    Ok(paths)
}

/// The same two people as rows, for a service that needs them there.
fn residents(dir: &Path) -> Result<(Value, Vec<(&'static str, String)>)> {
    let mut paths = json!({});
    let mut people = Vec::new();
    for name in ["owner", "second_owner"] {
        let path = dir.join(format!("{name}.curl"));
        people.push((name, credential(&path)?));
        paths[name] = json!(path);
    }
    Ok((paths, people))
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

/// `broken` says what to look at if the service ends by itself.
/// With `site` the service has pages too, and the answer says where.
fn serve(
    mut server: Server,
    route: &str,
    mut info: Value,
    site: bool,
    broken: &'static str,
) -> Result<()> {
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
            return Err(fail(broken));
        }
        if listening {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        match ready.recv_timeout(Duration::from_millis(100)) {
            Ok(address) => {
                info["url"] = json!(format!("{address}{route}"));
                if site {
                    info["site"] = json!(address);
                }
                show::json(&info);
                // Nobody knows the address, so nobody can use the service.
                if !show::intact() {
                    break;
                }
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

/// A private folder for one run, which ends with Ctrl-C.
fn prepared() -> Result<tempfile::TempDir> {
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))
        .map_err(|_| fail("Could not install the development shutdown handler."))?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    Ok(builder.prefix("aiv-dev-").tempdir()?)
}

/// A site has no database, no people and no key, so it needs no Docker.
fn site(app: &project::Checked) -> Result<()> {
    let work = prepared()?;
    let dir = work.path().canonicalize()?;
    runtime::site(app, &dir)?;
    let program = crate::bundle::link(&dir)?;
    let mut cmd = runtime::service_command(&["AIV_TRACE"]);
    cmd.arg(program)
        .args(["--site", "--port", "0"])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let broken = "The site stopped. Check OTP, and that the page in failed can be built.";
    serve(Server(cmd.spawn()?), "", json!({}), false, broken)?;
    work.close()?;
    Ok(())
}

pub(crate) fn run(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<()> {
    *sources = project::load(root)?;
    let app = project::check(root, sources)?;
    if pages::sited(&app) {
        return site(&app);
    }
    if !app.shards().is_empty() {
        return Err(fail(
            "Development mode starts one temporary database. Use deploy, grants and serve for postgres.shards.",
        ));
    }
    let (Some(web), Some(gate)) = (&app.web, &app.gate) else {
        return Err(fail(
            "Use a project with a form in contracts/pages/ or in contracts/web/. Start a service with aivk new NAME --web.",
        ));
    };
    if !infra::inputs(root)?.is_empty() {
        return Err(fail(
            "Development mode requires a single web service without separate infrastructure.",
        ));
    }
    let base = web.report["base"]
        .as_str()
        .ok_or_else(|| fail("Missing web route."))?;
    let (seal, role) = database::contract(&app)?;
    let work = prepared()?;
    let dir = work.path().canonicalize()?;
    let program = runtime::compile(&app, &dir)?;
    let service = crate::bundle::link(&dir)?;
    let clients = Clients::for_service(gate, web);
    let route = if clients == Clients::Owned {
        base.to_owned()
    } else {
        format!("{base}/demo")
    };
    let file = dir.join("identity.json");
    let (paths, people) = match crate::web::needs_people(&app) {
        Some(_) => residents(&dir).map(|(paths, people)| (paths, Some(people)))?,
        None => (identity(&dir, &gate.digest, clients)?, None),
    };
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
        match &people {
            Some(people) => target.prepare_dev_people(&app, &program, &db, &key, people)?,
            None => target.prepare_dev(&app, &program, &db, &key, &file)?,
        }
        if stopped() {
            return Ok(());
        }
        let mut cmd = runtime::service_command(&["AIV_TRACE"]);
        cmd.arg(service)
            .args(["--postgres", NAMESPACE, "--port", "0"])
            .current_dir(&dir)
            .env("AIV_DATABASE_URL", db.service_url())
            .env(&seal.key_env, key)
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        if people.is_none() {
            cmd.env("AIV_IDENTITY_FILE", &file);
        }
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut info = paths;
        info["disposable"] = json!(true);
        let broken = "The development service exited. Check OTP and PostgreSQL availability.";
        serve(Server(cmd.spawn()?), &route, info, app.pages.is_some(), broken)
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
        let paths = identity(home.path(), "policy", Clients::Record).unwrap();
        assert!(paths.get("editor").is_none());
        assert!(!home.path().join("editor.curl").exists());
        let contents = std::fs::read_to_string(home.path().join("identity.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&contents).unwrap();
        assert_eq!(doc["tokens"].as_object().unwrap().len(), 2);
        for (role, actor) in [("owner", "alice"), ("member", "bob")] {
            assert_eq!(
                doc["tokens"][client_digest(home.path(), role, &contents)],
                actor
            );
        }
        assert!(identity(home.path(), "new", Clients::Record).is_err());
    }

    #[test]
    fn editor_operations_issue_a_distinct_demo_actor() {
        let root = Path::new("../../examples/records");
        let app = project::check(root, &mut project::load(root).unwrap()).unwrap();
        assert_eq!(
            Clients::for_service(app.gate.as_ref().unwrap(), app.web.as_ref().unwrap()),
            Clients::WithEditor
        );
    }

    #[test]
    fn editor_writes_and_rooms_independently_enable_the_demo_editor() {
        for root in [
            Path::new("../../examples/narrative"),
            Path::new("../../examples/documents"),
        ] {
            let config = project::config(root).unwrap();
            let clients = |config: &str| {
                let app = project::check_config(config, &mut project::load(root).unwrap(), &Default::default()).unwrap();
                Clients::for_service(app.gate.as_ref().unwrap(), app.web.as_ref().unwrap())
            };
            let strict = config
                .lines()
                .filter(|line| !line.starts_with("collaborate"))
                .collect::<Vec<_>>()
                .join("\n");
            let owner_only = |config: &str| config.replace("write = \"editor\"", "");
            assert_ne!(config.trim_end(), strict);
            assert_eq!(clients(&strict), Clients::WithEditor);
            assert_eq!(clients(&owner_only(&strict)), Clients::Record);
            assert_eq!(clients(&owner_only(&config)), Clients::WithEditor);
        }
    }

    #[test]
    fn editor_credentials_add_a_distinct_actor_to_the_demo_record() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let paths = identity(dir, "policy", Clients::WithEditor).unwrap();
        let contents = std::fs::read_to_string(dir.join("identity.json")).unwrap();
        let doc: Value = serde_json::from_str(&contents).unwrap();
        assert_eq!(doc["tokens"].as_object().unwrap().len(), 3);
        assert_eq!(paths.as_object().unwrap().len(), 3);
        for (role, actor) in [("owner", "alice"), ("member", "bob"), ("editor", "carol")] {
            assert_eq!(paths[role], json!(dir.join(format!("{role}.curl"))));
            assert_eq!(doc["tokens"][client_digest(dir, role, &contents)], actor);
        }
        let grant = &doc["records"]["demo"];
        assert_eq!(grant["owner"], "alice");
        assert_eq!(grant["members"], json!(["bob"]));
        assert_eq!(grant["editors"], json!(["carol"]));
        assert_eq!(grant["approvals"], json!([]));
    }

    #[test]
    fn owned_directory_authorizes_two_independent_subjects_without_record_grants() {
        let home = tempfile::tempdir().unwrap();
        let paths = identity(home.path(), "policy", Clients::Owned).unwrap();
        assert!(paths.get("editor").is_none());
        assert!(!home.path().join("editor.curl").exists());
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
