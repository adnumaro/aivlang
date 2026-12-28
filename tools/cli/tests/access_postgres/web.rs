//! Exercise the task service through its real loopback listener and PostgreSQL.
use super::*;

#[path = "activations.rs"]
mod activations;
#[path = "acts.rs"]
mod acts;
#[path = "collection.rs"]
mod collection;
#[path = "owned.rs"]
mod owned;
#[path = "owned_storage.rs"]
mod owned_storage;
#[path = "pages.rs"]
mod pages;
#[path = "query.rs"]
mod query;
#[path = "records.rs"]
mod records;
#[path = "related.rs"]
mod related;
#[path = "request_ids.rs"]
mod request_ids;
#[path = "transport.rs"]
mod transport;

const TASK: &str = "/tasks/a";
const ESTIMATE: &str = "/tasks/a/estimate";
const CAPACITY: &str = r#"{"hours_per_day":4}"#;

fn tasks(f: &Fixture) -> (PathBuf, Value) {
    tasks_with(f, |_| {})
}

fn tasks_with(f: &Fixture, customize: impl FnOnce(&Path)) -> (PathBuf, Value) {
    let (project, policy) = deploy_tasks(f, customize);
    f.directory(&policy, 0, &[], false);
    f.activate(&project, 0);
    (project, policy)
}

fn deploy_tasks(f: &Fixture, customize: impl FnOnce(&Path)) -> (PathBuf, Value) {
    let project = f.root.path().join("tasks");
    projects::place("tasks", &project);
    projects::edit(&project, "aiv.toml", "aiv_tasks", &f.login);
    projects::edit(&project, "aiv.toml", "AIV_TASKS_KEY", "AIV_EDITORIAL_KEY");
    customize(&project);
    let policy = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    assert_eq!(policy["access"]["sql_plaintext"], json!([]));
    output(&mut f.cli(&project, "deploy"), true);
    (project, policy)
}

fn request(url: &str, token: &str, method: &str, path: &str, body: &str, status: u16) -> Value {
    let mut socket = TcpStream::connect(url).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let mut headers = format!("{method} {path} HTTP/1.1\r\nHost: {url}\r\n");
    if !token.is_empty() {
        headers.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if !body.is_empty() {
        headers.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    socket
        .write_all(format!("{headers}\r\n{body}").as_bytes())
        .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    assert!(token.is_empty() || !response.contains(token));
    let (head, text) = response
        .split_once("\r\n\r\n")
        .expect("missing HTTP envelope");
    let code: u16 = head
        .split_ascii_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(code, status, "{method} {path}");
    let header = |s: &str| head.lines().any(|line| line.eq_ignore_ascii_case(s));
    assert!(header("Cache-Control: no-store"));
    assert!(header("Content-Type: application/json"));
    assert!(header(&format!("Content-Length: {}", text.len())));
    if status == 405 {
        assert!(header(match path {
            TASK => "Allow: GET, PUT",
            "/projects" if method == "PUT" => "Allow: GET, POST",
            "/tasks" => "Allow: GET",
            _ => "Allow: POST",
        }));
    }
    let reply: Value = serde_json::from_str(text).unwrap();
    if status == 403 {
        assert_eq!(reply, json!({"error":"denied"}));
    }
    reply
}

fn check_routes(url: &str, owner: &str) {
    for path in ["/tasks", "/tasks?limit=1"] {
        request(url, owner, "GET", path, "", 404);
    }
    for path in [
        "/",
        "/tasks/a/publish",
        "/tasks/a/other",
        "/tasks/%61",
        "/tasks/a?q=1",
    ] {
        request(url, owner, "POST", path, r#"{"key":"a"}"#, 404);
    }
    request(url, owner, "POST", TASK, CAPACITY, 405);
    request(url, owner, "GET", ESTIMATE, "", 405);
    request(url, owner, "GET", TASK, "", 404);
    request(url, owner, "POST", ESTIMATE, CAPACITY, 404);
    request(url, owner, "GET", "/tasks/ungranted", "", 403);
    request(url, "", "GET", TASK, "", 403);
    request(url, &secret(), "POST", ESTIMATE, CAPACITY, 403);
}

// Hold the authorized read inside the transaction, then replace the directory.
// A result built from the earlier grant must not leave the host.
fn replace_during_read(
    f: &Fixture,
    attempt: impl FnOnce() -> Value + Send,
    replace: impl FnOnce(),
) {
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    let table = format!("aiv_tx_{}.ledger", f.ns);
    lock.batch_execute(&format!("LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE"))
        .unwrap();
    thread::scope(|scope| {
        let pending = scope.spawn(attempt);
        blocked(
            &mut lock,
            &format!("relation='{table}'::regclass AND mode='AccessShareLock'"),
        );
        replace();
        lock.commit().unwrap();
        pending.join().unwrap();
    });
}

#[test]
fn task_routes_filter_fields_check_typed_requests_and_preserve_receipts() {
    let f = Fixture::new();
    let (project, policy) = tasks(&f);
    let host = f.start(&project);
    let url = &host.address;
    check_routes(url, &f.owner);
    let task = json!({"title":"Build shelves","status":"Open","effort":9,"notes":PRIVATE});
    let create = json!({"id":"create","version":0,"value":task});
    let body = create.to_string();
    let mut extra = create.clone();
    extra["key"] = json!("b");
    request(url, &f.owner, "PUT", TASK, &extra.to_string(), 400);
    for (field, invalid) in [
        ("title", json!("")),
        ("effort", json!(0)),
        ("status", json!("Done")),
    ] {
        let mut bad = create.clone();
        bad["value"][field] = invalid;
        request(url, &f.owner, "PUT", TASK, &bad.to_string(), 403);
    }
    for token in [&f.member, &f.editor] {
        request(url, token, "PUT", TASK, &body, 403);
    }
    let receipt = request(url, &f.owner, "PUT", TASK, &body, 200);
    assert_eq!(
        receipt,
        json!({"commit":true,"id":"create","key":"a","version":1})
    );
    request(url, &f.member, "PUT", TASK, &body, 403);
    let mut changed = create.clone();
    changed["value"]["effort"] = json!(5);
    request(url, &f.owner, "PUT", TASK, &changed.to_string(), 403);
    assert_eq!(
        request(url, &f.owner, "GET", TASK, "", 200),
        json!({"key":"a","version":1,"value":task})
    );
    for token in [&f.member, &f.editor] {
        assert_eq!(
            request(url, token, "GET", TASK, "", 200),
            json!({"key":"a","version":1,"value":{"title":"Build shelves","status":"Open","effort":9}})
        );
    }
    for invalid in [
        "{",
        "{}",
        r#"{"hours_per_day":"4"}"#,
        r#"{"hours_per_day":4,"effort":1}"#,
        r#"{"hours_per_day":4,"hours_per_day":1}"#,
    ] {
        request(url, &f.member, "POST", ESTIMATE, invalid, 400);
    }
    for token in [&f.owner, &f.member, &f.editor] {
        assert_eq!(
            request(url, token, "POST", ESTIMATE, CAPACITY, 200),
            json!({"key":"a","version":1,"value":{"days":3,"completed":false}})
        );
    }
    let editor = f.editor.as_str();
    let estimate = || request(url, editor, "POST", ESTIMATE, CAPACITY, 403);
    replace_during_read(&f, estimate, || f.directory(&policy, 0, &[], true));
    f.activate(&project, 1);
    estimate();
    drop(host);

    let restarted = f.start(&project);
    let url = &restarted.address;
    assert_eq!(request(url, &f.owner, "PUT", TASK, &body, 200), receipt);
    for hours in [0, -1] {
        let query = json!({"hours_per_day":hours}).to_string();
        assert_eq!(
            request(url, &f.member, "POST", ESTIMATE, &query, 422),
            json!({"key":"a","version":1,"error":{"field":"hours_per_day"}})
        );
    }
    for (hours, days) in [(2, 5), (3, 3), (9, 1)] {
        let query = json!({"hours_per_day":hours}).to_string();
        assert_eq!(
            request(url, &f.member, "POST", ESTIMATE, &query, 200),
            json!({"key":"a","version":1,"value":{"days":days,"completed":false}})
        );
    }
    let mut done = json!({"id":"finish","version":1,"value":task});
    done["value"]["status"] = json!("Done");
    for (field, other) in [
        ("notes", json!("changed")),
        ("title", json!("new")),
        ("effort", json!(10)),
    ] {
        let mut tampered = done.clone();
        tampered["value"][field] = other;
        request(url, &f.owner, "PUT", TASK, &tampered.to_string(), 403);
    }
    assert_eq!(
        request(url, &f.owner, "PUT", TASK, &done.to_string(), 200)["version"],
        2
    );
    let reopen = json!({"id":"reopen","version":2,"value":task});
    request(url, &f.owner, "PUT", TASK, &reopen.to_string(), 403);
    assert_eq!(
        request(url, &f.member, "POST", ESTIMATE, CAPACITY, 200),
        json!({"key":"a","version":2,"value":{"days":0,"completed":true}})
    );
    assert_eq!(request(url, &f.owner, "PUT", TASK, &body, 200), receipt);
    drop(restarted);
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["history_rows"], 2);
}

/// An approval is for one version and no other. The owner changes a field that nobody else reads, and
/// nothing goes out until editors have approved again. The number of a member has not moved.
#[test]
fn an_approval_ends_with_every_change() {
    let mut f = Fixture::new();
    let (project, _) = f.generate(2);
    projects::fill(&project, "access/document", &["content=owner"]);
    projects::fill(&project, "web/articles", &["list=true"]);
    let policy = output(Command::new(KIT).arg("inspect").arg(&project).arg("--json"), true);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 1, &["bob", "cam"], false);
    f.activate(&project, 0);
    let host = f.start(&project);
    let ask = |token: &str, method: &str, path: &str, body: Value, status: u16| {
        let body = if body.is_null() { String::new() } else { body.to_string() };
        request(&host.address, token, method, path, &body, status)
    };
    let write = |path: &str, number: i64, title: &str, content: &str| {
        let body = json!({"id":format!("w{number}"),"version":number,"value":{"status":"Draft","title":title,"content":content}});
        ask(&f.owner, "PUT", path, body, 200)["version"].clone()
    };
    let numbers = |path: &str| [&f.owner, &f.editor, &f.member].map(|token| ask(token, "GET", path, Value::Null, 200)["version"].as_i64().unwrap());
    let publish = |path: &str, number: i64, status: u16| {
        ask(&f.editor, "POST", &format!("{path}/publish"), json!({"id":"approve","version":number}), status)
    };
    let path = "/articles/a";
    assert_eq!((write(path, 0, "One", "First"), numbers(path)), (json!(1), [1, 1, 1]));
    // Both have approved version 1. Now it is version 2 for whoever approves, and the title is the same.
    assert_eq!((write(path, 1, "One", "Second"), numbers(path)), (json!(2), [2, 2, 1]));
    for number in [1, 2, 3] {
        publish(path, number, 403);
    }
    // The same article once more is no change, so it ends nothing.
    f.directory(&policy, 2, &["bob", "cam"], false);
    f.activate(&project, 1);
    assert_eq!((write(path, 2, "One", "Second"), numbers(path)), (json!(2), [2, 2, 1]));
    publish(path, 1, 403);
    let receipt = publish(path, 2, 200);
    assert_eq!(receipt, json!({"commit":true,"id":"approve","key":"a","version":3}));
    assert_eq!((publish(path, 2, 200), numbers(path)), (receipt, [3, 3, 2]));
    // The same id with another number is another request, and that id has its receipt already.
    publish(path, 1, 403);
    publish(path, 3, 403);
    assert_eq!(f.count(), 4);
}

/// Bob and Cam approve, and Dan publishes. A request that comes again has its first answer, whatever has
/// happened to the article since then. While other forms ask for no approvals, editors do not hear of
/// a change that they cannot read. It ends the approvals all the same.
#[test]
fn a_third_editor_publishes_what_two_have_approved() {
    let mut f = Fixture::new();
    let (project, _) = f.generate(2);
    projects::fill(&project, "access/document", &["content=owner"]);
    projects::fill(&project, "web/articles", &["list=true"]);
    output(&mut f.cli(&project, "deploy"), true);
    let (path, dan) = ("/articles/a", secret());
    let mut epoch = 0;
    // The service with forms that ask for approvals, which both have given to this version, or for none.
    let mut serve = |approved: Option<i64>| {
        let forms = match approved {
            Some(_) => ["publish.field=status", "publish.minimum=2"],
            None => ["publish.field=none", "publish.minimum=none"],
        };
        projects::fill(&project, "access/document", &forms);
        let policy = output(Command::new(KIT).arg("inspect").arg(&project).arg("--json"), true);
        f.directory(&policy, approved.unwrap_or(0), &["bob", "cam"], false);
        let mut file: Value = serde_json::from_slice(&fs::read(f.root.path().join("directory")).unwrap()).unwrap();
        file["tokens"][digest(&dan)] = json!("dan");
        f.replace_directory(&file);
        f.activate(&project, epoch);
        epoch += 1;
        f.start(&project)
    };
    let write = |host: &Host, number: i64, content: &str| {
        let body = json!({"id":format!("w{number}"),"version":number,"value":{"status":"Draft","title":"One","content":content}});
        request(&host.address, &f.owner, "PUT", path, &body.to_string(), 200)["version"].as_i64().unwrap()
    };
    let publish = |host: &Host, token: &str, id: &str, number: i64, status: u16| {
        request(&host.address, token, "POST", "/articles/a/publish", &json!({"id":id,"version":number}).to_string(), status)
    };
    let numbers = |host: &Host| [&f.owner, &dan, &f.member].map(|token| request(&host.address, token, "GET", path, "", 200)["version"].as_i64().unwrap());

    let host = serve(Some(1));
    assert_eq!((write(&host, 0, "First"), write(&host, 1, "Second"), numbers(&host)), (1, 2, [2, 2, 1]));
    for number in [1, 2] {
        publish(&host, &dan, "out", number, 403);
    }
    let host = serve(Some(2));
    let receipt = publish(&host, &dan, "out", 2, 200);
    assert_eq!(receipt, json!({"commit":true,"id":"out","key":"a","version":3}));
    assert_eq!((publish(&host, &dan, "out", 2, 200), numbers(&host)), (receipt.clone(), [3, 3, 2]));
    // Bob had the same idea a moment later.
    for number in [2, 3] {
        publish(&host, &f.editor, "out", number, 403);
    }

    // The owner takes the article back and changes it. The first request of Dan does not publish that.
    let host = serve(None);
    assert_eq!((write(&host, 3, "Third"), numbers(&host)), (4, [4, 4, 3]));
    let host = serve(Some(4));
    assert_eq!((publish(&host, &dan, "out", 2, 200), numbers(&host)), (receipt, [4, 4, 3]));
    // Both approved this version, and then the owner changes what they do not read.
    let host = serve(None);
    assert_eq!((write(&host, 4, "Fourth"), numbers(&host)), (5, [5, 4, 3]));
    let host = serve(Some(4));
    for number in [4, 5] {
        publish(&host, &dan, "late", number, 403);
    }
    assert_eq!(numbers(&host), [5, 5, 3]);
    let host = serve(Some(5));
    assert_eq!(publish(&host, &dan, "late", 5, 200)["version"], 6);
    assert_eq!(numbers(&host), [6, 6, 4]);
    assert_eq!(f.count(), 6);
}

#[test]
fn article_publish_is_a_status_only_operation_bound_to_current_access() {
    const ARTICLE: &str = "/articles/a";
    const PUBLISH: &str = "/articles/a/publish";
    const SUBMIT: &str = r#"{"id":"approve","version":1}"#;
    let mut f = Fixture::new();
    let (project, original) = f.generate(2);
    projects::fill(&project, "web/articles", &["list=true"]);
    let policy = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    assert_ne!(policy["access"]["policy"], original["access"]["policy"]);
    output(&mut f.cli(&project, "deploy"), true);
    f.directory(&policy, 1, &["bob"], false);
    f.activate(&project, 0);
    let host = f.start(&project);
    let url = &host.address;
    let mut create = draft("a");
    create.as_object_mut().unwrap().remove("key");
    assert_eq!(
        request(url, &f.owner, "PUT", ARTICLE, &create.to_string(), 200)["version"],
        1
    );
    assert_eq!(
        request(url, &f.member, "GET", ARTICLE, "", 200)["value"],
        json!({"title":"First","status":"Draft"})
    );
    request(url, &f.editor, "POST", PUBLISH, SUBMIT, 403);
    f.directory(&policy, 1, &["bob", "cam"], false);
    f.activate(&project, 1);
    for token in [&f.owner, &f.member] {
        request(url, token, "POST", PUBLISH, SUBMIT, 403);
    }
    request(url, &f.editor, "GET", PUBLISH, "", 405);
    request(
        url,
        &f.editor,
        "POST",
        "/articles/a/estimate",
        CAPACITY,
        404,
    );
    for extra in [
        r#"{"id":"approve","version":1,"value":{"content":"rewrite"}}"#,
        r#"{"id":"approve","version":1,"key":"b"}"#,
        r#"{"id":"approve","version":1,"publish":true}"#,
    ] {
        request(url, &f.editor, "POST", PUBLISH, extra, 400);
    }
    let receipt = request(url, &f.editor, "POST", PUBLISH, SUBMIT, 200);
    assert_eq!(
        receipt,
        json!({"commit":true,"id":"approve","key":"a","version":2})
    );
    assert_eq!(
        request(url, &f.editor, "POST", PUBLISH, SUBMIT, 200),
        receipt
    );
    assert_eq!(
        request(url, &f.member, "GET", ARTICLE, "", 200)["value"],
        json!({"title":"First","status":"Published"})
    );
    assert_eq!(
        request(url, &f.member, "GET", "/articles", "", 200),
        json!({"items":[{"key":"a","version":2}],"next":null})
    );
    assert_eq!(
        request(url, &f.owner, "GET", ARTICLE, "", 200)["value"]["content"],
        PRIVATE
    );
    f.directory(&policy, 1, &["bob", "cam"], true);
    f.activate(&project, 2);
    request(url, &f.editor, "POST", PUBLISH, SUBMIT, 403);
    assert_eq!(f.count(), 2);
    // The projected ledger must authenticate the SQL copy even though
    // the collection response omits all application fields.
    let sql = format!(
        "UPDATE aiv_tx_{}.ledger SET visible='{{}}' WHERE revision=2",
        f.ns
    );
    assert_eq!(f.admin.execute(&sql, &[]).unwrap(), 1);
    request(url, &f.member, "GET", "/articles", "", 403);
}
