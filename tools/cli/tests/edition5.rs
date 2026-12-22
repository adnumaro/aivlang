//! Edition 5 writes unique names without a module and fields by name. Each test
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
grants = ['Print']
[modules.domain]
exports = []
";
const DOMAIN: &str = "Point(x Int, y Int)
Shape = Empty | Circle(center Point, radius Int) | Named(label String)
Problem = Missing | Error(field String, reason String)
";
const DOMAIN4: &str = "pub type Point { Point(x: Int, y: Int) }
pub type Shape { Empty Circle(center: Point, radius: Int) Named(label: String) }
pub type Problem { Missing Error(field: String, reason: String) }
";

fn files(edition: u8, policy: &str, sources: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    let write = |file: String, text: String| {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("aiv.toml".into(), format!("edition = {edition}\n{policy}"));
    for (module, source) in sources {
        write(format!("src/{module}.aivl"), (*source).to_owned());
    }
    dir
}

fn project(edition: u8, main: &str) -> TempDir {
    let domain = if edition == 5 { DOMAIN } else { DOMAIN4 };
    files(edition, POLICY, &[("domain", domain), ("main", main)])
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

#[track_caller]
fn prints(dir: &TempDir, expected: &str) {
    assert_eq!(success(kit(dir.path(), &["run"], "")), expected);
}

#[test]
fn the_new_spelling_runs() {
    // A local name that equals the module does not capture a bare type.
    let dir = project(
        5,
        r#"Range(low Int, high Int)
State = Idle | Busy(Point)
main!Print =
  let y = 2
  let domain = Point(y, x: 1)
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
fn a_swap_of_two_values_changes_nothing_or_does_not_compile() {
    let program = |value: &str| {
        format!(
            "main!Print = 1,2 |> make show print\nmake x y = {value}\nshow p = case p\n  Point(x: 1, y: 2) -> \"kept\"\n  _ -> \"swapped\"\n"
        )
    };
    for value in [
        "Point(x, y)",
        "Point(y, x)",
        "Point(x: x + 0, y)",
        "Point(y, x: x + 0)",
    ] {
        prints(&project(5, &program(value)), "kept\n");
    }
    for value in [
        "Point(1, 2)",
        "Point(x + 0, y + 0)",
        "Point(x: 1, 2)",
        "Point(1, y: 2)",
    ] {
        refused(&project(5, &program(value)), "P009", "Point(x Int, y Int)");
    }
}

/// Everything I could think of that says the same as the accepted form.
const REFUSED: &[(&str, &str, &str)] = &[
    // Qualified where the bare name is enough, as a value, pattern, type or parameter.
    (
        "P008",
        "Point needs no module",
        "main = domain.Point(x: 1, y: 2)",
    ),
    (
        "P008",
        "Point needs no module",
        "main = domain . Point(x: 1, y: 2)",
    ),
    ("P008", "Empty needs no module", "main = domain.Empty"),
    (
        "P008",
        "Point needs no module",
        "main = f(Point(x: 1, y: 2))\nf p domain.Point = p.x",
    ),
    (
        "P008",
        "Point needs no module",
        "main = f([Point(x: 1, y: 2)])\nf p List(domain.Point) = p",
    ),
    (
        "P008",
        "Point needs no module",
        "State = On(domain.Point)\nmain = On(Point(x: 1, y: 2))",
    ),
    (
        "P008",
        "Empty needs no module",
        "main = f(Empty)\nf s = case s\n  domain.Empty -> 1\n  _ -> 2",
    ),
    (
        "P008",
        "Empty needs no module",
        "main = f(Empty)\nf s =\n  s == domain.Empty -> 1\n  _ -> 2",
    ),
    (
        "P008",
        "Point needs no module",
        "main = f(Point(x: 1, y: 2))\nf p = domain.Point(..p, x: 3)",
    ),
    (
        "P008",
        "Named needs no module",
        "main = Error(domain.Named(\"a\"))",
    ),
    (
        "P008",
        "Point needs no module",
        "main = [#(1,domain.Point(x: 1, y: 2))]",
    ),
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
    // A label that repeats the variable.
    (
        "P009",
        "Write x once",
        "main = f(1)\nf x = Point(x: x, y: 2)",
    ),
    (
        "P009",
        "Write x once",
        "main = f(1)\nf x = Point(x: (x), y: 2)",
    ),
    ("P009", "Write x once", "main = f(1)\nf x = Point(x:, y: 2)"),
    (
        "P009",
        "Write y once",
        "main = f(Point(x: 1, y: 2),4)\nf p y = Point(..p, y: y)",
    ),
    (
        "P009",
        "Write x once",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x: x, ..) -> x",
    ),
    // Skipped, missing, repeated and unknown fields.
    (
        "P009",
        "End a pattern",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, _) -> x",
    ),
    (
        "P009",
        "End a pattern",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, y: _) -> x",
    ),
    (
        "P009",
        "End a pattern",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, _y) -> x",
    ),
    (
        "P009",
        "End a pattern",
        "main = f(Point(x: 1, y: 2))\nf p = case p\n  Point(x, y: _y) -> x",
    ),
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
    (
        "P009",
        "not a value",
        "main =\n  let make = Point\n  make(1,2)",
    ),
    ("P009", "not a value", "main = f(Point)\nf make = make(1,2)"),
    ("P009", "not a value", "main = 1,2 |> Point f\nf p = p.x"),
    // A declaration without parameters is a value unless it acts.
    ("P007", "is a value", "main = word()\nword = 1"),
    ("P007", "is a value", "main = word ()\nword = 1"),
    ("P007", "is a value", "main = [word(),2]\nword = 1"),
    (
        "P007",
        "is a value",
        "main = Point(x: word(), y: 2)\nword = 1",
    ),
    (
        "P007",
        "is a value",
        "main =\n  word() > 0 -> 1\n  _ -> 2\nword = 1",
    ),
    (
        "P007",
        "is a value",
        "main = word() |> f g\nf x = x\ng x = x\nword = 1",
    ),
    (
        "P007",
        "runs them again",
        "main!Print = act\nact!Print = print(\"a\")",
    ),
    (
        "P007",
        "runs them again",
        "main!Print =\n  let _ = act\n  act()\nact!Print = print(\"a\")",
    ),
    (
        "P007",
        "runs them again",
        "main!Print = [act]\nact!Print = print(\"a\")",
    ),
    (
        "P007",
        "runs them again",
        "main!Print = act |> f g\nf x = x\ng x = x\nact!Print = print(\"a\")",
    ),
    // The effect can be further away than the header that is called.
    (
        "P007",
        "runs them again",
        "main!Print = far\nfar!Print = act()\nact!Print = print(\"a\")",
    ),
    // One field stays positional.
    ("P009", "needs no name", "main = Named(label: \"a\")"),
    (
        "P009",
        "needs no name",
        "main = f(Named(\"a\"))\nf s = case s\n  Named(label: a) -> a\n  _ -> \"\"",
    ),
    // Declarations.
    ("P009", "Name each one", "R = A | Range(Int, Int)\nmain = 1"),
    (
        "P009",
        "Name each one",
        "R = A | Range(low Int, Int)\nmain = 1",
    ),
    ("P007", "Omit import lines", "import domain\nmain = 1"),
];

#[test]
fn every_other_spelling_is_refused_and_names_its_repair() {
    for (code, says, source) in REFUSED {
        refused(&project(5, source), code, says);
    }
}

/// Whatever an author carries over from Edition 4, or guesses, the refusal prints a
/// line that works when it is pasted back.
#[test]
fn a_refused_print_trace_or_failure_prints_the_line_that_replaces_it() {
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
            "main!Print,Trace =\n  let s = \"s\"\n  {row}\nloud s = s <> \"!\"\nadd a b = a <> b\nfails r = case r\n  Ok(n) -> n + 1\n  Error(_) -> 0\n"
        )
    };
    for (row, line) in rows {
        let dir = files(5, &policy, &[("domain", DOMAIN), ("main", &program(row))]);
        let d = refused(&dir, "P00", "");
        let message = d["message"].as_str().unwrap();
        assert!(message.ends_with(&format!(" Write {line}")), "{row}\n{d}");
        let path = dir.path().join("src/main.aivl");
        fs::write(path, program(line)).unwrap();
        success(kit(dir.path(), &["check"], ""));
    }
}

/// In Edition 4 these parentheses keep the dollar. An author can also expect the value.
#[test]
fn a_sigil_around_a_dollar_shows_both_rows() {
    let source = "main!Print =\n  let s = \"s\"\n  ~p(\"Hello $s\")\n";
    let d = refused(&project(5, source), "P005", "has no sigils");
    let message = d["message"].as_str().unwrap();
    for (row, shown) in [("Hello $s", "Hello s\n"), ("Hello $$s", "Hello $s\n")] {
        let row = format!("print(f\"{row}\")");
        assert!(message.contains(&format!("write {row}")), "{d}");
        let source = source.replace("~p(\"Hello $s\")", &row);
        prints(&project(5, &source), shown);
    }
}

/// No line is better than one that fails when it is pasted back.
#[test]
fn a_line_with_another_fault_is_not_suggested() {
    for (row, code) in [
        (r#"print "a" print "b""#, "P007"),
        (r#""a" |>"#, "P007"),
        (r#"let s = "a" |>"#, "P007"),
        (r#"~p "a" "b""#, "P005"),
    ] {
        let dir = project(5, &format!("main!Print =\n  let _ = 1\n  {row}\n"));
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
  let a = "A" |> print
  let b = print("B")
  let c = "C" |> loud print
  let d = 3 |> f"$0:d" print
  let n = 20 |> twice trace
  let m = trace(n) + 2
  let e = ends(m) <> last()
  a <> b <> c <> d |> loud print loud print
ends n!Print = n |> f"$0:d" print
last!Print =
  let s = "end" |> loud print
twice n = n * 2
loud s = s <> "!"
"#;
    let dir = files(5, &policy, &[("domain", DOMAIN), ("main", source)]);
    prints(&dir, "A\nB\nC!\n3\n42\nend!\nABC!3!\nABC!3!!\n");
    // Each word has one meaning. No equation, parameter, binding or pattern takes it.
    for source in [
        "main!Print = \"x\" |> show print\nshow print = print <> \"s\"\n",
        "main!Print = print(\"x\")\nprint s = s <> \"s\"\n",
        "main!Print =\n  let trace = \"x\"\n  print(trace)\n",
        "main!Print = \"x\" |> Ok f print\nf r = case r\n  Ok(print) -> print\n  Error(Nil) -> \"\"\n",
        "main!Print = ~p\"x\"\ntrace s = s\n",
    ] {
        refused(
            &project(5, source),
            "P007",
            "means the same in every module",
        );
    }
    refused(
        &project(5, "main = f(print)\nf g = 1"),
        "E203",
        "Cannot pass print as a value",
    );
    refused(&project(5, "main = print(\"a\")"), "E201", "Print");
}

#[test]
fn one_repair_covers_every_old_habit_of_a_module() {
    let old = "main!Print =\n  let p = ready()\n  ~p(show(name(domain.Circle(center: p, radius: 1))))\nready = domain.Point(x: 1, y: 2)\nname s:domain.Shape = case s\n  domain.Circle(center: domain.Point(x: x, ..), ..) -> size(x)\n  _ -> \"none\"\nsize n:Int = n |> f\"$0:d\"\nshow s = s <> \"!\"\n";
    let dir = project(5, old);
    let d = refused(&dir, "P007", "A type follows its name after a space.");
    // One refusal holds every finished row of the project.
    let rows = "Write name s = case s
Also replace
  2:   let p = ready
  3:   Circle(center: p, radius: 1) |> name show print
  4: ready = Point(x: 1, y: 2)
  6:   Circle(center: Point(x, ..), ..) -> size(x)
  8: size n = n |> f\"$0:d\"";
    assert!(d["message"].as_str().unwrap().ends_with(rows), "{d}");
    let read = |args: &[&str]| -> Value {
        serde_json::from_slice(&kit(dir.path(), args, "").stdout).unwrap()
    };
    let report = read(&["repair"]);
    let id = report["diagnostics"][0]["actions"][0]["id"]
        .as_str()
        .unwrap();
    let base = report["base"].as_str().unwrap();
    assert_eq!(read(&["repair", "--base", base, "--apply", id])["ok"], true);
    prints(&dir, "1!\n");
}

#[test]
fn edition_4_keeps_its_own_spelling() {
    for source in [
        "main = domain.Point(1,2)",
        "main = f(domain.Point(1,2))\nf p:domain.Point = case p\n  domain.Point(x, _) -> x",
        "R = A | Range(Int, Int)\nmain = f(Range(1,2))\nf r = case r\n  Range(a, _) -> a\n  A -> 0",
        "main = ~e(domain.Error(\"a\",\"b\"))",
    ] {
        success(kit(project(4, source).path(), &["check"], ""));
    }
    for (source, code) in [
        ("main = Empty", "T001"),
        ("main = f(1)\nf p:Point = 1", "T001"),
        ("main = domain.Point(x: 1, y: 2)", "P007"),
        ("R = A | Range(low: Int, high: Int)\nmain = 1", "P003"),
    ] {
        refused(&project(4, source), code, "");
    }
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
        &["suggest"],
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
    let accepted = project(5, good);
    for args in commands {
        // Refusals of these two come from their own preconditions.
        if !matches!(args[0], "witness" | "protocol") {
            let body = "Point(y: 2, x: 1) |> show print";
            success(kit(accepted.path(), args, body));
        }
    }
    for (code, from, to) in [
        ("P008", "p Point", "p domain.Point"),
        ("P009", "Point(x: 1, y: 2)", "Point(1, 2)"),
        ("P009", "Point(x: 1, y: 2)", "Point(x: 1)"),
        ("P007", "= \"ok\"", "= word()\nword = \"ok\""),
        (
            "P007",
            "|> show print",
            "|> show print\nact!Print = more\nmore!Print = print(\"a\")",
        ),
    ] {
        let dir = project(5, &good.replace(from, to));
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
    // The body that an author sends goes through the same rules.
    for (code, body) in [
        ("P008", "domain.Point(x: 1, y: 2) |> show print"),
        ("P009", "Point(1, 2) |> show print"),
    ] {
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
fn single_input_and_new_projects_select_the_edition() {
    let source = "R = A | Range(low Int, high Int)\nmain!Print = Range(high: 3, low: 1) |> f print\nf r = case r\n  Range(low, high) if low < high -> \"ok\"\n  _ -> \"no\"\n";
    let dir = tempdir().unwrap();
    let root = dir.path();
    assert_eq!(
        success(kit(root, &["single", "--edition", "5"], source)),
        "ok\n"
    );
    let named = "R = A | Range(low Int, high Int)\nmain = 1";
    let out = kit(root, &["single", "--check"], named);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("P003"),
        "{out:?}"
    );
    let positional = "Range(low Int, high Int)\nmain = Range(1,3)";
    let out = kit(root, &["single", "--check", "--edition", "5"], positional);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("P009"),
        "{out:?}"
    );

    success(kit(root, &["new", "five", "--edition", "5"], ""));
    assert_eq!(success(kit(root, &["run", "five"], "")), "Hello, Aiv!\n");
    success(kit(root, &["new", "usual"], ""));
    let config = fs::read_to_string(root.join("usual/aiv.toml")).unwrap();
    assert!(config.starts_with("edition = 4"), "{config}");
}

#[test]
fn arguments_with_effects_run_as_written() {
    let program = |value: &str| {
        project(
            5,
            &format!(
                "Pair(a Int, b Int)\nmain!Print = show(Pair(a: 1, b: 2))\nshow p Pair!Print = done({value})\ndone _p Pair!Print = print(\"done\")\nsay s n!Print =\n  let _ = print(s)\n  n\ntwice n = n * 2\n"
            ),
        )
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
    let dir = files(
        5,
        TWO,
        &[("domain", DOMAIN), ("legacy", one), ("main", main)],
    );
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
    refused(&dir, "P008", "Point needs no module");
    let next = apply(&repair(&["repair"]));
    assert_eq!(next["ok"], true, "{next}");
    assert_eq!(
        fs::read_to_string(root.join("src/main.aivl")).unwrap(),
        main
    );
}

#[test]
fn repair_asks_when_the_types_do_not_choose() {
    let same = "Point(x Int, y Int)\n";
    let main = "main = 1\nfirst p Point = p.x\n";
    let dir = files(
        5,
        TWO,
        &[("domain", DOMAIN), ("legacy", same), ("main", main)],
    );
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
    let out = kit(project(5, "main = Point(2,1)").path(), &["repair"], "");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["actions"][0]["action"], "decide");
}

#[test]
fn type_modules_and_shared_last_segments_need_no_import_line() {
    let policy = "entry = 'main'
[modules.main]
exports = ['main']
imports = ['aiv/console', 'billing/types', 'orders/types']
grants = ['Print']
[modules.'billing/types']
imports = ['orders/types']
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
    let dir = files(5, policy, &sources);
    prints(&dir, "a\n");
    for line in [
        "import orders/types\n",
        "import orders/types.{type Order}\n",
    ] {
        let path = dir.path().join("src/billing/types.aivl");
        fs::write(path, format!("{line}{billing}")).unwrap();
        refused(&dir, "P007", "Omit import lines");
    }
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
        "[modules.'billing/types']\nimports = ['orders/types']\n",
        "[modules.'billing/types']\n",
    );
    let sources = [
        ("billing/types", twice.as_str()),
        ("orders/types", orders),
        ("main", main),
    ];
    refused(&files(5, &policy, &sources), "P008", "Rename one module");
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
        let sources = [("domain", domain), ("item", source)];
        kit(files(5, policy, &sources).path(), &["check"], "")
    };
    success(check(&item("View")));
    let out = check(&item("domain.View"));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("View needs no module"),
        "{out:?}"
    );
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
    let dir = project(5, source);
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

    let missing = project(5, "main = show(Empty)\nshow s = case s\n  Empty -> 1\n");
    let d = refused(
        &missing,
        "T001",
        "Circle(center, radius) -> ?\n  Named(label) -> ?",
    );
    assert!(!d["message"].as_str().unwrap().contains("domain."), "{d}");
    // The printed patterns are complete source.
    let filled = "main = show(Empty)\nshow s = case s\n  Empty -> 1\n  Circle(center, radius) -> center.x + radius\n  Named(label) -> 2\n";
    success(kit(project(5, filled).path(), &["check"], ""));
    refused(
        &project(5, "main = show(Empty)\nshow s Point = s.x\n"),
        "T001",
        "Expected Point and found Shape.",
    );
}

#[test]
fn lessons_follow_the_edition_of_the_project() {
    let intro = success(kit(tempdir().unwrap().path(), &["teach"], ""));
    let four = project(4, "main = 1");
    let five = project(5, "main = 1");
    let outside = tempdir().unwrap();
    // The first thing an author reads holds the rules of the edition.
    let first = success(kit(five.path(), &["teach"], ""));
    let (program, topics) = first.split_once("aivk teach --TOPIC: ").unwrap();
    let (program, _) = program.split_once("aivk skeleton ").unwrap();
    let out = kit(outside.path(), &["single", "--edition", "5"], program);
    assert_eq!(success(out), "a7 late by 3 days\n");
    for topic in topics.split_whitespace() {
        let name = topic.split('[').next().unwrap();
        assert!(intro.contains(name), "{name}");
    }
    // Every author pays for it at every start, so it is no longer than in Edition 4.
    assert!(first.len() < intro.len() + program.len(), "{first}");
    assert_eq!(success(kit(four.path(), &["teach"], "")), intro);
    let mut changed = 0;
    for word in intro.split_whitespace().filter(|w| w.starts_with("--")) {
        let topic = word.split(['[', '=']).next().unwrap();
        if topic == "--error" {
            continue;
        }
        let read = |dir: &TempDir| success(kit(dir.path(), &["teach", topic], ""));
        let (old, new) = (read(&four), read(&five));
        assert_eq!(old, read(&outside), "{topic}");
        changed += usize::from(old != new);
        let text = new.replace("domain.Error", "");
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
                "{topic} still writes a module before {after}\n{new}"
            );
        }
        assert!(
            !new.contains('~') && !new.contains("dition 4") && !new.contains("edition=4"),
            "{topic}\n{new}"
        );
    }
    assert!(changed > 9, "{changed}");
    let error =
        |dir: &TempDir, code: &str| success(kit(dir.path(), &["teach", "--error", code], ""));
    assert!(error(&four, "P007").contains("positional constructors"));
    assert!(error(&five, "P007").contains("constructor fields by name"));
    assert!(error(&five, "P008").contains("without its module"));
    assert!(error(&five, "P009").contains("by name"));
    // A project whose manifest is otherwise wrong still gets its own edition.
    fs::write(five.path().join("aiv.toml"), "edition = 5\nentry = 1\n").unwrap();
    assert!(error(&five, "P007").contains("Edition 5"));
}

/// The complete programs that the lessons show must compile as they are printed.
#[test]
fn the_service_lesson_is_a_complete_edition_5_project() {
    let dir = project(5, "main = 1");
    let teach = |topic: &str| success(kit(dir.path(), &["teach", topic], ""));
    let service = teach("--service");
    let (_, rest) = service.split_once('\n').unwrap();
    let (config, rest) = rest.split_once("src/domain.aivl\n").unwrap();
    let (domain, item) = rest.split_once("src/item.aivl\n").unwrap();
    let config = config.replacen("edition=5\n", "", 1) + &teach("--encryption");
    let app = files(5, &config, &[("domain", domain), ("item", item)]);
    success(kit(app.path(), &["check"], ""));
}
