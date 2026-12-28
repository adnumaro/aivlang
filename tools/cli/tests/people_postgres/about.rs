//! Whom each field is about: whose key goes over it, what is left of a record when somebody is
//! erased, and what happens if the owner, the client or the answer of a form is another one. The
//! project is `fixtures/practice`, where every answer stands for a record and for a field. No command
//! erases anybody yet, so `opened.escript` writes the row that says so.
use super::keys::renew;
use super::kinds::Site;
use crate::projects;
use serde_json::{Value, json};
use std::fs;

const GONE: Value = Value::Null;

/// The practice of `owner`, with a bill of `editor` for the client A, another one for B, notes about
/// both clients, a diary of `editor` and what the owner thinks of it.
struct Practice {
    site: Site,
    a: String,
    b: String,
    bill: String,
    other: String,
    note: String,
    diary: String,
    opinion: String,
}

fn practice(people: &[&str]) -> Practice {
    let site = Site::new("practice", json!({"name":"Main","phone":"111"}), people, |_| {});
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
    fn path(&self, kind: &str) -> String {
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
    fn seen(&self, kind: &str) -> Option<Value> {
        self.site.read("editor", &self.path(kind))
    }

    fn keys(&self, name: &str, list: &str) -> Vec<String> {
        let answer = self.site.ask(name, "GET", list, &GONE).1;
        answer["items"].as_array().expect(list).iter().map(|one| one["key"].as_str().unwrap().to_owned()).collect()
    }

    /// Whose key lies over which fields, for the versions of one record. In the head the parts stand
    /// in the order of the numbers of their holders, which are random, and here by their names.
    fn parts(&self, key: &str) -> Vec<String> {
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

    fn run(&mut self, sql: &str) {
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
    assert_eq!(all.keys("editor", "/clients?within=main"), [all.b.as_str()]);
    let mut left = whole.clone();
    left["address"] = GONE;
    assert_eq!(all.seen("bills"), Some(left.clone()));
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
    let (put, again) = (body("put"), body("again"));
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
    assert_eq!(of, ["client/A=address", "client/B=address", "client/A=address", "client/B=address"]);
    // A note is about its client as a whole, so it never gets another one.
    let note = json!({"id":"note2","version":1,"value":{"client":all.b,"text":"Allergic"}});
    all.site.denied("editor", "PUT", &all.path("notes"), note);
    // The same request again has the same answer, and nothing happens twice.
    assert_eq!(put("new", 3, &all.b, json!("Street d")), json!("Street d"));
    assert_eq!(all.parts(&all.bill).len(), 4);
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
    let kinds = ["clients", "bills", "notes", "diaries", "opinions"];
    let before = kinds.map(|kind| all.seen(kind));
    let root = all.site.app.project().to_owned();
    // The remark is about whoever owns the bill, the address is about nobody, a diary stands for a
    // person of its own, and the opinions stay.
    projects::fill(&root, "access/bill", &["remark.about=owner", "address.about=nobody"]);
    projects::fill(&root, "access/diary", &["about.whom=itself"]);
    projects::fill(&root, "access/opinion", &["about.whom=nobody"]);
    let state = "SELECT string_agg(md5(frame::text || revision), '' ORDER BY request_id) || (SELECT grant_epoch || grant_digest FROM $S.contract) FROM $S.ledger";
    let was: String = all.site.app.space.one(state);
    let grants = |all: &Practice, expect: &str| all.site.app.told(all.site.app.kit("grants").args(["--expect", expect]), None);
    let (ok, _, err) = grants(&all, "1");
    let why = "P460 · Nothing was activated. The namespace has ";
    assert!(!ok && err.starts_with(why) && err.contains("another answer to whom it is about: ") && err.contains("aivk migrate PROJECT --postgres "), "{err}");
    let (ok, _, foresees) = all.site.app.told(&mut all.site.app.kit("grants"), None);
    assert!(!ok && foresees == err);
    assert_eq!(all.site.app.space.one::<String>(state), was);
    assert_eq!(kinds.map(|kind| all.seen(kind)), before, "the service goes on");

    let done = all.site.app.ok(all.site.app.kit("migrate").arg("--about"), None);
    assert_eq!((&done["rows"], &done["epoch"], &done["enabled"]), (&json!(4), &json!(2), &json!(false)));
    // Nobody gets anything until the operator has activated the forms, and the old program never again.
    all.site.denied("editor", "GET", &all.path("bills"), GONE);
    let (ok, out, err) = grants(&all, "2");
    assert!(ok, "{out} {err}");
    all.site.denied("editor", "GET", &all.path("bills"), GONE);
    all.site.host = all.site.app.serve();
    assert_eq!(kinds.map(|kind| all.seen(kind)), before);
    assert_eq!(all.parts(&all.bill), ["1 editor=phone,remark nobody=address,client,practice,total"]);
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

    // Back to the first answers. In the first version somebody else owned the practice, and a name of
    // theirs says so: what gets this answer again goes to them there, and to bob in the second one.
    projects::fill(&root, "access/bill", &["remark.about=above"]);
    let (ok, out, err) = all.site.app.told(all.site.app.kit("migrate").arg("--about"), None);
    assert!(ok, "{out} {err}");
    assert_eq!(all.parts(&all.bill), ["1 bob=remark editor=phone nobody=address,client,practice,total"]);
}
