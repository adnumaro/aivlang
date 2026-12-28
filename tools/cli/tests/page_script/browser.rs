//! A Chromium without a driver, a download or a debugging port, and a small HTTP server.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

/// Read when it is asked for, so that a change of the script needs no build. `AIV_PAGE_SCRIPT`
/// names another file, to try a change on a copy.
const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/http/page.mjs");
pub fn page_script() -> PathBuf {
    env::var_os("AIV_PAGE_SCRIPT").map_or_else(|| PAGE.into(), PathBuf::from)
}
const PATIENCE: Duration = Duration::from_secs(15);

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
    // A cached headless shell also works.
    let home = PathBuf::from(env::var_os("HOME").unwrap());
    for dir in ["Library/Caches/ms-playwright", ".cache/ms-playwright"] {
        for entry in fs::read_dir(home.join(dir)).into_iter().flatten().flatten() {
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
    panic!("Set AIV_CHROMIUM to the full path of a Chromium executable")
}

pub struct Browser {
    process: Child,
    input: Mutex<ChildStdin>,
    waiting: Arc<Mutex<BTreeMap<u64, SyncSender<Value>>>>,
    last: AtomicU64,
    /// Why the browser did not take a page from its memory on a step back.
    pub forgotten: Arc<Mutex<Vec<Value>>>,
    _profile: tempfile::TempDir,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Browser {
    pub fn start() -> Self {
        let profile = tempfile::tempdir().unwrap();
        // Chromium reads NUL-delimited JSON on descriptor 3 and writes on 4.
        let mut process = Command::new("sh")
            .current_dir(profile.path())
            .args([
                "-c",
                r#"exec "$@" 3<&0 4>&1 </dev/null >/dev/null"#,
                "browser",
            ])
            .arg(chromium())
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
                "--mute-audio",
                "--autoplay-policy=no-user-gesture-required",
                "--remote-debugging-pipe",
            ])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = Mutex::new(process.stdin.take().unwrap());
        let reader = BufReader::new(process.stdout.take().unwrap());
        let waiting: Arc<Mutex<BTreeMap<u64, SyncSender<Value>>>> = Arc::default();
        let answers = waiting.clone();
        let forgotten: Arc<Mutex<Vec<Value>>> = Arc::default();
        let reasons = forgotten.clone();
        thread::spawn(move || {
            for packet in reader.split(0).map_while(Result::ok) {
                let Ok(reply) = serde_json::from_slice::<Value>(&packet) else {
                    break;
                };
                if let Some(id) = reply["id"].as_u64()
                    && let Some(answer) = answers.lock().unwrap().remove(&id)
                {
                    let _ = answer.send(reply);
                } else if reply["method"] == "Page.backForwardCacheNotUsed" {
                    let mut reasons = reasons.lock().unwrap();
                    let list = reply["params"]["notRestoredExplanations"].as_array();
                    reasons.extend(list.unwrap().iter().map(|one| one["reason"].clone()));
                }
            }
        });
        Self {
            process,
            input,
            waiting,
            last: AtomicU64::new(0),
            forgotten,
            _profile: profile,
        }
    }

    fn call(&self, session: &str, method: &str, params: Value) -> Value {
        let reply = self.ask(session, method, params);
        assert!(
            reply.get("result").is_some(),
            "Browser refused {method}: {}",
            reply["error"]
        );
        reply["result"].clone()
    }

    fn ask(&self, session: &str, method: &str, params: Value) -> Value {
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        let mut message = json!({"id":id, "method":method, "params":params});
        if !session.is_empty() {
            message["sessionId"] = json!(session);
        }
        let (send, answer) = mpsc::sync_channel(1);
        self.waiting.lock().unwrap().insert(id, send);
        write!(self.input.lock().unwrap(), "{message}\0").unwrap();
        answer
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|_| panic!("No response to {method}"))
    }

    pub fn version(&self) -> String {
        self.call("", "Browser.getVersion", json!({}))["product"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// A tab that has run `before` in each new document.
    pub fn tab(&self, before: &str) -> Tab<'_> {
        let context = self.call("", "Target.createBrowserContext", json!({}));
        let target = self.call(
            "",
            "Target.createTarget",
            json!({"browserContextId":context["browserContextId"], "url":"about:blank"}),
        );
        let session = self.call(
            "",
            "Target.attachToTarget",
            json!({"targetId":target["targetId"], "flatten":true}),
        );
        let tab = Tab {
            browser: self,
            id: session["sessionId"].as_str().unwrap().to_owned(),
        };
        tab.call("Page.enable", json!({}));
        tab.call(
            "Emulation.setFocusEmulationEnabled",
            json!({"enabled":true}),
        );
        tab.call(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":800, "height":600, "deviceScaleFactor":1, "mobile":false}),
        );
        tab.call(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":before}),
        );
        tab
    }
}

pub struct Tab<'a> {
    browser: &'a Browser,
    id: String,
}

impl Tab<'_> {
    pub fn call(&self, method: &str, params: Value) -> Value {
        self.browser.call(&self.id, method, params)
    }

    pub fn js(&self, expression: &str) -> Value {
        let result = self.call(
            "Runtime.evaluate",
            json!({"expression":expression, "returnByValue":true, "awaitPromise":true}),
        );
        assert!(
            result.get("exceptionDetails").is_none(),
            "{expression}\n{}",
            result["exceptionDetails"]["exception"]["description"]
        );
        result["result"]["value"].clone()
    }

    pub fn wait(&self, condition: &str) {
        let start = Instant::now();
        loop {
            // A navigation can take the document away in the middle of the question.
            let question = json!({"expression":condition, "returnByValue":true});
            let reply = self.browser.ask(&self.id, "Runtime.evaluate", question);
            if reply["result"]["result"]["value"] == true {
                return;
            }
            assert!(
                start.elapsed() < PATIENCE,
                "Timed out waiting for {condition}\n{}\n{}",
                self.js("location.href"),
                self.js("document.documentElement.outerHTML")
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Opens an address and marks its document, so that a new document shows.
    pub fn open(&self, address: &str) {
        self.call("Page.navigate", json!({"url":address}));
        self.wait(&format!(
            "document.readyState === 'complete' && location.href === {}",
            json!(address)
        ));
        self.js("window.marked = true");
    }

    pub fn same_document(&self) -> bool {
        self.js("window.marked === true") == true
    }

    /// A press of the mouse in the middle of an element that is on screen.
    pub fn click(&self, selector: &str) {
        self.mouse(selector, &["mousePressed", "mouseReleased"]);
    }

    pub fn hover(&self, selector: &str) {
        self.mouse(selector, &["mouseMoved"]);
    }

    fn mouse(&self, selector: &str, kinds: &[&str]) {
        let at = self.js(&format!(
            "(() => {{ const box = document.querySelector({}).getBoundingClientRect(); \
             return [box.x + box.width / 2, box.y + box.height / 2, innerHeight]; }})()",
            json!(selector)
        ));
        let y = at[1].as_f64().unwrap();
        assert!(
            y > 0.0 && y < at[2].as_f64().unwrap(),
            "{selector} is off screen"
        );
        for kind in kinds {
            let mut event = json!({"type":kind, "x":at[0], "y":y});
            if *kind != "mouseMoved" {
                event["button"] = json!("left");
                event["clickCount"] = json!(1);
            }
            self.call("Input.dispatchMouseEvent", event);
        }
    }

    pub fn write(&self, text: &str) {
        self.call("Input.insertText", json!({"text":text}));
    }

    pub fn fill(&self, selector: &str, text: &str) {
        self.js(&format!(
            "document.querySelector({}).select()",
            json!(selector)
        ));
        self.write(text);
    }

    pub fn press(&self, key: &str) {
        let code = match key {
            "Enter" => 13,
            "Tab" => 9,
            "Escape" => 27,
            _ => panic!("Unknown key"),
        };
        for kind in ["keyDown", "keyUp"] {
            let mut event =
                json!({"type":kind, "key":key, "code":key, "windowsVirtualKeyCode":code});
            if kind == "keyDown" && key == "Enter" {
                event["text"] = json!("\r");
            }
            self.call("Input.dispatchKeyEvent", event);
        }
    }

    pub fn choose_file(&self, selector: &str, file: &Path) {
        let field = self.call(
            "Runtime.evaluate",
            json!({"expression":format!("document.querySelector({})", json!(selector))}),
        );
        self.call(
            "DOM.setFileInputFiles",
            json!({"files":[file], "objectId":field["result"]["objectId"]}),
        );
    }
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

impl Request {
    pub fn is(&self, method: &str, path: &str) -> bool {
        self.method == method && self.path == path
    }

    /// One field of a form that was not sent as multipart.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.body
            .split('&')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    /// Keeps the connection open and sends each line. An empty one ends it.
    pub events: Option<Arc<Mutex<Receiver<&'static str>>>>,
}

pub fn reply(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Reply {
    Reply {
        status,
        headers: vec![("Content-Type", kind.to_owned())],
        body: body.into(),
        events: None,
    }
}

pub fn html(body: impl Into<Vec<u8>>) -> Reply {
    reply(200, "text/html; charset=utf-8", body)
}

pub fn see(address: &str) -> Reply {
    let mut reply = reply(303, "text/plain", "");
    reply.headers.push(("Location", address.to_owned()));
    reply
}

/// The connection ends without an answer.
pub fn lost() -> Reply {
    reply(0, "", "")
}

/// Holds an answer back until the test lets it go.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    pub fn pass(&self) {
        let open = self.0.0.lock().unwrap();
        let _ = self.0.1.wait_timeout_while(open, PATIENCE, |open| !*open);
    }

    pub fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}

type Answer = dyn Fn(&Request) -> Reply + Send + Sync;

pub struct Site {
    pub origin: String,
    log: Arc<Mutex<Vec<Request>>>,
    stop: Arc<AtomicBool>,
}

pub const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    connect-src 'self'; img-src 'self'; media-src 'self'; frame-src 'self'; form-action 'self'; \
    base-uri 'none'; require-trusted-types-for 'script'; trusted-types aiv-page; \
    report-uri /violation";

impl Site {
    pub fn start(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let log: Arc<Mutex<Vec<Request>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let answer: Arc<Answer> = Arc::new(answer);
        let (seen, over) = (log.clone(), stop.clone());
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if over.load(Ordering::Relaxed) {
                    break;
                }
                let (answer, seen) = (answer.clone(), seen.clone());
                thread::spawn(move || {
                    let _ = serve(stream, &*answer, &seen);
                });
            }
        });
        Self { origin, log, stop }
    }

    pub fn at(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// What the browser asked for, without the files of the page.
    pub fn asked(&self) -> Vec<Request> {
        let log = self.log.lock().unwrap();
        log.iter()
            .filter(|request| {
                !["/page.mjs", "/none", "/style.css", "/favicon.ico"]
                    .contains(&request.path.as_str())
            })
            .cloned()
            .collect()
    }

    pub fn count(&self, method: &str, path: &str) -> usize {
        self.asked()
            .iter()
            .filter(|request| request.is(method, path))
            .count()
    }

    /// For the test that breaks the policy on purpose.
    pub fn forgive(&self) {
        self.log.lock().unwrap().clear();
    }

    pub fn wait_for(&self, method: &str, path: &str, count: usize) {
        let start = Instant::now();
        while self.count(method, path) < count {
            assert!(start.elapsed() < PATIENCE, "No {method} {path}");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.origin.trim_start_matches("http://"));
        // Every test runs under the strict policy, and none may break it.
        if !thread::panicking() {
            for request in self.asked() {
                assert_ne!(request.path, "/violation", "{}", request.body);
            }
        }
    }
}

fn serve(stream: TcpStream, answer: &Answer, log: &Mutex<Vec<Request>>) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    let mut input = BufReader::new(stream.try_clone()?);
    let mut output = stream;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut words = line.split_whitespace().map(str::to_owned);
        let (Some(method), Some(path)) = (words.next(), words.next()) else {
            return Ok(());
        };
        let mut headers = BTreeMap::new();
        loop {
            let mut line = String::new();
            input.read_line(&mut line)?;
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            headers.insert(name.to_lowercase(), value.to_owned());
        }
        let size = headers
            .get("content-length")
            .map_or(0, |size| size.parse().unwrap());
        let mut body = vec![0; size];
        input.read_exact(&mut body)?;
        let request = Request {
            method,
            path,
            headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        };
        log.lock().unwrap().push(request.clone());
        let reply = match request.path.as_str() {
            "/page.mjs" => reply(200, "text/javascript", fs::read(page_script()).unwrap()),
            "/style.css" => reply(
                200,
                "text/css",
                "body { margin: 0 } .tall { height: 3000px }",
            ),
            "/favicon.ico" | "/violation" => reply(204, "text/plain", ""),
            _ => answer(&request),
        };
        if reply.status == 0 {
            return Ok(());
        }
        write!(output, "HTTP/1.1 {} Reply\r\n", reply.status)?;
        for (name, value) in &reply.headers {
            write!(output, "{name}: {value}\r\n")?;
        }
        if !reply
            .headers
            .iter()
            .any(|(name, _)| *name == "Content-Security-Policy")
        {
            write!(output, "Content-Security-Policy: {POLICY}\r\n")?;
        }
        // As a host would: the files of a page once, and the page itself every time.
        let file = request.path.ends_with(".mjs") || request.path == "/style.css";
        let cache = if file {
            "max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        if !reply
            .headers
            .iter()
            .any(|(name, _)| *name == "Cache-Control")
        {
            write!(output, "Cache-Control: {cache}\r\n")?;
        }
        // Chromium sends a form again by itself when a connection that it used before ends
        // without an answer. A new connection for each request keeps that out of the counts.
        let keep = reply.headers.iter().any(|(name, _)| *name == "Connection");
        if !keep {
            write!(output, "Connection: close\r\n")?;
        }
        if let Some(events) = reply.events {
            write!(output, "\r\n")?;
            for event in events.lock().unwrap().iter() {
                if event.is_empty() {
                    return Ok(());
                }
                write!(output, "data: {event}\n\n")?;
            }
            return Ok(());
        }
        write!(output, "Content-Length: {}\r\n\r\n", reply.body.len())?;
        output.write_all(&reply.body)?;
        if !keep {
            return Ok(());
        }
    }
}
