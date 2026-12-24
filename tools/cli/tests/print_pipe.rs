//! Offline row, effect, source-span and token checks for print and pipe.
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::TempDir;

const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";

fn project(source: &str, policy: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("entry='main'\n[modules.main]\nexports=['main']\n{policy}\n"),
    )
    .unwrap();
    dir
}

fn kit(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.current_dir(dir.path()).env("ERL_FLAGS", "+S 1");
    cmd
}

#[track_caller]
fn run(source: &str, expected: &str) {
    let dir = project(source, PRINT);
    let out = kit(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{source}: {out:?}");
    assert_eq!(out.stdout, expected.as_bytes());
}

#[track_caller]
fn reject(source: &str, policy: &str, code: &str) -> Value {
    let dir = project(source, policy);
    let out = kit(&dir).args(["check", "--json"]).output().unwrap();
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{source}: {out:?}"
    );
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{source}: {d}");
    d
}

#[test]
fn nested_cases_decisions_and_bindings_preserve_expression_boundaries() {
    run(
        r#"Seat = Free | Held(String)
main!Print =
  ticket = "Ada" |> Held owner
  _ = ticket |> decorate print
  ticket == "Ada" -> ticket |> Held display
  _ -> print("wrong")
decorate s = "[" <> s <> "]"
display seat!Print = case seat
  Free -> print("free")
  Held(name) -> case name
    "Ada" -> name |> decorate print
    _ -> print(name <> "!")
owner seat = case seat
  Free -> "free"
  Held(name) -> name"#,
        "[Ada]\n[Ada]\n",
    );
}

#[test]
fn an_imported_constructor_is_a_stage_without_its_module() {
    let dir = project(
        r#"main!Print = "Ada" |> Held owner print
owner seat = case seat
  Free -> "available"
  Held(name) -> name"#,
        "imports=['domain','aiv/console']\ngrants=['Print']\n[modules.domain]\nexports=[]",
    );
    fs::write(
        dir.path().join("src/domain.aivl"),
        "Seat = Free | Held(String)\n",
    )
    .unwrap();
    let out = kit(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"Ada\n");
}

#[test]
fn each_input_and_stage_runs_once_from_left_to_right() {
    run(
        r#"main!Print = left(),right() |> board add("!") print
left!Print =
  _ = print("first")
  "Lima"
right!Print =
  _ = print("second")
  "B2"
board town gate!Print =
  _ = print("third")
  town <> " at " <> gate
add s suffix!Print =
  _ = print("fourth")
  s <> suffix"#,
        "first\nsecond\nthird\nfourth\nLima at B2!\n",
    );
}

#[test]
fn only_a_formatted_literal_interpolates() {
    run(
        r#"main!Print =
  s = "Aiv"
  _ = print(f"Hello $s, $$5" <> " + $3")
  print(s <> "!" <> s)"#,
        "Hello Aiv, $5 + $3\nAiv!Aiv\n",
    );
    let d = reject(
        "main!Print =\r\n  s = \"Aiv\"\r\n  print(f\"é $5\" <> s)\r\n",
        PRINT,
        "P004",
    );
    assert_eq!(d["line"], 3, "{d}");
    assert_eq!(d["column"], 13, "{d}");
}

#[test]
fn print_requires_the_same_authority_at_either_end_of_the_row() {
    for src in [
        "main!Print = print(ready)\nready = \"ok\"",
        "main!Print = \"ok\" |> keep print\nkeep s = s",
    ] {
        reject(src, "grants=['Print']", "A002");
        reject(src, "imports=['aiv/console']", "E301");
        let undeclared = src.replace("!Print", "");
        let d = reject(&undeclared, PRINT, "E201");
        assert_eq!(d["column"], undeclared.find("print").unwrap() + 1, "{d}");
    }
}

/// What `build` leaves in the file. The Kit accepts the program, and without Erlang the
/// build stops after the file.
#[track_caller]
fn corrected(source: &str, policy: &str) -> String {
    let dir = project(source, policy);
    let kit = |command: &str| kit(&dir).arg(command).env("PATH", "").output().unwrap();
    let out = kit("check");
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{source} {out:?}"
    );
    kit("build");
    fs::read_to_string(dir.path().join("src/main.aivl")).unwrap()
}

#[test]
fn redundant_forms_of_a_chain_become_the_one_that_says_it() {
    // One stage, a second pipe, a missing space and parentheses, and a call inside another.
    let program = |body: &str| format!("main!Print =\n  s = \"ok\"\n  {body}\nkeep x = x");
    for (body, row) in [
        ("s |> print", "print(s)"),
        ("s |> keep", "keep(s)"),
        ("s |> keep |> print", "s |> keep print"),
        ("print(s) |> keep keep", "s |> print keep keep"),
        ("s |> keep() print", "s |> keep print"),
        ("print f\"$s!\"", "print(f\"$s!\")"),
        ("print print(s)", "s |> print print"),
        ("print(keep(s))", "s |> keep print"),
    ] {
        assert_eq!(corrected(&program(body), PRINT), program(row));
    }
    // Parentheses that would supply inputs twice.
    reject(&program("print s,s"), PRINT, "P007");
    reject(&program("s |> keepprint |> print"), PRINT, "T001");
}

#[test]
fn bind_then_print_returns_the_text_and_evaluates_the_producer_once() {
    let short = "main!Print =\n  s = \"Aiv\" |> print";
    run(short, "Aiv\n");
    run("main!Print =\n  s = \"Aiv\"\n  print(s)", "Aiv\n");
    run(
        r#"main!Print = case announce()
  "Aiv" -> print("done")
  _ -> print("lost")
announce!Print =
  s = "Aiv" |> make print
make value!Print =
  _ = print("producing")
  value"#,
        "producing\nAiv\ndone\n",
    );
}

#[test]
fn the_printed_name_keeps_its_string_in_later_bindings_and_branches() {
    let program = r#"main!Print =
  s = produce() <> "iv" |> print
  board = f"[$s]" |> print
  s == "Aiv" -> print(board <> "!")
  _ -> print("wrong")
produce!Print =
  _ = print("first")
  "A"
s = "shadowed""#;
    run(
        &program.replace('\n', "\r\n"),
        "first\nAiv\n[Aiv]\n[Aiv]!\n",
    );
    run(
        "main!Print =\n  s = \"λ $name |> print\" |> print\n  print(s)",
        "λ $name |> print\nλ $name |> print\n",
    );
    // A chain with a named stage still binds its complete result.
    run(
        r#"main!Print =
  saved = "Aiv" |> greet print
  case saved
    "Aiv!" -> print("normal")
    _ -> print("lost")
greet s = s <> "!""#,
        "Aiv!\nnormal\n",
    );
}

#[test]
fn bind_then_print_checks_each_source_binding_type_and_effect() {
    let source = "main!Print =\n  s = \"λ\" |> print";
    let denied = reject(source, "grants=['Print']", "A002");
    let undeclared = reject(&source.replace("!Print", ""), PRINT, "E201");
    for d in [denied, undeclared] {
        assert_eq!(d["line"], 2, "{d}");
        assert_eq!(d["column"], 14, "{d}");
    }
    reject(source, "imports=['aiv/console']", "E301");
    reject("main!Print =\n  s = True |> print", PRINT, "T001");
    reject(
        "main!Print =\n  s = \"λ\" |> print\n  _ = Ok(1)\n  s",
        PRINT,
        "T004",
    );
    reject("main!Print =\n  s = \"λ\"", PRINT, "P007");
    reject("main!Print =\n  s = \"a\",\"b\" |> print", PRINT, "T001");
    for body in ["_ = \"x\" |> print", "x = |> print"] {
        reject(&format!("main!Print =\n  {body}"), PRINT, "P007");
    }
    let mut many = String::from("main!Print =");
    for i in 0..8 {
        many.push_str(&format!("\n  s{i} = \"{i}\" |> print"));
    }
    run(&many, "0\n1\n2\n3\n4\n5\n6\n7\n");
    // Nothing here needs a limit.
    many.push_str("\n  s8 = \"8\" |> print\n  s8");
    run(&many, "0\n1\n2\n3\n4\n5\n6\n7\n8\n");
}

#[test]
fn linear_calls_are_canonical_only_where_a_pipe_preserves_evaluation() {
    let program = |row: &str| {
        format!(
            "Seat = Held(String)\n{row}\nowner seat = case seat\n  Held(name) -> name\nkeep x = x"
        )
    };
    for row in [
        "main = owner(Held(\"Ada\"))",
        "main =\n  value = owner(Held(\"Ada\"))\n  value",
        "main =\n  1 == 1 -> owner(Held(\"Ada\"))\n  _ -> \"free\"",
        "main = case True\n  True -> owner(Held(\"Ada\"))\n  False -> \"free\"",
    ] {
        let chain = row.replace("owner(Held(\"Ada\"))", "\"Ada\" |> Held owner");
        assert_eq!(corrected(&program(row), ""), program(&chain));
    }
    assert_eq!(
        corrected(&program("main = Held(\"Ada\") |> owner keep"), ""),
        program("main = \"Ada\" |> Held owner keep")
    );
    run(
        r#"main!Print =
  pair = join(mark("A"),mark("B"))
  print(pair <> mark("!"))
mark s!Print =
  _ = print(s)
  s
join a b = a <> b"#,
        "A\nB\n!\nAB!\n",
    );
}

#[test]
fn template_syntax_is_local_and_checked_before_execution() {
    // A template is one stage, and any stage can follow it.
    run("main!Print = \"text\" |> f\"$0\" print", "text\n");
    run("main!Print = 5 |> f\"$0:d\" print print", "5\n5\n");
    run(
        "main!Print =\n  n = 5,6 |> f\"$0:d/$1:d\" print\n  print(n)",
        "5/6\n5/6\n",
    );
    assert_eq!(
        corrected(r#"main!Print = 5 |> f"$0:d" |> print"#, PRINT),
        r#"main!Print = 5 |> f"$0:d" print"#
    );
    for source in [
        r#"main!Print = 5 |> f "$0:d""#,
        r#"main!Print = 5 |> f"$0:d" print <> "!""#,
        r#"main!Print = 5 |> f"$0:d" <> "!""#,
        r#"main!Print = 5 |> keep f"$0:d""#,
        r#"main!Print = 5,6 |> f"$0:d" print"#,
        r#"main!Print = 5, |> f"$0:d" print"#,
    ] {
        reject(source, PRINT, "P007");
    }
    for body in [
        "$0:dmore", "$0.foo", "$0..1", "$0.01", "$0:q", "$0_1", "$0abc", "$-1", "$0.-1",
    ] {
        let d = reject(
            &format!("main!Print = 5 |> f\"é {body}\" print\r\n"),
            PRINT,
            "P004",
        );
        assert_eq!(d["column"], 23, "{d}");
    }
    let d = reject("main!Print = \"text\" |> f\"$0:d\" print", PRINT, "T001");
    assert!(d["message"].as_str().unwrap().contains(":d"), "{d}");
    run("main!Print = 8 |> f\"$0\" print", "8\n");
    reject(r#"main!Print = print(f"$0:d")"#, PRINT, "P004");
    reject(r#"main!Print = print("x" <> True)"#, PRINT, "T001");
}

#[test]
fn typed_templates_work_in_branches_and_infer_direct_inputs() {
    run(
        r#"main!Print =
  shown = 11 % 4 |> f"number $0:d" print
  shown == "number 3" -> 3 + 4 |> f"sum $0:d" print
  _ -> print("bad")"#,
        "number 3\nsum 7\n",
    );
    run(
        r#"main!Print = case compose("value",2 + 3)
  "value:5" -> "é" <> "è" |> f"ok $0." print
  _ -> print("bad")
compose a n = a,n |> f"$0:$1:d""#,
        "ok éè.\n",
    );
    run(
        r#"main!Print =
  aiv_input_0 = "local"
  value = "text", 123456789012345678901234567890 |> f"$aiv_input_0 $1:d $0"
  print(value)"#,
        "local 123456789012345678901234567890 text\n",
    );
    run(
        r#"main!Print =
  shown = #("first", -8) |> f"$0.1:d $0.0" print
  print(shown)"#,
        "-8 first\n-8 first\n",
    );
}
