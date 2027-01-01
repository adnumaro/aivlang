//! map, filter, all, any, find and fold go through a list. They take the name of a function,
//! and no other place does, so no program holds a function as a value.
mod projects;
use serde_json::Value;
use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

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
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

/// What a program prints.
#[track_caller]
fn prints(source: &str, wanted: &str) {
    let out = kit(tempdir().unwrap().path(), &["single"], source);
    assert!(out.status.success(), "{source}\n{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), wanted, "{source}");
}

#[track_caller]
fn refused(source: &str, code: &str, why: &str) -> Value {
    let out = kit(
        tempdir().unwrap().path(),
        &["single", "--check", "--json"],
        source,
    );
    assert!(!out.status.success(), "{source}\n{out:?}");
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], code, "{source}\n{error}");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains(why), "{source}\n{message}");
    error
}

fn project(toml: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    projects::modules(dir.path(), toml);
    for (name, source) in files {
        projects::write(dir.path(), &format!("src/{name}.aivl"), source);
    }
    dir
}

const APP: &str = "entry = \"main\"\n[modules.main]\nexports = [\"main\", \"page\"]\nimports = [\"aiv/console\"]\ngrants = [\"Print\"]\n";

/// tests/javascript.rs runs this source in Node.js and bench/arm64/check.sh on Linux ARM64. It
/// ends with a list of 200,000 elements.
#[test]
fn the_answers_are_those_of_the_other_targets() {
    let source = format!(
        "main!Print = print(answers)\n{}",
        include_str!("fixtures/lists.aivl")
    );
    prints(&source, include_str!("fixtures/lists.txt"));
}

/// The order of the list, and nothing after the element that decides.
#[test]
fn the_named_function_acts_in_order_and_stops_with_the_answer() {
    let say = "say!Print x = print(x)\nis!Print x wanted = print(x) == wanted\nblank!Print x = print(x) == \"\"\nis_ok found = found != Error(Nil)\n";
    let main = "main!Print =\n  _ = map([\"a\", \"b\"], say)\n  _ = any([\"c\", \"d\", \"e\"], is(\"d\"))\n  _ = all([\"f\", \"g\"], blank)\n  _ = is_ok(find([\"h\", \"i\", \"j\"], is(\"i\")))\n  _ = fold([\"k\", \"l\"], \"\", last)\n  print(\"end\")\nlast!Print _ x = print(x)\n";
    prints(&format!("{main}{say}"), "a\nb\nc\nd\nf\nh\ni\nk\nl\nend\n");
}

/// As the arguments of a call, they are there before the first element, also without one.
#[test]
fn the_further_values_are_computed_once() {
    let source = "main!Print =\n  _ = map([\"a\", \"b\"], both(print(\"once\"), #))\n  _ = map([], both(print(\"also\"), #))\n  print(\"end\")\nboth!Print x y at = print(f\"$x $y $at:d\")\n";
    prints(source, "once\na once 0\nb once 1\nalso\nend\n");
}

/// The generator for Erlang tells two variables apart by their places, so each value needs one.
#[test]
fn several_computed_values_go_along_each_as_itself() {
    let more = "row x a b c = f\"$x$a$b$c \"\nadd text row = text <> row\nput text x a b = text <> x <> a <> b <> \" \"\nis x a b = x == a <> b\nnot_is x a b = x != a <> b\nflag b =\n  b -> \"y\"\n  _ -> \"n\"\nor_none found = case found\n  Ok(x) -> x\n  Error(Nil) -> \"none\"\n";
    for (use_of, wanted) in [
        ("map([\"x\", \"y\"], row(p.a, p.b, p.a <> p.b)) |> fold(\"\", add)", "x1212 y1212 "),
        ("filter([\"12\", \"21\", \"22\"], is(p.a, p.b)) |> fold(\"\", add)", "12"),
        ("any([\"11\", \"12\"], is(p.a, p.b)) |> flag", "y"),
        ("all([\"11\", \"22\"], not_is(p.a, p.b)) |> flag", "y"),
        ("find([\"22\", \"12\"], is(p.a, p.b)) |> or_none", "12"),
        ("fold([\"x\", \"y\"], p.b, put(p.a, p.b))", "2x12 y12 "),
    ] {
        prints(&format!("P(a String, b String)\nmain!Print = P(a: \"1\", b: \"2\") |> shown print\nshown p P = {use_of}\n{more}"), &format!("{wanted}\n"));
    }
}

#[test]
fn one_of_them_can_be_the_function_of_another() {
    prints(
        "main!Print = [[1, 2], [3]] |> map(filter(over(1))) map(map(text)) map(fold(\"\", add)) map(print)\nover n least = n > least\ntext n = f\"$n:d\"\nadd a b = a <> b\n",
        "2\n3\n",
    );
    // A position belongs to the list that is nearest.
    prints(
        "main!Print = [[\"a\", \"b\"], [\"c\"]] |> map(row(#)) map(print)\nrow cells at = map(cells, cell(at, #)) |> fold(\"\", add)\ncell x row column = f\"$row:d$column:d$x \"\nadd a b = a <> b\n",
        "00a 01b \n10c \n",
    );
}

#[test]
fn a_function_can_use_itself_for_the_parts_of_its_value() {
    prints(
        "Node(name String, below List(Node))\nmain!Print = Node(name: \"a\", below: [Node(name: \"b\", below: []), Node(name: \"c\", below: [])]) |> size text print\nsize node Node = node.below |> map(size) fold(1, add)\nadd a b = a + b\ntext n = f\"$n:d\"\n",
        "3\n",
    );
    // Its own list again never ends.
    refused(
        "main!Print = print(text(size(1, [1])))\nsize n list = list |> map(size(list)) fold(n, add)\nadd a b = a + b\ntext n = f\"$n:d\"\n",
        "T006",
        "never ends",
    );
}

#[test]
fn a_program_of_the_virtual_machine_can_use_any_named_function() {
    // A constructor, a function of the Kit and one of the language.
    prints(
        "Held(name String)\nmain!Print = [\"a\", \"b\"] |> map(Held) map(open) map(print) fold(\"\", add) print\nopen h Held = h.name\nadd a b = a <> b\n",
        "a\nb\nab\n",
    );
    // An equation that nobody uses can have one too.
    prints(
        "main!Print = print(\"a\")\nunused xs = map(xs, id)\nid x = x\n",
        "a\n",
    );
}

#[test]
fn effects_and_permissions_are_those_of_a_call() {
    let main = "main!Print = print(\"a\")\npage names = map(names, show)\nshow!Print name = greet(name)\ngreet!Print name = print(\"Hi \" <> name)\n";
    let dir = project(APP, &[("main", main)]);
    let error = kit(dir.path(), &["check"], "");
    let text = String::from_utf8(error.stderr).unwrap();
    assert!(
        text.contains(
            "Print exceeds the contract of main.page (main.page → main.show → main.greet → print)."
        ),
        "{text}"
    );
    let inspected = project(
        APP,
        &[("main", &main.replace("page names =", "page!Print names ="))],
    );
    let out = kit(inspected.path(), &["inspect"], "");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("page ! {Print}") && !text.contains("$"),
        "{text}"
    );
    let silent = APP.replace("grants = [\"Print\"]", "grants = []");
    let dir = project(
        &silent,
        &[("main", "main = 1\npage names = map(names, print)\n")],
    );
    let text = String::from_utf8(kit(dir.path(), &["check"], "").stderr).unwrap();
    assert!(text.starts_with("E301 · main.page uses print"), "{text}");
    // The form of the module has to allow a function of another one.
    let two = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"names\"]\ncalls = [CALLS]\n[modules.names]\nexports = [\"short\"]\n";
    let files = [
        ("main", "main = map([\"a\"], names.short(1))\n"),
        ("names", "short name n = #(name, n)\n"),
    ];
    let dir = project(&two.replace("CALLS", ""), &files);
    let text = String::from_utf8(kit(dir.path(), &["check"], "").stderr).unwrap();
    assert!(
        text.starts_with("A010 · main.main calls names.short"),
        "{text}"
    );
    let dir = project(&two.replace("CALLS", "\"names.short\""), &files);
    assert!(kit(dir.path(), &["check"], "").status.success());
}

#[test]
fn a_callback_names_its_effects_immediately_after_its_name() {
    let main = "main!Print = map([\"Ada\"], say)";
    for header in ["say text!Print", "say !Print text", "say! Print text"] {
        let source = format!("{main}\n{header} = print(text)\n");
        refused(&source, "P003", "say!Print text");
    }
    refused(
        "Book(title String)\nmain!Print = map([Book(\"Ada\")], say)\nsay book Book!Print = print(book.title)\n",
        "P003",
        "say!Print book Book",
    );
    refused(
        "main texts!Print = map(texts, print)",
        "P003",
        "main!Print texts",
    );
    refused("main !Print = map([\"Ada\"], print)", "P003", "main!Print");
}

#[test]
fn a_build_keeps_the_parameters_of_a_callback_when_it_adds_scoped_effects() {
    let manifest = r#"entry = "main"
[modules.main]
exports = ["main", "page"]
imports = ["aiv/console", "aiv/store/pages"]
grants = ["Print", "Write<pages>"]
"#;
    let source = r#"Book(id String, title String)
main!Print,Write<pages> = page([Book(id: "7", title: "Lima")])
page!Print,Write<pages> books = map(books, save("To "))
save book Book prefix =
  key = pages.key(book.id)
  _ = pages.put(key, book.title)
  print(prefix <> book.title)
"#;
    let dir = project(manifest, &[("main", source)]);
    let expected = source.replace(
        "save book Book prefix",
        "save!Print,Write<pages> book Book prefix",
    );
    for pass in 1..=2 {
        let out = kit(dir.path(), &["build"], "");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).contains("Corrected"),
            pass == 1
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
            expected
        );
    }
    let out = kit(dir.path(), &["run"], "");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"To Lima\n");
}

/// A list of results is as easy to lose as one of them.
#[test]
fn a_program_cannot_drop_the_results_of_each_element() {
    let end = "save n =\n  n > 1 -> Error(\"full\")\n  _ -> Ok(n)\nis_ok found = found != Error(\"full\")\nlabel yes =\n  yes -> \"saved\"\n  _ -> \"failed\"\n";
    for row in ["_ = map([1, 2], save)", "saved = map([1, 2], save)"] {
        let why = "main.main discards a Result.";
        refused(
            &format!("main!Print =\n  {row}\n  print(\"end\")\n{end}"),
            "T004",
            why,
        );
    }
    prints(
        &format!("main!Print = [1, 2] |> map(save) all(is_ok) label print\n{end}"),
        "failed\n",
    );
}

/// A value to use exactly once cannot go to every element.
#[test]
fn a_single_use_value_never_goes_along() {
    let dir = projects::example("protocol");
    let source = std::fs::read_to_string(dir.path().join("src/reserve.aivl")).unwrap();
    let begin = source
        .lines()
        .find(|line| line.contains("protocol.begin"))
        .unwrap();
    let name = begin.trim().split(' ').next().unwrap();
    let change = format!("{begin}\n  _ = map([1], keep({name}))");
    projects::write(
        dir.path(),
        "src/reserve.aivl",
        &(source.replace(begin, &change) + "\nkeep n handle = n\n"),
    );
    let text = String::from_utf8(kit(dir.path(), &["check"], "").stderr).unwrap();
    assert!(text.starts_with("L002"), "{text}");
}

/// The parts of a list run in the order of the source, each one once.
#[test]
fn a_spread_stands_anywhere_in_a_list() {
    prints(
        "main!Print = [print(\"a\"), ..two(\"b\"), print(\"c\"), ..two(\"d\"), ..none] |> fold(\"\", add) print\ntwo!Print x = [print(x), x]\nnone = []\nadd a b = a <> b\n",
        "a\nb\nc\nd\nabbcdd\n",
    );
    // Inside another list, and as the last value of a call.
    prints(
        "main!Print = rows([\"a\"]) |> map(fold(\"\", add)) map(print) fold(\"\", add) print\nrows xs = [[..xs, \"b\"], ..map([[\"c\"]], more(xs)), [..xs, ..xs]]\nmore x xs = [..x, ..xs]\nadd a b = a <> b\n",
        "ab\nca\naa\nabcaaa\n",
    );
    let end = "\nxs = [1]\nys = [\"a\"]\n";
    for (list, why) in [
        ("[..xs, \"b\"]", "Expected Int and found String."),
        ("[..xs, 2, \"b\"]", "Expected Int and found String."),
        ("[\"b\", ..xs, 2]", "Expected List(String) and found List(Int)."),
        ("[[1], ..[xs], ys]", "Expected List(Int) and found List(String)."),
        ("[..xs, ..ys]", "Expected List(Int) and found List(String)."),
        ("[..xs, ..3, 4]", "Expected List(Int) and found Int."),
    ] {
        let error = refused(&format!("main = {list}{end}"), "T001", why);
        assert_eq!(error["line"], 1, "{error}");
    }
}

/// A pattern reads the start of a list, so its refusal says how to reach the end.
#[test]
fn a_pattern_keeps_its_one_spread_at_the_end() {
    for pattern in ["[..a, b]", "[a, ..b, c]", "[..a, ..b]", "[a, ..b, ..c]"] {
        let source = format!("main = f([1])\nf xs = case xs\n  {pattern} -> 1\n  _ -> 2\n");
        refused(&source, "P003", "For the last element write a row for [x] and one for [_, ..rest].");
    }
}

#[test]
fn a_function_is_still_no_value() {
    let hint = "For each element of a list, name the function in map(xs, f) or map(xs, f(y)).";
    refused(
        "main = apply(1, add)\napply x f = f(x)\nadd x = x\n",
        "E203",
        hint,
    );
    refused(
        "main = map([1], g)\nf xs h = map(xs, h)\ng x = x\n",
        "E203",
        hint,
    );
    for source in [
        "main = map(add)\nadd x = x\n",
        "main = tally(filter(open))\ntally f = 1\nopen x = x\n",
        "main = 1\nkeep = fold(0, add)\nadd a b = a + b\n",
    ] {
        refused(
            source,
            "P003",
            "needs its list and gives a result, never a function.",
        );
    }
}

/// Each refusal says what to write.
#[test]
fn a_refusal_carries_its_repair() {
    let end = "\nadd x y = x + y\ntext x = x <> \"a\"\nlist = [1, 2]\n";
    for (row, code, why) in [
        (
            "map(list, 3)",
            "P003",
            "map ends with the name of a function, as in map(xs, f).",
        ),
        (
            "map(list, add())",
            "P003",
            "The function of map has no () without further values. Write map(xs, f).",
        ),
        (
            "map(list, add, 3)",
            "P003",
            "Further values go to the function, as in map(xs, f(y)).",
        ),
        (
            "fold(list, add, 0, 1)",
            "P003",
            "fold takes a list, the first result and the name of a function, as in fold(xs, 0, f).",
        ),
        (
            "map(list, add(3, _))",
            "P003",
            "The element is always the first value",
        ),
        (
            "add(#, 1)",
            "P003",
            "# is the position of an element, from 0.",
        ),
        (
            "map(list, fn(x) { x + 1 })",
            "P007",
            "Write an equation and name it here, as in map(xs, f), or map(xs, f(y)) with a further value.",
        ),
        (
            "map(list, x => x + 1)",
            "P007",
            "Write an equation and name it here",
        ),
        (
            "list |> map add(1) text",
            "P007",
            "map takes one list before |>, and its function stands in its parentheses, as in xs |> map(f) g.",
        ),
        (
            "list, add |> map text",
            "P007",
            "map takes one list before |>",
        ),
        (
            "list |> map(add(1 + 1)) text",
            "P007",
            "Name any other value in a row above.",
        ),
        (
            "map(list, add)",
            "T001",
            "add takes 2 values, and map gives it 1 value: the element. Write the others after its name, as in map(xs, f(y)).",
        ),
        (
            "map(list, add(1, 2))",
            "T001",
            "add takes 2 values, and map gives it 3 values: the element and 2 from its parentheses.",
        ),
        (
            "fold(list, 0, text)",
            "T001",
            "text takes 1 value, and fold gives it 2 values: the result so far, the element.",
        ),
        (
            "map(list, text)",
            "T001",
            "text takes String, and map gives it Int.",
        ),
        (
            "map(list, add(\"a\"))",
            "T001",
            "Expected Int and found String.",
        ),
        (
            "filter(list, add(1))",
            "T001",
            "add gives Int, and filter needs a function that gives Bool.",
        ),
        (
            "fold(list, \"\", add)",
            "T001",
            "The result of fold is String, as its first result is, and add gives Int.",
        ),
        (
            "map(3, add(1))",
            "T001",
            "Expected List(Int) and found Int.",
        ),
        (
            "map(list, missing(1))",
            "T001",
            "aivk skeleton main.missing writes it.",
        ),
        (
            "reduce(list, 0, add)",
            "T001",
            "reduce does not exist. Aiv has fold(xs, 0, f)",
        ),
        (
            "every(list, text)",
            "T001",
            "every does not exist. Aiv has all(xs, f)",
        ),
    ] {
        let error = refused(&format!("main = 1\nshown = {row}{end}"), code, why);
        assert_eq!(error["line"], 2, "{row} {error}");
    }
    refused(
        "main = map([1], n)\nn = 3\nf n Int = map([1], n)\n",
        "T001",
        "n is a value here, and map needs the name of a function",
    );
    for name in ["map", "filter", "all", "any", "find", "fold"] {
        refused(
            &format!("main = 1\n{name} x = x\n"),
            "P007",
            "means the same in every module. Choose another name here.",
        );
    }
}

/// The names are taken for equations alone.
#[test]
fn a_parameter_and_a_field_can_have_these_names() {
    prints(
        "Page(all Int, find Int)\nmain!Print = Page(all: 3, find: 4) |> total text print\ntotal page Page = add(page.all, page.find)\nadd map any = map + any\ntext n = f\"$n:d\"\n",
        "7\n",
    );
}

#[test]
fn recursion_reads_the_remaining_list_in_the_empty_row() {
    let source = r#"main!Print =
  _ = ["a", "b"] |> copy map(print)
  ["c"] |> last map(print)
copy xs = case xs
  [] -> xs
  [x, ..rest] -> [x, ..copy(rest)]
last xs = case xs
  [] -> [first(xs)]
  [x, ..rest] -> [x, ..last(rest)]
first xs = case xs
  [] -> "empty"
  [x, ..] -> x
"#;
    prints(source, "a\nb\nc\nempty\n");
}

#[test]
fn recursion_runs_an_implicit_call_once_per_element() {
    let source = r#"main!Print =
  _ = mark([])
  _ = print("start")
  ["a", "b"] |> mark map(print)
mark!Print xs = case xs
  [] -> []
  [x, ..rest] -> [add(x, suffix), ..mark(rest)]
suffix!Print = print("!")
add a b = a <> b
"#;
    prints(source, "start\n!\n!\na!\nb!\n");
}

#[test]
fn recursion_does_not_hide_repeated_pattern_names() {
    refused(
        "main = copy([1])\ncopy xs = case xs\n  [] -> []\n  [x, ..x] -> [id(x), ..copy(x)]\nid n = n\n",
        "T001",
        "Duplicate variable in pattern",
    );
    refused(
        "main = copy([1])\nx = 2\ncopy xs = case xs\n  [] -> []\n  [x, ..rest] -> [id(x), ..copy(rest)]\nid n = n\n",
        "P012",
        "x is a value of main",
    );
}

#[test]
fn anonymous_functions_cannot_move_a_call_before_the_list() {
    for argument in [r#"print("!")"#, "suffix"] {
        let source = format!(
            "main!Print = map([], x => add(x, {argument}))\nsuffix!Print = print(\"!\")\nadd a b = a <> b\n"
        );
        refused(&source, "P007", "even for an empty list");
    }
}

/// The step has to be one call that takes the element, and values that stay the same.
#[test]
fn any_other_recursion_stays_as_it_is() {
    let end = "\nadd a b = a + b\nover a b = a > b\n";
    for (header, body) in [
        (
            "f xs n",
            "[] -> []\n  [x, ..rest] -> [add(n, x), ..f(rest, n)]",
        ),
        (
            "f xs n",
            "[] -> []\n  [x, ..rest] -> [add(x, n), ..f(rest, n + 1)]",
        ),
        ("f xs", "[] -> []\n  [x, ..rest] -> [x + 1, ..f(rest)]"),
        ("f xs", "[] -> 0\n  [x, ..rest] -> add(x, f(rest))"),
        (
            "f xs n",
            "[] -> False\n  [x, ..rest] -> over(x, n) && f(rest, n)",
        ),
        (
            "f xs n",
            "[] -> True\n  [x, ..rest] -> over(x, add(n, 1)) && f(rest, n)",
        ),
        ("f xs n", "[] -> n\n  [x, ..rest] -> f(rest, add(x, n))"),
        ("f xs n", "[] -> 0\n  [x, ..rest] -> f(rest, add(n, x))"),
        ("f xs", "[] -> 0\n  [x] -> x\n  [_, ..rest] -> f(rest)"),
    ] {
        let source = format!("main = 1\n{header} = case xs\n  {body}{end}");
        let toml = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
        let dir = project(toml, &[("main", &source)]);
        let out = kit(dir.path(), &["build"], "");
        assert!(out.status.success(), "{source}\n{out:?}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
            source
        );
    }
}

#[test]
fn the_tools_know_them() {
    let main = "Task(title String, open Bool)\nmain!Print = print(\"a\")\npage tasks List(Task) user = tasks |> filter(open) HOLE join\nopen t Task = t.open\njoin lines = fold(lines, \"\", add)\nadd a b = a <> b\n";
    let ask = |hole: &str, args: &[&str]| {
        let app = APP.replace("\"main\", \"page\"", "\"main\"");
        let dir = project(&app, &[("main", &main.replace("HOLE", hole))]);
        let out = kit(dir.path(), args, "");
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let found = ask("map(row(user))", &["skeleton", "main.row"]);
    assert_eq!(found, "row task user = ?\n");
    let found = ask("map(?)", &["check"]);
    assert!(
        found.contains("? f(Task) -> String from tasks List(Task), user"),
        "{found}"
    );
    let found = ask("map(row(?))\nrow t Task who = who <> t.title", &["check"]);
    assert!(found.starts_with("P0"), "{found}");
    let whole = "map(row(user))";
    let row = |text: &str| {
        text.replace(
            " join\nopen",
            " join\nrow t Task who = who <> t.title\nopen",
        )
    };
    let app = APP.replace("\"main\", \"page\"", "\"main\"");
    let dir = project(&app, &[("main", &row(&main.replace("HOLE", whole)))]);
    let discover = |args: &[&str]| {
        let out = kit(dir.path(), &[&["discover", "main.page"], args].concat(), "");
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let all = discover(&["--from", "tasks"]);
    for line in [
        "map(List(a),f(a)->b)->List(b)\n",
        "filter(List(a),f(a)->Bool)->List(a)\n",
        "find(List(a),f(a)->Bool)->Result(a,Nil)\n",
        "fold(List(a),b,f(b,a)->b)->b\n",
    ] {
        assert!(all.contains(line), "{all}");
    }
    let asks = discover(&["--from", "tasks", "--to", "Bool"]);
    assert!(
        asks.contains("any(") && asks.contains("all(") && !asks.contains("map("),
        "{asks}"
    );
    assert_eq!(
        discover(&["--name", "map"]),
        "map(List(a),f(a)->b)->List(b)\n"
    );
    let lesson = ask(whole, &["teach", "--lists"]);
    assert!(
        lesson.contains("map(xs,row(user)) calls row(x,user) once for each x, in order."),
        "{lesson}"
    );
    let library = ask(whole, &["teach", "--library"]);
    assert!(
        library.contains("map, filter, all, any, find and fold need no module, see --lists."),
        "{library}"
    );
}
