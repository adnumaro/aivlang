//! Observe the editor through a verifying HTTPS client and its separate JSON API.
use super::*;

const API: &str = "/pages/demo";
const UI: &str = "/pages/demo/ui";
const SIGN_IN: &str = "/pages/demo/ui/login";
const SIGN_OUT: &str = "/pages/demo/ui/logout";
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

// Inspect the actual module identities and import table inside the archive.
// The same clean OTP environment will then run this exact file.
const CHECK_ARCHIVE: &str = r#"
    false = os:getenv("ERL_LIBS"),
    false = os:find_executable("elixir"),
    false = os:find_executable("mix"),
    non_existing = code:which('Elixir.Postgrex'),
    non_existing = code:which(elixir),
    {ok, Sections} = escript:extract("app.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    true = lists:keymember("aiv_entry.beam", 1, Files),
    Modules = [begin
        [Name] = filename:split(Name),
        ".beam" = filename:extension(Name),
        {ok, {Module, [{imports, Imports}, {atoms, Atoms}]}} =
            beam_lib:chunks(Bin, [imports, atoms]),
        Name = atom_to_list(Module) ++ ".beam",
        [] = [A || {_,A} <- Atoms,
              lists:prefix("Elixir.", atom_to_list(A)) orelse
              lists:member(A, [elixir, postgrex, db_connection])],
        false = lists:prefix("elixir_", atom_to_list(Module)),
        {Module, Imports}
    end || {Name, Bin} <- Files],
    true = length(Modules) =:= map_size(maps:from_list(Modules)),
    lists:foreach(fun({_, Imports}) ->
        lists:foreach(fun({M,_,_}) ->
            true = lists:keymember(M, 1, Modules) orelse code:which(M) =/= non_existing
        end, Imports)
    end, Modules),
    halt()."#;

fn native_bundle(f: &Fixture, project: &Path, config: &Path) -> Host {
    let root = f.root.path();
    let otp = aivlang::beam_command("erl", &[])
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .args([
            "-no_dot_erlang",
            "-noshell",
            "-eval",
            r#"io:put_chars(filename:join(code:root_dir(), "bin")), halt()."#,
        ])
        .output()
        .unwrap();
    assert!(otp.status.success(), "OTP installation unavailable");
    let bin = PathBuf::from(String::from_utf8(otp.stdout).unwrap());
    assert!(bin.is_absolute() && bin.join("escript").is_file());
    // Keep the system's package-manager directories out of PATH. The OTP
    // shell launcher uses dirname to locate its own installation.
    let tools = root.join("tools");
    fs::create_dir(&tools).unwrap();
    std::os::unix::fs::symlink("/usr/bin/dirname", tools.join("dirname")).unwrap();
    let path = std::env::join_paths([bin, tools]).unwrap();
    let isolated = |program: &str| {
        let mut cmd = Command::new(program);
        cmd.env_clear()
            .env("PATH", &path)
            .env("HOME", root)
            .env("TMPDIR", root)
            .env("ERL_FLAGS", "+S 1:1 +A 1 -no_dot_erlang")
            .env("ERL_CRASH_DUMP_SECONDS", "0");
        cmd
    };
    let out = root.join("bundle");
    let build = isolated(KIT)
        .arg("bundle")
        .arg(project)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "editor bundle failed with only OTP available"
    );
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    let dir = root.join("standalone");
    fs::create_dir(&dir).unwrap();
    fs::rename(out.join("app.escript"), dir.join("app.escript")).unwrap();
    let probe = isolated("erl")
        .current_dir(&dir)
        .args(["-noshell", "-eval", CHECK_ARCHIVE])
        .output()
        .unwrap();
    assert!(
        probe.status.success(),
        "expected a self-contained native BEAM archive"
    );
    let mut service = isolated("escript");
    service
        .current_dir(dir)
        .args(["app.escript", "--postgres", &f.ns, "--port", "0"])
        .env("AIV_DATABASE_URL", &f.db)
        .env("AIV_IDENTITY_FILE", root.join("directory"))
        .env("AIV_EDITORIAL_KEY", &f.key);
    serve_https(service, config)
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
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    }

    fn media(&self, kind: &str) {
        assert_eq!(self.status, 200);
        assert!(
            self.headers("Content-Type")
                .any(|s| s.split(';').next() == Some(kind))
        );
    }

    fn page_headers(&self) {
        assert!(self.headers("X-Content-Type-Options").eq(["nosniff"]));
        assert!(self.headers("Cache-Control").eq(["no-store"]));
        assert!(
            self.headers("Cross-Origin-Resource-Policy")
                .eq(["same-origin"])
        );
        let mut policies = self.headers("Content-Security-Policy");
        let policy = policies.next().expect("missing CSP");
        assert!(policies.next().is_none());
        for expected in [
            "default-src 'none'",
            "script-src 'none'",
            "form-action 'self'",
            "frame-ancestors 'none'",
            "base-uri 'none'",
        ] {
            let name = expected.split_once(' ').unwrap().0;
            assert!(
                policy
                    .split(';')
                    .map(str::trim)
                    .filter(|s| s.split_ascii_whitespace().next() == Some(name))
                    .eq([expected]),
                "expected one {name} directive with the approved sources"
            );
        }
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

    fn refused(&self, case: &str) {
        assert!(
            matches!(self.status, 400 | 403),
            "{case} returned {}",
            self.status
        );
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

    fn submit(&self, path: &str, cookie: &str, body: &str) -> Reply {
        let headers = format!("Cookie: {cookie}\r\nOrigin: https://{}\r\n", self.authority);
        self.send("POST", path, &headers, body)
    }

    fn post(&self, path: &str, cookie: &str, body: &str) -> Reply {
        let reply = self.submit(path, cookie, body);
        assert_eq!(reply.status, 303, "POST {path}");
        reply
    }

    fn login_page(&self) -> Reply {
        let page = self.send("GET", UI, "", "");
        page.media("text/html");
        page.page_headers();
        page.anonymous();
        let challenge = csrf(form(&page.body, 1));
        assert!(page.cookie(LOGIN).split_once('=').unwrap().1 != challenge);
        page
    }

    fn login(&self, page: &Reply, bearer: &str) -> String {
        let body = format!("token={bearer}&csrf={}", csrf(form(&page.body, 1)));
        let signed_in = self.post(SIGN_IN, page.cookie(LOGIN), &body);
        signed_in.cookie(SESSION).to_owned()
    }

    fn reject_login(&self) {
        let page = self.login_page();
        let other = self.login_page();
        let challenge = csrf(form(&other.body, 1));
        assert!(challenge != csrf(form(&page.body, 1)));
        let credentials = format!("token={}&csrf={challenge}", self.f.owner);
        let denied = self.submit(SIGN_IN, page.cookie(LOGIN), &credentials);
        denied.refused("login with another challenge");
        assert!(!denied.headers("Set-Cookie").any(|s| {
            s.strip_prefix("__Host-aiv-session=")
                .is_some_and(|v| !v.split(';').next().unwrap().is_empty())
        }));
        self.stored(1, INITIAL);
    }

    fn member_read_only(&self) {
        let member = self.login(&self.login_page(), &self.f.member);
        let page = self.get(UI, &member);
        page.media("text/html");
        assert!(page.body.contains(INITIAL));
        let edit = form(&page.body, 1);
        assert!(hidden(edit, "version") == "1");
        let body = format!("csrf={}&version=1&title=reader", csrf(edit));
        self.submit(UI, &member, &body).refused("member edit");
        self.stored(1, INITIAL);
    }

    fn reject_api_writes(&self) {
        let auth = format!("Authorization: Bearer {}\r\n", self.f.owner);
        for (case, headers, title) in [
            (
                "foreign bearer origin",
                format!("{auth}Origin: https://other.invalid\r\n"),
                "Different",
            ),
            ("line break in title", auth, "First\npage"),
        ] {
            let edit = json!({"id":"refused","version":1,"value":{"title":title,"notes":PRIVATE}});
            self.send("PUT", API, &headers, &edit.to_string())
                .refused(case);
            self.stored(1, INITIAL);
        }
    }

    fn revoke(&self, project: &Path, session: &str) {
        let page = self.get(UI, session);
        page.media("text/html");
        let edit = form(&page.body, 1);
        assert_eq!(hidden(edit, "version"), "2");
        let body = format!("csrf={}&version=2&title=revoked", csrf(edit));

        // Keep both credentials valid. Change the actual grant so the session
        // loses read and write authority while its form is still current.
        let bytes = fs::read(self.f.root.path().join("directory")).unwrap();
        let mut directory: Value = serde_json::from_slice(&bytes).unwrap();
        directory["records"]["demo"]["owner"] = json!("reader");
        directory["records"]["demo"]["members"] = json!([]);
        self.f.replace_directory(&directory);
        self.f.activate(project, 1);
        assert_eq!(self.submit(UI, session, &body).status, 403);
        let denied = self.get(UI, session);
        assert_eq!(denied.status, 403);
        denied.page_headers();
        denied.anonymous();
        assert_eq!(denied.body.matches("<form").count(), 1);
        assert!(!denied.body.contains("name=\"title\"") && !denied.body.contains("name=\"token\""));
        let exit = form(&denied.body, 1);
        assert!(exit.contains(&format!("action=\"{SIGN_OUT}\"")));
        self.post(SIGN_OUT, session, &format!("csrf={}", csrf(exit)));
        let expired = self.get(UI, session);
        expired.media("text/html");
        expired.anonymous();
        let stored = self.api(&self.f.member, "");
        assert!(
            stored == json!({"key":"demo","version":2,"value":{"title":TITLE,"notes":PRIVATE}}),
            "the new owner must still see exactly the last approved state"
        );
    }

    fn refusals(&self, session: &str) {
        let cookie = format!("Cookie: {session}\r\n");
        let valid = format!("{cookie}Origin: https://{}\r\n", self.authority);
        let foreign = format!("{cookie}Origin: https://other.invalid\r\n");
        let insecure = format!("{cookie}Origin: http://{}\r\n", self.authority);
        let mixed = format!("{valid}Authorization: Bearer {}\r\n", self.f.owner);
        let conflicting = format!("{valid}Authorization: Bearer {}\r\n", self.f.member);
        let cross_site = format!("{valid}Sec-Fetch-Site: cross-site\r\n");
        for (case, headers, fields) in [
            ("missing origin", &cookie, "title=rejected"),
            ("foreign origin", &foreign, "title=rejected"),
            ("wrong scheme", &insecure, "title=rejected"),
            (
                "cross-site with matching origin",
                &cross_site,
                "title=rejected",
            ),
            ("wrong csrf", &valid, "title=rejected"),
            ("mixed credentials", &mixed, "title=rejected"),
            (
                "different bearer and session actors",
                &conflicting,
                "title=rejected",
            ),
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
            self.send("POST", UI, headers, &body).refused(case);
            self.stored(1, INITIAL);
        }
    }
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn editor_sessions_protect_forms_and_preserve_private_notes() {
    exercise_editor(false);
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn standalone_editor_runs_with_only_otp_and_the_native_driver() {
    exercise_editor(true);
}

fn exercise_editor(bundled: bool) {
    let f = Fixture::new();
    let project = editor(&f);
    let (config, _) = https_config(&f);
    let mut host = if bundled {
        native_bundle(&f, &project, &config)
    } else {
        start_https(&f, &project, &config, false)
    };
    let mut trace = host.child.stderr.take().unwrap();
    let log = thread::spawn(move || {
        let mut bytes = vec![];
        trace.read_to_end(&mut bytes).unwrap();
        bytes
    });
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

    browser.reject_api_writes();
    browser.reject_login();
    browser.member_read_only();
    let login = browser.login_page();
    let challenge = csrf(form(&login.body, 1));
    let login_cookie = login.cookie(LOGIN);
    let session: &str = &browser.login(&login, &f.owner);
    browser
        .get(UI, &format!("{SESSION}={}", secret()))
        .anonymous();
    let api = browser.get(API, session);
    assert!(matches!(api.status, 400 | 403) && !api.body.contains(INITIAL));
    browser.refusals(session);

    // Two independently authenticated sessions for the same person. A
    // valid edit token from one must not authorize the other.
    let second = browser.login(&browser.login_page(), &f.owner);
    assert!(second != session);
    let earlier = browser.get(UI, &second);
    earlier.media("text/html");
    let stale = form(&earlier.body, 1);
    let previous = format!(
        "csrf={}&version={}&title=outdated",
        csrf(stale),
        hidden(stale, "version")
    );
    browser
        .submit(UI, session, &previous)
        .refused("another session's edit token");
    browser.stored(1, INITIAL);
    let page = browser.get(UI, session);
    page.media("text/html");
    let edit = form(&page.body, 1);
    let version = hidden(edit, "version");
    assert!(version == "1");
    let update = format!("csrf={}&version={version}&title={ENCODED}", csrf(edit));
    browser.post(UI, session, &update);
    // That same token with its own cookie must reach the version check.
    assert_eq!(browser.submit(UI, &second, &previous).status, 409);
    browser.stored(2, TITLE);
    let saved = browser.get(UI, session);
    saved.media("text/html");
    saved.page_headers();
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

    let wrong = csrf(form(&earlier.body, 2));
    browser
        .submit(SIGN_OUT, session, &format!("csrf={wrong}"))
        .refused("another session's logout token");
    let still_active = browser.get(UI, session);
    still_active.media("text/html");
    assert!(hidden(form(&still_active.body, 1), "version") == "2");
    let logout = csrf(form(&still_active.body, 2));
    let signed_out = browser.post(SIGN_OUT, session, &format!("csrf={logout}"));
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
    browser.revoke(&project, &second);
    drop(host);
    let log = log.join().unwrap();
    f.assert_redacted(&log, challenge, logout);
    for pair in [login_cookie, session, &second] {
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
