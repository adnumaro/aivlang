//! A kind that an operator gives up with `--leave`, and that comes back. Nobody reaches its records in
//! between. The database still knows under whose keys they lie and what they can say, and that counts as
//! if the kind had never been away.
use super::about::{Practice, practice, practice_with};
use super::erase::hexed;
use super::keys::renew;
use super::kinds::Site;
use crate::projects;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::{Path, PathBuf}};

/// Give the comments one more field. What comes back takes it away again and gives them their form of before.
fn widen(root: &Path, field: &str, of: &str, value: &str) -> impl FnOnce() + use<> {
    let (root, form) = (root.to_owned(), root.join("contracts/access/comment.aivf"));
    let before = fs::read(&form).unwrap();
    let edits = [
        ("domain", "Comment(post post.Key, ", format!("Comment(post post.Key, {field} {of}, ")),
        ("asks", "Say(post post.Key, ", format!("Say(post post.Key, {field} {of}, ")),
        ("site", "Say(post: found.key, ", format!("Say(post: found.key, {field}: {value}, ")),
        ("site", "saying _ ", "saying _ _ ".into()),
    ];
    for (file, from, to) in &edits {
        projects::edit(&root, &format!("src/{file}.aivl"), from, to);
    }
    projects::fill(&root, "access/comment", &[&format!("{field}=public")]);
    move || {
        for (file, from, to) in &edits {
            projects::edit(&root, &format!("src/{file}.aivl"), to, from);
        }
        fs::write(form, before).unwrap();
    }
}

/// A blog with a post that everybody sees, and the comment `Secret` of `member` on it.
struct Blog {
    site: Site,
    root: PathBuf,
    post: String,
    said: String,
}

/// `about` says whom a comment is about.
fn blog(about: &str) -> Blog {
    let mut blog = Blog::empty(about, |_| {});
    blog.said = blog.say("say", json!({"text":"Secret"}));
    blog
}

impl Blog {
    fn empty(about: &str, change: impl FnOnce(&Path)) -> Self {
        let site = Site::new("blog", json!({"name":"Notes"}), &[], |root| {
            projects::fill(root, "access/post", &["public.when=none"]);
            projects::fill(root, "access/comment", &[&format!("about.whom={about}")]);
            change(root);
        });
        let root = site.app.project().to_owned();
        let value = json!({"blog":"main","slug":"one","title":"First","body":"Hello","status":"Draft"});
        let post = site.done("editor", "POST", "/posts", json!({"id":"one","value":value}));
        Self { site, root, post, said: String::new() }
    }

    fn say(&self, id: &str, mut value: Value) -> String {
        value["post"] = json!(self.post);
        self.site.done("member", "POST", "/comments", json!({"id":id,"value":value}))
    }

    /// The text that each of these reads: a visitor, whoever wrote it and the owner of the blog.
    fn texts(&self) -> [Value; 3] {
        let path = format!("/comments/{}", self.said);
        ["", "member", "owner"].map(|who| self.site.read(who, &path).map_or(Value::Null, |one| one["text"].clone()))
    }

    fn about(&self, whom: &str) {
        projects::fill(&self.root, "access/comment", &[&format!("about.whom={whom}")]);
    }

    fn grants(&self, more: &[&str]) -> (bool, String, String) {
        self.site.app.told(self.site.app.kit("grants").args(more), None)
    }

    /// The preview and the activation both say no, with the same words.
    #[track_caller]
    fn refused(&self, epoch: &str, code: &str, parts: &[&str]) {
        for more in [&[][..], &["--expect", epoch]] {
            let (ok, out, err) = self.grants(more);
            assert!(!ok && out.is_empty() && err.contains(code) && parts.iter().all(|part| err.contains(part)), "{more:?} {out}{err}");
        }
    }

    fn activate(&mut self, epoch: u32) {
        self.site.app.activate(epoch);
        self.site.host = self.site.app.serve();
    }

    /// A number that every comment has makes them another kind. The ones that are there do not have it.
    fn other(&self, number: &str) -> impl FnOnce() + use<> {
        widen(&self.root, number, "Int", "1")
    }

    /// The comments get another type, and the operator goes on without the ones that are there. Then the
    /// project is what it was.
    fn leave(&self) {
        let back = self.other("size");
        let (ok, _, err) = self.grants(&["--expect", "1", "--leave", "comment"]);
        assert!(ok, "{err}");
        back();
    }

    fn deep(&self) -> Result<Value, String> {
        let (ok, out, err) = self.site.app.told(self.site.app.kit("audit").args(["--deep", "--json", "--active"]), None);
        if ok { Ok(serde_json::from_str(&out).unwrap()) } else { Err(err) }
    }

    fn migrate(&self) {
        self.site.app.ok(self.site.app.kit("migrate").arg("--about"), None);
    }
}

const SECRET: [&str; 3] = ["Secret"; 3];

/// By mistake the comments are about nobody, so they lie under the key of the service. They are given up,
/// and come back with the right answer. Without a word of the former one an erasure would end well and
/// leave the text there.
#[test]
fn a_kind_that_comes_back_still_knows_whom_its_versions_are_about() {
    let mut blog = blog("nobody");
    assert_eq!(blog.texts(), SECRET);
    blog.leave();
    blog.about("owner");
    blog.refused("2", "P460", &["text was nobody and is owner", "1 version of it lie under that answer", "--about"]);
    blog.migrate();
    blog.activate(3);
    assert_eq!(blog.texts(), SECRET);
    // Whether any row has the text, for whoever has the keys of the service.
    let there = |blog: &Blog| blog.site.opened(&[]).contains(&hexed("Secret"));
    assert!(there(&blog));
    let done = blog.site.gone("member");
    assert!(done["ok"] == true && done["versions"].as_i64() > Some(0) && done["left"] == Value::Null, "{done}");
    assert!(!there(&blog));
    // With the former answer everybody would read what lies under the key of the service.
    blog.about("nobody");
    blog.migrate();
    blog.activate(5);
    assert_eq!(blog.texts(), [Value::Null, Value::Null, Value::Null]);
}

/// The operator gives up the wrong kind and goes back to the version before.
#[test]
fn a_kind_that_is_given_up_by_mistake_is_there_again_at_once() {
    let mut blog = blog("owner");
    blog.leave();
    let (ok, out, err) = blog.grants(&[]);
    assert!(ok && out.contains("1 record of the kind comment becomes visible to everybody.") && out.contains("--expect 2"), "{out}{err}");
    blog.activate(2);
    assert_eq!(blog.texts(), SECRET);
    // It is a kind as any other one again.
    let next = json!({"id":"next","version":1,"value":{"post":blog.post,"text":"Later"}});
    blog.site.done("member", "PUT", &format!("/comments/{}", blog.said), next);
    assert_eq!(blog.texts(), ["Later"; 3]);
    assert_eq!(blog.deep().unwrap()["history_rows"], 4);
    assert_eq!(blog.site.app.space.one::<i64>("SELECT count(*) FROM $S.kinds WHERE parent = kind"), 0);
}

/// Whoever gives a kind up says so once. Another one with the same name is another question, and the
/// first one comes back alone.
#[test]
fn a_kind_is_given_up_once() {
    let mut blog = blog("owner");
    let back = blog.other("size");
    let leave = |blog: &Blog, epoch: &str| blog.grants(&["--expect", epoch, "--leave", "comment"]);
    let (ok, _, err) = leave(&blog, "1");
    assert!(ok, "{err}");
    // Another activation is about something else.
    projects::fill(&blog.root, "people/service", &["erase_days=3"]);
    blog.activate(2);
    assert_eq!(blog.texts(), [Value::Null, Value::Null, Value::Null]);
    let second = blog.say("more", json!({"text":"Second","size":2}));
    back();
    let back = blog.other("mark");
    blog.refused("3", "P430", &["1 record of the kind comment with another type", "--leave comment"]);
    let (ok, _, err) = leave(&blog, "3");
    assert!(ok, "{err}");
    let (ok, _, err) = leave(&blog, "4");
    assert!(!ok && err.contains("P430") && err.contains("--leave comment gives up nothing."), "{err}");
    assert_eq!(blog.site.app.space.one::<i64>("SELECT count(*) FROM $S.kinds WHERE parent = kind"), 2);
    back();
    blog.activate(4);
    assert_eq!(blog.texts(), SECRET);
    assert_eq!(blog.site.read("member", &format!("/comments/{second}")), None);
    assert!(blog.deep().is_ok());
}

/// With new keys every kind has another number in the tables and another digest. What is given up stays so,
/// and still says whom its records are about.
#[test]
fn new_keys_leave_a_kind_given_up() {
    let mut blog = blog("nobody");
    let back = blog.other("size");
    let (ok, _, err) = blog.grants(&["--expect", "1", "--leave", "comment"]);
    assert!(ok, "{err}");
    let (mut migrate, _) = renew(&mut blog.site.app);
    assert_eq!(blog.site.app.ok(&mut migrate, None)["ok"], true);
    drop(migrate);
    let epoch = blog.site.app.space.one::<i64>("SELECT grant_epoch FROM $S.contract");
    blog.activate(epoch.try_into().unwrap());
    back();
    blog.about("owner");
    blog.refused(&(epoch + 1).to_string(), "P460", &["text was nobody and is owner", "1 version of it lie under that answer"]);
    blog.about("nobody");
    blog.activate((epoch + 1).try_into().unwrap());
    assert_eq!(blog.texts(), SECRET);
}

/// A bill is given up, and then a client is erased whom it names. What is about them goes from the bill too,
/// and if the bill comes back, the rest of it is there.
#[test]
fn an_erasure_takes_its_part_out_of_what_is_given_up() {
    let mut all = practice(&[]);
    let root = all.site.app.project().to_owned();
    let form = root.join("contracts/access/bill.aivf");
    let (before, edit) = (fs::read(&form).unwrap(), ["Bill(practice practice.Key,", "Bill(practice practice.Key, code Int,"]);
    let whole = all.seen("bills").unwrap();
    projects::edit(&root, "src/domain.aivl", edit[0], edit[1]);
    projects::fill(&root, "access/bill", &["code=member"]);
    let (ok, _, err) = all.site.app.told(all.site.app.kit("grants").args(["--expect", "1", "--leave", "bill"]), None);
    assert!(ok, "{err}");
    let done = all.site.gone(&format!("client={}", all.a));
    assert_eq!([&done["ok"], &done["left"]], [&json!(true), &Value::Null], "{done}");
    projects::edit(&root, "src/domain.aivl", edit[1], edit[0]);
    fs::write(form, before).unwrap();
    all.site.app.activate(2);
    all.site.host = all.site.app.serve();
    let mut left = whole;
    assert_eq!(left["address"].take(), "Street a");
    assert_eq!(all.seen("bills"), Some(left));
    assert_eq!(all.parts(&all.bill), ["1 editor=phone nobody=address,client,practice,total owner=remark"]);
    all.site.app.ok(all.site.app.kit("audit").args(["--json", "--deep", "--active"]), None);
}

/// The former project still has the kind, and with it the operator gives a record to somebody else. That
/// changes nothing, and the command says why.
#[test]
fn nobody_is_given_a_record_that_is_given_up() {
    let site = Site::new("practice", json!({"name":"Main","phone":"111"}), &[], |_| {});
    let root = site.app.project().to_owned();
    let form = root.join("contracts/access/practice.aivf");
    let (before, edit) = (fs::read(&form).unwrap(), ["Practice(name String,", "Practice(code Int, name String,"]);
    projects::edit(&root, "src/domain.aivl", edit[0], edit[1]);
    projects::fill(&root, "access/practice", &["code=member"]);
    let (ok, _, err) = site.app.told(site.app.kit("grants").args(["--expect", "1", "--leave", "practice"]), None);
    assert!(ok, "{err}");
    projects::edit(&root, "src/domain.aivl", edit[1], edit[0]);
    fs::write(form, before).unwrap();
    let own = &mut site.app.command(&["people", "own", "editor", "practice=main"]);
    site.app.refused(own, "P407", "The forms of this project are not active. Run aivk grants first.");
}

/// What the records of a kind can say counts too when it comes back.
#[test]
fn a_kind_does_not_come_back_with_a_type_that_says_less() {
    let mood = |root: &Path| widen(root, "mood", "Result(String, Nil)", "Error(Nil)");
    let mut less = None;
    let mut blog = Blog::empty("owner", |root| less = Some(mood(root)));
    blog.said = blog.say("say", json!({"text":"Secret","mood":"Glad"}));
    blog.leave();
    less.unwrap()();
    blog.refused("2", "P430", &["1 record of the kind comment, and its type can no longer say", "mood"]);
    let _ = mood(&blog.root);
    blog.activate(2);
    assert_eq!(blog.texts(), SECRET);
}

/// Earlier versions of Aiv deleted the row of a kind that was given up, and with it whom its records are
/// about. Nobody can say that afterwards, so the kind does not come back, whatever its form says.
#[test]
fn a_kind_without_its_row_does_not_come_back() {
    let mut blog = blog("nobody");
    blog.leave();
    blog.site.app.space.run("DELETE FROM $S.kinds WHERE parent = kind");
    for about in ["owner", "nobody"] {
        blog.about(about);
        blog.refused("2", "P460", &[
            "Nothing was activated. The namespace has 1 record of the kind comment that an earlier version of Aiv left, and it did not note whom it is about.",
            "Give the kind another name.",
        ]);
    }
    // One with another type has no records.
    let _ = blog.other("size");
    blog.activate(2);
}

/// The deep audit says which versions lie somewhere else than the row of their kind says: a diary under
/// nobody instead of its owner, the phone of the practice under its owner instead of nobody, and the
/// address of a bill under its owner instead of the client.
#[test]
fn the_audit_names_what_an_erasure_would_miss() {
    let answers = |root: &Path, diary: &str, phone: &str, address: &str| {
        projects::fill(root, "access/diary", &[&format!("about.whom={diary}")]);
        projects::fill(root, "access/practice", &[&format!("phone.about={phone}")]);
        projects::fill(root, "access/bill", &[&format!("address.about={address}")]);
    };
    let right = |root: &Path| answers(root, "owner", "nobody", "client");
    let wrong = |root: &Path| answers(root, "nobody", "owner", "owner");
    let mut all = practice_with(&[], right);
    let root = all.site.app.project().to_owned();
    let audit = |all: &Practice, more: &[&str]| all.site.app.told(all.site.app.kit("audit").args(["--json", "--deep"]).args(more), None);
    let fine = |all: &Practice, more: &[&str]| {
        let (ok, _, err) = audit(all, more);
        assert!(ok, "{err}");
    };
    fine(&all, &["--active"]);
    all.run("CREATE TABLE public.kinds_$S AS SELECT * FROM $S.kinds");
    wrong(&root);
    // Forms that nobody has activated yet are no damage.
    fine(&all, &[]);
    let migrate = |all: &Practice| all.site.app.ok(all.site.app.kit("migrate").arg("--about"), None);
    migrate(&all);
    fine(&all, &[]);
    // Somebody puts the rows of before back.
    all.run("UPDATE $S.kinds c SET said = k.said, sealed = k.sealed FROM public.kinds_$S k WHERE k.kind = c.kind; DROP TABLE public.kinds_$S");
    right(&root);
    all.site.app.activate(2);
    let (ok, out, err) = audit(&all, &["--active"]);
    assert!(!ok && out.is_empty(), "{out}");
    let told: Value = serde_json::from_str(&err).unwrap();
    let named: BTreeSet<_> = told["issues"].as_array().unwrap().iter().map(|one| one.as_str().unwrap().to_owned()).collect();
    assert_eq!((&told["code"], named.len()), (&json!("P404"), 4), "{err}");
    let why = " · A field lies under another answer than the one of its kind, so an erasure can miss it or take too much.";
    let requests = named.iter().map(|one| one.strip_prefix("ledger WHERE request_id='").and_then(|one| one.strip_suffix(why)).expect(&err).to_owned());
    let kinds: String = all.site.app.space.one(&format!(
        "SELECT string_agg(n::text, ',' ORDER BY n) FROM (SELECT count(*) AS n FROM $S.ledger l JOIN $S.records r ON r.entity_key = l.entity_key
         WHERE l.request_id IN ('{}) GROUP BY r.kind) AS x", requests.collect::<Vec<_>>().join(", '")
    ));
    assert_eq!(kinds, "1,1,2");
    // Any other answers, and then the right ones.
    answers(&root, "nobody", "owner", "nobody");
    migrate(&all);
    right(&root);
    migrate(&all);
    all.site.app.activate(5);
    fine(&all, &["--active"]);
}
