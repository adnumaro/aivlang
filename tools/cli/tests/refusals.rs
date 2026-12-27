//! What a new author gets wrong first. The Kit corrects what it knows, and each refusal
//! prints the rows that work.
mod projects;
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
    let args = ["single", "--check", "--json"];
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

/// What `build` leaves in the file. Without Erlang it stops after that.
#[track_caller]
fn built(main: &str) -> String {
    let dir = project(
        "imports = [\"aiv/console\", \"aiv/json\"]\ngrants = [\"Print\"]\n",
        &[("main", main)],
    );
    build(&dir)
}

fn build(dir: &TempDir) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    let build = command.current_dir(dir.path()).arg("build").env("PATH", "");
    build.output().unwrap();
    fs::read_to_string(dir.path().join("src/main.aivl")).unwrap()
}

/// The Kit accepts the program, and `build` leaves this row in it.
#[track_caller]
fn corrected(main: &str, line: &str) {
    accepted(main);
    let text = built(&format!("{TYPES}{main}\n"));
    let rows: Vec<_> = text.lines().map(str::trim).collect();
    assert!(rows.contains(&line), "{line}\n{text}");
    accepted(&text[TYPES.len()..]);
}

#[test]
fn an_int_or_a_field_in_a_string_prints_its_template() {
    for (main, line) in [
        (
            "main!Print =\n  n = 3\n  print(f\"total $n\")",
            "print(f\"total $n:d\")",
        ),
        (
            "main!Print =\n  n = 3\n  s = \"a\"\n  print(f\"$s has $n.\")",
            "print(f\"$s has $n:d.\")",
        ),
        (
            "main!Print =\n  n = 3\n  m = 4\n  print(loud(f\"$n of $m\"))",
            "f\"$n:d of $m:d\" |> loud print",
        ),
        ("main =\n  n = 3\n  f\"total $n\"", "f\"total $n:d\""),
        (
            "main!Print =\n  n = 3\n  \"a\" |> f\"$0 $n\" print",
            "\"a\" |> f\"$0 $n:d\" print",
        ),
        (
            "main!Print =\n  o = Order(id: \"a\", total: 3)\n  print(f\"$o.id costs $o.total.\")",
            "o.id,o.total |> f\"$0 costs $1:d.\" print",
        ),
        (
            "main!Print =\n  o = Order(id: \"a\", total: 3)\n  o.id,o.total |> f\"$0 $1\" print",
            "o.id,o.total |> f\"$0 $1:d\" print",
        ),
        (
            "main!Print =\n  o = Order(id: \"a\", total: 3)\n  o.id,o.total |> f\"$0:d $1:d\" print",
            "o.id,o.total |> f\"$0 $1:d\" print",
        ),
    ] {
        corrected(main, line);
    }
    // Any other text after the colon is text.
    accepted("main!Print =\n  host = \"h\"\n  print(f\"$host:port $host:data\")");
    let d = refused("main!Print = print(\"total \" <> 3 + 1)");
    assert!(
        d["message"].as_str().unwrap().contains("as in f\"$n:d\""),
        "{d}"
    );
}

#[test]
fn reading_a_field_prints_the_header_with_its_type() {
    corrected("main = 1\nf o = o.total", "f o Order = o.total");
    corrected(
        "main = 1\nf o = o.total + 1\ng a b = a.id <> b",
        "f o Order = o.total + 1",
    );
    corrected(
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
            "main = f(1)\nf {word} =\n  a = {word} + 1\n  a * {word}"
        ));
        accepted(&format!("main = {word}(1)\n{word} n = n + 1"));
    }
    // The Kit makes up a name, so it asks for one. `aivk repair` writes its own everywhere.
    for (from, to) in [
        (
            "main =\n  type = \"a\"\n  type <> \"b\"\n",
            "main =\n  type_ = \"a\"\n  type_ <> \"b\"\n",
        ),
        (
            "main =\n  let type = \"a\"\n  type <> \"b\"\n",
            "main =\n  type_ = \"a\"\n  type_ <> \"b\"\n",
        ),
        (
            "main = f(1)\nf type = type + 1\n",
            "main = f(1)\nf type_ = type_ + 1\n",
        ),
        (
            "type = 3\nmain = type + 1\n",
            "type_ = 3\nmain = type_ + 1\n",
        ),
        (
            "main = Event(type: \"a\", at: 1).type\nEvent(type String, at Int)\n",
            "main = Event(type_: \"a\", at: 1).type_\nEvent(type_ String, at Int)\n",
        ),
    ] {
        let d = refused(from);
        let says = "type is a reserved word and cannot be used as a name. Choose another name, such as type_.";
        assert!(d["message"].as_str().unwrap().starts_with(says), "{d}");
        assert_eq!(rewritten(from), to);
    }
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
        corrected(main, line);
    }
    let rows: String = (0..20).map(|i| format!("  v{i} = {i}\n")).collect();
    accepted(&format!("main =\n{rows}  v0 + v19"));
    let rows: String = (0..30).map(|i| format!("  n == {i} -> {i}\n")).collect();
    accepted(&format!("main = f(3)\nf n =\n{rows}  _ -> 0"));
}

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let head = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
    projects::modules(&dir.path(), &format!("{head}{manifest}"));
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

/// The same names as in compiler/transition, where a transition is a module too.
#[test]
fn a_file_with_the_name_of_a_module_of_the_kit_is_refused() {
    for name in [
        "aiv", "aiv/tx", "aiv/anything", "gleam", "aiv_entry", "aiv_rt", "aiv_json", "aiv_search",
        "aiv_value", "aiv_bridge",
    ] {
        let dir = project("", &[("main", "main = 1\n")]);
        fs::create_dir_all(dir.path().join("src/aiv")).unwrap();
        fs::write(dir.path().join(format!("src/{name}.aivl")), "x = 1\n").unwrap();
        let said = message(&dir, "A004");
        assert!(said.starts_with("Invalid or reserved module name") && said.contains(name), "{said}");
    }
}

/// A name of a module that exists is an import that is missing. The message says which one.
#[test]
fn a_module_that_exists_and_is_not_imported_is_named() {
    let add = |path: &str| format!("main does not import {path}.");
    let price = ("price", "total seats Int = seats * 8\nhalf n Int = n / 2\n");
    let own = "[modules.price]\nexports = [\"total\"]\n";
    let old = format!("{own}[modules.\"old/price\"]\nexports = [\"total\"]\n");
    let circle = format!("{own}imports = [\"main\"]\ncalls = [\"any\"]\n");
    for (manifest, main, says) in [
        ("", "dict.size(dict.new)", add("aiv/dict")),
        ("", "list.length([1])", add("aiv/list")),
        ("", "clock.now()", add("aiv/clock")),
        (own, "price.total(1)", add("price")),
        (&old, "price.total(1)", add("old/price or price")),
        (
            own,
            "price.half(1)",
            "main does not import price, and price exports no half.".into(),
        ),
        (
            &circle,
            "price.total(1)",
            "price depends on main, so main cannot import it.".into(),
        ),
        (
            "",
            "nowhere.total(1)",
            "main has no module nowhere. It imports none.".into(),
        ),
    ] {
        let dir = project(manifest, &[("main", &format!("main = {main}\n")), price]);
        if manifest.is_empty() {
            fs::remove_file(dir.path().join("src/price.aivl")).unwrap();
        }
        if manifest.contains("old/") {
            fs::create_dir(dir.path().join("src/old")).unwrap();
            fs::write(dir.path().join("src/old/price.aivl"), price.1).unwrap();
        }
        let out = kit(dir.path(), &["check", "--json"], "");
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["message"], says, "{main}");
        let enough = says.starts_with("main does not import") && !says.contains("exports no");
        assert_eq!(d["code"], if enough { "A002" } else { "T001" }, "{main}");
        // One module is missing, and an import is enough: the command follows.
        let path = says.strip_prefix("main does not import ").and_then(|path| path.strip_suffix('.'));
        let path = path.filter(|path| !path.contains(' '));
        let command = path.map(|path| format!("aivk form modules/main imports+={path}"));
        assert_eq!(d["command"].as_str(), command.as_deref(), "{main}");
    }
}

#[test]
fn a_wrong_module_of_the_library_lists_the_ones_that_exist() {
    let import = |path: &str| {
        let imports = format!("imports = [\"{path}\"]\n");
        let dir = project(&imports, &[("main", "main = 1\n")]);
        String::from_utf8(kit(dir.path(), &["check"], "").stderr).unwrap()
    };
    let text = import("aiv/nothing");
    let (_, listed) = text.lines().next().unwrap().split_once("It has ").unwrap();
    let (listed, stores) = listed.split_once(", and ").unwrap();
    assert_eq!(
        stores,
        "aiv/store/NAME or aiv/once/NAME for a store that you name."
    );
    let listed: Vec<_> = listed.split(", ").collect();
    assert!(!listed.contains(&"aiv/ui"));
    assert!(import("aiv/ui").starts_with("A005"));
    for path in ["aiv/dict", "aiv/flow", "aiv/json"] {
        assert!(listed.contains(&path), "{text}");
    }
    for path in listed
        .into_iter()
        .chain(["aiv/store/pages", "aiv/once/pages"])
    {
        assert!(!import(path).starts_with("A005"), "{path}");
    }
}

/// The first line gives a reason and a correction, and both are of the row that the
/// place names. The rows that the Kit corrects itself are not there.
#[test]
fn a_reason_and_its_correction_are_of_one_row() {
    let escapes = Path::new("../../bench/escapes/syntax/paired");
    assert!(kit(escapes, &["check"], "").status.success());
    let dir = project(
        "",
        &[(
            "main",
            "main = first(1) + second(2)\nfirst n Int = n + 1\nsecond n =\n  let use = n + 1\n  use * 2\n",
        )],
    );
    let told = message(&dir, "P003");
    assert_eq!(
        told,
        "use is a reserved word and cannot be used as a name. Choose another name, such as use_."
    );
}

/// However many annotations and files.
#[test]
fn needless_annotations_go() {
    let dir = project(
        "imports = [\"rules\"]\ncalls = [\"any\"]\n[modules.rules]\nexports = [\"h\", \"k\"]\n",
        &[
            (
                "main",
                "main = f(1) + g(2,3)\nf x Int = x + 1\ng a Int b Int =\n  c = a + b\n  c * 2\n",
            ),
            ("rules", "h s String = s <> \"!\"\nk n Int = n * 2\n"),
        ],
    );
    assert_eq!(
        build(&dir),
        "main = f(1) + g(2,3)\nf x = x + 1\ng a b =\n  c = a + b\n  c * 2\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("src/rules.aivl")).unwrap(),
        "h s = s <> \"!\"\nk n = n * 2\n"
    );
}

/// Each equation that uses the type is named too, with "the same".
#[track_caller]
fn first_line(dir: &TempDir, code: &str) -> String {
    message(dir, code).lines().next().unwrap().to_owned()
}

/// Nobody can use an equation that its module does not export, so it is what moves.
#[test]
fn a_type_beside_an_equation_that_nobody_can_call_names_the_move() {
    let types = "Order(id String, units Int)\ndouble n = n * 2\n";
    let main = "main = total(Order(id: \"a\", units: 3))\ntotal o Order = o.units\n";
    let alone = "imports = [\"domain\"]\ncalls = [\"any\"]\n[modules.domain]\n";
    let dir = project(alone, &[("main", main), ("domain", types)]);
    assert_eq!(
        first_line(&dir, "P008"),
        "Order belongs to domain, because domain also holds double. Only a module without equations shares how to build its types. Move double from domain to main."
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
    // With an export the type belongs to its module, and no export gives one.
    let shared = "imports = [\"domain\"]\ncalls = [\"any\"]\n[modules.domain]\nexports = [\"double\"]\n";
    let dir = project(shared, &[("main", main), ("domain", types)]);
    assert_eq!(
        first_line(&dir, "T008"),
        "Only domain builds Order. domain exports nothing that gives one. Export an equation that does, or declare Order in a module that holds only types."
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
        "f\"$n:d\" n Int->String\n"
    );
    assert_eq!(ask(&["--to", "String"]), "f\"$n:d\" n Int->String\n");
    assert_eq!(
        ask(&["--args", "String,Int", "--to", "String"]),
        "f\"$a $b:d\" a String b Int->String\n"
    );
    assert_eq!(ask(&["--args", "Int", "--to", "Int"]), "none\n");
    let dir = project("imports = [\"aiv/int\"]\n", &[("main", "main = 1\n")]);
    let text = message(&dir, "A005");
    assert!(
        text.starts_with("The Kit has no module aiv/int. A template writes an Int"),
        "{text}"
    );
}

/// Write the rows that the refusal prints, and nothing else. `build` writes the rest.
#[track_caller]
fn rewritten(main: &str) -> String {
    let dir = project(
        "imports = [\"aiv/console\"]\ngrants = [\"Print\"]\n",
        &[("main", main)],
    );
    let read = |args: &[&str]| -> Value {
        serde_json::from_slice(&kit(dir.path(), args, "").stdout).unwrap()
    };
    for _ in 0..3 {
        let report = read(&["repair"]);
        if report["ok"] == true {
            return build(&dir);
        }
        let action = &report["diagnostics"][0]["actions"][0];
        assert_eq!(action["action"], "repair", "{main}\n{report}");
        let (base, id) = (report["base"].as_str(), action["id"].as_str());
        read(&["repair", "--base", base.unwrap(), "--apply", id.unwrap()]);
    }
    panic!("more than one round\n{main}");
}

/// Layouts of other languages. The Kit prints the rows.
#[test]
fn a_body_in_another_layout_prints_its_rows() {
    let loud = "loud s = s <> \"!\"\n";
    for (body, rows) in [
        (
            "main!Print =\n  \"a\"\n  |> loud\n  |> print\n",
            "main!Print = \"a\" |> loud print\n",
        ),
        (
            "main!Print =\n  s =\n    \"a\"\n    |> loud\n    |> loud\n  print(s)\n",
            "main!Print =\n  s = \"a\" |> loud loud\n  print(s)\n",
        ),
        (
            "main!Print = \"a\" |> loud() |> print()\n",
            "main!Print = \"a\" |> loud print\n",
        ),
        (
            "main!Print = print(\n  loud(\n    \"a\",\n  ),\n)\n",
            "main!Print = \"a\" |> loud print\n",
        ),
    ] {
        assert_eq!(rewritten(&format!("{body}{loud}")), format!("{rows}{loud}"));
    }
    let rows = "f x =\n  x > 1 -> \"a\"\n  x < 0 -> \"b\"\n  _ -> \"c\"\n";
    for body in [
        "f x =\n  if x > 1 then \"a\"\n  else if x < 0 then \"b\"\n  else \"c\"\n",
        "f x = if x > 1 { \"a\" } else if x < 0 { \"b\" } else { \"c\" }\n",
        "f x =\n  if x > 1 {\n    \"a\"\n  } else {\n    if x < 0 {\n      \"b\"\n    } else {\n      \"c\"\n    }\n  }\n",
        "f x =\n  x > 1 -> \"a\" x < 0 -> \"b\" _ -> \"c\"\n",
        "f x =\n  x > 1 ->\n    \"a\"\n  x < 0 ->\n    \"b\"\n  _ ->\n    \"c\"\n",
        "f x =\n  x > 1 -> \"a\"\n  x < 0 -> \"b\"\n  \"c\"\n",
        "f x = x > 1 -> \"a\"\n  x < 0 -> \"b\"\n  _ -> \"c\"\n",
        "f x = {\n  x > 1 -> \"a\"\n  x < 0 -> \"b\"\n  _ -> \"c\"\n}\n",
    ] {
        assert_eq!(
            rewritten(&format!("main = f(1)\n{body}")),
            format!("main = f(1)\n{rows}")
        );
    }
    // The comma separates the inputs of a chain here, and two rows of a case below.
    let one_row =
        "main = f(\"a\")\nadd a b = a <> b\nf s = s == \"x\" -> s,\"y\" |> add print _ -> s\n";
    assert_eq!(
        rewritten(
            &one_row
                .replace("f s =", "f s!Print =")
                .replace("main =", "main!Print =")
        ),
        "main!Print = f(\"a\")\nadd a b = a <> b\nf s!Print =\n  s == \"x\" -> s,\"y\" |> add print\n  _ -> s\n"
    );
    let commas = "main = f(\"a\")\nf s = case s { \"x\" -> 1, \"y\" -> 2, _ -> 3 }\n";
    assert_eq!(
        rewritten(commas),
        "main = f(\"a\")\nf s = case s\n  \"x\" -> 1\n  \"y\" -> 2\n  _ -> 3\n"
    );
    let words = "main = f(1)\nf x =\n  x > 1 or x < 0 -> \"a\"\n  not (x == 1) and x == 0 -> \"b\"\n  _ -> \"c\"\n";
    let signs = "main = f(1)\nf x =\n  x > 1 || x < 0 -> \"a\"\n  !(x == 1) && x == 0 -> \"b\"\n  _ -> \"c\"\n";
    assert_eq!(rewritten(words), signs);
    let split = "main = f(1)\nf x =\n  x > 1 ||\n    x < 0 ->\n    \"a\"\n  _ -> \"c\"\n";
    assert_eq!(
        rewritten(split),
        "main = f(1)\nf x =\n  x > 1 || x < 0 -> \"a\"\n  _ -> \"c\"\n"
    );
    // Only the author knows what happens if the second condition does not hold.
    let chained = refused("main = f(1)\nf x =\n  x > 1 -> x < 9 -> \"a\"\n  _ -> \"c\"\n");
    let message = chained["message"].as_str().unwrap();
    assert!(
        message.contains("x > 1 -> case x < 9\n    True -> \"a\"\n    False -> ?"),
        "{message}"
    );
}

#[test]
fn a_case_in_another_layout_prints_its_rows() {
    let rows = "main = sum([1])\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> x + sum(rest)\n";
    for body in [
        "sum xs = case xs {\n  [] -> 0\n  [x, ..rest] -> x + sum(rest)\n}\n",
        "sum xs = case xs { [] -> 0 [x, ..rest] -> x + sum(rest) }\n",
        "sum xs = case xs { [] -> 0, [x, ..rest] -> x + sum(rest) }\n",
        "sum xs =\n  [] -> 0\n  [x, ..rest] -> x + sum(rest)\n",
        "sum xs =\n  match xs with\n  | [] -> 0\n  | [x, ..rest] -> x + sum(rest)\n",
        "sum xs = {\n  case xs {\n    [] -> {\n      0\n    }\n    [x, ..rest] -> {\n      x + sum(rest)\n    }\n  }\n}\n",
    ] {
        assert_eq!(
            rewritten(&format!("main = sum([1])\n{body}")),
            rows,
            "{body}"
        );
    }
    // Conditions below a pattern become a case of their own.
    let nested = "main = f(Ok(1))\nf r = case r\n  Ok(n) ->\n    n > 1 -> \"a\"\n    _ -> \"c\"\n  Error(_) -> \"d\"\n";
    let asked = "main = 1 |> Ok f\nf r = case r\n  Ok(n) -> case n > 1\n    True -> \"a\"\n    False -> \"c\"\n  Error(_) -> \"d\"\n";
    assert_eq!(rewritten(nested), asked);
    // A case can stand in any row of a decision.
    accepted(
        "main = f(1,Ok(2))\nf a r =\n  a > 1 -> case r\n    Ok(n) -> n\n    Error(_) -> a\n  a < 0 -> 1\n  _ -> case r\n    Ok(n) -> n\n    Error(_) -> 0",
    );
    // The author decides what the other cases mean.
    let d = refused("main = f(1)\nf x =\n  x > 1 -> \"a\"");
    assert!(
        d["message"].as_str().unwrap().ends_with("Write _ -> ?"),
        "{d}"
    );
}

/// The Kit prints nothing when the rows could mean something else.
#[test]
fn a_body_with_two_readings_is_not_rewritten() {
    for main in [
        // Two parameters: which one do the patterns match?
        "main = f([1],[2])\nf xs ys =\n  [] -> 0\n  [x, ..rest] -> x",
        "main = f(1)\nf x = g((x + 1) * 2\ng x = x",
        // Where do the stages end and the second condition start?
        "main = f(\"a\")\nf s = s == \"x\" -> s |> loud loud s == \"y\" -> \"b\" _ -> s",
        // Position tells what the 1 means, and the row without underscores would not.
        "main = f(Late(days: 1, fee: 1))\nLate(days Int, fee Int)\nf l = case l\n  Late(_, 1) -> 0\n  _ -> 1",
    ] {
        let d = refused(main);
        assert!(
            !d["message"].as_str().unwrap().contains(" Write "),
            "{main}\n{d}"
        );
    }
}

#[test]
fn skipped_fields_and_empty_fallbacks_print_the_short_form() {
    let doc = "main = f(Doc(owner: \"a\", edition: 1, title: \"t\"))\nDoc(owner String, edition Int, title String)\nf d = case d\n";
    for (row, line) in [
        (
            "Doc(owner, _, title) -> owner <> title",
            "Doc(owner, title, ..) -> owner <> title",
        ),
        ("Doc(owner, _, _) -> owner", "Doc(owner, ..) -> owner"),
        (
            "Doc(owner: o, edition: _, title: _) -> o",
            "Doc(owner: o, ..) -> o",
        ),
    ] {
        corrected(&format!("{doc}  {row}"), line);
    }
    let json = "imports = [\"aiv/json\"]\n";
    for (read, written, last) in [
        ("r@last(null)", "r@last", "v"),
        ("r@moves([])", "json.items(r@moves)", "json.array(v)"),
    ] {
        let main = format!("main r =\n  v = {read}\n  {last}\n");
        let dir = project(json, &[("main", &main)]);
        assert_eq!(build(&dir), main.replace(read, written));
    }
}

/// `x |> f(y)` reads as f(x,y) in the languages that have a pipe.
#[test]
fn arguments_of_the_first_stage_move_before_the_pipe() {
    let join = "join a b = a <> b\nmain!Print = ";
    let dir = |row: &str| format!("{join}{row}\n");
    assert_eq!(
        rewritten(&dir("\"a\" |> join(\"b\") print")),
        dir("\"a\", \"b\" |> join print")
    );
    assert_eq!(
        rewritten(&dir("\"a\" |> join(\"b\") |> print")),
        dir("\"a\", \"b\" |> join print")
    );
}

#[test]
fn a_sign_of_another_language_prints_the_right_one() {
    for (main, line) in [
        ("main = \"a\";", "main = \"a\""),
        ("main = 'a b' <> 'c'", "main = \"a b\" <> \"c\""),
        ("main = f(1)\nf x =\n  let y = x + 1;\n  y;", "y = x + 1"),
    ] {
        corrected(main, line);
    }
    corrected("main = \"a\" ++ \"b\"", "main = \"a\" <> \"b\"");
    for (main, says) in [
        ("main = f(1)\nf x = \\x -> x", "A function is no value"),
        ("main = 1 @@ 2 ^ 3", "^ means nothing in an equation"),
    ] {
        let d = refused(main);
        assert_eq!(d["code"], "P001", "{d}");
        assert!(d["message"].as_str().unwrap().contains(says), "{d}");
    }
    let rows = "main = f(1)\nf x =\n  y = x + 1\n  y * 2\n";
    for body in [
        "  let y = x + 1\n  return y * 2\n",
        "  y = x + 1\n  return y * 2\n",
    ] {
        assert_eq!(rewritten(&format!("main = f(1)\nf x =\n{body}")), rows);
    }
    // The six functions for a list need no module, so the Kit takes this one away.
    let source = "main = list.map([1],f)\nf x = x\n";
    assert_eq!(rewritten(source), "main = map([1],f)\nf x = x\n");
    let d = refused("main = list.sort([1])");
    let says = d["message"].as_str().unwrap();
    assert!(
        says.starts_with("main does not import aiv/list, and aiv/list exports no sort. aivk teach --library=list prints its functions.")
            && says.contains("map(xs, f), filter, all, any, find and fold go through a list"),
        "{d}"
    );
}

/// The fault that would come next is already in the first refusal.
/// Five equations with one fault each. Every fault is there, at its own row.
#[test]
fn every_equation_at_fault_is_named_in_one_round() {
    let right = "main!Print = Order(id: \"a\", total: 3) |> card print
card o Order = o.id <> size(o.total)
size n =
  n > 2 -> \"big\"
  _ -> \"small\"
stage s = case s
  Ok(why) -> why
  Error(Nil) -> \"none\"
twice n = n * 2
tax n = twice(n) / 10
";
    accepted(right);
    for faults in [
        // What the checker finds, each with the right types around it.
        [
            ("o.id <> size", "o.id <> siz", 4),
            ("-> \"big\"", "-> 1", 7),
            ("  Error(Nil) -> \"none\"\n", "", 8),
            ("n * 2", "n * \"2\"", 10),
            ("twice(n) /", "twice(n, 1) /", 11),
        ],
        // What the parser finds.
        [
            ("Order = o.id", "Order = = o.id", 4),
            ("\"big\"", "\"big", 6),
            ("case s\n", "case\n", 8),
            ("n * 2", "n * ", 11),
            ("twice(n) /", "twice(n /", 12),
        ],
    ] {
        let mut main = right.to_owned();
        for (old, new, _) in faults {
            assert_eq!(main.matches(old).count(), 1, "{old}");
            main = main.replace(old, new);
        }
        let d = refused(&main);
        let message = d["message"].as_str().unwrap();
        let mut rows = vec![d["line"].as_u64().unwrap()];
        for line in message.lines().filter(|line| line.starts_with("Also ")) {
            let (_, places) = line.split(':').next().unwrap().split_once(" on ").unwrap();
            rows.extend(places.split(", ").map(|row| row[5..].parse::<u64>().unwrap()));
        }
        rows.sort();
        assert_eq!(rows, faults.map(|(.., row)| row), "{main}\n{d}");
    }
    // Everything can depend on a type, so one that does not parse ends the round.
    let d = refused("main = 1 +\nShape = Round Paid | Flat");
    assert!(!d["message"].as_str().unwrap().contains("Also "), "{d}");
}

/// `single` has no project, and its hint leads to the same lesson.
#[test]
fn a_program_from_stdin_leads_to_the_lessons() {
    let d = refused("main = 1 2");
    let hint = d["hint"].as_str().unwrap();
    assert!(hint.contains("aivk teach --error"), "{d}");
    let dir = tempdir().unwrap();
    let lesson = |args: &[&str]| {
        let out = kit(dir.path(), &[&["teach"], args].concat(), "");
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    };
    let (ok, text) = lesson(&["--error", "P007"]);
    assert!(
        ok && !text.contains('~') && text.contains("column 1"),
        "{text}"
    );
    assert!(!lesson(&["--print", "--error", "P007"]).0);
}

/// One row can need two repairs. Name both, so that they cost one round.
#[test]
fn a_row_with_a_second_fault_names_it() {
    let d = refused("main = size(f(\"a\"))\nsize n = 1\nf s:String = Order(s, 4)");
    let message = d["message"].as_str().unwrap();
    // The Kit corrects the header itself, so only the fault of its author is there.
    assert_eq!(d["code"], "P009", "{d}");
    assert!(message.starts_with("Write each field of Order"), "{d}");
}

/// Forms that a new author brings from Rust, Go or TypeScript.
#[test]
fn a_form_of_another_language_prints_the_row_of_this_one() {
    for (from, to) in [
        (
            "main = f(1)\nfn f(x: Int) -> Int { x + 1 }\n",
            "main = f(1)\nf x = x + 1\n",
        ),
        (
            "main = f(1)\nfn f(x: Int) -> Int {\n  let y = x + 1\n  y\n}\n",
            "main = f(1)\nf x =\n  y = x + 1\n  y\n",
        ),
        (
            "main = f(1)\nf n =\n  n > 2 => \"big\"\n  otherwise -> \"small\"\n",
            "main = f(1)\nf n =\n  n > 2 -> \"big\"\n  _ -> \"small\"\n",
        ),
        (
            "main = f(1)\nf n = match n {\n  1 => \"a\",\n  _ => \"b\",\n}\n",
            "main = f(1)\nf n = case n\n  1 -> \"a\"\n  _ -> \"b\"\n",
        ),
        (
            "main = f(1)\nf n =\n  n > 2 -> \"big\"\n  else -> \"small\"\n",
            "main = f(1)\nf n =\n  n > 2 -> \"big\"\n  _ -> \"small\"\n",
        ),
        (
            "main!Print = \"a\" |> hi print\nhi s = f\"id $s or ${s}\"\n",
            "main!Print = \"a\" |> hi print\nhi s = f\"id $s or $s\"\n",
        ),
        (
            "main = f(1)\nf n = match n {\n  1 => {\n    let y = n + 1;\n    y * 2\n  },\n  _ => 0,\n}\n",
            "main = f(1)\nf n = case n\n  1 ->\n    y = n + 1\n    y * 2\n  _ -> 0\n",
        ),
        // The binding serves the rows below it only.
        (
            "main = f(1)\nf n =\n  n > 9 -> 0\n  y = n + 1\n  y > 3 -> 1\n  y > 2 -> 2\n  _ -> 3\n",
            "main = f(1)\nf n =\n  n > 9 -> 0\n  _ ->\n    y = n + 1\n    case y > 3\n      True -> 1\n      False -> case y > 2\n        True -> 2\n        False -> 3\n",
        ),
        (
            "main = f(1)\nf n = n > 2 ? \"a\" : \"b\"\n",
            "main = f(1)\nf n =\n  n > 2 -> \"a\"\n  _ -> \"b\"\n",
        ),
        (
            "main!Print = println(\"a\")\n",
            "main!Print = print(\"a\")\n",
        ),
        (
            "main!Print = \"a\" |> loud print\nloud s = twice (s) <> \"!\"\ntwice s = s <> s\n",
            "main!Print = \"a\" |> loud print\nloud s = twice(s) <> \"!\"\ntwice s = s <> s\n",
        ),
        (
            "Order(id String, total Int)\nmain = f(Order { id: \"a\", total: 3 })\nf o Order = o.id\n",
            "Order(id String, total Int)\nmain = f(Order(id: \"a\", total: 3))\nf o Order = o.id\n",
        ),
        (
            "Stage = Paid | Held(String)\nmain = f(Stage::Paid)\nf s = case s\n  Stage::Paid -> 1\n  _ -> 2\n",
            "Stage = Paid | Held(String)\nmain = f(Paid)\nf s = case s\n  Paid -> 1\n  _ -> 2\n",
        ),
    ] {
        assert_eq!(rewritten(from), to);
    }
    for (main, says) in [
        ("main = Order::new(1)", "There is no ::."),
        // The value can have another type.
        (
            "main = f(1)\nf x =\n  let y: Int = x + 1\n  y",
            "y has the type of its value. Leave Int out if that is the type.",
        ),
        ("main = f(1)\nf n = n + ", "no value on its right side"),
        (
            "main = f(1)\nf n = case n\n  1 ->\n  _ -> 2",
            "ends too soon",
        ),
        ("main = \"a", "no closing quote"),
        (
            "main = f(1)\nf n = case n\n  1 ->\n  y = n + 1\n  y * 2\n  _ -> 0",
            "Indent the bindings of a row by two spaces.",
        ),
        (
            "main = f(1)\nf n = case n\n  1 ->\n    y = n + 1\n  _ -> 0",
            "A body ends with its result",
        ),
        (
            "main = f(1)\nf n =\n  n > 1 ->\n    y = n + 1\n    y > 2 -> 1\n  _ -> 0",
            "Choose with case",
        ),
        (
            "main = f(1)\nf n =\n  n > 1 ->\n    y = n + 1\n    y\n    y + 1\n  _ -> 0",
            "so nothing follows it",
        ),
        (
            "main = f(fn(x) { x + 1 })\nf g = g(1)",
            "A function is no value.",
        ),
        ("main = f(1)\nf x = if x > 1", "This if has no else."),
        (
            "main = f(1)\nf x =\n  if x > 1\n    \"a\"\n  \"b\"",
            "This if has no else.",
        ),
        ("main = f(1)\nf x = x + 1 2 =", "cannot stand here"),
    ] {
        let d = refused(main);
        let message = d["message"].as_str().unwrap();
        assert!(
            message.contains(says) && !message.contains("Gleam"),
            "{main}\n{d}"
        );
        assert!(!message.contains("expected one of"), "{main}\n{d}");
    }
}

#[test]
fn a_refusal_names_the_fault_behind_the_rows_that_it_prints() {
    let d = refused("main!Print = print(True)\nsize type = type + 1");
    assert_eq!(d["code"], "P003");
    assert_eq!(
        d["message"],
        "type is a reserved word and cannot be used as a name. Choose another name, such as type_.
Also T001 on line 3: Expected String and found Bool."
    );
}

/// What an author brings from another language, and what the refusal must not repeat.
#[test]
fn a_word_before_a_name_goes_and_a_second_name_for_a_type_is_explained() {
    for word in ["pure ", "pub pure ", "function ", "pub fn "] {
        corrected(
            &format!("main = add(1,2)\n{word}add(x, y) {{ x + y }}"),
            "add x y = x + y",
        );
    }
    accepted("main = pure(1)\npure x = x + 1");
    let d = refused("main = 1\ntype Receipt = Order");
    let message = d["message"].as_str().unwrap();
    assert!(message.ends_with("wrap it as Receipt(Order)."), "{d}");
    let d = refused("main =\n  _other = 1\n  2");
    assert!(d["message"].as_str().unwrap().contains("_ ="), "{d}");
}

/// A row in a body names a value as the top of a module does.
#[test]
fn a_name_in_a_body_needs_no_let() {
    accepted("main =\n  q = \"a\"\n  q = q <> \"b\"\n  q");
    corrected("main =\n  let q = \"a\"\n  let _ = q\n  q", "q = \"a\"");
    for (main, says) in [
        ("main = f(1)\nf n =\n  n = 1", "or == to compare."),
        (
            "main = f(1)\nf n = case n\n  1 ->\n    n = 2\n  _ -> 3",
            "A body ends with its result",
        ),
        ("main = f(1)\nf n = n = 1", "== compares two values."),
        (
            "main =\n  twice x = x * 2\n  twice(3)",
            "Write a function as an equation of its own",
        ),
        (
            "main =\n  #(a, b) = #(1, 2)\n  a + b",
            "A row names one value",
        ),
    ] {
        let d = refused(main);
        assert!(d["message"].as_str().unwrap().contains(says), "{main}\n{d}");
    }
    // A type that goes on with = names no value.
    accepted("Step\n  = On\n  | Off\nmain = On == Off");
}

/// Nothing else is wrong when the only equation of a module is.
#[test]
fn the_only_equation_leaves_no_second_fault() {
    let dir = tempdir().unwrap();
    let out = kit(dir.path(), &["single", "--check"], "main x = x\n");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.starts_with("A009") && !said.contains("Then"), "{said}");
}

/// The Kit names the next step and never one that fails.
#[test]
fn a_habit_from_another_language_gets_the_right_advice() {
    corrected("main = \"a\" + \"b\"", "main = \"a\" <> \"b\"");
    corrected("main = not (1 == 2)", "main = !(1 == 2)");
    accepted("main = not(True)\nnot b = !b");
    for (source, says) in [
        (
            "main = f(1)\nf n =\n  42 -> 1\n  _ -> n",
            "is a condition. This one is Int",
        ),
        (
            "main = row(#(1,2))\nrow seat = seat.0",
            "needs the type of seat",
        ),
        (
            "main = f(\"a\")\nf s = case s\n  prefix <> id -> id\n  _ -> s",
            "starts with a literal",
        ),
    ] {
        let d = refused(source);
        assert!(d["message"].as_str().unwrap().contains(says), "{d}");
    }
}

/// A row can start with any letter, also in a file of another tool.
#[test]
fn a_row_of_another_script_is_refused_and_no_crash() {
    for row in ["\u{e9}t\u{e9} x 6", "\u{65e5}\u{672c} = 1", "ab \u{e9}= 1"] {
        let dir = project("", &[("main", &format!("main = 1\n{row}\n"))]);
        let out = kit(dir.path(), &["check", "--json"], "");
        assert_eq!(out.status.code(), Some(1), "{row} {out:?}");
    }
}
