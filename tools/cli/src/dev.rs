//! Local development with the same host of pages, or the same generated service and
//! PostgreSQL policy, as in deployment. Never inherit a deployment URL, identity file or key.
use aiv_transition::{show, shown};
use crate::{
    Diagnostic, database,
    devdb::{self, DevDb},
    infra, pages, project, root_key, runtime,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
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

/// People as rows, for a service that has them there. If it has records that nobody can create,
/// `main` of each is there with an owner, an editor and a member. The second owner has no role
/// but in what they create.
fn residents(dir: &Path, started: bool) -> Result<(Value, Vec<(&'static str, String)>)> {
    let mut paths = json!({});
    let mut people = Vec::new();
    let staff: &[_] = if started { &["editor", "member"] } else { &[] };
    for name in ["owner", "second_owner"].iter().chain(staff).copied() {
        let path = dir.join(format!("{name}.curl"));
        people.push((name, credential(&path)?));
        paths[name] = json!(path);
    }
    Ok((paths, people))
}

pub(crate) struct Server(Child);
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

/// Start a version and wait for its address. Nothing if somebody stopped the command meanwhile.
/// `broken` says what to look at if it ends by itself.
pub(crate) fn start(mut cmd: Command, broken: &'static str) -> Result<Option<(Server, String)>> {
    if stopped() {
        return Ok(None);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut server = Server(cmd.spawn()?);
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
    while !stopped() {
        if server.0.try_wait()?.is_some() && !stopped() {
            return Err(fail(broken));
        }
        match ready.recv_timeout(Duration::from_millis(50)) {
            Ok(address) => return Ok(Some((server, address))),
            Err(mpsc::RecvTimeoutError::Timeout) if started.elapsed() < Duration::from_secs(30) => {
            }
            _ => {
                return Err(fail(
                    "The development service did not report a loopback address.",
                ));
            }
        }
    }
    Ok(None)
}

/// Check the listener without credentials or a call to application code.
/// A host of pages has the Kit script. A JSON-only host has no such file,
/// or declines HEAD if its records live at /aiv.
fn answers(port: u16) -> std::io::Result<bool> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let timeout = Duration::from_secs(2);
    let mut socket = TcpStream::connect_timeout(&address, timeout)?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    write!(
        socket,
        "HEAD /aiv/page.mjs HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )?;
    let mut status = [0; 13];
    socket.read_exact(&mut status)?;
    Ok(matches!(
        &status,
        b"HTTP/1.1 200 " | b"HTTP/1.1 404 " | b"HTTP/1.1 405 "
    ))
}

/// Every file that the program is built from, with its last change and its size.
fn seen(root: &Path) -> BTreeMap<PathBuf, (Option<SystemTime>, u64)> {
    let mut found = BTreeMap::new();
    let all = ["src", "static", "contracts", "aiv.toml"];
    let mut open: Vec<_> = all.iter().map(|name| root.join(name)).collect();
    while let Some(path) = open.pop() {
        let Ok(meta) = path.symlink_metadata() else { continue };
        if meta.is_dir() {
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            // An editor keeps its own files under such a name.
            let own = |entry: &fs::DirEntry| !entry.file_name().as_encoded_bytes().starts_with(b".");
            open.extend(entries.filter(own).map(|entry| entry.path()));
        } else {
            found.insert(path, (meta.modified().ok(), meta.len()));
        }
    }
    found
}

/// Each version has a folder of its own, and the one that runs keeps it: it can have to start
/// again. `before` in it says where the version before was compiled.
fn folder(dir: &Path, version: usize, running: Option<&Path>) -> Result<PathBuf> {
    let own = dir.join(version.to_string());
    fs::create_dir(&own)?;
    if let Some(running) = running {
        fs::write(own.join(runtime::BEFORE), running.as_os_str().as_encoded_bytes())?;
    }
    Ok(own)
}

/// Building a version leaves the running one and its grants alone. Only after
/// the old listener stops may the new version activate its rules. A restart
/// without a known predecessor must check the actual binding in the database.
fn serve<V>(
    root: &Path,
    dir: &Path,
    mut current: V,
    announce: impl FnOnce(&str),
    broken: &'static str,
    mut next: impl FnMut(&Path, &mut BTreeMap<String, String>) -> Result<V>,
    command: impl Fn(&V, &str, Option<&V>) -> Result<Command>,
) -> Result<()> {
    let mut running = dir.join("0");
    let mut known = seen(root);
    let mut last = known.clone();
    let Some((mut server, address)) = start(command(&current, "0", None)?, broken)? else {
        return Ok(());
    };
    announce(&address);
    let port = address.rsplit(':').next().expect("a bound address");
    let number = port.parse().expect("a checked loopback port");
    // Port zero is only for the first launch, never for a recovery.
    let replace = |version: &V, previous: Option<&V>| -> Result<Option<Server>> {
        let Some((server, bound)) = start(command(version, port, previous)?, broken)? else {
            return Ok(None);
        };
        if bound != address {
            return Err(fail("The new listener did not bind the advertised development address."));
        }
        if previous.is_none() && !answers(number).unwrap_or(false) {
            return Err(fail("The development listener did not answer at its advertised address."));
        }
        Ok(Some(server))
    };
    let mut version = 0;
    // Without the answer nobody knows the address, so nobody can use the service.
    while show::intact() && !stopped() {
        if server.0.try_wait()?.is_some() && !stopped() {
            return Err(fail(broken));
        }
        let look = Instant::now();
        let now = seen(root);
        thread::sleep(Duration::from_millis(100).max(look.elapsed() * 10));
        // A command can write several files, so wait until nothing changes any more.
        let still = now == last;
        last = now;
        if !still || last == known {
            continue;
        }
        known = last.clone();
        version += 1;
        let own = folder(dir, version, Some(&running))?;
        let mut sources = BTreeMap::new();
        let started = Instant::now();
        match next(&own, &mut sources) {
            Err(refused) => refused.report(&sources, false, crate::EXT, false),
            Ok(candidate) => {
                drop(server);
                match replace(&candidate, Some(&current)) {
                    Ok(None) => return Ok(()),
                    Ok(Some(newer)) => {
                        (server, current) = (newer, candidate);
                        let _ = fs::remove_dir_all(std::mem::replace(&mut running, own));
                        let took = started.elapsed().as_millis() as usize;
                        show::warn(shown!["Built again · ", took, " ms"]);
                        continue;
                    }
                    Err(refused) => {
                        refused.report(&sources, false, crate::EXT, false);
                        server = match replace(&current, None) {
                            Ok(Some(previous)) => previous,
                            Ok(None) => return Ok(()),
                            Err(reason) => {
                                reason.report(&BTreeMap::new(), false, crate::EXT, false);
                                return Err(fail(
                                    "Could not restore the previous version at its advertised address. Development has stopped.",
                                ));
                            }
                        };
                    }
                }
            }
        }
        let _ = fs::remove_dir_all(own);
        if server.0.try_wait()?.is_some() {
            return Err(fail(broken));
        }
        show::warn("The version from before this change keeps running.".into());
    }
    Ok(())
}

/// A private folder for one run, which ends with Ctrl-C.
pub(crate) fn prepared() -> Result<tempfile::TempDir> {
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))
        .map_err(|_| fail("Could not install the development shutdown handler."))?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    Ok(builder.prefix("aiv-dev-").tempdir()?)
}

/// A site has no database, no people and no key, so it needs no Docker.
fn site(root: &Path, app: &project::Checked) -> Result<()> {
    let work = prepared()?;
    let dir = work.path().canonicalize()?;
    let build = |app: &project::Checked, own: &Path| -> Result<PathBuf> {
        runtime::site(app, own)?;
        crate::bundle::link(own)
    };
    let command = |service: &PathBuf, port: &str, _: Option<&PathBuf>| {
        let mut cmd = runtime::service_command(&["AIV_TRACE"]);
        cmd.env("AIV_DEV", "1");
        cmd.arg(service)
            .args(["--site", "--port", port])
            .current_dir(service.parent().expect("a linked site"));
        Ok(cmd)
    };
    let first = build(app, &folder(&dir, 0, None)?)?;
    let broken = "The site stopped. Check OTP, and that the page in failed can be built.";
    let announce = |address: &str| show::json(&json!({"url": address}));
    serve(root, &dir, first, announce, broken, |own, sources| {
        *sources = project::load(root)?;
        let app = project::check(root, sources)?;
        if !pages::sited(&app) {
            return Err(fail("This project is not only a site any more. Start aivk dev again."));
        }
        build(&app, own)
    }, command)?;
    work.close()?;
    Ok(())
}

/// What the database of this run was made for. Another record needs another one.
fn stored(app: &project::Checked) -> Result<String> {
    let role = database::login(app)?;
    let shape = runtime::contract_shape(app);
    let kinds: Vec<_> = app.rows.iter().flat_map(|_| &app.kinds).map(|kind| (kind.tag(), kind.answers())).collect();
    Ok(json!([shape, role, kinds, bases(app)]).to_string())
}

/// The address of each kind of record.
fn bases(app: &project::Checked) -> BTreeMap<&str, &str> {
    let one = app.web.iter().filter_map(|web| web.report["base"].as_str()).map(|base| ("", base));
    let kinds = app.kinds.iter().filter_map(|kind| Some((kind.name.as_str(), kind.served.as_ref()?.base.as_str())));
    one.chain(kinds).collect()
}

/// What an operator would activate again, or deploy once more.
fn rules(app: &project::Checked) -> String {
    let gate = app.gate.as_ref().map(|gate| (&gate.digest, gate.owned));
    let rows = app.rows.as_ref().map(|rows| &rows.digest);
    json!([gate, rows, crate::web::sessions(app)]).to_string()
}

/// Keep the checked policy with the executable that uses it. The sources on
/// disk can already describe a different service when a restart is needed.
struct Version {
    app: project::Checked,
    program: PathBuf,
    service: PathBuf,
    identity: Option<PathBuf>,
}

pub(crate) fn run(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<()> {
    *sources = project::load(root)?;
    let app = project::check(root, sources)?;
    if pages::sited(&app) {
        return site(root, &app);
    }
    if !app.shards().is_empty() {
        return Err(fail(
            "Development mode starts one temporary database. Use deploy, grants and serve for postgres.shards.",
        ));
    }
    if app.web.is_none() && app.rows.is_none() {
        return Err(fail(
            "Use a project with a form in contracts/pages/ or in contracts/web/. Start a service with aivk new NAME --web.",
        ));
    }
    if !infra::inputs(root)?.is_empty() {
        return Err(fail(
            "Development mode requires a single web service without separate infrastructure.",
        ));
    }
    let role = database::login(&app)?;
    let work = prepared()?;
    let dir = work.path().canonicalize()?;
    let all = bases(&app);
    let own = app.kinds.iter().find(|kind| all.contains_key(kind.name.as_str()));
    let begun = |kind: &crate::kinds::Kind| kind.within.is_none() && kind.owned().is_none();
    let (route, paths, people) = match (&app.web, &app.gate) {
        (Some(web), Some(gate)) => {
            let clients = Clients::for_service(gate, web);
            let base = all.values().next().ok_or_else(|| fail("Missing web route."))?;
            let route = if clients == Clients::Owned { (*base).to_owned() } else { format!("{base}/demo") };
            (route, identity(&dir, &gate.digest, clients)?, None)
        }
        _ => {
            let own = own.ok_or_else(|| fail("Missing web route."))?;
            let base = all[own.name.as_str()];
            let route = if begun(own) { format!("{base}/{}", database::STARTED) } else { base.to_owned() };
            let (mut paths, people) = residents(&dir, app.kinds.iter().any(begun))?;
            if app.kinds.len() > 1 {
                paths["addresses"] = json!(all);
            }
            (route, paths, Some(people))
        }
    };
    let build = |app: project::Checked, own: &Path| -> Result<Version> {
        let program = runtime::compile(&app, own)?;
        let service = crate::bundle::link(own)?;
        let identity = if people.is_none() {
            let gate = app.gate.as_ref().ok_or_else(|| fail("Missing development policy."))?;
            let file = own.join("identity.json");
            permit(&dir.join("identity.json"), &file, &gate.digest)?;
            Some(file)
        } else {
            None
        };
        Ok(Version { app, program, service, identity })
    };
    let held = stored(&app)?;
    let site = app.pages.is_some();
    let role = role.to_owned();
    let first = build(app, &folder(&dir, 0, None)?)?;
    // It lies in the folder of this run and goes with it.
    let key = dir.join("root.key");
    private(&key, &root_key::line(NAMESPACE)?)?;
    if stopped() {
        return Ok(());
    }
    let db = DevDb::start(&role)?;
    let result = {
        let target = database::Target {
            path: root.to_owned(),
            postgres: NAMESPACE.into(),
        };
        let command = |version: &Version, port: &str, previous: Option<&Version>| {
            let Version { app, program, service, identity } = version;
            if previous.is_none_or(|old| rules(&old.app) != rules(app)) {
                if let Some(people) = &people {
                    target.prepare_dev_people(app, program, &db, &key, people)?;
                } else {
                    let file = identity.as_ref().expect("a version with a directory");
                    target.prepare_dev(app, program, &db, &key, file)?;
                }
            }
            let mut cmd = runtime::service_command(&["AIV_TRACE"]);
            cmd.env("AIV_DEV", "1");
            cmd.arg(service)
                .args(["--postgres", NAMESPACE, "--port", port])
                .current_dir(&dir)
                .env("AIV_DATABASE_URL", db.service_url())
                .env(database::KEY_FILE, &key);
            if let Some(file) = identity {
                cmd.env("AIV_IDENTITY_FILE", file);
            }
            Ok(cmd)
        };
        let announce = |address: &str| {
            let mut info = paths;
            info["disposable"] = json!(true);
            info["url"] = json!(format!("{address}{route}"));
            for (_, base) in info.get_mut("addresses").and_then(Value::as_object_mut).into_iter().flatten() {
                *base = json!(format!("{address}{}", base.as_str().unwrap_or_default()));
            }
            if site {
                info["site"] = json!(address);
            }
            show::json(&info);
        };
        let broken = "The development service exited. Check OTP and PostgreSQL availability.";
        serve(root, &dir, first, announce, broken, |own, sources| {
            *sources = project::load(root)?;
            let app = project::check(root, sources)?;
            if app.web.is_none() && app.rows.is_none() {
                return Err(fail("This project is no web service any more. Start aivk dev again."));
            }
            if stored(&app)? != held {
                return Err(fail(
                    "The record, its storage or the address of the service changed, and the database of this run holds the earlier one. Start aivk dev again. That begins with an empty database.",
                ));
            }
            build(app, own)
        }, command)
    };
    db.close()?;
    work.close()?;
    result
}

/// From the credentials issued once for this run, write a private directory
/// for one version. A failed candidate cannot edit the previous version's file.
fn permit(original: &Path, file: &Path, policy: &str) -> Result<()> {
    let mut directory: Value = serde_json::from_slice(&fs::read(original)?)
        .map_err(|_| fail("The list of people of this run is damaged. Start aivk dev again."))?;
    directory["policy"] = json!(policy);
    private(file, &directory.to_string())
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
