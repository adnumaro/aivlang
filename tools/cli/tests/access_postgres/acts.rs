//! A form that a page shows is sent back, and the service does what the contract says.
use super::*;
use projects::{ask, header, page, sending};

const TASK: &str = "/tasks/a";
const ONE: &str = "/desk/a/";
const STALE: &str = "Somebody changed it. Here it is as it is now.";

fn task(version: u32, title: &str) -> String {
    json!({"id":format!("json{version}"),"version":version,"value":{"title":title,"status":"Open","effort":3,"notes":"private-content-marker"}}).to_string()
}

/// A service with one task, and what a person can do there.
struct Shop {
    f: Fixture,
    project: PathBuf,
    host: Host,
}

impl Shop {
    fn new() -> Shop {
        Shop::with(|_| {})
    }

    fn with(more: impl FnOnce(&Path)) -> Shop {
        let f = Fixture::new();
        let (project, _) = tasks_with(&f, |root| {
            projects::acting(root);
            more(root);
        });
        let host = f.start(&project);
        request(&host.address, &f.owner, "PUT", TASK, &task(0, "Paint"), 200);
        Shop { f, project, host }
    }

    fn get(&self, token: &str, path: &str, headers: &str) -> (u16, String, String) {
        page(&self.host.address, token, path, headers)
    }

    /// The form of this act on a page, filled in by a person.
    fn form(&self, token: &str, path: &str, act: &str, typed: &[(&str, &str)]) -> String {
        let (code, _, main) = self.get(token, path, "");
        assert_eq!(code, 200, "{main}");
        sending(&main, act, typed)
    }

    fn send(&self, token: &str, path: &str, body: &str) -> (u16, String, String) {
        send(&self.host.address, token, path, body)
    }

    fn stored(&self) -> Value {
        request(&self.host.address, &self.f.owner, "GET", TASK, "", 200)
    }
}

fn send(url: &str, token: &str, path: &str, body: &str) -> (u16, String, String) {
    let kind = "Content-Type: application/x-www-form-urlencoded\r\nSec-Fetch-Site: same-origin\r\n";
    ask(url, token, "POST", path, kind, body)
}

/// The cookie that an answer sets, as the browser sends it back.
fn kept(head: &str) -> String {
    let set = header(head, "Set-Cookie").split(';').next().unwrap();
    format!("Cookie: {set}\r\n")
}

/// The number of a task counts what its reader could see. The notes are for the owner alone, so a
/// member hears of no change: not from the record, not from a list and not from a page.
#[test]
fn a_member_has_a_number_of_their_own() {
    let mut shop = Shop::new();
    let (url, owner, member) = (&shop.host.address, shop.f.owner.as_str(), shop.f.member.as_str());
    let numbers = || [owner, member].map(|token| {
        let one = request(url, token, "GET", TASK, "", 200)["version"].as_i64().unwrap();
        assert_eq!(request(url, token, "GET", "/tasks", "", 200)["items"][0]["version"], one);
        one
    });
    assert_eq!(numbers(), [1, 1]);
    let (_, head, before) = shop.get(member, ONE, "");
    let tag = format!("If-None-Match: {}\r\n", header(&head, "ETag"));
    // Two notes, each one sent twice. The form carries the number of the owner.
    for (number, notes) in [(1, "one"), (2, "two")] {
        let body = shop.form(owner, ONE, "note", &[("notes", notes)]);
        assert!(body.contains(&format!("Version={number}&")), "{body}");
        for _ in 0..2 {
            assert_eq!(shop.send(owner, ONE, &body).0, 303);
        }
    }
    assert_eq!(numbers(), [3, 1]);
    assert_eq!((shop.get(member, ONE, &tag).0, shop.get(member, ONE, "").2), (304, before));

    let put = |body: &str, status: u16| request(url, owner, "PUT", TASK, body, status);
    let door = task(3, "Door");
    let first = put(&door, 200);
    assert_eq!((&first["version"], numbers()), (&json!(4), [4, 2]));
    // The same value once more is a version in the table and a change for nobody.
    let same = task(4, "Door");
    assert_eq!((&put(&same, 200)["version"], numbers()), (&json!(4), [4, 2]));
    let next = put(&task(4, "Gate").replace("json4", "next"), 200);
    assert_eq!((&next["version"], numbers()), (&json!(5), [5, 3]));
    // A request that comes again has its first answer. With another value or another number it is none.
    assert_eq!((put(&door, 200), &put(&same, 200)["version"]), (first, &json!(4)));
    put(&door.replace("Door", "Wall"), 403);
    put(&door.replace("\"version\":3", "\"version\":1"), 403);
    put(&task(4, "Late").replace("json4", "late"), 403);
    assert_eq!(numbers(), [5, 3]);
    let rows = format!("SELECT count(*) FROM aiv_tx_{}.ledger", shop.f.ns);
    assert_eq!(shop.f.admin.query_one(&rows, &[]).unwrap().get::<_, i64>(0), 6);
}

#[test]
fn a_form_changes_the_record_and_says_so_once() {
    let shop = Shop::new();
    let owner = shop.f.owner.as_str();
    let (code, head, main) = shop.get(owner, ONE, "");
    assert_eq!(code, 200);
    // A form has values for one use and one person, so nobody keeps its page.
    assert_eq!(header(&head, "Cache-Control"), "private, no-cache");
    assert!(!head.contains("ETag") && head.contains("script-src 'self'"), "{head}");
    assert!(main.contains("name=\"Version\" value=\"1\"") && !main.contains("Unknown\" role"), "{main}");
    let body = sending(&main, "rename", &[("title", "Paint <it>")]);
    let (code, head, _) = shop.send(owner, ONE, &body);
    assert_eq!((code, header(&head, "Location"), header(&head, "Cache-Control")), (303, ONE, "no-store"), "{head}");
    let stored = shop.stored();
    assert_eq!((&stored["version"], &stored["value"]["title"], &stored["value"]["notes"]), (&json!(2), &json!("Paint <it>"), &json!(PRIVATE)));
    // The words travel in a sealed cookie to that page, for this person, and are said once.
    let cookie = kept(&head);
    assert!(!cookie.contains("Paint"), "{cookie}");
    let said = "<p role=\"status\" tabindex=\"-1\" autofocus=\"\">Now it is Paint &lt;it&gt;.</p><h1>Paint &lt;it&gt;</h1>";
    for (token, path, says) in [(owner, ONE, true), (owner, "/desk/", false), (&shop.f.member, ONE, false)] {
        let (code, head, main) = shop.get(token, path, &cookie);
        assert_eq!((code, main.starts_with(said), head.contains("Max-Age=0")), (200, says, says), "{path} {main}");
        assert!(!says || !head.contains("ETag"));
    }
    let (_, _, main) = shop.get(owner, ONE, "");
    assert!(main.starts_with("<h1>Paint &lt;it&gt;</h1>"), "{main}");
    // A second press sends the same form again. It is done, and nothing happens twice.
    for _ in 0..2 {
        assert_eq!(shop.send(owner, ONE, &body).0, 303);
    }
    assert_eq!(shop.stored()["version"], 2);
    // An act that changes nothing leads to its page, for a visitor too.
    for token in [owner, ""] {
        let body = shop.form(token, "/", "find", &[("name", "a b")]);
        assert!(!body.contains("Offer"), "{body}");
        let (code, head, _) = shop.send(token, "/", &body);
        assert_eq!((code, header(&head, "Location")), (303, "/desk/a%20b/"));
        assert!(!head.contains("Set-Cookie"));
    }
    // A field that may stay empty is the empty text in the record.
    let body = shop.form(owner, ONE, "note", &[("notes", " ")]);
    assert_eq!(shop.send(owner, ONE, &body).0, 303);
    assert_eq!(shop.stored()["value"]["notes"], "");
    // An act leads back to the page with its form, as it was.
    let list = "/desk/?after=0";
    let body = shop.form(owner, list, "finish", &[]);
    let old = shop.form(owner, ONE, "rename", &[("title", "Late")]);
    let (code, head, _) = shop.send(owner, list, &body);
    assert_eq!((code, header(&head, "Location")), (303, list));
    assert!(shop.get(owner, list, &kept(&head)).2.contains(">Finished.</p><h1>Tasks</h1>"));
    assert_eq!(shop.stored()["value"]["status"], "Done");
    // The rule says why it refuses, and the program says it to the person in words of its own.
    let (code, _, main) = shop.send(owner, ONE, &old);
    assert!(code == 409 && main.contains(STALE), "{main}");
    let (code, _, main) = shop.send(owner, ONE, &sending(&main, "rename", &[]));
    assert!(code == 422 && main.contains(">This task cannot change now.</p>") && !main.contains("bad_transition"), "{main}");
}

/// The service puts the conflict in the submitted form and the eventual confirmation after the heading.
#[test]
fn a_retry_uses_the_form_error_and_the_page_message_once() {
    let shop = Shop::with(|root| {
        projects::edit(root, "src/site.aivl", "html.h1(title), ..parts", "html.h1(title), html.page_message, ..parts");
        projects::edit(root, "src/site.aivl", "html.submit(\"Rename\")", "html.form_error, html.submit(\"Rename\")");
    });
    let owner = shop.f.owner.as_str();
    let old = shop.form(owner, ONE, "rename", &[("title", "Mine")]);
    request(&shop.host.address, owner, "PUT", TASK, &task(1, "Theirs"), 200);
    let (code, _, main) = shop.send(owner, ONE, &old);
    assert_eq!(code, 409);
    let form = main.split_once("id=\"rename\">").unwrap().1.split_once("</form>").unwrap().0;
    assert_eq!(main.matches(STALE).count(), 1, "{main}");
    assert!(form.find("name=\"title\"").unwrap() < form.find(STALE).unwrap(), "{form}");
    assert!(form.find(STALE).unwrap() < form.find("Rename").unwrap(), "{form}");
    let (code, head, _) = shop.send(owner, ONE, &sending(&main, "rename", &[]));
    assert_eq!(code, 303);
    let (code, _, main) = shop.get(owner, ONE, &kept(&head));
    assert_eq!(code, 200);
    assert!(main.starts_with("<h1>Mine</h1><p role=\"status\" tabindex=\"-1\" autofocus=\"\">Now it is Mine.</p>"), "{main}");
    assert_eq!(main.matches("Now it is Mine.").count(), 1);
    assert!(!main.contains(STALE));
}

/// The page comes back with what the person typed and with the words at the right place.
#[test]
fn a_refused_form_keeps_what_somebody_typed() {
    let shop = Shop::new();
    let owner = shop.f.owner.as_str();
    let of = |token: &str, title: &str| shop.form(token, ONE, "rename", &[("title", title)]);
    let old = of(owner, "Mine <1>");
    // An empty field, and the rule of the service.
    for (token, title, code, says) in [
        (owner, " ", 422, "<strong id=\"rename-title-error\">Fill this in.</strong>"),
        (owner, "taken", 422, "<strong id=\"rename-title-error\">This title is taken.</strong>"),
    ] {
        let (given, head, main) = shop.send(token, ONE, &of(token, title));
        assert_eq!(given, code, "{main}");
        assert!(main.contains(says) && main.contains(&format!("name=\"title\" aria-required=\"true\"")) && main.contains(&format!("value=\"{title}\"")), "{main}");
        assert_eq!((header(&head, "Cache-Control"), head.contains("ETag")), ("private, no-cache", false));
        assert_eq!(shop.stored()["version"], 1);
    }
    // Somebody was faster. The form comes back with the text, for the version of now.
    request(&shop.host.address, owner, "PUT", TASK, &task(1, "Theirs"), 200);
    let (code, _, main) = shop.send(owner, ONE, &old);
    assert_eq!(code, 409);
    assert!(main.contains(STALE) && main.contains("value=\"Mine &lt;1&gt;\"") && main.contains("<h1>Theirs</h1>") && main.contains("name=\"Version\" value=\"2\""), "{main}");
    assert_eq!(shop.stored()["value"]["title"], "Theirs");
    assert_eq!(shop.send(owner, ONE, &sending(&main, "rename", &[])).0, 303);
    assert_eq!(shop.stored()["value"]["title"], "Mine <1>");
    // The same form with another text is another wish, and it is never answered as done.
    let once = of(owner, "First");
    assert_eq!(shop.send(owner, ONE, &once).0, 303);
    let (code, _, main) = shop.send(owner, ONE, &once.replace("First", "Second"));
    assert!(code == 409 && main.contains(">This task has this form already.</p>") && main.contains("value=\"Second\""), "{main}");
    assert_eq!(shop.stored()["value"]["title"], "First");
    // A repetition is still the first one after somebody else has changed another field.
    let mut next: Value = serde_json::from_str(&task(4, "First")).unwrap();
    next["value"]["effort"] = json!(8);
    request(&shop.host.address, owner, "PUT", TASK, &next.to_string(), 200);
    assert_eq!(shop.send(owner, ONE, &once).0, 303);
    assert_eq!(shop.stored()["version"], 5);
    // Without a person there is the page to sign in, which leads back to this one.
    let (code, _, main) = shop.send("", ONE, &once);
    assert!(code == 401 && main.contains("name=\"Back\" value=\"/desk/a/\"") && main.contains("<h1>This task needs a key</h1>"), "{code} {main}");
}

/// A page shows a form only to somebody whom the service would let send it: for this record, and
/// now. A visitor gets none that changes something. An act that changes nothing is for everybody.
#[test]
fn a_page_offers_an_act_only_to_who_may_do_it() {
    let shop = Shop::new();
    let forms = |token: &str, path: &str| {
        let (code, head, main) = shop.get(token, path, "");
        assert_eq!(code, 200, "{main}");
        // Without a hidden value the same page can come from the memory of the browser.
        assert_eq!(head.contains("ETag"), !main.contains("Offer"), "{head}");
        main.matches("<form").count()
    };
    let (owner, member, editor) = (shop.f.owner.as_str(), shop.f.member.as_str(), shop.f.editor.as_str());
    for (token, path, count) in [(owner, ONE, 3), (member, ONE, 0), (editor, ONE, 0), (owner, "/desk/", 1), (member, "/desk/", 0), ("", "/", 1), (member, "/", 1)] {
        assert_eq!(forms(token, path), count, "{path}");
    }
    // The rights change between the page and the act. The words stand where the form was not.
    let body = shop.form(owner, ONE, "rename", &[("title", "Ours")]);
    let file = shop.f.root.path().join("directory");
    let mut roles: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let own = roles["records"]["a"].clone();
    let (first, second) = (own["owner"].clone(), own["members"][0].clone());
    roles["records"]["a"]["owner"] = second;
    roles["records"]["a"]["members"] = json!([first]);
    shop.f.replace_directory(&roles);
    shop.f.activate(&shop.project, 1);
    let (code, _, main) = shop.send(owner, ONE, &body);
    assert_eq!(code, 403, "{main}");
    assert!(main.starts_with("<p role=\"alert\" tabindex=\"-1\" autofocus=\"\">Renaming is not allowed.</p><h1>Paint</h1>") && !main.contains("<form"), "{main}");
    assert_eq!((forms(owner, ONE), forms(member, ONE)), (0, 3));
}

/// Every page has both forms of the session in its source. A visitor gets the one to sign in and a
/// person the one to leave, and nobody who keeps the page of one shows it to the other.
#[test]
fn a_page_offers_the_way_in_to_a_visitor_and_the_way_out_to_a_person() {
    let shop = Shop::with(projects::doors);
    let owner = shop.f.owner.as_str();
    // Whether the form to sign in is there, and whether the button to leave is.
    let forms = |main: &str| (main.matches("action=\"/aiv/session\"").count(), main.matches("action=\"/aiv/session/end\"").count());
    let (code, visitor, main) = shop.get("", "/", "");
    assert_eq!((code, forms(&main), header(&visitor, "Cache-Control")), (200, (1, 0), "public, max-age=0, s-maxage=60"), "{main}");
    assert!(main.contains("name=\"Back\" value=\"/\"") && !visitor.contains("Speculation-Rules"), "{visitor}{main}");
    // A key that nobody has makes no person, also where the view asks nothing.
    let (code, head, other) = shop.get(&secret(), "/", "");
    assert_eq!((code, other, header(&head, "ETag")), (200, main, header(&visitor, "ETag")));
    let (code, person, main) = shop.get(owner, "/", "");
    assert_eq!((code, forms(&main), header(&person, "Cache-Control")), (200, (0, 1), "private, no-cache"), "{main}");
    let tags = [&visitor, &person].map(|head| header(head, "ETag"));
    assert_ne!(tags[0], tags[1]);
    for (token, tag, wanted) in [("", tags[0], 304), ("", tags[1], 200), (owner, tags[0], 200), (owner, tags[1], 304)] {
        assert_eq!(shop.get(token, "/", &format!("If-None-Match: {tag}\r\n")).0, wanted);
    }
    // The page that asks for a key, one that reads, one that is not there and one that fails. The
    // last one is made before anybody asks, so it has neither.
    for (token, path, code, wanted) in [
        ("", ONE, 401, (1, 0)), (owner, ONE, 200, (0, 1)), (&shop.f.member, ONE, 200, (0, 1)), (&shop.f.member, "/desk/", 200, (0, 1)),
        ("", "/nowhere/", 404, (1, 0)), (owner, "/nowhere/", 404, (0, 1)), (&secret(), "/nowhere/", 404, (1, 0)), (owner, "/other/a/", 500, (0, 0)),
    ] {
        let (given, _, main) = shop.get(token, path, "");
        assert_eq!((given, forms(&main)), (code, wanted), "{path} {main}");
    }
    // With a cookie, before and after somebody leaves.
    let (_, head, _) = shop.send("", "/aiv/session", &format!("Back=%2F&token={owner}"));
    let cookie = kept(&head);
    assert_eq!(forms(&shop.get("", "/", &cookie).2), (0, 1));
    let kind = format!("Content-Type: application/x-www-form-urlencoded\r\n{cookie}");
    assert_eq!(ask(&shop.host.address, "", "POST", "/aiv/session/end", &kind, "").0, 303);
    assert_eq!(forms(&shop.get("", "/", &cookie).2), (1, 0));
    // An act that is refused comes back on a page of the same person.
    let body = shop.form(owner, ONE, "rename", &[("title", "taken")]);
    let (code, _, main) = shop.send(owner, ONE, &body);
    assert_eq!((code, forms(&main)), (422, (0, 1)));
}

/// The service does nothing that no page has offered to this person, whatever somebody writes
/// into a request by hand.
#[test]
fn a_request_that_no_page_offered_changes_nothing() {
    let shop = Shop::new();
    let (owner, member, editor) = (shop.f.owner.as_str(), shop.f.member.as_str(), shop.f.editor.as_str());
    let b = "/tasks/b";
    request(&shop.host.address, owner, "PUT", b, &task(0, "Other"), 200);
    let rename = shop.form(owner, ONE, "rename", &[("title", "Mine")]);
    let finish = shop.form(owner, ONE, "finish", &[]);
    let without = |body: &str, name: &str| {
        let all = body.split('&').filter(|pair| !pair.starts_with(&format!("{name}=")));
        all.collect::<Vec<_>>().join("&")
    };
    let with = |body: &str, from: &str, to: &str| {
        assert!(body.contains(from), "{from} {body}");
        body.replace(from, to)
    };
    let hand = "Act=finish%20finish&Version=1&Once=mine&key=a&status=done";
    for (what, token, body) in [
        ("another record", owner, with(&rename, "key=a", "key=b")),
        ("another act with this offer", owner, with(&rename, "Act=rename", "Act=note") + "&notes=x"),
        ("a value that the form fixes", owner, with(&finish, "status=done", "status=open")),
        ("a value that the form fixes, twice", owner, finish.clone() + "&status=open"),
        ("a field that the form does not have", owner, finish.clone() + "&title=Mine"),
        ("another version", owner, with(&finish, "Version=1", "Version=2")),
        ("no version", owner, without(&finish, "Version")),
        ("another request", owner, with(&finish, "Once=", "Once=0")),
        ("no offer", owner, without(&finish, "Offer")),
        ("an offer of nothing", owner, without(&finish, "Offer") + "&Offer="),
        ("a field that the offer opens", owner, with(&finish, "Offer=", "Offer=status%2C")),
        ("the form of the owner", member, finish.clone()),
        ("the form of the owner", editor, finish.clone()),
        ("written by hand", owner, hand.into()),
        ("written by hand", owner, format!("{hand}&Offer=x")),
        ("no act", owner, "title=Mine".into()),
        ("an act that nobody has", owner, with(&finish, "Act=finish", "Act=delete")),
    ] {
        let (code, _, main) = shop.send(token, ONE, &body);
        // Two values for one field are a fault of the form, and the rest is out of date.
        assert_eq!(code, if what.ends_with("twice") { 422 } else { 409 }, "{what}: {main}");
        assert!(main.contains(STALE), "{what}: {main}");
    }
    // Only a page with a form takes one, only as a form, and never from another website.
    assert_eq!(shop.send(owner, "/nowhere/", &finish).0, 404);
    let url = shop.host.address.as_str();
    assert_eq!(ask(url, owner, "POST", ONE, "Content-Type: application/json\r\n", "{}").0, 400);
    assert_eq!(ask(url, owner, "POST", ONE, "Content-Type: application/x-www-form-urlencoded\r\nOrigin: https://example.com\r\n", &finish).0, 400);
    for key in [TASK, b] {
        let now = request(url, owner, "GET", key, "", 200);
        assert_eq!((&now["version"], &now["value"]["status"]), (&json!(1), &json!("Open")));
    }
    // The form as it is still works after all of that.
    assert_eq!(shop.send(owner, ONE, &finish).0, 303);
}

/// Only who may publish does so through a button, and no other act gets around the approvals.
#[test]
fn a_button_publishes_what_others_have_approved() {
    let f = Fixture::new();
    let (project, policy) = tasks_with(&f, |root| {
        projects::acting(root);
        for (file, from, to) in [
            ("src/domain.aivl", "Open | Done", "Draft | Published"),
            ("src/task.aivl", "next.status == Open", "next.status == Draft"),
            ("src/task.aivl", "old.status == Open", "old.status == Draft"),
            ("src/task.aivl", "task.status == Done", "task.status == Published"),
            ("src/asks.aivl", " | Find(", " | Publish(key task.Key) | Find("),
            ("src/site.aivl", "one found task.Found =\n", "one found task.Found =\n  publish = html.button(Publish(found.key), \"Publish\")\n"),
            ("src/site.aivl", "Version $version:d, $notes\"), ", "Version $version:d, $notes\"), publish, "),
            ("src/site.aivl", "  Find(name) ->", "  Publish(_) -> html.done(One(task.key(key)), \"Published.\")\n  Find(name) ->"),
        ] {
            projects::edit(root, file, from, to);
        }
        let site = root.join("src/site.aivl");
        fs::write(&site, fs::read_to_string(&site).unwrap().replace("status: Done", "status: Published")).unwrap();
        projects::fill(root, "access/task", &["publish.field=status", "publish.minimum=1"]);
        projects::fill(root, "acts/asks", &["Publish.does=task.publish"]);
    });
    let host = f.start(&project);
    let url = host.address.as_str();
    request(url, &f.owner, "PUT", TASK, &task(0, "Paint").replace("Open", "Draft"), 200);
    let form = |token: &str, act: &str| sending(&page(url, token, ONE, "").2, act, &[]);
    let offered = |token: &str| {
        let main = page(url, token, ONE, "").2;
        ["rename", "finish", "publish"].map(|act| main.contains(&format!("name=\"Act\" value=\"{act} ")))
    };
    let status = |now: &str| assert_eq!(request(url, &f.owner, "GET", TASK, "", 200)["value"]["status"], now);
    // The owner changes a draft and does not publish it, not even with a button for the status.
    // Nobody has approved it, so the editor does not publish it either.
    assert_eq!([&f.owner, &f.member, &f.editor].map(|token| offered(token)), [[true, false, false], [false; 3], [false; 3]]);
    status("Draft");
    f.directory(&policy, 1, &["cam"], false);
    f.activate(&project, 1);
    let rename = form(&f.owner, "rename");
    assert_eq!([&f.owner, &f.member, &f.editor].map(|token| offered(token)), [[true, false, false], [false; 3], [false, false, true]]);
    let body = form(&f.editor, "publish");
    for _ in 0..2 {
        assert_eq!(send(url, &f.editor, ONE, &body).0, 303);
    }
    status("Published");
    // Nobody changes what is published. A form from before is out of date.
    assert_eq!([&f.owner, &f.member, &f.editor].map(|token| offered(token)), [[false; 3]; 3]);
    assert_eq!(send(url, &f.owner, ONE, &rename).0, 409);
}

/// A view that shows a form for a record it has not read is a fault of the program. Nobody gets
/// the form with a version that this person has not seen.
#[test]
fn a_form_for_a_record_that_the_view_did_not_read_fails() {
    let mut shop = Shop::new();
    let (code, _, main) = shop.get(&shop.f.owner, "/other/a/", "");
    assert_eq!((code, main.as_str()), (500, "<h1>Later</h1>"));
    // Whoever writes the program learns which page and which act.
    let _ = shop.host.child.kill();
    let mut said = String::new();
    shop.host.child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
    assert!(said.contains(r#""why":"unread""#) && said.contains(r#""page":"Other""#) && said.contains(r#""act":"finish""#), "{said}");
}

/// Two people, or one with two browsers, at the same moment.
#[test]
fn one_of_two_acts_at_once_is_out_of_date() {
    let shop = Shop::new();
    let owner = shop.f.owner.as_str();
    let forms: Vec<_> = (0..4).map(|at| shop.form(owner, ONE, "rename", &[("title", &format!("T{at}"))])).collect();
    let url = shop.host.address.as_str();
    let codes: Vec<_> = thread::scope(|scope| {
        let all: Vec<_> = forms.iter().map(|body| scope.spawn(move || send(url, owner, ONE, body).0)).collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert_eq!(codes.iter().filter(|code| **code == 303).count(), 1, "{codes:?}");
    assert!(codes.iter().all(|code| [303, 409].contains(code)), "{codes:?}");
    // The same form twice at once is one act.
    let same = shop.form(owner, ONE, "finish", &[]);
    let codes: Vec<_> = thread::scope(|scope| {
        let all: Vec<_> = (0..4).map(|_| scope.spawn(|| send(url, owner, ONE, &same).0)).collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert_eq!(codes, [303; 4]);
    assert_eq!(shop.stored()["version"], 3);
}

/// The database does not answer, so nobody can say whether the act is done. The page says so
/// with the text of the person, and if it cannot be made either, the one for a failure does.
#[test]
fn an_act_without_an_answer_says_that_nobody_knows() {
    let shop = Shop::new();
    let owner = shop.f.owner.as_str();
    let body = shop.form(owner, ONE, "rename", &[("title", "Mine")]);
    let mut admin = Client::connect(&shop.f.admin_url, NoTls).unwrap();
    let mut held = |mode: &str| {
        let mut lock = admin.transaction().unwrap();
        lock.batch_execute(&format!("LOCK TABLE aiv_tx_{}.ledger IN {mode} MODE", shop.f.ns)).unwrap();
        let answer = shop.send(owner, ONE, &body);
        lock.rollback().unwrap();
        answer
    };
    let (code, _, main) = held("SHARE");
    assert_eq!(code, 503);
    assert!(main.contains("id=\"rename\"><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">Nobody knows whether that was saved.</p>") && main.contains("value=\"Mine\""), "{main}");
    let (code, _, main) = held("ACCESS EXCLUSIVE");
    assert_eq!(code, 503);
    assert_eq!(main, "<p role=\"status\" tabindex=\"-1\" autofocus=\"\">Nobody knows whether that was saved.</p><h1>Later</h1>");
    assert_eq!(shop.stored()["version"], 1);
    assert_eq!(shop.send(owner, ONE, &body).0, 303);
    assert_eq!(shop.stored()["version"], 2);
}

/// Whoever signs in from a page lands on that page, also after a wrong key.
#[test]
fn a_person_who_signs_in_comes_back_to_the_page() {
    let shop = Shop::new();
    let (code, _, main) = shop.get("", ONE, "");
    assert!(code == 401 && main.contains("name=\"Back\" value=\"/desk/a/\""), "{main}");
    let form = |page: &str, token: &str| {
        let back = page.split_once("name=\"Back\" value=\"").unwrap().1.split('"').next().unwrap();
        format!("Back={}&token={token}", back.replace('/', "%2F"))
    };
    let (code, head, again) = shop.send("", "/aiv/session", &form(&main, "nobody"));
    assert_eq!(code, 401);
    assert!(again.contains("<p role=\"alert\" tabindex=\"-1\" autofocus=\"\">This key is not known.</p>") && again.contains("<h1>This task needs a key</h1>") && !head.contains("Set-Cookie"), "{again}");
    // The page of a request by hand that names none is the first one.
    for back in ["", "&Back=%2Fnowhere%2F", "&Back=https%3A%2F%2Fexample.com%2F"] {
        let (code, _, first) = shop.send("", "/aiv/session", &format!("token=nobody{back}"));
        assert!(code == 401 && first.contains("<h1>Nothing here needs a key</h1>") && first.contains("name=\"Back\" value=\"/\""), "{first}");
    }
    let (code, head, _) = shop.send("", "/aiv/session", &form(&again, &shop.f.owner));
    assert_eq!((code, header(&head, "Location")), (303, ONE));
    // The session does an act as the token does, and the policy of the operator still counts.
    let cookie = kept(&head);
    let (_, _, main) = shop.get("", ONE, &cookie);
    let kind = format!("Content-Type: application/x-www-form-urlencoded\r\n{cookie}");
    let body = sending(&main, "rename", &[("title", "By cookie")]);
    let url = shop.host.address.as_str();
    assert_eq!(ask(url, "", "POST", ONE, &kind, &body).0, 303);
    assert_eq!(shop.stored()["value"]["title"], "By cookie");
    let (_, _, main) = shop.get("", ONE, &cookie);
    let mut file: Value = serde_json::from_slice(&fs::read(shop.f.root.path().join("directory")).unwrap()).unwrap();
    file["tokens"].as_object_mut().unwrap().remove(&digest(&shop.f.owner));
    shop.f.replace_directory(&file);
    shop.f.activate(&shop.project, 1);
    let body = sending(&main, "rename", &[("title", "Too late")]);
    assert_eq!(ask(url, "", "POST", ONE, &kind, &body).0, 401);
}
