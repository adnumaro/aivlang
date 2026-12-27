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
        assert_eq!(get(&secret(), path), if path == "/many/0/" { (200, "<h1>Many</h1>".into()) } else { shut.clone() }, "{path}");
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
    assert_eq!(header(&head, "Vary"), "Accept-Encoding, Cookie");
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
