//! Aiv declares every type in one form, and a type follows its name after a space.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const POLICY: &str = "entry = 'main'
[modules.main]
exports = ['main', 'across']
imports = ['aiv/console', 'domain']
grants = ['Print']
[modules.domain]
";
const MAIN: &str = "main = 1\nacross p Point = p.x\n";
const POINT: &str = "Point(x Int, y Int)\n";

fn project(domain: &str, main: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), POLICY).unwrap();
    fs::write(dir.path().join("src/domain.aivl"), domain).unwrap();
    fs::write(dir.path().join("src/main.aivl"), main).unwrap();
    dir
}

fn kit(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[track_caller]
fn accepted(dir: &TempDir) {
    let out = kit(dir.path(), &["check"], "");
    assert!(out.status.success(), "{out:?}");
}

#[track_caller]
fn refused(dir: &TempDir, code: &str) -> String {
    let out = kit(dir.path(), &["check", "--json"], "");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap_or_default();
    assert_eq!(d["code"], code, "{out:?}");
    d["message"].as_str().unwrap().to_owned()
}

const RECORD: &str = "Order(id String, total Int)";
const CHOICE: &str = "Stage = Paid | Held(String)";

/// A first guess and the habits of other languages. Each refusal prints the
/// declaration that works when it is pasted back.
#[test]
fn every_other_declaration_prints_the_accepted_one() {
    for (written, line) in [
        ("pub type Order { Order(id: String, total: Int) }", RECORD),
        ("type Order { Order(id: String, total: Int) }", RECORD),
        (
            "pub type Order {\n  Order(\n    id: String,\n    total: Int,\n  )\n}",
            RECORD,
        ),
        ("Order = Order(id: String, total: Int)", RECORD),
        ("Order = Order(id String, total Int)", RECORD),
        ("Order(id: String, total: Int)", RECORD),
        ("Order(id::String, total::Int)", RECORD),
        ("Order(id String total Int)", RECORD),
        ("Order(id String, total Int,)", RECORD),
        ("pub Order(id String, total Int)", RECORD),
        ("record Order {\n  id: String,\n  total: Int\n}", RECORD),
        ("record Order\n  id String\n  total Int", RECORD),
        ("struct Order { id: String, total: Int }", RECORD),
        ("type Order = { id: String, total: Int }", RECORD),
        ("data Order = Order { id :: String, total :: Int }", RECORD),
        ("Order = (id String, total Int)", RECORD),
        ("pub type Stage { Paid Held(String) }", CHOICE),
        ("pub type Stage {\n  Paid\n  Held(String)\n}", CHOICE),
        ("type Stage = Paid | Held(String)", CHOICE),
        ("Stage = Paid, Held(String)", CHOICE),
        ("Stage = | Paid | Held(String)", CHOICE),
        ("Stage = Paid() | Held(String)", CHOICE),
        ("enum Stage { Paid, Held(String) }", CHOICE),
        ("newtype Ticket = Ticket(String)", "Ticket(String)"),
        ("pub type Marker { Marker }", "Marker = Marker"),
        ("Marker", "Marker = Marker"),
        (
            "Pair(first a, second b)",
            "Pair(a, b) = Pair(first a, second b)",
        ),
        ("pub type Box(a) { Box(value: a) }", "Box(a) = Box(value a)"),
    ] {
        let message = refused(&project(&format!("{POINT}{written}\n"), MAIN), "P007");
        let rows = written.lines().count();
        let ends = |first: usize| match rows {
            1 => format!(" Write {line}"),
            _ => format!(" Write {line} instead of rows {first}-{}", first + rows - 1),
        };
        assert!(message.ends_with(&ends(2)), "{written}\n{message}");
        accepted(&project(&format!("{POINT}{line}\n"), MAIN));
        // The same form declares a private type beside equations.
        let beside = refused(&project(POINT, &format!("{MAIN}{written}\n")), "P007");
        assert!(beside.ends_with(&ends(3)), "{written}\n{beside}");
        accepted(&project(POINT, &format!("{MAIN}{line}\n")));
    }
}

#[test]
fn a_declaration_that_needs_a_decision_says_which() {
    for (written, code, says) in [
        ("Range(Int, Int)", "P009", "Range(low Int, high Int)"),
        ("Ticket = String", "P003", "wrap it as Ticket(String)"),
        (
            "type Lines = List(String)",
            "P003",
            "wrap it as Lines(List(String))",
        ),
        ("Order(id string)", "P003", "string is no type"),
        ("Order(id)", "P003", "id is no type"),
        ("Order(lines List<String>)", "P003", "in parentheses"),
        ("Order(lines [String])", "P003", "in parentheses"),
        (
            "Order(id String) | Other",
            "P003",
            "List alternatives after =",
        ),
        ("Stage =", "P003", "List the alternatives"),
        (
            "Stage = paid | held",
            "P003",
            "alternatives as Stage = Paid",
        ),
        ("Stage = Paid | True", "P003", "reserved"),
        (
            "pub opaque type Ticket { Ticket(String) }",
            "P007",
            "no opaque type",
        ),
        (
            "Order(id String, // note\n  total Int)",
            "P007",
            "free of comments",
        ),
    ] {
        let message = refused(&project(&format!("{POINT}{written}\n"), MAIN), code);
        assert!(message.contains(says), "{written}\n{message}");
        assert!(!message.contains(" Write Order"), "{message}");
    }
}

#[test]
fn a_type_follows_the_name_of_its_parameter() {
    for (written, line) in [
        ("f p:Point = p.x", "f p Point = p.x"),
        ("f p::Point = p.x", "f p Point = p.x"),
        ("f p: Point = p.x", "f p Point = p.x"),
        ("f p:domain.Point = p.x", "f p Point = p.x"),
        ("f(p: Point) = p.x", "f p Point = p.x"),
        ("f(p: Point) -> Int = p.x", "f p Point = p.x"),
        ("f (p Point) = p.x", "f p Point = p.x"),
        (
            "f p Point, q Point = p.x + q.x",
            "f p Point q Point = p.x + q.x",
        ),
        ("f t#(Int, String) = t.0", "f t #(Int, String) = t.0"),
        ("f x::a y::a = x == y", "f x y = x == y"),
        ("f() = 1", "f = 1"),
        ("pub f p Point = p.x", "f p Point = p.x"),
        (
            "f(x: Int)!Print = print(\"a\")",
            "f _x Int!Print = print(\"a\")",
        ),
    ] {
        // The unused parameter of the last row is another rule.
        let line = line.replace("_x", "x");
        let message = refused(&project(POINT, &format!("{MAIN}{written}\n")), "P007");
        assert!(
            message.ends_with(&format!(" Write {line}")),
            "{written}\n{message}"
        );
        accepted(&project(POINT, &format!("{MAIN}{line}\n")));
    }
    for (written, says) in [
        ("f Point = 1", "follows the name of its parameter"),
        ("f ps List<Point> = 1", "in parentheses"),
        ("f p: = 1", "Expected a type"),
    ] {
        let message = refused(&project(POINT, &format!("{MAIN}{written}\n")), "P003");
        assert!(message.contains(says), "{written}\n{message}");
    }
}

/// The kind of module decides who builds a type, so no word does.
#[test]
fn types_are_shared_alone_and_owned_beside_equations() {
    let main = "main!Print = Box(value: Point(x: 1, y: 2), label: \"a\") |> show print
across p Point = p.x
show b = case b
  Box(value: Point(x, ..), label) -> label,x |> f\"$0 $1:d\"
Box(a) = Box(value a, label String)
Tree(a) = Leaf | Node(left Tree(a), value a)
";
    let dir = project(POINT, main);
    let out = kit(dir.path(), &["run"], "");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a 1\n", "{out:?}");
    let mixed = project(&format!("{POINT}sum p Point = p.x + p.y\n"), MAIN);
    let message = refused(&mixed, "P008");
    assert!(
        message.ends_with("Move sum from domain to main."),
        "{message}"
    );
}

#[test]
fn one_repair_rewrites_declarations_on_several_rows() {
    let old = "pub type Point {\n  Point(\n    x: Int,\n    y: Int\n  )\n}\n\npub type Stage {\n  Paid\n  Held(String)\n}\n";
    let dir = project(old, MAIN);
    let read = |args: &[&str]| -> Value {
        serde_json::from_slice(&kit(dir.path(), args, "").stdout).unwrap()
    };
    let report = read(&["repair"]);
    let id = &report["diagnostics"][0]["actions"][0]["id"];
    let base = report["base"].as_str().unwrap();
    let applied = read(&["repair", "--base", base, "--apply", id.as_str().unwrap()]);
    assert_eq!(applied["ok"], true, "{applied}");
    let domain = fs::read_to_string(dir.path().join("src/domain.aivl")).unwrap();
    assert_eq!(domain, format!("{POINT}\n{CHOICE}\n"));
}

/// An annotation stays where the signature needs it and goes everywhere else.
#[test]
fn an_annotation_that_changes_no_signature_is_refused() {
    for kept in [
        "f p Point = p.x",
        "f x Int = x",
        "f _x Int = 1",
        "f a Int b = a == b",
        "f r Result(Int, String) = case r\n  Ok(n) -> n + 1\n  Error(_) -> 0",
        // Neither equation of a cycle can learn the type from the other one.
        "f x Int = g(x)\ng y = case y == y\n  True -> f(y)\n  False -> y",
        "f xs List(Int) n Int = case xs\n  [] -> n\n  [_, ..rest] -> f(rest,n)",
    ] {
        accepted(&project(POINT, &format!("{MAIN}{kept}\n")));
    }
    for (written, line) in [
        ("f x Int = x + 1", "f x = x + 1"),
        ("f s String!Print = print(s)", "f s!Print = print(s)"),
        (
            "f p Point = p == Point(x: 1, y: 2)",
            "f p = p == Point(x: 1, y: 2)",
        ),
        ("f p Point = case p\n  Point(x, ..) -> x", "f p = case p"),
        ("f n Int = g(n)\ng n = n * 2", "f n = g(n)"),
        // One of the two is enough, and one is needed.
        ("f a Int b Int = a == b", "f a b Int = a == b"),
        ("f x Int y String = x + 1", "f x y String = x + 1"),
        (
            "f xs List(Int) n Int = case xs\n  [] -> n\n  [x, ..rest] -> f(rest,n + x)",
            "f xs n = case xs",
        ),
    ] {
        let message = refused(&project(POINT, &format!("{MAIN}{written}\n")), "P010");
        assert!(
            message.ends_with(&format!(" Write {line}")),
            "{written}\n{message}"
        );
        let mut rows = written.splitn(2, '\n');
        rows.next();
        let rest = rows
            .next()
            .map_or(String::new(), |rest| format!("\n{rest}"));
        accepted(&project(POINT, &format!("{MAIN}{line}{rest}\n")));
    }
    // Any other fault comes first.
    refused(
        &project(POINT, &format!("{MAIN}f x Int = x + 1\ng = f(\"a\")\n")),
        "T001",
    );
}

/// A scoped author writes a body and cannot touch the header.
#[test]
fn a_new_body_never_fails_for_its_header() {
    let dir = project(POINT, MAIN);
    let body = "case p\n  Point(x, ..) -> x";
    let out = kit(dir.path(), &["fill", "main.across"], body);
    assert!(out.status.success(), "{out:?}");
    let ticket: Value =
        serde_json::from_slice(&kit(dir.path(), &["ticket", "main.across"], "").stdout).unwrap();
    let edits = json!([{"operation":"main.across","base":ticket["base"],"body":body}]);
    let args = ["compose", "--allow", "main.across"];
    let out = kit(dir.path(), &args, &edits.to_string());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    assert!(
        text.contains(r"across p = case p\n  Point(x, ..) -> x"),
        "{text}"
    );
    // The other way around, the Kit restores a type that the header left out.
    let short = "main = 1\nacross p q =\n  let sum = 1 + q\n  case p\n    Point(x, ..) -> x + sum\nlast p Point = p.y\n";
    let dir = project(POINT, short);
    accepted(&dir);
    let body = "p.x + q";
    let out = kit(dir.path(), &["fill", "main.across"], body);
    assert!(out.status.success(), "{out:?}");
    let ticket: Value =
        serde_json::from_slice(&kit(dir.path(), &["ticket", "main.across"], "").stdout).unwrap();
    let edits = json!([{"operation":"main.across","base":ticket["base"],"body":body}]);
    let out = kit(dir.path(), &args, &edits.to_string());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains(r"across p Point q = p.x + q\nlast p Point = p.y"),
        "{out:?}"
    );
    // Faults of the body still belong to its author.
    for (body, code) in [("p.z", "T001"), ("p |> across", "P007"), ("p", "C008")] {
        let out = kit(dir.path(), &["fill", "main.across"], body);
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], code, "{d}");
    }
}

/// A card is copied into source, so it shows a type the way source writes it.
#[test]
fn every_command_prints_a_type_after_its_name() {
    let main = "main = 1\nacross p Point order = p.x + order.total\n";
    let main = main.replace("order =", "order Order =");
    let dir = project(&format!("{POINT}{RECORD}\n{CHOICE}\n"), &main);
    let ask = |args: &[&str]| {
        let out = kit(dir.path(), args, "");
        assert!(out.status.success(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let card = ask(&["teach", "main.across"]);
    assert!(card.contains("across p Point order Order->Int"), "{card}");
    assert!(card.contains("order.total Int"), "{card}");
    let line = "main.across(p Point,order Order)->Int\n";
    assert_eq!(ask(&["describe", "main.across", "--signature"]), line);
    let found = ask(&["discover", "main.across", "--name", "Order"]);
    assert_eq!(found, "Order(id String,total Int)->Order\n");
    let types = ask(&["context", "main", "--types"]);
    assert!(
        types.contains("domain.Order(id String, total Int)"),
        "{types}"
    );
    assert!(
        types.contains("domain.Stage = Paid | Held(String)"),
        "{types}"
    );
}

/// Only the editorial module can say that a chapter was reviewed. The others hold it.
#[test]
fn only_its_module_builds_an_owned_value_or_looks_inside() {
    const CHAPTER: &str = "Reviewed(key String, title String)
Stage = Open(Int) | Closed(Int)
sample = Reviewed(key: \"c1\", title: \"The Threshold\")
retitle item title = Reviewed(..item, title)
load!Print =
  let key = print(\"c2\")
  Reviewed(key, title: \"Second\")
key item Reviewed = item.key
title item Reviewed = item.title
open n = Open(n)
count stage = case stage
  Open(n) -> n
  Closed(n) -> n
";
    let policy = "entry = 'main'\n[modules.main]\nexports = ['main']\nimports = ['aiv/console', 'chapter']\ngrants = ['Print']\n[modules.chapter]\nexports = ['sample', 'retitle', 'load', 'key', 'title', 'open', 'count']\nimports = ['aiv/console']\ngrants = ['Print']\n";
    let project = |main: &str| {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("aiv.toml"), policy).unwrap();
        fs::write(dir.path().join("src/chapter.aivl"), CHAPTER).unwrap();
        fs::write(dir.path().join("src/main.aivl"), main).unwrap();
        dir
    };
    // Any module names the type, holds its values, compares them and passes them on. A
    // helper type can have the name of one that another module owns.
    let holds = "Stage = Draft | Final
Shelf(item Reviewed, stage Stage)
main!Print =
  let shelf = Shelf(item: chapter.sample, stage: Final)
  let same = shelf.item == chapter.sample && shelf.stage == Final
  let _ = shelf.item |> chapter.title print
  same -> chapter.load() |> chapter.key print
  _ -> print(\"changed\")
";
    let out = kit(project(holds).path(), &["run"], "");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "The Threshold\nc2\nc2\n",
        "{out:?}"
    );
    let builds = "Only chapter builds Reviewed. Call chapter.sample, chapter.retitle(item,title) or chapter.load().";
    let reads =
        "Only chapter looks inside Reviewed. Call chapter.key(item) or chapter.title(item).";
    let title = "Only chapter looks inside Reviewed. Call chapter.title(item).";
    let stage = "Only chapter builds Stage. Call chapter.open(n).";
    let inside = "main = inside(chapter.sample)\ninside item";
    for (main, code, message) in [
        (
            "main =\n  let item = Reviewed(key: \"x\", title: \"Forged\")\n  chapter.title(item)\n".to_owned(),
            "T008",
            builds,
        ),
        (
            "main =\n  let item = chapter.Reviewed(key: \"x\", title: \"Forged\")\n  chapter.title(item)\n".to_owned(),
            "T008",
            builds,
        ),
        (
            "main =\n  let item = Reviewed(..chapter.sample, title: \"Forged\")\n  chapter.title(item)\n".to_owned(),
            "T008",
            builds,
        ),
        // The equation that has the name of the field is the one to call.
        (format!("{inside} Reviewed = item.title\n"), "T009", title),
        (
            format!("{inside} = case item\n  Reviewed(title, ..) -> title\n"),
            "T009",
            reads,
        ),
        (
            format!("{inside} = case item\n  chapter.Reviewed(title, ..) -> title\n"),
            "T009",
            reads,
        ),
        // The constructors of a choice are owned like a record.
        ("main = chapter.count(Closed(1))\n".to_owned(), "T008", stage),
        (
            "main = f(chapter.sample)\nf item = case item, chapter.open(1)\n  _, Closed(_) -> 1\n  _, _ -> 2\n".to_owned(),
            "T009",
            "Only chapter looks inside Stage. Call chapter.count(stage).",
        ),
    ] {
        assert_eq!(refused(&project(&main), code), message, "{main}");
    }
    // One round names both attempts, each with its own code.
    let both = "main = 1\nf stage = case stage\n  Closed(_) -> 1\n  _ -> 2\ng n = chapter.count(Open(n))\n";
    let text = refused(&project(both), "T009");
    assert!(
        text.contains("Then T008 at 5: Only chapter builds Stage."),
        "{text}"
    );
    let shown = kit(project(holds).path(), &["context", "main"], "");
    let shown = String::from_utf8(shown.stdout).unwrap();
    assert!(!shown.contains("key String"), "{shown}");
}

/// The host builds the values that it reads, so it accepts no owned type.
#[test]
fn the_kit_never_builds_an_owned_value() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), "entry = 'main'\n[modules.main]\nexports = ['main']\n[modules.chapter]\nexports = ['ready', 'sample']\n").unwrap();
    fs::write(dir.path().join("src/main.aivl"), "main = Nil\n").unwrap();
    fs::write(dir.path().join("src/chapter.aivl"), "Reviewed(key String, author String)\nsample = Reviewed(key: \"a\", author: \"ana\")\nready who item Reviewed =\n  who == item.author -> False\n  _ -> item.key != \"\"\n").unwrap();
    let cases = r#"[{"operation":"chapter.ready","actor":"who","author":"item.author","cases":[{"name":"a","actor":"bo","author":"ana","given":{"item":{"key":"forged"}},"expect":true}]}]"#;
    fs::write(dir.path().join("cases.json"), cases).unwrap();
    let file = dir.path().join("cases.json");
    let out = kit(
        dir.path(),
        &["check-rule", "--cases", file.to_str().unwrap()],
        "",
    );
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "D004", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("Reviewed belongs to chapter, and only its equations build one."),
        "{message}"
    );
}

/// Every place where an expression or a pattern can stand, times the three acts that
/// belong to the module of the type. Each program is refused outside that module, and the
/// same program inside it checks, so no refusal comes from the shape of the program.
#[test]
fn an_owned_type_is_closed_in_every_position() {
    const TYPES: &str = "Reviewed(key String, title String)\nStage = Open(Int) | Gone\n";
    const OWNER: &str = "sample = Reviewed(key: \"c1\", title: \"One\")\nstage = Open(1)\nkey item Reviewed = item.key\ncount stage = case stage\n  Open(n) -> n\n  Gone -> 0\n";
    const EXPRESSIONS: [&str; 17] = [
        "  E == E -> 1\n  _ -> 0",
        "  !(E == E) -> 1\n  _ -> 0",
        "  1 > 2 || E == E -> 1\n  _ -> 0",
        "  1 > 2 -> keep([E])\n  _ -> 0",
        "  1 > 2 -> 1\n  _ -> keep([E])",
        "  let x = E\n  keep(x)",
        " keep(#(E,1))",
        " keep([E])",
        " keep([#(1,[E])])",
        " keep([Box(E)])",
        " keep([item == item, E == E])",
        " case E\n  _ -> 1",
        " case 1\n  1 -> keep([E])\n  _ -> 0",
        " case 1\n  n if E == E -> n\n  _ -> 0",
        " case 1\n  n if n > 2 || !(E == E) -> n\n  _ -> 0",
        " case 1\n  n if #(E,1) == #(E,1) -> n\n  _ -> 0",
        " case 1\n  n if [E] == [E] -> n\n  _ -> 0",
    ];
    // Each pattern takes the value `V` in the same shape.
    const PATTERNS: [(&str, &str); 8] = [
        ("V", "P -> 1"),
        ("V", "P if 1 > 0 -> 1"),
        ("V", "P as all -> keep(all)"),
        ("#(V,1)", "#(P,1) -> 1"),
        ("[V]", "[P, ..] -> 1"),
        ("[#(1,V)]", "[#(1,P)] -> 1"),
        ("Box(V)", "Box(P) -> 1"),
        ("Ok(V)", "Ok(P) -> 1"),
    ];
    const HELP: &str = "Box(x) = Box(x)\nkeep _x = 1\n";
    let check = |main: &str, outside: bool| {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        let (policy, source) = match outside {
            true => (
                "entry='main'\n[modules.main]\nexports=['main']\nimports=['chapter']\n[modules.chapter]\nexports=['sample','stage','key','count']\n",
                format!("{HELP}{main}"),
            ),
            false => (
                "entry='main'\n[modules.main]\nexports=['main']\n",
                format!("{TYPES}{HELP}{OWNER}{main}"),
            ),
        };
        fs::write(dir.path().join("aiv.toml"), policy).unwrap();
        fs::write(dir.path().join("src/main.aivl"), source).unwrap();
        if outside {
            fs::write(
                dir.path().join("src/chapter.aivl"),
                format!("{TYPES}{OWNER}"),
            )
            .unwrap();
        }
        let out = kit(dir.path(), &["check", "--json"], "");
        match out.status.success() {
            true => "OK".to_owned(),
            false => {
                let error: Value = serde_json::from_slice(&out.stderr).unwrap();
                format!("{} {}", error["code"].as_str().unwrap(), error["message"])
            }
        }
    };
    let mut programs = Vec::new();
    for (act, code) in [
        ("Reviewed(key: \"c1\", title: \"One\")", "T008"),
        ("Reviewed(..item, title: \"Two\")", "T008"),
        ("Open(1)", "T008"),
        ("Gone", "T008"),
        ("item.title", "T009"),
    ] {
        for shape in EXPRESSIONS {
            // A guard has no record update in any module, and it reads a field alone.
            let whole = shape.contains(" if #(") || shape.contains(" if [");
            if shape.contains(" if ") && act.contains("..") || whole && act.contains('.') {
                continue;
            }
            let body = shape.replace('E', act);
            let lines = if body.starts_with("  ") { "\n" } else { "" };
            programs.push((format!("probe item Reviewed ={lines}{body}\n"), code));
        }
    }
    programs.push(("probe item Reviewed = 1 |> Open keep\n".into(), "T008"));
    programs.push((
        "probe item Reviewed = 1 |> Open keep_all(2)\nkeep_all _x n = n\n".into(),
        "T008",
    ));
    programs.push((
        "probe item Reviewed = item.title |> keep keep\n".into(),
        "T009",
    ));
    for (value, pattern) in [
        ("item", "Reviewed(key, ..)"),
        ("item", "Reviewed(..)"),
        ("OWNERstage", "Open(_)"),
        ("OWNERstage", "Gone"),
    ] {
        for (subject, row) in PATTERNS {
            let subject = subject.replace('V', value);
            let row = row
                .replace('P', pattern)
                .replace("key, ..) -> 1", "key, ..) -> keep(key)");
            programs.push((
                format!("probe item Reviewed = case {subject}\n  {row}\n  _ -> 0\n"),
                "T009",
            ));
        }
    }
    let count = programs.len();
    std::thread::scope(|scope| {
        let mut parts: Vec<Vec<_>> = (0..6).map(|_| Vec::new()).collect();
        for (i, program) in programs.into_iter().enumerate() {
            parts[i % 6].push(program);
        }
        for part in parts {
            scope.spawn(|| {
                for (probe, code) in part {
                    let probe = probe.as_str();
                    let inside = format!("main = probe(sample)\n{}", probe.replace("OWNER", ""));
                    let said = check(&inside, false);
                    // P010 is the last rule, so a program that gets there passed the others.
                    assert!(said == "OK" || said.starts_with("P010"), "{inside}\n{said}");
                    let outside = format!(
                        "main = probe(chapter.sample)\n{}",
                        probe.replace("OWNER", "chapter.")
                    );
                    let said = check(&outside, true);
                    assert!(said.starts_with(code), "{outside}\n{said}");
                }
            });
        }
    });
    assert!(count > 100, "{count}");
}
