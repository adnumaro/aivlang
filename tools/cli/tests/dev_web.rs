#![cfg(feature = "server")]
//! A new project must serve real requests outside the checkout with no operator setup.
#![cfg(unix)]

use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ready {
    url: String,
    owner: PathBuf,
    member: Option<PathBuf>,
    editor: Option<PathBuf>,
    second_owner: Option<PathBuf>,
    disposable: bool,
}

enum Starter {
    Web,
    Owned,
    Records,
}

mod projects;

fn kit(root: &Path) -> Command {
    let mut cmd = Command::new(root.join("aivk"));
    cmd.current_dir(root).env_clear().stdin(Stdio::null());
    for name in [
        "HOME",
        "TMPDIR",
        "XDG_RUNTIME_DIR",
        "DOCKER_CONFIG",
        "DOCKER_CONTEXT",
        "DOCKER_HOST",
    ] {
        if let Some(value) = env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let path = env::var_os("PATH").unwrap();
    let dirs = std::iter::once(root.to_owned()).chain(env::split_paths(&path));
    cmd.env("PATH", env::join_paths(dirs).unwrap())
        .env("ERL_LIBS", root.join("unused"));
    cmd
}

struct Service(Child);

impl Service {
    fn ready(&mut self, log: &Path) -> Ready {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                panic!("aivk dev exited before readiness ({status})");
            }
            let bytes = fs::read(log).unwrap();
            if bytes.ends_with(b"\n") {
                return serde_json::from_slice(&bytes).expect("invalid readiness line");
            }
            assert!(Instant::now() < deadline, "aivk dev did not start in time");
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn terminate(&mut self) -> bool {
        if !matches!(self.0.try_wait(), Ok(None)) {
            return false;
        }
        let sent = Command::new("kill")
            .arg("-TERM")
            .arg(self.0.id().to_string())
            .status()
            .is_ok_and(|s| s.success());
        let deadline = Instant::now() + Duration::from_secs(20);
        while sent && Instant::now() < deadline {
            if let Ok(Some(status)) = self.0.try_wait() {
                return status.success();
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
        false
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        // Give the launcher a chance to clean up its cluster even on a failed assertion.
        self.terminate();
    }
}

fn request(
    config: Option<&Path>,
    method: &str,
    url: &str,
    body: Option<&Value>,
    status: u16,
) -> Value {
    let mut curl = Command::new("curl");
    curl.arg("-q");
    if let Some(path) = config {
        curl.arg("--config").arg(path);
    }
    if let Some(data) = body {
        curl.arg("--data").arg(data.to_string());
    }
    let output = curl
        .args([
            "--no-fail",
            "--silent",
            "--noproxy",
            "*",
            "--max-time",
            "10",
        ])
        .args(["--write-out", "\n%{http_code}", "--request", method, url])
        .output()
        .unwrap();
    assert!(output.status.success(), "curl failed for {method}");
    let text = std::str::from_utf8(&output.stdout).unwrap();
    let (reply, code) = text.rsplit_once('\n').unwrap();
    assert_eq!(code, status.to_string(), "{method}");
    serde_json::from_str(reply).unwrap()
}

fn launch(root: &Path, starter: Starter) -> (Service, Ready) {
    // Start from a lone Kit and make an inherited driver unusable.
    fs::copy(env!("CARGO_BIN_EXE_aivk"), root.join("aivk")).unwrap();
    let ebin = root.join("unused/postgrex/ebin");
    fs::create_dir_all(&ebin).unwrap();
    fs::write(ebin.join("postgrex.app"), "invalid\n").unwrap();
    let reject = if Path::new("/usr/bin/false").exists() {
        "/usr/bin/false"
    } else {
        "/bin/false"
    };
    for tool in ["mix", "elixir", "elixirc"] {
        symlink(reject, root.join(tool)).unwrap();
    }
    let app = root.join("my tasks");
    let (flag, suffix) = match starter {
        Starter::Web => ("--web", "/tasks/demo"),
        Starter::Owned => ("--web", "/tasks"),
        Starter::Records => ("--records", "/projects/demo"),
    };
    assert!(
        kit(root)
            .arg("new")
            .arg(&app)
            .arg(flag)
            .status()
            .unwrap()
            .success()
    );
    if matches!(starter, Starter::Owned) {
        projects::fill(&app, "web/tasks", &["list=true", "owned=1"]);
    }
    let log = root.join("readiness");
    let mut service = Service(
        kit(root)
            .arg("dev")
            .arg(&app)
            .stdout(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let info = service.ready(&log);
    assert!(info.disposable);
    let port = info
        .url
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .strip_suffix(suffix)
        .unwrap();
    assert!(port.parse::<u16>().unwrap() > 0);
    let others = match (starter, &info.member, &info.editor, &info.second_owner) {
        (Starter::Web, Some(member), None, None) => vec![member],
        (Starter::Owned, None, None, Some(second)) => vec![second],
        (Starter::Records, Some(member), Some(editor), None) => vec![member, editor],
        _ => panic!("unexpected development credentials"),
    };
    let mut seen = std::collections::BTreeSet::new();
    for path in std::iter::once(&info.owner).chain(others) {
        assert!(seen.insert(path), "two roles share a credential file");
        assert!(path.is_absolute() && !path.starts_with(&app));
        let file = path.symlink_metadata().unwrap();
        assert!(file.is_file() && file.permissions().mode() & 0o077 == 0);
        let parent = path.parent().unwrap().symlink_metadata().unwrap();
        assert!(parent.is_dir() && parent.permissions().mode() & 0o777 == 0o700);
    }
    (service, info)
}

#[test]
#[ignore = "requires Docker and PostgreSQL"]
fn fresh_project_serves_private_tasks_and_removes_credentials_on_term() {
    let dir = tempfile::tempdir().unwrap();
    let (mut service, info) = launch(dir.path(), Starter::Web);
    let owner = Some(info.owner.as_path());
    let member = info.member.as_deref();
    let url = &info.url;
    let task = json!({"title":"Build shelves","status":"Open","effort":9,"notes":"Owner only"});
    let create = json!({"id":"create","version":0,"value":task});
    let denied = json!({"error":"denied"});
    assert_eq!(request(None, "GET", url, None, 403), denied);
    assert_eq!(request(member, "PUT", url, Some(&create), 403), denied);
    for _ in 0..2 {
        assert_eq!(
            request(owner, "PUT", url, Some(&create), 200),
            json!({"commit":true,"id":"create","key":"demo","version":1})
        );
    }
    assert_eq!(
        request(owner, "GET", url, None, 200),
        json!({"key":"demo","version":1,"value":task})
    );
    assert_eq!(
        request(member, "GET", url, None, 200),
        json!({"key":"demo","version":1,"value":{"title":"Build shelves","status":"Open","effort":9}})
    );
    let query = format!("{url}/estimate");
    assert_eq!(
        request(
            member,
            "POST",
            &query,
            Some(&json!({"hours_per_day":4})),
            200
        ),
        json!({"key":"demo","version":1,"value":{"days":3,"completed":false}})
    );
    assert_eq!(
        request(
            member,
            "POST",
            &query,
            Some(&json!({"hours_per_day":0})),
            422
        ),
        json!({"key":"demo","version":1,"error":{"field":"hours_per_day"}})
    );
    // Another form is another rule, which the operator of this run activates by itself. The records
    // stay, and so do the address and the people.
    let app = dir.path().join("my tasks");
    projects::fill(&app, "access/task", &["notes=member"]);
    let shown = json!({"key":"demo","version":1,"value":task});
    let deadline = Instant::now() + Duration::from_secs(30);
    let now = || {
        let mut curl = Command::new("curl");
        let out = curl.arg("-q").arg("--config").arg(member.unwrap()).arg(url).output().unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap_or_default()
    };
    // The key of this run lies in its folder, and no program shows it, neither the service nor the
    // commands that activate the form.
    let key = info.owner.with_file_name("root.key");
    let own = fs::read_to_string(&key).unwrap();
    assert_eq!(key.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let digits = own.strip_prefix("dev ").unwrap();
    let ((), [named, listed]) = projects::listed([key.to_str().unwrap(), digits], || {
        while now() != shown {
            assert!(Instant::now() < deadline, "the member does not get the notes: {}", now());
            thread::sleep(Duration::from_millis(100));
        }
    });
    assert!(digits.len() == 64 && named > 0 && listed == 0, "{named} {listed}");
    assert!(service.terminate(), "aivk dev did not exit cleanly on TERM");
    assert!(!info.owner.try_exists().unwrap() && !member.unwrap().try_exists().unwrap() && !key.try_exists().unwrap());
    assert_eq!(
        fs::read_to_string(dir.path().join("readiness"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[test]
#[ignore = "requires Docker and PostgreSQL"]
fn owned_project_starts_two_private_collections_with_separate_quotas() {
    let dir = tempfile::tempdir().unwrap();
    let (mut service, info) = launch(dir.path(), Starter::Owned);
    let first = Some(info.owner.as_path());
    let second = info.second_owner.as_deref();
    let base = &info.url;
    let create = json!({"id":"same","value":{
        "title":"Build shelves","status":"Open","effort":9,"notes":"Private"
    }});
    let a = request(first, "POST", base, Some(&create), 200);
    let path = format!("{base}/{}", a["key"].as_str().unwrap());
    assert_eq!(
        request(second, "GET", base, None, 200),
        json!({"items":[],"next":null})
    );
    assert_eq!(
        request(second, "GET", &path, None, 403),
        json!({"error":"denied"})
    );
    let b = request(second, "POST", base, Some(&create), 200);
    assert_ne!(a["key"], b["key"]);
    let overflow = json!({"id":"overflow","value":create["value"]});
    for (client, receipt) in [(first, a), (second, b)] {
        assert_eq!(
            request(client, "GET", base, None, 200),
            json!({"items":[{"key":receipt["key"],"version":1}],"next":null})
        );
        assert_eq!(request(client, "POST", base, Some(&create), 200), receipt);
        assert_eq!(
            request(client, "POST", base, Some(&overflow), 403),
            json!({"error":"denied"})
        );
    }
    assert!(service.terminate(), "aivk dev did not exit cleanly on TERM");
    assert!(!info.owner.try_exists().unwrap() && !second.unwrap().try_exists().unwrap());
}

#[test]
#[ignore = "requires Docker and PostgreSQL"]
fn fresh_records_project_checks_authorship_and_replays_the_creation_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let (mut service, info) = launch(dir.path(), Starter::Records);
    let owner = Some(info.owner.as_path());
    let editor = info.editor.as_deref();
    let member = info.member.as_deref();
    let url = &info.url;
    let tasks = format!("{url}/tasks");
    let init = json!({"id":"init","version":0,"value":{
        "archived":false,"quota":10,"closes_at":4102444800_i64
    }});
    let denied = json!({"error":"denied"});
    assert_eq!(request(editor, "PUT", url, Some(&init), 403), denied);
    assert_eq!(
        request(owner, "PUT", url, Some(&init), 200),
        json!({"id":"init","commit":true,"key":"demo","version":1})
    );
    let create = json!({"id":"first","input":{"title":"Draft"}});
    assert_eq!(request(member, "POST", &tasks, Some(&create), 403), denied);
    let first = request(editor, "POST", &tasks, Some(&create), 200);
    let key = first["key"].as_str().unwrap();
    assert!(key.parse::<u128>().unwrap() > 0);
    let created = first["created"].as_u64().unwrap();
    assert!(created > 0);
    let receipt = |id: &str, version: u64| {
        json!({"id":id,"commit":true,"key":key,
               "created":created,"position":1,"version":version})
    };
    assert_eq!(first, receipt("first", 1));
    let item = format!("{tasks}/{key}");
    assert_eq!(request(None, "GET", &item, None, 403), denied);
    assert_eq!(request(member, "GET", &item, None, 403), denied);
    let edit = format!("{item}/edit");
    let rename = json!({"id":"edit1","version":1,"input":{"title":"Review"}});
    assert_eq!(request(owner, "POST", &edit, Some(&rename), 403), denied);
    assert_eq!(
        request(editor, "POST", &edit, Some(&rename), 200),
        receipt("edit1", 2)
    );
    let record = |version: u64, approved: bool| {
        json!({"key":key,"created":created,"position":1,"version":version,
               "value":{"title":"Review","approved":approved}})
    };
    assert_eq!(request(editor, "GET", &item, None, 200), record(2, false));
    let approve = format!("{item}/approve");
    let approval = json!({"id":"approve1","version":2,"input":{"confirm":true}});
    assert_eq!(
        request(editor, "POST", &approve, Some(&approval), 403),
        denied
    );
    assert_eq!(
        request(owner, "POST", &approve, Some(&approval), 200),
        receipt("approve1", 3)
    );
    let changed = json!({"id":"first","input":{"title":"Different"}});
    assert_eq!(request(editor, "POST", &tasks, Some(&changed), 403), denied);
    assert_eq!(request(editor, "POST", &tasks, Some(&create), 200), first);
    assert_eq!(request(owner, "GET", &item, None, 200), record(3, true));

    assert!(service.terminate(), "aivk dev did not exit cleanly on TERM");
    for path in [info.owner.as_path(), member.unwrap(), editor.unwrap()] {
        assert!(!path.try_exists().unwrap());
        assert!(!path.parent().unwrap().try_exists().unwrap());
    }
}
