//! Whom each field is about: whose key goes over it, what is left of a record when somebody is
//! erased, and what happens if the owner, the client or the answer of a form is another one. The
//! project is `fixtures/practice`, where every answer stands for a record and for a field. Here
//! `opened.escript` writes the row that says that somebody is erased, and nothing more happens. That is
//! what a request finds between the erasure and the end of `aivk people erase --due` (erase.rs).
use super::keys::{WAIT, renew};
use super::kinds::Site;
use crate::projects;
use serde_json::{Value, json};
use std::{fs, thread};

const GONE: Value = Value::Null;

/// The practice of `owner`, with a bill of `editor` for the client A, another one for B, notes about
/// both clients, a diary of `editor` and what the owner thinks of it.
pub(super) struct Practice {
    pub(super) site: Site,
    pub(super) a: String,
    pub(super) b: String,
    pub(super) bill: String,
    pub(super) other: String,
    pub(super) note: String,
    pub(super) diary: String,
    pub(super) opinion: String,
}

pub(super) fn practice(people: &[&str]) -> Practice {
    practice_with(people, |_| {})
}

/// The same with other forms.
pub(super) fn practice_with(people: &[&str], change: impl FnOnce(&std::path::Path)) -> Practice {
    let site = Site::new("practice", json!({"name":"Main","phone":"111"}), people, change);
    let make = |name: &str, path: &str, id: &str, value: Value| site.done(name, "POST", path, json!({"id":id,"value":value}));
    let client = |id: &str| make("editor", "/clients", id, json!({"practice":"main","name":format!("Client {id}")}));
    let (a, b) = (client("a"), client("b"));
    let bill = |id: &str, client: &str| {
        let value = json!({"practice":"main","client":client,"total":5,"phone":"222","address":format!("Street {id}"),"remark":"Pays late"});
        make("editor", "/bills", id, value)
    };
    let (one, two) = (bill("a", &a), bill("b", &b));
    let note = make("editor", "/notes", "note", json!({"client":a,"text":"Allergic"}));
    let diary = make("editor", "/diaries", "diary", json!({"practice":"main","text":"Dear diary"}));
    let opinion = make("owner", "/opinions", "opinion", json!({"diary":diary,"text":"Too long"}));
    Practice { site, a, b, bill: one, other: two, note, diary, opinion }
}

impl Practice {
    pub(super) fn path(&self, kind: &str) -> String {
        let key = match kind {
            "clients" => &self.a,
            "bills" => &self.bill,
            "notes" => &self.note,
            "diaries" => &self.diary,
            _ => &self.opinion,
        };
        format!("/{kind}/{key}")
    }

    /// What `editor` reads of each record, by the word for it. The staff reads all of them.
    pub(super) fn seen(&self, kind: &str) -> Option<Value> {
        self.site.read("editor", &self.path(kind))
    }

    fn keys(&self, name: &str, list: &str) -> Vec<String> {
        let answer = self.site.ask(name, "GET", list, &GONE).1;
        answer["items"].as_array().expect(list).iter().map(|one| one["key"].as_str().unwrap().to_owned()).collect()
    }

    /// Whose key lies over which fields, for the versions of one record. In the head the parts stand
    /// in the order of the numbers of their holders, which are random, and here by their names.
    pub(super) fn parts(&self, key: &str) -> Vec<String> {
        let all = self.site.opened(&["parts"]);
        let own = all.lines().filter(|line| line.split(' ').nth(2) == Some(key));
        let one = |line: &str| {
            let words: Vec<_> = line.splitn(4, ' ').collect();
            let named = words[3].replace(&self.a, "A").replace(&self.b, "B");
            let mut parts: Vec<_> = named.split(' ').collect();
            parts.sort_unstable();
            format!("{} {}", words[1], parts.join(" "))
        };
        own.map(one).collect()
    }

    pub(super) fn run(&mut self, sql: &str) {
        self.site.app.space.run(sql);
    }
}

/// Each answer of the forms, for a whole record and for a field. Whoever is erased takes along what
/// the list for the operator names, and nothing else.
#[test]
fn an_erasure_takes_what_the_forms_name_and_nothing_else() {
    let mut all = practice(&[]);
    assert_eq!(all.parts(&all.bill), ["1 client/A=address editor=phone nobody=client,practice,total owner=remark"]);
    assert_eq!(all.parts("main"), ["1 nobody=name owner=phone"]);
    for (kind, part) in [("clients", "1 client/A=name,practice"), ("notes", "1 client/A=client,text"), ("diaries", "1 editor=practice,text"), ("opinions", "1 editor=diary,text")] {
        let key = all.path(kind).rsplit('/').next().unwrap().to_owned();
        assert_eq!(all.parts(&key), [part], "{kind}");
    }
    // The practice and its people have a row in `keys`, and so has each client.
    assert_eq!(all.site.app.space.one::<i64>("SELECT count(*) FROM $S.keys WHERE substr(holder, 1, 1) = '\\x03'"), 2);
    all.run("CREATE TABLE $S_kept AS SELECT * FROM $S.keys");
    let whole = json!({"address":"Street a","client":all.a,"phone":"222","practice":"main","remark":"Pays late","total":5});
    let copied = |all: &Practice, name: &str, version: i64| {
        let body = json!({"id":format!("copy{version}"),"version":version,"input":{"bill":all.bill}});
        all.site.done(name, "POST", &format!("{}/copy", all.path("diaries")), body);
        all.site.read(name, &all.path("diaries")).unwrap()["text"].clone()
    };
    let page = |all: &Practice, name: &str| (all.site.page(name, "/"), all.site.page(name, &format!("/bill/{}/", all.bill)));
    assert_eq!(all.seen("bills"), Some(whole.clone()));
    assert_eq!(copied(&all, "editor", 1), "222, Street a, Pays late");

    // The client: their card and the notes about them go, and the address in the bill. Nobody else's.
    all.site.opened(&["erase", "client", &all.a]);
    assert_eq!((all.seen("clients"), all.seen("notes")), (None, None));
    // What an operation has copied into a record about somebody else stays there.
    assert_eq!(all.seen("diaries").unwrap()["text"], "222, Street a, Pays late");
    assert_eq!(all.keys("editor", "/clients?within=main"), [all.b.as_str()]);
    let mut left = whole.clone();
    left["address"] = GONE;
    assert_eq!(all.seen("bills"), Some(left.clone()));
    // No version was written, so the number is the one of before.
    assert_eq!(all.site.ask("editor", "GET", &all.path("bills"), &GONE).1["version"], 1);
    let (list, one) = page(&all, "editor");
    for text in [&list, &one] {
        assert!(text.contains("phone 222, address nothing, remark Pays late") && !text.contains("Street a"), "{text}");
    }
    assert!(list.contains("address Street b") && all.keys("editor", "/bills?within=main").len() == 2, "{list}");
    assert_eq!(copied(&all, "editor", 2), "222, nothing, Pays late");
    // The next version says nothing outright, and that is about nobody. A new address has no key.
    let put = |id: &str, value: &Value| json!({"id":id,"version":1,"value":value});
    left["total"] = json!(6);
    let mut more = left.clone();
    more["address"] = json!("Elsewhere 1");
    all.site.denied("editor", "PUT", &all.path("bills"), put("more", &more));
    all.site.done("editor", "PUT", &all.path("bills"), put("left", &left));
    assert_eq!(all.parts(&all.bill)[1], "2 editor=phone nobody=address,client,practice,total owner=remark");
    // Nobody creates anything about a client who is erased.
    all.site.denied("editor", "POST", "/notes", json!({"id":"late","value":{"client":all.a,"text":"Late"}}));
    all.run("UPDATE $S.keys k SET sealed = o.sealed, name = o.name FROM $S_kept o WHERE o.holder = k.holder");
    assert!(all.seen("clients").is_some() && all.seen("notes").is_some());

    // The owner of the bill: their phone goes, their diary, and what others say about them there.
    all.site.opened(&["erase", "editor"]);
    let member = |all: &Practice, kind: &str| all.site.read("member", &all.path(kind));
    let owner = |all: &Practice, kind: &str| all.site.read("owner", &all.path(kind));
    assert_eq!(all.seen("bills"), None, "whoever is erased is nobody");
    assert_eq!(owner(&all, "bills").unwrap(), json!({"address":null,"client":all.a,"phone":null,"practice":"main","total":6}));
    assert_eq!((owner(&all, "diaries"), owner(&all, "opinions"), member(&all, "diaries")), (None, None, None));
    assert!(all.keys("owner", "/diaries?within=main").is_empty() && owner(&all, "clients").is_some() && owner(&all, "notes").is_some());
    assert!(page(&all, "owner").0.contains("phone nothing, address nothing, remark hidden"));
    all.run("UPDATE $S.keys k SET sealed = o.sealed, name = o.name FROM $S_kept o WHERE o.holder = k.holder");

    // The owner of the practice: their phone there, and the remarks about them in the bills.
    all.site.opened(&["erase", "owner"]);
    assert_eq!(all.site.read("member", "/practices/main"), Some(json!({"name":"Main","phone":null})));
    let bill = all.seen("bills").unwrap();
    assert_eq!((&bill["remark"], &bill["phone"], &bill["total"]), (&GONE, &json!("222"), &json!(6)));
    assert!(all.seen("diaries").is_some() && all.seen("opinions").is_some());
    all.run("DROP TABLE $S_kept");
    // A rule that demands the remark refuses this bill from now on, whatever else changes in it.
    let rule = "main next Bill = next.total > 0 && given(next.remark)\ngiven remark = case remark\n  Ok(_) -> True\n  Error(Nil) -> False\n";
    fs::write(all.site.app.project().join("src/bill.aivl"), rule).unwrap();
    all.site.host = all.site.app.serve();
    let (code, answer) = all.site.ask("editor", "PUT", &all.path("bills"), &json!({"id":"never","version":2,"value":bill}));
    assert!(code >= 400 && all.parts(&all.bill).len() == 2, "{code} {answer}");
}

/// A row that is only missing is damage and no erasure. The record is not shown, nothing goes over it,
/// and the operator reads which row it is. Whoever may not read the field gets the record without a
/// question for that key.
#[test]
fn a_row_that_is_only_missing_stops_everything_about_it() {
    let mut all = practice(&[]);
    let told = all.site.app.project().join("told.txt");
    all.site.app.told = Some(told.clone());
    all.site.host = all.site.app.serve();
    let body = |id: &str| json!({"id":id,"version":1,"value":{"practice":"main","client":all.a,"total":7,"phone":"222","address":"Street a","remark":"Pays late"}});
    let (put, again, late) = (body("put"), body("again"), body("late"));
    let rows = [
        ("the row of the client", format!("name = (SELECT name FROM $S.keys WHERE substr(holder, 1, 1) = '\\x03' ORDER BY ctid LIMIT 1)"), "x03"),
        ("the row of whoever owns the practice", "holder = '\\x02' || (SELECT person FROM $S.grants g JOIN $S.records r USING (entity_key) WHERE g.role = 3 AND r.parent = '')".into(), "x02"),
    ];
    let (bill, count) = (all.path("bills"), "SELECT count(*) FROM $S.ledger");
    let before: i64 = all.site.app.space.one(count);
    for (what, row, sort) in rows {
        for damage in [format!("DELETE FROM $S.keys WHERE {row}"), format!("UPDATE $S.keys SET sealed = set_byte(sealed, 40, get_byte(sealed, 40) # 1) WHERE {row}")] {
            all.run("CREATE TABLE $S_kept AS SELECT * FROM $S.keys");
            all.run(&damage);
            fs::write(&told, "").unwrap();
            // The editor owns the bill and reads all of it, so all of it is not there.
            assert_eq!(all.site.read("editor", &bill), None, "{what}");
            all.site.denied("editor", "PUT", &bill, put.clone());
            assert!(!all.keys("editor", "/clients?within=main").contains(&all.a) || sort == "x02", "{what}");
            let said = fs::read_to_string(&told).unwrap();
            assert!(said.contains("\"event\":\"changed_row\"") && said.contains(&format!("keys WHERE holder='\\\\{sort}")), "{what} {said}");
            // The bill of the other client is there for the member, and the remark is not for them.
            fs::write(&told, "").unwrap();
            assert_eq!(all.site.read("member", &format!("/bills/{}", all.other)).unwrap()["address"], "Street b", "{what}");
            assert_eq!(fs::read_to_string(&told).unwrap().matches("changed_row").count(), 0, "{what}");
            let (ok, _, err) = all.site.app.told(all.site.app.kit("audit").arg("--deep"), None);
            let part = format!("It is about somebody whose row in keys is gone or does not open: keys WHERE holder='\\{sort}");
            assert!(!ok && err.contains("| ledger WHERE request_id=") && err.contains(&part), "{what} {err}");
            all.run("DELETE FROM $S.keys; INSERT INTO $S.keys SELECT * FROM $S_kept; DROP TABLE $S_kept");
            assert_eq!(all.site.app.space.one::<i64>(count), before, "{what}");
        }
    }
    // Only the member and this client have a row now. What the member reads of this bill needs no other one,
    // and the host would name a row that it misses. The other bill is about a client without a row, so it is
    // not there, and no list has it.
    let client = "name = (SELECT name FROM $S.keys WHERE substr(holder, 1, 1) = '\\x03' ORDER BY ctid LIMIT 1)";
    all.run(&format!("CREATE TABLE $S_kept AS SELECT * FROM $S.keys; DELETE FROM $S.keys WHERE substr(holder, 1, 1) <> '\\x01' AND NOT {client}
        AND holder NOT IN (SELECT '\\x02' || person FROM $S.grants WHERE role = 1)"));
    fs::write(&told, "").unwrap();
    assert_eq!(all.site.read("member", &bill), Some(json!({"practice":"main","client":all.a,"total":5,"address":"Street a"})));
    assert_eq!(fs::read_to_string(&told).unwrap().matches("changed_row").count(), 0);
    assert_eq!(all.site.read("member", &format!("/bills/{}", all.other)), None);
    assert_eq!(all.keys("member", "/bills?within=main"), [all.bill.as_str()]);
    all.run("DELETE FROM $S.keys; INSERT INTO $S.keys SELECT * FROM $S_kept; DROP TABLE $S_kept");
    // Somebody has taken the owner of the practice out of the table. Nobody can say about whom the
    // remark would be, so nobody stores one.
    all.run("CREATE TABLE $S_kept AS SELECT * FROM $S.grants WHERE role = 3 AND parent = ''; DELETE FROM $S.grants WHERE role = 3 AND parent = ''");
    all.site.denied("editor", "PUT", &bill, late);
    all.run("INSERT INTO $S.grants SELECT * FROM $S_kept; DROP TABLE $S_kept");
    assert_eq!(all.site.app.space.one::<i64>(count), before);
    // Two clients whose digests somebody has exchanged. A new note is about neither of them, and what
    // was there still says whose it is.
    let swap = "UPDATE $S.keys k SET name = o.name FROM $S.keys o WHERE substr(k.holder, 1, 1) = '\\x03' AND substr(o.holder, 1, 1) = '\\x03' AND k.holder <> o.holder";
    all.run(&format!("DROP INDEX $S.keys_name; {swap}"));
    fs::write(&told, "").unwrap();
    all.site.denied("editor", "POST", "/notes", json!({"id":"swapped","value":{"client":all.a,"text":"Late"}}));
    assert!(fs::read_to_string(&told).unwrap().contains("keys WHERE name='\\\\x"));
    assert_eq!(all.site.read("editor", &bill).unwrap()["address"], "Street a");
    let (ok, _, err) = all.site.app.told(all.site.app.kit("audit").arg("--deep"), None);
    assert!(!ok && !err.is_empty(), "{err}");
    all.run(&format!("{swap}; SET ROLE $D; CREATE UNIQUE INDEX keys_name ON $S.keys (name) WHERE octet_length(name) = 32; RESET ROLE").replace("$D", &format!("deploy_{}", all.site.app.space.ns)));
    assert!(all.site.app.told(all.site.app.kit("audit").arg("--deep"), None).0);
    assert_eq!(all.site.done("editor", "PUT", &bill, again), all.bill);
    assert_eq!(all.site.read("editor", &bill).unwrap()["total"], 7);
}

/// The operator hands over a record with everything in it. What was about the former owner is sealed
/// for the new one in one version more, and the version before stays with the former one.
#[test]
fn another_owner_gets_the_values_and_older_versions_stay() {
    let all = practice(&["bob"]);
    let own = |person: &str| all.site.app.ok(&mut all.site.app.command(&["people", "own", person, "practice=main"]), None);
    let ns = all.site.app.space.ns.clone();
    let note = "phone was about owner, and is about bob from version 2 on. The versions before it stay with owner.";
    assert_eq!(own("bob"), json!({"ok":true,"namespace":ns,"person":"bob","owns":"practice=main","new":false,"version":2,"note":note}));
    assert_eq!(all.parts("main"), ["1 nobody=name owner=phone", "2 bob=phone nobody=name"]);
    // Nobody sees a change in that version, so everybody has the number of before, also the new owner.
    for name in ["bob", "member"] {
        assert_eq!(all.site.ask(name, "GET", "/practices/main", &GONE).1["version"], 1, "{name}");
    }
    // Nothing was about anybody else, so there is nothing to say and no version more.
    assert_eq!(own("bob"), json!({"ok":true,"namespace":ns,"person":"bob","owns":"practice=main","new":false}));
    // What the bills say about the owner of the practice was about the former one. It stays theirs
    // until somebody writes the next version.
    let remark = |line: &str| all.parts(&all.bill).last().unwrap().contains(line);
    assert!(remark("owner=remark"));
    let value = json!({"practice":"main","client":all.a,"total":8,"phone":"222","address":"Street a","remark":"Pays late"});
    all.site.done("editor", "PUT", &all.path("bills"), json!({"id":"next","version":1,"value":value}));
    assert!(remark("bob=remark"));
    // Without the former owner the practice still has its phone, in the version of the new one.
    all.site.opened(&["erase", "owner"]);
    assert_eq!(all.site.read("bob", "/practices/main"), Some(json!({"name":"Main","phone":"111"})));
    // Once the new one is erased too, the next owner gets a practice without a phone.
    all.site.opened(&["erase", "bob"]);
    assert_eq!(own("editor").get("version"), None);
    assert_eq!(all.site.read("editor", "/practices/main"), Some(json!({"name":"Main","phone":null})));
    assert_eq!(all.parts("main").len(), 2, "nothing was left to hand over");
}

/// A record that went with somebody is not there any more, so nobody can be given it. A row that is
/// only missing is named, and that is not the same.
#[test]
fn a_record_that_went_with_somebody_is_not_handed_over() {
    let whole = |root: &std::path::Path| projects::fill(root, "access/practice", &["about.whom=owner"]);
    let mut site = Site::new("practice", json!({"name":"Main","phone":"111"}), &["bob"], whole);
    let own = |site: &Site| site.app.told(&mut site.app.command(&["people", "own", "bob", "practice=main"]), None);
    site.app.space.run("CREATE TABLE $S_kept AS SELECT * FROM $S.keys; DELETE FROM $S.keys k USING $S.grants g WHERE g.role = 3 AND k.holder = '\\x02' || g.person");
    let (ok, _, err) = own(&site);
    assert!(!ok && err.starts_with("P404 · Nothing was changed.") && err.contains("keys WHERE holder='\\x02"), "{err}");
    site.app.space.run("INSERT INTO $S.keys SELECT * FROM $S_kept ON CONFLICT DO NOTHING; DROP TABLE $S_kept");
    site.opened(&["erase", "owner"]);
    let (ok, _, err) = own(&site);
    assert!(!ok && err.starts_with("P461 · Nothing was changed."), "{err}");
    let state = "SELECT (SELECT count(*) FROM $S.ledger) + 10 * (SELECT count(*) FROM $S.grants WHERE role = 3)";
    assert_eq!(site.app.space.one::<i64>(state), 11);
    // Neither is it after a leak, when its last version has other keys.
    let (mut migrate, _) = renew(&mut site.app);
    site.app.ok(&mut migrate, None);
    site.app.key.settle();
    let (ok, _, err) = own(&site);
    assert!(!ok && err.starts_with("P461 · Nothing was changed."), "{err}");
    assert_eq!(site.app.space.one::<i64>(state), 11);
}

/// A name in an address stays taken while the table has it, also after the page went with somebody.
/// Whoever wants it hears that, and the operator hears of no damage.
#[test]
fn a_name_stays_taken_after_its_page_went_with_somebody() {
    let mut site = Site::new("wiki", json!({"name":"Notes"}), &["bob"], |root| projects::fill(root, "access/article", &["about.whom=above"]));
    let told = site.app.project().join("told.txt");
    site.app.told = Some(told.clone());
    site.host = site.app.serve();
    let write = |site: &Site, page: &str| site.act("editor", "/", "write", &[("name", page), ("text", "Hello")]);
    assert_eq!(write(&site, "start"), (303, "/wiki/start/".into()));
    site.opened(&["erase", "owner"]);
    // A new page is about whoever owns the wiki, so somebody has to own it.
    assert_eq!(write(&site, "other").0, 403);
    site.app.ok(&mut site.app.command(&["people", "own", "bob", "wiki=main"]), None);
    assert_eq!(write(&site, "other"), (303, "/wiki/other/".into()));
    let (code, main) = write(&site, "start");
    assert!(code == 422 && main.contains("Another page has this word."), "{code} {main}");
    assert!(!fs::read_to_string(&told).unwrap().contains("changed_row"));
    // The table still has the name, until the command that erases has ended. That is no damage, and the audit
    // says that something is left to do.
    let audit = site.app.ok(site.app.kit("audit").args(["--deep", "--json"]), None);
    assert_eq!(audit["erasures"]["unfinished"], 1, "{audit}");
}

/// No record of the kind is there yet. Somebody could store the first one while the operator
/// activates another answer, so that takes the same command, which closes the service.
#[test]
fn another_answer_takes_the_same_command_before_the_first_record() {
    let site = Site::new("practice", json!({"name":"Main","phone":"111"}), &[], |_| {});
    projects::fill(site.app.project(), "access/diary", &["about.whom=itself"]);
    let grants = |expect: &str| site.app.told(site.app.kit("grants").args(["--expect", expect]), None);
    let (ok, _, err) = grants("1");
    assert!(!ok && err.starts_with("P460 · ") && err.contains("practice was owner and is itself, text was owner and is itself. 0 versions of it lie"), "{err}");
    // It changes no key of the service, so nobody can ask for both and believe that it did.
    let (ok, _, err) = site.app.told(site.app.kit("migrate").args(["--about", "--leaked"]), None);
    assert!(!ok && err.contains("'--about' cannot be used with '--leaked'"), "{err}");
    let done = site.app.ok(site.app.kit("migrate").arg("--about"), None);
    assert_eq!((&done["rows"], &done["epoch"]), (&json!(0), &json!(2)));
    let (ok, _, err) = grants("2");
    assert!(ok, "{err}");
}

/// The clients get another type, and the operator leaves the old ones behind. A bill that names one
/// of them goes on, and its address is still about them. An erasure takes that and the card, whose type
/// no form knows any more.
#[test]
fn a_client_who_is_left_behind_is_still_the_one_of_the_bill() {
    let mut all = practice(&[]);
    let root = all.site.app.project().to_owned();
    projects::edit(&root, "src/domain.aivl", "Client(practice practice.Key, name String)", "Client(practice practice.Key, name String, code Int)");
    projects::fill(&root, "access/client", &["code=member"]);
    let (ok, _, err) = all.site.app.told(all.site.app.kit("grants").args(["--expect", "1", "--leave", "client"]), None);
    assert!(ok, "{err}");
    all.site.host = all.site.app.serve();
    assert_eq!(all.seen("clients"), None);
    let value = json!({"practice":"main","client":all.a,"total":6,"phone":"222","address":"Street c","remark":"Pays late"});
    all.site.done("editor", "PUT", &all.path("bills"), json!({"id":"next","version":1,"value":value}));
    assert_eq!(all.parts(&all.bill)[1], "2 client/A=address editor=phone nobody=client,practice,total owner=remark");
    let done = all.site.gone(&format!("client={}", all.a));
    assert_eq!([&done["ok"], &done["left"]], [&json!(true), &GONE], "{done}");
    assert!(!all.site.opened(&["parts"]).contains(&format!("client/{}", all.a)));
}

/// The keys of people come with a second question. If the namespace gets other keys in between, no
/// row is damaged, and the request is refused like any other one at that moment.
#[test]
fn other_keys_between_two_questions_are_no_damage() {
    let mut all = practice(&[]);
    let told = all.site.app.project().join("told.txt");
    all.site.app.told = Some(told.clone());
    let (host, way) = all.site.held("aiv_people_keys");
    let bill = all.path("bills");
    // Whoever reads what is about themselves needs no second question, so nothing stops here.
    assert_eq!(host.to("editor", "GET", &all.path("diaries"), &GONE).0, 200);
    thread::scope(|scope| {
        let asked = scope.spawn(|| host.to("editor", "GET", &bill, &GONE));
        way.stopped.recv_timeout(WAIT).unwrap();
        all.site.app.space.run("UPDATE $S.contract SET proof = reverse(proof); DELETE FROM $S.keys WHERE substr(holder, 1, 1) = '\\x03'");
        way.go.send(true).unwrap();
        let (code, answer) = asked.join().unwrap();
        assert!(code >= 400 && answer.get("value").is_none(), "{code} {answer}");
    });
    let said = fs::read_to_string(&told).unwrap();
    assert!(!said.contains("changed_row"), "{said}");
}

/// A bill names another client from now on. What was about the former one does not stay under the new
/// one, unless the request says something new.
#[test]
fn another_client_gets_nothing_of_the_former_one() {
    let all = practice(&[]);
    let put = |id: &str, version: i64, client: &str, address: Value| {
        let value = json!({"practice":"main","client":client,"total":5,"phone":"222","address":address,"remark":"Pays late"});
        all.site.done("editor", "PUT", &all.path("bills"), json!({"id":id,"version":version,"value":value}));
        all.seen("bills").unwrap()["address"].clone()
    };
    assert_eq!(put("same", 1, &all.b, json!("Street a")), GONE);
    assert_eq!(put("back", 2, &all.a, json!("Street c")), json!("Street c"));
    assert_eq!(put("new", 3, &all.b, json!("Street d")), json!("Street d"));
    let parts = all.parts(&all.bill);
    let of: Vec<_> = parts.iter().map(|line| line.split(' ').nth(1).unwrap()).collect();
    // The first request sent the address of A again. The version does not store it, and has a part for A.
    assert_eq!(of, ["client/A=address", "client/A=", "client/A=address", "client/B=address"]);
    // A note is about its client as a whole, so it never gets another one.
    let note = json!({"id":"note2","version":1,"value":{"client":all.b,"text":"Allergic"}});
    all.site.denied("editor", "PUT", &all.path("notes"), note);
    // The same request again has the same answer, and nothing happens twice.
    assert_eq!(put("new", 3, &all.b, json!("Street d")), json!("Street d"));
    assert_eq!(all.parts(&all.bill).len(), 4);
}

/// A bill gets another client, and the form sends the old address again. The version does not store it,
/// but it has a digest of the request. Once the former client is erased, nobody tests a guess with that,
/// not even with the keys of everybody else. The same holds for a former owner of the practice.
#[test]
fn nobody_tests_what_was_typed_about_a_former_client() {
    let all = practice(&["bob"]);
    all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
    let send = |address: &str| {
        let value = json!({"practice":"main","client":all.b,"total":5,"phone":"222","address":address,"remark":"Pays late"});
        all.site.ask("editor", "PUT", &all.path("bills"), &json!({"id":"move","version":1,"value":value})).0
    };
    assert_eq!(send("Street a"), 200);
    let parts = all.parts(&all.bill)[1].clone();
    assert_eq!(all.seen("bills").unwrap()["address"], GONE);
    // With every key the service knows the request again, and a guess that is wrong.
    assert_eq!((send("Street a"), send("Street b")), (200, 403));
    all.site.opened(&["erase", "client", &all.a]);
    assert_eq!((send("Street a"), send("Street b")), (403, 403));
    assert_eq!(parts, "2 bob=remark client/A= client/B=address editor=phone nobody=client,practice,total owner=");
}

/// A part of a version that does not open is damage. Nobody who would read something in it gets the
/// record, nobody writes over it, and the operator reads which version it is. The rest goes on.
#[test]
fn a_part_that_does_not_open_names_its_version() {
    let mut all = practice(&[]);
    let told = all.site.app.project().join("told.txt");
    all.site.app.told = Some(told.clone());
    all.site.host = all.site.app.serve();
    // The versions of the practice and of its two clients come before the one of the bill. The last part
    // of a bill is the one about its client, with the address.
    let own: String = all.site.app.space.one("SELECT encode(request_id, 'hex') FROM $S.ledger ORDER BY ctid OFFSET 3 LIMIT 1");
    let last = "octet_length(frame) - 1";
    let turn = format!("UPDATE $S.ledger SET frame = set_byte(frame, {last}, get_byte(frame, {last}) # 1) WHERE request_id = '\\x{own}'");
    let count = "SELECT count(*) FROM $S.ledger";
    let before: i64 = all.site.app.space.one(count);
    all.run(&turn);
    fs::write(&told, "").unwrap();
    let (bill, row) = (all.path("bills"), format!("ledger WHERE request_id='\\\\x{own}'"));
    for name in ["member", "editor", "owner"] {
        assert_eq!(all.site.read(name, &bill), None, "{name}");
        let said = fs::read_to_string(&told).unwrap();
        assert!(said.contains("\"event\":\"changed_row\"") && said.contains(&row), "{name} {said}");
        fs::write(&told, "").unwrap();
    }
    let put = json!({"id":"over","version":1,"value":{"practice":"main","client":all.a,"total":7,"phone":"222","address":"Street a","remark":"Pays late"}});
    all.site.denied("editor", "PUT", &bill, put.clone());
    assert_eq!(all.site.app.space.one::<i64>(count), before);
    // A page with all bills shows the other one, and a list of the keys needs nothing of that part.
    let list = all.site.page("editor", "/");
    assert!(list.contains("address Street b") && !list.contains("Street a"), "{list}");
    assert_eq!(all.keys("editor", "/bills?within=main").len(), 2);
    let (ok, _, err) = all.site.app.told(all.site.app.kit("audit").arg("--deep"), None);
    assert!(!ok && err.contains(&row.replace("\\\\", "\\")), "{err}");
    all.run(&turn);
    // A list opens the first piece of each version, which has the number that it shows. If one does not
    // open, the list has nothing in its place.
    let first = turn.replace(last, "40");
    all.run(&first);
    all.site.denied("member", "GET", "/bills?within=main", GONE);
    all.run(&first);
    assert_eq!(all.keys("member", "/bills?within=main").len(), 2);
    assert_eq!(all.site.done("editor", "PUT", &bill, put), all.bill);
}

/// Somebody types something into an operation, and the program keeps it nowhere. The version has a
/// part for them all the same, so their key is needed to test what the request held.
#[test]
fn whoever_sends_a_request_has_a_part_in_the_version() {
    let all = practice(&[]);
    let copy = |name: &str, id: &str, version: i64| {
        let body = json!({"id":id,"version":version,"input":{"bill":all.bill}});
        all.site.ask(name, "POST", &format!("{}/copy", all.path("diaries")), &body)
    };
    assert_eq!(copy("owner", "one", 1).0, 200);
    assert_eq!(copy("editor", "two", 2).0, 200);
    assert_eq!(all.parts(&all.diary)[1..], ["2 editor=practice,text owner=", "3 editor=practice,text"]);
    // A repetition is still the same request. Once that part is closed nobody can say so any more.
    assert_eq!(copy("owner", "one", 1).1["version"], 2);
    all.site.opened(&["erase", "editor"]);
    assert_eq!(copy("owner", "one", 1).0, 403);
}

/// After a leak every part gets another key, of the same person. What was about somebody who is
/// erased has nobody who could seal it again, and says nothing from then on.
#[test]
fn new_keys_after_a_leak_keep_every_part_with_its_person() {
    let mut all = practice(&["bob"]);
    let own = &mut all.site.app.command(&["people", "own", "bob", "practice=main"]);
    all.site.app.ok(own, None);
    all.site.opened(&["erase", "client", &all.b]);
    // The record of that client is not there, so nobody gets a number for it. Nobody writes over it with
    // any number, and the request that made it does not make it again.
    let went = |all: &Practice| {
        let (path, value) = (format!("/clients/{}", all.b), json!({"practice":"main","name":"Client b"}));
        assert_eq!(all.site.read("editor", &path), None);
        assert_eq!(all.keys("editor", "/clients?within=main"), [all.a.as_str()]);
        for number in 0..3 {
            all.site.denied("editor", "PUT", &path, json!({"id":format!("back{number}"),"version":number,"value":value}));
        }
        all.site.denied("editor", "POST", "/clients", json!({"id":"b","value":value}));
    };
    went(&all);
    let kinds = ["clients", "bills", "notes", "diaries", "opinions"];
    let before = (kinds.map(|kind| all.seen(kind)), all.site.opened(&["parts"]));
    let sealed = "SELECT count(*) FROM $S.keys k JOIN $S_kept o USING (holder) WHERE k.sealed = o.sealed OR k.name = o.name";
    all.run("CREATE TABLE $S_kept AS SELECT * FROM $S.keys WHERE octet_length(name) = 32");
    let (mut migrate, _) = renew(&mut all.site.app);
    all.site.app.ok(&mut migrate, None);
    all.site.host = all.site.app.serve();
    assert_eq!(all.site.app.space.one::<i64>(sealed), 0);
    all.run("DROP TABLE $S_kept");
    assert_eq!(kinds.map(|kind| all.seen(kind)), before.0);
    went(&all);
    // The bill for the client who is erased has no part for them now, and every other version is as it was.
    assert_eq!(all.parts(&all.other), ["1 editor=phone nobody=address,client,practice,total owner=remark"]);
    let rest = |text: &str| text.lines().filter(|line| !line.contains(&all.other) && !line.contains(&all.b)).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(rest(&all.site.opened(&["parts"])), rest(&before.1));
    // No table of the change is left, and a request from before is still the same one.
    assert_eq!(all.site.app.space.one::<bool>("SELECT to_regclass('$S.former') IS NULL"), true);
    let again = json!({"id":"note","value":{"client":all.a,"text":"Allergic"}});
    assert_eq!(all.site.done("editor", "POST", "/notes", again), all.note);
}

/// A wrong first answer does not last for ever. aivk grants says how many versions lie under it and
/// changes nothing, and one command seals them again.
#[test]
fn an_answer_that_changes_seals_the_versions_again() {
    let mut all = practice(&["bob"]);
    let own = &mut all.site.app.command(&["people", "own", "bob", "practice=main"]);
    all.site.app.ok(own, None);
    // The first version of the bill is from the time of the former owner of the practice.
    let value = json!({"practice":"main","client":all.a,"total":8,"phone":"222","address":"Street a","remark":"Pays late"});
    all.site.done("editor", "PUT", &all.path("bills"), json!({"id":"second","version":1,"value":value}));
    let kinds = ["clients", "bills", "notes", "diaries", "opinions"];
    let before = kinds.map(|kind| all.seen(kind));
    let root = all.site.app.project().to_owned();
    // The address is about whoever owns the practice, a diary stands for a person of its own, and the
    // opinions stay.
    projects::fill(&root, "access/bill", &["address.about=above"]);
    projects::fill(&root, "access/diary", &["about.whom=itself"]);
    projects::fill(&root, "access/opinion", &["about.whom=nobody"]);
    let state = "SELECT string_agg(md5(frame::text || revision), '' ORDER BY request_id) || (SELECT grant_epoch || grant_digest FROM $S.contract) FROM $S.ledger";
    let was: String = all.site.app.space.one(state);
    let grants = |all: &Practice, expect: &str| all.site.app.told(all.site.app.kit("grants").args(["--expect", expect]), None);
    let (ok, _, err) = grants(&all, "1");
    let why = "P460 · Nothing was activated. The namespace has another answer to whom a record of the kind ";
    assert!(!ok && err.starts_with(why) && err.contains(" lie under that answer") && err.contains("aivk migrate PROJECT --postgres "), "{err}");
    let (ok, _, foresees) = all.site.app.told(&mut all.site.app.kit("grants"), None);
    assert!(!ok && foresees == err);
    assert_eq!(all.site.app.space.one::<String>(state), was);
    assert_eq!(kinds.map(|kind| all.seen(kind)), before, "the service goes on");

    let done = all.site.app.ok(all.site.app.kit("migrate").arg("--about"), None);
    assert_eq!((&done["rows"], &done["epoch"], &done["enabled"]), (&json!(5), &json!(2), &json!(false)));
    // Nobody gets anything until the operator has activated the forms, and the old program never again.
    all.site.denied("editor", "GET", &all.path("bills"), GONE);
    let (ok, out, err) = grants(&all, "2");
    assert!(ok, "{out} {err}");
    all.site.denied("editor", "GET", &all.path("bills"), GONE);
    all.site.host = all.site.app.serve();
    assert_eq!(kinds.map(|kind| all.seen(kind)), before);
    // In each version the remark says who owned the practice then.
    let rest = "editor=phone nobody=client,practice,total";
    assert_eq!(all.parts(&all.bill), [format!("1 {rest} owner=address,remark"), format!("2 bob=address,remark {rest}")]);
    let diary = format!("diary/{}", all.diary);
    assert_eq!(all.parts(&all.diary), [format!("1 {diary}=practice,text")]);
    assert_eq!(all.parts(&all.opinion), ["1 nobody=diary,text"]);
    // What has the same answer as before was not touched, and neither was who it was about then.
    assert_eq!(all.parts("main"), ["1 nobody=name owner=phone", "2 bob=phone nobody=name"]);
    assert_eq!(all.parts(&all.note), ["1 client/A=client,text"]);
    let (ok, _, err) = all.site.app.told(all.site.app.kit("migrate").arg("--about"), None);
    assert!(!ok && err.starts_with("P462 · Nothing was changed."), "{err}");
    assert_eq!(all.site.app.ok(all.site.app.kit("audit").args(["--deep", "--json"]), None)["ok"], true);
    // A request from before is refused, because its digest had other salts. It has no second effect.
    let again = json!({"id":"diary","value":{"practice":"main","text":"Dear diary"}});
    all.site.denied("editor", "POST", "/diaries", again);
    assert_eq!(all.keys("editor", "/diaries?within=main").len(), 1);
    all.site.opened(&["erase", "diary", &all.diary]);
    assert_eq!((all.seen("diaries"), all.seen("opinions").is_some()), (None, true));

    // Now nothing in a version says who owned the practice, so an answer that comes back means whoever
    // owns it today.
    let about = |all: &Practice| all.site.app.told(all.site.app.kit("migrate").arg("--about"), None);
    let two = |own: &str| ["1", "2"].map(|version| format!("{version} {own}"));
    projects::fill(&root, "access/bill", &["address.about=nobody", "remark.about=owner"]);
    let (ok, out, err) = about(&all);
    assert!(ok, "{out} {err}");
    assert_eq!(all.parts(&all.bill), two("editor=phone,remark nobody=address,client,practice,total"));
    projects::fill(&root, "access/bill", &["remark.about=above"]);
    // If somebody has taken the owner out of the table, that is no erasure, and nothing goes.
    let frames = "SELECT string_agg(md5(frame), '' ORDER BY request_id) FROM $S.ledger";
    let was: String = all.site.app.space.one(frames);
    all.run("CREATE TABLE $S_kept AS SELECT * FROM $S.grants WHERE role = 3 AND parent = ''; DELETE FROM $S.grants WHERE role = 3 AND parent = ''");
    let (ok, _, err) = about(&all);
    assert!(!ok && err.starts_with("P405 · Nothing was changed.") && err.contains("grants WHERE entity_key='\\x") && err.contains("AND role=3"), "{err}");
    assert_eq!(all.site.app.space.one::<String>(frames), was);
    all.run("INSERT INTO $S.grants SELECT * FROM $S_kept; DROP TABLE $S_kept");
    let (ok, out, err) = about(&all);
    assert!(ok, "{out} {err}");
    assert_eq!(all.parts(&all.bill), two("bob=remark editor=phone nobody=address,client,practice,total"));
}
