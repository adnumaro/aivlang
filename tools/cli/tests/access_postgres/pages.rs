//! Pages of a service show each person what they may read, and nothing to anybody else.
use super::*;
use projects::{ask, header, page};

const VALUE: &str = r#"{"id":"one","version":0,"value":{"title":"Paint <it>","status":"Open","effort":3,"notes":"private-content-marker"}}"#;

#[test]
fn a_page_shows_each_person_what_they_may_read() {
    let f = Fixture::new();
    let (project, policy) = tasks_with(&f, projects::desk);
    let host = f.start(&project);
    let url = host.address.as_str();
    let get = |token: &str, path: &str| {
        let (code, _, main) = page(url, token, path, "");
        (code, main)
    };
    let shut = (401, "<h1>Sign in</h1>".to_owned());
    let lost = (404, "<h1>Nothing here</h1>".to_owned());
    // Nobody learns whether a record exists, and a page without a record is for everybody.
    for path in ["/desk/", "/desk/a/", "/desk/other/", "/many/0/"] {
        assert_eq!(get("", path), shut, "{path}");
        assert_eq!(get(&secret(), path), shut, "{path}");
        assert_eq!(get("nonsense", path), shut, "{path}");
    }
    assert_eq!(get("", "/"), (200, "<h1>Desk</h1>".into()));
    assert_eq!(get("", "/nowhere/"), lost);
    let (_, head, _) = page(url, "", "/desk/", "");
    assert_eq!(header(&head, "WWW-Authenticate"), "Bearer");
    assert_eq!(header(&head, "Cache-Control"), "no-cache");
    // The record is granted and not written, or it is no record for this person, or no key at all.
    assert_eq!(get(&f.owner, "/desk/a/"), lost);
    request(url, &f.owner, "PUT", TASK, VALUE, 200);
    for path in ["/desk/ungranted/", "/desk/a%20b/", "/desk/..%2Fa/", "/desk/~./"] {
        assert_eq!(get(&f.owner, path), lost, "{path}");
    }
    let one = |notes: &str| (200, format!("<h1>Paint &lt;it&gt;</h1><p>Version 1, {notes}</p>"));
    assert_eq!(get(&f.owner, "/desk/a/"), one(PRIVATE));
    assert_eq!(get(&f.member, "/desk/a/"), one("notes hidden"));
    assert_eq!(get(&f.editor, "/desk/a/"), one("notes hidden"));
    let list = "<h1>Tasks</h1><ul><li><a href=\"/desk/a/\">Paint &lt;it&gt;</a></li></ul><p>No more</p>";
    for path in ["/desk/", "/desk/?after=%00%00", "/desk/?after=0"] {
        assert_eq!(get(&f.member, path), (200, list.into()), "{path}");
    }
    assert_eq!(get(&f.member, "/desk/?after=a").1, "<h1>Tasks</h1><ul></ul><p>No more</p>");
    // No cache of several people keeps it, and what one of them has is no answer for another.
    let (_, head, _) = page(url, &f.owner, "/desk/a/", "");
    assert_eq!(header(&head, "Cache-Control"), "private, no-cache");
    assert_eq!(header(&head, "Vary"), "Accept-Encoding, Authorization, Cookie");
    let tag = format!("If-None-Match: {}\r\n", header(&head, "ETag"));
    assert_eq!(page(url, &f.owner, "/desk/a/", &tag).0, 304);
    assert_eq!(page(url, &f.member, "/desk/a/", &tag).0, 200);
    assert_eq!(page(url, "", "/desk/a/", &tag).0, 401);
    // The JSON routes are as before. A link on another website leads to a page only.
    request(url, "", "GET", TASK, "", 403);
    request(url, &f.member, "GET", TASK, "", 200);
    request(url, &f.member, "GET", "/tasks/a/", "", 404);
    let cross = "Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\n";
    assert_eq!(page(url, "", "/desk/a/", cross).0, 401);
    assert_eq!(page(url, &f.member, TASK, cross).0, 400);
    // The answer to too much is the same for a page and for a route in JSON.
    for path in ["/desk/", "/tasks/"] {
        let long = request(url, &f.owner, "GET", &format!("{path}{}", "a".repeat(20_000)), "", 414);
        assert_eq!(long, json!({"error":"target"}));
    }
    // Whoever loses their place in the directory loses the page with the next request.
    let (_, head, _) = page(url, &f.editor, "/desk/a/", "");
    let tag = format!("If-None-Match: {}\r\n", header(&head, "ETag"));
    f.directory(&policy, 0, &[], true);
    f.activate(&project, 1);
    assert_eq!(page(url, &f.editor, "/desk/a/", &tag).0, 401);
    assert_eq!(get(&f.editor, "/desk/"), shut);
    assert_eq!(page(url, &f.member, "/desk/a/", &tag).0, 304);
}

/// Everybody can ask for a record that is not theirs. That costs the database no login.
#[test]
fn a_refused_read_keeps_its_connection() {
    let f = Fixture::new();
    let (project, _) = tasks_with(&f, projects::desk);
    let host = f.start(&project);
    let url = host.address.as_str();
    request(url, &f.owner, "PUT", TASK, VALUE, 200);
    let mut admin = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut open = || -> std::collections::BTreeSet<i32> {
        let rows = admin.query("SELECT pid FROM pg_stat_activity WHERE usename = $1", &[&f.login]).unwrap();
        rows.iter().map(|row| row.get(0)).collect()
    };
    // The service opens a connection when it needs one, and up to four.
    for _ in 0..8 {
        request(url, &f.owner, "GET", TASK, "", 200);
    }
    let before = open();
    for _ in 0..8 {
        assert_eq!(page(url, &f.owner, "/desk/other/", "").0, 404);
        assert_eq!(page(url, &secret(), "/desk/a/", "").0, 401);
        request(url, &f.owner, "GET", "/tasks/other", "", 403);
        request(url, &secret(), "GET", TASK, "", 403);
    }
    assert!(before.is_superset(&open()), "{before:?} {:?}", open());
    // A refusal in the middle of a write leaves nothing behind for the next request.
    request(url, &f.owner, "PUT", TASK, &VALUE.replace("one", "two"), 403);
    let kept = request(url, &f.owner, "GET", TASK, "", 200);
    assert_eq!(kept["version"], 1);
    assert_eq!(page(url, &f.member, "/desk/a/", "").0, 200);
    assert!(before.is_superset(&open()), "{before:?} {:?}", open());
}

/// A field with the reader `public` is for whoever has the address of the page, and no other
/// field is. What a visitor gets holds nothing about a person, so a cache may have it.
#[test]
fn a_visitor_reads_what_is_public() {
    let f = Fixture::new();
    let (project, _) = tasks_with(&f, projects::public);
    let host = f.start(&project);
    let url = host.address.as_str();
    let get = |token: &str, path: &str| {
        let (code, _, main) = page(url, token, path, "");
        (code, main)
    };
    let lost = |who: &str| (404, format!("<h1>Nothing here</h1><p>{who}</p>"));
    let one = |notes: &str| (200, format!("<h1>Paint &lt;it&gt;</h1><p>Version 1, {notes}</p>"));
    // A record without a value, one that the operator did not name, and no key at all.
    for path in ["/desk/a/", "/desk/ungranted/", "/desk/a%20b/"] {
        assert_eq!(get("", path), lost("A visitor"), "{path}");
        assert_eq!(get(&f.owner, path), lost("Signed in"), "{path}");
    }
    request(url, &f.owner, "PUT", TASK, VALUE, 200);
    for token in ["", "nonsense", &secret(), &f.member] {
        assert_eq!(get(token, "/desk/a/"), one("notes hidden"));
    }
    assert_eq!(get(&f.owner, "/desk/a/"), one(PRIVATE));
    // A list holds the records of a person.
    assert_eq!(get("", "/desk/"), (401, "<h1>Sign in</h1>".into()));
    assert_eq!(get(&secret(), "/desk/").0, 401);
    assert_eq!(get(&f.member, "/desk/").0, 200);
    let desk = |who: &str| (200, format!("<h1>Desk</h1><p>{who}</p>"));
    assert_eq!(get("", "/"), desk("A visitor"));
    assert_eq!(get(&secret(), "/"), desk("A visitor"));
    assert_eq!(get(&f.member, "/"), desk("Signed in"));
    // The page for a visitor follows from the program if it reads no record.
    let vary = "Accept-Encoding, Authorization, Cookie";
    for (token, path, cache) in [
        ("", "/", "public, max-age=0, s-maxage=60"),
        ("", "/desk/a/", "no-cache"),
        (&f.member, "/", "private, no-cache"),
        (&f.member, "/desk/a/", "private, no-cache"),
        ("", "/desk/", "no-cache"),
        ("", "/nowhere/", "no-cache"),
        (&f.member, "/nowhere/", "private, no-cache"),
    ] {
        let (_, head, _) = page(url, token, path, "");
        assert_eq!((header(&head, "Cache-Control"), header(&head, "Vary")), (cache, vary), "{path}");
        let open = head.starts_with("HTTP/1.1 200");
        assert_eq!(head.contains("script-src"), open && !token.is_empty(), "{path}");
        if open {
            let tag = format!("If-None-Match: {}\r\n", header(&head, "ETag"));
            assert_eq!(page(url, token, path, &tag).0, 304, "{path}");
            let other = if token.is_empty() { &f.owner } else { "" };
            assert_eq!(page(url, other, path, &tag).0, 200, "{path}");
        }
    }
    // The route in JSON is for people of the service.
    request(url, "", "GET", TASK, "", 403);
}

/// The same with records that people create, and with their names in the file of the operator.
#[test]
fn a_visitor_reads_what_is_public_in_a_record_of_its_own() {
    let f = Fixture::new();
    let (project, policy) = deploy_tasks(&f, |root| {
        projects::public(root);
        projects::fill(root, "web/tasks", &["owned=2"]);
    });
    f.replace_directory(&owned::directory(&f, &policy));
    f.activate(&project, 0);
    let host = f.start(&project);
    let url = host.address.as_str();
    let body = VALUE.replace(r#""version":0,"#, "");
    let made = request(url, &f.owner, "POST", "/tasks", &body, 200);
    let one = format!("/desk/{}/", made["key"].as_str().unwrap());
    let shown = |notes: &str| (200, format!("<h1>Paint &lt;it&gt;</h1><p>Version 1, {notes}</p>"));
    // The third person has a token and no records of their own.
    for (token, notes) in [("", "notes hidden"), (&f.owner, PRIVATE), (&f.editor, "notes hidden"), (&f.member, "notes hidden")] {
        let (code, _, main) = page(url, token, &one, "");
        assert_eq!((code, main), shown(notes));
        assert_eq!(page(url, token, "/desk/other/", "").0, 404);
    }
}

const FORM: &str = "Content-Type: application/x-www-form-urlencoded\r\nSec-Fetch-Site: same-origin\r\n";

/// A browser has a random cookie, and the database a row that names nobody without the key.
#[test]
fn a_browser_signs_in_and_out() {
    let mut f = Fixture::new();
    let (project, policy) = tasks_with(&f, projects::desk);
    let host = f.start(&project);
    let url = host.address.as_str();
    request(url, &f.owner, "PUT", TASK, VALUE, 200);
    let rows = format!("SELECT id, sealed, ends > now() + interval '11 hours 59 minutes' AND ends <= now() + interval '12 hours' FROM aiv_tx_{}.sessions ORDER BY ends", f.ns);
    let table = format!("aiv_tx_{}.sessions", f.ns);
    let mut admin = Client::connect(&f.admin_url, NoTls).unwrap();
    let count = |admin: &mut Client| admin.query(&rows, &[]).unwrap().len();
    let enter = |form: &str, cookie: &str| ask(url, "", "POST", "/aiv/session", &format!("{FORM}{cookie}"), form);
    let name = format!("aiv-session-{}", url.split_once(':').unwrap().1);
    // The page that asks for the token comes back for one that nobody has, and no session begins.
    for token in ["", "nonsense", &secret()] {
        let (code, head, main) = enter(&format!("token={token}&Back=%2Fdesk%2Fa%2F"), "");
        assert_eq!((code, main.as_str()), (401, "<h1>Sign in</h1>"));
        assert!(!head.contains("Set-Cookie"), "{head}");
    }
    // Another website cannot sign somebody in, and only the two addresses take a form.
    let form = format!("token={}", f.owner);
    for from in ["Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\n", "Origin: https://example.com\r\n", "Sec-Fetch-Site: same-site\r\n"] {
        let headers = format!("Content-Type: application/x-www-form-urlencoded\r\n{from}");
        assert_eq!(ask(url, "", "POST", "/aiv/session", &headers, &form).0, 400, "{from}");
    }
    assert_eq!(ask(url, "", "POST", "/aiv/session", "Content-Type: application/json\r\n", "{}").0, 400);
    assert_eq!(ask(url, "", "POST", "/desk/", FORM, &form).0, 405);
    assert_eq!(count(&mut admin), 0);
    let begin = |token: &str, back: &str, cookie: &str| {
        let (code, head, _) = enter(&format!("token=+{token}%0A&Back={back}"), cookie);
        assert_eq!((code, header(&head, "Cache-Control")), (303, "no-store"), "{head}");
        let set = header(&head, "Set-Cookie").to_owned();
        let value = set.strip_prefix(&format!("{name}=")).unwrap().split(';').next().unwrap().to_owned();
        assert_eq!(set, format!("{name}={value}; Path=/; Max-Age=43200; HttpOnly; SameSite=Lax"));
        assert_eq!(value.len(), 64);
        (value, header(&head, "Location").to_owned())
    };
    let (owner, place) = begin(&f.owner, "%2Fdesk%2Fa%2F", "");
    assert_eq!(place, "/desk/a/");
    // Only a page of this site is a place to go back to.
    for back in ["https%3A%2F%2Fexample.com%2F", "%2F%2Fexample.com%2F", "%2Fnowhere%2F", "%2Fdesk%2Fa%2F%0D%0AX%3A%201"] {
        assert_eq!(begin(&f.member, back, "").1, "/", "{back}");
    }
    let cookie = |value: &str| format!("Cookie: other=1; {name}={value}\r\n");
    let get = |value: &str, path: &str| {
        let (code, head, main) = page(url, "", path, &cookie(value));
        (code, main, head)
    };
    let (code, main, head) = get(&owner, "/desk/a/");
    assert_eq!((code, main), (200, format!("<h1>Paint &lt;it&gt;</h1><p>Version 1, {PRIVATE}</p>")));
    assert_eq!(header(&head, "Cache-Control"), "private, no-cache");
    assert!(head.contains("script-src 'self'"), "{head}");
    // Neither the cookie of another program nor the login of a proxy stands in the way.
    let mut socket = TcpStream::connect(url).unwrap();
    write!(socket, "GET /desk/a/ HTTP/1.1\r\nHost: {url}\r\nConnection: close\r\nAuthorization: Basic eDp5\r\nCookie: x=").unwrap();
    socket.write_all(b"\xff\xfe; ").unwrap();
    write!(socket, "{name}={owner}\r\n\r\n").unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
    assert_eq!(enter("token=%FF%FE", "").0, 400);
    // A copy of the table has neither the cookie nor the token.
    let all = admin.query(&rows, &[]).unwrap();
    assert_eq!(all.len(), 5);
    for row in &all {
        assert!(row.get::<_, bool>(2));
        let (id, sealed): (Vec<u8>, Vec<u8>) = (row.get(0), row.get(1));
        let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(get(&id, "/desk/a/").0, 401);
        let known = digest(&f.owner);
        assert!(!sealed.windows(8).any(|part| known.as_bytes().windows(8).any(|own| own == part)));
    }
    // The routes in JSON take a token and never a cookie, which a browser sends by itself.
    let (code, _, _) = page(url, "", TASK, &cookie(&owner));
    assert_eq!(code, 403);
    // A row of another person under this id does not open.
    let id = |value: &str| {
        let hex: Vec<u8> = (0..32).map(|at| u8::from_str_radix(&value[2 * at..2 * at + 2], 16).unwrap()).collect();
        Sha256::digest(hex).to_vec()
    };
    let (member, _) = begin(&f.member, "", "");
    let swap = format!("UPDATE {table} SET sealed = (SELECT sealed FROM {table} WHERE id = $1) WHERE id = $2");
    admin.execute(&swap, &[&id(&owner), &id(&member)]).unwrap();
    assert_eq!(get(&member, "/desk/a/").0, 401);
    // The login of the service adds and deletes a row, and changes none.
    let mut service = Client::connect(&f.db, NoTls).unwrap();
    let refused = service.execute(&format!("UPDATE {table} SET ends = now()"), &[]).unwrap_err();
    assert_eq!(refused.code().unwrap().code(), "42501");
    // A browser has one session. Another sign-in ends it, and takes away what has ended.
    admin.execute(&format!("UPDATE {table} SET ends = now() WHERE id <> $1"), &[&id(&owner)]).unwrap();
    assert_eq!(get(&member, "/desk/a/").0, 401);
    let (again, _) = begin(&f.owner, "", &cookie(&owner));
    assert_eq!((get(&owner, "/desk/a/").0, get(&again, "/desk/a/").0), (401, 200));
    assert_eq!(count(&mut admin), 1);
    // Whoever signs out leaves nothing behind, not in the database and not in the browser.
    let (code, head, _) = ask(url, "", "POST", "/aiv/session/end", &format!("{FORM}{}", cookie(&again)), "Back=%2F");
    assert_eq!((code, header(&head, "Location"), header(&head, "Clear-Site-Data")), (303, "/", "\"cache\""));
    assert_eq!(header(&head, "Set-Cookie"), format!("{name}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"));
    assert_eq!((get(&again, "/desk/a/").0, count(&mut admin)), (401, 0));
    assert_eq!(ask(url, "", "POST", "/aiv/session/end", FORM, "").0, 303);
    // Whoever takes a token away ends the sessions that it opened.
    let (editor, _) = begin(&f.editor, "", "");
    assert_eq!(get(&editor, "/desk/a/").0, 200);
    f.directory(&policy, 0, &[], true);
    f.activate(&project, 1);
    assert_eq!(get(&editor, "/desk/a/").0, 401);
    // Another key opens no row of before.
    let (owner, _) = begin(&f.owner, "", "");
    drop(host);
    f.rotate_and_audit(&project, 1);
    let host = f.start(&project);
    let port = host.address.split_once(':').unwrap().1;
    assert_eq!(page(&host.address, "", "/desk/a/", &format!("Cookie: aiv-session-{port}={owner}\r\n")).0, 401);
    assert_eq!(page(&host.address, &f.owner, "/desk/a/", "").0, 200);
}

/// A service gets its first pages in a namespace that exists, and it can lose them again.
#[test]
fn a_deployment_adds_the_table_of_the_sessions() {
    let f = Fixture::new();
    let (project, _) = tasks_with(&f, |root| projects::fill(root, "web/tasks", &["list=true"]));
    let without = f.root.path().join("without");
    projects::copy(&project, &without);
    projects::desk(&project);
    let forgotten = f.cli(&project, "audit").output().unwrap();
    let said = String::from_utf8(forgotten.stderr).unwrap();
    assert!(said.contains("no table for their sessions. Run aivk deploy once more"), "{said}");
    assert!(!f.cli(&project, "serve").output().unwrap().status.success());
    output(&mut f.cli(&project, "deploy"), true);
    output(&mut f.cli(&project, "deploy"), true);
    for root in [&project, &without] {
        output(f.cli(root, "audit").arg("--json"), true);
        let host = f.start(root);
        request(&host.address, &f.owner, "GET", "/tasks", "", 200);
    }
    // One right more than the service needs is found, whether or not it has pages.
    let mut admin = Client::connect(&f.admin_url, NoTls).unwrap();
    admin.batch_execute(&format!("GRANT UPDATE ON aiv_tx_{}.sessions TO {}", f.ns, f.login)).unwrap();
    for root in [&project, &without] {
        output(f.cli(root, "audit").arg("--json"), false);
    }
}

/// With publications a draft is no public record, and it looks like one that does not exist.
#[test]
fn a_draft_is_not_public() {
    let f = Fixture::new();
    let (project, policy) = tasks_with(&f, |root| {
        projects::public(root);
        for (file, from, to) in [
            ("src/domain.aivl", "Open | Done", "Draft | Published"),
            ("src/task.aivl", "next.status == Open", "next.status == Draft"),
            ("src/task.aivl", "old.status == Open && next == Task(..old, status: Done)", "next.title == old.title"),
            ("src/task.aivl", "task.status == Done", "task.status == Published"),
        ] {
            projects::edit(root, file, from, to);
        }
        projects::fill(root, "access/task", &["publish.field=status", "publish.minimum=1"]);
        // This view decides itself what it reads for whom.
        let own = "case person.signed_in() || after == Ok(\"all\")\n    True -> after |> task.list tasks Ok\n    False -> Ok(frame(\"Tasks\", []))";
        projects::edit(root, "src/site.aivl", "after |> task.list tasks Ok", own);
    });
    let host = f.start(&project);
    let url = host.address.as_str();
    let draft = VALUE.replace("Open", "Draft");
    request(url, &f.owner, "PUT", TASK, &draft, 200);
    assert_eq!(page(url, "", "/desk/a/", "").0, 404);
    assert_eq!(page(url, &f.member, "/desk/a/", "").0, 200);
    // The host stops a view that reads for nobody what is for a person.
    assert_eq!(page(url, "", "/desk/", "").2, "<h1>Tasks</h1>");
    assert_eq!(page(url, "", "/desk/?after=all", "").0, 401);
    assert!(page(url, &f.member, "/desk/", "").2.contains("<li>"));
    f.directory(&policy, 1, &["cam"], false);
    f.activate(&project, 1);
    request(url, &f.editor, "POST", "/tasks/a/publish", r#"{"id":"out","version":1}"#, 200);
    assert_eq!(page(url, "", "/desk/a/", "").2, "<h1>Paint &lt;it&gt;</h1><p>Version 2, notes hidden</p>");
}

/// Each question of a view is a transaction, so a page has a limit for them. The operator
/// learns which page asked too much.
#[test]
fn a_page_asks_the_service_at_most_thirty_two_times() {
    let f = Fixture::new();
    let (project, _) = tasks_with(&f, projects::desk);
    let mut host = f.start_with_trace(&project, true);
    let url = host.address.clone();
    let (code, _, main) = page(&url, &f.owner, "/many/32/", "");
    assert_eq!((code, main.matches("none").count()), (200, 32));
    let (code, _, main) = page(&url, &f.owner, "/many/33/", "");
    assert_eq!((code, main.as_str()), (500, "<h1>Later</h1>"));
    host.child.kill().unwrap();
    let mut said = String::new();
    host.child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
    assert!(said.contains(r#""event":"page_failed""#) && said.contains(r#""page":"Many""#) && said.contains(r#""why":"asks""#), "{said}");
    assert!(!said.contains("none33") && !said.contains(&f.owner), "{said}");
}
