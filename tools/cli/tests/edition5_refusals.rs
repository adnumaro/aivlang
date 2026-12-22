//! What a new author gets wrong first. Each refusal prints the rows that work.
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const TYPES: &str = "Order(id String, total Int)\nloud s = s <> \"!\"\n";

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
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

fn check(main: &str) -> Output {
    let dir = tempdir().unwrap();
    let args = ["single", "--edition", "5", "--check", "--json"];
    kit(dir.path(), &args, &format!("{TYPES}{main}\n"))
}

#[track_caller]
fn accepted(main: &str) {
    let out = check(main);
    assert!(out.status.success(), "{main}\n{out:?}");
}

#[track_caller]
fn refused(main: &str) -> Value {
    let out = check(main);
    assert!(!out.status.success(), "accepted\n{main}");
    serde_json::from_slice(&out.stderr).unwrap()
}

/// Rows of the message, the first one without its explanation.
fn finished(message: &str) -> (String, Vec<(usize, String)>) {
    let (first, rest) = message
        .split_once("\nAlso replace\n")
        .unwrap_or((message, ""));
    let line = first.rsplit_once(" Write ").expect("a line to write").1;
    let rows = rest.lines().map(|row| {
        let (number, text) = row.trim_start().split_once(": ").unwrap();
        (number.parse().unwrap(), text.to_owned())
    });
    (line.to_owned(), rows.collect())
}

/// One round: write what the refusal says, and the program checks.
#[track_caller]
fn one_round(code: &str, main: &str, line: &str) {
    let d = refused(main);
    assert_eq!(d["code"], code, "{main}\n{d}");
    let (first, rows) = finished(d["message"].as_str().unwrap());
    assert_eq!(first, line, "{main}\n{d}");
    let source = format!("{TYPES}{main}");
    let mut text: Vec<_> = source.lines().map(str::to_owned).collect();
    for (number, row) in rows {
        text[number - 1] = row;
    }
    // The first line replaces the row at fault, or the header that it needs.
    let at = d["line"].as_u64().unwrap() as usize - 1;
    let name = line.split(' ').next().unwrap();
    let header = text
        .iter()
        .position(|row| row.starts_with(name) && !line.contains(" |> "));
    let at = match text[at].starts_with(' ') {
        true if header.is_none_or(|row| row == at) => at,
        true => header.unwrap(),
        false => at,
    };
    let indent = text[at].len() - text[at].trim_start().len();
    text[at] = format!("{}{line}", " ".repeat(indent));
    let fixed = text[TYPES.lines().count()..].join("\n");
    accepted(&fixed);
}

#[test]
fn an_int_or_a_field_in_a_string_prints_its_template() {
    for (main, line) in [
        (
            "main!Print =\n  let n = 3\n  print(f\"total $n\")",
            "n |> f\"total $0:d\" print",
        ),
        (
            "main!Print =\n  let n = 3\n  let s = \"a\"\n  print(f\"$s has $n.\")",
            "n |> f\"$s has $0:d.\" print",
        ),
        (
            "main!Print =\n  let n = 3\n  let m = 4\n  print(loud(f\"$n of $m\"))",
            "n,m |> f\"$0:d of $1:d\" loud print",
        ),
        (
            "main =\n  let n = 3\n  f\"total $n\"",
            "n |> f\"total $0:d\"",
        ),
        (
            "main!Print =\n  let n = 3\n  \"a\" |> f\"$0 $n\" print",
            "\"a\",n |> f\"$0 $1:d\" print",
        ),
        (
            "main!Print =\n  let o = Order(id: \"a\", total: 3)\n  print(f\"$o.id costs $o.total.\")",
            "o.id,o.total |> f\"$0 costs $1:d.\" print",
        ),
        (
            "main!Print =\n  let o = Order(id: \"a\", total: 3)\n  o.id,o.total |> f\"$0 $1\" print",
            "o.id,o.total |> f\"$0 $1:d\" print",
        ),
        (
            "main!Print =\n  let o = Order(id: \"a\", total: 3)\n  o.id,o.total |> f\"$0:d $1:d\" print",
            "o.id,o.total |> f\"$0 $1:d\" print",
        ),
    ] {
        one_round("T001", main, line);
    }
    let d = refused("main!Print = print(\"total \" <> 3)");
    assert!(
        d["message"].as_str().unwrap().contains("n |> f\"$0:d\""),
        "{d}"
    );
}

#[test]
fn reading_a_field_prints_the_header_with_its_type() {
    one_round("T001", "main = 1\nf o = o.total", "f o Order = o.total");
    one_round(
        "T001",
        "main = 1\nf o = o.total + 1\ng a b = a.id <> b",
        "f o Order = o.total + 1",
    );
    one_round(
        "T001",
        "main = 1\nsum os = case os\n  [o, ..rest] -> o.total + sum(rest)\n  [] -> 0",
        "sum os List(Order) = case os",
    );
    for (main, says) in [
        ("main = 1\nf o = o.price", "No type in scope has price"),
        (
            "main = 1\nBill(id String, due Int)\nf o = o.id",
            "Bill and Order have id",
        ),
        (
            "main = 1\nf o = case o\n  Ok(a) -> a.id\n  Error(_) -> \"\"",
            "whose parameter names the type",
        ),
    ] {
        let d = refused(main);
        assert_eq!(d["code"], "T001", "{d}");
        assert!(d["message"].as_str().unwrap().contains(says), "{d}");
    }
}

#[test]
fn a_reserved_word_is_named_and_renamed_everywhere() {
    for word in [
        "auto",
        "delegate",
        "derive",
        "echo",
        "else",
        "implement",
        "macro",
        "test",
    ] {
        accepted(&format!(
            "main = f(1)\nf {word} =\n  let a = {word} + 1\n  a * {word}"
        ));
        accepted(&format!("main = {word}(1)\n{word} n = n + 1"));
    }
    one_round(
        "P003",
        "main =\n  let type = \"a\"\n  type <> \"b\"",
        "let type_ = \"a\"",
    );
    one_round("P003", "main = f(1)\nf use = use + 1", "f use_ = use_ + 1");
    one_round("P003", "type = 3\nmain = type + 1", "type_ = 3");
    one_round(
        "P003",
        "main = Event(type: \"a\", at: 1).type\nEvent(type String, at Int)",
        "main = Event(type_: \"a\", at: 1).type_",
    );
    let d = refused("main = 1\nEvent(type String, at Int)");
    assert!(
        d["message"]
            .as_str()
            .unwrap()
            .starts_with("type is a reserved word"),
        "{d}"
    );
}

#[test]
fn effects_and_limits_never_cost_a_second_round() {
    for (main, line) in [
        (
            "main!Print Print = print(\"a\")",
            "main!Print = print(\"a\")",
        ),
        ("main!{Print} = print(\"a\")", "main!Print = print(\"a\")"),
        (
            "main!Print,Print = print(\"a\")",
            "main!Print = print(\"a\")",
        ),
    ] {
        one_round("P007", main, line);
    }
    let rows: String = (0..20).map(|i| format!("  let v{i} = {i}\n")).collect();
    accepted(&format!("main =\n{rows}  v0 + v19"));
    let rows: String = (0..30).map(|i| format!("  n == {i} -> {i}\n")).collect();
    accepted(&format!("main = f(3)\nf n =\n{rows}  _ -> 0"));
}

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let head = "edition = 5\nentry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
    fs::write(dir.path().join("aiv.toml"), format!("{head}{manifest}")).unwrap();
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    dir
}

#[track_caller]
fn message(dir: &TempDir, code: &str) -> String {
    let out = kit(dir.path(), &["check", "--json"], "");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{d}");
    d["message"].as_str().unwrap().to_owned()
}

/// P010 costs one round, however many annotations and files.
#[test]
fn needless_annotations_come_in_one_refusal() {
    let dir = project(
        "imports = [\"rules\"]\n[modules.rules]\nexports = [\"h\", \"k\"]\n",
        &[
            (
                "main",
                "main = f(1) + g(2,3)\nf x Int = x + 1\ng a Int b Int =\n  let c = a + b\n  c * 2\n",
            ),
            ("rules", "h s String = s <> \"!\"\nk n Int = n * 2\n"),
        ],
    );
    assert_eq!(
        message(&dir, "P010"),
        "The type of x is inferred without this annotation. Write f x = x + 1
Also replace
  3: g a b =
  src/rules.aivl 1: h s = s <> \"!\"
  src/rules.aivl 2: k n = n * 2"
    );
}

#[test]
fn a_type_that_an_equation_made_private_names_the_move() {
    let types = "Order(id String, units Int)\ndouble n = n * 2\n";
    let main = "main = total(Order(id: \"a\", units: 3))\ntotal o Order = o.units\n";
    let why = "Order is private, because domain also holds double. Only a module without equations publishes its types.";
    let alone = "imports = [\"domain\"]\n[modules.domain]\n";
    let dir = project(alone, &[("main", main), ("domain", types)]);
    assert_eq!(
        message(&dir, "P008"),
        format!("{why} Move double from domain to main.")
    );
    // The move works.
    let moved = [
        ("main", format!("{main}double n = n * 2\n")),
        ("domain", "Order(id String, units Int)\n".to_owned()),
    ];
    let moved = project(
        alone,
        &moved.each_ref().map(|(name, text)| (*name, text.as_str())),
    );
    assert!(kit(moved.path(), &["check"], "").status.success());
    let shared = "imports = [\"domain\"]\n[modules.domain]\nexports = [\"double\"]\n";
    let dir = project(shared, &[("main", main), ("domain", types)]);
    let new = "Move Order from domain to a new module and list it in aiv.toml.";
    assert_eq!(message(&dir, "P008"), format!("{why} {new}"));
    let home = "imports = [\"domain\", \"kinds\"]\n[modules.domain]\nexports = [\"double\"]\nimports = [\"kinds\"]\n[modules.kinds]\n";
    let files = [
        ("main", main),
        ("domain", types),
        ("kinds", "Kind = Big | Small\n"),
    ];
    let dir = project(home, &files);
    assert_eq!(
        message(&dir, "P008"),
        format!("{why} Move Order from domain to kinds.")
    );
}

#[test]
fn the_kit_says_how_an_int_becomes_text() {
    let dir = project("", &[("main", "main = 1\n")]);
    let ask = |args: &[&str]| {
        let args = [&["discover", "main.main"], args].concat();
        String::from_utf8(kit(dir.path(), &args, "").stdout).unwrap()
    };
    assert_eq!(
        ask(&["--args", "Int", "--to", "String"]),
        "Int |> f\"$0:d\"->String\n"
    );
    assert_eq!(ask(&["--to", "String"]), "Int |> f\"$0:d\"->String\n");
    assert_eq!(
        ask(&["--args", "String,Int", "--to", "String"]),
        "String,Int |> f\"$0 $1:d\"->String\n"
    );
    assert_eq!(ask(&["--args", "Int", "--to", "Int"]), "none\n");
    let dir = project("imports = [\"aiv/int\"]\n", &[("main", "main = 1\n")]);
    let text = message(&dir, "A005");
    assert!(
        text.starts_with("The Kit has no module aiv/int. A template writes an Int"),
        "{text}"
    );
}
