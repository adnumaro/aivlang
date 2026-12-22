//! Offline row, effect, source-span and token checks for Edition 5 print and pipe.
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::TempDir;

const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";

fn project(source: &str, policy: &str) -> TempDir {
    project_at(5, source, policy)
}

fn project_at(edition: u8, source: &str, policy: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\n{policy}\n"),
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
  let ticket = "Ada" |> Held owner
  let _ = ticket |> decorate print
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
  let _ = print("first")
  "Lima"
right!Print =
  let _ = print("second")
  "B2"
board town gate!Print =
  let _ = print("third")
  town <> " at " <> gate
add s suffix!Print =
  let _ = print("fourth")
  s <> suffix"#,
        "first\nsecond\nthird\nfourth\nLima at B2!\n",
    );
}

#[test]
fn only_a_formatted_literal_interpolates() {
    run(
        r#"main!Print =
  let s = "Aiv"
  let _ = print(f"Hello $s, $$5" <> " + $3")
  print(s <> "!" <> s)"#,
        "Hello Aiv, $5 + $3\nAiv!Aiv\n",
    );
    let d = reject(
        "main!Print =\r\n  let s = \"Aiv\"\r\n  print(f\"é $5\" <> s)\r\n",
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

#[test]
fn reject_ambiguous_or_redundant_forms_with_a_repair() {
    // One stage, a missing space, a second pipe, a missing print value and parentheses
    // that supply inputs twice.
    for body in [
        "s |> print",
        "s |> keep",
        "s |> keepprint |> print",
        "s |> keep |> print",
        "print(s) |> keep keep",
        "s |> keep() print",
        "print s,s",
        "print f\"$s!\"",
        "print print(s)",
        "print(keep(s))",
    ] {
        reject(
            &format!("main!Print =\n  let s = \"ok\"\n  {body}\nkeep x = x"),
            PRINT,
            "P007",
        );
    }
}

#[test]
fn bind_then_print_returns_the_text_and_evaluates_the_producer_once() {
    let short = "main!Print =\n  let s = \"Aiv\" |> print";
    run(short, "Aiv\n");
    run("main!Print =\n  let s = \"Aiv\"\n  print(s)", "Aiv\n");
    let old = project_at(4, short, PRINT);
    let out = kit(&old).args(["check", "--json"]).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "P007"
    );
    run(
        r#"main!Print = case announce()
  "Aiv" -> print("done")
  _ -> print("lost")
announce!Print =
  let s = "Aiv" |> make print
make value!Print =
  let _ = print("producing")
  value"#,
        "producing\nAiv\ndone\n",
    );
}

#[test]
fn the_printed_name_keeps_its_string_in_later_bindings_and_branches() {
    let program = r#"main!Print =
  let s = produce() <> "iv" |> print
  let board = f"[$s]" |> print
  s == "Aiv" -> print(board <> "!")
  _ -> print("wrong")
produce!Print =
  let _ = print("first")
  "A"
s = "shadowed""#;
    run(
        &program.replace('\n', "\r\n"),
        "first\nAiv\n[Aiv]\n[Aiv]!\n",
    );
    run(
        "main!Print =\n  let s = \"λ $name |> print\" |> print\n  print(s)",
        "λ $name |> print\nλ $name |> print\n",
    );
    // A chain with a named stage still binds its complete result.
    run(
        r#"main!Print =
  let saved = "Aiv" |> greet print
  case saved
    "Aiv!" -> print("normal")
    _ -> print("lost")
greet s = s <> "!""#,
        "Aiv!\nnormal\n",
    );
}

#[test]
fn bind_then_print_checks_each_source_binding_type_and_effect() {
    let source = "main!Print =\n  let s = \"λ\" |> print";
    let denied = reject(source, "grants=['Print']", "A002");
    let undeclared = reject(&source.replace("!Print", ""), PRINT, "E201");
    for d in [denied, undeclared] {
        assert_eq!(d["line"], 2, "{d}");
        assert_eq!(d["column"], 18, "{d}");
    }
    reject(source, "imports=['aiv/console']", "E301");
    reject("main!Print =\n  let s = 1 |> print", PRINT, "T001");
    reject(
        "main!Print =\n  let s = \"λ\" |> print\n  let _ = Ok(1)\n  s",
        PRINT,
        "T004",
    );
    reject("main!Print =\n  let s = \"λ\"", PRINT, "P003");
    reject(
        "main!Print =\n  let s = \"a\",\"b\" |> print",
        PRINT,
        "T001",
    );
    for body in ["let _ = \"x\" |> print", "let x = |> print"] {
        reject(&format!("main!Print =\n  {body}"), PRINT, "P007");
    }
    let mut many = String::from("main!Print =");
    for i in 0..8 {
        many.push_str(&format!("\n  let s{i} = \"{i}\" |> print"));
    }
    run(&many, "0\n1\n2\n3\n4\n5\n6\n7\n");
    // Edition 4 stops at eight. Nothing here needs a limit.
    many.push_str("\n  let s8 = \"8\" |> print\n  s8");
    run(&many, "0\n1\n2\n3\n4\n5\n6\n7\n8\n");
}

#[test]
fn linear_calls_are_canonical_only_where_a_pipe_preserves_evaluation() {
    for row in [
        "main = owner(Held(\"Ada\"))",
        "main =\n  let value = owner(Held(\"Ada\"))\n  value",
        "main =\n  1 == 1 -> owner(Held(\"Ada\"))\n  _ -> \"free\"",
        "main = case True\n  True -> owner(Held(\"Ada\"))\n  False -> \"free\"",
        "main = Held(\"Ada\") |> owner keep",
    ] {
        reject(
            &format!(
                "Seat = Held(String)\n{row}\nowner seat = case seat\n  Held(name) -> name\nkeep x = x"
            ),
            "",
            "P007",
        );
    }
    run(
        r#"main!Print =
  let pair = join(mark("A"),mark("B"))
  print(pair <> mark("!"))
mark s!Print =
  let _ = print(s)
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
        "main!Print =\n  let n = 5,6 |> f\"$0:d/$1:d\" print\n  print(n)",
        "5/6\n5/6\n",
    );
    for source in [
        r#"main!Print = 5 |> f"$0:d" |> print"#,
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
    for body in ["8 |> f\"$0\" print", "\"text\" |> f\"$0:d\" print"] {
        let d = reject(&format!("main!Print = {body}"), PRINT, "T001");
        assert!(d["message"].as_str().unwrap().contains(":d"), "{d}");
    }
    reject(r#"main!Print = print(f"$0:d")"#, PRINT, "P004");
    reject(r#"main!Print = print("x" <> 8)"#, PRINT, "T001");
}

#[test]
fn typed_templates_work_in_branches_and_infer_direct_inputs() {
    run(
        r#"main!Print =
  let shown = 11 % 4 |> f"number $0:d" print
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
  let aiv_input_0 = "local"
  let value = "text", 123456789012345678901234567890 |> f"$aiv_input_0 $1:d $0"
  print(value)"#,
        "local 123456789012345678901234567890 text\n",
    );
    run(
        r#"main!Print =
  let shown = #("first", -8) |> f"$0.1:d $0.0" print
  print(shown)"#,
        "-8 first\n-8 first\n",
    );
}
