//! The pages and the forms of a service whose people are in the database, with one kind of
//! record of which each person has their own.
use super::service::{App, token};
use crate::leaks;
use crate::projects::{self, ask, header, page, sending};
use serde_json::{Value, json};

pub(super) fn send(url: &str, name: &str, path: &str, body: &str) -> (u16, String, String) {
    let kind = "Content-Type: application/x-www-form-urlencoded\r\nSec-Fetch-Site: same-origin\r\n";
    ask(url, &secret(name), "POST", path, kind, body)
}

pub(super) fn get(url: &str, name: &str, path: &str) -> (u16, String) {
    let (code, _, main) = page(url, &secret(name), path, "");
    (code, main)
}

/// A visitor has no name and no token.
fn secret(name: &str) -> String {
    match name {
        "" => String::new(),
        name => token(name),
    }
}

/// What the browser keeps of this answer.
fn kept(head: &str) -> String {
    let set = head.lines().filter_map(|line| line.strip_prefix("Set-Cookie: "));
    let all: Vec<_> = set.map(|line| line.split(';').next().unwrap()).collect();
    format!("Cookie: {}\r\n", all.join("; "))
}

/// Whoever may create a record through JSON may do so through a form, as many as there.
#[test]
fn a_form_adds_a_record_once() {
    let app = App::of("tasks", &["alice", "bob"], |root| {
        projects::adding(root);
        // Everybody owns what they read here, so a view gets the notes as they are.
        projects::edit(root, "src/site.aivl", "noted(found.value.notes)", "found.value.notes");
        projects::edit(root, "src/site.aivl", "noted notes = case notes\n  Ok(text) -> text\n  Error(Nil) -> \"notes hidden\"\n", "");
        projects::doors(root);
    });
    let host = app.serve();
    let url = host.address();
    let form = |name: &str, title: &str| sending(&get(url, name, "/").1, "add", &[("title", title)]);
    // A visitor finds the way in on the first page, and is there again with the form to add.
    let (code, main) = get(url, "", "/");
    assert!(code == 200 && main.contains("name=\"Back\" value=\"/\"") && !main.contains("Leave") && !main.contains("value=\"add "), "{main}");
    let kind = "Content-Type: application/x-www-form-urlencoded\r\nSec-Fetch-Site: same-origin\r\n";
    let (code, head, _) = ask(url, "", "POST", "/aiv/session", kind, &format!("Back=%2F&token={}", token("alice")));
    assert_eq!((code, header(&head, "Location")), (303, "/"));
    let session = kept(&head);
    let (_, _, main) = page(url, "", "/", &session);
    assert!(main.contains("value=\"add ") && main.contains("Leave") && !main.contains("sign-in"), "{main}");
    // The page has values for this person, so no browser fetches it before somebody opens it.
    let (_, head, _) = page(url, &token("alice"), "/", "");
    assert!(!head.contains("ETag") && !head.contains("Speculation-Rules"), "{head}");
    let first = form("alice", "One");
    let (code, head, _) = send(url, "alice", "/", &first);
    assert_eq!(code, 303, "{head}");
    let place = header(&head, "Location");
    let main = page(url, &token("alice"), place, &kept(&head)).2;
    assert!(main.contains(">Added.</p><h1>One</h1>") && main.contains("<p>Version 1, Mine</p>"), "{main}");
    let (code, again, _) = send(url, "alice", "/", &first);
    assert_eq!((code, header(&again, "Location")), (303, place));
    // Nobody has changed anything, so the page says that this form was sent before.
    let (code, _, main) = send(url, "alice", "/", &first.replace("One", "Two"));
    assert!(code == 409 && main.contains(">Nothing here has this form already.</p>") && main.contains("value=\"Two\""), "{main}");
    assert_eq!(send(url, "alice", "/", &first.replace("status=open", "status=done")).0, 409);
    assert_eq!(send(url, "bob", "/", &first).0, 409);
    let (code, _, main) = send(url, "alice", "/", &form("alice", "taken"));
    assert_eq!(code, 303, "{main}");
    // Two is what each person may have.
    let (code, _, main) = send(url, "alice", "/", &form("alice", "Three"));
    assert_eq!(code, 422);
    assert!(main.contains(" cannot change now.</p>") && main.contains("value=\"Three\""), "{main}");
    let list = host.get("alice", "");
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    // Who owns a record changes it, and for somebody else it is not there.
    let body = sending(&get(url, "alice", place).1, "rename", &[("title", "Mine")]);
    assert_eq!(send(url, "bob", place, &body).0, 404);
    for _ in 0..2 {
        assert_eq!(send(url, "alice", place, &body).0, 303);
    }
    assert_eq!(send(url, "alice", place, &body.replace("Mine", "Other")).0, 409);
    let main = get(url, "alice", place).1;
    assert!(main.starts_with("<h1>Mine</h1>") && main.contains("<p>Version 2, Mine</p>"), "{main}");
    // The operator takes the key of Alice away, and her browser still has the session. To every form she
    // hears what a visitor hears, also to one of somebody else and to one that is out of date.
    app.ok(&mut app.command(&["people", "remove", "alice"]), None);
    for theirs in [form("bob", "Theirs"), first, body] {
        let [visitor, former] = ["", session.as_str()].map(|cookie| {
            let (code, _, main) = ask(url, "", "POST", "/", &format!("{kind}{cookie}"), &theirs);
            (code, main)
        });
        assert!(visitor.0 == 401 && visitor == former, "{former:?}");
    }
    // No page says that the session was a real one either, also not one that asks the service nothing.
    for path in ["/", "/desk/", "/desk/a%20b/", "/nowhere/"] {
        let [visitor, former] = ["", session.as_str()].map(|cookie| {
            let (code, head, main) = page(url, "", path, cookie);
            (code, header(&head, "Cache-Control").to_owned(), header(&head, "Content-Security-Policy").to_owned(), main)
        });
        assert_eq!(visitor, former, "{path}");
    }
}

/// Everybody reads what is public in a record of one person, and nobody else its notes.
#[test]
fn a_visitor_reads_what_is_public_in_a_record_of_its_own() {
    let app = App::of("tasks", &["alice", "bob"], |root| {
        projects::public(root);
        projects::fill(root, "web/tasks", &["owned=2"]);
        projects::fill(root, "access/task", &["about.whom=owner"]);
    });
    let host = app.serve();
    let body = json!({"id":"one","value":{"title":"Paint <it>","status":"Open","effort":3,"notes":"Mine"}});
    let made = host.ask("alice", "POST", "", &body).1;
    let one = format!("/desk/{}/", made["key"].as_str().unwrap());
    for (name, notes) in [("", "notes hidden"), ("alice", "Mine"), ("bob", "notes hidden")] {
        let shown = format!("<h1>Paint &lt;it&gt;</h1><p>Version 1, {notes}</p>");
        assert_eq!(get(host.address(), name, &one), (200, shown));
        assert_eq!(get(host.address(), name, "/desk/other/").0, 404);
    }
    // The address in JSON gives the same.
    let path = format!("/{}", made["key"].as_str().unwrap());
    for name in ["", "bob"] {
        assert_eq!(host.ask(name, "GET", &path, &Value::Null).1["value"], json!({"title":"Paint <it>"}));
    }
}

/// What is wrong on a page goes into the report of a deployment and does not hold it back. A service
/// that gives a field away does, and then nothing of it is in the database.
#[test]
fn a_deployment_says_what_is_wrong_and_stops_for_a_field_of_others() {
    let app = App::empty("desk");
    leaks::unloaded(app.project());
    let path = format!("{}:{}", leaks::giving(app.project()).display(), std::env::var("PATH").unwrap());
    let given = "learn notes, which only its owner may read: the service gives it to the page One.";
    let (ok, out, err) = app.told(app.kit("deploy").env("PATH", path), None);
    assert!(!ok && out.is_empty() && err.contains("Y042 · ") && err.contains(given), "{out}{err}");
    app.refused(&mut app.kit("audit"), "P404", "");
    let done = app.ok(&mut app.kit("deploy"), None);
    let found = done["findings"].as_array().unwrap();
    assert!(done["ok"] == true && found.len() == 2 && found.iter().all(|one| one["code"] == "H009"), "{done:#}");
}
