//! Exercise the real HTTPS stream while separate requests update the record,
//! move a cursor and revoke authority. Secrets travel over stdin only.
use super::*;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};

const SCRIPT: &str = "/pages/ui/live.mjs";
const LIVE: &str = "/pages/demo/ui/live";
const CURSOR: &str = "/pages/demo/ui/cursor";

fn attribute<'a>(html: &'a str, name: &str) -> &'a str {
    let (_, tail) = html
        .split_once(&format!(" {name}=\""))
        .unwrap_or_else(|| panic!("missing {name}"));
    tail.split_once('"').unwrap().0
}

pub(super) fn script_hash(html: &str) -> &str {
    assert_eq!(html.matches("<script").count(), 1);
    let tag = html
        .split_once("<script")
        .unwrap()
        .1
        .split_once('>')
        .unwrap();
    assert!(tag.1.starts_with("</script>"));
    assert_eq!(attribute(tag.0, "src"), SCRIPT);
    assert_eq!(attribute(tag.0, "type"), "module");
    let hash = attribute(tag.0, "integrity")
        .strip_prefix("sha256-")
        .unwrap();
    assert!(hash.len() == 44 && !hash.contains(char::is_whitespace));
    hash
}

fn token<'a>(page: &'a Reply, name: &str) -> &'a str {
    let value = attribute(&page.body, name);
    assert!(value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()));
    value
}

fn tls_client(browser: &Browser<'_>) -> Child {
    Command::new("openssl")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .current_dir(browser.f.root.path())
        .args([
            "s_client",
            "-quiet",
            "-connect",
            browser.address,
            "-tls1_3",
            "-verify_return_error",
            "-verify_hostname",
            "localhost",
            "-servername",
            "localhost",
            "-CAfile",
            "cert.pem",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

// The module can exceed a pipe buffer. Drain it before the client exits and
// verify the exact bytes delivered to an anonymous request against the SRI.
fn check_script(browser: &Browser<'_>, page: &Reply) {
    let mut child = tls_client(browser);
    let stdout = child.stdout.take().unwrap();
    let read = thread::spawn(move || {
        let mut bytes = String::new();
        stdout.take(300_000).read_to_string(&mut bytes).unwrap();
        bytes
    });
    write!(
        child.stdin.take().unwrap(),
        "GET {SCRIPT} HTTP/1.1\r\nHost: {}\r\n\r\n",
        browser.authority
    )
    .unwrap();
    assert!(finish(child).status.success());
    let data = read.join().unwrap();
    browser.f.assert_redacted(
        data.as_bytes(),
        token(page, "data-draft"),
        token(page, "data-live"),
    );
    let (head, body) = data.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200 "));
    assert!(head.contains("\r\nContent-Type: text/javascript"));
    assert!(head.contains("\r\nX-Content-Type-Options: nosniff"));
    let expected = openssl(
        browser.f.root.path(),
        "base64 -d -A",
        script_hash(&page.body),
    );
    assert!(expected.as_slice() == &Sha256::digest(body.as_bytes())[..]);
}

struct Events<'a> {
    child: Child,
    lines: Receiver<String>,
    f: &'a Fixture,
    cookie: &'a str,
    csrf: &'a str,
}

impl Drop for Events<'_> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl<'a> Events<'a> {
    fn open(browser: &Browser<'a>, cookie: &'a str, csrf: &'a str) -> Self {
        let mut child = tls_client(browser);
        let out = child.stdout.take().unwrap();
        let (send, lines) = mpsc::sync_channel(32);
        thread::spawn(move || {
            for line in BufReader::new(out).lines() {
                if send.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let mut stream = Self {
            child,
            lines,
            f: browser.f,
            cookie,
            csrf,
        };
        let host = &browser.authority;
        let body = format!("csrf={csrf}");
        write!(
            stream.child.stdin.take().unwrap(),
            "POST {LIVE} HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nOrigin: https://{host}\r\n\
             Sec-Fetch-Site: same-origin\r\nAccept: text/event-stream\r\n\
             Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        assert!(stream.line(deadline).unwrap().starts_with("HTTP/1.1 200 "));
        let mut headers = Vec::new();
        loop {
            let line = stream.line(deadline).unwrap();
            if line.is_empty() {
                break;
            }
            headers.push(line.to_ascii_lowercase());
        }
        assert!(
            headers
                .iter()
                .any(|h| h.starts_with("content-type: text/event-stream"))
        );
        assert!(
            headers
                .iter()
                .any(|h| h.starts_with("cache-control: no-store"))
        );
        stream
    }

    fn line(&self, deadline: Instant) -> Option<String> {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .expect("stream deadline");
        match self.lines.recv_timeout(remaining) {
            Ok(line) => {
                self.f.assert_redacted(
                    line.as_bytes(),
                    self.cookie.split_once('=').unwrap().1,
                    self.csrf,
                );
                Some(line)
            }
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("missing live response"),
        }
    }

    fn next(&self, deadline: Instant) -> Option<Value> {
        while let Some(line) = self.line(deadline) {
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            let json = line.strip_prefix("data:").expect("unexpected SSE field");
            let data = serde_json::from_str(json).unwrap();
            assert!(self.line(deadline).unwrap().is_empty());
            return Some(data);
        }
        None
    }

    fn until(&self, check: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let frame = self.next(deadline).expect("stream ended early");
            if check(&frame) {
                return frame;
            }
        }
    }

    fn closed(&self) {
        // One already queued heartbeat is possible. No new view may arrive.
        let deadline = Instant::now() + Duration::from_secs(8);
        while let Some(frame) = self.next(deadline) {
            if frame["denied"] == true {
                assert!(frame == json!({"denied": true}));
                assert!(self.next(deadline).is_none());
                return;
            }
            assert!(frame.get("html").is_none());
        }
    }
}

fn first_snapshot(stream: &Events<'_>, writable: bool) {
    let frame = stream.until(|_| true);
    assert_eq!(frame["version"], "1");
    assert_eq!(frame["writable"], writable);
    assert_eq!(frame["peers"], json!([]));
    let html = frame["html"].as_str().unwrap();
    assert!(html.contains("A🚤B"));
    assert_eq!(html.contains("Save changes"), writable);
    assert!(!html.contains("<script"));
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn live_editor_scopes_events_cursors_and_drafts_to_the_authorized_session() {
    let f = Fixture::new();
    let project = editor(&f, |_| {});
    let (config, _) = https_config(&f);
    let mut host = start_https(&f, &project, &config, true);
    let mut trace = host.child.stderr.take().unwrap();
    let logs = thread::spawn(move || {
        let mut bytes = vec![];
        trace.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let browser = Browser {
        f: &f,
        address: &host.address,
        authority: host.address.replace("127.0.0.1", "localhost"),
    };
    let create = json!({"id":"seed","version":0,"value":{"title":"A🚤B","notes":PRIVATE,"stage":"draft","body":"Opening"}});
    assert_eq!(browser.api(&f.owner, &create.to_string())["version"], 1);
    let owner = browser.login(&browser.login_page(), &f.owner);
    let editor = browser.login(&browser.login_page(), &f.editor);
    let reader = browser.login(&browser.login_page(), &f.member);
    let page = browser.get(UI, &owner);
    let author = browser.get(UI, &editor);
    let readonly = browser.get(UI, &reader);
    for view in [&page, &author, &readonly] {
        view.page_headers(true);
    }
    readonly.read_only();
    assert!(!readonly.body.contains("data-cursor=") && !readonly.body.contains("data-draft="));
    let open = token(&page, "data-live");
    let move_token = token(&author, "data-cursor");
    let key = token(&page, "data-draft");
    assert!(key != token(&author, "data-draft"));
    assert!(key == token(&browser.get(UI, &owner), "data-draft"));
    let other_owner = browser.login(&browser.login_page(), &f.owner);
    assert!(key != token(&browser.get(UI, &other_owner), "data-draft"));
    assert!(key != open && key != token(&page, "data-cursor"));
    assert!(open != token(&page, "data-cursor") && open != csrf(form(&page.body, 1)));

    check_script(&browser, &page);

    let request = format!("csrf={open}");
    let cursor = |field: &str, end: &str| {
        format!("csrf={move_token}&version=1&field={field}&start=1&end={end}")
    };
    let select = cursor("title", "4");
    for (route, session, body) in [(LIVE, &owner, &request), (CURSOR, &editor, &select)] {
        let origin = format!("Origin: https://{}\r\n", browser.authority);
        browser
            .send("POST", route, &origin, body)
            .refused("missing session");
        browser
            .send(
                "POST",
                route,
                &format!("Cookie: {session}\r\n{origin}Sec-Fetch-Site: cross-site\r\n"),
                body,
            )
            .refused("cross-site request");
        for origin in ["", "Origin: https://other.invalid\r\n"] {
            browser
                .send(
                    "POST",
                    route,
                    &format!("Cookie: {session}\r\n{origin}"),
                    body,
                )
                .refused("missing or foreign origin");
        }
        browser
            .submit(route, &reader, body)
            .refused("another session");
        browser
            .submit(route, session, &format!("{body}&csrf={open}"))
            .refused("duplicate token");
    }
    browser
        .submit(LIVE, &other_owner, &request)
        .refused("sibling owner session");
    browser
        .submit(LIVE, &editor, &format!("csrf={move_token}"))
        .refused("wrong token purpose");
    browser
        .submit(
            CURSOR,
            &editor,
            &select.replace(move_token, token(&author, "data-live")),
        )
        .refused("live token for presence");
    for invalid in [
        cursor("notes", "2"),
        cursor("title", "2"), // Between the surrogate halves of the boat.
        cursor("title", "5"),
        cursor("title", "0"),
        format!("{select}&user=owner"),
    ] {
        browser
            .submit(CURSOR, &editor, &invalid)
            .refused("invalid cursor");
    }

    let stream = Events::open(&browser, &owner, open);
    first_snapshot(&stream, true);
    let observer = Events::open(&browser, &reader, token(&readonly, "data-live"));
    first_snapshot(&observer, false);
    let own = format!(
        "csrf={}&version=1&field=title&start=0&end=0",
        token(&page, "data-cursor")
    );
    assert_eq!(browser.submit(CURSOR, &owner, &own).status, 200);
    observer.until(|frame| frame["peers"][0]["start"] == 0);
    assert_eq!(
        browser.submit(CURSOR, &editor, &select).json(),
        json!({"ok":true})
    );
    let cursor = stream.until(|frame| frame["peers"].as_array().is_some_and(|p| p.len() == 1));
    let peer = &cursor["peers"][0];
    assert_eq!(peer.as_object().unwrap().len(), 4);
    assert_eq!(peer["field"], "title");
    assert_eq!(peer["start"], 1);
    assert_eq!(peer["end"], 4);
    let name = peer["user"].as_str().unwrap();
    assert!(!name.is_empty() && name.len() < 64 && name.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(
        !cursor
            .to_string()
            .contains(editor.split_once('=').unwrap().1)
    );

    browser.post(
        UI,
        &owner,
        &format!(
            "csrf={}&version=1&title={ENCODED}&stage=draft&body=Opening",
            csrf(form(&page.body, 1))
        ),
    );
    let update = observer.until(|frame| frame["version"] == "2");
    assert_eq!(update["peers"], json!([]));
    let safe = update["html"].as_str().unwrap();
    assert!(safe.contains("&lt;script&gt;titleMarker&lt;/script&gt;"));
    assert!(!safe.contains("<script") && !safe.contains("Save changes"));
    assert_eq!(browser.submit(CURSOR, &editor, &select).status, 409);
    browser.stored(2, TITLE);
    stream.until(|frame| frame["version"] == "2");

    browser.post(
        SIGN_OUT,
        &reader,
        &format!("csrf={}", csrf(form(&readonly.body, 2))),
    );
    observer.closed();
    browser
        .submit(
            LIVE,
            &reader,
            &format!("csrf={}", token(&readonly, "data-live")),
        )
        .refused("signed out");

    let mut directory: Value =
        serde_json::from_slice(&fs::read(f.root.path().join("directory")).unwrap()).unwrap();
    directory["records"]["demo"]["owner"] = json!("reader");
    directory["records"]["demo"]["members"] = json!(["bob"]);
    directory["records"]["demo"]["editors"] = json!([]);
    f.replace_directory(&directory);
    // A replacement file alone cannot authorize a read. Retry this gap
    // without treating the writer's session as permanently revoked.
    assert_eq!(browser.submit(LIVE, &owner, &request).status, 503);
    assert_eq!(browser.get(UI, &owner).status, 503);
    f.activate(&project, 1);
    stream.closed();
    browser
        .submit(LIVE, &owner, &request)
        .refused("revoked owner");
    browser
        .submit(CURSOR, &editor, &select.replace("version=1", "version=2"))
        .refused("demoted writer");
    assert_eq!(browser.api(&f.member, "")["version"], 2);

    drop(observer);
    drop(stream);
    drop(host);
    let logs = logs.join().unwrap();
    f.assert_redacted(&logs, key, open);
    f.assert_redacted(&logs, move_token, token(&author, "data-draft"));
    let logs = String::from_utf8_lossy(&logs);
    for session in [owner, editor, reader, other_owner] {
        assert!(!logs.contains(session.split_once('=').unwrap().1));
    }
}
