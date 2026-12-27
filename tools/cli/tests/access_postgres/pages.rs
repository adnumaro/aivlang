//! Pages of a service show each person what they may read, and nothing to anybody else.
use super::*;
use projects::{header, page};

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
    // Whoever loses their place in the directory loses the page with the next request.
    let (_, head, _) = page(url, &f.editor, "/desk/a/", "");
    let tag = format!("If-None-Match: {}\r\n", header(&head, "ETag"));
    f.directory(&policy, 0, &[], true);
    f.activate(&project, 1);
    assert_eq!(page(url, &f.editor, "/desk/a/", &tag).0, 401);
    assert_eq!(get(&f.editor, "/desk/"), shut);
    assert_eq!(page(url, &f.member, "/desk/a/", &tag).0, 304);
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
