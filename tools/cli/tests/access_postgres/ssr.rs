//! Observe the editor through a verifying HTTPS client and its separate JSON API.
use super::*;

const API: &str = "/pages/demo";
const UI: &str = "/pages/demo/ui";
const LOGIN: &str = "__Host-aiv-login";
const SESSION: &str = "__Host-aiv-session";
const INITIAL: &str = "First page";
const TITLE: &str = r#"<script>titleMarker</script> "quoted" & O'Brien + SELECT 'blue' FROM pages"#;
const ENCODED: &str = "%3Cscript%3EtitleMarker%3C%2Fscript%3E+%22quoted%22+%26+O%27Brien+%2B+SELECT+%27blue%27+FROM+pages";

fn editor(f: &Fixture) -> PathBuf {
    let source = Path::new("../../examples/editor");
    let project = f.root.path().join("editor");
    fs::create_dir_all(project.join("src")).unwrap();
    for file in fs::read_dir(source.join("src")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), project.join("src").join(file.file_name())).unwrap();
    }
    let mut manifest: toml::Table =
        toml::from_str(&fs::read_to_string(source.join("aiv.toml")).unwrap()).unwrap();
    manifest["postgres"]["role"] = f.login.clone().into();
    fs::write(
        project.join("aiv.toml"),
        toml::to_string(&manifest).unwrap(),
    )
    .unwrap();
    let policy = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    output(&mut f.cli(&project, "deploy"), true);
    f.replace_directory(&json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):"alice", (digest(&f.member)):"reader"},
        "records":{"demo":{"owner":"alice","members":["reader"],"editors":[],"revision":0,"approvals":[]}}
    }));
    f.activate(&project, 0);
    project
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

impl Reply {
    fn headers(&self, name: &str) -> impl Iterator<Item = &str> {
        self.head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter_map(move |(key, value)| key.eq_ignore_ascii_case(name).then(|| value.trim()))
    }

    fn media(&self, kind: &str) {
        assert_eq!(self.status, 200);
        assert!(
            self.headers("Content-Type")
                .any(|s| s.split(';').next() == Some(kind))
        );
    }

    fn cookie(&self, name: &str) -> &str {
        let prefix = format!("{name}=");
        let mut matches = self
            .headers("Set-Cookie")
            .filter(|line| line.starts_with(&prefix));
        let line = matches.next().expect("missing host cookie");
        assert!(matches.next().is_none(), "duplicate host cookie");
        let fields: Vec<_> = line.split(';').skip(1).map(str::trim).collect();
        for attr in ["Secure", "HttpOnly", "SameSite=Strict", "Path=/"] {
            assert!(
                fields.iter().any(|s| s.eq_ignore_ascii_case(attr)),
                "missing {attr}"
            );
        }
        assert!(
            !fields
                .iter()
                .any(|s| s.to_ascii_lowercase().starts_with("domain="))
        );
        let pair = line.split(';').next().unwrap();
        assert!(pair.len() > prefix.len(), "empty host cookie");
        pair
    }

    fn anonymous(&self) {
        assert!(!self.body.contains(INITIAL) && !self.body.contains("titleMarker"));
        assert!(!self.body.contains("name=\"version\""));
        if self.status == 200 {
            self.media("text/html");
            assert!(self.body.contains("name=\"token\"") || self.body.contains("name=token"));
        } else {
            assert!(matches!(self.status, 400 | 403));
        }
    }

    fn json(&self) -> Value {
        self.media("application/json");
        serde_json::from_str(&self.body).unwrap()
    }
}

fn hidden<'a>(form: &'a str, name: &str) -> &'a str {
    let marker = format!("name=\"{name}\"");
    let mut inputs = form
        .split("<input")
        .skip(1)
        .map(|s| s.split_once('>').unwrap().0)
        .filter(|s| s.contains(&marker));
    let input = inputs.next().expect("missing form field");
    assert!(inputs.next().is_none(), "repeated form field");
    assert!(input.contains("type=\"hidden\"") || input.contains("type=hidden"));
    input
        .split_once("value=\"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

fn csrf(form: &str) -> &str {
    let value = hidden(form, "csrf");
    assert!(value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()));
    value
}

fn form(html: &str, index: usize) -> &str {
    html.split("<form")
        .nth(index)
        .expect("missing form")
        .split_once("</form>")
        .unwrap()
        .0
}

struct Browser<'a> {
    f: &'a Fixture,
    address: &'a str,
    authority: String,
}

impl Browser<'_> {
    fn send(&self, method: &str, path: &str, headers: &str, body: &str) -> Reply {
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\n{headers}",
            self.authority
        );
        if !body.is_empty() {
            let kind = if method == "PUT" {
                "application/json"
            } else {
                "application/x-www-form-urlencoded"
            };
            request.push_str(&format!(
                "Content-Type: {kind}\r\nContent-Length: {}\r\n",
                body.len()
            ));
        }
        request.push_str("\r\n");
        request.push_str(body);
        let (status, head, body) = https_exchange(self.f.root.path(), self.address, &request);
        for credential in [&self.f.owner, &self.f.member, &self.f.key] {
            assert!(
                !head.contains(credential) && !body.contains(credential),
                "credential disclosed"
            );
        }
        assert!(!head.contains(PRIVATE));
        if path != API || method != "GET" || status != 200 {
            assert!(!body.contains(PRIVATE), "private notes disclosed");
        }
        Reply { status, head, body }
    }

    fn get(&self, path: &str, cookie: &str) -> Reply {
        self.send("GET", path, &format!("Cookie: {cookie}\r\n"), "")
    }

    fn api(&self, token: &str, body: &str) -> Value {
        let method = if body.is_empty() { "GET" } else { "PUT" };
        self.send(
            method,
            API,
            &format!("Authorization: Bearer {token}\r\n"),
            body,
        )
        .json()
    }

    fn stored(&self, version: u64, title: &str) {
        let owner = self.api(&self.f.owner, "");
        assert!(
            owner
                == json!({"key":"demo","version":version,"value":{"title":title,"notes":PRIVATE}}),
            "owner state changed unexpectedly at version {version}"
        );
    }

    fn post(&self, path: &str, cookie: &str, body: &str) -> Reply {
        let headers = format!("Cookie: {cookie}\r\nOrigin: https://{}\r\n", self.authority);
        let reply = self.send("POST", path, &headers, body);
        assert_eq!(reply.status, 303, "POST {path}");
        reply
    }

    fn refusals(&self, session: &str) {
        let cookie = format!("Cookie: {session}\r\n");
        let valid = format!("{cookie}Origin: https://{}\r\n", self.authority);
        let foreign = format!("{cookie}Origin: https://other.invalid\r\n");
        let insecure = format!("{cookie}Origin: http://{}\r\n", self.authority);
        let mixed = format!("{valid}Authorization: Bearer {}\r\n", self.f.owner);
        for (case, headers, fields) in [
            ("missing origin", &cookie, "title=rejected"),
            ("foreign origin", &foreign, "title=rejected"),
            ("wrong scheme", &insecure, "title=rejected"),
            ("wrong csrf", &valid, "title=rejected"),
            ("mixed credentials", &mixed, "title=rejected"),
            ("extra field", &valid, "title=rejected&notes=changed"),
            ("duplicate field", &valid, "title=rejected&title=other"),
            ("empty title", &valid, "title="),
        ] {
            // Use a current token for each refusal, including after any rotation.
            let page = self.get(UI, session);
            page.media("text/html");
            let edit = form(&page.body, 1);
            assert!(hidden(edit, "version") == "1" && page.body.contains(INITIAL));
            let bad = secret();
            let token = if case == "wrong csrf" {
                &bad
            } else {
                csrf(edit)
            };
            let body = format!("csrf={token}&version=1&{fields}");
            let refused = self.send("POST", UI, headers, &body);
            assert!(
                matches!(refused.status, 400 | 403),
                "{case} returned {}",
                refused.status
            );
            self.stored(1, INITIAL);
        }
    }
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn editor_sessions_protect_forms_and_preserve_private_notes() {
    let f = Fixture::new();
    let project = editor(&f);
    let (config, _) = https_config(&f);
    let mut host = start_https(&f, &project, &config, false);
    let browser = Browser {
        f: &f,
        address: &host.address,
        authority: host.address.replace("127.0.0.1", "localhost"),
    };
    let create = json!({"id":"seed","version":0,"value":{"title":INITIAL,"notes":PRIVATE}});
    assert!(
        browser.api(&f.owner, &create.to_string())
            == json!({"commit":true,"id":"seed","key":"demo","version":1})
    );
    let css = browser.send("GET", "/pages/ui/style.css", "", "");
    css.media("text/css");
    assert!(css.body.contains('{') && css.body.contains('}'));

    let login = browser.send("GET", UI, "", "");
    login.media("text/html");
    login.anonymous();
    let challenge = csrf(form(&login.body, 1));
    let login_cookie = login.cookie(LOGIN);
    assert!(login_cookie.split_once('=').unwrap().1 != challenge);
    let credentials = format!("token={}&csrf={challenge}", f.owner);
    let signed_in = browser.post("/pages/demo/ui/login", login_cookie, &credentials);
    let session = signed_in.cookie(SESSION);
    browser
        .get(UI, &format!("{SESSION}={}", secret()))
        .anonymous();
    let api = browser.get(API, session);
    assert!(matches!(api.status, 400 | 403) && !api.body.contains(INITIAL));
    browser.refusals(session);

    // Two views of the original revision. The second submission must not
    // silently overwrite the edit accepted from the first one.
    let earlier = browser.get(UI, session);
    earlier.media("text/html");
    let stale = form(&earlier.body, 1);
    let page = browser.get(UI, session);
    page.media("text/html");
    let edit = form(&page.body, 1);
    let version = hidden(edit, "version");
    assert!(version == "1");
    let update = format!("csrf={}&version={version}&title={ENCODED}", csrf(edit));
    browser.post(UI, session, &update);
    let previous = format!(
        "csrf={}&version={}&title=outdated",
        csrf(stale),
        hidden(stale, "version")
    );
    let headers = format!(
        "Cookie: {session}\r\nOrigin: https://{}\r\n",
        browser.authority
    );
    assert_eq!(browser.send("POST", UI, &headers, &previous).status, 409);
    let saved = browser.get(UI, session);
    saved.media("text/html");
    assert!(hidden(form(&saved.body, 1), "version") == "2");
    assert!(
        saved
            .body
            .contains("&lt;script&gt;titleMarker&lt;/script&gt;")
    );
    assert!(saved.body.contains("&quot;quoted&quot;") && saved.body.contains("&amp;"));
    assert!(!saved.body.contains("<script>") && !saved.body.contains("\"quoted\""));
    browser.stored(2, TITLE);
    assert!(
        browser.api(&f.member, "") == json!({"key":"demo","version":2,"value":{"title":TITLE}})
    );

    let logout = csrf(form(&saved.body, 2));
    let signed_out = browser.post("/pages/demo/ui/logout", session, &format!("csrf={logout}"));
    assert!(signed_out.headers("Set-Cookie").any(|s| {
        s.starts_with("__Host-aiv-session=")
            && (s.starts_with("__Host-aiv-session=;")
                || s.split(';')
                    .any(|a| a.trim().eq_ignore_ascii_case("Max-Age=0")))
    }));
    let expired = browser.get(UI, session);
    expired.media("text/html");
    expired.anonymous();
    browser.stored(2, TITLE);
    let mut trace = host.child.stderr.take().unwrap();
    drop(host);
    let mut log = vec![];
    trace.read_to_end(&mut log).unwrap();
    f.assert_redacted(&log, challenge, logout);
    for pair in [login_cookie, session] {
        assert!(!String::from_utf8_lossy(&log).contains(pair.split_once('=').unwrap().1));
    }
    let audit = output(
        f.cli(&project, "audit")
            .args(["--deep", "--active", "--json"])
            .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
        true,
    );
    assert_eq!(audit["history_rows"], 2);
    assert_eq!(audit["active_directory_match"], true);
}
