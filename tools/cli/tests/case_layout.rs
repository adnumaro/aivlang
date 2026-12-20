//! Layout must preserve ordinary case semantics, including nested branch ownership.
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

fn project(edition: u8, source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!(
            "edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n"
        ),
    )
    .unwrap();
    dir
}

#[track_caller]
fn check(edition: u8, source: &str, ok: bool) -> Value {
    let dir = project(edition, source);
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{source:?} {out:?}");
    let report: Value = serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap();
    assert_eq!(report["ok"], ok, "{source:?} {report}");
    report
}

#[test]
fn nested_patterns_choose_the_same_arms_on_beam() {
    let braced = r#"classify xs n =
  case xs, n {
    [], _ | _, 0 -> "skip"
    [x, ..rest], _ if x > 0 -> case x == n {
      true -> "hit"
      false -> "." <> classify(rest, n)
    }
    _, _ -> fallback()
  }"#;
    let layout = r#"classify xs n =
  case xs, n
    [], _ | _, 0 -> "skip"

    [x, ..rest], _ if x > 0 -> case x == n
      true -> "hit"
      false ->
        "." <> classify(rest, n)
    _, _ -> fallback()"#;
    for body in [braced, layout] {
        let source = format!(
            r#"main!Print = console.println(
  classify([], 2) <> classify([1], 0) <> classify([3, 5], 5)
    <> classify([3, 5], 7) <> classify([-2], 7)
)
{body}
fallback = "miss""#
        );
        let dir = project(3, &source);
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .current_dir(dir.path())
            .env("ERL_FLAGS", "+S 1")
            .arg("run")
            .output()
            .unwrap();
        assert!(out.status.success(), "{source} {out:?}");
        assert_eq!(out.stdout, b"skipskip.hit..skipmiss\n");
    }
}

#[test]
fn layout_can_end_at_an_explicit_block_or_the_end_of_input() {
    let source = r#"main = {
  let result = case 1
    0 -> { let x = "arrow -> | }" x }
    _ -> case 2 { 2 -> "{" _ -> "" }
  result <> suffix(true)
}
suffix flag = case flag
  true -> "}"
  false -> "" "#;
    for text in [source.trim_end().to_owned(), source.replace('\n', "\r\n")] {
        check(3, &text, true);
    }
}

#[test]
fn explicit_cases_keep_their_grammar_and_layout_stays_in_equations() {
    for source in [
        "main = case 1\n  {\n  0 -> 1\n  _ -> 2\n  }",
        "main = case 1,\n  2 {\n    1, 2 -> 0\n    _, _ -> 1\n  }",
        "main = case True &&\n  False { True -> 1 False -> 0 }",
        "main = case 1\n  + 1 { 2 -> 0 _ -> 1 }",
        "main = case 1 { 0 -> 1 _ -> 2 }",
        "main = case 1 {\n  0 -> case 2\n    { _ -> 1 } _ -> 2\n}",
        "main = case 1 {\n  0 -> case 2\n    + 1 { _ -> 1 } _ -> 2\n}",
    ] {
        check(3, source, true);
    }
    for edition in [2, 3] {
        check(edition, "pub pure main() { case 1 { _ -> 2 } }", true);
        check(edition, "pub pure main() {\n  case 1\n    _ -> 2\n}", false);
    }
    check(2, "main = case 1\n  _ -> 2", false);
}

#[test]
fn misplaced_or_incomplete_arms_cannot_be_joined_into_valid_clauses() {
    for source in [
        "main =\n  case 1\n  _ -> 2",
        "main = case 1\n    1 -> 0\n  _ -> 1",
        "main = case 1\n  1 -> 0\n    _ -> 1",
        "main = case 1\n\t1 -> 0\n\t_ -> 1",
        "main = case 1\n  1 -> 0 _ -> 1",
        "main = case 1\n  1 -> 0 | _ -> 1",
        "main = case 1\n  0 -> {\n    let n=1\n    n\n  } _ -> 2",
        "main = case 1\n  0 -> (\n    1\n  ) _ -> 2",
        "main = case 1\n  1 -> [\n    1\n  ] _ -> []",
        "main = case 1\n  0 -> 1 1 |\n  2 -> 2\n  _ -> 3",
        "main = case 1\n  0 ->\n  1 2 -> 2\n  _ -> 3",
        "main = case 1\n  1 ->\n  _ -> 1",
        "main = case 1\n  1\n    -> 0\n  _ -> 1",
        "main = case 1\n  1 0\n  _ -> 1",
        "main = case 1\n  _ ->",
        "main = case 1\n  0 -> (\n    1 ) ) _ -> ( 2",
        "main = case 1\n  0 -> {\n    let n=1\n    n } ) _ -> ( 2",
        "main = case 1 {\n  0 -> case 2\n    _ -> 3\n\t_ -> 4\n}",
        "main = case 1\n  _ -> 2 } fn hidden() { 1",
    ] {
        check(3, source, false);
    }
}

#[test]
fn type_coverage_and_effect_errors_point_into_the_original_source() {
    for (arms, code, line, column) in [
        ("  1 -> 0", "T001", 1, 8),
        ("  1 -> 0\r\n  _ -> true", "T001", 3, 3),
        ("  1 -> Nil\r\n  _ -> console.println(\"λ\")", "E201", 3, 8),
    ] {
        for (open, close) in [(" {", "\r\n}"), ("", "")] {
            let source = format!("main = case 1{open}\r\n{arms}{close}");
            let d = check(3, &source, false);
            assert_eq!(d["code"], code, "{source:?} {d}");
            assert_eq!(d["line"], line, "{source:?} {d}");
            assert_eq!(d["column"], column, "{source:?} {d}");
        }
    }
}
