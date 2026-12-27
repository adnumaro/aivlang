//! A page sends nothing to another site by itself, whatever its program writes into it. The host
//! of a real site answers here, and a second listener is the other site.
use crate::{
    browser::{Browser, Site, html},
    projects,
};
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

/// The word stands in the address of the page, in the value of a field and in the address of an
/// image. In a service it would be the private field of a record.
const VIEW: &str = r#"view page = case page
  Find(words) -> frame([html.form(Find(words: words), finding), picture(words)])
finding words = [html.input(words, "Words", []), html.submit("Find")]
picture words = case html.url("OTHER/boat.png?words=" <> words)
  Ok(address) -> html.img(address, Decoration, [])
  Error(Nil) -> html.p("No picture")
frame parts = Html(lang: "en", title: "Find", head: html.stylesheet("/site.css"), before: [], main: parts, after: [])
"#;

fn project(other: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::write(root, "src/sitemap.aivl", "Page = Find(words String)\n");
    projects::write(root, "src/site.aivl", VIEW.replace("OTHER", other));
    projects::write(root, "static/site.css", "h1 { color: red }\n");
    projects::modules(
        root,
        "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view']\nimports=['aiv/html','sitemap']\ncalls=[]\n",
    );
    let form = ["view=site.view", "Find.path=/", "Find.state=words \"\""];
    projects::fill(root, "pages/sitemap", &form);
    dir
}

/// A program that runs until the test ends, and the first line that it prints.
struct Running(Child, String);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(command: &mut Command) -> Running {
    let command = command.stdin(Stdio::null()).stdout(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let mut line = String::new();
    let output = child.stdout.take().unwrap();
    BufReader::new(output).read_line(&mut line).unwrap();
    Running(child, line.trim_end().trim_end_matches('/').to_owned())
}

fn serve(root: &Path) -> Running {
    let host = run(Command::new(projects::KIT)
        .arg("serve")
        .arg(root)
        .args(["--port", "0"]));
    assert!(host.1.starts_with("http://"), "{}", host.1);
    host
}

/// Another site with a certificate and one image, and its origin.
fn pictures(folder: &Path) -> Running {
    projects::certificate(folder);
    let drawing = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"7\" height=\"7\"/>";
    let answer = format!("HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\n\r\n{drawing}");
    fs::write(folder.join("boat.svg"), answer).unwrap();
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let place = format!("127.0.0.1:{port}");
    let child = Command::new("openssl")
        .args(["s_server", "-HTTP", "-cert", "cert.pem", "-key", "key.pem"])
        .args(["-accept", &place])
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let running = Running(child, format!("https://localhost:{port}"));
    let ready = || TcpStream::connect(&place).is_ok();
    assert!((0..200).any(|_| ready() || {
        thread::sleep(Duration::from_millis(50));
        false
    }));
    running
}

/// Notes each address that the policy of the page has stopped.
const STOPPED: &str = "window.stopped = [];
    addEventListener('securitypolicyviolation', event => window.stopped.push(event.blockedURI))";
/// Gives the browser time to ask for everything that the page names, also on a busy computer.
const SETTLED: &str = "new Promise(done => {
    const end = Date.now() + 3000;
    const look = () => window.stopped.length > 1 || Date.now() > end
        ? done(window.stopped) : setTimeout(look, 20);
    look();
})";

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_page_sends_nothing_to_another_site_by_itself() {
    let other = Site::start(|_| html("<!DOCTYPE html><title>Elsewhere</title>"));
    let dir = project(&other.origin);
    let host = serve(dir.path());
    let browser = Browser::start();
    let tab = browser.tab(STOPPED);
    tab.open(&format!("{}/?words=Berth", host.1));
    // The Kit refuses such a rule in a file, so the open page gets it in its own stylesheet.
    let rule = format!(
        "input[value^=\"B\"] {{ background: url(\"{}/begins-with-B.png\") }}",
        other.origin
    );
    tab.js(&format!(
        "document.styleSheets[0].insertRule({})",
        json!(rule)
    ));
    let stopped = tab.js(SETTLED);
    // A person who goes there is the first request that the other site gets.
    tab.open(&other.at("/end"));
    let asked: Vec<_> = other.asked().into_iter().map(|one| one.path).collect();
    assert_eq!(asked, ["/end"]);
    let tried = ["/boat.png?words=Berth", "/begins-with-B.png"].map(|path| other.at(path));
    assert_eq!(stopped, json!(tried));

    // The contract lists one site. Its image is there, and the other site still gets nothing.
    drop(host);
    let folder = tempfile::tempdir().unwrap();
    let listed = pictures(folder.path());
    let image = format!(
        "[html.img(\"{}/boat.svg\", Decoration, []), html.form(",
        listed.1
    );
    projects::edit(dir.path(), "src/site.aivl", "[html.form(", &image);
    let form = format!("img={}", listed.1);
    projects::fill(dir.path(), "pages/sitemap", &[&form]);
    let host = serve(dir.path());
    // The certificate is one that the test has made.
    tab.call(
        "Security.setIgnoreCertificateErrors",
        json!({"ignore":true}),
    );
    tab.open(&format!("{}/?words=Berth", host.1));
    assert_eq!(tab.js(SETTLED), json!(tried[..1]));
    assert_eq!(tab.js("document.images[0].naturalWidth"), 7);
    assert_eq!(other.asked().len(), 1);
}
