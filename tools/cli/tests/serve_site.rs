#![cfg(all(unix, feature = "server"))]
//! The host of pages over loopback. It needs OTP and no database, and `just site-check` runs it.
#[allow(dead_code)]
#[path = "page_script/browser.rs"]
mod browser;
#[path = "serve_site/local.rs"]
mod local;
mod projects;
#[path = "fixtures/startup.rs"]
mod startup;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::TempDir;

const TYPES: &str = "Page = Home | Post(slug String) | Tasks(page Int) | Now | Same | Long | Slow | Broken(secret String)\n";
const VIEW: &str = r#"view!Abort,Clock page = case page
  Home -> Ok(frame("Home", html.p(html.a(Post("first"), "First"))))
  Post("none") -> Error(Nil)
  Post(slug) -> Ok(frame(slug, []))
  Tasks(at) -> Ok(frame(f"Tasks $at:d", []))
  Now -> now() |> frame([]) Ok
  Same -> same() |> frame([]) Ok
  Long -> Ok(frame("Long", map(rows(400, []), row)))
  Slow -> Ok(frame(text(fib(60)), []))
  Broken(secret) -> Ok(frame(stop(secret), []))
rows n all =
  n > 0 -> rows(n - 1, [n, ..all])
  _ -> all
row n = html.p(f"Row $n:d")
fib n =
  n < 2 -> n
  _ -> fib(n - 1) + fib(n - 2)
text n = f"$n:d"
stop secret = panic as f"no $secret"
now!Clock =
  time = clock.now()
  f"Second $time:d"
same!Clock = case clock.now() > 0
  True -> "The same"
  False -> "Another"
posts = [Post("first")]
lost = frame("Nothing here", [])
sorry = frame("Later", [])
frame title parts = Html(lang: "en", title, head: html.stylesheet("/site.css"), before: [], main: [html.h1(title), ..parts], after: [])
"#;

fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("static/images")).unwrap();
    fs::write(root.join("src/sitemap.aivl"), TYPES).unwrap();
    fs::write(root.join("src/site.aivl"), VIEW).unwrap();
    fs::write(root.join("static/site.css"), "body { color: red }\n".repeat(200)).unwrap();
    fs::write(root.join("static/images/it's a.svg"), "<svg/>").unwrap();
    projects::modules(
        root,
        "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view','posts','lost','sorry']\nimports=['aiv/clock','aiv/html','sitemap']\ncalls=[]\ngrants=['Abort','Clock']\n",
    );
    projects::fill(
        root,
        "pages/sitemap",
        &[
            "view=site.view", "write=site.posts", "missing=site.lost", "failed=site.sorry",
            "Home.path=/", "Post.path=/blog/{slug}/", "Tasks.path=/tasks/", "Tasks.state=page 1",
            "Now.path=/now/", "Same.path=/same/", "Long.path=/long/", "Slow.path=/slow/", "Broken.path=/broken/{secret}/",
        ],
    );
    dir
}

/// A site that runs, with the lines that its operator sees.
struct Site {
    process: Child,
    url: String,
    log: std::path::PathBuf,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Site {
    fn start(root: &Path, more: &[&str]) -> Site {
        let log = root.join("operator.log");
        let mut kit = Command::new(projects::KIT);
        kit.arg("serve").arg(root).args(["--port", "0"]).args(more);
        let errors = fs::File::create(&log).unwrap();
        let scheme = if more.contains(&"--https") { "https://" } else { "http://" };
        let (process, line) = startup::spawn(kit.stdin(Stdio::null()).stderr(errors))
            .wait_for(scheme, Duration::from_secs(90))
            .unwrap_or_else(|why| panic!("{why}: {}", fs::read_to_string(&log).unwrap()));
        let url = line.trim_end().trim_end_matches('/').to_owned();
        Site { process, url, log }
    }

    fn dev(root: &Path, kit: &mut Command) -> Site {
        let log = root.join("operator.log");
        kit.arg("dev").arg(root).stdin(Stdio::null()).stderr(fs::File::create(&log).unwrap());
        let (process, line) = startup::spawn(kit).wait("");
        let mut site = Site { process, url: String::new(), log };
        let told: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        let url = told["url"].as_str().unwrap_or_default();
        if url.is_empty() || told != serde_json::json!({"url": url}) {
            // The host runs in its own process group. Let dev stop it before failing.
            site.terminate_dev();
            panic!("Invalid development site announcement: {line:?}");
        }
        site.url = url.into();
        site
    }

    /// The dev process needs time to stop its host, even after it receives TERM.
    fn terminate_dev(&mut self) {
        let ended = Command::new("kill").arg("-TERM").arg(self.process.id().to_string()).status().unwrap();
        assert!(ended.success());
        let start = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                assert!(status.success(), "{}", self.said());
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "dev did not stop");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn stop_dev(mut self) {
        self.terminate_dev();
        assert!(TcpStream::connect(self.host()).is_err());
    }

    fn said(&self) -> String {
        fs::read_to_string(&self.log).unwrap()
    }

    fn host(&self) -> &str {
        self.url.split_once("//").unwrap().1
    }

    /// The head and the body of one answer, and a connection of its own for it.
    fn ask(&self, start: &str, headers: &str) -> (String, Vec<u8>) {
        let mut stream = self.open();
        write!(stream, "{start} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{headers}\r\n", self.host()).unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let end = all.windows(4).position(|four| four == b"\r\n\r\n").unwrap();
        let body = all.split_off(end + 4);
        (String::from_utf8(all).unwrap(), body)
    }

    fn get(&self, path: &str) -> (String, String) {
        let (head, body) = self.ask(&format!("GET {path}"), "");
        (head, String::from_utf8(body).unwrap())
    }

    fn open(&self) -> TcpStream {
        let stream = TcpStream::connect(self.host()).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        stream
    }
}

fn status(head: &str) -> &str {
    head.split(' ').nth(1).unwrap()
}

#[track_caller]
fn header<'a>(head: &'a str, name: &str) -> &'a str {
    let found = head.lines().find_map(|line| line.strip_prefix(&format!("{name}: ")));
    found.unwrap_or_else(|| panic!("no {name}\n{head}"))
}

#[test]
fn a_bad_dev_announcement_stops_the_service_before_failing() {
    let dir = tempfile::tempdir().unwrap();
    for line in ["{", "{}"] {
        let failed = std::panic::catch_unwind(|| {
            let mut kit = Command::new("sh");
            let script = r#"trap 'echo stopped >&2; exit 0' TERM
            echo "$1"
            for i in 1 2 3 4 5; do sleep 0.2; done"#;
            Site::dev(dir.path(), kit.args(["-c", script, "kit", line]))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_to_string(dir.path().join("operator.log")).unwrap(), "stopped\n");
    }
}

#[test]
fn a_page_answers_at_its_address() {
    let dir = project();
    let site = Site::start(dir.path(), &[]);
    let (head, body) = site.get("/");
    assert_eq!(status(&head), "200", "{head}");
    assert!(body.contains("<h1>Home</h1><p><a href=\"/blog/first/\">First</a></p>"), "{body}");
    // The address in the page is the one that the browser has, because the host has no name.
    assert!(body.contains("<link rel=\"canonical\" href=\"/\"></head>"), "{body}");
    assert_eq!(header(&head, "Content-Type"), "text/html; charset=utf-8");
    assert_eq!(header(&head, "Content-Length"), body.len().to_string());
    for (path, to) in [("/now", "/now/"), ("/tasks?page=2&utm=x", "/tasks/?page=2"), ("/%62log/first/", "/blog/first/")] {
        let (head, body) = site.get(path);
        assert_eq!((status(&head), header(&head, "Location"), body.as_str()), ("308", to, ""), "{path}");
        assert_eq!(header(&head, "Cache-Control"), "no-cache");
    }
    // Another query is no other page. What says nothing good has its value at the start.
    for (path, title) in [("/tasks/?page=3", "Tasks 3"), ("/tasks/?utm=x&page=3", "Tasks 3"), ("/tasks/?page=x", "Tasks 1"), ("/?utm=x", "Home")] {
        let (head, body) = site.get(path);
        assert!(status(&head) == "200" && body.contains(&format!("<h1>{title}</h1>")), "{path}\n{body}");
    }
    for path in ["/blog/none/", "/nowhere/", "/blog/", "/images/", "/%", "/..%2F..%2Fetc%2Fpasswd", "/aiv/"] {
        let (head, body) = site.get(path);
        assert_eq!(status(&head), "404", "{path}");
        assert!(body.contains("<h1>Nothing here</h1>") && !body.contains("canonical"), "{path}\n{body}");
        assert_eq!(header(&head, "Cache-Control"), "no-cache");
    }
    let (head, body) = site.ask("HEAD /", "");
    assert!(status(&head) == "200" && body.is_empty() && header(&head, "Content-Length") != "0", "{head}");
    let (head, _) = site.ask("DELETE /", "");
    assert_eq!((status(&head), header(&head, "Allow")), ("405", "GET, HEAD"));
}

/// Nobody writes a rule for a cache or a header. Both follow from what a page is.
#[test]
fn the_headers_follow_from_the_page() {
    let dir = project();
    let site = Site::start(dir.path(), &[]);
    let same = |path: &str, tag: &str| {
        let (head, body) = site.ask(&format!("GET {path}"), &format!("If-None-Match: \"other\", {tag}\r\n"));
        assert!(status(&head) != "304" || body.is_empty());
        status(&head).to_owned()
    };
    let mut kept = Vec::new();
    for (path, rule) in [("/", "public, max-age=0, s-maxage=60"), ("/blog/first/", "public, max-age=0, s-maxage=60"), ("/now/", "no-cache")] {
        let (head, _) = site.get(path);
        assert_eq!(header(&head, "Cache-Control"), rule, "{path}");
        assert_eq!(header(&head, "Vary"), "Accept-Encoding");
        kept.push(header(&head, "ETag").to_owned());
    }
    assert_eq!((same("/", &kept[0]), same("/blog/first/", &kept[1])), ("304".into(), "304".into()));
    // The validator of one page is none for another one, and a second later the time is another.
    assert_eq!(same("/", &kept[1]), "200");
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(same("/now/", &kept[2]), "200");
    // A script only where it has something to do, and then the policy allows it.
    let strict = "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'";
    let (head, body) = site.get("/");
    assert_eq!(header(&head, "Content-Security-Policy"), strict);
    assert!(!body.contains("<script"), "{body}");
    let (head, body) = site.get("/tasks/");
    assert_eq!(header(&head, "Content-Security-Policy"), format!("{strict}; script-src 'self'; connect-src 'self'; require-trusted-types-for 'script'; trusted-types aiv-page"));
    let (_, script) = body.split_once("<script type=\"module\" src=\"").unwrap();
    let (address, rest) = script.split_once("\"></script></head>").unwrap();
    assert!(!rest.contains("<script"), "{body}");
    let (head, body) = site.get(address);
    assert_eq!(body, include_str!("../../../packages/http/page.mjs"));
    assert_eq!(header(&head, "Cache-Control"), "public, max-age=31536000, immutable");
    assert_eq!(header(&head, "Content-Type"), "text/javascript; charset=utf-8");
    for name in ["X-Content-Type-Options", "Cross-Origin-Resource-Policy", "Date"] {
        header(&head, name);
    }
    assert_eq!(header(&site.get("/same/").0, "X-DNS-Prefetch-Control"), "off");
    // A changed stylesheet changes the page, although no source did.
    drop(site);
    fs::write(dir.path().join("static/site.css"), "body { color: blue }\n").unwrap();
    let site = Site::start(dir.path(), &[]);
    let (head, _) = site.ask("GET /", &format!("If-None-Match: {}\r\n", kept[0]));
    assert_eq!(status(&head), "200");
    // And so does the list of other sites with images. A browser that has the same text would keep
    // the policy from before with it.
    let before = site.get("/same/").0;
    let again = |site: &Site| site.ask("GET /same/", &format!("If-None-Match: {}\r\n", header(&before, "ETag"))).0;
    assert_eq!(status(&again(&site)), "304");
    drop(site);
    projects::fill(dir.path(), "pages/sitemap", &["img=https://pictures.example:8443, https://a.example"]);
    let site = Site::start(dir.path(), &[]);
    let head = again(&site);
    assert_eq!((status(&head), header(&head, "Content-Security-Policy")), ("200", &*strict.replace("img-src 'self'", "img-src 'self' https://a.example https://pictures.example:8443")));
}

/// The same browser visits the files of a build and the answers of the OTP host.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn local_forms_use_their_own_files_in_chromium() {
    let dir = local::project();
    let root = dir.path();
    let built = Command::new(projects::KIT).arg("build").arg(root).output().unwrap();
    assert!(built.status.success(), "{built:?}");
    let browser = browser::Browser::start();
    let files = local::files(root.join("build/site"));
    local::visit(&browser, &files.origin);

    let site = Site::start(root, &[]);
    let ordinary = "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self' https://unused.example; form-action 'self'; base-uri 'none'; frame-ancestors 'none'";
    let (head, _) = site.get("/ordinary/");
    assert_eq!(header(&head, "Content-Security-Policy"), ordinary);
    for (path, picture) in [("/", false), ("/picture/", true)] {
        let (head, _) = site.get(path);
        assert_eq!(status(&head), "200", "{head}");
        local::policy(header(&head, "Content-Security-Policy"), picture);
    }
    local::visit(&browser, &site.url);
}

fn add_look(root: &Path) {
    projects::edit(root, "src/site.aivl", "/site.css", "/look.css");
    projects::write(root, "src/looks.aivl", "Look = Card\n");
    projects::write(root, "src/brand.aivl", "dress look = case look\n  Card -> [Padding(0.75), Bold]\n");
    projects::fill(root, "modules/looks", &["exports=none"]);
    projects::fill(root, "modules/brand", &["exports=dress", "imports=looks,aiv/style"]);
    projects::fill(root, "looks/looks", &["dress=brand.dress"]);
    projects::fill(root, "modules/site", &["imports+=looks"]);
    projects::edit(root, "src/site.aivl", "html.h1(title)", "html.h1([html.look(Card), html.text(title)])");
}

fn check_generated_sheet(site: &Site) {
    use sha2::{Digest, Sha256};
    let (_, page) = site.get("/");
    assert!(page.contains(r#"<h1 class="aiv-look-card">"#), "{page}");
    assert!(!page.contains("aiv-part:"), "{page}");
    let css = concat!(
        ":where(button, input, select, textarea):where(.aiv-look-card) { font: inherit; }\n",
        ".aiv-look-card { padding: 0.75rem; font-weight: bold; }\n",
    );
    let digest: String = Sha256::digest(css.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let address = format!("/look.css?v={}", &digest[..12]);
    assert!(page.contains(&format!("href=\"{address}\"")), "{page}");
    let (head, body) = site.get(&address);
    assert_eq!(status(&head), "200");
    assert_eq!(header(&head, "Content-Type"), "text/css; charset=utf-8");
    assert_eq!(header(&head, "Cache-Control"), "public, max-age=31536000, immutable");
    assert_eq!(body, css);
    let (head, _) = site.get("/look.css?v=000000000000");
    assert_eq!(header(&head, "Cache-Control"), "no-cache");
}

#[test]
fn the_site_serves_the_generated_sheet_by_the_digest_of_its_bytes() {
    let dir = project();
    add_look(dir.path());
    check_generated_sheet(&Site::start(dir.path(), &[]));
}

/// While a new version starts, the old host can get the address of a new file.
#[test]
fn a_browser_keeps_a_file_only_by_its_digest() {
    let dir = project();
    let site = Site::start(dir.path(), &[]);
    let (_, page) = site.get("/");
    let (_, rest) = page.split_once("<link rel=\"stylesheet\" href=\"").unwrap();
    let address = rest.split('"').next().unwrap();
    let (head, body) = site.get(address);
    assert_eq!(body, fs::read_to_string(dir.path().join("static/site.css")).unwrap());
    assert_eq!(header(&head, "Cache-Control"), "public, max-age=31536000, immutable");
    let tag = header(&head, "ETag").to_owned();
    for other in ["/site.css", "/site.css?v=000000000000", "/site.css?v="] {
        let (head, _) = site.get(other);
        assert_eq!((status(&head), header(&head, "Cache-Control")), ("200", "no-cache"), "{other}");
    }
    let (head, body) = site.ask("GET /site.css", &format!("If-None-Match: {tag}\r\n"));
    assert!(status(&head) == "304" && body.is_empty());
    let (head, small) = site.ask("GET /site.css", "Accept-Encoding: br, gzip\r\n");
    assert_eq!(header(&head, "Content-Encoding"), "gzip");
    assert!(small.starts_with(&[31, 139]) && small.len() < 200, "{}", small.len());
    let (head, _) = site.ask("GET /site.css", "Accept-Encoding: gzip;q=0, br\r\n");
    assert!(!head.contains("Content-Encoding"), "{head}");
    // However a stylesheet writes the name. An image that can hold a script runs none.
    for path in ["/images/it's%20a.svg", "/images/it%27s%20a.svg"] {
        let (head, body) = site.get(path);
        assert_eq!((status(&head), body.as_str()), ("200", "<svg/>"), "{path}");
        assert_eq!(header(&head, "Content-Type"), "image/svg+xml");
        assert!(header(&head, "Content-Security-Policy").ends_with("; sandbox"));
    }
}

/// The person sees a page of the application, and the operator learns where to look. Neither
/// learns what somebody wrote.
#[test]
fn a_view_that_fails_says_where_and_not_what() {
    let dir = project();
    let site = Site::start(dir.path(), &[]);
    let started = Instant::now();
    let (head, body) = site.get("/broken/ada-secret/");
    assert_eq!(status(&head), "500");
    assert!(body.contains("<h1>Later</h1>") && !body.contains("ada"), "{body}");
    let (head, body) = site.get("/slow/");
    assert_eq!(status(&head), "503");
    assert!(body.contains("<h1>Later</h1>"), "{body}");
    assert!(started.elapsed() < Duration::from_secs(10));
    // The others go on.
    assert_eq!(status(&site.get("/").0), "200");
    let said = site.said();
    let lines: Vec<serde_json::Value> = said.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let row = lines.iter().position(|line| line["page"] == "Broken").unwrap();
    assert_eq!(lines[row], serde_json::json!({"event":"page_failed","page":"Broken","why":"error","at":lines[row]["at"]}));
    assert!(lines[row]["at"].as_str().unwrap().starts_with("site.stop"), "{said}");
    assert!(lines.contains(&serde_json::json!({"event":"page_failed","page":"Slow","why":"time"})), "{said}");
    assert!(!said.contains("ada"), "{said}");
    drop(site);
    // Without a page of the application there is the phrase of HTTP and nothing else.
    projects::fill(dir.path(), "pages/sitemap", &["failed=none", "missing=none"]);
    let site = Site::start(dir.path(), &[]);
    for (path, phrase) in [("/broken/x/", "500 Internal Server Error"), ("/nowhere/", "404 Not Found")] {
        let (head, body) = site.get(path);
        assert_eq!((body.as_str(), header(&head, "Content-Type")), (phrase, "text/plain; charset=utf-8"));
    }
}

/// A person follows a link on another website. Nothing else of another website gets an answer.
#[test]
fn another_website_can_only_lead_a_person_here() {
    let dir = project();
    let site = Site::start(dir.path(), &[]);
    for (headers, code) in [
        ("Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\n", "200"),
        ("Sec-Fetch-Site: same-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\n", "200"),
        ("Sec-Fetch-Site: same-origin\r\nSec-Fetch-Mode: cors\r\nSec-Fetch-Dest: empty\r\n", "200"),
        ("Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: iframe\r\n", "400"),
        ("Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: no-cors\r\nSec-Fetch-Dest: image\r\n", "400"),
        ("Sec-Fetch-Site: cross-site\r\n", "400"),
        ("Origin: https://other.example\r\n", "400"),
        ("Host: other.example\r\n", "400"),
    ] {
        assert_eq!(status(&site.ask("GET /", headers).0), code, "{headers}");
    }
}

/// A page, its stylesheet and its images take one connection. One that waits takes no place of
/// somebody else.
#[test]
fn a_connection_stays_open() {
    let dir = project();
    let site = Site::start(dir.path(), &[]);
    let mut stream = site.open();
    let request = |path: &str, more: &str| format!("GET {path} HTTP/1.1\r\nHost: {}\r\n{more}\r\n", site.host());
    // Three at once, and the last one ends it.
    let all = request("/", "") + &request("/long/", "Accept-Encoding: gzip\r\n") + &request("/nowhere/", "Connection: close\r\n") + &request("/", "");
    stream.write_all(all.as_bytes()).unwrap();
    let mut answers = Vec::new();
    stream.read_to_end(&mut answers).unwrap();
    let answers = String::from_utf8_lossy(&answers);
    let codes: Vec<_> = answers.split("HTTP/1.1 ").skip(1).map(|one| &one[..3]).collect();
    assert_eq!(codes, ["200", "200", "404"]);
    assert_eq!(answers.matches("Connection: close").count(), 1);
    // More than the host reads at once, and each of them has had an answer.
    let waiting: Vec<_> = (0..150).map(|_| {
        let mut stream = site.open();
        stream.write_all(request("/", "").as_bytes()).unwrap();
        let mut first = [0; 12];
        stream.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"HTTP/1.1 200");
        stream
    }).collect();
    let started = Instant::now();
    assert_eq!(status(&site.get("/").0), "200");
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(waiting);
}

/// With a certificate the host knows its name. It says so in each page.
#[test]
fn a_certificate_gives_the_site_a_name() {
    let dir = project();
    let keys = tempfile::tempdir().unwrap();
    let config = projects::certificate(keys.path());
    let file = |name: &str| config.with_file_name(name);
    let site = Site::start(dir.path(), &["--https", config.to_str().unwrap()]);
    let curl = |args: &[&str]| {
        let out = Command::new("curl")
            .args(["-q", "--silent", "--show-error", "--noproxy", "*", "--max-time", "10", "--cacert"])
            .arg(file("cert.pem")).args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let whole = curl(&["--include", &format!("{}/blog/first/", site.url)]);
    assert!(whole.contains(&format!("<link rel=\"canonical\" href=\"{}/blog/first/\"></head>", site.url)), "{whole}");
    assert!(whole.contains("img-src 'self'; "), "{whole}");
    assert!(whole.contains("Strict-Transport-Security: max-age=31536000\r\n"), "{whole}");
    let (one, two) = (format!("{}/", site.url), format!("{}/site.css", site.url));
    let new = curl(&["--output", "/dev/null", "--output", "/dev/null", "--write-out", "%{num_connects} ", &one, &two]);
    assert_eq!(new, "1 0 ");
    // A wrong file is no reason to serve without a certificate.
    let out = Command::new(projects::KIT).arg("serve").arg(dir.path()).args(["--https", "/nowhere/https.json"]).output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
}

/// A proxy on the same machine has the certificate. The file says the name that people use, and
/// the host answers as if it had the certificate itself: only for that name and its own forms.
#[test]
fn a_proxy_with_the_certificate_gives_the_site_a_name() {
    use std::os::unix::fs::PermissionsExt;
    let dir = project();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().canonicalize().unwrap().join("https.json");
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let start = |config: &str, port: u16| {
        fs::write(&file, config).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        let mut kit = Command::new(projects::KIT);
        kit.arg("serve").arg(dir.path()).args(["--port", &port.to_string(), "--https"]).arg(&file);
        let mut process = kit.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(process.stdout.take().unwrap()).read_line(&mut line).unwrap();
        (process, line)
    };
    // Without a port nobody could tell the proxy where to go, and a file with half of the
    // certificate is a mistake.
    for (config, port) in [(r#"{"host":"trips.example"}"#, 0), (r#"{"host":"trips.example","cert_file":"/a"}"#, port), (r#"{"host":"trips.example","bind":"0.0.0.0"}"#, port)] {
        let (mut process, line) = start(config, port);
        assert!(line.is_empty() && !process.wait().unwrap().success(), "{config}");
    }
    let (mut process, line) = start(r#"{"host":"trips.example"}"#, port);
    assert_eq!(line, "https://trips.example/\n");
    let ask = |start: &str, host: &str, more: &str| {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "{start} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{more}\r\n").unwrap();
        let mut all = String::new();
        stream.read_to_string(&mut all).unwrap();
        all
    };
    let page = ask("GET /blog/first/", "trips.example", "");
    for part in ["HTTP/1.1 200", "<link rel=\"canonical\" href=\"https://trips.example/blog/first/\">", "Strict-Transport-Security: max-age=31536000\r\n", "img-src 'self'; "] {
        assert!(page.contains(part), "{part} {page}");
    }
    for (host, more) in [("127.0.0.1", ""), ("other.example", ""), ("trips.example", "Origin: http://trips.example\r\n")] {
        assert!(ask("GET /", host, more).starts_with("HTTP/1.1 400"), "{host} {more}");
    }
    assert!(ask("GET /", "trips.example", "Origin: https://trips.example\r\n").starts_with("HTTP/1.1 200"));
    process.kill().unwrap();
    process.wait().unwrap();
}

/// The host of the pages never runs `main`, nor the client that `main` calls a service with.
#[test]
fn a_program_with_a_main_of_its_own_has_a_site_too() {
    let dir = projects::example("outbound");
    let root = dir.path();
    projects::copy(Path::new("../../examples/outbound/samples"), &root.join("samples"));
    fs::write(root.join("src/sitemap.aivl"), "Page = Home | Odd(n Int)\n").unwrap();
    let view = "view page = case page\n  Home -> frame(\"Home\")\n  Odd(n) -> frame(f\"$n:d\")\nframe title = Html(lang: \"en\", title, head: [], before: [], main: html.h1(title), after: [])\n";
    fs::write(root.join("src/site.aivl"), view).unwrap();
    projects::fill(root, "modules/sitemap", &["exports=none"]);
    projects::fill(root, "modules/site", &["exports=view", "imports=aiv/html,sitemap", "calls=none"]);
    projects::fill(root, "pages/sitemap", &["view=site.view", "Home.path=/", "Odd.path=/odd/{n}/"]);
    let site = Site::dev(root, &mut Command::new(projects::KIT));
    assert!(site.get("/odd/7/").1.contains("<h1>7</h1>"));
    site.stop_dev();
}

/// Whoever sends too much hears it, also while they are still sending. A browser shows an answer
/// then, and not a broken connection.
#[test]
fn too_long_an_address_or_a_header_has_an_answer() {
    let dir = project();
    let keys = tempfile::tempdir().unwrap();
    let config = projects::certificate(keys.path());
    let site = Site::start(dir.path(), &[]);
    let many = |count: usize| (0..count).map(|at| format!("X-{at}: 1\r\n")).collect::<String>();
    let code = |path: &str, headers: &str| {
        let (head, body) = site.ask(&format!("GET {path}"), headers);
        (status(&head).to_owned(), String::from_utf8(body).unwrap())
    };
    let ok = |own: (String, String), want: &str| assert_eq!(own.0, want, "{}", own.1);
    ok(code(&format!("/{}", "a".repeat(8191)), ""), "404");
    for length in [8192, 9000, 20_000, 100_000] {
        assert_eq!(code(&format!("/{}", "a".repeat(length)), ""), ("414".into(), "414 URI Too Long".into()));
        // A long target is no way around it in the query, or with a file.
        ok(code(&format!("/site.css?{}", "a".repeat(length)), ""), "414");
        ok(code("/", &format!("Cookie: {}\r\n", "a".repeat(length + 1))), "431");
    }
    ok(code("/", &format!("Cookie: {}\r\n", "a".repeat(8192))), "200");
    // Two headers are there already.
    ok(code("/", &many(30)), "200");
    assert_eq!(code("/", &many(31)), ("431".into(), "431 Request Header Fields Too Large".into()));
    ok(code("/", &many(500)), "431");
    // The body of a form that is on its way does not take the answer with it.
    let form = format!("{}\r\n{}", "Content-Length: 60000\r\n", "b".repeat(60_000));
    ok({ let (head, body) = site.ask(&format!("POST /{}", "a".repeat(9000)), &form); (status(&head).into(), String::from_utf8(body).unwrap()) }, "414");
    // The same over TLS. The next connections are as good as before.
    let safe = Site::start(dir.path(), &["--https", config.to_str().unwrap()]);
    let ask = |path: &str, header: &str| {
        let out = Command::new("curl")
            .args(["-q", "--silent", "--show-error", "--noproxy", "*", "--max-time", "10", "--http1.1", "--output", "/dev/null", "--write-out", "%{http_code}"])
            .arg("--cacert").arg(config.with_file_name("cert.pem")).args(["--header", header]).arg(format!("{}{path}", safe.url)).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(ask(&format!("/{}", "a".repeat(20_000)), "X: 1"), "414");
    assert_eq!(ask("/", &format!("X: {}", "a".repeat(20_000))), "431");
    assert_eq!(ask("/", "X: 1"), "200");
    ok(code("/", ""), "200");
}

/// A browser may fetch a page before somebody opens it if its view does nothing. The rules leave
/// out a page with an effect, also where its address looks like the one of another page.
#[test]
fn a_browser_may_fetch_only_pages_without_effects_ahead() {
    let dir = project();
    let root = dir.path();
    projects::fill(root, "pages/sitemap", &["Now.path=/blog/right-now/"]);
    let site = Site::start(root, &[]);
    let mut address = String::new();
    for path in ["/", "/blog/a/", "/blog/right-now/", "/nowhere/"] {
        let (head, _) = site.get(path);
        let own = head.lines().find_map(|line| line.strip_prefix("Speculation-Rules: ")).unwrap();
        address = own.trim_matches('"').to_owned();
        assert!(address.starts_with("/aiv/ahead.json?v="), "{own}");
    }
    let (head, rules) = site.get(&address);
    assert!(head.contains("Content-Type: application/speculationrules+json\r\n") && head.contains("immutable"), "{head}");
    let rules: serde_json::Value = serde_json::from_str(&rules).unwrap();
    let one = |path: &str| serde_json::json!({"href_matches": path});
    let post = serde_json::json!({"and": [one("/blog/:p1/"), {"not": one("/blog/right\\-now/")}]});
    let all = serde_json::json!([one("/"), post, one("/tasks/"), one("/long/"), one("/slow/"), one("/broken/:p1/")]);
    assert_eq!(rules, serde_json::json!({"prefetch": [{"where": {"or": all}, "eagerness": "moderate"}]}));
}

/// Without a service an act changes nothing, so its form leads to a page, or comes back with what
/// is wrong with it. The page is the same for everybody.
#[test]
fn a_form_leads_to_the_page_of_its_act() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join("src/asks.aivl"), "Act = Find(slug String, tasks Int, more Int)\n").unwrap();
    projects::edit(root, "src/site.aivl", "html.p(html.a(Post(\"first\"), \"First\"))", "html.form(Find(slug: _, tasks: _, more: _), finding)");
    let more = r#"finding slug tasks more = [ui.input(slug, "Name", []), ui.select(tasks, "Tasks", numbers, []), ui.radios(more, "More", [html.choice(1, "One"), html.choice(2, "Two")], []), html.submit("Go")]
numbers = [html.option(1, "One"), html.option(2, "Two")]
done act _ _ = case act
  Find(slug:, ..) -> html.go(Post(slug))
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Try again."
  SentBefore -> "Sent before."
  Unknown -> "No answer came."
"#;
    fs::write(root.join("src/site.aivl"), fs::read_to_string(root.join("src/site.aivl")).unwrap() + more).unwrap();
    projects::fill(root, "modules/asks", &["exports=none"]);
    projects::fill(root, "modules/site", &["exports+=done,say", "imports+=asks"]);
    projects::fill(root, "acts/asks", &["done=site.done", "say=site.say"]);
    let site = Site::start(root, &[]);
    let (head, page) = site.get("/");
    assert!(head.contains("ETag: ") && head.contains("Speculation-Rules: "), "{head}");
    assert!(page.contains("/aiv/page.mjs") && !page.contains("name=\"Once\""), "{page}");
    let send = |path: &str, kind: &str, body: &str| {
        let more = format!("Content-Type: {kind}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        let (head, body) = site.ask(&format!("POST {path}"), &more);
        (status(&head).to_owned(), head, String::from_utf8(body).unwrap())
    };
    let form = "application/x-www-form-urlencoded";
    let (code, head, _) = send("/", form, "Act=find%20find&slug=a%20b&tasks=1&more=2");
    assert_eq!((code.as_str(), header(&head, "Location"), header(&head, "Cache-Control")), ("303", "/blog/a%20b/", "no-store"));
    // A browser sends the empty choice of a select, and nothing for radios.
    let (code, head, page) = send("/", form, "Act=find%20find&slug=+&tasks=");
    assert!(["tasks", "more"].iter().all(|name| page.contains(&format!("<strong id=\"find-{name}-error\">Choose one.</strong>"))), "{page}");
    assert!(code == "422" && page.contains("<strong id=\"find-slug-error\">Fill this in.</strong>") && !head.contains("ETag"), "{head}{page}");
    for body in ["", "Act=other%20find&slug=a", "%ff"] {
        let (code, _, page) = send("/", form, body);
        assert!(code == "409" && page.contains("Try again."), "{code} {page}");
    }
    for (path, kind, wanted) in [("/", "text/plain", "400"), ("/long/", form, "405"), ("/nowhere/", form, "404"), ("/site.css", form, "404")] {
        assert_eq!(send(path, kind, "Act=find%20find&slug=a&tasks=1&more=1").0, wanted, "{path}");
    }
}

/// Whoever writes a site sees each change in the open page. A version that does not compile
/// changes nothing but what the terminal says.
#[test]
fn a_change_during_development_starts_the_next_version() {
    let dir = project();
    let root = dir.path();
    let site = Site::dev(root, &mut Command::new(projects::KIT));
    let until = |what: &str, times: usize| {
        for _ in 0..300 {
            if site.said().matches(what).count() == times {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("{what}: {}", site.said());
    };
    assert!(!site.get("/").0.contains("Speculation-Rules"));
    // Every page has the script and the address where it hears of a change, also one without either
    // in a deployed site, and the one for an address that leads nowhere.
    let watch = "<link rel=\"alternate\" type=\"text/event-stream\" href=\"/aiv/changes\"><script type=\"module\" src=\"/aiv/page.mjs?v=";
    for path in ["/", "/tasks/", "/nowhere/", "/broken/x/"] {
        let (head, page) = site.get(path);
        assert_eq!(page.matches(watch).count(), 1, "{page}");
        assert_eq!(page.matches("<script").count(), 1);
        assert!(head.contains("connect-src 'self'") && head.contains("img-src 'self'; "), "{head}");
    }
    let mut stream = site.open();
    write!(stream, "GET /aiv/changes HTTP/1.1\r\nHost: {}\r\n\r\n", site.host()).unwrap();
    // The view, a file of the site and a page that has a new address, each on the same port.
    projects::edit(root, "src/site.aivl", "Home -> Ok(frame(\"Home\"", "Home -> Ok(frame(\"Changed\"");
    until("Built again", 1);
    let mut heard = String::new();
    stream.read_to_string(&mut heard).unwrap();
    assert!(heard.contains("Content-Type: text/event-stream") && heard.ends_with("\r\n\r\nretry: 200\n\n"), "{heard}");
    let (_, page) = site.get("/");
    assert!(page.contains("<h1>Changed</h1>"), "{page}");
    let style = |page: &str| page.split_once("/site.css?v=").unwrap().1[..12].to_owned();
    fs::write(root.join("static/site.css"), "body { color: blue }").unwrap();
    until("Built again", 2);
    assert_ne!(style(&site.get("/").1), style(&page));
    projects::fill(root, "pages/sitemap", &["Now.path=/clock/"]);
    until("Built again", 3);
    assert_eq!(status(&site.get("/clock/").0), "200");
    // Nothing of a broken version reaches the browser, however often somebody saves one.
    for at in 1..4 {
        projects::edit(root, "src/site.aivl", "sorry = frame(", &format!("wrong{at} = missing\nsorry = frame("));
        until("The version from before this change keeps running.", at);
        assert!(site.get("/").1.contains("<h1>Changed</h1>"));
    }
    assert!(site.said().contains("src/site.aivl:"), "{}", site.said());
    let source = fs::read_to_string(root.join("src/site.aivl")).unwrap();
    let good: Vec<_> = source.lines().filter(|line| !line.starts_with("wrong")).collect();
    fs::write(root.join("src/site.aivl"), good.join("\n").replace("Changed", "Again") + "\n").unwrap();
    until("Built again", 4);
    assert!(site.get("/").1.contains("<h1>Again</h1>"));
    site.stop_dev();
    // A site that runs for others has none of this.
    let deployed = Site::start(root, &[]);
    assert_eq!(status(&deployed.get("/aiv/changes").0), "404");
    assert!(!deployed.get("/").1.contains("<script"));
}

/// A site has no database, so nothing starts one. Its bundle is one file.
#[test]
fn a_site_needs_no_docker_and_travels_as_one_file() {
    let dir = project();
    let root = dir.path();
    let erl = Command::new("sh").args(["-c", "dirname \"$(command -v escript)\""]).output().unwrap();
    let path = format!("{}:/usr/bin:/bin", String::from_utf8(erl.stdout).unwrap().trim());
    let mut kit = Command::new(projects::KIT);
    let site = Site::dev(root, kit.env("PATH", path).env("DOCKER_HOST", "unix:///nowhere"));
    let (head, _) = site.get("/");
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    site.stop_dev();
    // The archive has everything, wherever it is.
    add_look(root);
    let away = tempfile::tempdir().unwrap();
    let out = Command::new(projects::KIT).arg("bundle").arg(root).arg("--out").arg(away.path().join("site"))
        .env("AIV_PRIVATE_TERMS", "none").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::remove_dir_all(root.join("static")).unwrap();
    let mut app = Command::new(away.path().join("site/app.escript"));
    let (app, line) = startup::spawn(app.args(["--site", "--port", "0"]).current_dir("/")).wait("http://");
    let site = Site { process: app, url: line.trim_end().trim_end_matches('/').into(), log: root.join("none") };
    let (head, body) = site.get("/images/it's%20a.svg");
    assert_eq!((status(&head), body.as_str()), ("200", "<svg/>"));
    check_generated_sheet(&site);
}
