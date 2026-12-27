//! Aiv writes unique names without a module and fields by name. Each test
//! goes through the Kit, because two commands once disagreed on what was checked.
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
exports = ['main']
imports = ['aiv/console', 'domain']
calls = []
grants = ['Print']
[modules.domain]
exports = []
";
const DOMAIN: &str = "Point(x Int, y Int)
Shape = Empty | Circle(center Point, radius Int) | Named(label String)
Problem = Missing | Error(field String, reason String)
";
mod projects;

fn files(policy: &str, sources: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    let write = |file: String, text: String| projects::write(dir.path(), &file, text);
    for (module, source) in sources {
        write(format!("src/{module}.aivl"), (*source).to_owned());
    }
    // The form of a record has the name that the sources give it.
    write("aiv.toml".into(), policy.to_owned());
    dir
}

fn project(main: &str) -> TempDir {
    files(POLICY, &[("domain", DOMAIN), ("main", main)])
}

fn kit(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .env_remove("AIV_TRACE")
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that refuses early may close its input first.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

#[track_caller]
fn success(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[track_caller]
fn refused(dir: &TempDir, code: &str, says: &str) -> Value {
    let out = kit(dir.path(), &["check", "--json"], "");
    let source = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    assert!(!out.status.success(), "accepted\n{source}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    let found = d["code"].as_str().unwrap();
    assert!(found.starts_with(code), "{source}\n{d}");
    assert!(
        d["message"].as_str().unwrap().contains(says),
        "{source}\n{d}"
    );
    assert!(d["line"].is_number() && d["column"].is_number(), "{d}");
    d
}

/// What `build` leaves in main. The Kit accepts the program, and without Erlang the build
/// stops after the file.
#[track_caller]
fn built(dir: &TempDir) -> String {
    let said = success(kit(dir.path(), &["check"], ""));
    assert!(said.starts_with("OK · "), "{said}");
    let mut build = Command::new(env!("CARGO_BIN_EXE_aivk"));
    let build = build.current_dir(dir.path()).arg("build").env("PATH", "");
    build.output().unwrap();
    fs::read_to_string(dir.path().join("src/main.aivl")).unwrap()
}

#[track_caller]
fn prints(dir: &TempDir, expected: &str) {
    assert_eq!(success(kit(dir.path(), &["run"], "")), expected);
}

#[test]
fn the_new_spelling_runs() {
    // A local name that equals the module does not capture a bare type.
    let dir = project(
        r#"Range(low Int, high Int)
State = Idle | Busy(Point)
main!Print =
  y = 2
  domain = Point(y, x: 1)
  print(shape(Circle(radius: 3, center: domain)) <> fail(Error(domain.Error(reason: "b", field: "a"))) <> wide(Range(high: 9, low: 2)))
shape s = case s
  Empty -> "empty"
  Circle(center: Point(x, ..), radius) if radius > x -> "big "
  Circle(..) -> "small "
  Named(label) -> label
fail r = case r
  Error(domain.Error(field, reason)) -> field <> reason
  Error(Missing) -> "missing"
  Ok(text) -> text
wide r = case r
  Range(low, high) if high - low > 5 -> " wide " <> state(Busy(Point(x: low, y: high)))
  _ -> state(Idle)
state s = case s
  Idle -> "idle"
  Busy(Point(y: 9, ..)) -> "nine"
  Busy(_) -> "busy"
"#,
    );
    prints(&dir, "big ab wide nine\n");
}

#[test]
fn a_swap_of_two_values_does_not_compile() {
    let program = |value: &str| {
        format!(
            "main!Print = 1,2 |> make show print\nmake x y = {value}\nshow p = case p\n  Point(x: 1, y: 2) -> \"kept\"\n  _ -> \"swapped\"\n"
        )
    };
    for value in [
        "Point(x, y)",
        "Point(y: y + 0, x: x + 0)",
        "Point(x: x + 0, y)",
        "Point(y, x: x + 0)",
    ] {
        prints(&project(&program(value)), "kept\n");
    }
    // Two bare names in another order can be a slip or a habit. Both rows check.
    let d = refused(&project(&program("Point(y, x)")), "P009", "two readings");
    let message = d["message"].as_str().unwrap();
    for (says, printed) in [("names", "kept\n"), ("places", "swapped\n")] {
        let row = message.lines().find(|line| line.contains(says)).unwrap();
        let (_, row) = row.split_once(", write make x y = ").unwrap();
        prints(&project(&program(row)), printed);
    }
    for value in [
        "Point(1, 2)",
        "Point(x + 0, y + 0)",
        "Point(x: 1, 2)",
        "Point(1, y: 2)",
    ] {
        refused(&project(&program(value)), "P009", "Point(x Int, y Int)");
    }
}

/// Everything I could think of that says the same as the accepted form.
const REFUSED: &[(&str, &str, &str)] = &[
    // Positions.
    ("P009", "field: value", "main = Point(1,2)"),
    ("P009", "field: value", "main = Point(x: 1,2)"),
    ("P009", "field: value", "main = f(1)\nf z = Point(z, y: 2)"),
    (
        "P009",
        "field: value",
        "main = f(1)\nf x = Point((x), y: 2)",
    ),
    (
        "P009",
        "field: value",
        "main = f(Point(x: 1, y: 2))\nf p = Point(..p, 3)",
    ),
    (
        "P009",
        "field: value",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(a, b) -> a + b",
    ),
    (
        "P009",
        "field: value",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x as a, ..) -> a",
    ),
    (
        "P009",
        "field: value",
        "main = Error(domain.Error(\"a\",\"b\"))",
    ),
    (
        "P009",
        "field: value",
        "main = Circle(Point(x: 1, y: 2), 3)",
    ),
    // Skipped, missing, repeated and unknown fields.
    (
        "P009",
        "Missing y",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x) -> x",
    ),
    ("P009", "Missing y", "main = Point(x: 1)"),
    ("P009", "Missing x, y", "main = Point()"),
    ("P009", "occurs twice", "main = Point(x: 1, x: 2)"),
    (
        "P009",
        "occurs twice",
        "main = f(1)\nf x = Point(x, x: 2, y: 1)",
    ),
    ("P009", "no field z", "main = Point(x: 1, z: 2)"),
    // A constructor that escapes its call would be positional again.
    ("P009", "not a value", "main = Point"),
    ("P009", "not a value", "main = (Point)(1,2)"),
    ("P009", "not a value", "main =\n  make = Point\n  make(1,2)"),
    ("P009", "not a value", "main = f(Point)\nf make = make(1,2)"),
    ("P009", "not a value", "main = 1,2 |> Point f\nf p = p.x"),
    // Declarations.
    ("P009", "Name each one", "R = A | Range(Int, Int)\nmain = 1"),
    (
        "P009",
        "Name each one",
        "R = A | Range(low Int, Int)\nmain = 1",
    ),
    ("P007", "Omit import lines", "import domain as d\nmain = 1"),
];

/// A program and the row that the build leaves instead of its own.
const CORRECTED: &[(&str, &str)] = &[
    // Qualified where the bare name is enough, as a value, pattern, type or parameter.
    (
        "main = domain.Point(x: 1, y: 2)",
        "main = Point(x: 1, y: 2)",
    ),
    (
        "main = domain . Point(x: 1, y: 2)",
        "main = Point(x: 1, y: 2)",
    ),
    ("main = domain.Empty", "main = Empty"),
    (
        "main = f(Point(x: 1, y: 2))\nf p domain.Point = p.x",
        "f p Point = p.x",
    ),
    (
        "main = f([Point(x: 1, y: 2)])\nf p List(domain.Point) = p",
        "f p List(Point) = p",
    ),
    (
        "State = On(domain.Point)\nmain = On(Point(x: 1, y: 2))",
        "State = On(Point)",
    ),
    (
        "main = f(Empty)\nf s = case s\n  domain.Empty -> 1\n  _ -> 2",
        "Empty -> 1",
    ),
    (
        "main = f(Empty)\nf s =\n  s == domain.Empty -> 1\n  _ -> 2",
        "s == Empty -> 1",
    ),
    (
        "main = f(Point(x: 1, y: 2))\nf p = domain.Point(..p, x: 3)",
        "f p = Point(..p, x: 3)",
    ),
    (
        "main = Error(domain.Named(\"a\"))",
        "main = Error(Named(\"a\"))",
    ),
    (
        "main = [#(1,domain.Point(x: 1, y: 2))]",
        "main = [#(1,Point(x: 1, y: 2))]",
    ),
    // A label that repeats the variable, and fields that a pattern skips.
    (
        "main = f(1)\nf x = Point(x: x, y: 2)",
        "f x = Point(x, y: 2)",
    ),
    (
        "main = f(1)\nf x = Point(x: (x), y: 2)",
        "f x = Point(x, y: 2)",
    ),
    ("main = f(1)\nf x = Point(x:, y: 2)", "f x = Point(x, y: 2)"),
    (
        "main = f(Point(x: 1, y: 2),4)\nf p y = Point(..p, y: y)",
        "f p y = Point(..p, y)",
    ),
    (
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x: x, ..) -> x",
        "Point(x, ..) -> x",
    ),
    (
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, _) -> x",
        "Point(x, ..) -> x",
    ),
    (
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, y: _) -> x",
        "Point(x, ..) -> x",
    ),
    (
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, _y) -> x",
        "Point(x, ..) -> x",
    ),
    (
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, y: _y) -> x",
        "Point(x, ..) -> x",
    ),
    // A declaration without parameters is a value unless it acts.
    ("main = word()\nword = 1", "main = word"),
    ("main = word ()\nword = 1", "main = word"),
    ("main = [word(),2]\nword = 1", "main = [word,2]"),
    (
        "main = Point(x: word(), y: 2)\nword = 1",
        "main = Point(x: word, y: 2)",
    ),
    (
        "main =\n  word() > 0 -> 1\n  _ -> 2\nword = 1",
        "word > 0 -> 1",
    ),
    (
        "main = word() |> f g\nf x = x\ng x = x\nword = 1",
        "main = word |> f g",
    ),
    (
        "main!Print = act\nact!Print = print(\"a\")",
        "main!Print = act()",
    ),
    (
        "main!Print =\n  _ = act\n  act()\nact!Print = print(\"a\")",
        "_ = act()",
    ),
    (
        "main!Print = [act]\nact!Print = print(\"a\")",
        "main!Print = [act()]",
    ),
    (
        "main!Print = act |> f g\nf x = x\ng x = x\nact!Print = print(\"a\")",
        "main!Print = act() |> f g",
    ),
    (
        "main!Print = far\nfar!Print = act()\nact!Print = print(\"a\")",
        "main!Print = far()",
    ),
    // A row that only imports a module does nothing.
    (
        "import domain\nmain = domain.Named(\"a\")",
        "main = Named(\"a\")",
    ),
    (
        "import domain.{type Named, Named}\nmain = Named(\"a\")",
        "main = Named(\"a\")",
    ),
    // One field stays positional.
    ("main = Named(label: \"a\")", "main = Named(\"a\")"),
    (
        "main = f(Named(\"a\"))\nf s = case s\n  Named(label: a) -> a\n  _ -> \"\"",
        "Named(a) -> a",
    ),
];

#[test]
fn a_spelling_with_one_correction_is_accepted() {
    for (source, row) in CORRECTED {
        let text = built(&project(source));
        assert!(
            text.lines().any(|line| line.trim() == *row),
            "{row}\n{text}"
        );
        assert_eq!(built(&project(&text)), text);
    }
}

#[test]
fn every_other_spelling_is_refused_and_names_its_repair() {
    for (code, says, source) in REFUSED {
        refused(&project(source), code, says);
    }
}

/// Whatever an author carries over from another language, or guesses.
#[test]
fn every_spelling_of_a_print_a_trace_or_a_failure_becomes_the_one_of_aiv() {
    let rows = [
        (r#"~p"Hello""#, r#"print("Hello")"#),
        (r#"~p"Hello $s""#, r#"print(f"Hello $s")"#),
        (r#"~p"Hello, " <> s"#, r#"print("Hello, " <> s)"#),
        (r#"~p s <> "!""#, r#"print(s <> "!")"#),
        (r#"~p(add(s,"x"))"#, r#"s,"x" |> add print"#),
        (r#"~p(loud(loud(s)))"#, r#"s |> loud loud print"#),
        (r#"s |> loud ~p"#, r#"s |> loud print"#),
        (r#"s,3 |> ~p"$0 $1:d""#, r#"s,3 |> f"$0 $1:d" print"#),
        (r#"~p(~t(s))"#, r#"s |> trace print"#),
        (r#"~t(s)"#, r#"trace(s)"#),
        // print is called like every function.
        (r#"print s"#, r#"print(s)"#),
        (r#"print "Hello""#, r#"print("Hello")"#),
        (r#"print f"Hello $s""#, r#"print(f"Hello $s")"#),
        (r#"print (s)"#, r#"print(s)"#),
        (r#"print (s <> "!")"#, r#"print(s <> "!")"#),
        (r#"print "a" <> s"#, r#"print("a" <> s)"#),
        (r#"print loud(s)"#, r#"s |> loud print"#),
        (r#"trace s"#, r#"trace(s)"#),
        (r#"print(loud(s))"#, r#"s |> loud print"#),
        (r#"console.println(s)"#, r#"print(s)"#),
        (r#"console.print(s)"#, r#"print(s)"#),
        (r#"observe.trace(s)"#, r#"trace(s)"#),
        (r#"s |> print"#, r#"print(s)"#),
        (r#"loud(s) |> loud print"#, r#"s |> loud loud print"#),
        // fails takes the failure that Error builds, so both are stages.
        (r#"fails(~e"missing")"#, r#""missing" |> Error fails"#),
        (r#"fails(~e(domain.Empty))"#, r#"Empty |> Error fails"#),
        (r#"~e("a b") == ~e"c""#, r#"Error("a b") == Error("c")"#),
    ];
    let policy = POLICY
        .replace("'aiv/console',", "'aiv/console', 'aiv/observe',")
        .replace("['Print']", "['Print', 'Trace']");
    let program = |row: &str| {
        format!(
            "main!Print,Trace =\n  s = \"s\"\n  {row}\nloud s = s <> \"!\"\nadd a b = a <> b\nfails r = case r\n  Ok(n) -> n + 1\n  Error(_) -> 0\n"
        )
    };
    for (row, line) in rows {
        let dir = files(&policy, &[("domain", DOMAIN), ("main", &program(row))]);
        assert_eq!(built(&dir), program(line));
    }
}

/// The dollar can be meant as text or as the value.
#[test]
fn a_sigil_around_a_dollar_shows_both_rows() {
    let source = "main!Print =\n  s = \"s\"\n  ~p(\"Hello $s\")\n";
    let d = refused(&project(source), "P005", "has no sigils");
    let message = d["message"].as_str().unwrap();
    for (row, shown) in [("Hello $s", "Hello s\n"), ("Hello $$s", "Hello $s\n")] {
        let row = format!("print(f\"{row}\")");
        assert!(message.contains(&format!("write {row}")), "{d}");
        let source = source.replace("~p(\"Hello $s\")", &row);
        prints(&project(&source), shown);
    }
}

/// No line is better than one that fails when it is pasted back.
#[test]
fn a_line_with_another_fault_is_not_suggested() {
    for (row, code) in [
        (r#"print "a" print "b""#, "P007"),
        (r#""a" |>"#, "P007"),
        (r#"s = "a" |>"#, "P007"),
        (r#"~p "a" "b""#, "P005"),
    ] {
        let dir = project(&format!("main!Print =\n  _ = 1\n  {row}\n"));
        let d = refused(&dir, code, "");
        assert!(!d["message"].as_str().unwrap().contains("Write "), "{d}");
        let report = kit(dir.path(), &["repair"], "").stdout;
        let report: Value = serde_json::from_slice(&report).unwrap();
        let action = &report["diagnostics"][0]["actions"][0]["action"];
        assert_eq!(action, "decide", "{report}");
    }
}

/// print and trace give back what they show, so position never changes their meaning.
#[test]
fn print_and_trace_return_their_value_everywhere() {
    let policy = POLICY
        .replace("'aiv/console',", "'aiv/console', 'aiv/observe',")
        .replace("['Print']", "['Print', 'Trace']");
    let source = r#"main!Print,Trace =
  a = "A" |> print
  b = print("B")
  c = "C" |> loud print
  d = 3 |> f"$0:d" print
  n = 20 |> twice trace
  m = trace(n) + 2
  e = ends(m) <> last()
  a <> b <> c <> d |> loud print loud print
ends n!Print = n |> f"$0:d" print
last!Print =
  s = "end" |> loud print
twice n = n * 2
loud s = s <> "!"
"#;
    let dir = files(&policy, &[("domain", DOMAIN), ("main", source)]);
    prints(&dir, "A\nB\nC!\n3\n42\nend!\nABC!3!\nABC!3!!\n");
    // Each word has one meaning. No equation, parameter, binding or pattern takes it.
    for source in [
        "main!Print = \"x\" |> show print\nshow print = print <> \"s\"\n",
        "main!Print = print(\"x\")\nprint s = s <> \"s\"\n",
        "main!Print =\n  trace = \"x\"\n  print(trace)\n",
        "main!Print = \"x\" |> Ok f print\nf r = case r\n  Ok(print) -> print\n  Error(Nil) -> \"\"\n",
        "main!Print = ~p\"x\"\ntrace s = s\n",
    ] {
        refused(&project(source), "P007", "means the same in every module");
    }
    refused(
        &project("main = f(print)\nf g = 1"),
        "E203",
        "Cannot pass print as a value",
    );
    refused(&project("main = print(\"a\")"), "E201", "Print");
}

#[test]
fn every_old_habit_of_a_module_goes_at_once() {
    let old = "main!Print =\n  p = ready()\n  ~p(show(name(domain.Circle(center: p, radius: 1))))\nready = domain.Point(x: 1, y: 2)\nname s:domain.Shape = case s\n  domain.Circle(center: domain.Point(x: x, ..), ..) -> size(x)\n  _ -> \"none\"\nsize n:Int = n |> f\"$0:d\"\nshow s = s <> \"!\"\n";
    let new = "main!Print =\n  p = ready\n  Circle(center: p, radius: 1) |> name show print\nready = Point(x: 1, y: 2)\nname s = case s\n  Circle(center: Point(x, ..), ..) -> size(x)\n  _ -> \"none\"\nsize n = n |> f\"$0:d\"\nshow s = s <> \"!\"\n";
    let dir = project(old);
    prints(&dir, "1!\n");
    assert_eq!(built(&dir), new);
}

/// A command that decides on its own what is checked accepts what `check` refuses.
#[test]
fn every_command_refuses_the_same_program() {
    let good = "main!Print = Point(x: 1, y: 2) |> show print\nshow p Point = \"ok\"\n";
    let commands: &[&[&str]] = &[
        &["check", "--json"],
        &["build"],
        &["run"],
        &["inspect", "--json"],
        &["prepare", "--plan"],
        &["protocol"],
        &["context", "main"],
        &["describe", "main.main"],
        &["discover", "main.main", "--all"],
        &["teach", "main.main"],
        &["teach", "main.main", "--reference"],
        &["focus", "main.main"],
        &["ticket", "main.main"],
        &["fill", "main.main"],
        &["witness", "main.main", "--against", "."],
    ];
    let accepted = project(good);
    for args in commands {
        // Refusals of these two come from their own preconditions.
        if !matches!(args[0], "witness" | "protocol") {
            let body = "Point(y: 2, x: 1) |> show print";
            success(kit(accepted.path(), args, body));
        }
    }
    for (code, from, to) in [
        ("P009", "Point(x: 1, y: 2)", "Point(1, 2)"),
        ("P009", "Point(x: 1, y: 2)", "Point(x: 1)"),
        ("P003", "= \"ok\"", "= todo"),
    ] {
        let dir = project(&good.replace(from, to));
        for args in commands {
            let out = kit(dir.path(), args, "print(\"ok\")");
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(
                !out.status.success() && said.contains(code),
                "{args:?} {out:?}"
            );
        }
        let out = kit(dir.path(), &["repair"], "");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(!out.status.success());
        assert_eq!(report["diagnostics"][0]["code"], code);
    }
    // What the Kit corrects is the same program for each of them.
    let long = format!("{good}far = far_away(1)\nfar_away n = n + 1\n");
    for (from, to) in [
        ("p Point", "p domain.Point"),
        ("= \"ok\"", "= word()\nword = \"ok\""),
        (
            "Point(x: 1, y: 2) |> show print",
            "\n  let p = Point(x: 1, y: 2)\n  p |> show |> print",
        ),
        ("far = far_away(1)", "pub fn far() {\n  far_away(1)\n}"),
        ("n = n + 1", "n Int = n + 1"),
    ] {
        let wrong = project(&long.replacen(from, to, 1));
        let right = project(&built(&project(&long.replacen(from, to, 1))));
        for args in commands.iter().filter(|args| args[0] != "protocol") {
            let said = |dir: &TempDir| {
                let out = kit(dir.path(), args, "print(\"ok\")");
                assert!(
                    out.stderr.is_empty() || args[0] == "witness",
                    "{args:?} {out:?}"
                );
                let text = String::from_utf8(out.stdout).unwrap();
                // A ticket is of the files as they are, and a build says what it corrected.
                let note = ["Corrected ", "  ", "The files on disk "];
                let own = |line: &&str| args[0] != "build" || !note.iter().any(|start| line.starts_with(start));
                let text: Vec<_> = text.lines().filter(own).map(str::to_owned).collect();
                match serde_json::from_str::<Value>(&text.join("\n")) {
                    Ok(mut card) if card.get("base").is_some() => {
                        card["base"] = Value::Null;
                        card.to_string()
                    }
                    _ => text.join("\n"),
                }
            };
            assert_eq!(said(&wrong), said(&right), "{args:?} {to}");
        }
    }
    // The body that an author sends goes through the same rules.
    let body = "domain.Point(x: 1, y: 2) |> show |> print";
    let out = success(kit(accepted.path(), &["fill", "main.main", "--emit"], body));
    assert_eq!(out, good);
    for (code, body) in [("P003", "todo"), ("P009", "Point(1, 2) |> show print")] {
        let out = kit(accepted.path(), &["fill", "main.main"], body);
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(code),
            "{out:?}"
        );
        let ticket = success(kit(accepted.path(), &["ticket", "main.main"], ""));
        let ticket: Value = serde_json::from_str(&ticket).unwrap();
        let reply = json!([{"operation":"main.main", "base":ticket["base"], "body":body}]);
        let args = ["compose", "--allow", "main.main"];
        let out = kit(accepted.path(), &args, &reply.to_string());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(code),
            "{out:?}"
        );
    }
}

#[test]
fn single_input_and_new_projects_read_the_one_syntax() {
    let source = "R = A | Range(low Int, high Int)\nmain!Print = Range(high: 3, low: 1) |> f print\nf r = case r\n  Range(low, high) if low < high -> \"ok\"\n  _ -> \"no\"\n";
    let dir = tempdir().unwrap();
    let root = dir.path();
    assert_eq!(success(kit(root, &["single"], source)), "ok\n");
    let positional = "Range(low Int, high Int)\nmain = Range(1,3)";
    let out = kit(root, &["single", "--check"], positional);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("P009"),
        "{out:?}"
    );

    success(kit(root, &["new", "five"], ""));
    assert_eq!(success(kit(root, &["run", "five"], "")), "Hello, Aiv!\n");
    // No manifest chooses a syntax.
    let config = fs::read_to_string(root.join("five/aiv.toml")).unwrap();
    fs::write(root.join("five/aiv.toml"), format!("edition = 5\n{config}")).unwrap();
    let out = kit(root, &["check", "five"], "");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.starts_with("A000 · Aiv has one syntax. Remove the edition line"),
        "{said}"
    );
}

#[test]
fn arguments_with_effects_run_as_written() {
    let program = |value: &str| {
        project(&format!(
            "Pair(a Int, b Int)\nmain!Print = show(Pair(a: 1, b: 2))\nshow p Pair!Print = done({value})\ndone _p Pair!Print = print(\"done\")\nsay s n!Print =\n  _ = print(s)\n  n\ntwice n = n * 2\n"
        ))
    };
    let ordered = program(r#"Pair(a: say("a",1), b: say("b",2))"#);
    prints(&ordered, "a\nb\ndone\n");
    // One effect, or none, cannot change its place.
    let single = program(r#"Pair(b: say("b",2), a: twice(1))"#);
    prints(&single, "b\ndone\n");
    for value in [
        r#"Pair(b: say("b",2), a: say("a",1))"#,
        r#"Pair(..p, b: say("b",2), a: say("a",1))"#,
        r#"Pair(b: twice(say("b",2)), a: 1 + say("a",1))"#,
    ] {
        refused(&program(value), "P009", "declared order: a, b");
    }
}

const TWO: &str = "entry = 'main'
[modules.main]
exports = ['main']
imports = ['domain', 'legacy']
calls = []
[modules.domain]
exports = []
[modules.legacy]
exports = []
";

#[test]
fn a_second_declaration_is_one_repair() {
    let main = "main = total([Point(x: 1, y: 2)],0)\ntotal ps n = case ps\n  [Point(x, ..), ..rest] -> total(rest,n + x)\n  [] -> n\nfirst p Point = p.x + p.y\n";
    let one = "Other = Other\n";
    let two = "Point(x String, z Int)\n";
    let dir = files(TWO, &[("domain", DOMAIN), ("legacy", one), ("main", main)]);
    let root = dir.path();
    success(kit(root, &["check"], ""));

    fs::write(root.join("src/legacy.aivl"), two).unwrap();
    refused(
        &dir,
        "P008",
        "domain and legacy declare Point. Write domain.Point or legacy.Point.",
    );
    let repair =
        |args: &[&str]| -> Value { serde_json::from_slice(&kit(root, args, "").stdout).unwrap() };
    let apply = |report: &Value| -> Value {
        let id = report["diagnostics"][0]["actions"][0]["id"]
            .as_str()
            .unwrap();
        repair(&[
            "repair",
            "--base",
            report["base"].as_str().unwrap(),
            "--apply",
            id,
        ])
    };
    let next = apply(&repair(&["repair"]));
    assert_eq!(next["ok"], true, "{next}");
    let qualified = main.replace("Point", "domain.Point");
    assert_eq!(
        fs::read_to_string(root.join("src/main.aivl")).unwrap(),
        qualified
    );

    // Without the second declaration the modules are redundant again.
    fs::write(root.join("src/legacy.aivl"), one).unwrap();
    assert_eq!(repair(&["repair"])["ok"], true);
    assert_eq!(built(&dir), main);
}

#[test]
fn repair_asks_when_the_types_do_not_choose() {
    let same = "Point(x Int, y Int)\n";
    let main = "main = 1\nfirst p Point = p.x\n";
    let dir = files(TWO, &[("domain", DOMAIN), ("legacy", same), ("main", main)]);
    let out = kit(dir.path(), &["repair"], "");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let action = &report["diagnostics"][0]["actions"][0];
    assert_eq!(action["action"], "decide", "{report}");
    assert!(
        action["reason"]
            .as_str()
            .unwrap()
            .contains("domain and legacy")
    );
    // Naming positional values would turn a swap into a program that compiles.
    let out = kit(project("main = Point(2,1)").path(), &["repair"], "");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["actions"][0]["action"], "decide");
}

#[test]
fn type_modules_and_shared_last_segments_need_no_import_line() {
    let policy = "entry = 'main'
[modules.main]
exports = ['main']
imports = ['aiv/console', 'billing/types', 'orders/types']
calls = []
grants = ['Print']
[modules.'billing/types']
imports = ['orders/types']
calls = []
[modules.'orders/types']
";
    let orders = "Order(id String, units Int)\n";
    let billing = "Invoice(order Order, total Int)\n";
    let main = "main!Print = Invoice(total: 3, order: Order(units: 2, id: \"a\")) |> show print\nshow i Invoice = name(i.order)\nname o Order = o.id\n";
    let sources = [
        ("billing/types", billing),
        ("orders/types", orders),
        ("main", main),
    ];
    let dir = files(policy, &sources);
    prints(&dir, "a\n");
    let path = dir.path().join("src/billing/types.aivl");
    fs::write(&path, format!("import orders/types\n{billing}")).unwrap();
    prints(&dir, "a\n");
    let selected = "import orders/types.{type Order}\n";
    fs::write(path, format!("{selected}{billing}")).unwrap();
    prints(&dir, "a\n");
    fs::write(
        dir.path().join("src/billing/types.aivl"),
        "Invoice(Order, Int)\n",
    )
    .unwrap();
    refused(&dir, "P009", "Name each one");
    // This module could not name its own Order.
    let twice = format!("{orders}Invoice = Paid\n");
    fs::write(dir.path().join("src/billing/types.aivl"), &twice).unwrap();
    refused(&dir, "P008", "Order is declared here and in orders/types");
    // Two declarations that no spelling can tell apart.
    let policy = policy.replace(
        "[modules.'billing/types']\nimports = ['orders/types']\ncalls = []\n",
        "[modules.'billing/types']\n",
    );
    let sources = [
        ("billing/types", twice.as_str()),
        ("orders/types", orders),
        ("main", main),
    ];
    refused(&files(&policy, &sources), "P008", "Rename one module");
}

#[test]
fn a_generated_view_is_named_like_any_other_type() {
    let policy = "[encryption]
cipher = 'aes-256-gcm'
key_id = 'v1'
key_env = 'AIV_SECRET'
[postgres]
role = 'aiv_service'
[web]
service = 'item'
base = '/items'
queries.add = ['n', 'step']
[access]
member = ['n', 'step']
";
    let domain = "Item(n Int, step Int, note String)\n";
    let item = |view: &str| {
        format!(
            "main key next Item prior = Commit\nadd view {view} body View = View(step: body.step, n: view.n + body.n)\n"
        )
    };
    let check = |source: &str| {
        let app = files(policy, &[("domain", domain), ("item", source)]);
        projects::manifest(app.path(), policy);
        kit(app.path(), &["check"], "")
    };
    success(check(&item("View")));
    success(check(&item("domain.View")));
    let out =
        check(&item("View").replace("step: body.step, n: view.n + body.n", "view.n, body.step"));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("View(n Int, step Int)"),
        "{out:?}"
    );
}

#[test]
fn cards_discovery_and_messages_use_the_project_spelling() {
    let source =
        "main!Print = Empty |> show print\nshow s = case s\n  Empty -> \"\"\n  _ -> \"other\"\n";
    let dir = project(source);
    let root = dir.path();
    let ask = |args: &[&str]| success(kit(root, args, ""));
    assert_eq!(
        ask(&["describe", "main.show", "--signature"]),
        "main.show(s Shape)->String\n"
    );
    let point = "Point(x Int,y Int)->Point\n";
    assert_eq!(ask(&["discover", "main.show", "--name", "Point"]), point);
    assert_eq!(
        ask(&["discover", "main.show", "--name", "Named"]),
        "Named(String)->Shape\n"
    );
    assert_eq!(
        ask(&["discover", "main.main", "--from", "Shape"]),
        "show(Shape)->String\n"
    );
    for args in [
        ["--name", "domain.Point"],
        ["--from", "domain.Shape"],
        ["--args", "domain.Shape"],
        ["--to", "List(domain.Shape)"],
    ] {
        let out = kit(root, &["discover", "main.main", args[0], args[1]], "");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("without its module"),
            "{out:?}"
        );
    }
    assert!(
        ask(&["context", "main", "--types"])
            .contains("domain.Shape = Empty | Circle(center Point, radius Int)")
    );
    assert!(ask(&["teach", "main.main", "--reference"]).contains("Name constructor fields"));

    let missing = project("main = show(Empty)\nshow s = case s\n  Empty -> 1\n");
    let d = refused(
        &missing,
        "T001",
        "Circle(center, radius) -> ?\n  Named(label) -> ?",
    );
    assert!(!d["message"].as_str().unwrap().contains("domain."), "{d}");
    // The printed patterns are complete source.
    let filled = "main = show(Empty)\nshow s = case s\n  Empty -> 1\n  Circle(center, radius) -> center.x + radius\n  Named(label) -> 2\n";
    success(kit(project(filled).path(), &["check"], ""));
    refused(
        &project("main = show(Empty)\nshow s Point = s.x\n"),
        "T001",
        "Expected Point and found Shape.",
    );
}

#[test]
fn every_lesson_shows_the_one_syntax() {
    let dir = tempdir().unwrap();
    let teach = |args: &[&str]| success(kit(dir.path(), &[&["teach"], args].concat(), ""));
    // The first thing an author reads is a program that runs, and then the lessons by kind.
    let first = teach(&[]);
    let (program, _) = first.split_once("aivk skeleton ").unwrap();
    let kinds = first.lines().skip_while(|line| !line.starts_with("every program: "));
    let topics: Vec<_> = kinds
        .flat_map(|line| line.split_once(": ").unwrap().1.split_whitespace())
        .filter(|topic| *topic != "·")
        .collect();
    assert!(topics.len() > 80, "{topics:?}");
    let out = kit(dir.path(), &["single"], program);
    assert_eq!(success(out), "a7 late by 3 days\n");
    for topic in topics {
        let topic = topic.split('[').next().unwrap();
        let card = teach(&[&format!("--{topic}")]);
        // A place in a form, as Datum.Quantity.amount, is an argument and no source.
        let source = card.lines().filter(|line| !line.starts_with("aivk form ") && !line.starts_with("public.when="));
        let text = source.collect::<Vec<_>>().join("\n");
        // The types of a store always have its name.
        let own = [
            "domain.Error",
            "task.Key",
            "task.Found",
            "task.Listed",
            "task.Shown",
            "shop.Key",
            "product.Key",
        ];
        let text = own.iter().fold(text, |text, own| text.replace(own, ""));
        for (i, _) in text.match_indices('.') {
            let before = text[..i].ends_with(|c: char| c.is_ascii_lowercase());
            let after = text[i + 1..]
                .split(|c: char| !c.is_ascii_alphanumeric())
                .next()
                .unwrap();
            let member = after.starts_with(|c: char| c.is_ascii_uppercase())
                && after.contains(|c: char| c.is_ascii_lowercase());
            assert!(
                !(before && member),
                "{topic} still writes a module before {after}\n{card}"
            );
        }
        assert!(
            !card.contains('~') && !card.to_lowercase().contains("edition"),
            "{topic}\n{card}"
        );
    }
    let error = |code: &str| teach(&["--error", code]);
    assert!(error("P007").contains("constructor fields by name"));
    assert!(error("P008").contains("without its module"));
    assert!(error("P009").contains("by name"));
}

/// The complete programs that the lessons show must compile as they are printed.
#[test]
fn the_service_lesson_is_a_complete_project() {
    let dir = project("main = 1");
    let teach = |topic: &str| success(kit(dir.path(), &["teach", topic], ""));
    let service = teach("--service");
    let (_, rest) = service.split_once('\n').unwrap();
    let (_, rest) = rest.split_once("The forms:\n").unwrap();
    let (forms, rest) = rest.split_once("src/domain.aivl\n").unwrap();
    let (domain, item) = rest.split_once("src/item.aivl\n").unwrap();
    let config = teach("--encryption");
    let app = files(&config, &[("domain", domain), ("item", item)]);
    projects::command(app.path(), forms);
    success(kit(app.path(), &["check"], ""));
}
