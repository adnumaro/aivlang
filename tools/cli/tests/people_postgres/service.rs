//! A service whose people are in the database: what it answers, and what it does
//! with rows that it did not seal.
use super::rows::{Space, waiting};
use crate::projects;
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const NOBODY: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";

pub(super) fn token(name: &str) -> String {
    hex(name.as_bytes())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) struct App {
    pub(super) space: Space,
    root: TempDir,
    pub(super) key: String,
    /// Another way to the database, for a test that stands between both.
    pub(super) through: Option<u16>,
    /// Where the next host writes what it tells the operator.
    pub(super) told: Option<PathBuf>,
}

pub(super) struct Host(Child, String);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_preview_rechecks_the_format_without_the_activation_lock() {
    let mut app = App::new("owner", "2", &[]);
    let built = Command::new(KIT).arg("build").arg(app.project()).output().unwrap();
    assert!(built.status.success(), "{built:?}");
    let program = fs::read_dir(app.project().join("build")).unwrap()
        .map(|file| file.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "escript")).unwrap();
    let preview = |app: &App, more: &[&str]| {
        Command::new("escript").arg(&program)
            .args(["--people-told", &app.space.ns, "1"]).args(more)
            .env("AIV_TASKS_KEY", &app.key)
            .env("AIV_ADMIN_DATABASE_URL", app.url("deploy"))
            .env("ERL_FLAGS", "+S 1:1 +A 1").output().unwrap()
    };
    assert!(preview(&app, &[]).status.success());
    assert!(!preview(&app, &["0"]).status.success());
    app.space.run("ALTER TABLE $S.contract DROP CONSTRAINT contract_storage_format_1_check;
        UPDATE $S.contract SET storage_format=77;
        ALTER TABLE $S.contract ADD CONSTRAINT contract_storage_format_1_check CHECK (storage_format = 77)");
    assert!(!preview(&app, &[]).status.success());
}

impl App {
    fn placed(share: &str, owned: &str) -> Self {
        let app = Self::empty("tasks");
        let list = ["list=true", &format!("owned={owned}")];
        projects::fill(app.project(), "web/tasks", &list);
        projects::fill(app.project(), "access/task", &[&format!("share.by={share}"), "about.whom=owner"]);
        app
    }

    /// An example with a login and a key of its own, before anything is deployed.
    pub(super) fn empty(example: &str) -> Self {
        Self::on(Space::empty(), example)
    }

    /// The same where the test wants it. An absolute path is a program that is no example.
    pub(super) fn on(space: Space, example: &str) -> Self {
        let root = tempdir().unwrap();
        projects::place(example, root.path());
        let file = root.path().join("aiv.toml");
        let mut config: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
        config["postgres"]["role"] = space.role().into();
        config["encryption"]["key_env"] = "AIV_TASKS_KEY".into();
        // The forms say where a service begins, and an older program names it here too.
        config.remove("entry");
        fs::write(file, toml::to_string(&config).unwrap()).unwrap();
        Self {
            space,
            root,
            key: KEY.into(),
            through: None,
            told: None,
        }
    }

    pub(super) fn new(share: &str, owned: &str, people: &[&str]) -> Self {
        Self::placed(share, owned).deployed(people)
    }

    /// An example after `change` has changed it.
    pub(super) fn of(example: &str, people: &[&str], change: impl FnOnce(&Path)) -> Self {
        let app = Self::empty(example);
        change(app.project());
        app.deployed(people)
    }

    fn deployed(self, people: &[&str]) -> Self {
        let app = self;
        let done = app.ok(&mut app.kit("deploy"), None);
        assert_eq!(done["people"], "database");
        app.activate(0);
        for name in people {
            app.add(name, name);
        }
        app
    }

    pub(super) fn project(&self) -> &Path {
        self.root.path()
    }

    pub(super) fn kit(&self, action: &str) -> Command {
        self.command(&[action])
    }

    pub(super) fn command(&self, action: &[&str]) -> Command {
        let mut command = Command::new(KIT);
        projects::reuse_compiler(&mut command);
        command.args(action).arg(self.project());
        command
            .args(["--postgres", &self.space.ns])
            .env("AIV_TASKS_KEY", &self.key)
            .env("AIV_PRIVATE_TERMS", "none")
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env_remove("AIV_IDENTITY_FILE")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env("AIV_DATABASE_URL", self.url("serve"))
            .env("AIV_ADMIN_DATABASE_URL", self.url("deploy"));
        command
    }

    fn url(&self, kind: &str) -> String {
        let url = self.space.url(kind);
        let Some(port) = self.through else { return url };
        let (login, place) = url.split_once('@').unwrap();
        let (_, db) = place.split_once('/').unwrap();
        format!("{login}@127.0.0.1:{port}/{db}")
    }

    pub(super) fn told(
        &self,
        command: &mut Command,
        input: Option<&str>,
    ) -> (bool, String, String) {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        let _ = pipe.write_all(input.unwrap_or_default().as_bytes());
        drop(pipe);
        let out = child.wait_with_output().unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        (out.status.success(), text(out.stdout), text(out.stderr))
    }

    pub(super) fn ok(&self, command: &mut Command, input: Option<&str>) -> Value {
        let (ok, out, err) = self.told(command, input);
        assert!(ok, "{err}");
        serde_json::from_str(&out).unwrap()
    }

    pub(super) fn refused(&self, command: &mut Command, code: &str, part: &str) {
        let (ok, out, err) = self.told(command, None);
        assert!(!ok && out.is_empty(), "{out}");
        assert!(err.contains(code) && err.contains(part), "{err}");
    }

    pub(super) fn activate(&self, expect: u32) {
        let done = self.ok(
            self.kit("grants").args(["--expect", &expect.to_string()]),
            None,
        );
        assert_eq!(
            done,
            json!({"ok":true,"namespace":self.space.ns,"epoch":expect + 1,"enabled":true})
        );
    }

    pub(super) fn add(&self, person: &str, secret: &str) {
        let digest = hex(token(secret).as_bytes());
        let done = self.ok(&mut self.command(&["people", "add", person]), Some(&digest));
        assert_eq!(done["added"], 1);
    }

    pub(super) fn serve(&self) -> Host {
        self.serve_with(&[])
    }

    fn serve_with(&self, more: &[&str]) -> Host {
        self.launch(self.kit("serve"), more)
    }

    pub(super) fn launch(&self, mut command: Command, more: &[&str]) -> Host {
        command
            .args(["--port", "0"])
            .args(more)
            .stdin(Stdio::null())
            .stderr(self.told.as_ref().map_or(Stdio::inherit(), |path| fs::File::create(path).unwrap().into()));
        let scheme = if more.contains(&"--https") { "https://" } else { "http://" };
        let (child, line) = crate::startup::spawn(&mut command).wait(scheme);
        let address = line.trim().split_once("://").expect("an address").1;
        let address = address.trim_end_matches('/').to_owned();
        Host(child, address)
    }

    pub(super) fn schema(&self) -> String {
        format!("aiv_tx_{}", self.space.ns)
    }
}

impl Host {
    pub(super) fn address(&self) -> &str {
        &self.1
    }

    pub(super) fn ask(&self, name: &str, method: &str, path: &str, body: &Value) -> (u16, Value) {
        self.to(name, method, &format!("/tasks{path}"), body)
    }

    /// The same for any address of the service.
    pub(super) fn to(&self, name: &str, method: &str, path: &str, body: &Value) -> (u16, Value) {
        let secret = if name == "nobody" {
            NOBODY.into()
        } else {
            token(name)
        };
        let mut socket = TcpStream::connect(&self.1).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(9)))
            .unwrap();
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n", self.1);
        // Without a name it is a visitor, who has no token at all.
        if !name.is_empty() {
            head += &format!("Authorization: Bearer {secret}\r\n");
        }
        if !body.is_empty() {
            head += &format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            );
        }
        write!(socket, "{head}\r\n{body}").unwrap();
        let mut answer = String::new();
        socket.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let code = head.split(' ').nth(1).unwrap().parse().unwrap();
        (code, serde_json::from_str(body).unwrap())
    }

    pub(super) fn get(&self, name: &str, path: &str) -> Value {
        let (code, value) = self.ask(name, "GET", path, &Value::Null);
        assert_eq!(code, 200, "{name} {path}");
        value
    }

    pub(super) fn denied(&self, name: &str, method: &str, path: &str, body: &Value) {
        let answer = self.ask(name, method, path, body);
        assert_eq!(
            answer,
            (403, json!({"error":"denied"})),
            "{name} {method} {path} {body}"
        );
    }

    pub(super) fn create(&self, name: &str, id: &str) -> String {
        let (code, value) = self.ask(name, "POST", "", &creation(id));
        assert_eq!(code, 200, "{name} {id}");
        let key = value["key"].as_str().unwrap().to_owned();
        assert_eq!(value, json!({"commit":true,"id":id,"key":key,"version":1}));
        key
    }

    pub(super) fn share(&self, name: &str, key: &str, person: &str, role: &str) {
        let body = json!({"person":person,"role":role});
        let answer = self.ask(name, "POST", &format!("/{key}/people"), &body);
        assert_eq!(
            answer,
            (200, json!({"key":key,"person":person,"role":role}))
        );
    }

    pub(super) fn keys(&self, name: &str) -> Vec<String> {
        let page = self.get(name, "");
        let items = page["items"].as_array().unwrap();
        items
            .iter()
            .map(|item| item["key"].as_str().unwrap().into())
            .collect()
    }
}

pub(super) fn creation(id: &str) -> Value {
    json!({"id":id,"value":{"title":format!("Task {id}"),"status":"Open","effort":9,"notes":"Mine"}})
}

pub(super) fn done(id: &str, of: &str) -> Value {
    json!({"id":id,"version":1,"value":{"title":format!("Task {of}"),"status":"Done","effort":9,"notes":"Mine"}})
}

/// The listener reads its private files as the user that runs it. With a directory of people
/// somebody has asked for that user before, and here nobody has.
#[test]
fn a_service_with_people_in_the_database_has_a_certificate() {
    let app = App::new("none", "2", &["alice"]);
    let keys = tempdir().unwrap();
    let config = projects::certificate(keys.path());
    let host = app.serve_with(&["--https", config.to_str().unwrap()]);
    let ask = |secret: &str| {
        let out = Command::new("curl")
            .args(["-q", "--silent", "--show-error", "--noproxy", "*", "--max-time", "10"])
            .arg("--cacert")
            .arg(config.with_file_name("cert.pem"))
            .args(["--header", &format!("Authorization: Bearer {secret}")])
            .arg(format!("https://{}/tasks", host.1))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    assert_eq!(ask(&token("alice")), json!({"items":[],"next":null}));
    assert_eq!(ask(NOBODY), json!({"error":"denied"}));
}

/// Somebody changes the rule so that it decides by the notes, which only the owner of a task reads.
/// No author has touched a form, and the service waits as after `notes=member`.
#[test]
fn a_program_that_tells_somebody_more_waits_for_an_activation() {
    let app = App::new("owner", "2", &["alice"]);
    let host = app.serve();
    let path = format!("/{}", host.create("alice", "one"));
    drop(host);
    projects::edit(app.project(), "src/task.aivl", "next == Task(..old, status: Done)", "old.notes == \"paid\"");
    let line = "learns/task notes.task.main=editors (one yes or no), members (one yes or no)";
    let (ok, out, err) = app.told(&mut app.kit("deploy"), None);
    assert!(ok && err.contains(&format!("runs aivk grants decides about it.\n  + {line}\n")), "{err}");
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["ok"], true);
    let host = app.serve();
    host.denied("alice", "GET", &path, &Value::Null);
    // Whoever activates the forms reads it once more, because they decide about it.
    let (ok, out, err) = app.told(&mut app.kit("grants"), None);
    assert!(ok && out.contains(&format!("{line}\nNothing has changed yet. ")), "{out}{err}");
    host.denied("alice", "GET", &path, &Value::Null);
    app.activate(1);
    assert_eq!(host.get("alice", &path)["version"], 1);
    // The database says afterwards since when the program tells it.
    let (ok, told, err) = app.told(app.kit("grants").arg("--history"), None);
    assert!(ok && told.contains(&format!(" · No approval was asked for.\n  + {line}\n")), "{told}{err}");
}

#[test]
fn a_person_creates_reads_writes_and_shares_a_record() {
    let app = App::new("owner", "5", &["alice", "bob"]);
    let host = app.serve();
    assert_eq!(host.get("alice", ""), json!({"items":[],"next":null}));
    let key = host.create("alice", "one");
    assert_eq!(host.create("alice", "one"), key);
    assert_ne!(host.create("bob", "one"), key);
    let path = format!("/{key}");
    let people = format!("/{key}/people");
    assert_eq!(
        host.get("alice", &path),
        json!({"key":key,"version":1,"value":creation("one")["value"]})
    );
    assert_eq!(
        host.get("alice", ""),
        json!({"items":[{"key":key,"version":1}],"next":null})
    );
    // The same refusal for a stranger, an unknown token and a record that is not there.
    let missing = format!("/{}", key.replace(['a', '1'], "0"));
    for (name, path) in [("bob", &path), ("nobody", &path), ("alice", &missing)] {
        host.denied(name, "GET", path, &Value::Null);
    }
    host.denied("nobody", "GET", "", &Value::Null);
    host.denied("nobody", "POST", "", &creation("two"));
    let mut bad = creation("bad");
    bad["value"]["title"] = json!("");
    host.denied("alice", "POST", "", &bad);

    // Sharing gives the fields of the role and no right to write or to share.
    host.share("alice", &key, "bob", "member");
    let seen = host.get("bob", &path);
    assert_eq!(seen["value"].get("notes"), None);
    assert_eq!(seen["value"]["title"], "Task one");
    assert_eq!(host.keys("bob").len(), 2);
    host.denied("bob", "PUT", &path, &done("take", "one"));
    host.denied("bob", "GET", &people, &Value::Null);
    host.denied(
        "bob",
        "POST",
        &people,
        &json!({"person":"carol","role":"member"}),
    );
    host.denied(
        "bob",
        "POST",
        &people,
        &json!({"person":"bob","role":"editor"}),
    );
    // Nobody learns which names the service knows, and a grant can come first.
    host.share("alice", &key, "carol", "editor");
    host.share("alice", &key, "dora", "none");
    app.add("carol", "carol");
    assert_eq!(host.get("carol", &path)["version"], 1);
    let mut all = host.get("alice", &people);
    let items = all["items"].as_array_mut().unwrap();
    items.sort_by_key(|item| item["person"].to_string());
    assert_eq!(
        all,
        json!({"items":[{"person":"alice","role":"owner"},{"person":"bob","role":"member"},
            {"person":"carol","role":"editor"}],"next":null})
    );
    // One page after the other gives each person once.
    let mut after = String::new();
    let mut found = Vec::new();
    loop {
        let page = host.get("alice", &format!("{people}?limit=1{after}"));
        found.push(page["items"][0]["person"].as_str().unwrap().to_owned());
        let Some(next) = page["next"].as_str() else {
            break;
        };
        after = format!("&after={next}");
    }
    found.sort();
    assert_eq!(found, ["alice", "bob", "carol"]);
    for body in [
        json!({"person":"bob","role":"owner"}),
        json!({"person":"bob"}),
        json!({"person":"not a name","role":"member"}),
        json!({"person":"bob","role":"member","more":1}),
    ] {
        assert_eq!(host.ask("alice", "POST", &people, &body).0, 400, "{body}");
    }
    host.denied(
        "alice",
        "POST",
        &people,
        &json!({"person":"alice","role":"none"}),
    );
    assert_eq!(host.ask("alice", "PUT", &people, &json!({"a":1})).0, 405);

    // A write, its repetition and a number that is not the next one.
    let receipt = json!({"commit":true,"id":"end","key":key,"version":2});
    for _ in 0..2 {
        assert_eq!(
            host.ask("alice", "PUT", &path, &done("end", "one")),
            (200, receipt.clone())
        );
    }
    host.denied("alice", "PUT", &path, &done("late", "one"));
    let mut other = done("end", "one");
    other["value"]["notes"] = json!("Other");
    host.denied("alice", "PUT", &path, &other);
    let (code, answer) = host.ask(
        "bob",
        "POST",
        &format!("{path}/estimate"),
        &json!({"hours_per_day":4}),
    );
    assert_eq!((code, &answer["value"]["completed"]), (200, &json!(true)));

    host.share("alice", &key, "bob", "none");
    host.denied("bob", "GET", &path, &Value::Null);
    host.denied(
        "bob",
        "POST",
        &format!("{path}/estimate"),
        &json!({"hours_per_day":4}),
    );
    assert_eq!(host.keys("bob").len(), 1);
    let report = app.ok(
        app.kit("audit").args(["--json", "--deep", "--active"]),
        None,
    );
    assert_eq!(report["people"], "database");
    assert_eq!(report["active_forms_match"], true);
    assert_eq!(report["history_rows"], 3);
}

#[test]
fn a_list_goes_on_after_a_revocation_and_its_position_tells_nothing() {
    let app = App::new("owner", "9", &["alice", "bob"]);
    let host = app.serve();
    let keys: Vec<_> = (0..5)
        .map(|n| host.create("alice", &n.to_string()))
        .collect();
    for key in &keys {
        host.share("alice", key, "bob", "member");
    }
    let page = host.get("bob", "?limit=2");
    let own = |page: &Value| -> Vec<String> {
        let items = page["items"].as_array().unwrap();
        items
            .iter()
            .map(|item| item["key"].as_str().unwrap().into())
            .collect()
    };
    assert_eq!(own(&page), keys[..2]);
    let next = page["next"].as_str().unwrap();
    assert!(next.len() == 67 && !keys.iter().any(|key| next == key));
    // The same place has the same words, so a browser can keep a page with a link to it.
    assert_eq!(host.get("bob", "?limit=2")["next"], next);
    assert_ne!(host.get("alice", "?limit=2")["next"], next);
    // The record at the end of the page is not Bob's any more.
    host.share("alice", &keys[1], "bob", "none");
    let page = host.get("bob", &format!("?limit=2&after={next}"));
    assert_eq!(own(&page), keys[2..4]);
    let page = host.get("bob", &format!("?after={}", page["next"].as_str().unwrap()));
    assert_eq!(
        (own(&page), &page["next"]),
        (keys[4..].to_vec(), &Value::Null)
    );
    let broken = format!("{}{}", &next[..66], if next.ends_with('A') { "E" } else { "A" });
    // Somebody with the list learns that the position is unknown, and nobody else does.
    for after in [&keys[0], "abc", &broken] {
        let path = format!("?after={after}");
        let unknown = (400, json!({"error":"position"}));
        assert_eq!(host.ask("bob", "GET", &path, &Value::Null), unknown);
        host.denied("nobody", "GET", &path, &Value::Null);
    }
}

#[test]
fn a_row_with_a_foreign_seal_is_no_row() {
    let mut app = App::new("editor", "9", &["alice", "bob", "eve"]);
    let host = app.serve();
    let (first, second) = (host.create("alice", "one"), host.create("alice", "two"));
    host.share("alice", &first, "eve", "member");
    let eve = host.create("eve", "own");
    let deny = |name: &str| {
        host.denied(name, "GET", &format!("/{second}"), &Value::Null);
        host.denied(
            name,
            "POST",
            &format!("/{second}/people"),
            &json!({"person":"bob","role":"member"}),
        );
    };
    // Alice's row under the name of Eve, and Eve's own seal on another record.
    for sealed in [
        "(SELECT sealed FROM $S.grants WHERE entity_key = r.entity_key AND role = 3)",
        "(SELECT sealed FROM $S.grants WHERE person = e.person AND role = 3)",
        "decode('01' || repeat('ab', 127), 'hex')",
    ] {
        app.space.run(&format!(
            "WITH e AS (SELECT person FROM $S.grants WHERE role = 1),
                  r AS (SELECT entity_key FROM $S.grants g WHERE role = 3
                        AND NOT EXISTS (SELECT FROM $S.grants h, e WHERE h.entity_key = g.entity_key AND h.person = e.person))
             INSERT INTO $S.grants (entity_key, person, kind, parent, role, seq, sealed)
             SELECT r.entity_key, e.person, (SELECT min(kind) FROM $S.kinds), '', 2, 1000, {sealed} FROM e, r"
        ));
        deny("eve");
        let mut keys = host.keys("eve");
        keys.sort();
        let mut own = vec![first.clone(), eve.clone()];
        own.sort();
        assert_eq!(keys, own);
        app.refused(
            app.kit("audit").arg("--deep"),
            "P404",
            "grants WHERE entity_key",
        );
        app.space.run("DELETE FROM $S.grants WHERE seq = 1000");
    }
    // A higher number in the own row does not make Eve an editor.
    app.space
        .run("UPDATE $S.grants SET role = 2 WHERE role = 1");
    host.denied("eve", "GET", &format!("/{first}"), &Value::Null);
    app.space
        .run("UPDATE $S.grants SET role = 1 WHERE role = 2");
    assert_eq!(host.get("eve", &format!("/{first}"))["version"], 1);
    // Eve's token on the person of Alice opens nothing, with either seal.
    let alice = "(SELECT person FROM $S.grants WHERE role = 3 GROUP BY person HAVING count(*) = 2)";
    let mine = "(SELECT person FROM $S.grants WHERE role = 1)";
    app.space.run(&format!(
        "CREATE TABLE $S.kept AS SELECT * FROM $S.tokens;
         UPDATE $S.tokens SET person = {alice} WHERE person = {mine}"
    ));
    host.denied("eve", "GET", &format!("/{second}"), &Value::Null);
    host.denied("eve", "POST", "", &creation("as-alice"));
    host.denied(
        "eve",
        "POST",
        &format!("/{second}/people"),
        &json!({"person":"eve","role":"editor"}),
    );
    app.space.run(&format!(
        "UPDATE $S.tokens SET sealed = (SELECT sealed FROM $S.kept WHERE person = {alice})"
    ));
    host.denied("eve", "GET", &format!("/{second}"), &Value::Null);
}

#[test]
fn a_waiting_request_gets_the_answer_of_the_closed_service() {
    let mut app = App::new("owner", "5", &["alice"]);
    let host = app.serve();
    let key = host.create("alice", "one");
    let schema = app.schema();
    let mut blocker =
        Client::connect(&std::env::var("AIV_TEST_DATABASE_URL").unwrap(), NoTls).unwrap();
    let mut change = blocker.transaction().unwrap();
    let lock = format!("LOCK TABLE {schema}.contract IN ACCESS EXCLUSIVE MODE");
    change.batch_execute(&lock).unwrap();
    thread::scope(|scope| {
        let read = scope.spawn(|| host.denied("alice", "GET", &format!("/{key}"), &Value::Null));
        let write =
            scope.spawn(|| host.denied("alice", "PUT", &format!("/{key}"), &done("end", "one")));
        waiting(&mut app.space, 2);
        change
            .batch_execute(&format!("UPDATE {schema}.contract SET grant_digest = ''"))
            .unwrap();
        change.commit().unwrap();
        read.join().unwrap();
        write.join().unwrap();
    });
    let rows = "SELECT count(*) FROM $S.ledger";
    assert_eq!(app.space.one::<i64>(rows), 1);
    app.activate(1);
    assert_eq!(host.get("alice", &format!("/{key}"))["version"], 1);

    // Behind a lock that stays, PostgreSQL ends the statement, and what it asked for
    // does not happen later.
    let mut change = blocker.transaction().unwrap();
    change.batch_execute(&lock).unwrap();
    host.denied("alice", "PUT", &format!("/{key}"), &done("end", "one"));
    change.commit().unwrap();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(app.space.one::<i64>(rows), 1);
    assert_eq!(
        host.ask("alice", "PUT", &format!("/{key}"), &done("end", "one"))
            .0,
        200
    );

    // The operator closes everything with the same command as before.
    let closed = app.ok(app.kit("grants").args(["--expect", "2", "--disable"]), None);
    assert_eq!(closed["enabled"], false);
    host.denied("alice", "GET", "", &Value::Null);
    // Another form is another service until somebody activates it.
    projects::fill(app.project(), "access/task", &["share.by=editor"]);
    app.activate(3);
    host.denied("alice", "GET", "", &Value::Null);
    drop(host);
    assert_eq!(app.serve().keys("alice"), [key]);
}

#[test]
fn the_same_request_at_once_has_one_receipt() {
    let mut app = App::new("none", "5", &["alice"]);
    let host = app.serve();
    let schema = app.schema();
    let mut blocker =
        Client::connect(&std::env::var("AIV_TEST_DATABASE_URL").unwrap(), NoTls).unwrap();
    let mut together = |app: &mut App, send: &(dyn Fn() -> (u16, Value) + Sync)| {
        let mut hold = blocker.transaction().unwrap();
        hold.batch_execute(&format!("LOCK TABLE {schema}.ledger IN SHARE MODE"))
            .unwrap();
        thread::scope(|scope| {
            let both = [scope.spawn(send), scope.spawn(send)];
            waiting(&mut app.space, 2);
            hold.commit().unwrap();
            let [a, b] = both.map(|one| one.join().unwrap());
            assert_eq!((a.0, &a), (200, &b));
            a.1["key"].as_str().unwrap().to_owned()
        })
    };
    let key = together(&mut app, &|| {
        host.ask("alice", "POST", "", &creation("one"))
    });
    let path = format!("/{key}");
    together(&mut app, &|| {
        host.ask("alice", "PUT", &path, &done("end", "one"))
    });
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.ledger"), 2);
    assert_eq!(app.space.one::<i32>("SELECT owned FROM $S.people"), 1);
    // Without share.by nobody sees who has a record or shares it.
    host.denied("alice", "GET", &format!("{path}/people"), &Value::Null);
    let body = json!({"person":"bob","role":"member"});
    host.denied("alice", "POST", &format!("{path}/people"), &body);
}

#[test]
fn a_person_can_own_more_records_than_the_file_allows() {
    let mut app = App::new("none", "65", &["alice"]);
    let host = app.serve();
    for n in 0..65 {
        host.create("alice", &n.to_string());
    }
    host.denied("alice", "POST", "", &creation("more"));
    // At the limit a repetition still has its receipt.
    host.create("alice", "3");
    drop(host);
    // The operator raises the limit without another namespace.
    projects::fill(app.project(), "web/tasks", &["owned=1000000"]);
    app.activate(1);
    let host = app.serve();
    host.create("alice", "more");
    assert_eq!(app.space.one::<i32>("SELECT owned FROM $S.people"), 66);
    // No seal covers that count. Whoever writes the table takes all room from Alice or gives her more,
    // and the audit does not notice.
    app.space.run("UPDATE $S.people SET owned = 1000000");
    host.denied("alice", "POST", "", &creation("none"));
    app.space.run("UPDATE $S.people SET owned = 0");
    host.create("alice", "room");
    app.ok(app.kit("audit").args(["--deep", "--json"]), None);
}

#[test]
fn an_operator_changes_the_tokens_of_a_person() {
    let app = App::new("none", "5", &["alice"]);
    let host = app.serve();
    let key = host.create("alice", "one");
    app.add("alice", "second");
    assert_eq!(host.keys("second"), [key.as_str()]);
    let digest = hex(token("alice").as_bytes());
    let line = format!("{digest}  -\n");
    let taken = &mut app.command(&["people", "add", "bob"]);
    let (ok, _, err) = app.told(taken, Some(&line));
    assert!(
        !ok && err.contains("P430") && err.contains("Another person has this token"),
        "{err}"
    );
    let one = &mut app.command(&["people", "remove", "alice"]);
    assert_eq!(app.ok(one.arg("--one-token"), Some(&line))["removed"], 1);
    host.denied("alice", "GET", "", &Value::Null);
    // The same request with another token of the person is the same request.
    assert_eq!(host.create("second", "one"), key);
    let all = &mut app.command(&["people", "remove", "alice"]);
    assert_eq!(app.ok(all, None)["removed"], 1);
    host.denied("second", "GET", "", &Value::Null);
    // The person is still there without a token, and so are the records.
    app.add("alice", "third");
    assert_eq!(host.keys("third"), [key.as_str()]);
    // Nothing to remove is a failure, so that nobody believes that a token is gone.
    for (name, options) in [("alcie", &[][..]), ("alice", &["--one-token"])] {
        let remove = &mut app.command(&["people", "remove", name]);
        let (ok, out, err) = app.told(remove.args(options), Some(&line));
        assert!(
            !ok && out.is_empty() && err.contains("P430 · Nothing was removed"),
            "{err}"
        );
    }
    for input in ["", "secret", &digest.to_uppercase(), &digest[1..]] {
        let (ok, out, err) = app.told(&mut app.command(&["people", "add", "bob"]), Some(input));
        assert!(!ok && out.is_empty() && err.contains("SHA-256"), "{err}");
    }
}

#[test]
fn a_namespace_never_mixes_the_file_and_the_rows() {
    // The forms say where the people are. Without records of their own they stand in a file.
    let file = App::placed("none", "none");
    file.ok(&mut file.kit("deploy"), None);
    file.refused(&mut file.command(&["people", "remove", "bob"]), "P430", "stand in the file of the operator");
    projects::fill(file.project(), "access/task", &["share.by=owner", "about.whom=owner"]);
    file.refused(&mut file.kit("deploy"), "P407", "Choose a new namespace");
    file.refused(file.kit("grants").args(["--expect", "0"]), "P407", "Choose a new namespace");

    let rows = App::new("none", "5", &["alice"]);
    projects::fill(rows.project(), "web/tasks", &["owned=none"]);
    rows.refused(&mut rows.kit("deploy"), "P407", "Choose a new namespace");
    projects::fill(rows.project(), "web/tasks", &["owned=5"]);
    let previous: PathBuf = rows.project().join("aiv.toml");
    // A file beside the rows would say something that nobody reads.
    let mut serve = rows.kit("serve");
    serve.args(["--port", "0"]).env("AIV_IDENTITY_FILE", &previous);
    rows.refused(&mut serve, "P430", "a file that nobody would read");
}

fn locked(schema: &str, table: &str, row: &str) -> (Client, String) {
    let url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
    let client = Client::connect(&url, NoTls).unwrap();
    let sql = format!("SELECT 1 FROM {schema}.{table} WHERE {row} FOR UPDATE");
    (client, sql)
}

#[test]
fn nothing_commits_after_the_service_has_refused() {
    let mut app = App::new("owner", "5", &["alice", "bob"]);
    let host = app.serve();
    let key = host.create("alice", "one");
    host.share("alice", &key, "bob", "member");
    let (schema, people) = (app.schema(), format!("/{key}/people"));
    let state = "SELECT string_agg(role::text, ',' ORDER BY seq) FROM $S.grants";
    // Two waits of 1.1 seconds. Each is shorter than the limit, and both are not.
    let owner = "person = (SELECT person FROM $S.grants WHERE role = 3)".replace("$S", &schema);
    let (mut first, token) = locked(&schema, "tokens", &owner);
    let (mut second, grant) = locked(&schema, "grants", "role = 1");
    let mut first = first.transaction().unwrap();
    let mut second = second.transaction().unwrap();
    first.execute(&token, &[]).unwrap();
    second.execute(&grant, &[]).unwrap();
    thread::scope(|scope| {
        let start = Instant::now();
        let body = json!({"person":"bob","role":"editor"});
        let (host, people) = (&host, &people);
        let asked = scope.spawn(move || {
            host.denied("alice", "POST", people, &body);
            start.elapsed()
        });
        waiting(&mut app.space, 1);
        thread::sleep(Duration::from_millis(1100));
        first.commit().unwrap();
        waiting(&mut app.space, 1);
        let took = asked.join().unwrap();
        assert!(took > Duration::from_millis(1400), "{took:?}");
        assert!(took < Duration::from_millis(3500), "{took:?}");
    });
    waiting(&mut app.space, 0);
    second.commit().unwrap();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(app.space.one::<String>(state), "3,1");
    host.share("alice", &key, "bob", "editor");
    assert_eq!(app.space.one::<String>(state), "3,2");
}

#[test]
fn a_request_that_waited_for_a_connection_is_not_sent_too_late() {
    let mut app = App::new("none", "50", &["alice"]);
    let host = app.serve();
    host.create("alice", "first");
    let (mut blocker, token) = locked(&app.schema(), "tokens", "true");
    let mut hold = blocker.transaction().unwrap();
    hold.execute(&token, &[]).unwrap();
    // Each creation waits for the row of the token until PostgreSQL ends it. With four
    // connections the last of them get one after 4.5 of their 5 seconds. Sent then,
    // they would still wait when the lock goes, and commit after their refusal.
    thread::scope(|scope| {
        let host = &host;
        for n in 0..16 {
            scope.spawn(move || host.denied("alice", "POST", "", &creation(&format!("n{n}"))));
        }
        thread::sleep(Duration::from_millis(5400));
        hold.commit().unwrap();
    });
    thread::sleep(Duration::from_millis(1000));
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.ledger"), 1);
    host.create("alice", "n1");
}

#[test]
fn the_rules_come_from_the_forms_and_not_from_the_table() {
    let mut app = App::new("owner", "1", &["alice", "bob"]);
    let host = app.serve();
    let key = host.create("alice", "one");
    host.share("alice", &key, "bob", "editor");
    let give = json!({"person":"eve","role":"member"});
    for (change, back) in [
        ("share = 'editor'", "share = 'owner'"),
        ("owned = 9", "owned = 1"),
    ] {
        app.space.run(&format!("UPDATE $S.kinds SET {change}"));
        host.denied("bob", "POST", &format!("/{key}/people"), &give);
        host.denied("alice", "POST", &format!("/{key}/people"), &give);
        host.denied("alice", "POST", "", &creation("two"));
        app.refused(&mut app.kit("audit"), "P404", "something else about a kind of record");
        app.space.run(&format!("UPDATE $S.kinds SET {back}"));
        assert_eq!(host.keys("bob"), [key.as_str()]);
    }
    app.ok(app.kit("audit").arg("--json"), None);
}

#[test]
fn a_person_leaves_a_record_whatever_the_form_says() {
    let app = App::new("owner", "5", &["alice", "bob", "carol"]);
    let host = app.serve();
    let key = host.create("alice", "one");
    host.share("alice", &key, "bob", "editor");
    host.share("alice", &key, "carol", "member");
    host.share("bob", &key, "bob", "none");
    assert!(host.keys("bob").is_empty());
    let people = format!("/{key}/people");
    let leave = |name: &str| json!({"person":name,"role":"none"});
    host.denied("bob", "POST", &people, &leave("bob"));
    host.denied("alice", "POST", &people, &leave("alice"));
    host.denied("carol", "POST", &people, &leave("alice"));
    drop(host);
    projects::fill(app.project(), "access/task", &["share.by=none"]);
    app.activate(1);
    let host = app.serve();
    assert_eq!(host.keys("carol"), [key.as_str()]);
    host.share("carol", &key, "carol", "none");
    assert!(host.keys("carol").is_empty());
}

/// The same pages when the people are in the database: whoever creates a record owns it, and a
/// person who gets a role sees what the form gives to that role.
/// With a certificate the cookie is for this host alone and never travels without it.
#[test]
fn a_browser_signs_in_with_a_certificate() {
    let app = App::placed("owner", "30");
    projects::desk(app.project());
    app.ok(&mut app.kit("deploy"), None);
    app.activate(0);
    app.add("alice", "alice");
    let keys = tempdir().unwrap();
    let config = projects::certificate(keys.path());
    let host = app.serve_with(&["--https", config.to_str().unwrap()]);
    let jar = keys.path().join("jar");
    let ask = |path: &str, more: &[&str]| {
        let out = Command::new("curl")
            .args(["-q", "--silent", "--show-error", "--noproxy", "*", "--max-time", "10", "--include", "--http1.1"])
            .arg("--cacert")
            .arg(config.with_file_name("cert.pem"))
            .arg("--cookie-jar").arg(&jar).arg("--cookie").arg(&jar)
            .args(more)
            .arg(format!("https://{}{path}", host.1))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    assert!(ask("/desk/", &[]).starts_with("HTTP/1.1 401 "));
    let refused = ask("/aiv/session", &["--data", &format!("token={NOBODY}")]);
    assert!(refused.starts_with("HTTP/1.1 401 ") && !refused.contains("Set-Cookie"), "{refused}");
    let form = format!("token={}&Back=%2Fdesk%2F", token("alice"));
    let moved = ask("/aiv/session", &["--data", &form]);
    assert!(moved.starts_with("HTTP/1.1 303 "), "{moved}");
    assert_eq!(projects::header(&moved, "Location"), "/desk/");
    let set = projects::header(&moved, "Set-Cookie");
    assert!(set.starts_with("__Host-aiv-session=") && set.ends_with("; Path=/; Max-Age=43200; HttpOnly; SameSite=Lax; Secure"), "{set}");
    let list = ask("/desk/", &[]);
    assert!(list.starts_with("HTTP/1.1 200 ") && list.contains("<h1>Tasks</h1>"), "{list}");
    assert!(ask("/tasks", &[]).starts_with("HTTP/1.1 403 "));
    assert!(ask("/aiv/session/end", &["--data", ""]).starts_with("HTTP/1.1 303 "));
    assert!(ask("/desk/", &[]).starts_with("HTTP/1.1 401 "));
    // Without the token there is no session, whatever the cookie says.
    ask("/aiv/session", &["--data", &form]);
    assert!(ask("/desk/", &[]).starts_with("HTTP/1.1 200 "));
    // Behind a proxy that has the certificate the cookie is the same, and only a form of the
    // name that people use signs somebody in.
    let file = config.with_file_name("proxy.json");
    std::fs::write(&file, r#"{"host":"desk.example"}"#).unwrap();
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut command = app.kit("serve");
    command.args(["--port", &port.to_string(), "--https"]).arg(&file).stdin(Stdio::null());
    let (mut behind, line) = crate::startup::spawn(&mut command).wait("https://desk.example/\n");
    assert_eq!(line, "https://desk.example/\n");
    let send = |origin: &str| {
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(socket, "POST /aiv/session HTTP/1.1\r\nHost: desk.example\r\nOrigin: {origin}\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{form}", form.len()).unwrap();
        let mut answer = String::new();
        socket.read_to_string(&mut answer).unwrap();
        answer
    };
    let moved = send("https://desk.example");
    let set = projects::header(&moved, "Set-Cookie");
    assert!(moved.starts_with("HTTP/1.1 303 ") && set.starts_with("__Host-aiv-session=") && set.ends_with("; Secure"), "{moved}");
    assert!(send("http://desk.example").starts_with("HTTP/1.1 400 "));
    behind.kill().unwrap();
    behind.wait().unwrap();
    app.ok(&mut app.command(&["people", "remove", "alice"]), None);
    assert!(ask("/desk/", &[]).starts_with("HTTP/1.1 401 "));
}

/// The acts of a page have the rights that the rows of the people give at that moment.
#[test]
fn a_form_changes_a_record_by_the_rights_of_now() {
    let app = App::placed("owner", "2");
    projects::adding(app.project());
    app.ok(&mut app.kit("deploy"), None);
    app.activate(0);
    for name in ["alice", "bob"] {
        app.add(name, name);
    }
    let host = app.serve();
    let see = |name: &str, path: &str| projects::page(&host.1, &token(name), path, "").2;
    let send = |name: &str, path: &str, body: &str| {
        let (code, head, main) = projects::ask(&host.1, &token(name), "POST", path, "Content-Type: application/x-www-form-urlencoded\r\n", body);
        (code, if code == 303 { projects::header(&head, "Location").to_owned() } else { main })
    };
    let adding = |title: &str| projects::sending(&see("alice", "/"), "add", &[("title", title)]);
    let first = adding("One");
    let (code, place) = send("alice", "/", &first);
    assert_eq!(code, 303, "{place}");
    assert_eq!(send("alice", "/", &first), (303, place.clone()));
    let (code, main) = send("alice", "/", &first.replace("One", "Two"));
    assert!(code == 409 && main.contains("Nothing here has this form already."), "{main}");
    assert_eq!(send("bob", "/", &first).0, 409);
    assert_eq!(send("alice", "/", &adding("Two")).0, 303);
    assert_eq!(send("alice", "/", &adding("Three")).0, 422);
    let form = |name: &str, act: &str, title: &str| projects::sending(&see(name, &place), act, &[("title", title)]);
    let old = form("alice", "rename", "Late");
    let mine = form("alice", "rename", "Mine");
    assert_eq!(send("bob", &place, &mine).0, 404);
    for _ in 0..2 {
        assert_eq!(send("alice", &place, &mine), (303, place.clone()));
    }
    let (code, main) = send("alice", &place, &old);
    assert!(code == 409 && main.contains("value=\"Late\"") && main.contains("<h1>Mine</h1>"), "{main}");
    let (code, main) = send("alice", &place, &mine.replace("Mine", "Other"));
    assert!(code == 409 && main.contains("This task has this form already."), "{main}");
    let (code, main) = send("alice", &place, &form("alice", "rename", "taken"));
    assert!(code == 422 && main.contains("This title is taken."), "{main}");
    // Bob reads the task and may not change it, so he gets no form. What he may add is his own.
    let key = place.split('/').nth(2).unwrap();
    host.share("alice", key, "bob", "member");
    assert!(see("bob", &place).starts_with("<h1>Mine</h1>") && !see("bob", &place).contains("<form"), "{}", see("bob", &place));
    assert_eq!([see("bob", "/desk/"), see("alice", "/desk/")].map(|main| main.matches("<form").count()), [0, 2]);
    assert_eq!((see("bob", "/").matches("<form").count(), projects::page(&host.1, NOBODY, "/", "").2.matches("<form").count()), (2, 1));
    assert_eq!(send("bob", &place, &mine).0, 409);
    // Two forms of the same version at once: one is done.
    let two = ["A", "B", "C"].map(|title| form("alice", "rename", title));
    let codes = std::thread::scope(|scope| two.each_ref().map(|body| scope.spawn(|| send("alice", &place, body).0)).map(|one| one.join().unwrap()));
    assert_eq!(codes.iter().filter(|code| **code == 303).count(), 1, "{codes:?}");
    assert_eq!(codes.iter().filter(|code| **code == 409).count(), 2, "{codes:?}");
    assert!(see("alice", &place).contains("<p>Version 3, Mine</p>"));
    app.ok(&mut app.command(&["people", "remove", "alice"]), None);
    assert_eq!(send("alice", &place, &mine).0, 401);
}

#[test]
fn pages_show_what_is_public_to_everybody() {
    let app = App::placed("owner", "30");
    projects::public(app.project());
    app.ok(&mut app.kit("deploy"), None);
    app.activate(0);
    for name in ["alice", "bob"] {
        app.add(name, name);
    }
    let host = app.serve();
    let get = |token: &str, path: &str| {
        let (code, _, main) = projects::page(&host.1, token, path, "");
        (code, main)
    };
    let key = host.create("alice", "n");
    let one = format!("/desk/{key}/");
    let shown = |notes: &str| (200, format!("<h1>Task n</h1><p>Version 1, {notes}</p>"));
    assert_eq!(get(&token("alice"), &one), shown("Mine"));
    for token in ["", NOBODY, &token("bob")] {
        assert_eq!(get(token, &one), shown("notes hidden"));
        assert_eq!(get(token, "/desk/other/").0, 404);
    }
    for (token, who, list) in [("", "A visitor", 401), (NOBODY, "A visitor", 401), (&token("bob"), "Signed in", 200)] {
        assert_eq!(get(token, "/"), (200, format!("<h1>Desk</h1><p>{who}</p>")));
        assert_eq!(get(token, "/desk/").0, list);
    }
}

#[test]
fn pages_show_the_records_of_a_person_and_what_others_share() {
    let app = App::placed("owner", "30");
    projects::desk(app.project());
    let done = app.ok(&mut app.kit("deploy"), None);
    assert_eq!(done["people"], "database");
    app.activate(0);
    for name in ["alice", "bob"] {
        app.add(name, name);
    }
    let host = app.serve();
    let get = |name: &str, path: &str| {
        let secret = if name == "nobody" { NOBODY.into() } else { token(name) };
        let (code, _, main) = projects::page(&host.1, &secret, path, "");
        (code, main)
    };
    let empty = "<h1>Tasks</h1><ul></ul><p>No more</p>";
    assert_eq!(get("alice", "/desk/"), (200, empty.into()));
    assert_eq!(get("nobody", "/desk/"), (401, "<h1>Sign in</h1>".into()));
    let keys: Vec<_> = (0..21).map(|n| host.create("alice", &format!("n{n}"))).collect();
    let (code, first) = get("alice", "/desk/");
    assert_eq!((code, first.matches("<li>").count()), (200, 20));
    assert!(first.contains(&format!("<li><a href=\"/desk/{}/\">Task n0</a></li>", keys[0])), "{first}");
    let next = first.split_once("<p><a href=\"").unwrap().1.split_once('"').unwrap().0;
    assert!(next.starts_with("/desk/?after="), "{next}");
    let (code, second) = get("alice", next);
    assert_eq!((code, second.matches("<li>").count()), (200, 1));
    assert!(second.contains("Task n20") && second.ends_with("<p>No more</p>"), "{second}");
    // A place in the list that nobody gave out leads to the start. The same place has the same
    // address each time, so a browser that has the page gets no second copy.
    assert_eq!(get("alice", "/desk/?after=zz").1, first);
    let (_, head, _) = projects::page(&host.1, &token("alice"), "/desk/", "");
    let tag = format!("If-None-Match: {}\r\n", projects::header(&head, "ETag"));
    assert_eq!(projects::page(&host.1, &token("alice"), "/desk/", &tag).0, 304);
    let one = format!("/desk/{}/", keys[3]);
    let shown = |notes: &str| (200, format!("<h1>Task n3</h1><p>Version 1, {notes}</p>"));
    assert_eq!(get("alice", &one), shown("Mine"));
    assert_eq!(get("bob", &one).0, 404);
    assert_eq!(get("nobody", &one).0, 401);
    assert_eq!(get("bob", "/desk/").1, empty);
    host.share("alice", &keys[3], "bob", "member");
    assert_eq!(get("bob", &one), shown("notes hidden"));
    assert_eq!(get("bob", "/desk/").1.matches("<li>").count(), 1);
    host.share("alice", &keys[3], "bob", "none");
    assert_eq!(get("bob", &one).0, 404);
    // Without its token a person is nobody.
    let removed = app.ok(&mut app.command(&["people", "remove", "bob"]), None);
    assert_eq!(removed["removed"], 1);
    assert_eq!(get("bob", &one).0, 401);
}
