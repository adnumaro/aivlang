//! Decisions are checked expressions and preserve first-match evaluation on BEAM.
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
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition=3\nentry='main'\n[modules.main]\n{policy}\n"),
    )
    .unwrap();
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
        r#"main!Print = console.println(
  band("a",1,-1) <> band("b",4,3) <> band("c",4,4) <> band("d",0,2)
)
band prefix used limit =
  used < 0 || limit < 0 -> "invalid"
  used > limit -> prefix <> ":over"
  used == limit -> prefix <> ":full"
  _ -> prefix <> ":open""#,
        "invalidb:overc:fulld:open\n",
    );
}

#[test]
fn later_guards_and_nonmatching_results_never_run() {
    run(
        r#"main!Print = pick(7)
pick n!Print = probe("first", n > 10) -> console.println("miss")
  probe("second", n >= 5) -> console.println("hit")
  probe("third", n > 4) -> console.println("late")
  _ -> console.println("default")
probe text result!Print = { console.println(text) result }"#,
        "first\nsecond\nhit\n",
    );
}

#[test]
fn bindings_evaluate_once_and_scope_over_guards_results_and_fallback() {
    run(
        r#"main!Print = console.println(cost(3) <> cost(-2))
amount req!Print = { console.println("once") req }
cost req!Print =
  let n = amount(req)
  let label = case n { 3 -> "three" _ -> "other" }
  n < 0 -> name("invalid")
  n > 3 -> name(label)
  _ -> name(label)
name text = let prefix = { let p = ":" p }
  (prefix <> text)"#,
        "once\nonce\n:three:invalid\n",
    );
}

#[test]
fn bindings_require_simple_single_line_values_and_one_tail() {
    for body in [
        "let = 1\n  2",
        "let _ = 1\n  2",
        "let n:Int = 1\n  n",
        "let n =\n  2\n  n",
        "let n = 1 n",
        "let n = 1 2\n  n",
        "let n = 1",
        "let n = 1\n  let m = n",
        "let n = (1\n  + 1)\n  n",
        "let n = 1 -> 2\n  _ -> 3",
        "let n = 1\n  n n",
        "let n = 1\n  n\n  2",
        "let n = 1\n  n > 0 -> 1\n  let m = n\n  _ -> m",
        "let n = 1\n  n > 0 -> 1\n  _ -> 2\n  let m = n",
        "let n = 1 } fn other() { 2\n  n",
        "let n = 1\n  n } import extra fn other() { 2",
    ] {
        reject(&format!("main =\n  {body}"), "P003");
    }
    let body = |count| {
        let names = (0..count)
            .map(|i| format!("  let n{} = n{i} + 1\n", i + 1))
            .collect::<String>();
        format!("main = plus(0)\nplus n0 =\n{names}  n{count}")
    };
    let out = cli(&project(&body(8), "exports=['main']"), &["check"], "");
    assert!(out.status.success(), "{out:?}");
    let d = reject(&body(9), "P003");
    assert_eq!(d["line"], 11);
}

#[test]
fn binding_errors_preserve_scope_effects_and_original_positions() {
    let d = reject("main =\r\n  let n = console.println(\"λ\")\r\n  n", "E201");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 11);
    let d = reject(
        "main =\n  let n = 1\n  n < 0 -> 0\n  _ -> \"wrong\"",
        "T001",
    );
    assert_eq!(d["line"], 4);
    let d = reject("main =\n  let n = 1\n  n\nother = n", "T001");
    assert_eq!(d["line"], 4);
    let d = reject("main =\n  let n = later\n  let later = 1\n  n", "T001");
    assert_eq!(d["line"], 2);
}

#[test]
fn nested_arrows_belong_to_their_own_expressions() {
    run(
        r#"main!Print = console.println(label(0))
label n =
  case n { 0 -> True _ -> False } -> case n { 0 -> "->" _ -> "bad" }
  _ -> other(n)
other n = case n {
  1 -> "one"
  _ -> "other"
}"#,
        "->\n",
    );
    reject("main = fn(x:Int) -> Int { x }", "E203");
    reject("main = 1\nother f:fn(Int) -> Int = f(1)", "E203");
}

#[test]
fn invalid_rows_cannot_escape_or_introduce_declarations() {
    for rows in [
        "_ -> 0",
        "x > 0 -> 1",
        "_ -> 0\n  x > 0 -> 1",
        "x > 0 -> 1\n  _ -> 2\n  _ -> 0",
        "x > 0 -> 1\n  x>0 -> 2\n  _ -> 0",
        "x > 0 -> 1\n  True -> 2\n  _ -> 0",
        "((False)) -> 1\n  _ -> 0",
        "-> 1\n  _ -> 0",
        "x > 0 ->\n  _ -> 0",
        "x > 0 -> 2\n  _ ->",
        "x > 0 -> 1 -> 2\n  _ -> 0",
        "x > 0 -> 1 2\n  _ -> 0",
        "x > 0 -> 1\n  hidden = 2\n  _ -> 0",
        "x > 0 -> 1 } fn injected() { 2\n  _ -> 0",
        "x > 0 -> 1\n  _ -> 0 } import extra fn injected() { 2",
        "x > 0 -> 1\n  _ -> 0 } @external(erlang, \"erlang\", \"abs\") fn injected() { 2",
        "x > 0 -> (1\n  _ -> 0)",
        "x > 0 -> 1\n  _ -> 0 // hidden",
    ] {
        reject(&format!("main = choose(0)\nchoose x =\n  {rows}"), "P003");
    }
    let body = |count| {
        format!(
            "main = value(7)\nvalue x =\n{}  _ -> 0",
            (0..count)
                .map(|i| format!("  x == {i} -> {i}\n"))
                .collect::<String>()
        )
    };
    let out = cli(&project(&body(16), "exports=['main']"), &["check"], "");
    assert!(out.status.success(), "{out:?}");
    let d = reject(&body(17), "P003");
    assert_eq!(d["line"], 19);
}

#[test]
fn conditions_results_and_effects_are_checked_in_original_coordinates() {
    let d = reject("main =\n  42 -> 1\n  _ -> 2", "T001");
    assert_eq!(d["line"], 2);
    let d = reject("main =\n  1 < 2 -> \"yes\"\n  _ -> 0", "T001");
    assert_eq!(d["line"], 3);
    let d = reject(
        "main = 1 < 2 -> Nil\r\n  _ -> console.println(\"no\")",
        "E201",
    );
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 8);
    let d = reject(
        "main =\n  console.println(\"no\") == Nil -> 1\n  _ -> 0",
        "E201",
    );
    assert_eq!(d["column"], 3);
    let dir = project(
        "main!Print = 1 < 2 -> console.println(\"x\")\n  _ -> Nil",
        "exports=['main']\nimports=['aiv/console']",
    );
    let out = cli(&dir, &["check", "--json"], "");
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["code"], "E301");
}

#[test]
fn scoped_edits_keep_the_whole_expression_and_the_original_neighbors() {
    let rows = "n < 0 -> 1\r\n  _ -> 0";
    let header = "main = level(1)\r\nlevel n:Int = ";
    for (before, after) in [("n", rows), (rows, "n")] {
        let source = format!("{header}{before}   \r\nsecret = 42\r\n");
        let dir = project(&source, "exports=['main','level']");
        let out = cli(&dir, &["focus", "main.level"], "");
        let info: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(info["source"], format!("level n:Int = {before}"));
        let out = cli(&dir, &["fill", "main.level", "--emit"], after);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            out.stdout,
            format!("{header}{after}   \r\nsecret = 42\r\n").as_bytes()
        );
        for body in [
            "n > 0 -> 1\n  _ -> 0\nrogue = 2",
            "n > 0 -> 1\n  _ -> 0 } fn injected() { 1",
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
  | File(String, Int)
  | Index
main!Print = console.println(label(resource(1)))
resource n =
  n == 0 -> Missing
  n == 1 -> File("note", 9)
  _ -> Index
label r:Resource = case r { Missing -> "none" File(name, _) -> name Index -> "list" }"#,
        "note\n",
    );
    reject(
        "Replacement = True | False\nmain = 1 < 2 -> 0\n  _ -> 1",
        "P003",
    );
}

#[test]
fn scoped_layout_matches_fit_the_original_body_and_guard_the_signature() {
    let source = "main = level(1)\nlevel n:Int =\n  case n\n    0 -> 9\n    _ -> n\nother = 7\n";
    let dir = project(source, "exports=['main','level']");
    let out = cli(&dir, &["focus", "main.level"], "");
    let info: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        info["source"],
        "level n:Int =\n  case n\n    0 -> 9\n    _ -> n"
    );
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
