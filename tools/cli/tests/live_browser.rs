#![cfg(all(unix, feature = "server"))]
//! Live, opt-in browser acceptance. Run `just live-check` with Docker,
//! Chromium (or AIV_CHROMIUM=/absolute/path), OpenSSL 3, jq and OTP.
//! The DevTools pipe exposes no debugging port. Only the disposable
//! launcher's public key is trusted in the temporary browser profiles.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

fn chromium() -> PathBuf {
    if let Some(bin) = env::var_os("AIV_CHROMIUM") {
        let path = PathBuf::from(bin);
        assert!(path.is_absolute() && path.is_file(), "Check AIV_CHROMIUM");
        return path;
    }
    for path in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium-browser",
    ] {
        if Path::new(path).is_file() {
            return path.into();
        }
    }
    // A cached standalone headless shell also works. No downloads or drivers.
    let home = PathBuf::from(env::var_os("HOME").unwrap());
    for dir in ["Library/Caches/ms-playwright", ".cache/ms-playwright"] {
        let Ok(entries) = fs::read_dir(home.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("chromium_headless_shell-")
            {
                for platform in ["mac-arm64", "mac-x64", "linux64", "linux-arm64"] {
                    let path = entry.path().join(format!(
                        "chrome-headless-shell-{platform}/chrome-headless-shell"
                    ));
                    if path.is_file() {
                        return path;
                    }
                }
            }
        }
    }
    panic!("Set AIV_CHROMIUM to the full path of a Chromium executable")
}

// Terminate the launcher on assertion failure too. Its TERM trap stops
// the server, removes the database and deletes both credentials.
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.0.id().to_string())
                .status();
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(20) {
                if matches!(self.0.try_wait(), Ok(Some(_))) {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn launch(dir: &Path) -> (Process, String) {
    let path = dir.join("ready");
    // A competing implementation can supply its own trusted launcher.
    // The browser scenario, isolation and acceptance thresholds stay fixed.
    let mut launch = match env::var_os("AIV_LIVE_LAUNCHER") {
        Some(file) => {
            let path = PathBuf::from(file);
            assert!(
                path.is_absolute() && path.is_file(),
                "Check AIV_LIVE_LAUNCHER"
            );
            let mut command = Command::new(&path);
            command.current_dir(path.parent().unwrap());
            command
        }
        None => {
            let mut command = Command::new("sh");
            command
                .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
                .arg("packages/postgres/editor.sh");
            command
        }
    };
    let mut service = Process(
        launch
            .stdin(Stdio::null())
            .stdout(fs::File::create(&path).unwrap())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    loop {
        assert!(
            service.0.try_wait().unwrap().is_none(),
            "Editor exited before startup"
        );
        let text = fs::read_to_string(&path).unwrap();
        if text.contains("Press Ctrl-C") {
            return (service, text);
        }
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "Editor startup timed out"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn pin(cert: &str) -> String {
    let output = Command::new("sh")
        .args([
            "-c",
            r#"
        openssl x509 -in "$1" -pubkey -noout | openssl pkey -pubin -outform DER |
        openssl dgst -sha256 -binary | openssl base64 -A
    "#,
            "pin",
            cert,
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let pin = String::from_utf8(output.stdout).unwrap();
    assert_eq!(pin.len(), 44);
    pin
}

struct Browser {
    _process: Process,
    input: ChildStdin,
    replies: Receiver<Value>,
    conflicts: Receiver<(String, String)>,
}

impl Browser {
    fn start(bin: &Path, profile: &Path, pin: &str) -> Self {
        // Chromium reads NUL-delimited JSON on descriptor 3 and writes on 4.
        let mut process = Process(
            Command::new("sh")
                .current_dir(profile)
                .args([
                    "-c",
                    r#"exec "$@" 3<&0 4>&1 </dev/null >/dev/null"#,
                    "browser",
                ])
                .arg(bin)
                .args([
                    "--headless",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--disable-background-networking",
                    "--disable-extensions",
                    "--disable-sync",
                    "--no-proxy-server",
                    "--password-store=basic",
                    "--use-mock-keychain",
                    "--remote-debugging-pipe",
                ])
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg(format!("--ignore-certificate-errors-spki-list={pin}"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let input = process.0.stdin.take().unwrap();
        let reader = BufReader::new(process.0.stdout.take().unwrap());
        let (send, replies) = mpsc::sync_channel(2);
        let (seen, conflicts) = mpsc::sync_channel(2);
        thread::spawn(move || {
            for packet in reader.split(0).map_while(Result::ok) {
                let Ok(reply) = serde_json::from_slice::<Value>(&packet) else {
                    break;
                };
                // Retain just the browser context and URL for a conflict.
                // Never send cookies or request bodies to test diagnostics.
                if reply["method"] == "Network.responseReceived"
                    && reply["params"]["response"]["status"] == 409
                    && let (Some(id), Some(url)) = (
                        reply["sessionId"].as_str(),
                        reply["params"]["response"]["url"].as_str(),
                    )
                    && url.ends_with("/ui")
                {
                    let _ = seen.try_send((id.to_owned(), url.to_owned()));
                }
                if reply.get("id").is_some() && send.send(reply).is_err() {
                    break;
                }
            }
        });
        Self {
            _process: process,
            input,
            replies,
            conflicts,
        }
    }

    fn call(&self, session: &str, method: &str, params: Value) -> Value {
        // One request at a time. Never include a packet or token in an error.
        let mut message = json!({"id":1, "method":method, "params":params});
        if !session.is_empty() {
            message["sessionId"] = json!(session);
        }
        write!(&self.input, "{message}\0").unwrap();
        let packet = self
            .replies
            .recv_timeout(Duration::from_secs(15))
            .unwrap_or_else(|_| panic!("No response to {method}"));
        assert!(packet.get("result").is_some(), "Browser refused {method}");
        packet["result"].clone()
    }

    fn login(&self, url: &str, credentials: &str) -> Page<'_> {
        let context = self.call("", "Target.createBrowserContext", json!({}));
        let target = self.call(
            "",
            "Target.createTarget",
            json!({
                "browserContextId":context["browserContextId"], "url":"about:blank"
            }),
        );
        let session = self.call(
            "",
            "Target.attachToTarget",
            json!({
                "targetId":target["targetId"], "flatten":true
            }),
        );
        let page = Page {
            browser: self,
            id: session["sessionId"].as_str().unwrap().to_owned(),
        };
        page.call("Network.enable", json!({}));
        page.call(
            "Emulation.setFocusEmulationEnabled",
            json!({"enabled":true}),
        );
        page.call("Page.navigate", json!({"url":url}));
        page.wait(
            "login form",
            "!!document.querySelector('form.login input[name=token]')",
        );
        page.dom("document.querySelector('form.login input[name=token]').focus()");
        let token = fs::read_to_string(credentials).unwrap();
        page.call("Input.insertText", json!({"text":token}));
        page.dom("document.querySelector('form.login button').click()");
        page.wait("live editor after login", ONLINE);
        page
    }
}

const ONLINE: &str = "!!document.querySelector('#aiv-status[data-state=online]')";
const TITLE: &str = "document.querySelector('form.editor input[name=title]')";
const SAVE: &str = "document.querySelector('form.editor button.primary').click()";

struct Page<'a> {
    browser: &'a Browser,
    id: String,
}

impl Page<'_> {
    fn call(&self, method: &str, params: Value) -> Value {
        self.browser.call(&self.id, method, params)
    }

    // Only operate on visible controls and browser-provided DOM state.
    fn dom(&self, expression: &str) -> Value {
        let result = self.call(
            "Runtime.evaluate",
            json!({
                "expression": expression, "returnByValue":true, "userGesture":true
            }),
        );
        assert!(
            result.get("exceptionDetails").is_none(),
            "DOM operation failed"
        );
        result["result"]["value"].clone()
    }

    fn wait(&self, label: &str, condition: &str) {
        let start = Instant::now();
        while self.dom(condition) != true {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "Timed out waiting for {label}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn title(&self, text: &str) {
        self.dom(&format!("{TITLE}.select()"));
        self.call("Input.insertText", json!({"text":text}));
        assert_eq!(self.dom(&format!("{TITLE}.value")), text);
    }

    fn displayed(&self, title: &str) {
        self.wait(
            "saved title and an online editor",
            &format!("{ONLINE} && {TITLE}?.value === {}", json!(title)),
        );
    }

    fn same_document(&self, before: &Value) {
        assert_eq!(
            &self.dom("performance.timeOrigin"),
            before,
            "The live editor unexpectedly navigated away"
        );
    }

    fn check_review_layout(&self) {
        // Check the generated Kit layout separately from cross-language timings.
        if env::var_os("AIV_LIVE_LAUNCHER").is_some() {
            return;
        }
        for (width, columns) in [(320, 1), (640, 2), (1280, 3)] {
            self.call(
                "Emulation.setDeviceMetricsOverride",
                json!({"width":width, "height":800, "deviceScaleFactor":1, "mobile":false}),
            );
            let layout = self.dom(
                r#"(() => {
                    const root = document.documentElement;
                    const cells = [...document.querySelectorAll('.comparison > div')];
                    return [innerWidth, root.scrollWidth <= root.clientWidth,
                            cells.length, new Set(cells.map(cell => cell.offsetLeft)).size];
                })()"#,
            );
            assert_eq!(layout, json!([width, true, 3, columns]));
        }
        self.call("Emulation.clearDeviceMetricsOverride", json!({}));
    }

    fn offline(&self, offline: bool) {
        self.call(
            "Network.emulateNetworkConditions",
            json!({
                "offline":offline, "latency":0, "downloadThroughput":-1, "uploadThroughput":-1
            }),
        );
    }

    fn logout(&self) {
        self.dom("document.querySelector('footer form button').click()");
        self.wait(
            "signed out",
            "!!document.querySelector('form.login input[name=token]')",
        );
        assert_eq!(self.dom("sessionStorage.length"), 0);
    }
}

#[test]
#[ignore = "requires a release Kit, Chromium, loopback HTTPS and disposable PostgreSQL"]
fn two_browsers_recover_offline_work_and_resolve_a_conflict() {
    let bin = chromium();
    let temp = tempfile::tempdir().unwrap();
    let (_service, ready) = launch(temp.path());
    let value = |prefix| ready.lines().find_map(|s| s.strip_prefix(prefix)).unwrap();
    let url = value("Editor URL ");
    let port = url
        .strip_prefix("https://localhost:")
        .and_then(|path| path.strip_suffix("/pages/demo/ui"))
        .and_then(|port| port.parse::<u16>().ok());
    assert!(port.is_some_and(|port| port != 0));
    let browser = Browser::start(&bin, temp.path(), &pin(value("TLS certificate ")));
    let owner = browser.login(url, value("Owner token file "));
    let writer = browser.login(url, value("Editor token file "));

    let initial = writer.dom("performance.timeOrigin");
    let owned = owner.dom("performance.timeOrigin");
    owner.title("The night crossing");
    let saved = Instant::now();
    owner.dom(SAVE);
    writer.displayed("The night crossing");
    writer.same_document(&initial);
    let save_ms = saved.elapsed().as_millis();
    owner.displayed("The night crossing");
    owner.same_document(&owned);

    owner.dom("document.querySelector('textarea').focus()");
    let moved = Instant::now();
    owner.dom("document.querySelector('textarea').setSelectionRange(5, 5)");
    writer.wait(
        "shared cursor",
        "!!document.querySelector('[data-aiv-peer][aria-label$=\"position 5\"]')",
    );
    let cursor_ms = moved.elapsed().as_millis();

    writer.offline(true);
    writer.wait(
        "connection loss",
        "!!document.querySelector('#aiv-status[data-state=offline]')",
    );
    writer.title("A draft written offline");
    writer.wait("saved local draft", "sessionStorage.length > 0");
    assert_eq!(
        writer.dom("JSON.stringify(sessionStorage).includes('A draft written offline')"),
        false
    );
    owner.title("The morning crossing");
    owner.dom(SAVE);
    owner.displayed("The morning crossing");
    let resumed = Instant::now();
    writer.offline(false);
    let review = "!!document.querySelector('#aiv-status[data-state=review]')";
    writer.wait("new revision with a local draft", review);
    let reconnect_ms = resumed.elapsed().as_millis();
    assert_eq!(
        writer.dom(&format!("{TITLE}.value")),
        "A draft written offline"
    );
    writer.same_document(&initial);

    // Force a new document in the same authenticated tab. The saved version
    // must not replace the local input or its original conflict boundary.
    writer.call("Page.reload", json!({"ignoreCache":true}));
    writer.wait(
        "new document",
        &format!("performance.timeOrigin !== {initial}"),
    );
    writer.wait("restored draft", review);
    let restored = writer.dom("performance.timeOrigin");
    assert_eq!(
        writer.dom(&format!("{TITLE}.value")),
        "A draft written offline"
    );
    writer.dom(SAVE);
    writer.wait(
        "conflict comparison",
        "!!document.querySelector('.conflict')",
    );
    writer.check_review_layout();
    writer.same_document(&restored);
    let (context, resource) = browser
        .conflicts
        .recv_timeout(Duration::from_secs(3))
        .expect("Missing HTTP 409 for overlapping changes");
    assert!(context == writer.id && resource == url);
    for title in [
        "The night crossing",
        "A draft written offline",
        "The morning crossing",
    ] {
        assert_eq!(
            writer.dom(&format!(
                "document.querySelector('.conflict').textContent.includes({})",
                json!(title)
            )),
            true
        );
    }
    owner.displayed("The morning crossing");
    // A comparison is not approval. Reload before confirming and require
    // the original conflict again, even after editing the proposal.
    writer.wait("persisted conflict", "sessionStorage.length > 0");
    let previous = writer.dom("JSON.stringify(sessionStorage)");
    writer.title("An unconfirmed resolution");
    writer.wait(
        "persisted proposal",
        &format!("sessionStorage.length > 0 && JSON.stringify(sessionStorage) !== {previous}"),
    );
    writer.call("Page.reload", json!({"ignoreCache":true}));
    writer.wait(
        "reloaded comparison",
        &format!("performance.timeOrigin !== {restored}"),
    );
    writer.wait("review still required", review);
    let restored = writer.dom("performance.timeOrigin");
    assert_eq!(
        writer.dom(&format!("{TITLE}.value")),
        "An unconfirmed resolution"
    );
    writer.dom(SAVE);
    writer.wait(
        "repeated comparison",
        "!!document.querySelector('.conflict')",
    );
    assert_eq!(
        browser
            .conflicts
            .recv_timeout(Duration::from_secs(3))
            .unwrap(),
        (writer.id.clone(), url.to_owned())
    );
    writer.same_document(&restored);
    owner.displayed("The morning crossing");
    writer.title("The crossing at dawn");
    writer.dom(SAVE);
    writer.displayed("The crossing at dawn");
    owner.displayed("The crossing at dawn");
    writer.same_document(&restored);
    owner.same_document(&owned);
    writer.wait("removed draft after save", "sessionStorage.length === 0");

    // Autosave belongs to the tab and requires an explicit choice.
    let autosave = "document.querySelector('button#aiv-autosave')";
    let pressed = format!("{autosave}.getAttribute('aria-pressed')");
    assert_eq!(owner.dom(&pressed), "false");
    owner.dom(&format!("{autosave}.click()"));
    assert_eq!(owner.dom(&pressed), "true");
    assert_eq!(writer.dom(&pressed), "false");
    let automatic = Instant::now();
    owner.title("The return crossing");
    writer.displayed("The return crossing");
    let auto_ms = automatic.elapsed().as_millis();
    owner.displayed("The return crossing");
    owner.same_document(&owned);
    writer.same_document(&restored);

    // A reconnect must not silently submit the offline draft.
    owner.offline(true);
    owner.wait(
        "offline with autosave disabled",
        &format!(
            "!!document.querySelector('#aiv-status[data-state=offline]') && {pressed} === 'false'"
        ),
    );
    owner.title("An unsent return");
    owner.wait("local draft during disconnect", "sessionStorage.length > 0");
    owner.offline(false);
    owner.wait(
        "reconnected with an unsent draft",
        "!!document.querySelector('#aiv-status[data-state=pending], #aiv-status[data-state=restored]')",
    );
    thread::sleep(Duration::from_secs(2));
    assert_eq!(owner.dom(&pressed), "false");
    assert_eq!(owner.dom(&format!("{TITLE}.value")), "An unsent return");
    writer.displayed("The return crossing");
    owner.dom("document.querySelector('#aiv-discard').click()");
    owner.displayed("The return crossing");
    writer.displayed("The return crossing");
    owner.wait("removed draft after discard", "sessionStorage.length === 0");
    owner.same_document(&owned);
    writer.same_document(&restored);
    owner.logout();
    writer.logout();
    eprintln!(
        "{}",
        json!({
            "trial": "live-editor-v1", "passed": true, "save_ms":save_ms, "cursor_ms":cursor_ms,
            "reconnect_ms":reconnect_ms, "auto_ms":auto_ms, "conflict":409, "intentional_reloads":2, "conflict_checks":2,
            "target": if env::var_os("AIV_LIVE_LAUNCHER").is_some() { "external" } else { "aiv" }
        })
    );
}
