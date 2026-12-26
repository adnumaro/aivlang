//! Decisions are checked expressions and preserve first-match evaluation on BEAM.
mod projects;
use serde_json::Value;
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";

fn project(source: &str, policy: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    projects::modules(&dir.path(), &format!("entry='main'\n[modules.main]\n{policy}\n"));
    dir
}

fn cli(dir: &TempDir, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(KIT)
        .current_dir(dir.path())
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

fn run(source: &str, expected: &str) {
    let out = cli(
        &project(source, &format!("exports=['main']\n{PRINT}")),
        &["run"],
        "",
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
}

fn reject(source: &str, code: &str) -> Value {
    let out = cli(
        &project(source, &format!("exports=['main']\n{PRINT}")),
        &["check", "--json"],
        "",
    );
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{source:?}: {out:?}"
    );
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{source:?}: {d}");
    d
}

#[test]
fn first_match_handles_overlaps_boundaries_and_fallback() {
    run(
        r#"main!Print = print(band("a",1,-1) <> band("b",4,3) <> band("c",4,4) <> band("d",0,2))
band prefix used limit =
  used < 0 || limit < 0 -> "invalid"
  used > limit -> prefix <> ":over"
  used == limit -> prefix <> ":full"
  _ -> prefix <> ":open""#,
        "invalidb:overc:fulld:open\n",
    );
}

/// The Kit builds rows that compare one value with numbers or texts as one table, and a row
/// with another condition stays between two tables. The answers are those of the rows read
/// from the top.
#[test]
fn rows_that_compare_one_value_answer_like_rows_read_from_the_top() {
    run(
        r#"main!Print = print(name("b", 9) <> name("x", 9) <> name("x", 2) <> name("d", 0) <> name("a", 0) <> name("x", 0) <> digit(0) <> digit(2) <> digit(7))
name code String, n Int =
  code == "a" -> "A"
  code == "b" -> "B"
  n > 3 -> "big"
  n > 1 -> "mid"
  code == "c" -> "C"
  code == "d" -> "D"
  _ -> "?"
digit n Int =
  n == 0 -> "zero"
  n == 1 -> "one"
  n == 2 -> "two"
  _ -> "many""#,
        "BbigmidDA?zerotwomany\n",
    );
}

/// 2,000 rows are 2,000 cases inside each other for the type checker, and one table for the
/// Erlang compiler.
#[test]
fn a_decision_with_2000_rows_runs() {
    let rows: String = (0..2000).map(|n| format!("  n == {n} -> \"{n}\"\n")).collect();
    run(
        &format!("main!Print = print(digits(0) <> digits(1999) <> digits(2000))\ndigits n Int =\n{rows}  _ -> \"none\""),
        "01999none\n",
    );
}

#[test]
fn later_guards_and_nonmatching_results_never_run() {
    run(
        r#"main!Print = pick(7)
pick n!Print =
  probe("first", n > 10) -> print("miss")
  probe("second", n >= 5) -> print("hit")
  probe("third", n > 4) -> print("late")
  _ -> print("default")
probe text result!Print =
  _ = print(text)
  result"#,
        "first\nsecond\nhit\n",
    );
}

#[test]
fn bindings_evaluate_once_and_scope_over_guards_results_and_fallback() {
    run(
        r#"main!Print = print(cost(3) <> cost(-2))
amount req!Print =
  _ = print("once")
  req
cost req!Print =
  n = amount(req)
  label = case n
    3 -> "three"
    _ -> "other"
  n < 0 -> name("invalid")
  n > 3 -> name(label)
  _ -> name(label)
name text =
  prefix = ":"
  (prefix <> text)"#,
        "once\nonce\n:three:invalid\n",
    );
}

#[test]
fn bindings_require_simple_single_line_values_and_one_tail() {
    for (body, code) in [
        ("let = 1\n  2", "P003"),
        ("n:Int = 1\n  n", "P003"),
        ("n = 1 n", "P007"),
        ("n = 1 2\n  n", "P003"),
        ("n = 1", "P007"),
        ("n = 1\n  m = n", "P007"),
        ("n = 1 -> 2\n  _ -> 3", "T001"),
        ("n = 1\n  n n", "P003"),
        ("n = 1\n  n\n  2", "P007"),
        ("n = 1\n  n > 0 -> 1\n  m = n\n  _ -> m", "P003"),
        ("n = 1\n  n > 0 -> 1\n  _ -> 2\n  m = n", "P003"),
        ("n = 1 } fn other() { 2\n  n", "P007"),
        ("n = 1\n  n } import extra fn other() { 2", "P007"),
    ] {
        reject(&format!("main =\n  {body}"), code);
    }
    let out = cli(&project(&bound(8), "exports=['main']"), &["check"], "");
    assert!(out.status.success(), "{out:?}");
}

fn bound(count: usize) -> String {
    let names = (0..count)
        .map(|i| format!("  n{} = n{i} + 1\n", i + 1))
        .collect::<String>();
    format!("main = plus(0)\nplus n0 =\n{names}  n{count}")
}

fn decided(count: usize) -> String {
    let rows = (0..count)
        .map(|i| format!("  x == {i} -> {i}\n"))
        .collect::<String>();
    format!("main = value(7)\nvalue x =\n{rows}  _ -> 0")
}

#[test]
fn binding_errors_preserve_scope_effects_and_original_positions() {
    let d = reject("main =\r\n  n = print(\"λ\")\r\n  n", "E201");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 7);
    let d = reject("main =\n  n = 1\n  n < 0 -> 0\n  _ -> \"wrong\"", "T001");
    assert_eq!(d["line"], 4);
    let d = reject("main =\n  n = 1\n  n\nother = n", "T001");
    assert_eq!(d["line"], 4);
    let d = reject("main =\n  n = later\n  later = 1\n  n", "T001");
    assert_eq!(d["line"], 2);
}

#[test]
fn nested_arrows_belong_to_their_own_expressions() {
    run(
        r#"main!Print = 0 |> label print
label n =
  zero(n) -> case n
    0 -> "->"
    _ -> "bad"
  _ -> other(n)
zero n = case n
  0 -> True
  _ -> False
other n = case n
  1 -> "one"
  _ -> "other""#,
        "->\n",
    );
    reject("main = 1\nother f fn(Int) -> Int = f(1)", "E203");
}

#[test]
fn invalid_rows_cannot_escape_or_introduce_declarations() {
    for (rows, code) in [
        ("_ -> 0", "P003"),
        ("x > 0 -> 1", "P003"),
        ("_ -> 0\n  x > 0 -> 1", "P003"),
        ("x > 0 -> 1\n  _ -> 2\n  _ -> 0", "P003"),
        ("x > 0 -> 1\n  x>0 -> 2\n  _ -> 0", "P003"),
        ("x > 0 -> 1\n  True -> 2\n  _ -> 0", "P003"),
        ("((False)) -> 1\n  _ -> 0", "P003"),
        ("-> 1\n  _ -> 0", "P003"),
        ("x > 0 ->\n  _ -> 0", "P007"),
        ("x > 0 -> 2\n  _ ->", "P007"),
        ("x > 0 -> 1 -> 2\n  _ -> 0", "P003"),
        ("x > 0 -> 1 2\n  _ -> 0", "P003"),
        ("x > 0 -> 1\n  hidden = 2\n  _ -> 0", "P003"),
        ("x > 0 -> 1 } fn injected() { 2\n  _ -> 0", "P007"),
        (
            "x > 0 -> 1\n  _ -> 0 } import extra fn injected() { 2",
            "P007",
        ),
        (
            "x > 0 -> 1\n  _ -> 0 } @external(erlang, \"erlang\", \"abs\") fn injected() { 2",
            "P007",
        ),
        ("x > 0 -> (1\n  _ -> 0)", "P003"),
        ("x > 0 -> 1\n  _ -> 0 /* hidden */", "P003"),
    ] {
        reject(&format!("main = choose(0)\nchoose x =\n  {rows}"), code);
    }
    let out = cli(&project(&decided(16), "exports=['main']"), &["check"], "");
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn conditions_results_and_effects_are_checked_in_original_coordinates() {
    let d = reject("main =\n  42 -> 1\n  _ -> 2", "T001");
    assert_eq!(d["line"], 2);
    let d = reject("main =\n  1 < 2 -> \"yes\"\n  _ -> True", "T001");
    assert_eq!(d["line"], 3);
    let d = reject("main =\r\n  1 < 2 -> \"\"\r\n  _ -> print(\"no\")", "E201");
    assert_eq!(d["line"], 3);
    assert_eq!(d["column"], 8);
    let d = reject("main =\n  print(\"no\") == \"\" -> 1\n  _ -> 0", "E201");
    assert_eq!(d["column"], 3);
    let dir = project(
        "main!Print =\n  1 < 2 -> print(\"x\")\n  _ -> \"\"",
        "exports=['main']\nimports=['aiv/console']",
    );
    let out = cli(&dir, &["check", "--json"], "");
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["code"], "E301");
}

#[test]
fn scoped_edits_keep_the_whole_expression_and_the_original_neighbors() {
    // The header follows its body, and every byte around both stays.
    let around = |level: &str| format!("main = level(1)\r\n{level}   \r\nsecret = 42\r\n");
    let (short, rows) = ("level n Int = n", "level n =\n  n < 0 -> 1\r\n  _ -> 0");
    for (before, body, after) in [(short, "n < 0 -> 1\r\n_ -> 0", rows), (rows, "n", short)] {
        let source = around(before);
        let dir = project(&source, "exports=['main','level']");
        let out = cli(&dir, &["focus", "main.level"], "");
        let info: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(info["source"], before);
        let out = cli(&dir, &["fill", "main.level", "--emit"], body);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap(), around(after));
        for body in [
            "n > 0 -> 1\n_ -> 0\nrogue = 2",
            "n > 0 -> 1\n_ -> 0 } fn injected() { 1",
        ] {
            let out = cli(&dir, &["fill", "main.level", "--emit"], body);
            assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        }
        assert_eq!(
            fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
            source
        );
    }
}

#[test]
fn decisions_can_return_private_variants_without_shadowing_boolean_patterns() {
    run(
        r#"Resource =
  Missing
  | File(name String, size Int)
  | Index
main!Print = 1 |> resource label print
resource n =
  n == 0 -> Missing
  n == 1 -> File(name: "note", size: 9)
  _ -> Index
label r = case r
  Missing -> "none"
  File(name, ..) -> name
  Index -> "list""#,
        "note\n",
    );
    reject(
        "Replacement = True | False\nmain =\n  1 < 2 -> 0\n  _ -> 1",
        "P003",
    );
}

#[test]
fn scoped_layout_matches_fit_the_original_body_and_guard_the_signature() {
    let source = "main = level(1)\nlevel n = case n\n  0 -> 9\n  _ -> n\nother = 7\n";
    let dir = project(source, "exports=['main','level']");
    let out = cli(&dir, &["focus", "main.level"], "");
    let info: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(info["source"], "level n = case n\n  0 -> 9\n  _ -> n");
    let out = cli(
        &dir,
        &["fill", "main.level", "--emit"],
        "case n\n  0 -> 4\n  _ -> n",
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, source.replace("9", "4").as_bytes());
    for body in [
        "case n\n  _ -> true",
        "case n\n  _ -> 1\nrogue = 2",
        "case n\n  _ -> 1 } fn injected() { 1",
    ] {
        let out = cli(&dir, &["fill", "main.level", "--emit"], body);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
}
