#![cfg(unix)]
//! The script that puts a new version of a page over the open one, in a real browser against a
//! small server. Run `just page-check` with Chromium or `AIV_CHROMIUM=/absolute/path`.
#[path = "page_script/browser.rs"]
mod browser;
#[path = "page_script/measure.rs"]
mod measure;
#[cfg(feature = "server")]
#[path = "page_script/overlays.rs"]
mod overlays;
#[cfg(feature = "server")]
#[path = "page_script/other_site.rs"]
mod other_site;
#[cfg(feature = "server")]
mod projects;

use browser::{Browser, Gate, Request, Site, Tab, html, lost, reply, see};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

// What a screen reader would be told.
const LISTEN: &str = "document.ariaNotify = text => (window.told ??= []).push(text)";
const SCRIPT: &str = "<script type=\"module\" src=\"/page.mjs\"></script>";

fn whole(title: &str, script: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <link rel=\"stylesheet\" href=\"/style.css\">{script}</head>\
         <body><main><h1>{title}</h1>{body}</main></body></html>"
    )
}

fn page(title: &str, body: &str) -> String {
    whole(title, SCRIPT, body)
}

/// A server whose page at `/list` says how many times it was asked for, with the same body.
fn still(body: &'static str) -> Site {
    changing(move |_| body.to_owned())
}

/// A server whose page at `/list` changes with each request for it, from 0. Forms go to `/act`.
fn changing(body: impl Fn(usize) -> String + Send + Sync + 'static) -> Site {
    let times = AtomicUsize::new(0);
    Site::start(move |request| match request.path.as_str() {
        "/act" => see("/list"),
        path if path.starts_with("/list") => {
            let time = times.fetch_add(1, Ordering::Relaxed);
            html(page(
                &format!("Version {time}"),
                &format!("{ACT}{}", body(time)),
            ))
        }
        path => html(page(path, "")),
    })
}

const ACT: &str = "<form id=\"act\" method=\"post\" action=\"/act\"><button id=\"go\">Go</button></form>\
    <a id=\"next\" href=\"/list?next\">Next</a>";

fn version(tab: &Tab, number: usize) {
    tab.wait(&format!("document.title === 'Version {number}'"));
}

/// Opens `/list`, does `before`, sends the form of another act and waits for the new page.
fn act(site: &Site, body: impl FnOnce(&Tab), check: impl FnOnce(&Tab)) {
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    body(&tab);
    tab.js("document.querySelector('#act').requestSubmit(document.querySelector('#go'))");
    version(&tab, 1);
    assert!(tab.same_document());
    check(&tab);
}

// 1. Nothing depends on the script.

/// The same steps with and without the script end in the same requests, addresses and pages.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_server_sees_the_same_requests_with_and_without_the_script() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("note.txt");
    std::fs::write(&file, "a\nb").unwrap();
    let browser = Browser::start();
    let run = |script: &'static str| {
        let site = Site::start(move |request| match request.path.as_str() {
            "/send" => see("/list?sent"),
            "/file" => see("/list?filed"),
            "/plain" => see("/list?plain"),
            _ => {
                let mut reply = html(whole(
                    &format!("At {}", request.path.replace('&', "+")),
                    script,
                    "<a id=\"link\" href=\"/list?link\">Link</a>\
                     <form id=\"find\" action=\"/list\"><input name=\"q\" value=\"a b\"></form>\
                     <form id=\"send\" method=\"post\" action=\"/send\">\
                     <textarea name=\"text\">one\ntwo &amp; é</textarea>\
                     <input type=\"checkbox\" name=\"tick\" checked>\
                     <input type=\"file\" name=\"attached\">\
                     <button id=\"save\" name=\"do\" value=\"save\">Save</button></form>\
                     <form id=\"file\" method=\"post\" action=\"/file\" enctype=\"multipart/form-data\">\
                     <input name=\"line\" value=\"x\"><input type=\"file\" name=\"attached\"></form>\
                     <a id=\"quiet\" rel=\"noreferrer\" href=\"/list?quiet\">Quiet</a>\
                     <form id=\"plain\" method=\"post\" action=\"/plain\" enctype=\"text/plain\">\
                     <input name=\"line\" value=\"x y\"></form>",
                ));
                reply
                    .headers
                    .push(("Set-Cookie", "session=1; Path=/; HttpOnly".to_owned()));
                reply
            }
        });
        let tab = browser.tab(LISTEN);
        tab.open(&site.at("/list"));
        let mut places = vec![];
        for (step, path) in [
            ("document.querySelector('#link').click()", "/list?link"),
            (
                "document.querySelector('#find').requestSubmit()",
                "/list?q=a+b",
            ),
            ("document.querySelector('#save').click()", "/list?sent"),
        ] {
            tab.js(step);
            tab.wait(&format!(
                "document.readyState === 'complete' && document.title === 'At {path}'"
            ));
            places.push(tab.js("location.pathname + location.search"));
        }
        tab.choose_file("#file input[type=file]", &file);
        tab.js("document.querySelector('#file').requestSubmit()");
        tab.wait("document.readyState === 'complete' && document.title === 'At /list?filed'");
        assert_eq!(tab.same_document(), script == SCRIPT);
        for (step, title) in [
            ("document.querySelector('#quiet').click()", "/list?quiet"),
            (
                "document.querySelector('#plain').requestSubmit()",
                "/list?plain",
            ),
        ] {
            tab.js(step);
            tab.wait(&format!(
                "document.readyState === 'complete' && document.title === 'At {title}'"
            ));
        }
        let requests: Vec<_> = site.asked().into_iter().map(comparable).collect();
        (places, requests)
    };
    let plain = run("");
    let script = run(SCRIPT);
    assert_eq!(plain.0, script.0);
    for (plain, script) in plain.1.iter().zip(&script.1) {
        assert_eq!(plain, script);
    }
    assert_eq!(plain.1.len(), script.1.len());
    let sent = plain.1.iter().find(|request| request.1 == "/send").unwrap();
    assert_eq!(
        sent.3,
        "text=one%0D%0Atwo+%26+%C3%A9&tick=on&attached=&do=save"
    );
    // A script that does not arrive changes nothing.
    assert_eq!(
        plain,
        run("<script type=\"module\" src=\"/none\"></script>")
    );
}

/// What a server can act on, with the random boundary of a form with files taken out.
fn comparable(request: Request) -> (String, String, Vec<Option<String>>, String) {
    let header = |name: &str| request.headers.get(name).cloned();
    let mut kind = header("content-type");
    let mut body = request.body.clone();
    if let Some((_, boundary)) = kind.clone().and_then(|kind| {
        let (kind, boundary) = kind.split_once("boundary=")?;
        Some((kind.to_owned(), boundary.to_owned()))
    }) {
        body = body.replace(&boundary, "boundary");
        kind = Some("multipart/form-data".to_owned());
    }
    let referer = header("referer").map(|at| at[at.find("/list").unwrap()..].to_owned());
    // The origin has the port of this run.
    let origin = header("origin").map(|_| "here".to_owned());
    let headers = vec![kind, header("cookie"), referer, origin];
    (request.method, request.path, headers, body)
}

/// Every header that the script's request has and a plain one has not, or has with another value.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_script_adds_no_header() {
    let site = still("");
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#next");
    version(&tab, 1);
    let asked = site.asked();
    let [plain, script] = &asked[..] else {
        panic!("Two requests expected")
    };
    let more: Vec<_> = script
        .headers
        .iter()
        .filter(|(name, value)| plain.headers.get(*name) != Some(value))
        .map(|(name, value)| format!("{name}: {}", value.replace(&site.origin, "")))
        .collect();
    assert_eq!(
        more,
        [
            "accept: text/html",
            "referer: /list",
            "sec-fetch-dest: empty",
            "sec-fetch-mode: same-origin",
            "sec-fetch-site: same-origin",
        ]
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_browser_without_the_navigation_api_navigates() {
    let site = still("");
    let browser = Browser::start();
    let tab = browser.tab("delete window.NavigationPrecommitController");
    tab.open(&site.at("/list"));
    tab.click("#next");
    version(&tab, 1);
    assert!(!tab.same_document());
    tab.click("#go");
    version(&tab, 2);
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn answers_that_are_no_page_of_the_service_go_to_the_browser() {
    let site = Site::start(|request| match request.path.as_str() {
        "/list?text" => reply(200, "text/plain", "plain words"),
        "/list?other" => html("<!DOCTYPE html><title>Other</title>another service"),
        "/list?newer" => html(whole(
            "Newer",
            "<script type=\"module\" src=\"/page.mjs?2\"></script>",
            "",
        )),
        "/list?old" => reply(
            200,
            "text/html; charset=iso-8859-1",
            b"<!DOCTYPE html><title>Old</title><script type=module src=/page.mjs></script>\xe9"
                .to_vec(),
        ),
        "/list?away" => {
            let mut away = see("/list");
            away.headers[1].1 = "http://localhost:1/".to_owned();
            away
        }
        "/list?none" => reply(204, "text/plain", ""),
        "/list?saved" => {
            let mut file = html(page("Saved", ""));
            let kind = "attachment; filename=\"page.html\"".to_owned();
            file.headers.push(("Content-Disposition", kind));
            file
        }
        "/text" => see("/list?text"),
        "/raw" => reply(200, "text/plain", "plain words"),
        _ => html(page(
            "List",
            "<a id=\"go\" href=\"\">Go</a><form method=\"post\"><button>Go</button></form>",
        )),
    });
    let browser = Browser::start();
    for (query, shown) in [
        ("text", "document.body.textContent === 'plain words'"),
        ("other", "document.title === 'Other'"),
        ("newer", "document.title === 'Newer'"),
        (
            "old",
            "document.title === 'Old' && document.body.textContent === 'é'",
        ),
    ] {
        let tab = browser.tab(LISTEN);
        tab.open(&site.at("/list"));
        tab.js(&format!(
            "document.querySelector('#go').href = '/list?{query}'"
        ));
        tab.click("#go");
        tab.wait(shown);
        assert_eq!(tab.js("location.search"), json!(format!("?{query}")));
        assert!(!tab.same_document(), "{query}");
    }
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    // Another origin: the browser goes there, and here nobody listens.
    tab.js("document.querySelector('#go').href = '/list?away'");
    tab.click("#go");
    tab.wait("location.protocol === 'chrome-error:'");
    // The browser stays on the page when there is nothing to show.
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.js("document.querySelector('#go').href = '/list?none'");
    tab.click("#go");
    site.wait_for("GET", "/list?none", 1);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(tab.js("document.title + location.search"), "List");
    assert!(tab.same_document());
    assert_eq!(site.count("GET", "/list?none"), 1);
    // A page to save is saved, and not shown.
    tab.call("Browser.setDownloadBehavior", json!({"behavior":"deny"}));
    tab.js("document.querySelector('#go').href = '/list?saved'");
    tab.click("#go");
    site.wait_for("GET", "/list?saved", 2);
    assert_eq!(tab.js("document.title + location.search"), "List");
    // After a form, the browser opens where the redirect led. The form goes once.
    tab.js("document.querySelector('form').action = '/text'");
    tab.click("form button");
    tab.wait("document.body.textContent === 'plain words'");
    assert_eq!(site.count("POST", "/text"), 1);
    // Without a redirect there is no address to open, so the browser asks for the page again.
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.js("document.querySelector('form').action = '/raw'");
    tab.click("form button");
    tab.wait("window.marked !== true && document.title === 'List'");
    assert_eq!(tab.js("location.pathname"), "/list");
    assert_eq!(
        (site.count("POST", "/raw"), site.count("GET", "/raw")),
        (1, 0)
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_link_to_another_page_a_fragment_or_a_file_is_left_to_the_browser() {
    let site = still(
        "<a id=\"other\" href=\"/other\">Other</a><a id=\"down\" href=\"#part\">Part</a>\
         <a id=\"file\" href=\"/list?file\" download>File</a><div class=\"tall\"></div><p id=\"part\"></p>",
    );
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#down");
    tab.wait("location.hash === '#part' && scrollY > 1000");
    tab.js("scrollTo(0, 0)");
    tab.call("Page.setDownloadBehavior", json!({"behavior":"deny"}));
    tab.click("#file");
    site.wait_for("GET", "/list?file", 1);
    // The script asks for nothing but this kind.
    let accept = site.asked().last().unwrap().headers.get("accept").cloned();
    assert_ne!(accept.as_deref(), Some("text/html"));
    assert_eq!(tab.js("document.title"), "Version 0");
    tab.click("#other");
    tab.wait("document.title === '/other'");
    assert!(!tab.same_document());
}

/// The server took the form and its answer never came. Sending it again could do it twice. So the
/// page shows what the server has, the form stays as it was, and a second press can be recognized.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_form_without_an_answer_is_not_sent_again_and_stays_as_it_was() {
    let sent = Arc::new(Mutex::new(vec![]));
    let list = sent.clone();
    let site = Site::start(move |request| {
        let mut list = list.lock().unwrap();
        if request.method == "POST" {
            let once = request.field("once").unwrap().to_owned();
            let repeat = list.contains(&once);
            list.push(once);
            return if repeat { see("/list") } else { lost() };
        }
        let sent = list.len();
        html(page(
            &format!("Sent {sent}"),
            &format!(
                "<dialog id=\"ask\"><form method=\"post\" action=\"/add\"><input type=\"hidden\" name=\"once\" \
                 value=\"{sent}\"><input id=\"field\" name=\"text\"><button id=\"add\">Add</button></form></dialog>"
            ),
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.js("ask.showModal()");
    tab.fill("#field", "a long text");
    tab.click("#add");
    tab.wait("document.title === 'Sent 1'");
    let state = "[field.value, ask.matches(':modal'), location.pathname]";
    assert_eq!(tab.js(state), json!(["a long text", true, "/list"]));
    assert!(tab.same_document());
    tab.click("#add");
    tab.wait("document.title === 'Sent 2' && !navigation.transition");
    assert_eq!(tab.js(state), json!(["", false, "/list"]));
    assert_eq!(*sent.lock().unwrap(), ["0", "0"]);
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn without_a_network_the_browser_says_so_and_the_text_is_one_step_back() {
    let site = still(
        "<form method=\"post\" action=\"/add\"><input id=\"field\" name=\"text\"><button id=\"add\">Add</button></form>",
    );
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("#field", "a long text");
    let network = |offline: bool| {
        tab.call("Network.enable", json!({}));
        let speed =
            json!({"offline":offline, "latency":0, "downloadThroughput":-1, "uploadThroughput":-1});
        tab.call("Network.emulateNetworkConditions", speed);
    };
    network(true);
    tab.click("#add");
    tab.wait("location.protocol === 'chrome-error:'");
    network(false);
    // The error page is gone before it could answer.
    tab.js("void setTimeout(() => history.back())");
    tab.wait("document.querySelector('#field')?.value === 'a long text'");
    assert_eq!(site.count("POST", "/add"), 0);
}

/// A page of the Kit with a form that asks an act, and the words for an answer that never comes.
fn acting(title: &str, first: &str) -> String {
    let form = "<form method=\"post\" id=\"rename\"><input type=\"hidden\" name=\"Once\" value=\"1\"><input id=\"field\" name=\"text\"><button id=\"send\">Rename</button></form>";
    let words = "<meta name=\"aiv-unknown\" content=\"Nobody knows.\"></head>";
    page(title, &format!("{first}{form}")).replace("</head>", words)
}
const TOLD: &str = "[rename.firstElementChild.textContent, rename.firstElementChild.checkVisibility(), document.activeElement === rename.firstElementChild, field.value, rename.hasAttribute('aria-busy'), document.querySelectorAll('[role=alert]').length]";

/// A form that is on its way says so, for the style of the page and for a screen reader.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_form_is_busy_until_its_answer() {
    let slow = Gate::default();
    let held = slow.clone();
    let site = Site::start(move |request| {
        if request.method == "POST" {
            held.pass();
            return see("/list");
        }
        html(acting("List", ""))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#send");
    site.wait_for("POST", "/list", 1);
    assert_eq!(tab.js("rename.getAttribute('aria-busy')"), "true");
    slow.open();
    tab.wait("!document.querySelector('#rename').hasAttribute('aria-busy')");
    assert_eq!(tab.js("document.querySelector('[role=alert]')"), Value::Null);
}

/// A lost answer must leave the original form and its Once in place. Only a deliberate reload
/// asks the server for a fresh page. Without a network the warning stays on the form too.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_form_without_an_answer_says_that_nobody_knows() {
    let times = AtomicUsize::new(0);
    let site = Site::start(move |request| {
        if request.method == "POST" {
            let first = times.fetch_add(1, Ordering::Relaxed) == 0;
            return if first { lost() } else { see("/list") };
        }
        html(acting(&format!("Done {}", times.load(Ordering::Relaxed)), ""))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("#field", "a long text");
    tab.click("#send");
    tab.wait("rename.firstElementChild.role === 'alert' && !rename.hasAttribute('aria-busy')");
    assert!(tab.same_document());
    assert_eq!(tab.js("document.title"), "Done 0");
    assert_eq!(tab.js("new FormData(rename).get('Once')"), "1");
    assert_eq!(tab.js(TOLD), json!(["Nobody knows.", true, true, "a long text", false, 1]));
    assert_eq!(site.count("POST", "/list"), 1);
    assert_eq!(site.count("GET", "/list"), 1);
    tab.call("Network.enable", json!({}));
    let network = |offline: bool| {
        let speed = json!({"offline":offline, "latency":0, "downloadThroughput":-1, "uploadThroughput":-1});
        tab.call("Network.emulateNetworkConditions", speed);
    };
    tab.js("location.reload()");
    tab.wait("document.readyState === 'complete' && document.title === 'Done 1'");
    assert_eq!(tab.js("document.querySelector('[role=alert]')"), Value::Null);
    assert_eq!(site.count("GET", "/list"), 2);
    tab.fill("#field", "another text");
    network(true);
    // The words stand there once, however often somebody tries.
    for _ in 0..2 {
        tab.js("document.activeElement.blur()");
        tab.click("#send");
        tab.wait("document.activeElement.role === 'alert' && !rename.hasAttribute('aria-busy')");
        assert_eq!(tab.js(TOLD), json!(["Nobody knows.", true, true, "another text", false, 1]));
    }
    assert_eq!(tab.js("[location.pathname, document.title]"), json!(["/list", "Done 1"]));
    // A confirmed redirect after reconnecting clears the warning.
    network(false);
    tab.click("#send");
    tab.wait("document.title === 'Done 2'");
    assert_eq!(tab.js("document.querySelector('[role=alert]')"), Value::Null);
    assert_eq!(site.count("POST", "/list"), 2);
    assert_eq!(site.count("GET", "/list"), 3);
}

/// The service can place its alert beside the submit button and its confirmation after the form.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_focus_follows_the_message_inside_the_disclosure_that_opens() {
    let sent = AtomicUsize::new(0);
    let site = Site::start(move |request| {
        let current = if request.method == "POST" {
            if sent.fetch_add(1, Ordering::Relaxed) == 2 {
                return see("/list");
            }
            1
        } else {
            sent.load(Ordering::Relaxed)
        };
        let notice = |when: usize, role: &str, text: &str| {
            let (open, words) = if current == when {
                (" open", format!(r#"<p role="{role}" tabindex="-1" autofocus>{text}</p>"#))
            } else {
                ("", String::new())
            };
            format!("<details{open}><summary>Updates</summary><div>{words}</div></details>")
        };
        let alert = notice(1, "alert", "Try again.");
        let status = notice(3, "status", "Saved.");
        let value = if current == 1 { "Shelves" } else { "" };
        let mut answer = html(page("List", &format!(
            r#"<form method="post" id="add"><label>Name<input name="name" id="name" value="{value}"></label>{alert}<button id="send">Add</button></form>{status}"#
        )));
        if current == 1 { answer.status = 422 }
        answer
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("#name", "Shelves");
    for attempt in 1..=2 {
        if attempt == 2 {
            // The same reply must show the alert again after the person closed it.
            tab.click("form summary");
            assert_eq!(tab.js("document.querySelector('form details').open"), false);
        }
        tab.click("#send");
        tab.wait(&format!("window.told?.length === {attempt}"));
        assert_eq!(
            tab.js("[document.activeElement.matches('form details[open] [role=alert]'), \
                document.querySelector('[role=alert]').checkVisibility(), document.querySelector('#name').value]"),
            json!([true, true, "Shelves"])
        );
    }
    tab.click("#send");
    tab.wait("document.activeElement.matches('form + details[open] [role=status]')");
    assert_eq!(tab.js("document.querySelectorAll('[role=alert], [role=status]').length"), 1);
    assert_eq!(site.count("POST", "/list"), 3);
}

/// A menu stays open for a confirmation inside it, even when the person closed its details.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_focus_follows_the_message_inside_the_menu_that_sent_the_form() {
    let sent = AtomicUsize::new(0);
    let site = Site::start(move |request| {
        if request.method == "POST" {
            sent.fetch_add(1, Ordering::Relaxed);
            return see("/list");
        }
        // The Kit leaves out the popover attribute when the answer opens the menu.
        let (menu, open, status) = match sent.load(Ordering::Relaxed) {
            1 | 2 => ("", " open", r#"<p role="status" tabindex="-1" autofocus>Saved.</p>"#),
            _ => (" popover", "", ""),
        };
        html(page("List", &format!(
            r#"<button popovertarget="menu">Edit</button><div id="menu" role="group"{menu}>
            <details{open}><summary>Updates</summary>{status}</details>
            <form method="post" id="edit"><button id="save">Save</button></form></div>"#
        )))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("[popovertarget]");
    for attempt in 1..=2 {
        if attempt == 2 {
            tab.click("#menu summary");
            assert_eq!(tab.js("document.querySelector('#menu details').open"), false);
        }
        tab.click("#save");
        tab.wait(&format!("window.told?.length === {attempt}"));
        assert_eq!(
            tab.js("[document.activeElement.matches(':popover-open details[open] [role=status]'), \
                document.querySelector('[role=status]').checkVisibility()]"),
            json!([true, true])
        );
    }
    // An answer without words closes the same menu as usual.
    tab.click("#save");
    tab.wait("window.told?.length === 3");
    assert_eq!(tab.js("document.querySelector(':popover-open, [role=status]')"), Value::Null);
    assert!(tab.same_document());
    assert_eq!(site.count("POST", "/list"), 3);
}

/// Without the script the same mark moves the focus, so with it the words about a form are never
/// missed: at a field that was there before, and at words that take the place of others.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn what_a_page_says_about_a_form_gets_the_focus_in_an_element_that_was_there() {
    let times = AtomicUsize::new(0);
    let site = Site::start(move |request| {
        let field = |id: &str, wrong: &str| {
            let (words, marks) = match wrong {
                "" => (String::new(), String::new()),
                _ => (format!("<strong id=\"{id}-error\">{wrong}</strong>"), format!(" aria-invalid=\"true\" aria-describedby=\"{id}-error\" autofocus")),
            };
            format!("<div><label for=\"{id}\">{id}</label>{words}<input id=\"{id}\" name=\"{id}\"{marks}></div>")
        };
        let shown = |said: &str, wrong: &str| {
            let said = match said {
                "" => String::new(),
                _ => format!("<p role=\"status\" tabindex=\"-1\" autofocus>{said}</p>"),
            };
            page("List", &format!("{said}<form method=\"post\" id=\"add\">{}{}<button id=\"send\">Add</button></form>", field("name", ""), field("hours", wrong)))
        };
        if request.method == "POST" && request.field("hours") == Some("") {
            let mut answer = html(shown("", "Fill this in."));
            answer.status = 422;
            return answer;
        }
        if request.method == "POST" {
            times.fetch_add(1, Ordering::Relaxed);
            return see("/list");
        }
        html(match times.load(Ordering::Relaxed) {
            0 => shown("", ""),
            at => shown(&format!("Added {at}."), ""),
        })
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    let focus = "document.activeElement.id || document.activeElement.textContent";
    // By the button, and with Return in another field.
    tab.click("#send");
    tab.wait("document.activeElement.id === 'hours'");
    tab.fill("#name", "Shelves");
    tab.js("document.querySelector('#name').focus(); window.told = []");
    tab.press("Enter");
    tab.wait("document.activeElement.id === 'hours'");
    assert_eq!(tab.js("told"), json!(["List"]));
    // In that field itself the focus does not move, so its words are said.
    tab.js("told = []");
    tab.press("Enter");
    tab.wait("told.length === 1");
    assert_eq!(tab.js(&format!("[{focus}, ...told, document.querySelector('#name').value]")), json!(["hours", "Fill this in.", "Shelves"]));
    // The words about the second act take the place of those about the first.
    for at in 1..3 {
        tab.fill("#hours", "3");
        tab.click("#send");
        tab.wait(&format!("document.querySelector('[role=status]')?.textContent === 'Added {at}.'"));
        assert_eq!(tab.js(focus), format!("Added {at}."));
    }
}

/// An author styles `[role=alert]`, and may show what a browser hides. The words for an answer
/// that never comes are in the head, where no rule makes them a part of the page.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn no_stylesheet_shows_the_words_for_an_answer_that_never_comes() {
    let style = "p, [role=alert], [hidden], head, meta, template { display: block !important; visibility: visible !important }";
    let site = Site::start(move |request| match request.path.as_str() {
        "/author.css" => reply(200, "text/css", style),
        _ => html(acting("List", "").replace("</head>", "<link rel=\"stylesheet\" href=\"/author.css\"></head>")),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    assert_eq!(tab.js("getComputedStyle(document.head).display"), "block");
    assert_eq!(tab.js("document.querySelector('meta[name=aiv-unknown]').content"), "Nobody knows.");
    assert_eq!(tab.js("document.documentElement.innerText.includes('Nobody')"), false);
    let tree = tab.call("Accessibility.getFullAXTree", json!({})).to_string();
    assert!(tree.contains("Rename") && !tree.contains("Nobody knows"), "{tree}");
}

/// The policy of a page forbids that a form ends at another origin, with and without the script. A
/// page with an ordinary refresh gets there in both.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_form_can_lead_to_another_origin_through_a_page() {
    let other = Site::start(|_| html("<!DOCTYPE html><title>Elsewhere</title>"));
    for script in ["", SCRIPT] {
        let away = other.at("/");
        let site = Site::start(move |request| {
            if request.method == "POST" {
                let leave =
                    format!("<meta http-equiv=\"refresh\" content=\"0; url={away}\">{script}");
                return html(whole("Leaving", &leave, ""));
            }
            html(whole(
                "List",
                script,
                "<form method=\"post\" action=\"/pay\"><button>Pay</button></form>",
            ))
        });
        let browser = Browser::start();
        let tab = browser.tab(LISTEN);
        tab.open(&site.at("/list"));
        tab.click("button");
        tab.wait("document.title === 'Elsewhere'");
        assert_eq!(site.count("POST", "/pay"), 1);
    }
}

// 2. What the person was doing survives.

/// The text of a form that was not sent wins. Its hidden values and its address stay with it, so
/// that the server can see which version the person started from.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn text_that_was_not_sent_stays_with_the_version_it_started_from() {
    let site = changing(|time| {
        format!(
            "<form id=\"note\" method=\"post\" action=\"/note?{time}\">\
             <input type=\"hidden\" name=\"version\" value=\"{time}\">\
             <input id=\"title\" name=\"title\" value=\"title {time}\">\
             <textarea id=\"text\" name=\"text\">text {time}</textarea>\
             <button id=\"save\" name=\"do\" value=\"{time}\">Save {time}</button></form>\
             <form id=\"clean\" method=\"post\" action=\"/clean?{time}\">\
             <input type=\"hidden\" name=\"version\" value=\"{time}\">\
             <input id=\"other\" name=\"title\" value=\"other {time}\"></form>"
        )
    });
    act(
        &site,
        |tab| tab.fill("#text", "my words"),
        |tab| {
            let form = |id: &str| {
                tab.js(&format!(
                    "[...new FormData(document.querySelector('#{id}')).values(), \
                     document.querySelector('#{id}').getAttribute('action')]"
                ))
            };
            assert_eq!(form("note"), json!(["0", "title 1", "my words", "/note?0"]));
            assert_eq!(form("clean"), json!(["1", "other 1", "/clean?1"]));
            let save = "[document.querySelector('#save').value, document.querySelector('#save').textContent]";
            assert_eq!(tab.js(save), json!(["0", "Save 1"]));
            // The next page finds the same text.
            tab.click("#next");
            version(tab, 2);
            assert_eq!(form("note"), json!(["0", "title 2", "my words", "/note?0"]));
        },
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn every_kind_of_field_keeps_a_choice_and_follows_the_server_without_one() {
    let site = changing(|time| {
        let on = |yes: bool, word: &str| {
            if yes {
                format!(" {word}")
            } else {
                String::new()
            }
        };
        let odd = time % 2 == 1;
        let fields = |id: &str| {
            format!(
                "<form id=\"{id}\" action=\"/{id}\"><input type=\"checkbox\" name=\"tick\"{}>\
                 <input type=\"radio\" name=\"one\" value=\"a\"{}><input type=\"radio\" name=\"one\" value=\"b\"{}>\
                 <input type=\"radio\" name=\"one\" value=\"c\">\
                 <select name=\"pick\"><option>x</option><option{}>y</option><option>z</option></select>\
                 <select name=\"many\" multiple><option{}>p</option><option>q</option></select>\
                 <input type=\"range\" name=\"range\" value=\"{}\"><input type=\"date\" name=\"day\" value=\"{}\">\
                 <input type=\"range\" name=\"bare\" max=\"10\"{}><textarea name=\"text\">{}</textarea></form>",
                on(odd, "checked"),
                on(!odd, "checked"),
                on(odd, "checked"),
                on(odd, "selected"),
                on(odd, "selected"),
                10 + time,
                if odd { "2026-01-02" } else { "" },
                // Without a value the browser puts it in the middle, and nobody chose that.
                on(odd, "value=\"8\""),
                if odd { "words" } else { "" },
            )
        };
        fields("mine") + &fields("theirs")
    });
    let read = |tab: &Tab, id: &str| {
        tab.js(&format!(
            "new URLSearchParams(new FormData(document.querySelector('#{id}'))).toString()"
        ))
    };
    act(
        &site,
        |tab| {
            assert_eq!(read(tab, "mine"), "one=a&pick=x&range=10&day=&bare=5&text=");
            tab.js(
                "{ const [tick, a, b, c, pick, many, range, day] = document.querySelector('#mine').elements; \
                 tick.click(); c.click(); pick.value = 'z'; many.options[1].selected = true; range.value = 50; \
                 day.value = '2026-05-05' }",
            );
        },
        |tab| {
            assert_eq!(
                read(tab, "mine"),
                "tick=on&one=c&pick=z&many=q&range=50&day=2026-05-05&bare=8&text=words"
            );
            assert_eq!(
                read(tab, "theirs"),
                "tick=on&one=b&pick=y&many=p&range=11&day=2026-01-02&bare=8&text=words"
            );
            tab.click("#next");
            version(tab, 2);
            assert_eq!(
                read(tab, "theirs"),
                "one=a&pick=x&range=12&day=&bare=5&text="
            );
        },
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_choice_that_the_new_page_does_not_offer_goes_back_to_the_server() {
    let site = changing(|time| {
        let last = if time == 0 {
            "<option>gone</option>"
        } else {
            ""
        };
        let radio = if time == 0 {
            "<input type=\"radio\" name=\"one\" value=\"gone\">"
        } else {
            ""
        };
        format!(
            "<form id=\"f\" action=\"/f\"><select name=\"pick\"><option>a</option><option selected>b</option>{last}</select>\
             <input type=\"radio\" name=\"one\" value=\"a\" checked>{radio}</form>"
        )
    });
    act(
        &site,
        |tab| {
            tab.js("document.querySelector('select').value = 'gone'");
            tab.js("document.querySelector('[value=gone]').checked = true");
        },
        |tab| {
            assert_eq!(
                tab.js(
                    "new URLSearchParams(new FormData(document.querySelector('#f'))).toString()"
                ),
                "pick=b&one=a"
            );
        },
    );
}

/// The field of a form that was sent shows what the server answers, unless the person typed on.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_sent_field_follows_the_answer_and_typing_meanwhile_is_kept() {
    let gate = Gate::default();
    let held = gate.clone();
    let site = Site::start(move |request| {
        if request.method == "POST" {
            if request.body.contains("second") {
                held.pass();
            }
            return see("/list");
        }
        html(page(
            "List",
            "<form method=\"post\"><input name=\"text\"><input type=\"file\" name=\"f\"><button>Add</button></form>",
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("input", "first");
    tab.press("Enter");
    tab.wait("document.querySelector('input').value === ''");
    tab.fill("input", "second");
    tab.press("Enter");
    site.wait_for("POST", "/list", 2);
    tab.write(" and more");
    gate.open();
    site.wait_for("GET", "/list", 3);
    tab.wait("!navigation.transition");
    assert_eq!(
        tab.js("document.querySelector('input').value"),
        "second and more"
    );
    assert_eq!(tab.js("document.activeElement.name"), "text");
    assert!(tab.same_document());
}

/// A refusal shows the form again. The text, the file and the caret stay, and the password and the
/// hidden values are the ones of the answer. The text also survives an act after that.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_refusal_leaves_what_the_person_typed() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("note.txt");
    std::fs::write(&file, "words").unwrap();
    let site = Site::start(|request| {
        let refused = request.path == "/act";
        let body = format!(
            "<p>{}</p><a id=\"next\" href=\"/list?next\">Next</a>\
             <form method=\"post\" action=\"/act\" enctype=\"multipart/form-data\">\
             <input type=\"hidden\" name=\"version\" value=\"{}\"><input id=\"text\" name=\"text\" value=\"{}\">\
             <input type=\"password\" name=\"secret\"><input type=\"file\" name=\"file\"><button>Save</button></form>",
            if refused { "Too long" } else { "" },
            if refused { 2 } else { 1 },
            if refused { "a long text" } else { "saved" },
        );
        let mut reply = html(page(&format!("At {}", request.path), &body));
        reply.status = if refused { 422 } else { 200 };
        reply
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.choose_file("[type=file]", &file);
    tab.fill("[type=password]", "secret");
    tab.fill("#text", "a long text");
    tab.js("document.querySelector('#text').setSelectionRange(2, 6)");
    tab.press("Enter");
    tab.wait("document.querySelector('p').textContent === 'Too long'");
    let state = "[...document.querySelectorAll('input')].map(field => field.files?.[0].name ?? field.value)";
    assert_eq!(
        tab.js(state),
        json!(["2", "a long text", "", "note.txt"])
    );
    let caret = "(({ id, selectionStart, selectionEnd }) => [id, selectionStart, selectionEnd])(document.activeElement)";
    assert_eq!(tab.js(caret), json!(["text", 2, 6]));
    // The address is still the one of the page, which a reload can ask for.
    assert_eq!(tab.js("location.pathname"), "/list");
    tab.click("#next");
    tab.wait("document.title === 'At /list?next'");
    assert_eq!(
        tab.js(state),
        json!(["2", "a long text", "", "note.txt"])
    );
    assert!(tab.same_document());
}

/// Nobody can see that a wrong key is still in its field, and the next one would go behind it. So
/// the field is empty after the answer, as in a browser without the script. What the person typed
/// after sending is not in the answer, and neither is the key in another form.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_password_is_gone_after_the_answer_to_its_form() {
    let gate = Gate::default();
    let held = gate.clone();
    let site = Site::start(move |request| {
        let form = |id: &str, wrong: &str| format!("<form method=\"post\" action=\"/session\" id=\"{id}\">{wrong}<input type=\"password\" id=\"{id}-token\" name=\"{id}\"><button>Sign in</button></form>");
        let shown = |wrong: &str| page("Sign in", &format!("{}{}", form("in", wrong), form("other", "")));
        match (request.method.as_str(), request.field("in")) {
            ("POST", Some("right")) => see("/inside"),
            ("POST", token) => {
                if token == Some("slow") {
                    held.pass();
                }
                let mut answer = html(shown("<p role=\"alert\" tabindex=\"-1\" autofocus>This key is not known.</p>"));
                answer.status = 401;
                answer
            }
            _ if request.path == "/inside" => html(page("Inside", "")),
            _ => html(shown("")),
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    let fields = "[...document.querySelectorAll('input')].map(field => field.value)";
    tab.fill("#other-token", "another");
    tab.fill("#in-token", "wrong");
    tab.press("Enter");
    tab.wait("document.activeElement.role === 'alert'");
    assert_eq!(tab.js(fields), json!(["", "another"]));
    // On its way the person adds something, which the server has not seen.
    tab.click("#in-token");
    tab.write("slow");
    tab.press("Enter");
    site.wait_for("POST", "/session", 2);
    tab.write("er");
    gate.open();
    tab.wait("!document.querySelector('#in').hasAttribute('aria-busy')");
    assert_eq!(tab.js(fields), json!(["slower", "another"]));
    tab.click("#in-token");
    tab.press("Enter");
    tab.wait("document.querySelector('#in-token').value === ''");
    // The right key goes into the empty field, and the person is in.
    tab.click("#in-token");
    tab.write("right");
    tab.press("Enter");
    tab.wait("document.title === 'Inside'");
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn focus_caret_selection_and_scroll_stay_where_they_were() {
    let site = changing(|time| {
        format!(
            "<p id=\"words\">Some words to read</p><input id=\"field\" value=\"abcdef\"><p>{time}</p>\
             <textarea id=\"box\" rows=\"2\">{}</textarea><div class=\"tall\">{}</div>",
            "line\n".repeat(40),
            "<br>".repeat(time)
        )
    });
    act(
        &site,
        |tab| {
            tab.js(
                "{ document.querySelector('#box').scrollTop = 90; scrollTo(0, 700); \
                 document.querySelector('#field').focus({ preventScroll: true }); \
                 document.querySelector('#field').setSelectionRange(2, 4, 'backward') }",
            );
        },
        |tab| {
            assert_eq!(
                tab.js(
                    "[scrollY, document.querySelector('#box').scrollTop, document.activeElement.id, \
                     document.activeElement.selectionStart, document.activeElement.selectionEnd, \
                     document.activeElement.selectionDirection]"
                ),
                json!([700, 90, "field", 2, 4, "backward"])
            );
            tab.js("document.activeElement.blur(), getSelection().setBaseAndExtent(words.firstChild, 5, words.firstChild, 10)");
            tab.js("document.querySelector('#next').click()");
            version(tab, 2);
            assert_eq!(tab.js("getSelection().toString()"), "words");
            assert_eq!(tab.js("scrollY"), 700);
        },
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_field_with_focus_and_no_typing_takes_the_new_value_and_keeps_the_caret() {
    let site = changing(|time| format!("<input id=\"field\" value=\"value {time}\">"));
    act(
        &site,
        |tab| {
            tab.js("document.querySelector('#field').focus()");
            tab.js("document.querySelector('#field').setSelectionRange(1, 3)");
        },
        |tab| {
            assert_eq!(
                tab.js("[field.value, document.activeElement.id, field.selectionStart, field.selectionEnd]"),
                json!(["value 1", "field", 1, 3])
            );
        },
    );
}

/// What the person opened stays open until the server changes its mind.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn details_dialogs_and_popovers_stay_open() {
    let site = changing(|time| {
        let open = if time == 1 { " open" } else { "" };
        format!(
            "<details id=\"mine\"><summary>Mine</summary>{time}</details>\
             <details id=\"folded\" open><summary>Folded</summary></details>\
             <details id=\"theirs\"{open}><summary>Theirs</summary></details>\
             <dialog id=\"modal\">In the dialog {time}</dialog><dialog id=\"shown\"{open}>Shown</dialog>\
             <div id=\"menu\" popover=\"manual\">In the menu {time}</div>"
        )
    });
    let state = "[mine.open, folded.open, theirs.open, modal.matches(':modal'), modal.textContent, \
        shown.open, menu.matches(':popover-open'), menu.textContent]";
    act(
        &site,
        |tab| {
            tab.js("mine.open = true, folded.open = false, modal.showModal(), menu.showPopover()");
        },
        |tab| {
            let open = json!([
                true,
                false,
                true,
                true,
                "In the dialog 1",
                true,
                true,
                "In the menu 1"
            ]);
            assert_eq!(tab.js(state), open);
            tab.js("next.click()");
            version(tab, 2);
            let closed = json!([
                true,
                false,
                false,
                true,
                "In the dialog 2",
                false,
                true,
                "In the menu 2"
            ]);
            assert_eq!(tab.js(state), closed);
        },
    );
}

/// The number at the end of an id of the Kit comes from the texts. Somebody else can change one
/// while a person writes into the dialog, and the dialog of another record is still another one.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_dialog_stays_open_with_what_was_typed_when_a_text_in_it_changes() {
    let site = changing(|time| {
        let row = |key: &str, words: &str, number: usize| {
            let id = format!("dialog::change:key={key};{number}");
            format!(
                "<li><button type=\"button\" commandfor=\"{id}\" command=\"show-modal\">{words}</button>\
                 <dialog id=\"{id}\"><p>{words}</p><form method=\"post\" id=\"dialog::change:key={key};-change\">\
                 <input name=\"title\" value=\"{words}\"></form></dialog></li>"
            )
        };
        let (boat, shed) = (row("Boat", &format!("Boat {time}"), 100 + time), row("Shed", "Shed", 7));
        match time {
            0 => format!("<ul>{boat}{shed}</ul>"),
            _ => format!("<ul>{}{shed}{boat}</ul>", row("Barge", "Barge", 9)),
        }
    });
    let state = "[...document.querySelectorAll('dialog:modal')].map(one => [one.id, \
        one.querySelector('p').textContent, one.querySelector('input').value])";
    act(
        &site,
        |tab| {
            tab.js("document.querySelector('li button').click()");
            tab.fill("dialog:modal input", "Boat house");
            let open = json!([["dialog::change:key=Boat;100", "Boat 0", "Boat house"]]);
            assert_eq!(tab.js(state), open);
        },
        |tab| {
            let open = json!([["dialog::change:key=Boat;101", "Boat 1", "Boat house"]]);
            assert_eq!(tab.js(state), open);
            assert_eq!(tab.js("document.activeElement.value"), "Boat house");
            // Its button names it by the new id.
            tab.js("document.querySelector('dialog:modal').close(), document.querySelectorAll('li button')[2].click()");
            assert_eq!(tab.js(state), open);
        },
    );
}

/// Lists that only say something, and lists that all do the same, have the number alone to tell
/// them from each other. An open one stays with its row and never shows the text of another.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_open_menu_stays_with_its_row_when_only_its_text_tells_it_from_the_others() {
    for (does, asks) in [("", ""), ("add:title=Report;", "<form method=\"post\" action=\"/add\"><button>Add</button></form>")] {
        let row = move |name: &str, number: usize| {
            let id = format!("popover::{does}{number}");
            format!(
                "<li><button type=\"button\" popovertarget=\"{id}\">More</button>\
                 <div popover=\"\" role=\"group\" id=\"{id}\"><p>{name}</p>{asks}</div></li>"
            )
        };
        let shown = "[...document.querySelectorAll(':popover-open p')].map(one => one.textContent)";
        let open = |tab: &Tab| {
            tab.js("[...document.querySelectorAll('li button[popovertarget]')].at(-1).click()");
            assert_eq!(tab.js(shown), json!(["Boat"]));
        };
        let ends = |rows: &'static [(&'static str, usize)], after: &'static [(&'static str, usize)]| {
            changing(move |time| {
                let rows = if time == 0 { rows } else { after };
                let rows: String = rows.iter().map(|(name, number)| row(name, *number)).collect();
                format!("<ul>{rows}</ul>")
            })
        };
        // Another row comes in front of it.
        let site = ends(&[("Ark", 1), ("Boat", 2)], &[("Barge", 3), ("Ark", 1), ("Boat", 2)]);
        act(&site, open, |tab| assert_eq!(tab.js(shown), json!(["Boat"]), "{does}"));
        // Its row goes and another one comes.
        let site = ends(&[("Ark", 1), ("Boat", 2)], &[("Ark", 1), ("Shed", 4)]);
        act(&site, open, |tab| assert_eq!(tab.js(shown), json!([]), "{does}"));
    }
}

/// An icon is no HTML. One that is new after a change, one that has changed and one that stands
/// in another place are still drawings, so they show.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_icon_stays_a_drawing_when_the_page_changes() {
    let site = changing(|time| {
        let icon = |id: &str, width: usize| {
            format!(
                "<svg id=\"{id}\" width=\"16\" height=\"16\" viewBox=\"0 0 {} 16\" role=\"img\" aria-label=\"{id}\"><g><path d=\"M1 1h{width}\"></path></g>{}</svg>",
                16 + time,
                "<circle cx=\"4\" cy=\"4\" r=\"2\"></circle>".repeat(time)
            )
        };
        match time {
            0 => format!("<p>{}</p><p>{}</p>", icon("kept", 4), icon("moved", 5)),
            _ => format!(
                "<p>{}</p><section><div><a href=\"/x\">{}</a></div></section><p>{}</p>",
                icon("kept", 9),
                icon("moved", 5),
                icon("fresh", 6)
            ),
        }
    });
    let drawn = "[...document.querySelectorAll('svg, svg *')].map(one => [one.nodeName, \
        one.namespaceURI === 'http://www.w3.org/2000/svg', one.getBBox().width > 0])";
    let lines = "[...document.querySelectorAll('path')].map(one => [one.closest('svg').id, one.getTotalLength(), \
        one.closest('svg').viewBox.baseVal.width])";
    act(
        &site,
        |tab| {
            tab.js("window.kept = document.querySelector('#kept'), window.moved = document.querySelector('#moved')");
            assert_eq!(tab.js(lines), json!([["kept", 4, 16], ["moved", 5, 16]]));
        },
        |tab| {
            assert_eq!(tab.js(lines), json!([["kept", 9, 17], ["moved", 5, 17], ["fresh", 6, 17]]));
            let each = ["svg", "g", "path", "circle"].map(|name| json!([name, true, true]));
            assert_eq!(tab.js(drawn), json!([&each[..], &each[..], &each[..]].concat()));
            // The script changed the two that were there and put no copy in their place.
            assert_eq!(tab.js("[kept, moved].map(one => one.isConnected)"), json!([true, true]));
        },
    );
}

/// The dialog or menu from which the person acts is done. One that the answer has open stays.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_act_closes_the_dialog_or_the_menu_that_it_came_from() {
    let site = Site::start(|request| {
        if request.body.contains("good") {
            return see("/list");
        }
        let refused = request.body.contains("bad");
        let mut reply = html(page(
            &format!("After {}", request.path),
            &format!(
                "<button id=\"open\" commandfor=\"add\" command=\"show-modal\">Open</button>\
                 <dialog id=\"add\"{}><form method=\"post\"><input name=\"text\"><button id=\"save\">Save</button></form></dialog>\
                 <button id=\"more\" popovertarget=\"menu\">More</button>\
                 <div id=\"menu\" popover><a id=\"sort\" href=\"/list?sorted\">Sort</a></div>",
                if request.body.contains("again") {
                    " open"
                } else {
                    ""
                }
            ),
        ));
        reply.status = if refused { 422 } else { 200 };
        reply
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#more");
    tab.wait("menu.matches(':popover-open')");
    tab.click("#sort");
    tab.wait("document.title === 'After /list?sorted' && !menu.matches(':popover-open')");
    tab.click("#open");
    tab.wait("add.matches(':modal')");
    // It stays for a refusal, and when the answer has it open.
    for (time, text) in ["bad", "again"].into_iter().enumerate() {
        tab.fill("#add input", text);
        tab.click("#save");
        site.wait_for("POST", "/list?sorted", time + 1);
        tab.wait("!navigation.transition");
        assert_eq!(tab.js("add.matches(':modal')"), true, "{text}");
    }
    tab.fill("#add input", "good");
    tab.click("#save");
    tab.wait("!add.open");
    assert_eq!(tab.js("document.activeElement.id"), "open");
    assert!(tab.same_document());
}

/// Without an id, the same attributes say which link it is, and the name says which field.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_new_neighbour_takes_neither_the_focus_nor_the_text() {
    let site = changing(|time| {
        let link = |to: &str| format!("<a class=\"tab\" href=\"{to}\">Tab</a>");
        let more = if time == 0 {
            String::new()
        } else {
            link("/new") + "<input name=\"new\">"
        };
        format!(
            "<input type=\"checkbox\" name=\"tag\" value=\"x\" title=\"{time}\">\
             <input type=\"checkbox\" name=\"tag\" value=\"y\" title=\"{time}\">\
             <nav>{more}{}{}<label>{time}<input name=\"a\"></label><label>{time}<input name=\"b\"></label></nav>",
            link("/a"),
            link("/b")
        )
    });
    act(
        &site,
        |tab| {
            tab.fill("[name=a]", "for a");
            tab.js("document.querySelector('[value=y]').checked = true");
            tab.js("document.querySelector('[href=\"/a\"]').focus()");
        },
        |tab| {
            assert_eq!(
                tab.js("[...document.querySelectorAll('nav input')].map(field => field.name + field.value)"),
                json!(["new", "afor a", "b"])
            );
            assert_eq!(tab.js("document.activeElement.getAttribute('href')"), "/a");
            assert_eq!(tab.js("document.querySelector(':checked').value"), "y");
        },
    );
}

/// Rows with an id move with everything in them, and a text never lands in another row.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn rows_with_an_id_keep_their_state_when_the_order_changes() {
    let site = changing(|time| {
        let rows = match time {
            0 => vec![1, 2, 3, 4],
            1 => vec![4, 5, 3, 1],
            _ => vec![1, 3],
        };
        let rows: String = rows
            .iter()
            .map(|id| {
                format!(
                    "<li id=\"row-{id}\"><form method=\"post\" action=\"/note\" title=\"{time}\">\
                     <input type=\"hidden\" name=\"id\" value=\"{id}\"><input name=\"note\"></form>\
                     <details><summary>{id}</summary></details><div popover=\"manual\"></div></li>"
                )
            })
            .collect();
        format!("<ul>{rows}</ul>")
    });
    act(
        &site,
        |tab| {
            tab.js(
                "{ for (const row of document.querySelectorAll('li')) row.querySelector('[name=note]').value = 'for ' + row.id; \
                 const row = document.querySelector('#row-3'); row.querySelector('details').open = true; \
                 row.querySelector('div').showPopover(); \
                 row.querySelector('[name=note]').focus() }",
            );
        },
        |tab| {
            let rows = "[...document.querySelectorAll('li')].map(row => [row.id, ...[...row.querySelectorAll('input')]\
                .map(field => field.value), row.querySelector('details').open])";
            assert_eq!(
                tab.js(rows),
                json!([
                    ["row-4", "4", "for row-4", false],
                    ["row-5", "5", "", false],
                    ["row-3", "3", "for row-3", true],
                    ["row-1", "1", "for row-1", false]
                ])
            );
            let focus = "[document.activeElement, document.querySelector(':popover-open')].map(node => node?.closest('li').id)";
            assert_eq!(tab.js(focus), json!(["row-3", "row-3"]));
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(
                tab.js(rows),
                json!([
                    ["row-1", "1", "for row-1", false],
                    ["row-3", "3", "for row-3", true]
                ])
            );
            assert_eq!(tab.js(focus), json!(["row-3", "row-3"]));
        },
    );
}

/// The rows of a list as `(item, author, text)`, and whether their part is open.
const ROWS: &str = "[...document.querySelectorAll('.row')].map(row => \
    [row.querySelector('p').textContent, row.querySelector('details').open])";

fn row(item: usize, links: &[String], time: usize) -> String {
    let links: String = links
        .iter()
        .map(|to| format!("<a href=\"{to}\">Go</a>"))
        .collect();
    format!(
        "<li class=\"row\"><p>{item}</p>{links}<a href=\"/help\">Help</a><i>{time}</i>\
         <details><summary>More</summary></details></li>"
    )
}

/// Opens the part of one row and puts the focus on it.
fn open_row(tab: &Tab, item: usize) {
    tab.js(&format!(
        "{{ const row = [...document.querySelectorAll('.row')].find(row => row.querySelector('p').textContent === '{item}'); \
         row.querySelector('details').open = true; row.querySelector('summary').focus() }}"
    ));
}

/// Every row has a link to its item and one that all share. Both the rows and what they say change.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn rows_without_an_id_are_known_by_their_link() {
    let site = changing(|time| {
        let items: &[usize] = [&[1, 2, 3, 4][..], &[2, 3, 4], &[9, 4, 2, 8]][time];
        let rows: String = items
            .iter()
            .map(|item| row(*item, &[format!("/item/{item}")], time))
            .collect();
        format!("<ul>{rows}</ul>")
    });
    let focus = "document.activeElement.closest('.row')?.querySelector('p').textContent";
    act(
        &site,
        |tab| open_row(tab, 2),
        |tab| {
            assert_eq!(
                tab.js(ROWS),
                json!([["2", true], ["3", false], ["4", false]])
            );
            assert_eq!(tab.js(focus), "2");
            tab.js("next.click()");
            version(tab, 2);
            let rows = json!([["9", false], ["4", false], ["2", true], ["8", false]]);
            assert_eq!(tab.js(ROWS), rows);
            assert_eq!(tab.js(focus), "2");
        },
    );
}

/// Nothing says which row is which when all of them change, so nobody gets the state of another.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn rows_that_nothing_identifies_lose_their_state_and_never_pass_it_on() {
    let site = changing(|time| {
        let items = if time == 0 { 1..5 } else { 2..5 };
        // From the second page on nothing changes but the number of rows.
        let rows: String = items
            .skip(time.saturating_sub(1))
            .map(|item| row(item, &[], time.min(1)))
            .collect();
        format!("<ul id=\"rows\">{rows}</ul>")
    });
    act(
        &site,
        |tab| open_row(tab, 2),
        |tab| {
            assert_eq!(
                tab.js(ROWS),
                json!([["2", false], ["3", false], ["4", false]])
            );
            assert_eq!(tab.js("document.activeElement.id"), "rows");
            // A row that did not change is the same row, although the one before it went.
            open_row(tab, 3);
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(tab.js(ROWS), json!([["3", true], ["4", false]]));
            assert_eq!(tab.js("document.activeElement.tagName"), "SUMMARY");
        },
    );
}

/// Two forms with one address, and the version of the first becomes the one that the second had.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_version_does_not_say_which_form_it_was_in() {
    let site = changing(|time| {
        (1 + time..3 + time)
            .map(|version| {
                format!(
                    "<div><form class=\"note\" method=\"post\" action=\"/note\"><input type=\"hidden\" name=\"version\" \
                     value=\"{version}\"><input name=\"note\"></form></div>"
                )
            })
            .collect()
    });
    act(
        &site,
        |tab| {
            tab.js("document.querySelectorAll('[name=note]')[1].value = 'for the second'");
        },
        |tab| {
            assert_eq!(
                tab.js("[...document.querySelectorAll('.note')].map(form => [...new FormData(form).values()])"),
                json!([["2", ""], ["3", ""]])
            );
        },
    );
}

/// The only row of a list can be another one, and so can two parts with the same tag. A picture shows
/// something that a row mentions, such as who wrote it.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_lonely_row_two_parts_and_rows_with_a_picture_pass_nothing_on() {
    let site = changing(|time| {
        let face = |item: usize| {
            row(item, &[], time).replace("<i>", &format!("<img src=\"/face/{}\"><i>", item % 2))
        };
        format!(
            "<ul>{}</ul>{}{}<ol>{}{}</ol>",
            // The link that all rows have would identify a lonely one: see the evidence chapter.
            row(1 + time, &[], time).replace("<a href=\"/help\">Help</a>", ""),
            row(5, &[], time).replace("li", "div"),
            row(6, &[], time).replace("li", "div"),
            face(7 + time),
            face(8 + time)
        )
    });
    act(
        &site,
        |tab| [1, 5, 7].iter().for_each(|item| open_row(tab, *item)),
        |tab| {
            let rows = json!([
                ["2", false],
                ["5", false],
                ["6", false],
                ["8", false],
                ["9", false]
            ]);
            assert_eq!(tab.js(ROWS), rows);
        },
    );
}

/// Rows that are all alike keep their state while there are as many, and lose it otherwise.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn rows_that_are_all_alike_keep_their_state_only_in_the_same_number() {
    let site = changing(|time| format!("<ul>{}</ul>", row(1, &[], 0).repeat([3, 3, 2][time])));
    act(
        &site,
        |tab| {
            tab.js("document.querySelectorAll('.row details')[1].open = true");
        },
        |tab| {
            assert_eq!(
                tab.js(ROWS),
                json!([["1", false], ["1", true], ["1", false]])
            );
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(tab.js(ROWS), json!([["1", false], ["1", false]]));
        },
    );
}

/// An id that a page has twice identifies nothing. The link in the row still does.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_id_that_a_page_has_twice_is_ignored() {
    let site = changing(|time| {
        let items: &[usize] = [&[1, 2, 3][..], &[2, 3]][time];
        let rows: String = items
            .iter()
            .map(|item| {
                let link = [format!("/item/{item}")];
                let links = if *item == 3 { &link[..0] } else { &link[..] };
                row(*item, links, time).replace("<li", "<li id=\"same\"")
            })
            .collect();
        format!("<ul>{rows}</ul>")
    });
    act(
        &site,
        |tab| {
            open_row(tab, 3);
            open_row(tab, 2);
        },
        |tab| assert_eq!(tab.js(ROWS), json!([["2", true], ["3", false]])),
    );
}

/// A link can lead to something that the row only mentions, such as who wrote it. With a link of its
/// own the row is another one. Without it the script is wrong: see the evidence chapter.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_link_that_a_row_only_mentions_does_not_identify_it() {
    let site = changing(|time| {
        // The first message goes, and its author writes a new one.
        let messages: &[(usize, usize)] = [&[(1, 7), (2, 8)][..], &[(2, 8), (3, 7)]][time];
        let rows: String = messages
            .iter()
            .map(|(item, author)| {
                row(
                    *item,
                    &[format!("/message/{item}"), format!("/person/{author}")],
                    time,
                )
            })
            .collect();
        format!("<ul>{rows}</ul>")
    });
    act(
        &site,
        |tab| open_row(tab, 1),
        |tab| assert_eq!(tab.js(ROWS), json!([["2", false], ["3", false]])),
    );
}

/// One part of the page that shows another item starts again. One that only changes its state stays.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_part_that_shows_another_item_is_another_one() {
    let site = changing(|time| {
        let item = if time == 2 { 13 } else { 12 };
        let (to, word) = if time == 0 {
            ("/list?all", "Show")
        } else {
            ("/list", "Hide")
        };
        format!(
            "<p><a class=\"toggle\" href=\"{to}\">{word}</a> {time}</p><article class=\"row\"><p>{item}</p>\
             <a href=\"/item/{item}/files\">Files</a><a href=\"/help\">Help</a><i>{time}</i>\
             <details><summary>More</summary></details></article>\
             <table><tr id=\"r\"><td>{time}</td><td>{time}<details class=\"cell\"><summary>Cell</summary></details></td>\
             <td>{time}</td></tr></table>"
        )
    });
    let cell = "document.querySelector('.cell').open";
    act(
        &site,
        |tab| {
            open_row(tab, 12);
            tab.js("document.querySelector('.cell').open = true");
            tab.js("document.querySelector('.toggle').focus()");
        },
        |tab| {
            assert_eq!(tab.js(ROWS), json!([["12", true]]));
            assert_eq!(tab.js("document.activeElement.textContent"), "Hide");
            assert_eq!(tab.js(cell), true);
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(tab.js(ROWS), json!([["13", false]]));
            assert_eq!(tab.js(cell), true);
        },
    );
}

/// An element with an id is found wherever it goes, also inside something new.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_element_with_an_id_keeps_its_state_in_another_place() {
    let site = changing(|time| {
        let card = "<p id=\"card\"><input name=\"note\"></p>";
        match time {
            0 => format!("<section id=\"todo\">{card}</section><section id=\"done\"></section>"),
            1 => format!("<section id=\"todo\"></section><section id=\"done\">{card}</section>"),
            _ => format!("<article><div>{card}</div></article>"),
        }
    });
    let state = "[card.parentNode.id, card.firstChild.value, document.activeElement.name]";
    act(
        &site,
        |tab| tab.fill("[name=note]", "typed"),
        |tab| {
            assert_eq!(tab.js(state), json!(["done", "typed", "note"]));
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(tab.js(state), json!(["", "typed", "note"]));
        },
    );
}

/// Two forms with one address and no id are the same to the script. It gives up the text.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_text_is_dropped_when_nothing_says_which_form_it_was_in() {
    let site = changing(|time| {
        // The third page is the second one again.
        let time = time.min(1);
        (1..4 - time)
            .map(|id| {
                format!(
                    "<form class=\"note\" title=\"{time}\" method=\"post\" action=\"/note\"><a href=\"/item/{id}\">Item</a>\
                     <input type=\"hidden\" name=\"id\" value=\"{id}\"><input name=\"note\"></form>"
                )
            })
            .collect()
    });
    let write = "document.querySelectorAll('[name=note]').forEach((field, at) => field.value = 'for ' + (at + 1))";
    let read =
        "[...document.querySelectorAll('.note')].map(form => [...new FormData(form).values()])";
    act(
        &site,
        |tab| {
            tab.js(write);
        },
        |tab| {
            assert_eq!(tab.js(read), json!([["1", ""], ["2", ""]]));
            // Forms that did not change and are where they were are the same.
            tab.js(write);
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(tab.js(read), json!([["1", "for 1"], ["2", "for 2"]]));
        },
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn media_plays_on_even_when_it_moves() {
    let site = Site::start(|request| match request.path.as_str() {
        "/tone.wav" => reply(200, "audio/wav", tone()),
        "/act" => see("/list?moved"),
        path => {
            let song = "<section id=\"song\"><audio id=\"play\" src=\"/tone.wav\" loop controls></audio></section>";
            let (one, two) = ("<p id=\"one\"></p>", "<p id=\"two\"></p>");
            let body = if path == "/list" {
                [one, two, song]
            } else {
                [song, one, two]
            };
            html(page(
                &format!("At {path}"),
                &format!("{ACT}{}", body.concat()),
            ))
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.js("play.play()");
    tab.js("window.stops = 0; for (const stop of ['pause', 'emptied', 'seeking']) play.addEventListener(stop, () => stops += 1)");
    tab.wait("play.currentTime > 0.1");
    tab.click("#go");
    tab.wait("document.title === 'At /list?moved'");
    assert_eq!(tab.js("song.nextElementSibling.id"), "one");
    tab.js("window.from = play.currentTime");
    tab.wait("play.currentTime !== from");
    assert_eq!(tab.js("[play.paused, stops]"), json!([false, 0]));
}

/// Two seconds of silence with a header.
fn tone() -> Vec<u8> {
    let size = 16_000u32;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    for part in [1u16, 1] {
        file.extend(part.to_le_bytes());
    }
    for part in [8000u32, 8000] {
        file.extend(part.to_le_bytes());
    }
    for part in [1u16, 8] {
        file.extend(part.to_le_bytes());
    }
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(vec![128u8; size as usize]);
    file
}

/// `form.matches` is the field when a field has that name, and so are `form.id` and the others.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn fields_can_have_the_names_of_the_browser() {
    const NAMES: [&str; 14] = [
        "id",
        "action",
        "method",
        "attributes",
        "childNodes",
        "firstChild",
        "nextSibling",
        "parentNode",
        "nodeName",
        "matches",
        "closest",
        "contains",
        "children",
        "getAttribute",
    ];
    let site = changing(|time| {
        let fields: String = NAMES
            .iter()
            .map(|name| format!("<input name=\"{name}\" value=\"{time}\">"))
            .collect();
        format!("<form id=\"odd\" action=\"/odd\">{fields}</form><p id=\"last\">{time}</p>")
    });
    act(
        &site,
        |tab| {
            tab.js("document.querySelector('[name=matches]').focus()");
            tab.write("typed ");
        },
        |tab| {
            let mut wanted = vec!["1"; NAMES.len()];
            wanted[9] = "typed 0";
            assert_eq!(
                tab.js("[...new FormData(document.querySelector('#odd')).values()]"),
                json!(wanted)
            );
            assert_eq!(
                tab.js("[document.activeElement.name, last.textContent]"),
                json!(["matches", "1"])
            );
        },
    );
}

/// Safari has no `moveBefore`. Moving takes focus away there, and the script gives it back.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn focus_and_text_survive_a_move_without_move_before() {
    let site = changing(|time| {
        let rows = if time == 0 { [1, 2, 3] } else { [3, 1, 2] };
        rows.map(|id| format!("<p id=\"p{id}\"><input id=\"i{id}\"></p>"))
            .concat()
    });
    let browser = Browser::start();
    let tab = browser.tab("delete Element.prototype.moveBefore");
    tab.open(&site.at("/list"));
    tab.js("i3.focus()");
    tab.write("three");
    tab.js("i3.setSelectionRange(1, 2)");
    tab.js("go.form.requestSubmit(go)");
    version(&tab, 1);
    assert_eq!(
        tab.js("[document.querySelector('main p').id, i3.value, document.activeElement.id, i3.selectionStart, i3.selectionEnd]"),
        json!(["p3", "three", "i3", 1, 2])
    );
}

/// Whatever the two pages are, the result is the page that a new document would have.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn any_page_over_any_other_gives_the_new_page() {
    let site = Site::start(|request| {
        let seed = request
            .path
            .split_once('?')
            .map_or(0, |(_, seed)| seed.parse().unwrap());
        let mut reply = html(whole("Page", SCRIPT, &random(seed)));
        // The test itself has to parse the answer once more.
        reply.headers.push((
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'self'"
                .to_owned(),
        ));
        reply
    });
    let browser = Browser::start();
    // Chromium stops a tab after 200 steps in ten seconds.
    for start in [1, 151, 301, 451] {
        let tab = browser.tab(LISTEN);
        tab.open(&site.at("/list"));
        let wrong = tab.js(&format!(
            "(async () => {{ for (let seed = {start}; seed < {start} + 150; seed += 1) {{
                await navigation.navigate('/list?' + seed).finished;
                const text = await (await fetch(location)).text();
                const page = new DOMParser().parseFromString(text, 'text/html');
                document.querySelector('[tabindex]')?.removeAttribute('tabindex');
                if (!page.documentElement.isEqualNode(document.documentElement))
                    return [seed, page.body.innerHTML, document.body.innerHTML];
            }} return null }})()"
        ));
        assert_eq!(wrong, Value::Null);
        assert!(tab.same_document());
    }
}

/// A page of nested elements that share their ids, tags and names with the other pages.
fn random(seed: u64) -> String {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 20) as usize % below
    };
    let mut ids: Vec<usize> = (0..12).collect();
    let mut out = String::new();
    let mut open: Vec<&str> = vec![];
    for _ in 0..next(60) {
        match next(6) {
            0 if !open.is_empty() => out += &format!("</{}>", open.pop().unwrap()),
            1 => out += ["one ", "two ", "<!-- three -->"][next(3)],
            2 => {
                let kind = ["text", "checkbox", "hidden"][next(3)];
                out += &format!(
                    "<input type=\"{kind}\" name=\"f{}\" value=\"{}\">",
                    next(3),
                    next(3)
                );
            }
            _ => {
                let tag = ["div", "section", "form", "details", "span"][next(5)];
                out += &format!("<{tag}");
                if next(2) == 0 && !ids.is_empty() {
                    out += &format!(" id=\"i{}\"", ids.swap_remove(next(ids.len())));
                }
                if next(3) == 0 {
                    out += &format!(" class=\"c{}\"", next(3));
                }
                if tag == "form" {
                    out += &format!(" action=\"/{}\"", next(2));
                }
                out += ">";
                open.push(tag);
            }
        }
    }
    for tag in open.into_iter().rev() {
        out += &format!("</{tag}>");
    }
    out
}

// 3. Order and history.

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_late_answer_never_replaces_a_newer_one() {
    let slow = Gate::default();
    let held = slow.clone();
    let site = Site::start(move |request| {
        if request.path == "/list?slow" {
            held.pass();
        }
        html(page(
            &format!("At {}", request.path),
            "<a id=\"slow\" href=\"/list?slow\">Slow</a><a id=\"fast\" href=\"/list?fast\">Fast</a>",
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#slow");
    site.wait_for("GET", "/list?slow", 1);
    // The browser makes a second request for one address wait for the first, unless that one ends.
    tab.click("#slow");
    site.wait_for("GET", "/list?slow", 2);
    // The address does not change before the page does.
    assert_eq!(tab.js("location.search"), "");
    tab.click("#fast");
    tab.wait("document.title === 'At /list?fast'");
    slow.open();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        tab.js("document.title + location.search"),
        "At /list?fast?fast"
    );
    assert_eq!(tab.js("navigation.entries().length"), 2);
    assert!(tab.same_document());
}

/// A page asked for after a form waits for it, so that it shows what the form did.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn two_quick_forms_go_in_order_and_the_last_page_has_both() {
    let slow = Gate::default();
    let held = slow.clone();
    let done = Mutex::new(String::new());
    let site = Site::start(move |request| {
        if request.method == "POST" {
            if request.body.contains("one") {
                held.pass();
            }
            done.lock()
                .unwrap()
                .push_str(request.field("text").unwrap());
            return see("/list");
        }
        let form = |id: &str| {
            format!(
                "<form id=\"{id}\" method=\"post\" action=\"/{id}\"><input id=\"in-{id}\" name=\"text\"></form>"
            )
        };
        html(page(
            "List",
            &format!("<p>{}</p>{}{}", done.lock().unwrap(), form("a"), form("b")),
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("#in-a", "one");
    tab.press("Enter");
    site.wait_for("POST", "/a", 1);
    tab.fill("#in-b", "two");
    tab.press("Enter");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(site.count("POST", "/b"), 0);
    slow.open();
    tab.wait("document.querySelector('p').textContent === 'onetwo'");
    // Both were sent, so neither field keeps its text.
    assert_eq!(
        tab.js("[document.querySelector('#in-a').value, document.querySelector('#in-b').value]"),
        json!(["", ""])
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_double_press_sends_a_form_once() {
    let slow = Gate::default();
    let held = slow.clone();
    let site = Site::start(move |request| {
        if request.method == "POST" {
            held.pass();
            return see("/list?added");
        }
        html(page(
            &format!("At {}", request.path),
            "<form method=\"post\" action=\"/add\"><input name=\"text\"><button>Add</button></form>",
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("input", "a");
    tab.click("button");
    tab.click("button");
    site.wait_for("POST", "/add", 1);
    tab.click("button");
    std::thread::sleep(Duration::from_millis(100));
    slow.open();
    tab.wait("document.title === 'At /list?added'");
    assert_eq!(site.count("POST", "/add"), 1);
    // The same form can go again afterwards.
    tab.fill("input", "a");
    tab.click("button");
    site.wait_for("POST", "/add", 2);
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn back_and_forward_bring_the_page_and_its_scroll() {
    let site = Site::start(|request| {
        let tall = if request.path.contains("short") {
            ""
        } else {
            "<div class=\"tall\"></div>"
        };
        html(page(
            &format!("At {}", request.path),
            &format!(
                "<a id=\"short\" href=\"/list?short\">Short</a>{tall}<a id=\"end\" href=\"/list?short\">End</a>"
            ),
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.js("scrollTo(0, 1200)");
    tab.js("document.querySelector('#short').click()");
    tab.wait("document.title === 'At /list?short'");
    assert_eq!(tab.js("scrollY"), 0);
    tab.js("history.back()");
    tab.wait("document.title === 'At /list' && scrollY === 1200");
    assert_eq!(tab.js("location.search"), "");
    tab.js("history.forward()");
    tab.wait("document.title === 'At /list?short' && location.search === '?short'");
    assert!(tab.same_document());
    // Back fetched the page again: it shows what the server has now.
    assert_eq!(site.count("GET", "/list"), 2);
}

/// The browser keeps a whole page in memory for a step back from another one. The headless shell
/// does not, and says so, and then the script may not add a reason of its own.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_step_back_from_another_page_is_as_good_as_without_the_script() {
    let run = |script: &'static str| {
        let site = Site::start(move |request| {
            html(whole(
                &format!("At {}", request.path),
                script,
                "<a id=\"next\" href=\"/list?next\">Next</a><a id=\"other\" href=\"/other\">Other</a>\
                 <form method=\"post\" action=\"/list?sent\"><button id=\"send\">Send</button></form><input id=\"field\">",
            ))
        });
        let browser = Browser::start();
        let tab = browser.tab(LISTEN);
        tab.open(&site.at("/list"));
        tab.click("#next");
        tab.wait("document.readyState === 'complete' && document.title === 'At /list?next'");
        tab.fill("#field", "typed");
        tab.js("addEventListener('pageshow', event => window.kept = event.persisted)");
        tab.click("#other");
        tab.wait("document.title === 'At /other'");
        tab.js("history.back()");
        tab.wait("document.title === 'At /list?next' && document.querySelector('#field')?.value === 'typed'");
        let reasons = browser.forgotten.lock().unwrap().clone();
        assert!(
            tab.js("window.kept") == true
                || reasons.contains(&json!("BackForwardCacheDisabledForDelegate")),
            "{reasons:?}"
        );
        // The page that comes back still works with the script.
        tab.click("#next");
        tab.wait("document.readyState === 'complete' && document.title === 'At /list?next'");
        reasons
    };
    assert_eq!(run(SCRIPT), run(""));
}

/// A form that the browser keeps for itself says that nothing of it stays, so what somebody typed there
/// is gone after a step back, also from a page that the script or the browser has held in memory.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_step_back_brings_no_text_of_a_local_form() {
    let slip = "<form method=\"dialog\" autocomplete=\"off\"><input id=\"name\" name=\"reset\"></form><input id=\"field\">";
    let site = Site::start(move |request| match (&*request.method, &*request.path) {
        ("POST", _) => {
            let mut answer = reply(303, "text/html; charset=utf-8", "");
            answer.headers.push(("Location", "/other".into()));
            answer
        }
        (_, "/other") => html(page("Other", "<p>Done.</p>")),
        _ => html(page("List", &format!("<form method=\"post\"><button id=\"send\">Send</button></form>{slip}"))),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    let fill = || {
        tab.fill("#name", "Ana");
        tab.fill("#field", "typed");
    };
    let values = "[document.querySelector('#name').value, document.querySelector('#field').value]";
    fill();
    tab.click("#send");
    tab.wait("document.title === 'Other'");
    assert!(tab.same_document());
    tab.js("history.back()");
    tab.wait("document.title === 'List' && document.querySelector('#field')?.value === 'typed'");
    assert_eq!(tab.js(values), json!(["", "typed"]));
    // The browser says so before it holds a page in its memory.
    fill();
    tab.js("dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }))");
    assert_eq!(tab.js(values), json!(["", "typed"]));
}

/// A page may say that the browser can keep it. After a form that is old, so the script does what the
/// browser does and asks the server again, also for the links after it.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_page_from_the_cache_never_shows_the_state_before_an_act() {
    let done = AtomicUsize::new(0);
    let site = Site::start(move |request| {
        if request.method == "POST" {
            let done = done.fetch_add(1, Ordering::Relaxed);
            return if done == 0 { see("/list") } else { lost() };
        }
        let title = format!("Done {}", done.load(Ordering::Relaxed));
        let mut reply = html(page(&title, ACT));
        reply
            .headers
            .push(("Cache-Control", "max-age=600".to_owned()));
        reply
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    let go = |step: &str, search: &str| {
        tab.js(step);
        tab.wait(&format!(
            "location.search === '{search}' && !navigation.transition"
        ));
    };
    go("next.click()", "?next");
    go("history.back()", "");
    // Before any form the browser may answer alone.
    assert_eq!(
        (site.count("GET", "/list"), site.count("GET", "/list?next")),
        (1, 1)
    );
    tab.click("#go");
    tab.wait("document.title === 'Done 1'");
    go("next.click()", "?next");
    assert_eq!(tab.js("document.title"), "Done 1");
    // Nor when the answer to the form is lost.
    tab.click("#go");
    tab.wait("document.title === 'Done 2'");
    assert!(tab.same_document());
}

/// The browser can ask for a page while the pointer rests on its link. An open page keeps it over an
/// act, so the answer to a form has to clear it.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_page_asked_for_before_an_act_is_cleared_by_the_answer() {
    let done = AtomicUsize::new(0);
    let site = Site::start(move |request| match request.path.as_str() {
        "/act" => {
            done.fetch_add(1, Ordering::Relaxed);
            let mut reply = see("/list");
            let clear = "\"prefetchCache\", \"prerenderCache\"".to_owned();
            reply.headers.push(("Clear-Site-Data", clear));
            reply
        }
        "/rules" => reply(
            200,
            "application/speculationrules+json",
            r#"{"prefetch":[{"source":"document","where":{"href_matches":"/other"},"eagerness":"moderate"}]}"#,
        ),
        path => {
            let title = format!("Done {} at {path}", done.load(Ordering::Relaxed));
            let mut reply = html(page(
                &title,
                &format!("{ACT}<a id=\"other\" href=\"/other\">Other</a>"),
            ));
            reply
                .headers
                .push(("Speculation-Rules", "\"/rules\"".to_owned()));
            reply
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.hover("#other");
    site.wait_for("GET", "/other", 1);
    tab.click("#go");
    tab.wait("document.title === 'Done 1 at /list'");
    tab.click("#other");
    tab.wait("document.title === 'Done 1 at /other'");
}

/// The address is the one after the redirect. Acts on one page add no steps to the history.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_address_is_the_one_after_the_redirect() {
    let site = Site::start(|request| match request.path.as_str() {
        "/same" => see("/list"),
        "/state" => see("/list?open=3"),
        "/make" => see("/item/7"),
        path => html(page(
            &format!("At {path}"),
            "<form method=\"post\" action=\"/same\"><button id=\"same\">Same</button>\
             <button id=\"state\" formaction=\"/state\">State</button>\
             <button id=\"make\" formaction=\"/make\">Make</button></form><input id=\"field\"><div class=\"tall\"></div>",
        )),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    let place = "[location.pathname + location.search, navigation.entries().length, navigation.currentEntry.index]";
    let start = tab.js(place);
    let entries = start[1].as_u64().unwrap();
    tab.click("#same");
    site.wait_for("GET", "/list", 2);
    tab.wait("!navigation.transition");
    assert_eq!(tab.js(place), start);
    tab.click("#state");
    tab.wait("document.title === 'At /list?open=3'");
    assert_eq!(tab.js(place), json!(["/list?open=3", entries + 1, entries]));
    // Another page is new from top to bottom, and it is asked for once.
    tab.fill("#field", "typed");
    tab.js("scrollTo(0, 20)");
    tab.click("#make");
    tab.wait("document.title === 'At /item/7'");
    tab.wait("!navigation.transition");
    assert_eq!(tab.js(place), json!(["/item/7", entries + 2, entries + 1]));
    assert_eq!(tab.js("[field.value, scrollY]"), json!(["", 0]));
    assert_eq!(site.count("GET", "/item/7"), 1);
    // One step back has the page as it was left.
    tab.js("history.back()");
    tab.wait("document.title === 'At /list?open=3'");
    tab.wait("!navigation.transition");
    assert_eq!(tab.js("[field.value, scrollY]"), json!(["typed", 20]));
    assert!(tab.same_document());
}

/// An error page takes the place of the page, and one step back has the text.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_error_page_does_not_lose_the_text() {
    let site = Site::start(|request| {
        if request.method == "POST" {
            let mut reply = html(page("Broken", ""));
            reply.status = 500;
            return reply;
        }
        html(page(
            "List",
            "<form method=\"post\"><textarea name=\"text\"></textarea><button>Go</button></form>",
        ))
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.js("document.querySelector('textarea').focus()");
    tab.write("a long text");
    tab.click("button");
    tab.wait("document.title === 'Broken'");
    assert_eq!(tab.js("document.querySelector('form')"), Value::Null);
    tab.js("history.back()");
    tab.wait("document.title === 'List' && !navigation.transition");
    assert_eq!(
        tab.js("document.querySelector('textarea').value"),
        "a long text"
    );
    assert_eq!(site.count("POST", "/list"), 1);
}

/// Signed out in another tab: the answer is another page, and nothing of this one stays.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_redirect_to_another_page_replaces_everything() {
    let site = Site::start(|request| match request.path.as_str() {
        "/list?next" => see("/sign-in"),
        path => html(page(
            &format!("At {path}"),
            "<a id=\"next\" href=\"/list?next\">Next</a><form method=\"post\" action=\"/find\"><input id=\"field\" name=\"text\"></form>",
        )),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("#field", "private");
    tab.click("#next");
    tab.wait("document.title === 'At /sign-in'");
    assert_eq!(
        tab.js("[location.pathname, field.value]"),
        json!(["/sign-in", ""])
    );
}

// 4. Accessibility.

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_change_of_page_is_announced_by_its_title() {
    // A screen reader only reads a change of a region that was there before.
    let site = changing(|time| format!("<p>{time}</p><p role=\"status\">Saved {time}</p>"));
    act(
        &site,
        |tab| {
            tab.js("window.region = document.querySelector('[role=status]')");
        },
        |tab| {
            assert_eq!(tab.js("window.told"), json!(["Version 1"]));
            assert_eq!(
                tab.js("[region.isConnected, region.textContent]"),
                json!([true, "Saved 1"])
            );
            tab.click("#next");
            version(tab, 2);
            assert_eq!(tab.js("window.told"), json!(["Version 1", "Version 2"]));
        },
    );
}

/// The button of a deleted row takes the focus with it. The list is the nearest thing left.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn focus_goes_to_the_nearest_place_when_its_element_is_gone() {
    let site = changing(|time| {
        let row =
            |id: usize| format!("<li id=\"row-{id}\"><button id=\"b{id}\">Delete</button></li>");
        let rows: String = (time.min(2) + 1..4).map(row).collect();
        let off = if time == 3 { " disabled" } else { "" };
        format!("<ul id=\"rows\">{rows}</ul><button id=\"last\"{off}>Last</button>")
    });
    act(
        &site,
        |tab| {
            tab.js("b1.focus()");
        },
        |tab| {
            assert_eq!(
                tab.js("[document.activeElement.id, rows.tabIndex]"),
                json!(["rows", -1])
            );
            // It stays there with the next page, and is not given again, which would be read out.
            tab.js("window.again = 0; rows.addEventListener('focus', () => again += 1)");
            tab.js("next.click()");
            version(tab, 2);
            assert_eq!(
                tab.js("[document.activeElement.id, again]"),
                json!(["rows", 0])
            );
            // The help it needed goes away with the focus.
            tab.js("last.focus()");
            assert_eq!(tab.js("rows.hasAttribute('tabindex')"), false);
            // A button that the new page disables cannot keep the focus either.
            tab.js("next.click()");
            version(tab, 3);
            assert_eq!(tab.js("document.activeElement.tagName"), "MAIN");
        },
    );
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_new_page_gets_the_focus_at_its_heading_or_at_the_field_that_asks() {
    let gate = Gate::default();
    let held = gate.clone();
    let site = Site::start(move |request| match request.path.as_str() {
        "/make" => see("/item/7"),
        path => {
            if path.contains("late") {
                held.pass();
            }
            let field = if path.contains("edit") {
                "<input id=\"name\" autofocus>"
            } else {
                ""
            };
            html(page(
                &format!("At {path}"),
                &format!(
                    "<a id=\"edit\" href=\"/list?edit\">Edit</a><a id=\"late\" href=\"/list?late-edit\">Late</a>\
                    <a id=\"none\" href=\"/list\">None</a>{field}<input id=\"other\">\
                    <form method=\"post\" action=\"/make\"><button id=\"make\">Make</button></form>"
                ),
            ))
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#edit");
    tab.wait("document.activeElement.id === 'name'");
    // Somebody who is typing elsewhere by then stays there.
    tab.click("#none");
    tab.wait("document.title === 'At /list'");
    tab.click("#late");
    site.wait_for("GET", "/list?late-edit", 1);
    tab.js("other.focus()");
    gate.open();
    tab.wait("document.title === 'At /list?late-edit'");
    assert_eq!(tab.js("document.activeElement.id"), "other");
    // The field is there already, and the page asks again.
    tab.click("#edit");
    tab.wait("document.title === 'At /list?edit'");
    assert_eq!(tab.js("document.activeElement.id"), "name");
    tab.click("#make");
    tab.wait("document.title === 'At /item/7'");
    assert_eq!(tab.js("document.activeElement.tagName"), "MAIN");
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_new_page_without_a_main_part_gets_the_focus_at_its_heading_or_its_start() {
    let site = Site::start(|request| match request.path.as_str() {
        "/list" => html(page(
            "List",
            "<form method=\"post\"><button formaction=\"/a\">A</button></form>",
        )),
        path => html(format!(
            "<!DOCTYPE html><title>At {path}</title>{SCRIPT}<body><p>First</p>{}\
             <form method=\"post\"><button formaction=\"/b\">B</button></form>",
            if path == "/a" { "<h1>Heading</h1>" } else { "" }
        )),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    for (path, place) in [("/a", "Heading"), ("/b", "First")] {
        tab.click("button");
        tab.wait(&format!("document.title === 'At {path}'"));
        assert_eq!(tab.js("document.activeElement.textContent"), place);
    }
}

/// The script moves nothing by itself, and the scroll of a step back does not slide.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn nothing_moves_when_the_person_asked_for_less_motion() {
    let site = still("<div class=\"tall\"></div>");
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.call(
        "Emulation.setEmulatedMedia",
        json!({"features":[{"name":"prefers-reduced-motion", "value":"reduce"}]}),
    );
    tab.open(&site.at("/list"));
    tab.js("window.slid = 0; document.addEventListener('scroll', () => slid += 1)");
    tab.js("scrollTo(0, 1500)");
    tab.wait("slid === 1");
    tab.js("next.click()");
    version(&tab, 1);
    tab.js("scrollTo(0, 0)");
    tab.wait("slid === 2");
    tab.js("history.back()");
    version(&tab, 2);
    tab.wait("slid === 3");
    assert_eq!(
        tab.js("[scrollY, document.getAnimations().length]"),
        json!([1500, 0])
    );
}

// 6. Security. `Site` also fails each test that breaks its strict policy.

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_strict_policy_holds_and_what_a_page_brings_does_not_run() {
    let site = changing(|time| {
        format!(
            "<p id=\"text\">{time}</p><p id=\"made\">&lt;img src=x onerror=alert(1)&gt;</p>\
             <noscript><img src=\"/picture\">{time}</noscript>"
        )
    });
    act(
        &site,
        |tab| {
            // The policy of the test is on: a string cannot become markup outside the script.
            assert_eq!(
                tab.js("try { document.createElement('p').innerHTML = '<b>'; 'made' } catch (error) { error.name }"),
                "TypeError"
            );
        },
        |tab| {
            assert_eq!(tab.js("made.children.length"), 0);
            // With scripts on, what is in noscript is text, and nothing in it is asked for.
            assert_eq!(
                tab.js("document.querySelector('noscript').textContent"),
                "<img src=\"/picture\">1"
            );
            assert_eq!(tab.js("made.textContent"), "<img src=x onerror=alert(1)>");
        },
    );
    assert_eq!(site.count("GET", "/picture"), 0);
    // The assertion above is itself one report, and the only one.
    let reports = site.count("POST", "/violation");
    assert!(reports <= 1, "{reports}");
    site.forgive();
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_script_asks_only_its_own_origin() {
    let other = Site::start(|_| html("<!DOCTYPE html><title>Elsewhere</title>"));
    let away = other.at("/");
    let site = Site::start(move |request| match request.path.as_str() {
        "/list?away" => see(&away),
        _ => html(page("List", "<a id=\"next\" href=\"/list?away\">Next</a>")),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.click("#next");
    tab.wait("document.title === 'Elsewhere'");
    // The browser asked the other server once, as a navigation, and the script never did.
    let asked: Vec<_> = other.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].headers["sec-fetch-mode"], "navigate");
}

/// The browser of this test has no such memory, so the event is made here. A private page of
/// somebody who has signed out is gone then, and the page of somebody who is there keeps its text.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_page_out_of_the_memory_of_the_browser_asks_the_server_again() {
    let who = Arc::new(Mutex::new("Ann"));
    let now = who.clone();
    let site = Site::start(move |_| match *now.lock().unwrap() {
        "" => reply(401, "text/html; charset=utf-8", "<!DOCTYPE html><title>Sign in</title><main>Sign in</main>"),
        name => html(page(name, &format!("<p id=\"name\">{name}</p><input id=\"field\">"))),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    tab.fill("#field", "typed");
    let back = "dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }))";
    let asked = site.count("GET", "/list");
    tab.js("dispatchEvent(new PageTransitionEvent('pageshow', { persisted: false }))");
    tab.js(back);
    site.wait_for("GET", "/list", asked + 1);
    assert_eq!(tab.js("[document.title, field.value]"), json!(["Ann", "typed"]));
    *who.lock().unwrap() = "Ben";
    tab.js(back);
    tab.wait("document.title === 'Ben'");
    assert_eq!(tab.js("document.querySelector('#name').textContent"), "Ben");
    assert!(tab.same_document());
    *who.lock().unwrap() = "";
    tab.js(back);
    tab.wait("document.title === 'Sign in'");
}

// 8. A reload during development.

const STREAM: &str = "<link rel=\"alternate\" type=\"text/event-stream\" href=\"/changes\">";

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_change_of_the_view_reaches_the_open_page_and_keeps_the_text() {
    let (tell, told) = mpsc::channel();
    let told = Arc::new(Mutex::new(told));
    let view = Arc::new(Mutex::new("one"));
    let shown = view.clone();
    let slow = Gate::default();
    let held = slow.clone();
    let site = Site::start(move |request| match request.path.as_str() {
        "/changes" => {
            let mut stream = reply(200, "text/event-stream", "");
            stream.events = Some(told.clone());
            stream
        }
        path if path.ends_with(".css") => {
            if path == "/two.css" {
                held.pass();
            }
            reply(200, "text/css", "main { color: red }")
        }
        _ => {
            let view = *shown.lock().unwrap();
            let style = format!("<link rel=\"stylesheet\" href=\"/{view}.css\">");
            html(whole(
                view,
                &format!("{SCRIPT}{STREAM}{style}"),
                "<input id=\"field\"><div class=\"tall\"></div>",
            ))
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    site.wait_for("GET", "/changes", 1);
    tab.fill("#field", "typed");
    tab.js("scrollTo(0, 300)");
    *view.lock().unwrap() = "two";
    tell.send("changed").unwrap();
    // The new page waits for its style sheet, so that nobody sees it without one.
    site.wait_for("GET", "/two.css", 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(tab.js("document.title"), "one");
    slow.open();
    tab.wait("document.title === 'two'");
    assert_eq!(
        tab.js("[field.value, scrollY, document.activeElement.id, window.told ?? null]"),
        json!(["typed", 300, "field", null])
    );
    assert_eq!(
        tab.js("[...document.styleSheets].map(sheet => new URL(sheet.href).pathname)"),
        json!(["/style.css", "/two.css"])
    );
    // The service starts again with a new view: its connection ends and comes back.
    *view.lock().unwrap() = "three";
    tell.send("").unwrap();
    tab.wait("document.title === 'three'");
    assert_eq!(tab.js("field.value"), "typed");
    assert!(tab.same_document());
    tell.send("").unwrap();
}

/// A tab in the background holds no connection. It learns what changed when somebody looks at it.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_hidden_tab_leaves_its_connection_to_the_others() {
    let (tell, told) = mpsc::channel();
    let told = Arc::new(Mutex::new(told));
    let view = Arc::new(Mutex::new("one"));
    let shown = view.clone();
    let site = Site::start(move |request| match request.path.as_str() {
        "/changes" => {
            let mut stream = reply(200, "text/event-stream", "");
            stream.events = Some(told.clone());
            stream
        }
        _ => html(whole(*shown.lock().unwrap(), &format!("{SCRIPT}{STREAM}"), "")),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    site.wait_for("GET", "/changes", 1);
    let turn = |hidden: bool| {
        tab.js(&format!("Object.defineProperty(document, 'hidden', {{ value: {hidden}, configurable: true }}); document.dispatchEvent(new Event('visibilitychange'))"));
    };
    turn(true);
    *view.lock().unwrap() = "two";
    tell.send("changed").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(tab.js("document.title"), "one");
    tell.send("").unwrap();
    turn(false);
    tab.wait("document.title === 'two'");
    assert_eq!(site.count("GET", "/changes"), 2);
    tell.send("").unwrap();
}

/// The answer to a change of the view can be older than the page that a form brought meanwhile.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_reload_never_replaces_the_answer_of_a_later_act() {
    let (tell, told) = mpsc::channel();
    let told = Arc::new(Mutex::new(told));
    let gate = Gate::default();
    let held = gate.clone();
    let times = AtomicUsize::new(0);
    let site = Site::start(move |request| match request.path.as_str() {
        "/changes" => {
            let mut stream = reply(200, "text/event-stream", "");
            stream.events = Some(told.clone());
            stream
        }
        "/act" => see("/list"),
        _ => {
            let time = times.fetch_add(1, Ordering::Relaxed);
            if time == 1 {
                held.pass();
            }
            let head = format!("{SCRIPT}{STREAM}");
            html(whole(&format!("Version {time}"), &head, ACT))
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/list"));
    site.wait_for("GET", "/changes", 1);
    tell.send("changed").unwrap();
    site.wait_for("GET", "/list", 2);
    // The act calls the reload off. Otherwise the browser would make it wait for the same address.
    let start = Instant::now();
    tab.click("#go");
    version(&tab, 2);
    assert!(start.elapsed() < Duration::from_secs(5));
    gate.open();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(tab.js("document.title"), "Version 2");
    tell.send("").unwrap();
}

/// What an answer says about a form is in no other answer, so a reload during the form is dropped.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_reload_never_takes_away_what_the_answer_to_a_form_says() {
    const SAID: &str = "document.querySelector('strong').textContent";
    let (tell, told) = mpsc::channel();
    let told = Arc::new(Mutex::new(told));
    let gates = [Gate::default(), Gate::default()];
    let held = gates.clone();
    let added = AtomicUsize::new(0);
    let site = Site::start(move |request| {
        let view = |words: &str| {
            let form = format!(
                "<form method=\"post\" action=\"/act\"><input id=\"field\" name=\"text\">\
                 <button id=\"go\">Add</button></form><strong>{words}</strong>"
            );
            whole("List", &format!("{SCRIPT}{STREAM}"), &form)
        };
        match request.path.as_str() {
            "/changes" => {
                let mut stream = reply(200, "text/event-stream", "");
                stream.events = Some(told.clone());
                stream
            }
            "/act" if request.field("text") == Some("") => {
                held[0].pass();
                reply(422, "text/html; charset=utf-8", view("Fill this in."))
            }
            "/act" => {
                held[1].pass();
                added.store(1, Ordering::Relaxed);
                see("/list")
            }
            // Only the first page after the act says it.
            _ => html(view(["", "Added."][added.swap(0, Ordering::Relaxed)])),
        }
    });
    let browser = Browser::start();
    // Counts the changes that the page has heard of.
    let tab = browser.tab(
        "window.heard = 0; window.EventSource = class extends EventSource { \
         constructor(to) { super(to); this.addEventListener('message', () => heard++); } }",
    );
    tab.open(&site.at("/list"));
    site.wait_for("GET", "/changes", 1);
    for (text, words, asked) in [("", "Fill this in.", 1), ("Shelves", "Added.", 2)] {
        tab.fill("#field", text);
        tab.click("#go");
        site.wait_for("POST", "/act", asked);
        tell.send("changed").unwrap();
        tab.wait(&format!("heard === {asked}"));
        gates[asked - 1].open();
        tab.wait(&format!("{SAID} === '{words}'"));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(tab.js(SAID), words);
        assert_eq!(site.count("GET", "/list"), asked);
    }
    assert!(tab.same_document());
    tell.send("").unwrap();
}
