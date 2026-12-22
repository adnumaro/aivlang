//! Page through a rendered list as a browser without scripts would, using
//! only the links and forms in each reply. Compare every page as raw bytes.
use super::*;
use std::collections::BTreeMap;

const LIST: &str = "/entries";
const ENTER: &str = "/entries/ui/login";
const LEAVE: &str = "/entries/ui/logout";

fn record(key: &str) -> String {
    format!("{LIST}/{key}/ui")
}

/// Keys entry-01 to entry-21, all owned by alice. The member reads the first 20.
fn visible() -> Vec<String> {
    (1..=21).map(|i| format!("entry-{i:02}")).collect()
}

struct Catalog {
    f: Fixture,
    project: PathBuf,
    config: PathBuf,
    policy: Value,
}

impl Catalog {
    fn new(extra: &[(&str, &str)]) -> Self {
        let f = Fixture::new();
        let source = Path::new("../../examples/catalog");
        let project = f.root.path().join("catalog");
        fs::create_dir_all(project.join("src")).unwrap();
        for file in ["domain", "entry", "screen"] {
            let file = format!("src/{file}.aivl");
            fs::copy(source.join(&file), project.join(&file)).unwrap();
        }
        let manifest = fs::read_to_string(source.join("aiv.toml")).unwrap();
        let manifest = manifest
            .replace("aiv_catalog", &f.login)
            .replace("AIV_CATALOG_KEY", "AIV_EDITORIAL_KEY");
        fs::write(project.join("aiv.toml"), manifest).unwrap();
        let report = output(
            Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
            true,
        );
        output(&mut f.cli(&project, "deploy"), true);
        let (config, _) = https_config(&f);
        let policy = report["access"]["policy"].clone();
        let catalog = Self {
            f,
            project,
            config,
            policy,
        };
        catalog.grant(0, extra, |_| {});
        catalog
    }

    /// Replace the whole directory. `extra` lists (key, owner) pairs.
    fn grant(&self, epoch: u64, extra: &[(&str, &str)], change: impl FnOnce(&mut Value)) {
        let f = &self.f;
        let mut records = serde_json::Map::new();
        let grant = |owner: &str, members: &[&str]| json!({"owner":owner,"members":members,"editors":[],"revision":0,"approvals":[]});
        for key in visible() {
            let members: &[&str] = if key == "entry-21" { &[] } else { &["reader"] };
            records.insert(key, grant("alice", members));
        }
        for (key, owner) in extra {
            records.insert((*key).to_owned(), grant(owner, &[]));
        }
        let mut directory = json!({
            "namespace":f.ns, "policy":self.policy,
            "tokens":{(digest(&f.owner)):"alice",(digest(&f.member)):"reader",(digest(&f.editor)):"bob"},
            "records":records
        });
        change(&mut directory);
        f.replace_directory(&directory);
        f.activate(&self.project, epoch);
    }

    fn start(&self) -> Host {
        start_https(&self.f, &self.project, &self.config, false)
    }

    fn browser<'a>(&'a self, host: &'a Host) -> Browser<'a> {
        Browser {
            f: &self.f,
            address: &host.address,
            authority: host.address.replace("127.0.0.1", "localhost"),
        }
    }

    /// Count committed revisions without going through the service.
    fn revisions(&self) -> i64 {
        let sql = format!("SELECT count(*) FROM aiv_tx_{}.ledger", self.f.ns);
        let mut db = Client::connect(&self.f.admin_url, NoTls).unwrap();
        db.query_one(&sql, &[]).unwrap().get(0)
    }
}

impl Browser<'_> {
    fn save(&self, bearer: &str, key: &str, version: u64, title: &str) {
        let id = format!("{key}-{version}");
        let body = json!({"id":id,"version":version,
            "value":{"title":title,"stage":"draft","notes":PRIVATE}});
        let auth = format!("Authorization: Bearer {bearer}\r\n");
        let reply = self.send("PUT", &format!("{LIST}/{key}"), &auth, &body.to_string());
        assert_eq!(reply.json()["version"], version + 1, "{key}");
    }

    /// Store in reverse, so commit order and key order disagree.
    fn seed(&self) {
        for key in visible().iter().rev() {
            self.save(&self.f.owner, key, 0, &format!("Title of {key}"));
        }
    }

    fn enter(&self, bearer: &str) -> String {
        self.enter_at("", bearer)
    }

    /// Sign in from the page of the list selected by `query` and return to it.
    fn enter_at(&self, query: &str, bearer: &str) -> String {
        let back = format!("{LIST}{query}");
        let target = format!("{ENTER}{query}");
        let page = self.send("GET", &back, "", "");
        page.page_headers(false);
        page.anonymous();
        let entry = form(&page.body, 1);
        assert!(entry.contains(&format!("action=\"{target}\"")));
        let body = format!("token={bearer}&csrf={}", csrf(entry));
        let reply = self.post(&target, page.cookie(LOGIN), &body);
        assert!(reply.headers("Location").eq([back.as_str()]));
        reply.cookie(SESSION).to_owned()
    }

    fn list(&self, path: &str, session: &str) -> Listing {
        // A busy machine can make an ordinary row miss its time share and show
        // its key instead. These tests compare content, so ask again.
        let reply = (0..20)
            .map(|_| self.get(path, session))
            .find(|reply| !reply.body.contains("/ui\"><p class=\"hint\">"))
            .expect("a row kept missing its time share");
        reply.media("text/html");
        // No script tag, and a policy that would refuse one.
        reply.page_headers(false);
        assert!(!reply.body.contains("<button type=\"button\""));
        let keys = reply
            .body
            .split("<li><a class=\"panel\" href=\"/entries/")
            .skip(1)
            .map(|row| row.split_once("/ui\"").unwrap().0.to_owned())
            .collect();
        let next = reply
            .body
            .split_once("<a rel=\"next\" href=\"")
            .map(|(_, tail)| tail.split_once('"').unwrap().0.to_owned());
        Listing {
            keys,
            next,
            raw: format!("{}\r\n\r\n{}", reply.head, reply.body),
            body: reply.body,
        }
    }

    /// Follow next links from the first page to the end.
    fn walk(&self, session: &str) -> Vec<Listing> {
        let mut pages = vec![self.list(LIST, session)];
        while let Some(next) = pages.last().unwrap().next.clone() {
            assert!(pages.len() < 10, "paging does not end");
            pages.push(self.list(&next, session));
        }
        pages
    }

    fn title(&self, key: &str) -> Value {
        let auth = format!("Authorization: Bearer {}\r\n", self.f.owner);
        let method = format!("{LIST}/{key}");
        // The owner reads private notes here, so skip the shared leak check.
        let request = format!(
            "GET {method} HTTP/1.1\r\nHost: {}\r\n{auth}\r\n",
            self.authority
        );
        let (status, _, body) = https_exchange(self.f.root.path(), self.address, &request);
        assert_eq!(status, 200);
        let reply: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(reply["value"]["notes"], PRIVATE);
        json!([reply["version"], reply["value"]["title"]])
    }
}

struct Listing {
    keys: Vec<String>,
    next: Option<String>,
    body: String,
    raw: String,
}

fn keys(pages: &[Listing]) -> Vec<String> {
    pages.iter().flat_map(|page| page.keys.clone()).collect()
}

fn sizes(pages: &[Listing]) -> Vec<usize> {
    pages.iter().map(|page| page.keys.len()).collect()
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn twenty_one_records_fill_pages_of_twenty_and_one_during_an_insert() {
    // The extra keys are granted but have no stored revision yet.
    let later: Vec<_> = (22..=38).map(|i| format!("entry-{i}")).collect();
    let mut extra = vec![("entry-10a", "alice"), ("entry-205", "alice")];
    extra.extend(later.iter().map(|key| (key.as_str(), "alice")));
    let catalog = Catalog::new(&extra);
    let host = catalog.start();
    let browser = catalog.browser(&host);
    let session = &browser.enter(&catalog.f.owner);
    let empty = browser.list(LIST, session);
    assert!(empty.keys.is_empty() && empty.next.is_none());
    assert!(empty.body.contains("No records."));
    browser.seed();

    let pages = browser.walk(session);
    assert_eq!(sizes(&pages), [20, 1]);
    assert_eq!(keys(&pages), visible());
    assert_eq!(pages[0].next.as_deref(), Some("/entries?after=entry-20"));
    assert!(
        pages[0].body.contains("Title of entry-01") && !pages[0].body.contains("Title of entry-21")
    );
    assert!(!pages[0].body.contains("rel=\"first\""));
    assert!(
        pages[1]
            .body
            .contains("<a rel=\"first\" href=\"/entries\">")
    );

    // One insert lands before the cursor and one after it. The reader still
    // gets every original record once. A new walk finds both.
    let first = browser.list(LIST, session);
    browser.save(&catalog.f.owner, "entry-10a", 0, "Before the cursor");
    browser.save(&catalog.f.owner, "entry-205", 0, "After the cursor");
    let second = browser.list(first.next.as_deref().unwrap(), session);
    assert_eq!(first.keys, visible()[..20]);
    assert_eq!(second.keys, ["entry-205", "entry-21"]);
    let again = browser.walk(session);
    assert_eq!(sizes(&again), [20, 3]);
    let mut all = visible();
    all.extend(["entry-10a".to_owned(), "entry-205".to_owned()]);
    all.sort();
    assert_eq!(keys(&again), all);

    // Two full pages end without a link to an empty third one.
    for key in &later {
        browser.save(&catalog.f.owner, key, 0, &format!("Title of {key}"));
    }
    all.extend(later.iter().cloned());
    assert_eq!(all.len(), 40);
    let full = browser.walk(session);
    assert_eq!(sizes(&full), [20, 20]);
    assert_eq!(keys(&full), all);

    // Withdraw the record behind the cursor and one on the next page while
    // the reader still holds the first page. Its link keeps working.
    let (cursor, lost) = (&all[19].clone(), &all[25].clone());
    assert_eq!(full[0].next, Some(format!("{LIST}?after={cursor}")));
    catalog.grant(1, &extra, |directory| {
        for key in [cursor, lost] {
            directory["records"][key]["owner"] = json!("bob");
        }
    });
    let rest = browser.list(full[0].next.as_deref().unwrap(), session);
    let mut expected = all[20..].to_vec();
    expected.retain(|key| key != lost);
    assert_eq!(rest.keys, expected);
    assert!(rest.next.is_none() && !rest.body.contains(lost.as_str()));
    all.retain(|key| key != cursor && key != lost);
    assert_eq!(keys(&browser.walk(session)), all);
    catalog.grant(2, &extra, |_| {});

    // Sign in at a later page and stay there. The cursor is still checked.
    let query = format!("?after={cursor}");
    let direct = browser.enter_at(&query, &catalog.f.owner);
    assert_eq!(
        browser.list(&format!("{LIST}{query}"), &direct).keys,
        full[1].keys
    );
    let form_page = browser.send("GET", LIST, "", "");
    let body = format!(
        "token={}&csrf={}",
        catalog.f.owner,
        csrf(form(&form_page.body, 1))
    );
    for bad in ["..", "a%0D%0ASet-Cookie:x"] {
        let target = format!("{ENTER}?after={bad}");
        let reply = browser.submit(&target, form_page.cookie(LOGIN), &body);
        assert_eq!(reply.status, 400, "{bad}");
        assert!(reply.headers("Set-Cookie").next().is_none());
    }

    // The page size and the grammar of the cursor belong to the host.
    for (path, status) in [
        ("/entries?limit=5", 404),
        ("/entries?after=", 404),
        ("/entries?after=..", 400),
        ("/entries?after=a%2Eb", 400),
        ("/entries?after=a&after=b", 400),
    ] {
        assert_eq!(browser.get(path, session).status, status, "{path}");
    }
    assert_eq!(browser.submit(LIST, session, "csrf=x").status, 405);
    let mixed = format!(
        "Cookie: {session}\r\nAuthorization: Bearer {}\r\n",
        catalog.f.owner
    );
    browser
        .send("GET", LIST, &mixed, "")
        .refused("mixed credentials");
    let bearer = format!("Authorization: Bearer {}\r\n", catalog.f.owner);
    browser
        .send("GET", LIST, &bearer, "")
        .refused("bearer on a page");
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn hidden_records_leave_every_reply_byte_for_byte_identical() {
    let catalog = Catalog::new(&[]);
    let host = catalog.start();
    let browser = catalog.browser(&host);
    browser.seed();
    let sessions = [&catalog.f.owner, &catalog.f.member].map(|bearer| browser.enter(bearer));
    // Include cursors at, before and after the keys that will be hidden.
    let observe = || {
        let mut seen = BTreeMap::new();
        for (who, session) in ["owner", "member"].iter().zip(&sessions) {
            let pages = browser.walk(session);
            let expected: &[usize] = if *who == "owner" { &[20, 1] } else { &[20] };
            assert_eq!(sizes(&pages), expected, "{who}");
            for (i, page) in pages.into_iter().enumerate() {
                seen.insert(format!("{who} page {i}"), page.raw);
            }
            for cursor in ["entry-00", "entry-05a", "entry-20", "entry-20a", "zz"] {
                let path = format!("{LIST}?after={cursor}");
                seen.insert(format!("{who} {cursor}"), browser.list(&path, session).raw);
            }
            // The refusal repeats only the key and form token of the request.
            let denied = browser.get(&record("entry-05a"), session);
            assert_eq!(denied.status, 403);
            seen.insert(format!("{who} probe"), denied.head + &denied.body);
        }
        seen
    };
    let before = observe();
    // The member's twentieth record is the last one. Another reader's
    // twenty-first must not produce a link to an empty page.
    assert!(!before["member page 0"].contains("rel=\"next\""));

    let mut hidden = vec!["entry-00", "entry-05a", "entry-20a", "zz"];
    let grants = |keys: &[&'static str]| keys.iter().map(|k| (*k, "bob")).collect::<Vec<_>>();
    catalog.grant(1, &grants(&hidden), |_| {});
    assert!(before == observe(), "a grant without a record is visible");
    for key in &hidden {
        browser.save(&catalog.f.editor, key, 0, "hidden-marker");
    }
    assert!(before == observe(), "a hidden record is visible");
    browser.save(&catalog.f.editor, "entry-05a", 1, &"longer".repeat(30));
    assert!(before == observe(), "a hidden edit is visible");
    hidden.extend([
        "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "b1", "b2", "b3", "b4", "b5", "b6",
        "b7", "b8", "b9", "c1", "c2", "c3",
    ]);
    catalog.grant(2, &grants(&hidden), |_| {});
    for key in &hidden[4..] {
        browser.save(&catalog.f.editor, key, 0, "hidden-marker");
    }
    assert!(
        before == observe(),
        "a full page of hidden records is visible"
    );
    assert!(before.values().all(|page| !page.contains("hidden-marker")));

    // The control: the same records do fill pages for their own reader.
    let other = browser.walk(&browser.enter(&catalog.f.editor));
    assert_eq!(sizes(&other), [20, 5]);
    hidden.sort();
    assert_eq!(keys(&other), hidden);
}

#[test]
#[ignore = "requires disposable PostgreSQL and TLS"]
fn edits_need_live_authority_and_a_bound_token_and_reopen_after_restart() {
    let catalog = Catalog::new(&[]);
    let host = catalog.start();
    let browser = catalog.browser(&host);
    browser.seed();
    let f = &catalog.f;
    let stranger = browser.send("GET", LIST, "", "");
    let body = format!("token={}&csrf={}", secret(), csrf(form(&stranger.body, 1)));
    browser
        .submit(ENTER, stranger.cookie(LOGIN), &body)
        .refused("unknown credential");
    let session = &browser.enter(&f.owner);
    let second = &browser.enter(&f.owner);
    let member = &browser.enter(&f.member);

    // Reach the form by following the row, as a reader would.
    let page = browser.list(LIST, session);
    assert_eq!(page.keys[2], "entry-03");
    let path = &record(&page.keys[2]);
    let open = |session: &str| {
        let page = browser.get(path, session);
        page.media("text/html");
        page.page_headers(false);
        assert!(
            page.body
                .contains("<nav><a href=\"/entries\">All records</a></nav>")
        );
        page
    };
    let editor = open(session);
    let token = csrf(form(&editor.body, 1)).to_owned();
    let fields = "version=1&title=Saved+%3Cedit%3E&stage=ready";
    let foreign = csrf(form(&open(second).body, 1)).to_owned();
    let neighbour = browser.get(&record("entry-04"), session);
    let logout = csrf(form(&page.body, 1)).to_owned();
    let seeded = catalog.revisions();
    assert_eq!(seeded, 21);
    for (case, body) in [
        ("missing token", fields.to_owned()),
        ("empty token", format!("csrf=&{fields}")),
        ("invalid token", format!("csrf={}&{fields}", secret())),
        (
            "token from another session",
            format!("csrf={foreign}&{fields}"),
        ),
        (
            "token for another record",
            format!("csrf={}&{fields}", csrf(form(&neighbour.body, 1))),
        ),
        ("sign-out token", format!("csrf={logout}&{fields}")),
    ] {
        browser.submit(path, session, &body).refused(case);
        assert_eq!(catalog.revisions(), seeded, "{case} wrote a revision");
    }
    let valid = format!("csrf={token}&{fields}");
    let elsewhere = format!("Cookie: {session}\r\nOrigin: https://other.invalid\r\n");
    browser
        .send("POST", path, &elsewhere, &valid)
        .refused("foreign origin");
    browser.submit(path, "", &valid).refused("no session");
    // A member can read this record. Its own valid token does not permit a save.
    let read_only = browser.get(path, member);
    assert!(read_only.body.contains("Read only") && !read_only.body.contains("Save changes"));
    let attempt = format!("csrf={}&{fields}", csrf(form(&read_only.body, 1)));
    browser
        .submit(path, member, &attempt)
        .refused("member edit");
    assert_eq!(catalog.revisions(), seeded);
    assert_eq!(browser.title("entry-03"), json!([1, "Title of entry-03"]));

    let saved = browser.post(path, session, &valid);
    assert!(saved.headers("Location").eq([path.as_str()]));
    assert_eq!(catalog.revisions(), seeded + 1);
    assert_eq!(browser.submit(path, session, &valid).status, 409);
    let listed = browser.list(LIST, session);
    assert_eq!(listed.keys, page.keys);
    assert!(
        listed.body.contains("Saved &lt;edit&gt;") && !listed.body.contains("Title of entry-03")
    );

    // Withdraw one grant while its form is open in a live session.
    let current = open(session);
    let late = format!(
        "csrf={}&version=2&title=late&stage=draft",
        csrf(form(&current.body, 1))
    );
    catalog.grant(1, &[], |directory| {
        directory["records"]["entry-03"]["owner"] = json!("bob");
    });
    assert_eq!(browser.submit(path, session, &late).status, 403);
    let lost = browser.get(path, session);
    assert_eq!(lost.status, 403);
    assert!(
        lost.body
            .contains("<nav><a href=\"/entries\">All records</a></nav>")
    );
    let pages = browser.walk(session);
    assert_eq!(sizes(&pages), [20]);
    assert!(!keys(&pages).contains(&"entry-03".to_owned()));
    assert_eq!(catalog.revisions(), seeded + 1);
    catalog.grant(2, &[], |_| {});

    // Withdraw the credential itself. The session can only end.
    catalog.grant(3, &[], |directory| {
        directory["tokens"]
            .as_object_mut()
            .unwrap()
            .remove(&digest(&f.member));
    });
    let closed = browser.get(LIST, member);
    assert_eq!(closed.status, 403);
    closed.page_headers(false);
    assert!(!closed.body.contains("entry-"));
    let exit = form(&closed.body, 1);
    assert!(exit.contains(&format!("action=\"{LEAVE}\"")));
    let left = browser.post(LEAVE, member, &format!("csrf={}", csrf(exit)));
    assert!(left.headers("Location").eq([LIST]));
    browser.get(LIST, member).anonymous();
    drop(host);

    let host = catalog.start();
    let browser = catalog.browser(&host);
    browser.get(LIST, session).anonymous();
    let session = &browser.enter(&f.owner);
    let reopened = browser.walk(session);
    assert_eq!(keys(&reopened), visible());
    assert!(reopened[0].body.contains("Saved &lt;edit&gt;"));
    assert_eq!(browser.title("entry-03"), json!([2, "Saved <edit>"]));
    assert_eq!(
        hidden(form(&browser.get(path, session).body, 1), "version"),
        "2"
    );
    let audit = output(
        f.cli(&catalog.project, "audit")
            .args(["--deep", "--active", "--json"])
            .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
        true,
    );
    assert_eq!(audit["history_rows"], 22);
    assert_eq!(audit["active_directory_match"], true);
}
