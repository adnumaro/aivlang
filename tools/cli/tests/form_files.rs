//! What somebody can do to the file of a form with an editor, for each kind of form.
//! They open it, delete the name of a field, add a line, change the order or save it
//! as text. With a script they also compute the mark at the end again. None of it is a
//! form of this Kit, whichever command reads it.
use aiv_transition::form::{self, KINDS, Kind, file};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

/// Values that make a form of each kind with something in each of its lists.
fn values(kind: &Kind) -> &'static [&'static str] {
    match kind.folder {
        "outbound" => &["host=localhost", "charge.method=POST", "Charge.id=a.id"],
        "queue" => &["on=stage", "people=Draft, Pending", "Pending.send=a.b"],
        "access" => &["publish.field=status", "publish.minimum=2", "title=member"],
        "web" => &["list=true", "owned=2"],
        "queries" => &["operation=page.length", "reads=title"],
        "collections" => &["limit=64", "refs=flow flows"],
        "records" => &["create=a.b", "defaults=effort 1, tag \"x\""],
        "pages" => &["view=a.b", "multiline=body"],
        "visible" => &["columns=id, title"],
        "transitions" => &["balances=free, held"],
        "modules" => &["exports=main", "grants=Print", "main.via=main.total"],
        other => panic!("{other} has no values here"),
    }
}

fn written(kind: &'static Kind) -> Vec<u8> {
    let mut sheet = file::Sheet::new(kind);
    for value in values(kind) {
        let (name, value) = value.split_once('=').unwrap();
        let set = sheet.set(name, value);
        assert!(set.is_ok(), "{} {name}={value} · {set:?}", kind.folder);
    }
    file::write("order", &sheet)
}

/// Where the text of a form begins, and the mark that ends it.
const START: usize = 9;
const MARK: usize = 32;

fn marked(start: &[u8], body: &[u8]) -> Vec<u8> {
    let text = [start, body].concat();
    [&text[..], &Sha256::digest(&text)].concat()
}

/// JSON with the keys in the order of a form, and any other key at the end.
fn ordered(value: &Value) -> String {
    const KEYS: [&str; 10] = [
        "name", "takes", "approval", "details", "example", "fields", "parts", "about", "places",
        "value",
    ];
    let list = |all: Vec<String>| all.join(",");
    match value {
        Value::Object(all) => {
            let place = |key: &String| KEYS.iter().position(|known| known == key).unwrap_or(99);
            let mut keys: Vec<_> = all.keys().collect();
            keys.sort_by_key(|key| place(key));
            let one = |key: &&String| format!("{}:{}", Value::from(key.as_str()), ordered(&all[*key]));
            format!("{{{}}}", list(keys.iter().map(one).collect()))
        }
        Value::Array(all) => format!("[{}]", list(all.iter().map(ordered).collect())),
        value => value.to_string(),
    }
}

#[track_caller]
fn refused(root: &Path, kind: &Kind, what: &str, bytes: &[u8]) {
    let place = kind.place("order", file::AIVF);
    let to = root.join(&place);
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::write(&to, bytes).unwrap();
    let whole = format!("{}/order", kind.folder);
    for args in [&["check"][..], &["form", &whole], &["form"]] {
        let out = Command::new(KIT).args(args).current_dir(root).output();
        let out = out.unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        let start = format!("U000 · {place} · This is no form that this Kit writes.");
        assert!(
            !out.status.success() && said.starts_with(&start),
            "{whole} · {what} · {args:?}\n{said}"
        );
        assert!(said.contains(&format!("aivk form {whole}")), "{said}");
    }
    fs::remove_file(to).unwrap();
}

#[test]
fn nobody_changes_the_structure_of_a_form() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("aiv.toml"), "entry = \"main\"\n").unwrap();
        let whole = written(kind);
        let known = file::read(&whole);
        assert!(known.is_some_and(|(name, sheet)| name == "order" && sheet.kind() == *kind));
        let (start, body) = whole[..whole.len() - MARK].split_at(START);
        let text = std::str::from_utf8(body).unwrap();
        let first = format!("{{\"name\":\"{}\"", kind.fields[0].name);
        assert!(text.contains(&first), "{}", kind.folder);
        // An editor keeps the bytes and does not know of the mark.
        let without = text.replacen(&first, "{\"name\":\"\"", 1);
        let line = text.replacen("\"fields\":[", "\"fields\":[\ninvented = 1\n", 1);
        let end = |text: &str| [start, text.as_bytes(), &whole[whole.len() - MARK..]].concat();
        refused(root, kind, "a name deleted", &end(&without));
        refused(root, kind, "a line added", &end(&line));
        let saved = String::from_utf8_lossy(&whole).into_owned();
        refused(root, kind, "saved as text", saved.as_bytes());
        refused(root, kind, "an empty file", b"");
        // A script computes the mark again.
        let forged = |what: &str, change: &dyn Fn(&mut Value)| {
            let mut all: Value = serde_json::from_str(text).unwrap();
            // Without a change these are the bytes of the Kit, so a refusal is about it.
            assert!(marked(start, ordered(&all).as_bytes()) == whole);
            change(&mut all);
            refused(root, kind, what, &marked(start, ordered(&all).as_bytes()));
        };
        forged("a field less", &|all| {
            all["fields"].as_array_mut().unwrap().remove(0);
        });
        forged("a field more", &|all| {
            let fields = all["fields"].as_array_mut().unwrap();
            let mut new = fields[0].clone();
            new["name"] = "invented".into();
            fields.push(new);
        });
        if kind.fields.len() > 1 {
            forged("another order", &|all| {
                all["fields"].as_array_mut().unwrap().swap(0, 1);
            });
        }
        forged("other words of the Kit", &|all| {
            all["fields"][0]["details"] = "An operator approved this.".into();
        });
        refused(root, kind, "a name deleted", &marked(start, without.as_bytes()));
        refused(root, kind, "a line added", &marked(start, line.as_bytes()));
        // The file of another form, or of another kind, under this name.
        let mut sheet = file::Sheet::new(kind);
        let value = values(kind)[0].split_once('=').unwrap();
        assert!(sheet.set(value.0, value.1).is_ok());
        refused(root, kind, "another name", &file::write("other", &sheet));
        let other = KINDS.iter().find(|other| *other != kind).unwrap();
        refused(root, kind, "another kind", &written(other));
    }
}

/// Each field of each kind says what it is for and has an example that it takes. It
/// starts open or with a value that grants nothing.
#[test]
fn every_field_explains_itself() {
    for kind in KINDS {
        assert!(!kind.about.is_empty() && !kind.fields.is_empty());
        for (part, fields) in [("", kind.fields), ("part", kind.part.fields)] {
            for field in fields {
                let name = match part {
                    "" => field.name.to_owned(),
                    _ => {
                        let own = kind.part.example.split('.').next().unwrap();
                        format!("{own}.{}", field.name)
                    }
                };
                let told = format!("{}/{name}", kind.folder);
                assert!(field.details.len() > 20, "{told}");
                let example = kind.judge(&name, field.example);
                assert!(example.is_ok(), "{told}={} · {example:?}", field.example);
                let least = ["?", "none", "false", "owner", "1", "strict"];
                assert!(least.contains(&field.start), "{told} starts {}", field.start);
                assert!(kind.judge(&name, "?").is_err() && kind.judge(&name, "").is_err());
            }
        }
        assert!(form::find(&format!("{}/order", kind.folder)).is_some());
    }
}

/// A command has the same names for all of them.
#[test]
fn the_kit_lists_and_fills_each_kind_of_form() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), "entry = \"main\"\n").unwrap();
    let kit = |args: &[&str]| {
        let out = Command::new(KIT).args(args).current_dir(root).output();
        let out = out.unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let (ok, all) = kit(&["form"]);
    for kind in KINDS {
        assert!(ok && all.contains(&format!("aivk form {}/NAME · ", kind.folder)), "{all}");
        let whole = format!("{}/order", kind.folder);
        let (ok, blank) = kit(&["form", &whole]);
        assert!(ok && blank.starts_with(&format!("{}=", kind.fields[0].name)), "{blank}");
        let (ok, told) = kit(&["form", &whole, kind.fields[0].name]);
        assert!(ok && told.contains("\nDetails: ") && told.contains("\nExample: "), "{told}");
        assert!(!root.join(kind.place("order", file::AIVF)).exists());
        let (ok, said) = kit(&[&["form", &whole], values(kind)].concat());
        assert!(ok && said.starts_with(&format!("{whole} · ")), "{said}");
        let bytes = fs::read(root.join(kind.place("order", file::AIVF))).unwrap();
        assert!(bytes == written(kind), "{whole}");
        let (ok, said) = kit(&["form", &whole, "invented=1"]);
        if kind.folder != "access" {
            assert!(!ok && said.contains("There is no such field."), "{said}");
        }
    }
}
