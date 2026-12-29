//! The number that a person gets with a record. It counts the changes that they could see, so nobody
//! learns from it that something hidden has changed, and a change of something hidden is no conflict.
use super::kinds::Site;
use crate::projects;
use serde_json::{Value, json};
use std::path::Path;

const MAIN: &str = "/shops/main";
/// Nobody, and whoever has these roles in the shop, from the lowest reader to the owner.
const READERS: [&str; 4] = ["", "member", "editor", "owner"];

/// This operator-created shop lets editors write. Its editor versions have
/// their own range even when the owner and editor saw the same changes.
fn shop_versions([public, member, editor, owner]: [i64; 4]) -> [i64; 4] {
    [public, member, 500_000_000 + editor, owner]
}

/// A shop with a field for each reader. The name is public, as before.
fn fields(root: &Path) {
    projects::edit(root, "src/domain.aivl", "Shop(name String, open Bool)", "Shop(name String, open Bool, hours String, staff String, safe String)");
    projects::fill(root, "access/shop", &["write.by=editor", "hours=member", "staff=editor", "safe=owner"]);
}

fn shop(change: impl FnOnce(&Path)) -> Site {
    let first = json!({"name":"Tea","open":true,"hours":"9","staff":"Eve","safe":"desk"});
    Site::new("shop", first, &["bob"], |root| {
        fields(root);
        change(root);
    })
}

impl Site {
    /// What this person gets of a record: its number and the value.
    fn gets(&self, name: &str, path: &str) -> (i64, Value) {
        let (code, answer) = self.ask(name, "GET", path, &Value::Null);
        assert_eq!(code, 200, "{name} {path} {answer}");
        (answer["version"].as_i64().unwrap(), answer["value"].clone())
    }

    fn numbers(&self, path: &str) -> [i64; 4] {
        READERS.map(|name| self.gets(name, path).0)
    }

    /// A person gives one field another value, and sends what they read with it.
    fn sets(&self, name: &str, id: &str, field: &str, text: &str) -> (u16, Value) {
        let (number, mut value) = self.gets(name, MAIN);
        value[field] = json!(text);
        self.ask(name, "PUT", MAIN, &json!({"id":id,"version":number,"value":value}))
    }

    fn rows(&mut self) -> i64 {
        self.app.space.one("SELECT count(*) FROM $S.ledger")
    }
}

/// Between two changes that a reader sees lie others that they do not see, and their number goes up
/// by one all the same. How many versions there are only the table says.
#[test]
fn a_number_counts_what_its_reader_could_see() {
    let mut site = shop(|_| {});
    assert_eq!(site.numbers(MAIN), [1, 1, 500_000_001, 1]);
    let steps = [
        ("safe", "box", [1, 1, 1, 2]), ("staff", "Bob", [1, 1, 2, 3]), ("safe", "tin", [1, 1, 2, 4]), ("hours", "10", [1, 2, 3, 5]),
        ("staff", "Ann", [1, 2, 4, 6]), ("name", "Teas", [2, 3, 5, 7]), ("safe", "jar", [2, 3, 5, 8]), ("name", "Tea", [3, 4, 6, 9]),
    ];
    for (at, (field, text, numbers)) in steps.into_iter().enumerate() {
        let (code, receipt) = site.sets("owner", &format!("step{at}"), field, text);
        assert_eq!((code, &receipt["version"]), (200, &json!(numbers[3])), "{field} {text}");
        assert_eq!(site.numbers(MAIN), shop_versions(numbers), "{field} {text}");
    }
    // The same value once more is a version for the table, and a change for nobody.
    assert_eq!(site.sets("owner", "same", "name", "Tea").1["version"], 9);
    let last = shop_versions([3, 4, 6, 9]);
    assert_eq!(site.numbers(MAIN), last);
    assert_eq!(site.rows(), 10);
    // A list says the same as the record, and so does a page.
    for (name, number) in READERS.iter().zip(last).skip(1) {
        let (_, list) = site.ask(name, "GET", "/shops", &Value::Null);
        assert_eq!(list["items"], json!([{"key":"main","version":number}]), "{name}");
    }

    // Another form opens the field of the staff to members and to nobody else. The numbers stay, until
    // the next change that somebody sees.
    projects::fill(site.app.project(), "access/shop", &["staff=member", "hours=owner"]);
    site.app.activate(1);
    site.host = site.app.serve();
    assert_eq!(site.numbers(MAIN), last);
    assert_eq!(site.gets("member", MAIN).1, json!({"name":"Tea","open":true,"staff":"Ann"}));
    assert_eq!(site.sets("owner", "opened", "staff", "Eve").0, 200);
    assert_eq!(site.numbers(MAIN), shop_versions([3, 5, 7, 10]));
    assert_eq!(site.sets("owner", "closed", "hours", "11").0, 200);
    assert_eq!(site.numbers(MAIN), shop_versions([3, 5, 7, 11]));
}

/// Whoever changes a record is refused if somebody has changed something that they read. If it was
/// hidden from them, their fields are stored, and the hidden ones stay as they are.
#[test]
fn only_a_change_that_somebody_could_see_is_in_the_way() {
    let site = shop(|_| {});
    let (number, mut value) = site.gets("editor", MAIN);
    assert_eq!((number, value.get("safe")), (500_000_001, None));
    let mut put = |id: &str, number: i64, hours: &str| {
        value["hours"] = json!(hours);
        site.ask("editor", "PUT", MAIN, &json!({"id":id,"version":number,"value":value}))
    };
    // Two hidden changes. The editor knows nothing of them, and neither does the answer.
    for text in ["box", "tin"] {
        assert_eq!(site.sets("owner", text, "safe", text).0, 200);
    }
    let first = put("mine", number, "10");
    assert_eq!(first, (200, json!({"commit":true,"id":"mine","key":"main","version":500_000_002})));
    let whole = json!({"name":"Tea","open":true,"hours":"10","staff":"Eve","safe":"tin"});
    assert_eq!(site.gets("owner", MAIN), (4, whole.clone()));
    // The owner wrote over what they had seen before the editor did.
    let late = json!({"id":"late","version":3,"value":{"name":"Tea","open":true,"hours":"9","staff":"Eve","safe":"jar"}});
    site.denied("owner", "PUT", MAIN, late);
    // A change that the editor could see stays in the way, and so does a number of nobody.
    assert_eq!(site.sets("owner", "staff", "staff", "Bob").0, 200);
    assert_eq!(put("mine", number, "10"), first);
    for number in [1, 2, 3, 4, 5, 99, 500_000_001, 500_000_002, 500_000_004] {
        assert_eq!(put(&format!("old{number}"), number, "11").0, 403, "{number}");
    }
    assert_eq!(site.gets("owner", MAIN).1["hours"], "10");
    // Their own number says nothing to anybody else.
    assert_eq!(site.numbers(MAIN), [1, 2, 500_000_003, 5]);
}

/// A request that comes again has one effect and one answer, also when its number is still the one of
/// today, because whoever sent it saw no change.
#[test]
fn a_repeated_request_is_known_by_its_id() {
    // Only the owner of a diary reads its text. The owner of the practice writes there, and sees none of it.
    let mut site = Site::new("practice", json!({"name":"Main","phone":"111"}), &[], |root| projects::fill(root, "access/diary", &["text=owner"]));
    let make = |path: &str, id: &str, value: Value| site.done("editor", "POST", path, json!({"id":id,"value":value}));
    let client = make("/clients", "client", json!({"practice":"main","name":"A"}));
    let [one, two] = ["1", "2"].map(|phone| {
        let value = json!({"practice":"main","client":client,"total":5,"phone":phone,"address":null,"remark":null});
        make("/bills", phone, value)
    });
    let diary = format!("/diaries/{}", make("/diaries", "diary", json!({"practice":"main","text":"Dear diary"})));
    let copy = |site: &Site, name: &str, id: &str, number: i64, bill: &str| {
        site.ask(name, "POST", &format!("{diary}/copy"), &json!({"id":id,"version":number,"input":{"bill":bill}}))
    };
    let before = site.rows();
    let first = copy(&site, "owner", "one", 1, &one);
    assert_eq!((first.0, &first.1["version"]), (200, &json!(1)), "{}", first.1);
    assert_eq!((site.gets("owner", &diary), site.gets("editor", &diary).0), ((1, json!({"practice":"main"})), 2));
    assert_eq!(copy(&site, "owner", "one", 1, &one), first);
    // The same id with something else is no repetition. Another id with the same number is a new request.
    assert_eq!(copy(&site, "owner", "one", 1, &two).0, 403);
    assert_eq!(copy(&site, "owner", "two", 1, &two).0, 200);
    assert_eq!((site.rows(), site.gets("editor", &diary)), (before + 2, (3, json!({"practice":"main","text":"2, nothing, nothing"}))));
    // After the change of somebody else both requests still have their first answer.
    assert_eq!(copy(&site, "editor", "mine", 3, &one).1["version"], 4);
    assert_eq!(copy(&site, "owner", "one", 1, &one), first);
    assert_eq!(copy(&site, "editor", "mine", 3, &one).1["version"], 4);
    assert_eq!((site.rows(), site.gets("editor", &diary).0), (before + 3, 4));

    // The same for a plain change that its sender sees.
    let bill = format!("/bills/{one}");
    let put = |site: &Site, id: &str, number: i64, total: i64| {
        let value = json!({"practice":"main","client":client,"total":total,"phone":"1","address":null,"remark":null});
        site.ask("editor", "PUT", &bill, &json!({"id":id,"version":number,"value":value}))
    };
    let first = put(&site, "put", 1, 6);
    assert_eq!((first.0, &first.1["version"]), (200, &json!(2)));
    assert_eq!((put(&site, "put", 1, 6), put(&site, "next", 2, 7).0, put(&site, "put", 1, 6)), (first.clone(), 200, first));
    assert_eq!((put(&site, "put", 1, 7).0, put(&site, "put", 3, 6).1["version"].clone()), (403, json!(4)));
}

/// A post that everybody sees from today on is a first version for them, however often it changed
/// before, and so is a comment that lay below it.
#[test]
fn what_was_a_draft_begins_with_one_for_everybody() {
    let site = Site::new("blog", json!({"name":"News"}), &["ana"], |_| {});
    let post = |body: &str, status: &str| json!({"blog":"main","slug":"one","title":"One","body":body,"status":status});
    let path = format!("/posts/{}", site.done("editor", "POST", "/posts", json!({"id":"post","value":post("0", "Draft")})));
    let key = path.rsplit('/').next().unwrap();
    let write = |id: &str, name: &str, path: &str, value: Value| {
        let number = site.gets(name, path).0;
        site.done(name, "PUT", path, json!({"id":id,"version":number,"value":value}));
    };
    let note = |text: &str| json!({"post":key,"text":text});
    let comment = format!("/comments/{}", site.done("member", "POST", "/comments", json!({"id":"comment","value":note("0")})));
    for at in 1..=5 {
        write(&format!("draft{at}"), "editor", &path, post(&at.to_string(), "Draft"));
        write(&format!("note{at}"), "member", &comment, note(&at.to_string()));
    }
    for hidden in [&path, &comment] {
        assert!(site.read("", hidden).is_none() && site.read("ana", hidden).is_none());
    }
    assert_eq!((site.gets("editor", &path).0, site.gets("member", &comment).0), (6, 6));
    write("publish", "editor", &path, post("5", "Published"));
    for name in ["", "ana"] {
        assert_eq!((site.gets(name, &path).0, site.gets(name, &comment).0), (1, 1), "{name}");
    }
    let (_, list) = site.ask("", "GET", "/comments?public=true&within=KEY".replace("KEY", key).as_str(), &Value::Null);
    assert_eq!(list["items"][0]["version"], 1, "{list}");
    // From here on each change counts, and taking the post away for a while is two of them.
    write("more", "editor", &path, post("6", "Published"));
    write("again", "member", &comment, note("6"));
    assert_eq!((site.gets("", &path).0, site.gets("", &comment).0), (2, 2));
    for (at, (body, status)) in [("6", "Draft"), ("7", "Draft"), ("8", "Draft"), ("8", "Published")].into_iter().enumerate() {
        write(&format!("back{at}"), "editor", &path, post(body, status));
    }
    assert_eq!((site.gets("", &path).0, site.gets("editor", &path).0), (4, 12));
}

/// Whoever fills up the fields that they read finds out how long a hidden one is, but not better than
/// its rounded size.
#[test]
fn a_full_record_tells_only_roughly_how_much_is_hidden() {
    let site = shop(|_| {});
    // Both texts are rounded up to the same size, and the third one to the next.
    let mut fits = Vec::new();
    for (at, length) in [37_000, 40_000, 41_500].into_iter().enumerate() {
        assert_eq!(site.sets("owner", &format!("safe{at}"), "safe", &"s".repeat(length)).0, 200);
        let full = |size: usize| site.sets("editor", &format!("full{at}-{size}"), "staff", &"e".repeat(size)).0;
        let (mut low, mut high) = (900_000, 1_048_576);
        while high - low > 1 {
            let size = (low + high) / 2;
            match full(size) {
                200 => low = size,
                code => {
                    assert_eq!(code, 403);
                    high = size;
                }
            }
        }
        fits.push(low);
        assert_eq!(site.sets("editor", &format!("small{at}"), "staff", "Eve").0, 200);
    }
    assert!(fits[0] == fits[1] && fits[1] - fits[2] == 4096, "{fits:?}");
}
