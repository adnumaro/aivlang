//! A Chromium that draws pages for one run. The one for a design runs the script of a
//! stranger: its own process and profile, no permission, no download, and one way out, which
//! is the server of the design's folder.
use super::server::keep;
use crate::{Diagnostic, dev};
use aiv_transition::show::Message;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader, Write},
    net::UdpSocket,
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

#[path = "../../chromium.rs"]
mod chromium;

/// Why the browser gave no answer. A page with an endless loop never does.
#[derive(Debug)]
pub enum Failure {
    Time,
    Gone,
    Refused(String),
}

impl Failure {
    pub fn why(&self) -> String {
        match self {
            Self::Time => "it gave no answer in time".into(),
            Self::Gone => "the browser ended".into(),
            Self::Refused(why) => why.clone(),
        }
    }
}

/// Nothing moves, and the caret does not blink. An animation shows its end.
const STILL: &str = "(() => { const s = new CSSStyleSheet(); s.replaceSync('*,*::before,*::after,::backdrop{animation-duration:0s!important;animation-delay:0s!important;animation-iteration-count:1!important;transition:none!important;caret-color:transparent!important;scroll-behavior:auto!important}'); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; })()";

/// The switch for WebRTC has had two names, and each Chromium knows one of them.
pub(super) const UDP: [&str; 2] = [
    "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
    "--webrtc-ip-handling-policy=disable_non_proxied_udp",
];
/// Asks a STUN server of the Kit for its address, and ends when Chromium has tried all it may.
const KNOCK: &str = "async (port) => {
  const c = new RTCPeerConnection({ iceServers: [{ urls: `stun:127.0.0.1:${port}` }] });
  c.createDataChannel('x');
  const over = new Promise((done) => { c.onicegatheringstatechange = () => c.iceGatheringState === 'complete' && done(); setTimeout(done, 1500); });
  await c.setLocalDescription(await c.createOffer());
  await over;
  c.close();
  return true;
}";

const PATIENCE: Duration = Duration::from_secs(10);

/// What a page asked for, and what became of its context, as Chromium says it.
#[derive(Default)]
struct Heard {
    /// The addresses that a page asked for.
    asked: BTreeSet<String>,
    /// The first frame of each tab.
    frames: BTreeMap<String, String>,
    /// How many documents each tab has asked for since it was opened. A redirect is none.
    left: BTreeMap<String, usize>,
    /// How many documents each tab has shown since it was opened.
    shown: BTreeMap<String, usize>,
    /// The last error that a script of each tab gave.
    said: BTreeMap<String, String>,
    /// How often each tab has loaded a document.
    loads: BTreeMap<String, usize>,
    /// What each tab has asked for since it was opened, in order and with every repetition.
    wants: BTreeMap<String, Vec<String>>,
}

pub struct Browser {
    pub(super) version: Value,
    process: Child,
    input: Arc<Mutex<ChildStdin>>,
    waiting: Arc<Mutex<BTreeMap<u64, SyncSender<Value>>>>,
    heard: Arc<Mutex<Heard>>,
    last: Arc<AtomicU64>,
    _profile: tempfile::TempDir,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn send(input: &Mutex<ChildStdin>, message: &Value) -> bool {
    let mut input = input.lock().expect("the pipe of the browser");
    write!(input, "{message}\0").is_ok()
}

impl Browser {
    /// Refuses a machine without one before anything else starts.
    pub fn installed() -> Result<PathBuf, Diagnostic> {
        chromium::chromium().map_err(|why| Diagnostic::project("Y023", why))
    }

    /// Replacing or updating this executable invalidates its measurements. A script can
    /// start a different browser on each call, so only native binaries have an identity.
    #[cfg(unix)]
    pub(super) fn identity() -> Option<Value> {
        use std::{fs::File, io::Read, os::unix::fs::MetadataExt};
        let path = Self::installed().ok()?;
        let resolved = path.canonicalize().ok()?;
        let mut file = File::open(&resolved).ok()?;
        let meta = file.metadata().ok()?;
        let mut magic = [0; 4];
        file.read_exact(&mut magic).ok()?;
        // ELF, Mach-O and universal Mach-O binaries.
        if meta.mode() & 0o111 == 0
            || !matches!(u32::from_be_bytes(magic), 0x7f454c46 | 0xcffaedfe | 0xcafebabe | 0xcafebabf)
        {
            return None;
        }
        Some(json!([path.to_str()?, resolved.to_str()?, meta.dev(), meta.ino(), meta.size(),
            meta.mtime(), meta.mtime_nsec(), meta.ctime(), meta.ctime_nsec()]))
    }

    #[cfg(not(unix))]
    pub(super) fn identity() -> Option<Value> {
        None
    }

    /// The browser for a design. `proxy` is the port of the server that everything goes to.
    pub fn design(proxy: u16) -> Result<Self, Diagnostic> {
        let browser = Self::start(Some(proxy), &UDP)?;
        match browser.closed() {
            Ok(true) => Ok(browser),
            Ok(false) => Err(Diagnostic::project(
                "Y023",
                "The Chromium on this machine lets a packet out past the Kit, so the script of the design does not run and nothing was compared. Update it, or name another one with AIV_CHROMIUM.",
            )),
            Err(failure) => Err(Diagnostic::project(
                "Y023",
                Message::from(format!(
                    "The Chromium on this machine could not be tried before the design: {}.",
                    failure.why()
                )),
            )),
        }
    }

    /// The browser for the pages of the application.
    pub fn page() -> Result<Self, Diagnostic> {
        Self::start(None, &[])
    }

    /// One packet over WebRTC to a socket of the Kit, from an empty page. It is the one thing that
    /// does not go through a proxy, and a switch that Chromium does not know says nothing.
    pub(super) fn closed(&self) -> Result<bool, Failure> {
        let socket =
            UdpSocket::bind("127.0.0.1:0").map_err(|why| Failure::Refused(why.to_string()))?;
        let port = socket
            .local_addr()
            .map_err(|why| Failure::Refused(why.to_string()))?
            .port();
        let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));
        let tab = self.tab()?;
        let sent = tab.ask(KNOCK, json!(port))?;
        if sent != true {
            return Err(Failure::Refused("WebRTC did not answer".into()));
        }
        Ok(socket.recv_from(&mut [0; 64]).is_err())
    }

    pub(super) fn start(proxy: Option<u16>, switches: &[&str]) -> Result<Self, Diagnostic> {
        let bin = Self::installed()?;
        let profile = tempfile::Builder::new().prefix("aiv-compare-").tempdir()?;
        let mut command = Command::new("/bin/sh");
        // Chromium reads its orders on descriptor 3 and answers on 4. A port would be open to
        // the page that it draws.
        command
            .current_dir(profile.path())
            // No key and no token of the project is in this process.
            .env_clear()
            .env("HOME", profile.path())
            .env("TMPDIR", profile.path())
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
                "--disable-component-update",
                "--disable-extensions",
                "--disable-sync",
                "--password-store=basic",
                "--use-mock-keychain",
                "--mute-audio",
                "--hide-scrollbars",
                "--force-color-profile=srgb",
                "--disable-lcd-text",
                "--block-new-web-contents",
                "--remote-debugging-pipe",
            ])
            .args(switches)
            .arg(format!("--user-data-dir={}", profile.path().display()));
        match proxy {
            // Without the second word, Chromium asks this machine without the proxy.
            Some(port) => command
                .arg(format!("--proxy-server=http://127.0.0.1:{port}"))
                .arg("--proxy-bypass-list=<-loopback>"),
            // No page of a program needs a name, so nothing leaves this machine.
            None => command
                .arg("--no-proxy-server")
                .arg("--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"),
        };
        let mut process = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = Arc::new(Mutex::new(process.stdin.take().expect("a pipe")));
        let reader = BufReader::new(process.stdout.take().expect("a pipe"));
        let waiting: Arc<Mutex<BTreeMap<u64, SyncSender<Value>>>> = Arc::default();
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let last = Arc::new(AtomicU64::new(0));
        let (answers, notes) = (waiting.clone(), heard.clone());
        let (orders, count) = (input.clone(), last.clone());
        thread::spawn(move || {
            for packet in reader.split(0).map_while(Result::ok) {
                let Ok(reply) = serde_json::from_slice::<Value>(&packet) else {
                    break;
                };
                if let Some(id) = reply["id"].as_u64() {
                    if let Some(answer) = answers.lock().expect("the questions").remove(&id) {
                        let _ = answer.send(reply);
                    }
                    continue;
                }
                let params = &reply["params"];
                let mut notes = notes.lock().expect("the notes");
                match reply["method"].as_str().unwrap_or_default() {
                    "Network.requestWillBeSent" => {
                        let url = params["request"]["url"].as_str().unwrap_or_default();
                        keep(&mut notes.asked, url);
                        // The frame of a tab itself has the name of its target.
                        let tab = reply["sessionId"].as_str().unwrap_or_default();
                        let wants = notes.wants.entry(tab.to_owned()).or_default();
                        if wants.len() < super::server::KEPT && !url.starts_with("data:") {
                            wants.push(url.chars().take(500).collect());
                        }
                        let own = notes
                            .frames
                            .get(tab)
                            .is_some_and(|own| params["frameId"] == **own);
                        if params["type"] == "Document"
                            && own
                            && params.get("redirectResponse").is_none()
                        {
                            *notes.left.entry(tab.to_owned()).or_default() += 1;
                        }
                    }
                    // Chromium sends no request for `about:blank` and its kin.
                    "Page.frameNavigated" if params["frame"].get("parentId").is_none() => {
                        let tab = reply["sessionId"].as_str().unwrap_or_default();
                        *notes.shown.entry(tab.to_owned()).or_default() += 1;
                    }
                    "Network.webSocketCreated" => {
                        let url = params["url"].as_str().unwrap_or_default();
                        keep(&mut notes.asked, url);
                    }
                    "Runtime.exceptionThrown" => {
                        let details = &params["exceptionDetails"];
                        let why = details["exception"]["description"].as_str();
                        let why = why.or(details["text"].as_str()).unwrap_or_default();
                        let tab = reply["sessionId"].as_str().unwrap_or_default();
                        notes.said.insert(
                            tab.to_owned(),
                            why.lines().next().unwrap_or_default().to_owned(),
                        );
                    }
                    "Page.loadEventFired" => {
                        let tab = reply["sessionId"].as_str().unwrap_or_default();
                        *notes.loads.entry(tab.to_owned()).or_default() += 1;
                    }
                    // A page waits until somebody closes it.
                    "Page.javascriptDialogOpening" => {
                        let id = count.fetch_add(1, Ordering::Relaxed) + 1;
                        let order = json!({"id":id, "sessionId":reply["sessionId"],
                            "method":"Page.handleJavaScriptDialog", "params":{"accept":false}});
                        send(&orders, &order);
                    }
                    _ => {}
                }
            }
            // Whoever still waits learns that nobody answers any more.
            answers.lock().expect("the questions").clear();
        });
        let mut browser = Self {
            version: Value::Null,
            process,
            input,
            waiting,
            heard,
            last,
            _profile: profile,
        };
        browser.version = browser
            .call("", "Browser.getVersion", json!({}))
            .map_err(|_| Diagnostic::project("Y023", "The Chromium on this machine does not start. It needs its own sandbox, which it does not have as root. Try it by itself, or name another one with AIV_CHROMIUM."))?;
        Ok(browser)
    }

    pub fn call(&self, tab: &str, method: &str, params: Value) -> Result<Value, Failure> {
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        let mut message = json!({"id":id, "method":method, "params":params});
        if !tab.is_empty() {
            message["sessionId"] = json!(tab);
        }
        let (answer, reply) = mpsc::sync_channel(1);
        self.waiting
            .lock()
            .expect("the questions")
            .insert(id, answer);
        if !send(&self.input, &message) {
            return Err(Failure::Gone);
        }
        let start = Instant::now();
        loop {
            match reply.recv_timeout(Duration::from_millis(100)) {
                Ok(mut reply) => {
                    return match reply["error"]["message"].as_str() {
                        Some(why) => Err(Failure::Refused(format!("{method}: {why}"))),
                        None => Ok(reply["result"].take()),
                    };
                }
                Err(RecvTimeoutError::Timeout) if start.elapsed() < PATIENCE && !dev::stopped() => {
                }
                Err(RecvTimeoutError::Timeout) => return Err(Failure::Time),
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Gone),
            }
        }
    }

    /// The addresses that its pages have asked for so far.
    pub fn asked(&self) -> BTreeSet<String> {
        self.heard.lock().expect("the notes").asked.clone()
    }

    /// Keep a record for the whole report, without charging the next artboard for these fonts.
    pub fn take_asked(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.heard.lock().expect("the notes").asked)
    }

    /// A tab with a memory of its own, which ends with it. It stores no file of a page, and no
    /// page in it gets a right.
    pub fn tab(&self) -> Result<Tab<'_>, Failure> {
        let context = self.call("", "Target.createBrowserContext", json!({}))?;
        let context = context["browserContextId"].clone();
        let none = json!({"permissions":[], "browserContextId":context});
        self.call("", "Browser.grantPermissions", none)?;
        let deny = json!({"behavior":"deny", "browserContextId":context});
        self.call("", "Browser.setDownloadBehavior", deny)?;
        let target = json!({"url":"about:blank", "browserContextId":context});
        let target = self.call("", "Target.createTarget", target)?;
        let attach = json!({"targetId":target["targetId"], "flatten":true});
        let session = self.call("", "Target.attachToTarget", attach)?;
        let frame = target["targetId"].as_str().unwrap_or_default();
        let id = session["sessionId"].as_str().unwrap_or_default();
        let mut heard = self.heard.lock().expect("the notes");
        heard.frames.insert(id.to_owned(), frame.to_owned());
        drop(heard);
        let tab = Tab {
            browser: self,
            id: session["sessionId"].as_str().unwrap_or_default().to_owned(),
            context,
            dark: AtomicBool::new(false),
        };
        for domain in ["Page.enable", "Network.enable", "Runtime.enable"] {
            tab.call(domain, json!({}))?;
        }
        let focus = json!({"enabled":true});
        tab.call("Emulation.setFocusEmulationEnabled", focus)?;
        tab.paper(false)?;
        Ok(tab)
    }
}

pub struct Tab<'a> {
    browser: &'a Browser,
    id: String,
    context: Value,
    dark: AtomicBool,
}

impl Drop for Tab<'_> {
    fn drop(&mut self) {
        // Nobody waits for the answer, which a page with an endless loop never gives.
        let end = json!({"id":0, "method":"Target.disposeBrowserContext", "params":{"browserContextId":self.context}});
        send(&self.browser.input, &end);
    }
}

impl Tab<'_> {
    pub fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.browser.call(&self.id, method, params)
    }

    pub fn size(&self, width: u32, height: u32, scale: u32) -> Result<(), Failure> {
        let size =
            json!({"width":width, "height":height, "deviceScaleFactor":scale, "mobile":false});
        self.call("Emulation.setDeviceMetricsOverride", size)?;
        Ok(())
    }

    /// Whether the page has gone to another document since it was opened.
    pub fn sent(&self) -> bool {
        let heard = self.browser.heard.lock().expect("the notes");
        let more =
            |all: &BTreeMap<String, usize>| all.get(&self.id).is_some_and(|count| *count > 1);
        more(&heard.left) || more(&heard.shown)
    }

    /// Everything that the page has asked for since it was opened, its own files included.
    pub fn wanted(&self) -> Vec<String> {
        let heard = self.browser.heard.lock().expect("the notes");
        heard.wants.get(&self.id).cloned().unwrap_or_default()
    }

    /// Whether the page is drawn for paper or for the screen.
    pub fn paper(&self, on: bool) -> Result<(), Failure> {
        let scheme = if self.dark.load(Ordering::Relaxed) { "dark" } else { "light" };
        let features = json!([{"name":"prefers-reduced-motion", "value":"reduce"}, {"name":"prefers-color-scheme", "value":scheme}]);
        self.call("Emulation.setEmulatedMedia", json!({"media":if on { "print" } else { "" }, "features":features}))?;
        Ok(())
    }

    /// Whether the page is drawn for somebody who asks for a dark theme. It stays so on paper.
    pub fn dark(&self, on: bool) -> Result<(), Failure> {
        self.dark.store(on, Ordering::Relaxed);
        self.paper(false)
    }

    pub fn still(&self) -> Result<(), Failure> {
        let script = json!({"source":STILL, "worldName":"aivk"});
        self.call("Page.addScriptToEvaluateOnNewDocument", script)?;
        Ok(())
    }

    /// The value of `fun(argument)`, computed beside the page in a world where no script of the
    /// page has changed anything.
    pub fn ask(&self, fun: &str, argument: Value) -> Result<Value, Failure> {
        let tree = self.call("Page.getFrameTree", json!({}))?;
        let world = json!({"frameId":tree["frameTree"]["frame"]["id"], "worldName":"aivk"});
        let world = self.call("Page.createIsolatedWorld", world)?;
        let question = json!({"functionDeclaration":fun, "arguments":[{"value":argument}],
            "executionContextId":world["executionContextId"], "returnByValue":true, "awaitPromise":true});
        let mut answer = self.call("Runtime.callFunctionOn", question)?;
        match answer.get("exceptionDetails") {
            None => Ok(answer["result"]["value"].take()),
            Some(why) => Err(Failure::Refused(
                why["exception"]["description"].to_string(),
            )),
        }
    }

    /// Opens an address and waits until its document has loaded.
    pub fn open(&self, address: &str) -> Result<(), Failure> {
        let loads = || {
            let heard = self.browser.heard.lock().expect("the notes");
            heard.loads.get(&self.id).copied().unwrap_or_default()
        };
        let before = loads();
        // The one that follows is the first, and a page that asks for another one has left.
        let mut heard = self.browser.heard.lock().expect("the notes");
        heard.left.remove(&self.id);
        heard.shown.remove(&self.id);
        heard.wants.remove(&self.id);
        drop(heard);
        let said = self.call("Page.navigate", json!({"url":address}))?;
        if let Some(why) = said["errorText"].as_str().filter(|why| !why.is_empty()) {
            return Err(Failure::Refused(why.to_owned()));
        }
        let start = Instant::now();
        while loads() == before {
            if start.elapsed() > PATIENCE || dev::stopped() {
                return Err(Failure::Time);
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// The last error of a script in this tab.
    pub fn said(&self) -> Option<String> {
        self.browser
            .heard
            .lock()
            .expect("the notes")
            .said
            .get(&self.id)
            .cloned()
    }

    /// The picture of the page from `top` down, as the text of a PNG in base64.
    pub fn strip(&self, top: f64, width: u32, height: u32) -> Result<String, Failure> {
        let clip = json!({"x":0, "y":top, "width":width, "height":height, "scale":1});
        let shot = json!({"format":"png", "optimizeForSpeed":true, "captureBeyondViewport":true, "clip":clip});
        let shot = self.call("Page.captureScreenshot", shot)?;
        Ok(shot["data"].as_str().unwrap_or_default().to_owned())
    }

    /// The picture of what the window shows. Unlike a strip it never changes the size of the window,
    /// which a page can see.
    pub fn window(&self, width: u32, height: u32, scale: f64) -> Result<String, Failure> {
        let clip = json!({"x":0, "y":0, "width":width, "height":height, "scale":scale});
        let shot = self.call("Page.captureScreenshot", json!({"format":"png", "optimizeForSpeed":true, "clip":clip}))?;
        Ok(shot["data"].as_str().unwrap_or_default().to_owned())
    }

    /// Moves the mouse. Nothing here presses it: a press of the browser gives a page more rights
    /// than `click()` does.
    pub fn mouse(&self, x: f64, y: f64) -> Result<(), Failure> {
        let event = json!({"type":"mouseMoved", "x":x, "y":y});
        self.call("Input.dispatchMouseEvent", event)?;
        Ok(())
    }
}
