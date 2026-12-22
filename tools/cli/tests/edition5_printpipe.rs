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
  let _ = ticket |> decorate ~p
  ticket == "Ada" -> ticket |> Held display
  _ -> ~p"wrong"
decorate s = "[" <> s <> "]"
display seat!Print = case seat
  Free -> ~p"free"
  Held(name) -> case name
    "Ada" -> name |> decorate ~p
    _ -> ~p name <> "!"
owner seat = case seat
  Free -> "free"
  Held(name) -> name"#,
        "[Ada]\n[Ada]\n",
    );
}

#[test]
fn an_imported_constructor_is_a_stage_without_its_module() {
    let dir = project(
        r#"main!Print = "Ada" |> Held owner ~p
owner seat = case seat
  Free -> "available"
  Held(name) -> name"#,
        "imports=['domain','aiv/console']\ngrants=['Print']\n[modules.domain]\nexports=[]",
    );
    fs::write(
        dir.path().join("src/domain.aivl"),
        "pub type Seat { Free Held(String) }\n",
    )
    .unwrap();
    let out = kit(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"Ada\n");
}

#[test]
fn each_input_and_stage_runs_once_from_left_to_right() {
    run(
        r#"main!Print = left(),right() |> board add("!") ~p
left!Print =
  let _ = ~p"first"
  "Lima"
right!Print =
  let _ = ~p"second"
  "B2"
board town gate!Print =
  let _ = ~p"third"
  town <> " at " <> gate
add s suffix!Print =
  let _ = ~p"fourth"
  s <> suffix"#,
        "first\nsecond\nthird\nfourth\nLima at B2!\n",
    );
}

#[test]
fn the_sigil_interpolates_only_the_attached_literal() {
    run(
        r#"main!Print =
  let s = "Aiv"
  let _ = ~p"Hello $s, $$5" <> " + $3"
  ~p s <> "!" <> s"#,
        "Hello Aiv, $5 + $3\nAiv!Aiv\n",
    );
    let d = reject(
        "main!Print =\r\n  let s = \"Aiv\"\r\n  ~p\"é $5\" <> s\r\n",
        PRINT,
        "P004",
    );
    assert_eq!(d["line"], 3, "{d}");
    assert_eq!(d["column"], 8, "{d}");
}

#[test]
fn a_single_string_interpolation_has_a_direct_print_spelling() {
    let before = "main!Print =\n  let s = \"Aiv\"\n  ~p\"$s\"";
    let old = project_at(4, before, PRINT);
    let out = kit(&old).arg("run").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"Aiv\n");
    run(&before.replace("~p\"$s\"", "~p s"), "Aiv\n");
    let d = reject(before, PRINT, "P007");
    assert_eq!(d["line"], 3, "{d}");
    assert_eq!(d["column"], 3, "{d}");
    assert!(d["message"].as_str().unwrap().contains("~p s"), "{d}");
    reject("main!Print = ~p\"$missing\"", PRINT, "T001");
    reject(&before.replace("\"Aiv\"", "1"), PRINT, "T001");
    run(
        r#"main!Print =
  let s = "Aiv"
  let _ = ~p"Hello $s"
  let _ = ~p"$$s"
  let _ = ~p"\u{24}s"
  ~p"$s" <> "!""#,
        "Hello Aiv\n$s\n$s\nAiv!\n",
    );
}

#[test]
fn print_requires_the_same_authority_at_either_end_of_the_row() {
    for src in [
        "main!Print = ~p ready\nready = \"ok\"",
        "main!Print = \"ok\" |> keep ~p\nkeep s = s",
    ] {
        reject(src, "grants=['Print']", "A002");
        reject(src, "imports=['aiv/console']", "E301");
        let undeclared = src.replace("!Print", "");
        let d = reject(&undeclared, PRINT, "E201");
        assert_eq!(d["column"], undeclared.find("~p").unwrap() + 1, "{d}");
    }
}

#[test]
fn reject_ambiguous_or_redundant_forms_with_a_repair() {
    for body in [
        "~p",
        "~p \"ok\"",
        "~p f\"$s!\"",
        "~p(s)",
        "~p s,s",
        "~p ~p s",
        "s |> ~p",
        "~p s |> keep keep",
        "s |> keep ~p keep",
        "s |> keep~p",
        "s |> keep |> ~p",
        "s |> keep",
        "s |> keep() ~p",
        "~p keep(s)",
    ] {
        reject(
            &format!("main!Print =\n  let s = \"ok\"\n  {body}\nkeep x = x"),
            PRINT,
            "P007",
        );
    }
}

#[test]
fn bind_then_print_returns_nil_and_evaluates_the_producer_once() {
    let short = "main!Print =\n  let s = \"Aiv\" |> ~p";
    run(short, "Aiv\n");
    run("main!Print =\n  let s = \"Aiv\"\n  ~p s", "Aiv\n");
    let old = project_at(4, short, PRINT);
    let out = kit(&old).args(["check", "--json"]).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "P007"
    );
    run(
        r#"main!Print = case announce()
  Nil -> ~p"done"
announce!Print =
  let s = make("Aiv") |> ~p
make value!Print =
  let _ = ~p"producing"
  value"#,
        "producing\nAiv\ndone\n",
    );
}

#[test]
fn the_printed_name_keeps_its_string_in_later_bindings_and_branches() {
    let program = r#"main!Print =
  let s = produce() <> "iv" |> ~p
  let board = f"[$s]" |> ~p
  s == "Aiv" -> ~p board <> "!"
  _ -> ~p"wrong"
produce!Print =
  let _ = ~p"first"
  "A"
s = "shadowed""#;
    run(
        &program.replace('\n', "\r\n"),
        "first\nAiv\n[Aiv]\n[Aiv]!\n",
    );
    run(
        "main!Print =\n  let s = \"λ $name |> ~p\" |> ~p\n  ~p s",
        "λ $name |> ~p\nλ $name |> ~p\n",
    );
    // A chain with a named stage still binds its complete result.
    run(
        r#"main!Print =
  let saved = "Aiv" |> greet ~p
  case saved
    Nil -> ~p"normal"
greet s = s <> "!""#,
        "Aiv!\nnormal\n",
    );
}

#[test]
fn bind_then_print_checks_each_source_binding_type_and_effect() {
    let source = "main!Print =\n  let s = \"λ\" |> ~p";
    let denied = reject(source, "grants=['Print']", "A002");
    let undeclared = reject(&source.replace("!Print", ""), PRINT, "E201");
    for d in [denied, undeclared] {
        assert_eq!(d["line"], 2, "{d}");
        assert_eq!(d["column"], 18, "{d}");
    }
    reject(source, "imports=['aiv/console']", "E301");
    reject("main!Print =\n  let s = 1 |> ~p", PRINT, "T001");
    reject(
        "main!Print =\n  let s = \"λ\" |> ~p\n  let _ = Ok(1)\n  s",
        PRINT,
        "T004",
    );
    reject("main!Print =\n  let s = \"λ\"", PRINT, "P003");
    for body in [
        "let _ = \"x\" |> ~p",
        "let x = |> ~p",
        "let x = \"a\",\"b\" |> ~p",
        "let x = \"a\" |> ~ p",
    ] {
        reject(&format!("main!Print =\n  {body}"), PRINT, "P007");
    }
    let mut many = String::from("main!Print =");
    for i in 0..8 {
        many.push_str(&format!("\n  let s{i} = \"{i}\" |> ~p"));
    }
    run(&many, "0\n1\n2\n3\n4\n5\n6\n7\n");
    many.push_str("\n  let s8 = \"8\" |> ~p");
    reject(&many, PRINT, "P003");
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
  ~p pair <> mark("!")
mark s!Print =
  let _ = ~p s
  s
join a b = a <> b"#,
        "A\nB\n!\nAB!\n",
    );
}

#[test]
fn count_full_sources_with_a_final_lf() {
    let enc = tiktoken_rs::o200k_base_singleton();
    let count = |src: &str, expected| {
        let n = enc.encode_ordinary(src).len();
        println!("{n} {src:?}");
        assert_eq!(n, expected, "{src}");
    };
    for (body, n) in [
        ("~p(ready())\n\nready = \"All aboard\"", 15),
        ("~p ready\n\nready = \"All aboard\"", 14),
        ("~p(\"Hello, \" <> \"Aiv!\")", 15),
        ("~p\"Hello, \" <> \"Aiv!\"", 15),
        ("~p\"Aiv\"", 9),
        ("\"Aiv\" |> ~p", 12),
    ] {
        count(&format!("main!Print = {body}\n"), n);
    }
    for (tail, n) in [
        ("\n  ~p(s)", 17),
        ("\n  ~p\"$s\"", 18),
        ("\n  ~p s", 17),
        (" |> ~p", 16),
    ] {
        count(&format!("main!Print =\n  let s = \"Aiv\"{tail}\n"), n);
    }
    for (body, n) in [
        ("~p(board(\"Lima\",\"B2\"))", 26),
        ("\"Lima\",\"B2\" |> board ~p", 28),
    ] {
        count(
            &format!("main!Print = {body}\n\nboard town gate = town <> \" at \" <> gate\n"),
            n,
        );
    }
    for body in ["~p(owner(Held(\"Ada\")))", "\"Ada\" |> Held owner ~p"] {
        count(
            &format!(
                "Seat = Free | Held(String)\n\nmain!Print = {body}\n\nowner seat = case seat\n  Free -> \"available\"\n  Held(name) -> name\n"
            ),
            39,
        );
    }
}

#[test]
fn template_syntax_is_local_and_checked_before_execution() {
    for source in [
        r#"main!Print = "text" |> ~p"$0""#,
        r#"main!Print =
  let text = "text" |> ~p"$0""#,
        r#"main!Print = 5 |> f"$0:d" ~p"#,
        r#"main!Print = 5 |> f"$0:d" |> ~p"#,
        r#"main!Print = 5 |> ~p "$0:d""#,
        r#"main!Print = 5 |> ~p"$0:d" <> "!""#,
        r#"main!Print = 5 |> ~p"$0:d" ~p"#,
        r#"main!Print = 5,6 |> ~p"$0:d""#,
        r#"main!Print = 5, |> ~p"$0:d""#,
        r#"main!Print =
  let n = 5,6 |> ~p"$0:d/$1:d""#,
    ] {
        reject(source, PRINT, "P007");
    }
    for body in [
        "$0:dmore", "$0.foo", "$0..1", "$0.01", "$0:q", "$0_1", "$0abc", "$-1", "$0.-1",
    ] {
        let d = reject(
            &format!("main!Print = 5 |> ~p\"é {body}\"\r\n"),
            PRINT,
            "P004",
        );
        assert_eq!(d["column"], 24, "{d}");
    }
    for body in ["8 |> ~p\"$0\"", "\"text\" |> ~p\"$0:d\""] {
        let d = reject(&format!("main!Print = {body}"), PRINT, "T001");
        assert!(d["message"].as_str().unwrap().contains(":d"), "{d}");
    }
    reject(r#"main!Print = ~p"$0:d""#, PRINT, "P004");
    reject(r#"main!Print = ~p"x" <> 8"#, PRINT, "T001");
}

#[test]
fn typed_templates_work_in_branches_and_infer_direct_inputs() {
    run(
        r#"main!Print =
  let n = 11 % 4 |> ~p"number $0:d"
  n == 3 -> n + 4 |> ~p"sum $0:d"
  _ -> ~p"bad""#,
        "number 3\nsum 7\n",
    );
    run(
        r#"main!Print = case compose("value",2 + 3)
  "value:5" -> "é" <> "è" |> ~p"ok $0."
  _ -> ~p"bad"
compose a n = a,n |> f"$0:$1:d""#,
        "ok éè.\n",
    );
    run(
        r#"main!Print =
  let aiv_input_0 = "local"
  let value = "text", 123456789012345678901234567890 |> f"$aiv_input_0 $1:d $0"
  ~p value"#,
        "local 123456789012345678901234567890 text\n",
    );
    run(
        r#"main!Print =
  let tuple = #("first", -8) |> ~p"$0.1:d"
  ~p tuple.0"#,
        "-8\nfirst\n",
    );
}

#[test]
fn template_tokens_with_final_lf() {
    let enc = tiktoken_rs::o200k_base_singleton();
    let mut measurements = Vec::new();
    let mut measure = |source: String| {
        let count = enc.encode_ordinary(&source).len();
        println!("{count} {source:?}");
        measurements.push(count);
    };
    for suffix in [
        r#" |> ~p(other <> " forma de " <> %)"#,
        "\n  ~p\"$other forma de $expresion\"",
        r#" |> ~p"$other forma de $0""#,
    ] {
        measure(format!(
            "main!Print =\n  let other = \"otra\"\n  let expresion = \"expresión\"{suffix}\n"
        ));
    }
    for suffix in [
        r#"~p("Reordenando posiciones:  posición 1 dentro de la tupla " <> %2..1 <> "  | variable 3: " <> %3 <> " | variable 1: " <> %)"#,
        r#"~p"Reordenando posiciones:  posición 1 dentro de la tupla $1.1:d  | variable 3: $2:d | variable 1: $0""#,
        r#"~p"Reordenando posiciones:  posición 1 dentro de la tupla $1.1  | variable 3: $2 | variable 1: $0""#,
        r#"f"Reordenando posiciones:  posición 1 dentro de la tupla $1.1:d  | variable 3: $2:d | variable 1: $0" ~p"#,
    ] {
        measure(format!(
            "main!Print = \"text\", #(\"tupla\", 8), 3 |> {suffix}\n"
        ));
    }
    assert_eq!(measurements, [32, 32, 30, 64, 57, 55, 59]);
}
