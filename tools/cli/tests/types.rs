//! Aiv declares every type in one form, and a type follows its name after a space.
mod projects;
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
calls = []
grants = ['Print']
[modules.domain]
";
const MAIN: &str = "main = 1\nacross p Point = p.x\n";
const POINT: &str = "Point(x Int, y Int)\n";

fn project(domain: &str, main: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    projects::modules(&dir.path(), &POLICY);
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

/// What `build` leaves in a file. The Kit accepts the program, and without Erlang the build
/// stops after the files.
#[track_caller]
fn built(dir: &TempDir, file: &str) -> String {
    let kit = |command: &str| {
        let mut kit = Command::new(env!("CARGO_BIN_EXE_aivk"));
        let kit = kit.current_dir(dir.path()).arg(command).env("PATH", "");
        kit.output().unwrap()
    };
    let out = kit("check");
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    kit("build");
    fs::read_to_string(dir.path().join(file)).unwrap()
}

const RECORD: &str = "Order(id String, total Int)";
const CHOICE: &str = "Stage = Paid | Held(String)";

/// A first guess and the habits of other languages. The Kit writes the declaration.
#[test]
fn every_other_declaration_becomes_the_accepted_one() {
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
        let dir = project(&format!("{POINT}{written}\n"), MAIN);
        let domain = built(&dir, "src/domain.aivl");
        assert_eq!(domain, format!("{POINT}{line}\n"), "{written}");
        // The same form declares a private type beside equations.
        let beside = project(POINT, &format!("{MAIN}{written}\n"));
        let main = built(&beside, "src/main.aivl");
        assert_eq!(main, format!("{MAIN}{line}\n"), "{written}");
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
        ("Order(id string)", "P003", "string is not a type"),
        ("Order(id)", "P003", "id is not a type"),
        ("Order(lines [String, Int])", "P003", "in parentheses"),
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
        ("f t (Int, String) = t.0", "f t #(Int, String) = t.0"),
        ("f x::a y::a = x == y", "f x y = x == y"),
        ("f() = 1", "f = 1"),
        ("pub f p Point = p.x", "f p Point = p.x"),
        (
            "f(x: Int)!Print = print(\"a\")",
            "f x Int!Print = print(\"a\")",
        ),
    ] {
        let dir = project(POINT, &format!("{MAIN}{written}\n"));
        let main = built(&dir, "src/main.aivl");
        assert_eq!(main, format!("{MAIN}{line}\n"), "{written}");
    }
    for (written, says) in [
        ("f Point = 1", "follows the name of its parameter"),
        ("f ps [Point, Int] = 1", "in parentheses"),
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
fn declarations_on_several_rows_become_one_row_each() {
    let old = "pub type Point {\n  Point(\n    x: Int,\n    y: Int\n  )\n}\n\npub type Stage {\n  Paid\n  Held(String)\n}\n";
    let dir = project(old, MAIN);
    let domain = built(&dir, "src/domain.aivl");
    assert_eq!(domain, format!("{POINT}\n{CHOICE}\n"));
}

/// An annotation stays where the signature needs it and goes everywhere else.
#[test]
fn an_annotation_that_changes_no_signature_goes() {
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
        let rest = written.split_once('\n');
        let rest = rest.map_or(String::new(), |(_, rest)| format!("\n{rest}"));
        let dir = project(POINT, &format!("{MAIN}{written}\n"));
        let main = built(&dir, "src/main.aivl");
        assert_eq!(main, format!("{MAIN}{line}{rest}\n"), "{written}");
    }
    // Any other fault says nothing about it.
    let message = refused(
        &project(POINT, &format!("{MAIN}f x Int = x + 1\ng = f(\"a\")\n")),
        "T001",
    );
    assert!(!message.contains("annotation"), "{message}");
}

/// What the Kit learns about one equation holds beside what it learns about the others.
#[test]
fn annotations_of_several_equations_go_in_one_build() {
    for (written, corrected) in [
        // The caller keeps the type of the equation that it calls.
        ("f n Int = g(n)\ng n Int = n * 2", "f n = g(n)\ng n = n * 2"),
        // Two equations that call each other, and neither needs its annotation.
        (
            "f n Int = case n > 0\n  True -> g(n - 1)\n  False -> 0\ng n Int = f(n)",
            "f n = case n > 0\n  True -> g(n - 1)\n  False -> 0\ng n = f(n)",
        ),
        // A type that stays open is the same one without the annotation.
        ("f a b Int = #(a, b + 1)", "f a b = #(a, b + 1)"),
        // The name of another equation is no name that the Kit takes to ask.
        ("f x Int = x + 1\nf_probe y = y", "f x = x + 1\nf_probe y = y"),
        ("f_probe y = y\nf x Int = x + 1", "f_probe y = y\nf x = x + 1"),
    ] {
        let dir = project(POINT, &format!("{MAIN}{written}\n"));
        let main = built(&dir, "src/main.aivl");
        assert_eq!(main, format!("{MAIN}{corrected}\n"), "{written}");
    }
}

/// Each equation of a long module loses the annotation that says nothing and keeps the
/// one that its signature needs.
#[test]
fn a_module_with_300_annotated_equations_keeps_what_each_needs() {
    let equations = |first: &str| {
        let equation = |n| format!("f{n} a{first} b #(Int, Int) = a + b.0 + {n}\n");
        (0..300).map(equation).collect::<String>()
    };
    let dir = project(POINT, &format!("{MAIN}{}", equations(" Int")));
    let main = built(&dir, "src/main.aivl");
    assert_eq!(main, format!("{MAIN}{}", equations("")));
    // Nothing is left to correct.
    accepted(&dir);
    assert_eq!(built(&dir, "src/main.aivl"), main);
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
    let short = "main = 1\nacross p q =\n  sum = 1 + q\n  case p\n    Point(x, ..) -> x + sum\nlast p Point = p.y\n";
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
    for (body, code) in [("p.z", "T001"), ("p |> across", "T001"), ("p", "C008")] {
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
  key = print(\"c2\")
  Reviewed(key, title: \"Second\")
key item Reviewed = item.key
title item Reviewed = item.title
open n = Open(n)
count stage = case stage
  Open(n) -> n
  Closed(n) -> n
";
    let policy = "entry = 'main'\n[modules.main]\nexports = ['main']\nimports = ['aiv/console', 'chapter']\ncalls = ['any']\ngrants = ['Print']\n[modules.chapter]\nexports = ['sample', 'retitle', 'load', 'key', 'title', 'open', 'count']\nimports = ['aiv/console']\ngrants = ['Print']\n";
    let project = |main: &str| {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        projects::modules(&dir.path(), &policy);
        fs::write(dir.path().join("src/chapter.aivl"), CHAPTER).unwrap();
        fs::write(dir.path().join("src/main.aivl"), main).unwrap();
        dir
    };
    // Any module names the type, holds its values, compares them and passes them on. A
    // helper type can have the name of one that another module owns.
    let holds = "Stage = Draft | Final
Shelf(item Reviewed, stage Stage)
main!Print =
  shelf = Shelf(item: chapter.sample, stage: Final)
  same = shelf.item == chapter.sample && shelf.stage == Final
  _ = shelf.item |> chapter.title print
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
            "main =\n  item = Reviewed(key: \"x\", title: \"Forged\")\n  chapter.title(item)\n".to_owned(),
            "T008",
            builds,
        ),
        (
            "main =\n  item = chapter.Reviewed(key: \"x\", title: \"Forged\")\n  chapter.title(item)\n".to_owned(),
            "T008",
            builds,
        ),
        (
            "main =\n  item = Reviewed(..chapter.sample, title: \"Forged\")\n  chapter.title(item)\n".to_owned(),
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
        text.contains("Also T008 on line 5: Only chapter builds Stage."),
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
    projects::modules(&dir.path(), &"entry = 'main'\n[modules.main]\nexports = ['main']\n[modules.chapter]\nexports = ['ready', 'sample']\n");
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
        "  x = E\n  keep(x)",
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
                "entry='main'\n[modules.main]\nexports=['main']\nimports=['chapter']\ncalls=['any']\n[modules.chapter]\nexports=['sample','stage','key','count']\n",
                format!("{HELP}{main}"),
            ),
            false => (
                "entry='main'\n[modules.main]\nexports=['main']\n",
                format!("{TYPES}{HELP}{OWNER}{main}"),
            ),
        };
        projects::modules(&dir.path(), &policy);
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
