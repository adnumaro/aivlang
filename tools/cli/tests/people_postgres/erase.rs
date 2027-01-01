//! `aivk people erase` on a deployed service with invented people: closing somebody, taking them back,
//! and the end. What is left of somebody is looked for in every answer, in the tables opened with the
//! keys of the service, in a dump and in the files of the database.
use super::about::{Practice, practice, practice_with};
use super::keys::{WAIT, between, renew};
use super::kinds::Site;
use super::pages::get;
use super::persons::KEPT;
use super::service::token;
use crate::projects;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

const GONE: Value = Value::Null;
const FORM: &str = "Content-Type: application/x-www-form-urlencoded\r\nSec-Fetch-Site: same-origin\r\n";

impl Site {
    /// `aivk people erase` with these words before the project and these after it.
    fn erasing(&self, first: &[&str], more: &[&str]) -> Command {
        let mut command = self.app.command(&[&["people", "erase"], first].concat());
        command.args(more);
        command
    }

    fn erase(&self, first: &[&str], more: &[&str]) -> Result<String, String> {
        let (ok, out, err) = self.app.told(&mut self.erasing(first, more), None);
        if ok { Ok(out) } else { Err(err + &out) }
    }

    /// Read what it takes, and begin with the digest of that. The answer is what there was to read.
    fn close(&self, whom: &str) -> String {
        let says = self.erase(&[whom], &[]).unwrap();
        let digest = says.trim_end().rsplit(' ').next().unwrap();
        let done: Value = serde_json::from_str(&self.erase(&[whom], &["--expect", digest]).unwrap()).unwrap();
        assert_eq!((&done["ok"], &done["closed"]), (&json!(true), &json!(whom)));
        says
    }

    fn undo(&self, whom: &str, more: &[&str]) -> Result<Value, String> {
        self.erase(&[whom], &[&["--undo"], more].concat()).map(|out| serde_json::from_str(&out).unwrap())
    }

    /// The list that lies beside the backups.
    fn list(&self) -> PathBuf {
        self.app.project().join("erased.txt")
    }

    fn due(&self) -> Result<Value, String> {
        self.erase(&["--due"], &["--list", self.list().to_str().unwrap()]).map(|out| serde_json::from_str(&out).unwrap())
    }

    /// After a restore: whom the command would erase again, and then that.
    fn again(&self) -> (String, Result<Value, String>) {
        let list = self.list();
        let from = ["--from", list.to_str().unwrap()];
        let says = self.erase(&from, &[]).unwrap();
        let digest = says.trim_end().rsplit(' ').next().unwrap();
        let done = self.erase(&from, &["--expect", digest]).map(|out| serde_json::from_str(&out).unwrap());
        (says, done)
    }

    /// From now on an erasure can end at once, and nobody undoes it.
    fn at_once(&self) {
        projects::fill(self.app.project(), "people/service", &["erase_days=0"]);
    }

    /// Everything of it, also what comes after the statement that is the erasure.
    pub(super) fn gone(&self, whom: &str) -> Value {
        self.at_once();
        self.close(whom);
        self.due().unwrap()
    }

    fn audited(&self, more: &[&str]) -> Result<Value, String> {
        let (ok, out, err) = self.app.told(self.app.kit("audit").args(["--deep", "--json"]).args(more), None);
        if ok { Ok(serde_json::from_str(&out).unwrap()) } else { Err(err) }
    }

    fn people(&self) -> Vec<Value> {
        let (ok, out, err) = self.app.told(&mut self.app.command(&["people", "list"]), None);
        assert!(ok, "{err}");
        let mut all: Vec<Value> = out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        all.sort_by_key(Value::to_string);
        all
    }
}

impl Practice {
    /// Everything that this person gets: each record, each list, who has a role, and both pages.
    fn everything(&self, name: &str) -> Vec<Value> {
        let kinds = ["clients", "bills", "notes", "diaries", "opinions"].map(|kind| self.path(kind));
        let lists = ["/practices", "/clients?within=main", "/bills?within=main", "/diaries?within=main", "/practices/main", "/practices/main/people"].map(str::to_owned);
        let below = [format!("/notes?within={}", self.a), format!("/opinions?within={}", self.diary)];
        let asked = kinds.iter().chain(&lists).chain(&below).map(|path| {
            let (code, answer) = self.site.ask(name, "GET", path, &GONE);
            json!([path, code, answer])
        });
        let pages = ["/".to_owned(), format!("/bill/{}/", self.bill)].map(|path| json!(get(self.site.host.address(), name, &path)));
        asked.chain(pages).collect()
    }

    /// In how many files of the database these bytes stand.
    fn files(&mut self, hex: &str) -> i64 {
        self.run("CHECKPOINT");
        let folder = "'base/' || (SELECT oid FROM pg_database WHERE datname = current_database())";
        self.site.app.space.one(&format!(
            "SELECT count(*) FROM pg_ls_dir({folder}) AS f WHERE f ~ '^[0-9]' AND position('\\x{hex}'::bytea IN pg_read_binary_file({folder} || '/' || f, true)) > 0"
        ))
    }

    fn put(&self, name: &str, id: &str, change: impl FnOnce(&mut Value)) -> (u16, Value) {
        let (code, now) = self.site.ask(name, "GET", &self.path("bills"), &GONE);
        assert_eq!(code, 200, "{name} {now}");
        let mut value = now["value"].clone();
        change(&mut value);
        self.site.ask(name, "PUT", &self.path("bills"), &json!({"id":id,"version":now["version"],"value":value}))
    }
}

/// An answer without what the people who are closed add to its numbers.
fn unmarked(answer: Value) -> Value {
    match answer {
        Value::Array(all) => all.into_iter().map(unmarked).collect(),
        Value::Object(all) => all.into_iter().map(|(name, own)| match own.as_i64() {
            Some(number) if name == "version" => (name, json!(number % 1_000_000_000)),
            _ => (name, unmarked(own)),
        }).collect(),
        one => one,
    }
}

fn hexed(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// Before, closed, and back again: what everybody gets, the tokens, a browser, the name, and what the
/// operator reads before anything changes.
#[test]
fn whoever_is_closed_is_nobody_until_somebody_takes_them_back() {
    let mut all = practice(&["bob"]);
    let readers = ["owner", "member", "editor", "bob"];
    let before = readers.map(|name| all.everything(name));
    let url = all.site.host.address().to_owned();
    let (code, head, _) = projects::ask(&url, "", "POST", "/aiv/session", FORM, &format!("Back=%2F&token={}", token("editor")));
    assert_eq!(code, 303);
    let set = head.lines().find_map(|line| line.strip_prefix("Set-Cookie: ")).unwrap();
    let cookie = format!("Cookie: {}\r\n", set.split(';').next().unwrap());
    let browser = |_: &Practice| projects::page(&url, "", "/", &cookie).2;
    assert!(browser(&all).contains("phone 222"));
    all.site.app.keep();

    // The command alone changes nothing. It says what goes and what stays, with numbers.
    let says = all.site.erase(&["editor"], &[]).unwrap();
    for line in [
        "An erasure of editor takes:\n",
        "  bill · phone in 2 records, in 2 versions. address, client, practice, remark and total stay\n",
        "  diary · 1 whole record, in 1 version\n",
        "  opinion · 1 whole record, in 1 version\n",
        "  their name, 1 token and 1 role on records of others\n",
        "  bill · 2 records. Nobody can change them any more, because only their owner does, and no command gives them another one\n",
        "No erasure reaches:\n",
        "  a copy of phone of a bill in diary.text, if diary.copy has written one\n",
        "Nobody has said how long the backups live: write backup_days under [postgres] in aiv.toml",
        "Nothing has changed yet. To begin: aivk people erase editor PROJECT --postgres ",
    ] {
        assert!(says.contains(line), "{line} {says}");
    }
    let wrong = all.site.erase(&["editor"], &["--expect", &"0".repeat(64)]).unwrap_err();
    assert!(wrong.starts_with("P465 · Nothing was changed."), "{wrong}");
    for (whom, code) in [("carol", "P430"), ("bill=main", "P430"), ("client=none", "P430"), ("none=x", "P430"), ("not a name", "P430")] {
        let why = all.site.erase(&[whom], &[]).unwrap_err();
        assert!(why.starts_with(code), "{whom} {why}");
    }
    for table in KEPT {
        assert_eq!(all.site.app.changed(table), 0, "{table}");
    }
    // One more diary of theirs and another total in a bill change numbers, and nobody has to read all of it again
    // for that. A practice that would be without an owner is something new, which the operator has not read.
    let digest = |says: &str| says.trim_end().rsplit(' ').next().unwrap().to_owned();
    all.site.done("editor", "POST", "/diaries", json!({"id":"late","value":{"practice":"main","text":"Late"}}));
    assert_eq!(all.put("editor", "total", |value| value["total"] = json!(6)).0, 200);
    let more = all.site.erase(&["editor"], &[]).unwrap();
    assert!(more.contains("  diary · 2 whole records, in 2 versions\n") && more.contains("phone in 2 records, in 3 versions.") && digest(&more) == digest(&says), "{more}");
    all.site.app.ok(&mut all.site.app.command(&["people", "own", "editor", "practice=second"]), None);
    let why = all.site.erase(&["editor"], &["--expect", &digest(&says)]).unwrap_err();
    assert!(why.starts_with("P465 · Nothing was changed.") && all.site.ask("editor", "GET", "/practices/main", &GONE).0 == 200, "{why}");
    let before = readers.map(|name| if name == "bob" { before[3].clone() } else { all.everything(name) });
    all.site.app.space.run("DROP SCHEMA kept_$S CASCADE");
    all.site.app.keep();

    let says = all.site.close("editor");
    assert!(says.contains("  practice · 1 record. aivk people own gives each one a new one, and until then nobody can change it, because only its owner does\n"), "{says}");
    // One row changes. No record, no version and no role does, and the tokens and the session are gone.
    for table in KEPT {
        assert_eq!(all.site.app.changed(table), i64::from(table == "keys"), "{table}");
    }
    let count = "SELECT (SELECT count(*) FROM $S.tokens) * 100 + (SELECT count(*) FROM $S.sessions) * 10 + (SELECT count(*) FROM $S.grants g JOIN kept_$S.grants USING (entity_key, person))";
    let roles: i64 = all.site.app.space.one("SELECT count(*) FROM kept_$S.grants");
    assert_eq!(all.site.app.space.one::<i64>(count), 300 + roles);
    // Whoever is closed is nobody, with a token and in the browser.
    let nobody = |all: &Practice, name: &str| all.everything(name).into_iter().map(|own| own.as_array().unwrap()[..].last().cloned().unwrap()).collect::<Vec<_>>();
    let known = nobody(&all, "nobody");
    assert_eq!(nobody(&all, "editor"), known);
    assert!(!browser(&all).contains("phone") && all.site.ask("editor", "GET", "/diaries", &GONE).0 == 403);
    // Others get the bill without the phone, and neither the diary nor what somebody thinks of it.
    let owner = |all: &Practice, kind: &str| all.site.read("owner", &all.path(kind));
    assert_eq!(owner(&all, "bills").unwrap(), json!({"address":"Street a","client":all.a,"phone":null,"practice":"main","total":6}));
    assert_eq!((owner(&all, "diaries"), owner(&all, "opinions")), (None, None));
    let main = all.site.page("owner", "/");
    assert!(main.contains("phone nothing, address Street a") && !main.contains("222"), "{main}");
    for (list, left) in [("/diaries?within=main", 0), ("/bills?within=main", 2), ("/practices/main/people", 2)] {
        assert_eq!(all.site.ask("owner", "GET", list, &GONE).1["items"].as_array().unwrap().len(), left, "{list}");
    }
    let audit = all.site.audited(&[]).unwrap();
    assert_eq!(audit["erasures"], json!({"closed":1,"overdue":0,"unfinished":0,"erased":0}));
    // A second time there is nobody with this name, and nothing is due.
    assert!(all.site.erase(&["editor"], &[]).unwrap_err().starts_with("P430 · Nothing was changed. Nobody here is called editor."));
    let due = all.site.due().unwrap();
    assert_eq!((&due["erased"], &due["listed"]), (&json!(0), &json!(0)));
    assert_eq!(fs::read_to_string(all.site.list()).unwrap(), "");

    // Back again: everything is as before, but for the token.
    let back = all.site.undo("editor", &[]).unwrap();
    assert_eq!((&back["back"], &back["roles"], back.get("over_since")), (&json!("editor"), &json!(1), None), "{back}");
    all.site.denied("editor", "GET", "/diaries?within=main", GONE);
    all.site.app.add("editor", "editor");
    assert_eq!(readers.map(|name| all.everything(name)), before);
    assert!(all.site.undo("editor", &[]).unwrap_err().starts_with("P430 · Nothing was changed. Nobody who is closed here was called editor."));

    // The name is free as soon as somebody is closed. Whoever gets it has nothing of the first one.
    all.site.close("editor");
    all.site.app.add("editor", "newcomer");
    assert_eq!(nobody(&all, "newcomer").iter().filter(|own| own.to_string().contains("222") || own.to_string().contains("Dear")).count(), 0);
    let (code, _) = all.site.ask("owner", "POST", "/practices/main/people", &json!({"person":"editor","role":"member"}));
    assert!(code == 200 && all.site.read("newcomer", "/practices/main").is_some() && all.site.read("newcomer", &all.path("diaries")).is_none());
    let people = all.site.people();
    let closed = people.iter().find(|one| one.get("closed_until").is_some()).unwrap();
    assert_eq!((&closed["person"], &closed["records"], &closed["tokens"]), (&json!("editor"), &json!(5), &json!(0)), "{people:?}");
    let why = all.site.undo("editor", &[]).unwrap_err();
    assert!(why.starts_with("P430 · Nothing was changed. Somebody else here is called editor by now.") && why.contains("--undo --name NEW"), "{why}");
    assert_eq!(all.site.undo("editor", &["--name", "editor.gil"]).unwrap()["back"], "editor.gil");
    all.site.app.add("editor.gil", "editor");
    assert_eq!(all.everything("editor")[..5], before[2][..5]);
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"]["closed"], 0);
    all.site.app.space.run("DROP SCHEMA kept_$S CASCADE");
}

/// Two people had the same name, one after the other. Whoever types it means the one who has it now, and reads
/// before that who else had it. If both are closed the operator says which one by the number. An owner takes the
/// role of the first one away meanwhile, and nobody is called so, so it is there again with that person.
#[test]
fn two_people_who_had_the_same_name_are_told_apart() {
    let site = practice(&["carol"]).site;
    let share = |role: &str| site.ask("owner", "POST", "/practices/main/people", &json!({"person":"carol","role":role})).0;
    assert_eq!(share("member"), 200);
    let number = |text: &str| text.split([' ', '.']).filter(|word| word.len() == 34 && word.starts_with("02")).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(number(&site.close("carol")).len(), 0);
    assert_eq!(share("none"), 200);
    site.app.add("carol", "second");
    let says = site.close("carol");
    let first = number(&says);
    let other = format!("Somebody else who was called carol is closed until {} UTC, with the number {}. This is about whoever has the name now\nAn erasure of carol takes:\n",
        &site.people().iter().find_map(|one| Some(one["closed_until"].as_str()?.replace('T', " "))).unwrap()[..16], first[0]);
    assert!(first.len() == 1 && says.starts_with(&other) && says.contains("  their name, 1 token and 0 roles on records of others\n"), "{other} {says}");
    let why = site.undo("carol", &[]).unwrap_err();
    assert!(why.starts_with("P430 · Nothing was changed. Several people who are closed were called carol."), "{why}");
    let numbers = number(&why);
    assert!(numbers.len() == 2 && numbers.contains(&first[0]), "{why}");
    let back = site.undo(&first[0], &[]).unwrap();
    assert_eq!((&back["back"], &back["roles"]), (&json!("carol"), &json!(1)));
    assert!(back["note"].as_str().unwrap().contains("1 role on records of others is in force again. If an owner took one away meanwhile, it is back too"), "{back}");
    let second = numbers.iter().find(|one| **one != first[0]).unwrap();
    let why = site.undo(second, &[]).unwrap_err();
    assert!(why.contains("Somebody else here is called carol by now"), "{why}");
}

/// The practice had another owner before Bob, and the editor has run an operation on the diary of Bob. The review
/// counts what goes and not what is of the same kind: both records stay with Bob.
#[test]
fn a_record_that_passed_to_somebody_else_is_no_whole_record_of_theirs() {
    let all = practice_with(&["bob"], |root| projects::fill(root, "access/practice", &["about.whom=owner"]));
    assert_eq!(all.site.ask("owner", "POST", "/practices/main/people", &json!({"person":"bob","role":"editor"})).0, 200);
    let diary = format!("/diaries/{}", all.site.done("bob", "POST", "/diaries", json!({"id":"bobs","value":{"practice":"main","text":"Bob writes"}})));
    all.site.done("editor", "POST", &format!("{diary}/copy"), json!({"id":"copy","version":1,"input":{"bill":all.bill}}));
    all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
    let says = all.site.close("owner");
    assert!(says.contains("  practice · name, phone in 1 record, in 1 version. Somebody else has the rest by now, and it stays\n") && !says.contains("whole record"), "{says}");
    assert!(!says.contains("It leaves without an owner:"), "{says}");
    let says = all.site.close("editor");
    assert!(says.contains("  diary · 1 whole record, in 1 version\n  diary · nothing that anybody reads, but a piece without a field in 1 version\n"), "{says}");
    all.site.at_once();
    for whom in ["owner", "editor"] {
        all.site.undo(whom, &[]).unwrap();
        all.site.close(whom);
    }
    assert_eq!(all.site.due().unwrap()["erased"], 2);
    assert_eq!(all.site.read("bob", "/practices/main"), Some(json!({"name":"Main","phone":"111"})));
    assert_eq!(all.site.read("bob", &diary).unwrap()["text"], "222, Street a, Pays late");
    assert_eq!(all.site.read("bob", &all.path("diaries")), None);
}

/// Others change a bill while its client and the owner of the practice are closed. Nobody writes about
/// the two, and when they are back nothing of them is missing.
#[test]
fn what_others_change_keeps_what_is_about_somebody_who_is_closed() {
    let all = practice(&["bob"]);
    let client = format!("client={}", all.a);
    assert!(all.site.close(&client).contains("  bill · address in 1 record, in 1 version. client, phone, practice, remark and total stay\n  client · 1 whole record, in 1 version\n  note · 1 whole record, in 1 version\n"));
    all.site.close("owner");
    let whole = json!({"address":"Street a","client":all.a,"phone":"222","practice":"main","remark":"Pays late","total":5});
    let mut left = whole.clone();
    (left["address"], left["remark"]) = (GONE, GONE);
    assert_eq!((all.seen("bills"), all.seen("clients"), all.seen("notes")), (Some(left.clone()), None, None));

    // Nobody says anything about them now, not in a change, an operation or a new record.
    for (field, text) in [("address", "Elsewhere 1"), ("remark", "Pays never")] {
        assert_eq!(all.put("editor", field, |value| value[field] = json!(text)).0, 403, "{field}");
    }
    let bill = |remark: Value, client: &str| json!({"practice":"main","client":client,"total":1,"phone":"3","address":null,"remark":remark});
    all.site.denied("editor", "POST", "/bills", json!({"id":"new","value":bill(json!("Late"), &all.b)}));
    all.site.denied("editor", "POST", "/bills", json!({"id":"about","value":bill(GONE, &all.a)}));
    all.site.denied("editor", "POST", "/notes", json!({"id":"note","value":{"client":all.a,"text":"Late"}}));
    all.site.done("editor", "POST", "/bills", json!({"id":"other","value":bill(GONE, &all.b)}));
    let copy = json!({"id":"copy","version":1,"input":{"bill":all.bill}});
    all.site.done("editor", "POST", &format!("{}/copy", all.path("diaries")), copy);
    assert_eq!(all.seen("diaries").unwrap()["text"], "222, nothing, nothing");

    // Two changes of somebody else go on as ever, and the host carries over what they do not see.
    for total in [6, 7] {
        assert_eq!(all.put("editor", &format!("total{total}"), |value| value["total"] = json!(total)).0, 200);
        left["total"] = json!(total);
        assert_eq!(all.seen("bills"), Some(left.clone()));
    }
    let rest = "client/A=address editor=phone nobody=client,practice,total owner=remark";
    assert_eq!(all.parts(&all.bill), ["1", "2", "3"].map(|version| format!("{version} {rest}")));

    // The practice gets another owner meanwhile. The phone of the one who is closed is not handed over.
    let own = all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
    assert_eq!((&own["new"], own.get("version")), (&json!(false), None), "{own}");
    assert_eq!(all.site.read("bob", "/practices/main"), Some(json!({"name":"Main","phone":null})));
    // Now a remark would be about Bob, and nobody has to wait for that. Without one the old remark stays.
    assert_eq!(all.put("editor", "total8", |value| value["total"] = json!(8)).0, 200);
    assert!(all.parts(&all.bill)[3].ends_with("owner=remark"));

    // Both are back. Nothing is missing in the bill, and the practice has the phone of its former owner.
    all.site.undo("owner", &[]).unwrap();
    assert_eq!(all.site.undo(&client, &[]).unwrap()["back"], client);
    let mut now = whole.clone();
    now["total"] = json!(8);
    assert_eq!(all.seen("bills"), Some(now));
    assert!(all.seen("clients").is_some() && all.seen("notes").is_some());
    assert_eq!(all.site.read("bob", "/practices/main"), Some(json!({"name":"Main","phone":"111"})));
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"]["closed"], 0);
}

/// Somebody has a bill open in a form: since before its client was closed, since then, and since a colleague
/// has changed it after that. Then the client is back. Whatever comes in, nobody stores nothing over a
/// value. Once the colleague changes what they read, and once a remark that they do not read.
#[test]
fn no_form_that_somebody_has_open_loses_a_value() {
    for (reader, colleague, field, seen) in [("editor", "bob", "total", true), ("bob", "editor", "remark", false)] {
        let all = practice_with(&["bob"], |root| projects::fill(root, "access/bill", &["write.by=editor"]));
        assert_eq!(all.site.ask("owner", "POST", "/practices/main/people", &json!({"person":"bob","role":"editor"})).0, 200);
        let client = format!("client={}", all.a);
        let open = || all.site.ask(reader, "GET", &all.path("bills"), &GONE).1;
        let mut whole = all.seen("bills").unwrap();
        whole[field] = if field == "total" { json!(6) } else { json!("Pays") };
        let mut forms = vec![open()];
        all.site.close(&client);
        forms.push(open());
        assert_eq!(all.put(colleague, "theirs", |value| value[field] = whole[field].clone()).0, 200);
        forms.push(open());
        all.site.undo(&client, &[]).unwrap();
        for (at, form) in forms.iter().enumerate() {
            let mut value = form["value"].clone();
            value["phone"] = json!(format!("33{at}"));
            let (code, answer) = all.site.ask(reader, "PUT", &all.path("bills"), &json!({"id":format!("late{at}"),"version":form["version"],"value":value}));
            // The first form still has every value. It is out of date only if they can see the change.
            let taken = at == 0 && !seen;
            assert_eq!(code == 200, taken, "{reader} {at} {code} {answer}");
            if taken {
                whole["phone"] = json!("330");
            }
            assert_eq!(all.seen("bills"), Some(whole.clone()), "{reader} {at}");
        }
        // Whoever opens it now has everything, and can take the address away.
        let mut value = open()["value"].clone();
        value["address"] = GONE;
        assert_eq!(all.site.ask(reader, "PUT", &all.path("bills"), &json!({"id":"now","version":open()["version"],"value":value})).0, 200);
        assert_eq!(all.seen("bills").unwrap()["address"], GONE);
    }
}

/// Two people are in a bill, and somebody has read it while the client was closed. By now the client is back and
/// the owner of the practice is closed, from before that or since then. So the bill still lacks a field, and it
/// is another one: the form of before does not store its empty address over the one that is there again.
#[test]
fn a_form_is_out_of_date_if_somebody_else_is_closed_by_now() {
    for before in [true, false] {
        let all = practice(&[]);
        let client = format!("client={}", all.a);
        if before {
            all.site.close("owner");
        }
        all.site.close(&client);
        let form = all.site.ask("editor", "GET", &all.path("bills"), &GONE).1;
        all.site.undo(&client, &[]).unwrap();
        if !before {
            all.site.close("owner");
        }
        let mut value = form["value"].clone();
        (value["total"], value["remark"]) = (json!(9), GONE);
        let (code, answer) = all.site.ask("editor", "PUT", &all.path("bills"), &json!({"id":"late","version":form["version"],"value":value}));
        let now = all.seen("bills").unwrap();
        assert_eq!((code, &now["address"], &now["remark"], &now["total"]), (403, &json!("Street a"), &GONE, &json!(5)), "{before} {answer}");
    }
}

/// While somebody is closed, a record has another number for whoever would read a field about them, and for
/// nobody else. A list has the same number as the record, and a receipt the next one, each time. What comes on
/// top is a multiple of 1,000,000,000 that every client can read, and another one after each closing.
#[test]
fn a_number_says_that_a_field_is_missing_to_whoever_reads_it() {
    let all = practice(&[]);
    let numbers = |name: &str| {
        let own = all.site.ask(name, "GET", &all.path("bills"), &GONE).1["version"].as_i64().unwrap();
        let list = all.site.ask(name, "GET", "/bills?within=main", &GONE).1;
        let listed = list["items"].as_array().unwrap().iter().find(|one| one["key"] == all.bill.as_str()).unwrap()["version"].clone();
        assert_eq!(listed, own, "{name}");
        own
    };
    let client = format!("client={}", all.a);
    assert_eq!(["owner", "editor", "member"].map(numbers), [1, 1, 1]);
    let away = || {
        all.site.close(&client);
        let more = numbers("owner") / 1_000_000_000 * 1_000_000_000;
        assert!(more > 0 && more < 1 << 53, "{more}");
        more
    };
    let more = away();
    let send = || {
        let value = json!({"practice":"main","client":all.a,"total":6,"phone":"222","address":null,"remark":"Pays late"});
        all.site.ask("editor", "PUT", &all.path("bills"), &json!({"id":"now","version":1 + more,"value":value}))
    };
    assert_eq!(["owner", "editor", "member"].map(numbers), [1 + more; 3]);
    let first = send();
    assert_eq!((first.0, &first.1["version"]), (200, &json!(2 + more)), "{}", first.1);
    assert_eq!(["owner", "editor", "member"].map(numbers), [2 + more; 3]);
    assert_eq!(send(), first);
    all.site.undo(&client, &[]).unwrap();
    // The receipt is still the one of that time, so its number is out of date.
    assert_eq!((["owner", "editor", "member"].map(numbers), send()), ([2; 3], first));
    assert_ne!(away(), more);
    all.site.undo(&client, &[]).unwrap();
    // Only whoever owns the bill reads the remark, which is about the owner of the practice.
    all.site.close("owner");
    assert_eq!((numbers("editor") % 1_000_000_000, numbers("editor") > 2, numbers("member")), (2, true, 2));
}

/// Two things end what the host carries over: a new value that is about somebody else by now, and a bill
/// that names another client.
#[test]
fn what_is_carried_over_ends_with_a_new_value_or_another_client() {
    let all = practice(&["bob"]);
    all.site.close("owner");
    all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
    assert_eq!(all.put("editor", "remark", |value| value["remark"] = json!("New")).0, 200);
    assert!(all.parts(&all.bill)[1].starts_with("2 bob=remark client/A=address "), "{:?}", all.parts(&all.bill));
    all.site.close(&format!("client={}", all.a));
    // The address of A does not become the one of B, now or when A is back.
    assert_eq!(all.put("editor", "moved", |value| (value["client"], value["address"]) = (json!(all.b), json!("Street b"))).0, 200);
    all.site.undo(&format!("client={}", all.a), &[]).unwrap();
    assert_eq!(all.seen("bills").unwrap()["address"], "Street b");
    assert!(all.parts(&all.bill)[2].contains("client/B=address"), "{:?}", all.parts(&all.bill));
    // The first version is still the one of both.
    assert!(all.parts(&all.bill)[0].contains("client/A=address") && all.parts(&all.bill)[0].ends_with("owner=remark"));
}

/// A wiki whose pages are about its owner as a whole. The name of a page in its address stays taken while
/// they are closed, leads there again if they are back, and is free once they are erased.
#[test]
fn the_address_of_a_page_goes_with_it() {
    let site = Site::new("wiki", json!({"name":"Notes"}), &["bob"], |root| projects::fill(root, "access/article", &["about.whom=above"]));
    let write = |page: &str| site.act("editor", "/", "write", &[("name", page), ("text", "Hello")]);
    let finds = || get(site.host.address(), "editor", "/wiki/start/").0;
    let own = |name: &str| site.app.ok(&mut site.app.command(&["people", "own", name, "wiki=main"]), None);
    assert_eq!(write("start"), (303, "/wiki/start/".into()));
    site.close("owner");
    assert_eq!((finds(), write("other").0), (404, 403));
    own("bob");
    let (code, main) = write("start");
    assert!(code == 422 && main.contains("Another page has this word."), "{code} {main}");
    assert!(site.audited(&[]).is_ok());
    site.undo("owner", &[]).unwrap();
    assert_eq!(finds(), 200);
    site.gone("owner");
    assert_eq!(finds(), 404);
    assert!(site.audited(&[]).is_ok());
    assert_eq!((write("start"), finds()), ((303, "/wiki/start/".into()), 200));
}

/// What is left of somebody with an unusual name and unusual values: in no answer, in no table that opens
/// with all keys of the service, in no dump. The rows with their key are gone from the files too.
#[test]
fn the_end_leaves_nothing_of_somebody() {
    let mut all = practice(&["zenobia.quill"]);
    let name = "zenobia.quill";
    let share = json!({"person":name,"role":"editor"});
    assert_eq!(all.site.ask("owner", "POST", "/practices/main/people", &share).0, 200);
    let make = |path: &str, id: &str, value: Value| all.site.done(name, "POST", path, json!({"id":id,"value":value}));
    let bill = make("/bills", "one", json!({"practice":"main","client":all.b,"total":5,"phone":"quince 600","address":"Marrow Lane 9","remark":"Pays late"}));
    let diary = make("/diaries", "one", json!({"practice":"main","text":"walnut dusk"}));
    // They also change a note about somebody else, which stays.
    all.site.done(name, "PUT", &all.path("notes"), json!({"id":"theirs","version":1,"value":{"client":all.a,"text":"Allergic to nuts"}}));
    let client = format!("client={}", all.b);
    let old = ["zenobia.quill", "quince 600", "walnut dusk", "Marrow Lane 9", "Client b"];
    let found = |site: &Site| {
        let all = site.opened(&[]);
        old.map(|text| all.contains(&hexed(text)))
    };
    assert_eq!(found(&all.site), [true; 5]);
    let person: Vec<u8> = all.site.app.space.one("SELECT person FROM $S.grants WHERE role = 2 ORDER BY seq DESC LIMIT 1");
    let number = |all: &mut Practice| all.site.app.space.one::<String>(&format!(
        "SELECT concat_ws(' ', {}, (SELECT count(*) FROM $S.grant_history WHERE '\\x{1}' IN (person, actor)), (SELECT count(*) FROM $S.grant_history WHERE '\\x{2}' IN (person, actor)))",
        ["tokens", "grants", "people"].map(|table| format!("(SELECT count(*) FROM $S.{table} WHERE person = '\\x{}')", person.iter().map(|b| format!("{b:02x}")).collect::<String>())).join(", "),
        person.iter().map(|b| format!("{b:02x}")).collect::<String>(), "00".repeat(16)
    ));
    assert_eq!(number(&mut all), "1 3 2 3 0");
    let others: String = all.site.opened(&["parts"]).lines().filter(|line| !line.contains(name) && !line.contains(&all.b)).map(|line| format!("{line}\n")).collect();
    let seen = ["owner", "editor", "member"].map(|reader| all.everything(reader));
    // The rows of `keys` as they lie in the file now. They open everything of the two.
    let rows: Vec<String> = [person.iter().map(|b| format!("{b:02x}")).collect::<String>()].iter()
        .map(|number| all.site.app.space.one::<String>(&format!("SELECT encode(sealed, 'hex') FROM $S.keys WHERE holder = '\\x02{number}'"))).collect();
    let there = [all.files(&rows[0]), all.files(&hexed(name)), all.files(&hexed("walnut dusk"))];
    assert!(there[0] > 0 && there[1..] == [0, 0], "{there:?}");
    // PostgreSQL would keep rows in its statistics too, which no command takes out again.
    all.run("ANALYZE $S.keys");

    all.site.at_once();
    all.site.close(name);
    all.site.close(&client);
    assert!(all.files(&rows[0]) > 0, "the old row is still in the file");
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"], json!({"closed":0,"overdue":2,"unfinished":0,"erased":0}));
    for whom in [name, client.as_str()] {
        let why = all.site.undo(whom, &[]).unwrap_err();
        assert!(why.starts_with("P466 · Nothing was changed."), "{why}");
    }
    let done = all.site.due().unwrap();
    assert_eq!((&done["ok"], &done["erased"], &done["listed"]), (&json!(true), &json!(2), &json!(2)), "{done}");
    assert!(done["requests_waited_ms"].is_i64() && done["versions"].as_i64().unwrap() >= 4, "{done}");

    assert_eq!(found(&all.site), [false; 5]);
    assert_eq!(all.files(&rows[0]), 0);
    assert_eq!(all.site.app.space.one::<String>("SELECT coalesce(string_agg(attname, ' ' ORDER BY attname), '') FROM pg_stats WHERE schemaname = '$S' AND tablename = 'keys' AND attname IN ('sealed', 'name')"), "");
    assert_eq!(number(&mut all), "0 0 0 0 3");
    // No version names them, and what is about others opens with the same text under the same key.
    let parts = all.site.opened(&["parts"]);
    assert!(!parts.contains("erased") && !parts.contains(name), "{parts}");
    let rest = |all: &str, theirs: &[&String]| all.lines().filter(|line| !theirs.iter().any(|key| line.contains(*key))).map(|line| format!("{line}\n")).collect::<String>();
    let theirs = [&bill, &diary, &all.b, &all.other];
    assert_eq!(rest(&parts, &theirs), rest(&others, &theirs));
    assert_eq!(all.parts(&all.other), ["1 editor=phone nobody=address,client,practice,total owner=remark"]);
    let left = ["owner", "editor", "member"].map(|reader| all.everything(reader));
    for (before, after) in seen.iter().zip(&left) {
        // The bill and the note of others are the same for everybody, although the erased one has changed one.
        assert_eq!(before[1..3], after[1..3]);
        assert!(!json!(after).to_string().contains("quince") && !json!(after).to_string().contains("zenobia") && !json!(after).to_string().contains("Marrow"));
    }
    assert_eq!(all.site.read("owner", &format!("/bills/{bill}")), Some(json!({"address":null,"client":all.b,"phone":null,"practice":"main","total":5})));

    // The list has both, with the day and without a name, and so have the tables.
    let list = fs::read_to_string(all.site.list()).unwrap();
    assert!(list.lines().count() == 2 && !list.contains("zenobia") && list.lines().any(|line| line.starts_with("02")) && list.lines().any(|line| line.starts_with("03")), "{list}");
    let (ok, out, err) = all.site.app.told(&mut all.site.app.command(&["people", "erased"]), None);
    let sorted = |text: &str| { let mut lines: Vec<_> = text.lines().map(str::to_owned).collect(); lines.sort(); lines };
    assert!(ok && sorted(&out) == sorted(&list), "{out} {err}");
    let audit = all.site.audited(&["--erased", all.site.list().to_str().unwrap()]).unwrap();
    assert_eq!((&audit["erasures"], &audit["listed"]), (&json!({"closed":0,"overdue":0,"unfinished":0,"erased":2}), &json!(2)));
    // Nothing is due any more, nobody comes back, and somebody new with the name has nothing.
    assert_eq!(all.site.due().unwrap()["erased"], 0);
    assert!(all.site.undo(name, &[]).unwrap_err().starts_with("P430 · ") && all.site.undo(&client, &[]).unwrap_err().starts_with("P466 · "));
    assert!(all.site.erase(&[&client], &[]).unwrap_err().contains(" was erased on "));
    all.site.app.add(name, "newcomer");
    assert_eq!(all.site.read("newcomer", &format!("/bills/{bill}")), None);
}

/// Bills that are about the owner of the practice as a whole, and the practice too. Once the owner is erased none
/// of them comes back with empty fields: not after the walk, which leaves these fields about nobody, not after
/// other keys, which do the same, and not after both.
#[test]
fn a_record_that_went_with_somebody_stays_away() {
    for steps in [["due", "leaked"], ["leaked", "due"]] {
        let mut all = practice_with(&["bob"], |root| {
            projects::fill(root, "access/practice", &["about.whom=owner"]);
            projects::fill(root, "access/bill", &["address.about=nobody", "phone.about=nobody", "remark.about=nobody"]);
            projects::fill(root, "access/bill", &["about.whom=above"]);
        });
        let seen = |all: &Practice| {
            let list = all.site.ask("editor", "GET", "/bills?within=main", &GONE).1;
            let page = get(all.site.host.address(), "editor", &format!("/bill/{}/", all.bill)).0;
            (all.seen("bills").is_some(), list["items"].as_array().unwrap().len(), page, all.site.page("editor", "/").contains("222"))
        };
        assert_eq!(seen(&all), (true, 2, 200, true));
        let state = "SELECT (SELECT count(*) FROM $S.ledger) * 100 + (SELECT count(*) FROM $S.grants)";
        for (at, step) in steps.into_iter().enumerate() {
            match (step, at) {
                ("due", 0) => drop(all.site.gone("owner")),
                ("due", _) => drop(all.site.due().unwrap()),
                (_, at) => {
                    // The key is gone, and the walk of the erasure has not begun.
                    if at == 0 {
                        all.site.opened(&["erase", "owner"]);
                    }
                    let (mut migrate, _) = renew(&mut all.site.app);
                    all.site.app.ok(&mut migrate, None);
                    all.site.app.key.settle();
                    all.site.host = all.site.app.serve();
                }
            }
            assert_eq!(seen(&all), (false, 0, 404, false), "{steps:?} {step}");
            let before: i64 = all.site.app.space.one(state);
            let (ok, _, err) = all.site.app.told(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
            assert!(!ok && err.starts_with("P461 · Nothing was changed."), "{steps:?} {step} {err}");
            assert_eq!(all.site.app.space.one::<i64>(state), before);
        }
        all.site.audited(&[]).unwrap();
    }
}

/// Whose the addresses are is another question by now, and the answer is somebody who is closed or erased. Nobody
/// has read in a review that these values go, and one was written after that. So nothing changes before the operator
/// has read how many go. With another owner, or if the one who is closed is back, all of them stay.
#[test]
fn no_value_goes_with_another_answer_without_a_word() {
    for closed in [true, false] {
        let mut all = practice_with(&["bob"], |root| projects::fill(root, "access/bill", &["address.about=nobody"]));
        if closed {
            all.site.close("owner");
        } else {
            // The end of this erasure has not run, so the part of the owner is still in each version.
            all.site.opened(&["erase", "owner"]);
        }
        assert_eq!(all.put("editor", "after", |value| value["address"] = json!("Elsewhere 1")).0, 200);
        projects::fill(all.site.app.project(), "access/bill", &["address.about=above"]);
        let frames = "SELECT string_agg(md5(frame), '' ORDER BY request_id) FROM $S.ledger";
        let was: String = all.site.app.space.one(frames);
        let gone = "3 values would be about somebody who is closed or erased, and nobody would get them any more: address of bill in 2 records, in 3 versions.";
        let about = |all: &Practice, more: &[&str]| all.site.app.told(all.site.app.kit("migrate").arg("--about").args(more), None);
        let grants = all.site.app.told(&mut all.site.app.kit("grants"), None).2;
        assert!(grants.starts_with("P460 · Nothing was activated.") && grants.contains(&format!("--about. With that {gone}")), "{grants}");
        for more in [&[][..], &["--expect", "2"], &["--expect", "4"]] {
            let (ok, _, err) = about(&all, more);
            assert!(!ok && err.starts_with(&format!("P460 · Nothing was changed. {gone}")) && err.contains(" --about --expect 3."), "{err}");
            // The versions say who owned the practice then. Only where that one is erased another owner takes their place.
            assert_eq!(err.contains("aivk people own NAME practice=main PROJECT"), !closed, "{err}");
        }
        assert_eq!(all.site.app.space.one::<String>(frames), was);
        assert_eq!(all.seen("bills").unwrap()["address"], "Elsewhere 1", "the service goes on");
        let whose = if closed {
            all.site.undo("owner", &[]).unwrap();
            "owner"
        } else {
            all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
            "bob"
        };
        let (ok, out, err) = about(&all, &[]);
        assert!(ok && out.contains("\"emptied\":0"), "{out} {err}");
        all.site.app.activate(2);
        all.site.host = all.site.app.serve();
        assert_eq!(all.seen("bills").unwrap()["address"], "Elsewhere 1");
        assert!(all.parts(&all.bill).iter().chain(&all.parts(&all.other)).all(|part| part.contains(&format!("{whose}=address"))), "{:?}", all.parts(&all.bill));
    }
}

/// The remarks were about nobody, and from now on they are about the owner of the practice. That one is erased, and
/// so is their row in `grants`. That is no damage: the remark goes, as if it had been about them before, once the
/// operator has said that it may. A row that somebody has only taken out still stops the command, because then
/// nobody knows whose the remark is.
#[test]
fn other_answers_meet_an_owner_who_is_erased() {
    let mut all = practice_with(&["bob"], |root| projects::fill(root, "access/bill", &["remark.about=nobody"]));
    all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=second"]), None);
    all.site.done("bob", "PUT", "/practices/second", json!({"id":"first","version":0,"value":{"name":"Second","phone":"333"}}));
    let client = all.site.done("bob", "POST", "/clients", json!({"id":"c","value":{"practice":"second","name":"Client c"}}));
    let bill = json!({"practice":"second","client":client,"total":7,"phone":"333","address":"Street c","remark":"Pays"});
    let bill = format!("/bills/{}", all.site.done("bob", "POST", "/bills", json!({"id":"c","value":bill})));
    all.site.gone("owner");
    projects::fill(all.site.app.project(), "access/bill", &["remark.about=above"]);
    let about = |all: &Practice, more: &[&str]| all.site.app.told(all.site.app.kit("migrate").arg("--about").args(more), None);
    let second = "FROM $S.grants WHERE role = 3 AND parent = ''";
    assert_eq!(all.site.app.space.one::<i64>(&format!("SELECT count(*) {second}")), 1, "the one of the erased owner went");
    all.run(&format!("CREATE TABLE $S_kept AS SELECT * {second}; DELETE {second}"));
    let (ok, _, err) = about(&all, &[]);
    assert!(!ok && err.starts_with("P405 · Nothing was changed.") && err.matches("AND role=3").count() == 1, "{err}");
    all.run("INSERT INTO $S.grants SELECT * FROM $S_kept; DROP TABLE $S_kept");
    let (ok, _, err) = about(&all, &[]);
    assert!(!ok && err.contains("remark of bill in 2 records, in 2 versions.") && err.contains("aivk people own NAME practice=main PROJECT"), "{err}");
    let (ok, out, err) = about(&all, &["--expect", "2"]);
    assert!(ok && out.contains("\"emptied\":2"), "{out} {err}");
    all.site.app.activate(2);
    all.site.host = all.site.app.serve();
    assert_eq!(all.seen("bills").unwrap()["remark"], GONE);
    assert_eq!(all.site.read("bob", &bill).unwrap()["remark"], "Pays");
    assert_eq!(all.parts(&all.bill), ["1 client/A=address editor=phone nobody=client,practice,remark,total"]);
    // Nobody owns the practice now, so the operator gives it to somebody. The phone of the last owner is gone, and
    // from here on a remark is about the new one.
    let own = all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
    assert_eq!((&own["new"], own.get("version")), (&json!(false), None), "{own}");
    assert_eq!(all.site.read("bob", "/practices/main"), Some(json!({"name":"Main","phone":null})));
    assert_eq!(all.put("editor", "after", |value| value["remark"] = json!("Pays now")).0, 200);
    assert_eq!(all.parts(&all.bill)[1], "2 bob=remark client/A=address editor=phone nobody=client,practice,total");
    all.site.audited(&[]).unwrap();
}

/// The command is killed at each of its steps. What everybody gets is the same from the statement that is
/// the erasure on, and the next run goes on where the tables say.
#[test]
fn a_command_that_somebody_kills_goes_on() {
    let mut all = practice(&["bob"]);
    let client = format!("client={}", all.a);
    all.site.at_once();
    all.site.close(&client);
    all.site.close("owner");
    all.site.app.ok(&mut all.site.app.command(&["people", "own", "bob", "practice=main"]), None);
    let state = |all: &Practice| all.site.audited(&[]).unwrap()["erasures"].clone();
    let list = all.site.list();
    let mut seen = None;
    for (needle, overdue, unfinished) in [
        ("IN ACCESS EXCLUSIVE MODE", 2, 0),         // Before the erasure.
        ("pg_catalog.octet_length(l.frame)", 0, 2), // The walk begins.
        ("aiv_rekey", 0, 2),                        // A version is about to be stored without its part.
        ("SET person=x.b", 0, 2),                   // The mark in the history of the roles.
        ("VACUUM", 0, 2),                           // The file of the keys.
        ("AS k SET sealed=x.c", 0, 2),              // The row is about to say that nothing is left.
    ] {
        let way = between(&all.site.app, needle);
        all.site.app.through = Some(way.port);
        let mut command = all.site.erasing(&["--due"], &["--list", list.to_str().unwrap()]);
        all.site.app.through = None;
        // The Kit and its host together, as when the power goes. A host alone would go on to the end.
        let child = command.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let came = way.stopped.recv_timeout(WAIT * 2);
        assert!(Command::new("kill").args(["-9", &format!("-{}", child.id())]).status().unwrap().success());
        let out = child.wait_with_output().unwrap();
        assert!(came.is_ok(), "{needle} {}", String::from_utf8_lossy(&[out.stdout, out.stderr].concat()));
        way.go.send(false).unwrap();
        // The list has both before anything is destroyed.
        assert_eq!(fs::read_to_string(&list).unwrap().lines().count(), 2, "{needle}");
        assert_eq!(state(&all), json!({"closed":0,"overdue":overdue,"unfinished":unfinished,"erased":0}), "{needle}");
        // From the erasure on every answer and every page are the same in each of these moments.
        if unfinished > 0 {
            let now = ["editor", "member", "bob"].map(|name| all.everything(name));
            assert!(seen.as_ref().is_none_or(|before| *before == now), "{needle}");
            seen = Some(now);
        }
    }
    assert_eq!(all.put("editor", "between", |value| value["total"] = json!(6)).0, 200);
    assert_eq!(all.seen("bills").unwrap(), json!({"address":null,"client":all.a,"phone":"222","practice":"main","remark":null,"total":6}));
    let done = all.site.due().unwrap();
    assert_eq!((&done["ok"], &done["erased"]), (&json!(true), &json!(0)), "{done}");
    assert_eq!(state(&all), json!({"closed":0,"overdue":0,"unfinished":0,"erased":2}));
    assert_eq!(fs::read_to_string(&list).unwrap().lines().count(), 2);
    assert!(!all.site.opened(&["parts"]).contains("erased"));
}

/// Stop the history walk after the keys are gone, before its first short write.
/// Both changes of the contract must finish while that snapshot is still open.
#[test]
fn an_operator_can_close_and_activate_the_service_during_the_erasure_walk() {
    let mut all = practice_with(&[], |root| projects::fill(root, "people/service", &["erase_days=0"]));
    let site = &mut all.site;
    site.close(&format!("client={}", all.a));
    assert!(site.read("owner", "/practices/main").is_some());

    // Start both Kits up front. The database client has a five second receive
    // timeout, so only the lock and the actual changes belong inside the pause.
    let pause = |mut command: Command, way: super::keys::Between| {
        let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        way.stopped.recv_timeout(WAIT).expect("command did not reach its transaction");
        move || {
            way.go.send(true).unwrap();
            child.wait_with_output().unwrap()
        }
    };
    let lock = "SELECT pg_advisory_xact_lock(1095325200, hashtext($1))";
    let mut grants = |args: &[&str]| {
        let way = between(&site.app, lock);
        site.app.through = Some(way.port);
        let mut command = site.app.kit("grants");
        command.args(args);
        site.app.through = None;
        pause(command, way)
    };
    let close = grants(&["--expect", "1", "--disable"]);
    let activate = grants(&["--expect", "2"]);
    let way = between(&site.app, "pg_catalog.octet_length(l.frame)");
    site.app.through = Some(way.port);
    let command = site.erasing(&["--due"], &["--list", site.list().to_str().unwrap()]);
    site.app.through = None;
    let resume = pause(command, way);

    let closed = close();
    let reply = site.ask("owner", "GET", "/practices/main", &GONE);
    let opened = activate();
    let out = resume();
    assert!(closed.status.success(), "{closed:?}");
    assert_eq!(reply, (403, json!({"error":"denied"})));
    assert!(opened.status.success(), "{opened:?}");
    assert_eq!(serde_json::from_slice::<Value>(&opened.stdout).unwrap()["epoch"], 3);
    assert!(out.status.success(), "{out:?}");
    let done: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(done["erased"], 1, "{done}");
    assert!(done["versions"].as_i64().unwrap() > 0, "{done}");
    assert!(site.read("owner", "/practices/main").is_some());
}

/// A backup holds every table for as long as it takes, and no request waits for that. So the erasure does not
/// happen while it runs. If somebody has an older view of the database after the erasure, PostgreSQL keeps
/// the old row of `keys` for them, and the command says that this step is left.
#[test]
fn whoever_reads_for_longer_is_in_the_way_of_the_end() {
    let mut all = practice(&[]);
    let client = format!("client={}", all.a);
    let schema: String = all.site.app.space.one("SELECT '$S'::text");
    let stands = |all: &Practice| all.site.audited(&[]).unwrap()["erasures"].clone();
    all.site.at_once();
    all.site.close(&client);
    // The row of now has the key too, and it is the last one of `keys` that changed.
    let row: String = all.site.app.space.one("SELECT encode(sealed, 'hex') FROM $S.keys ORDER BY age(xmin) LIMIT 1");
    let mut backup = postgres::Client::connect(&std::env::var("AIV_TEST_DATABASE_URL").unwrap(), postgres::NoTls).unwrap();
    backup.batch_execute(&format!("BEGIN; LOCK TABLE {schema}.contract, {schema}.keys IN ACCESS SHARE MODE")).unwrap();
    let why = all.site.due().unwrap_err();
    assert!(why.starts_with("P469 · Nobody was erased. Somebody reads the tables of this namespace for longer"), "{why}");
    assert_eq!(stands(&all), json!({"closed":0,"overdue":1,"unfinished":0,"erased":0}));
    assert!(all.site.read("owner", "/practices/main").is_some());

    backup.batch_execute("ROLLBACK; BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT count(*) FROM pg_class").unwrap();
    let why = all.site.due().unwrap_err();
    assert!(why.starts_with("P469 · Their keys are destroyed, and one step is left for 1 holder: the file of the table keys still has the old rows"), "{why}");
    assert_eq!(stands(&all), json!({"closed":0,"overdue":0,"unfinished":1,"erased":0}));
    assert!(all.files(&row) > 0);
    backup.batch_execute("ROLLBACK").unwrap();
    assert_eq!(all.site.due().unwrap()["ok"], true);
    assert_eq!((stands(&all), all.files(&row)), (json!({"closed":0,"overdue":0,"unfinished":0,"erased":1}), 0));
}

/// Other keys after a leak, in the moment between the erasure and the end of the walk. Nothing of
/// somebody who is erased is in the way, and whoever is closed keeps their part. What they add to a number
/// comes from the keys, so it is another one.
#[test]
fn other_keys_meet_an_erasure_that_has_not_ended() {
    let mut all = practice(&["bob"]);
    all.site.opened(&["erase", "client", &all.a]);
    all.site.close("owner");
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"], json!({"closed":1,"overdue":0,"unfinished":1,"erased":0}));
    let seen = |all: &Practice| ["editor", "member"].map(|name| unmarked(json!(all.everything(name))));
    let number = |all: &Practice| all.site.ask("editor", "GET", &all.path("bills"), &GONE).1["version"].as_i64().unwrap();
    let (before, marked) = (seen(&all), number(&all));
    let (mut migrate, _) = renew(&mut all.site.app);
    let done = all.site.app.ok(&mut migrate, None);
    assert!(done["requests_waited_ms"].is_i64(), "{done}");
    all.site.host = all.site.app.serve();
    assert_eq!(seen(&all), before);
    assert!(marked > 1_000_000_000 && number(&all) > 1_000_000_000 && number(&all) != marked, "{marked}");
    assert_eq!(all.parts(&all.bill), ["1 editor=phone nobody=address,client,practice,total owner=remark"]);
    assert_eq!(all.site.due().unwrap()["ok"], true);
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"], json!({"closed":1,"overdue":0,"unfinished":0,"erased":1}));
    all.site.undo("owner", &[]).unwrap();
    assert_eq!(all.seen("bills").unwrap()["remark"], "Pays late");
}

/// A request has opened a key and is about to store something under it. Meanwhile somebody closes or
/// erases that person. Nothing goes under a key that is gone, and what the request says about somebody
/// who is closed is refused.
#[test]
fn nothing_is_stored_under_a_key_that_is_gone() {
    let mut all = practice(&["bob"]);
    all.site.at_once();
    let client = format!("client={}", all.a);
    let count = "SELECT count(*) FROM $S.ledger";
    let bill = |total: i64, address: Value| json!({"practice":"main","client":all.a,"total":total,"phone":"222","address":address,"remark":"Pays late"});
    let note = json!({"id":"note2","value":{"client":all.a,"text":"Late"}});
    let first = all.site.held("aiv_people_write");
    let second = all.site.held("aiv_people_create_record");
    let before: i64 = all.site.app.space.one(count);
    let path = all.path("bills");
    let (one, two) = thread::scope(|scope| {
        let one = scope.spawn(|| first.0.to("editor", "PUT", &path, &json!({"id":"late","version":1,"value":bill(6, json!("Street a"))})));
        let two = scope.spawn(|| second.0.to("editor", "POST", "/notes", &note));
        for (_, way) in [&first, &second] {
            way.stopped.recv_timeout(WAIT).unwrap();
        }
        assert_eq!(all.site.gone(&client)["erased"], 1);
        for (_, way) in [&first, &second] {
            way.go.send(true).unwrap();
        }
        (one.join().unwrap(), two.join().unwrap())
    });
    // The time of both requests was over before that, so the database has got their last statement late.
    thread::sleep(Duration::from_millis(500));
    assert_eq!((one.0, two.0, all.site.app.space.one::<i64>(count)), (403, 403, before), "{one:?} {two:?}");
    assert!(!all.site.opened(&["parts"]).contains("erased"));

    // The editor sends a change and is closed before it is stored. Nobody is there who could have sent it.
    let (host, way) = all.site.held("aiv_people_write");
    thread::scope(|scope| {
        let asked = scope.spawn(|| host.to("editor", "PUT", &path, &json!({"id":"mine","version":1,"value":bill(7, GONE)})));
        way.stopped.recv_timeout(WAIT).unwrap();
        all.site.close("editor");
        way.go.send(true).unwrap();
        assert_eq!(asked.join().unwrap().0, 403);
    });
    thread::sleep(Duration::from_millis(500));
    assert_eq!(all.site.app.space.one::<i64>(count), before);
}

/// The owner of the practice is closed while two changes of a bill are on their way. Bob does not read the
/// remark about them, so nothing has changed for him: his change goes through at the second try, and the
/// version keeps the remark. The editor has read it, so they have to look again.
#[test]
fn a_change_on_its_way_keeps_what_is_about_somebody_who_is_closed() {
    let mut all = practice_with(&["bob"], |root| projects::fill(root, "access/bill", &["write.by=editor"]));
    assert_eq!(all.site.ask("owner", "POST", "/practices/main/people", &json!({"person":"bob","role":"editor"})).0, 200);
    all.site.close("owner");
    all.run("CREATE TABLE $S_closed AS SELECT * FROM $S.keys");
    all.site.undo("owner", &[]).unwrap();
    all.run("CREATE TABLE $S_open AS SELECT * FROM $S.keys");
    let path = all.path("bills");
    let value = json!({"practice":"main","client":all.a,"total":6,"phone":"222","address":"Street a"});
    let mut read = value.clone();
    read["remark"] = json!("Pays late");
    for (name, value, code) in [("editor", read, 403), ("bob", value, 200)] {
        all.run("UPDATE $S.keys k SET sealed = c.sealed, name = c.name FROM $S_open c WHERE c.holder = k.holder");
        let (host, way) = all.site.held("aiv_people_write");
        let done = thread::scope(|scope| {
            let asked = scope.spawn(|| host.to(name, "PUT", &path, &json!({"id":"late","version":1,"value":value})));
            way.stopped.recv_timeout(WAIT).unwrap();
            all.site.app.space.run("UPDATE $S.keys k SET sealed = c.sealed, name = c.name FROM $S_closed c WHERE c.holder = k.holder");
            way.go.send(true).unwrap();
            asked.join().unwrap()
        });
        assert_eq!(done.0, code, "{name} {}", done.1);
    }
    assert_eq!(all.parts(&all.bill)[1..], ["2 client/A=address editor=phone nobody=client,practice,total owner=remark"]);
    all.site.undo("owner", &[]).unwrap();
    assert_eq!((&all.seen("bills").unwrap()["remark"], &all.seen("bills").unwrap()["total"]), (&json!("Pays late"), &json!(6)));
    all.run("DROP TABLE $S_open, $S_closed");
}

/// The tables come from a backup from before the erasure. With the list everybody is erased again, once the
/// operator has read who that is. Without it only the audit with the list notices that they are back. A list
/// that a copy has cut, or that has a day which has not come yet, is no list.
#[test]
fn a_restore_brings_nobody_back() {
    let mut all = practice(&["bob"]);
    let tables = ["keys", "ledger", "records", "people", "tokens", "grants", "grant_history", "sessions"];
    let backup = |all: &mut Practice, to: &str, from: &str| {
        for table in tables {
            all.run(&format!("CREATE TABLE IF NOT EXISTS {to}.{table} AS SELECT * FROM {from}.{table} WITH NO DATA; DELETE FROM {to}.{table}; INSERT INTO {to}.{table} SELECT * FROM {from}.{table}"));
        }
    };
    all.run("CREATE SCHEMA kept_$S");
    backup(&mut all, "kept_$S", "$S");
    let row: String = all.site.app.space.one("SELECT encode(holder || sealed, 'hex') FROM $S.keys WHERE holder = '\\x02' || (SELECT person FROM $S.grants WHERE role = 2)");
    assert_eq!(all.put("editor", "after", |value| value["total"] = json!(6)).0, 200);
    let client = format!("client={}", all.a);
    all.site.at_once();
    all.site.close(&client);
    all.site.close("editor");
    all.site.due().unwrap();
    let list = all.site.list();
    let list = list.to_str().unwrap().to_owned();
    assert!(all.site.audited(&["--erased", &list]).is_ok());

    // Whoever has a copy of the old row of `keys` and the keys of now reads the name and the key, and with the
    // 16 bytes knows which heads of today are theirs, also in records of others.
    let said = all.site.opened(&["row", &row, "client", &all.b]);
    let (name, reference) = said.split_once(' ').unwrap();
    assert!(name == "editor" && reference.len() == 64, "{said}");
    let heads: String = all.site.opened(&[]).lines().filter_map(|line| line.strip_prefix("ledger ")).map(str::to_owned).collect();
    assert!(heads.contains(&reference.bytes().map(|byte| format!("{byte:02x}")).collect::<String>()));

    backup(&mut all, "$S", "kept_$S");
    assert!(all.seen("clients").is_some() && all.seen("bills").unwrap()["total"] == 5, "both are back");
    let compared = |all: &Practice, says: &str| {
        let why = all.site.audited(&["--erased", &list]).unwrap_err();
        assert!(why.contains("\"P468\"") && why.contains(says), "{why}");
    };
    compared(&all, "2 holders of this list are not erased in these tables.");
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"]["erased"], 0, "nothing in the tables says it");
    // A timer that nobody has stopped erases nobody in such tables.
    let why = all.site.due().unwrap_err();
    assert!(why.starts_with("P468 · Nobody was erased. 2 holders of this list are not erased in these tables, so they come from a backup"), "{why}");
    let whole = fs::read_to_string(&list).unwrap();
    let from = |all: &Practice, more: &[&str]| all.site.erase(&["--from", &list], more);
    for (text, why) in [
        (whole[..whole.len() - 20].to_owned(), "ends in the middle of line 2, so lines can be missing."),
        (whole.replacen(&whole[35..45], "2999-01-01", 1), "has the day 2999-01-01 beside "),
        (whole.replacen(&whole[35..45], "2026-02-30", 1), "has something else in line 1."),
    ] {
        fs::write(&list, text).unwrap();
        for refused in [from(&all, &[]).unwrap_err(), all.site.audited(&["--erased", &list]).unwrap_err()] {
            assert!(refused.contains("P467") && refused.contains(why), "{refused}");
        }
    }
    // Somebody who is no longer there in this backup, and a row that does not open. Neither stops anything.
    fs::write(&list, format!("{whole}02{} 2026-01-01\n", "ab".repeat(16))).unwrap();
    let editor = "holder = '\\x02' || (SELECT person FROM $S.grants WHERE role = 2)";
    let turn = format!("UPDATE $S.keys SET sealed = set_byte(sealed, 40, get_byte(sealed, 40) # 1) WHERE {editor}");
    all.site.app.space.run(&turn);
    let (says, done) = all.site.again();
    for line in ["The list has 3 lines, each for somebody who was erased.\n1 of these is in these tables again, and this erases them for good:\n",
        &format!("  {client}\n0 are erased here too, and 1 is not in these tables, as whoever came after this backup.\n"),
        "One of the list cannot be erased, because this row does not open. Put it back from a backup first: keys WHERE holder='\\x02"] {
        assert!(says.contains(line), "{line} {says}");
    }
    let why = done.unwrap_err();
    assert!(why.starts_with("P469 · Not everybody in the list is erased.") && why.contains("keys WHERE holder='\\x02") && why.contains("\"erased\":1") && why.contains("\"ok\":false"), "{why}");
    let why = all.site.audited(&["--erased", &list]).unwrap_err();
    assert!(why.contains("\"P404\"") && why.contains("keys WHERE holder="), "{why}");
    all.site.app.space.run(&turn);
    let wrong = from(&all, &["--expect", &"0".repeat(64)]).unwrap_err();
    assert!(wrong.starts_with("P465 · Nothing was changed.") && all.site.ask("editor", "GET", "/practices/main", &GONE).0 == 200, "{wrong}");
    let (says, done) = all.site.again();
    let done = done.unwrap();
    assert!(says.contains(":\n  editor\n1 is erased here too, and 1 is not in these tables"), "{says}");
    assert_eq!((&done["erased"], &done["listed"], &done["ok"]), (&json!(1), &json!(3), &json!(true)), "{done}");
    assert_eq!(all.site.audited(&["--erased", &list]).unwrap()["listed"], 3);
    assert_eq!((all.seen("clients"), all.site.read("owner", &all.path("diaries"))), (None, None));
    let parts = all.site.opened(&["parts"]);
    assert!(!parts.contains("erased") && !parts.contains("editor="), "{parts}");
    // The same list again changes nothing, and one that lacks somebody is noticed.
    assert!(from(&all, &[]).unwrap().ends_with("Nobody has to be erased again.\n"));
    let short: String = fs::read_to_string(&list).unwrap().lines().take(1).map(|line| format!("{line}\n")).collect();
    fs::write(&list, short).unwrap();
    compared(&all, "1 holder is erased, and this list does not have it.");
    all.run("DROP SCHEMA kept_$S CASCADE");
}

/// Bob was closed when the backup was made, and so was Carol, and the operator has taken both back since then. In
/// the tables of the backup both are closed again, and the days of Carol are over: the next run of the timer
/// would erase her. Only the list knows whether somebody is erased, so the list decides.
#[test]
fn whoever_was_taken_back_after_a_backup_comes_back_once_more() {
    let mut all = practice(&["bob", "carol"]);
    assert_eq!(all.site.ask("owner", "POST", "/practices/main/people", &json!({"person":"carol","role":"member"})).0, 200);
    let number: String = all.site.app.space.one("SELECT '02' || encode(person, 'hex') FROM $S.grants WHERE role = 1 ORDER BY seq DESC LIMIT 1");
    all.site.close("bob");
    all.site.at_once();
    all.site.close("carol");
    let path = all.site.list();
    let list = path.to_str().unwrap();
    let undo = |more: &[&str]| all.site.undo("carol", more);
    let why = undo(&[]).unwrap_err();
    assert!(why.starts_with("P466 · Nothing was changed. carol could be taken back until ") && why.contains("this takes them back: aivk people erase carol --undo --list FILE"), "{why}");
    // Nobody was erased yet, so there is no list. A name that somebody has typed wrong is none either.
    for (why, text) in [(undo(&["--list", list]).unwrap_err(), "If nobody was ever erased here, make an empty one first."), (all.site.erase(&["--from", list], &[]).unwrap_err(), "If nobody was erased yet, there is none, and a restore needs neither --from nor --erased.")] {
        assert!(why.starts_with("P467 · Nothing was changed.") && why.contains(text), "{why}");
    }
    fs::write(&path, "").unwrap();
    let says = all.site.erase(&["--from", list], &[]).unwrap();
    let until = |name: &str| all.site.people().iter().find(|one| one["person"] == name).unwrap()["closed_until"].as_str().unwrap().to_owned();
    let minute = |name: &str| until(name)[..16].replace('T', " ");
    for line in [
        "2 more are closed here and not in the list. If you took somebody back after this backup, they are closed again, and aivk people erase --due would erase them:\n",
        &format!("  bob · until {} UTC. To take them back: aivk people erase bob --undo\n", minute("bob")),
        &format!("  carol · their days are over since {} UTC. To take them back: aivk people erase carol --undo --list {list}\n", minute("carol")),
        "Nobody has to be erased again.\n",
    ] {
        assert!(says.contains(line), "{line} {says}");
    }
    // Whoever has the list decides alone. So the timer waits for this, and this for the timer.
    let held = fs::File::open(&path).unwrap();
    held.lock().unwrap();
    for why in [undo(&["--list", list]).unwrap_err(), all.site.due().unwrap_err()] {
        assert!(why.starts_with("P467 · Nothing was changed.") && why.contains("is in use."), "{why}");
    }
    drop(held);
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"], json!({"closed":1,"overdue":1,"unfinished":0,"erased":0}));
    // With a line for her she was erased, and a backup has brought her back.
    fs::write(&path, format!("{number} 2026-01-01
")).unwrap();
    let why = undo(&["--list", list]).unwrap_err();
    assert!(why.starts_with("P466 · Nothing was changed. The list has carol with the day 2026-01-01, so they were erased"), "{why}");
    let says = all.site.erase(&["--from", list], &[]).unwrap();
    assert!(says.contains("1 of these is in these tables again, and this erases them for good:
  carol, who is closed here
") && says.contains("1 more is closed here and not in the list."), "{says}");
    fs::write(&path, "").unwrap();

    let over = until("carol");
    let back = undo(&["--list", list]).unwrap();
    assert_eq!((&back["back"], &back["over_since"]), (&json!("carol"), &json!(over)), "{back}");
    assert!(back["note"].as_str().unwrap().starts_with(&format!("Their days were over since {} UTC, and the list does not have them", over[..16].replace('T', " "))), "{back}");
    all.site.app.add("carol", "carol");
    assert!(all.site.read("carol", "/practices/main").is_some());
    // The other one is an ordinary case, and the answer does not speak of days.
    let back = all.site.undo("bob", &[]).unwrap();
    assert_eq!((&back["back"], back.get("over_since")), (&json!("bob"), None), "{back}");
}

/// A version whose head does not open is named and stops nothing. One with a part of somebody who is
/// erased, and with another part that does not open, waits for the next run.
#[test]
fn damage_is_named_and_stops_no_erasure() {
    let mut all = practice(&["bob"]);
    let ids: String = all.site.app.space.one("SELECT string_agg(encode(request_id, 'hex'), ' ' ORDER BY ctid) FROM $S.ledger");
    let ids: Vec<_> = ids.split(' ').collect();
    // The practice, both clients, both bills, the note, the diary and the opinion, in this order.
    let turn = |id: &str, at: &str| format!("UPDATE $S.ledger SET frame = set_byte(frame, {at}, get_byte(frame, {at}) # 1) WHERE request_id = '\\x{id}'");
    // The head of the note, in which nobody can read whom it names.
    all.run(&turn(ids[5], "40"));
    all.site.at_once();
    all.site.close(&format!("client={}", all.b));
    let why = all.site.due().unwrap_err();
    assert!(why.starts_with("P469 · Everybody is erased") && why.contains(&format!("ledger WHERE request_id='\\x{}'", ids[5])), "{why}");
    all.run(&turn(ids[5], "40"));
    assert_eq!(all.parts(&all.other), ["1 editor=phone nobody=address,client,practice,total owner=remark"]);
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"]["erased"], 1);
    // The last part of a bill is the one about its client and has 104 bytes. Before it lies the one of the
    // editor or of the owner of the practice.
    let before = "octet_length(frame) - 110";
    all.run(&turn(ids[3], before));
    all.site.close(&format!("client={}", all.a));
    for _ in 0..2 {
        let why = all.site.due().unwrap_err();
        assert!(why.starts_with("P469 · Their keys are destroyed.") && why.contains(ids[3]) && why.contains("\"ok\":false"), "{why}");
    }
    all.run(&turn(ids[3], before));
    assert_eq!(all.site.due().unwrap()["ok"], true);
    assert_eq!(all.parts(&all.bill), ["1 editor=phone nobody=address,client,practice,total owner=remark"]);
    assert_eq!(all.site.audited(&[]).unwrap()["erasures"], json!({"closed":0,"overdue":0,"unfinished":0,"erased":2}));
}

/// For how many days somebody can come back stands in the form of the people, and how long a backup lives in
/// aiv.toml. An operator decides by the time of day whether there is still time, so every sentence has it, and it
/// is never later than the moment from which on nobody can come back.
#[test]
fn the_form_says_for_how_many_days_somebody_can_come_back() {
    let site = practice(&["bob"]).site;
    let clock = |days: i64| -> String {
        let mut db = postgres::Client::connect(&site.app.space.url("deploy"), postgres::NoTls).unwrap();
        db.query_one(&format!("SELECT to_char(now() AT TIME ZONE 'UTC' + interval '{days} days', 'YYYY-MM-DD HH24:MI')"), &[]).unwrap().get(0)
    };
    // The minute behind these words is one in which the command ran, so many days later.
    let says = |ran: &dyn Fn() -> String, wanted: &[(&str, i64)]| -> String {
        let before: Vec<_> = wanted.iter().map(|(_, days)| clock(*days)).collect();
        let text = ran();
        for ((words, days), before) in wanted.iter().zip(before) {
            let at = text.split_once(words).unwrap_or_else(|| panic!("{words} {text}")).1;
            assert!(before.as_str() <= &at[..16] && &at[..16] <= clock(*days).as_str() && at[16..].starts_with(" UTC"), "{words} {text}");
        }
        text
    };
    let review = || site.erase(&["bob"], &[]).unwrap();
    says(&review, &[("If you begin now, aivk people erase bob --undo takes them back until ", 7)]);
    projects::fill(site.app.project(), "people/service", &["erase_days=30"]);
    projects::edit(site.app.project(), "aiv.toml", "[postgres]", "[postgres]\nbackup_days = 14");
    let text = says(&review, &[("--undo takes them back until ", 30), ("the last backup from before ends at ", 44)]);
    let digest = text.trim_end().rsplit(' ').next().unwrap().to_owned();
    let closing = says(&|| site.erase(&["bob"], &["--expect", &digest]).unwrap(), &[("Until ", 30), ("erases them from ", 30)]);
    let closing: Value = serde_json::from_str(&closing).unwrap();
    let ends = closing["ends"].as_str().unwrap();
    assert!(ends.len() == 20 && ends.ends_with('Z'), "{ends}");
    let bob = site.people().into_iter().find(|one| one["person"] == "bob").unwrap();
    assert_eq!(bob["closed_until"], ends);
}

/// The operator activates stricter forms while an erasure with the former ones walks over the history.
/// Only the active forms say who sees a record. So the erasure leaves the versions about which they say
/// something else, and ends as soon as it runs with forms that say the same.
#[test]
fn stricter_forms_during_the_erasure_walk_keep_what_they_hide() {
    let mut site = Site::new("blog", json!({"name":"Notes"}), &[], |root| {
        for (file, from, to) in [
            ("domain", "status Status)", "status Status, tip Result(String, Nil))"),
            ("asks", "body String, status Status) | Edit", "body String, status Status, tip Result(String, Nil)) | Edit"),
            ("site", "body: _, status: Draft)", "body: _, status: Draft, tip: Error(Nil))"),
            ("site", "writing _ slug title body _ =", "writing _ slug title body _ _ ="),
        ] {
            projects::edit(root, &format!("src/{file}.aivl"), from, to);
        }
        // The tip is about the owner of the blog, so each post has a version to write again.
        projects::fill(root, "access/post", &["public.when=none", "tip=editor", "tip.about=above"]);
        projects::fill(root, "people/service", &["erase_days=0"]);
    });
    let root = site.app.project().to_owned();
    let value = json!({"blog":"main","slug":"one","title":"First","body":"Hello","status":"Draft","tip":"mine"});
    let post = site.done("editor", "POST", "/posts", json!({"id":"one","value":value}));
    let say = |name: &str, text: &str| site.done(name, "POST", "/comments", json!({"id":text,"value":{"post":post,"text":text}}));
    let (said, _) = (say("member", "Early"), say("owner", "Mine"));
    let sees = |site: &Site| [format!("/posts/{post}"), format!("/comments/{said}")].map(|path| site.read("", &path).is_some());
    assert_eq!(sees(&site), [true, true]);
    site.close("owner");

    // Both Kits are ready before the pause, because the client waits five seconds for an answer.
    let pause = |mut command: Command, way: super::keys::Between| {
        let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        way.stopped.recv_timeout(WAIT).expect("command did not reach its transaction");
        move || {
            way.go.send(true).unwrap();
            child.wait_with_output().unwrap()
        }
    };
    projects::fill(&root, "access/post", &["public.when=status.Published"]);
    let way = between(&site.app, "SELECT pg_advisory_xact_lock(1095325200, hashtext($1))");
    site.app.through = Some(way.port);
    let mut command = site.app.kit("grants");
    command.args(["--expect", "1"]);
    site.app.through = None;
    let activate = pause(command, way);
    projects::fill(&root, "access/post", &["public.when=none"]);
    let way = between(&site.app, "pg_catalog.octet_length(l.frame)");
    site.app.through = Some(way.port);
    let command = site.erasing(&["--due"], &["--list", site.list().to_str().unwrap()]);
    site.app.through = None;
    let resume = pause(command, way);

    let opened = activate();
    let erased = resume();
    assert!(opened.status.success(), "{opened:?}");
    let again = site.again().1.unwrap_err();
    projects::fill(&root, "access/post", &["public.when=status.Published"]);
    site.host = site.app.serve();
    // The draft is hidden, and so is what lies in it.
    assert_eq!(sees(&site), [false, false], "{erased:?}");
    // The comment of the owner went, because both forms say the same about a comment.
    let (done, why) = (serde_json::from_slice::<Value>(&erased.stdout).unwrap(), String::from_utf8_lossy(&erased.stderr));
    assert_eq!([&done["ok"], &done["erased"], &done["versions"], &done["left"]], [&json!(false), &json!(1), &json!(1), &json!(1)], "{done}");
    assert!(!erased.status.success());
    for why in [&why, again.as_str()] {
        assert!(why.contains("P469") && why.contains("The active forms say something else"), "{why}");
    }
    assert_eq!(site.audited(&["--active"]).unwrap()["erasures"]["unfinished"], 1);

    // Forms that say the same about these records end it, also if they are not the active ones.
    projects::fill(&root, "people/service", &["erase_days=9"]);
    let done = site.due().unwrap();
    assert_eq!([&done["ok"], &done["erased"], &done["versions"], &done["left"]], [&json!(true), &json!(0), &json!(1), &GONE], "{done}");
    assert_eq!(sees(&site), [false, false]);
    site.at_once();
    site.audited(&["--active"]).unwrap();
}

/// A command that stopped after the keys were gone has not corrected what the tables say about the records.
/// Stricter forms hide such a record all the same, and nothing waits for the next run.
#[test]
fn stricter_forms_hide_what_an_unfinished_erasure_has_left() {
    let mut site = Site::new("blog", json!({"name":"Notes"}), &[], |root| {
        // A post goes with the owner of the blog, and a comment stays with whoever wrote it.
        projects::fill(root, "access/post", &["public.when=none", "about.whom=above"]);
        projects::fill(root, "people/service", &["erase_days=0"]);
    });
    let root = site.app.project().to_owned();
    let value = json!({"blog":"main","slug":"one","title":"First","body":"Hello","status":"Draft"});
    let post = site.done("editor", "POST", "/posts", json!({"id":"one","value":value}));
    let said = site.done("member", "POST", "/comments", json!({"id":"say","value":{"post":post,"text":"Early"}}));
    let sees = |site: &Site| site.read("", &format!("/comments/{said}")).is_some();
    site.close("owner");
    let way = between(&site.app, "pg_catalog.octet_length(l.frame)");
    way.go.send(false).unwrap();
    site.app.through = Some(way.port);
    let stopped = site.due();
    site.app.through = None;
    assert!(stopped.is_err(), "{stopped:?}");
    assert_eq!(site.audited(&["--active"]).unwrap()["erasures"]["unfinished"], 1);
    assert!(sees(&site));

    projects::fill(&root, "access/post", &["public.when=status.Published"]);
    site.app.activate(1);
    site.host = site.app.serve();
    assert!(!sees(&site));
    site.due().unwrap();
    assert!(!sees(&site));
    site.audited(&["--active"]).unwrap();
}
