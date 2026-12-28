//! Verify host-supplied values, private actor references and active rule versions.
use super::*;

#[path = "records_chunks.rs"]
mod chunks;
#[path = "records_contention.rs"]
mod contention;
#[path = "records_scale.rs"]
mod scale;
#[path = "records_units.rs"]
mod units;

fn records(f: &Fixture) -> (PathBuf, Value) {
    records_with(f, |_| {})
}

fn records_with(f: &Fixture, configure: impl FnOnce(&Path)) -> (PathBuf, Value) {
    let project = f.root.path().join("records");
    projects::place("records", &project);
    projects::edit(&project, "aiv.toml", "aiv_records", &f.login);
    projects::edit(&project, "aiv.toml", "AIV_RECORDS_KEY", "AIV_EDITORIAL_KEY");
    projects::fill(&project, "records/tasks", &["test_clock=true"]);
    configure(&project);
    deploy_records(f, project)
}

fn deploy_records(f: &Fixture, project: PathBuf) -> (PathBuf, Value) {
    let policy = output(
        Command::new(&f.kit)
            .arg("inspect")
            .arg(&project)
            .arg("--json"),
        true,
    );
    assert_eq!(policy["access"]["sql_plaintext"], json!([]));
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 0, &[], false);
    f.activate(&project, 0);
    (project, policy)
}

fn parent(url: &str, f: &Fixture, key: &str, version: i64, quota: i64, archived: bool) -> Value {
    request(
        url,
        &f.owner,
        "PUT",
        &format!("/projects/{key}"),
        &json!({"id":format!("init_{key}_{version}"),"version":version,"value":{
            "archived":archived,"quota":quota,"closes_at":4102444800_i64
        }})
        .to_string(),
        200,
    )
}

fn launch(f: &Fixture, path: &Path, now: i64) -> Host {
    let mut command = f.cli(path, "serve");
    command.env("AIV_TEST_RECORD_TIME", now.to_string());
    f.start_command(command)
}

const TASKS: &str = "/projects/a/tasks";

/// A form on the page of a project adds a task to it, as the operation in JSON does.
#[test]
fn a_form_creates_a_record_inside_another() {
    let f = Fixture::new();
    let (project, _) = records_with(&f, |root| {
        let site = r#"view page!Read<project> = case page
  Home -> Ok(frame([]))
  One(key) -> case project.get(key)
    Ok(found) -> Ok(frame(html.form(Create(project: found.key, title: _), adding)))
    Error(Nil) -> Error(Nil)
adding _ title = [html.input(title, "Title", []), html.submit("Add")]
enter _ = frame([])
done act _ _ = case act
  Create(project, ..) -> html.done(One(key: project), "Added.")
refused _ _ _ = html.refused("That is not allowed.")
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Fill this in."
  NoDay -> "Fill this in."
  NoChoice -> "Fill this in."
  Stale -> "Look again."
  SentBefore -> "Look again."
  Unknown -> "Nobody knows."
frame parts = Html(lang: "en", title: "Project", head: [], before: [], main: [html.h1("Project"), ..parts], after: [])
"#;
        for (name, text) in [("asks", "Act = Create(project project.Key, title String)\n"), ("sitemap", "Page = Home | One(key project.Key)\n"), ("site", site)] {
            fs::write(root.join(format!("src/{name}.aivl")), text).unwrap();
        }
        projects::fill(root, "modules/asks", &["exports=none", "imports=aiv/store/project"]);
        projects::fill(root, "modules/sitemap", &["exports=none", "imports=aiv/store/project"]);
        projects::fill(root, "modules/site", &["exports=view,done,refused,say,enter", "imports=aiv/html,aiv/store/project,asks,sitemap", "grants=Read<project>"]);
        projects::fill(root, "pages/sitemap", &["view=site.view", "sign_in=site.enter", "Home.path=/", "One.path=/desk/{key}/"]);
        projects::fill(root, "acts/asks", &["done=site.done", "refused=site.refused", "say=site.say", "Create.does=task.create"]);
    });
    let host = launch(&f, &project, 101);
    let url = host.address.as_str();
    parent(url, &f, "a", 0, 2, false);
    let place = "/desk/a/";
    let form = |title: &str| projects::sending(&projects::page(url, &f.owner, place, "").2, "create", &[("title", title)]);
    let send = |token: &str, body: &str| projects::ask(url, token, "POST", place, "Content-Type: application/x-www-form-urlencoded\r\n", body).0;
    let first = form("One");
    for _ in 0..2 {
        assert_eq!(send(&f.owner, &first), 303);
    }
    assert_eq!(send(&f.owner, &first.replace("One", "Two")), 409);
    assert_eq!(send(&f.owner, &first.replace("project=a", "project=b")), 409);
    assert_eq!(send(&f.editor, &first), 409);
    assert_eq!(send(&f.owner, &form("Two")), 303);
    // Everybody with a role in the project adds tasks through JSON, so they get the form too.
    assert!(projects::page(url, &f.member, place, "").2.contains("<form"));
    // The project gives a limit, and its rule takes nothing more once it is archived.
    assert_eq!(send(&f.owner, &form("Three")), 403);
    parent(url, &f, "a", 1, 9, true);
    assert_eq!(send(&f.owner, &form("Three")), 422);
}

/// The host makes this activation itself, and remembers it as the Kit does.
#[test]
fn an_activation_of_a_family_has_its_row() {
    let f = Fixture::new();
    let (project, policy) = records(&f);
    f.directory(&policy, 0, &["cam"], false);
    f.activate(&project, 1);
    let said = activations::history(&f, &project);
    assert!(said.contains("\n  + records/tasks\n") && said.contains("\n2 · "), "{said}");
    assert!(said.contains("\n  The same forms.\n  The file of the people has the SHA-256 "), "{said}");
}

#[test]
fn root_with_matching_intent_and_reply_cannot_supply_a_child_receipt() {
    let f = Fixture::new();
    let (project, _) = records_with(&f, |path| {
        let domain = path.join("src/domain.aivl");
        let types = fs::read_to_string(&domain).unwrap().replace(
            "closes_at Int)",
            "closes_at Int, intent Intent, reply Reply)\n\
             Intent(op String, batch Bool, items List(Title))\n\
             Reply(commit Bool, key String)",
        );
        fs::write(domain, types).unwrap();
        projects::fill(path, "access/project", &["intent=editor", "reply=editor"]);
    });
    let host = launch(&f, &project, 101);
    let url = &host.address;
    let root = json!({"id":"shared","version":0,"value":{
        "archived":false,"quota":1,"closes_at":200,
        "intent":{"op":"create","batch":false,"items":[{"title":"Draft"}]},
        "reply":{"commit":true,"key":"42"}
    }});
    request(url, &f.owner, "PUT", "/projects/a", &root.to_string(), 200);
    // Both the actor and the whole nested intent match. Only a host receipt
    // stored under the expected physical key may answer the retry.
    let body = r#"{"id":"shared","input":{"title":"Draft"}}"#;
    request(url, &f.owner, "POST", TASKS, body, 403);
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["history_rows"], 1);
    let fresh = r#"{"id":"fresh","input":{"title":"Draft"}}"#;
    let receipt = request(url, &f.owner, "POST", TASKS, fresh, 200);
    assert_eq!(receipt["position"], 1);
    assert_eq!(request(url, &f.owner, "POST", TASKS, fresh, 200), receipt);
}

#[test]
fn actor_clock_allocation_and_exact_retry() {
    let mut f = Fixture::new();
    let (project, _) = records(&f);
    let one = launch(&f, &project, 64799);
    let url = &one.address;
    request(
        url,
        &f.owner,
        "PUT",
        "/projects/a",
        r#"{"id":"init","version":0,"value":{"archived":false,"quota":3,"closes_at":64800}}"#,
        200,
    );
    // A parent write and a child operation share the actor's retry namespace.
    request(
        url,
        &f.owner,
        "POST",
        TASKS,
        r#"{"id":"init","input":{"title":"First"}}"#,
        403,
    );
    let new = r#"{"id":"n1","input":{"title":"private-content-marker"}}"#;
    let first = request(url, &f.editor, "POST", TASKS, new, 200);
    assert_eq!(first["position"], 1);
    assert_eq!(first["created"], 64799);
    assert_eq!(first["version"], 1);
    let task = format!("{TASKS}/{}", first["key"].as_str().unwrap());
    assert_eq!(
        request(
            url,
            &f.editor,
            "POST",
            TASKS,
            r#"{"id":"n2","input":{"title":"Second"}}"#,
            200
        )["position"],
        2
    );
    request(
        url,
        &f.editor,
        "POST",
        TASKS,
        r#"{"id":"n1","input":{"title":"Changed"}}"#,
        403,
    );
    request(
        url,
        &f.editor,
        "POST",
        TASKS,
        r#"{"id":"bad","input":{"title":"A","now":0}}"#,
        403,
    );
    request(
        url,
        &f.editor,
        "POST",
        TASKS,
        r#"{"id":"bad","input":{"title":"A","actor":"alice"}}"#,
        403,
    );
    request(url, &f.member, "GET", &task, "", 403);
    let edit = r#"{"id":"edit","version":1,"input":{"title":"Edited"}}"#;
    request(url, &f.owner, "POST", &format!("{task}/edit"), edit, 403);
    request(url, &f.editor, "POST", &format!("{task}/edit"), edit, 200);
    let approve = r#"{"id":"approve","version":2,"input":{"confirm":true}}"#;
    request(
        url,
        &f.editor,
        "POST",
        &format!("{task}/approve"),
        approve,
        403,
    );
    request(
        url,
        &f.owner,
        "POST",
        &format!("{task}/approve"),
        approve,
        200,
    );
    drop(one);
    for now in [64800, 64801] {
        let host = launch(&f, &project, now);
        let url = &host.address;
        assert_eq!(request(url, &f.editor, "POST", TASKS, new, 200), first);
        request(
            url,
            &f.editor,
            "POST",
            TASKS,
            r#"{"id":"closed","input":{"title":"Late"}}"#,
            403,
        );
        let row = request(url, &f.owner, "GET", &task, "", 200);
        assert_eq!(row["value"], json!({"title":"Edited","approved":true}));
        assert_eq!(row["version"], 3);
        assert_eq!(row["created"], 64799);
        assert!(row.get("author").is_none());
    }
    let sql = format!(
        "SELECT count(*),bool_and(position('private-content-marker'::bytea IN frame)=0) FROM aiv_tx_{}.ledger",
        f.ns
    );
    let rows = f.admin.query_one(&sql, &[]).unwrap();
    assert_eq!(rows.get::<_, i64>(0), 11);
    assert!(rows.get::<_, bool>(1));
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["history_rows"], 11);
}

#[test]
fn archive_and_activation_wait_for_a_lost_create_then_replay_from_the_new_host() {
    let mut f = Fixture::new();
    let (project, policy) = records(&f);
    let first = launch(&f, &project, 601);
    let url = &first.address;
    parent(url, &f, "a", 0, 10, false);
    parent(url, &f, "b", 0, 10, false);
    let directory = f.root.path().join("directory");
    let staged = f.root.path().join("updated");
    let file = project.join("src/project.aivl");
    let before = fs::read_to_string(&file).unwrap();
    // This edit touches only the application rule. Keep both permission
    // files independent so the old host retains its own matching snapshot.
    fs::write(
        &file,
        before.replace(
            "input.title != \"\"",
            "input.title != \"blocked\" && input.title != \"\"",
        ),
    )
    .unwrap();
    let next = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    assert_ne!(policy["access"]["policy"], next["access"]["policy"]);
    assert_eq!(
        policy["transaction"]["namespace_shape"],
        next["transaction"]["namespace_shape"]
    );
    let mut updated: Value = serde_json::from_slice(&fs::read(&directory).unwrap()).unwrap();
    updated["policy"] = next["access"]["policy"].clone();
    let file = OpenOptions::new()
        .create_new(true)
        .mode(0o600)
        .write(true)
        .open(&staged)
        .unwrap();
    serde_json::to_writer(file, &updated).unwrap();
    let mut newer = f.cli(&project, "serve");
    newer
        .env("AIV_IDENTITY_FILE", &staged)
        .env("AIV_TEST_RECORD_TIME", "999");
    let newer = f.start_command(newer);
    let mut activate = f.grants(&project, 1);
    activate.env("AIV_IDENTITY_FILE", &staged);
    let schema = format!("aiv_tx_{}", f.ns);
    let mut tx = f.admin.transaction().unwrap();
    tx.query_one(
        "SELECT pg_advisory_xact_lock(1095325200,hashtext($1))",
        &[&f.ns],
    )
    .unwrap();
    tx.batch_execute(&format!("LOCK TABLE {schema}.ledger IN SHARE MODE"))
        .unwrap();
    let activation = activate
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_lock(
        &mut tx,
        "locktype='advisory' AND classid=1095325200 AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
        Duration::from_secs(90),
    );
    let lost = r#"{"id":"lost","input":{"title":"blocked"}}"#;
    let mut socket = TcpStream::connect(url).unwrap();
    write!(socket,"POST {TASKS} HTTP/1.1\r\nHost: {url}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{lost}",f.editor,lost.len()).unwrap();
    // Another namespace can have a waiter in the same advisory class.
    // Track the actual writer blocked by this fixture through both queues.
    let writer = blocked(
        &mut tx,
        &format!(
            "relation='{schema}.ledger'::regclass AND mode='RowExclusiveLock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
        ),
    );
    drop(socket);
    let archive =
        r#"{"id":"stop","version":1,"value":{"archived":true,"quota":10,"closes_at":4102444800}}"#;
    let owner = &f.owner;
    thread::scope(|s| {
        let archiving = s.spawn(|| request(url, owner, "PUT", "/projects/a", archive, 200));
        blocked(
            &mut tx,
            &format!(
                "locktype='advisory' AND classid=1095325202 AND {writer}=ANY(pg_blocking_pids(pid))"
            ),
        );
        tx.commit().unwrap();
        assert_eq!(archiving.join().unwrap()["version"], 2);
    });
    let outcome = activation.wait_with_output().unwrap();
    assert!(
        outcome.status.success(),
        "{}",
        String::from_utf8_lossy(&outcome.stderr)
    );
    // B remains open. The old rule would accept this input, but its own
    // unchanged file has lost authority at the activation commit.
    request(url, &f.editor, "POST", "/projects/b/tasks", lost, 403);
    let live = &newer.address;
    request(live, &f.editor, "POST", "/projects/b/tasks", lost, 403);
    let accepted = r#"{"id":"ok","input":{"title":"allowed"}}"#;
    request(url, &f.editor, "POST", "/projects/b/tasks", accepted, 403);
    request(live, &f.editor, "POST", "/projects/b/tasks", accepted, 200);
    request(live, &f.editor, "POST", TASKS, accepted, 403);
    let receipt = request(live, &f.editor, "POST", TASKS, lost, 200);
    assert_eq!(receipt["created"], 601);
    assert_eq!(receipt["position"], 1);
    assert_eq!(request(live, &f.editor, "POST", TASKS, lost, 200), receipt);
    let item = format!("{TASKS}/{}", receipt["key"].as_str().unwrap());
    assert_eq!(
        request(live, &f.owner, "GET", &item, "", 200)["value"]["title"],
        "blocked"
    );
    let count: i64 = f
        .admin
        .query_one(&format!("SELECT count(*) FROM {schema}.ledger"), &[])
        .unwrap()
        .get(0);
    assert_eq!(count, 9);
}

#[test]
fn activated_defaults_apply_even_to_untouched_projects_and_cannot_be_replaced() {
    let f = Fixture::new();
    let (project, policy) = records(&f);
    let host = launch(&f, &project, 101);
    let create = r#"{"id":"first","input":{"title":"seed"}}"#;
    let mut receipts = Vec::new();
    for key in ["a", "b"] {
        parent(&host.address, &f, key, 0, 10, false);
        let path = format!("/projects/{key}/tasks");
        let reply = request(&host.address, &f.owner, "POST", &path, create, 200);
        receipts.push((path, reply));
    }
    request(
        &host.address,
        &f.owner,
        "POST",
        TASKS,
        r#"{"id":"init_a_0","input":{"title":"conflict"}}"#,
        403,
    );
    let form = "contracts/records/tasks.aivf";
    let originals = [form, "src/domain.aivl", "src/project.aivl"]
        .map(|p| (p, fs::read(project.join(p)).unwrap()));
    scale::upgrade(&f, &project, &policy);
    let activated = fs::read(f.root.path().join("directory")).unwrap();
    let reader = launch(&f, &project, 202);
    projects::fill(&project, "records/tasks", &["defaults=priority 4"]);
    let changed = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    f.directory(&changed, 0, &[], false);
    output(&mut f.grants(&project, 2), false);
    for (p, bytes) in &originals {
        fs::write(project.join(p), bytes).unwrap();
    }
    f.directory(&policy, 0, &[], false);
    output(&mut f.grants(&project, 2), false);
    f.replace_directory(&serde_json::from_slice(&activated).unwrap());
    for (path, receipt) in receipts {
        assert_eq!(
            request(&reader.address, &f.owner, "POST", &path, create, 200),
            receipt
        );
        let uri = format!("{path}/{}", receipt["key"].as_str().unwrap());
        let row = request(&reader.address, &f.owner, "GET", &uri, "", 200);
        assert_eq!(
            row["value"],
            json!({"title":"seed","approved":false,"note":null,"priority":3})
        );
    }
}

/// A number with a million digits takes OTP half a minute to write. The service
/// refuses it while it reads the request. A rule can also make a long number of
/// two short ones, and nobody could change that record any more.
#[test]
fn a_long_integer_does_not_hold_the_service_and_is_not_stored() {
    let f = Fixture::new();
    let (project, _) = records_with(&f, |path| {
        projects::edit(
            path,
            "src/domain.aivl",
            "Task(title String, approved Bool)",
            "Task(title String, approved Bool, size Int)",
        );
        projects::edit(
            path,
            "src/domain.aivl",
            "\nTitle(title String)",
            "\nTitle(title String, size Int)",
        );
        projects::edit(
            path,
            "src/project.aivl",
            "approved: False",
            "approved: False, size: input.size * input.size",
        );
    });
    let host = launch(&f, &project, 300);
    let url = &host.address;
    let long = "9".repeat(1_000_000);
    let huge = format!(
        r#"{{"id":"huge","version":0,"value":{{"archived":false,"quota":{long},"closes_at":4102444800}}}}"#
    );
    // The reader of the answer waits for eight seconds.
    request(url, &f.owner, "PUT", "/projects/a", &huge, 400);
    parent(url, &f, "a", 0, 2, false);
    let create = |digits: usize| {
        let size = "9".repeat(digits);
        format!(r#"{{"id":"square","input":{{"title":"Square","size":{size}}}}}"#)
    };
    request(url, &f.editor, "POST", TASKS, &create(2000), 403);
    let made = request(url, &f.editor, "POST", TASKS, &create(1000), 200);
    assert_eq!(
        (&made["position"], &made["version"]),
        (&json!(1), &json!(1))
    );
}
