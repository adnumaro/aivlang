//! What the Kit writes for an Edition 5 project checks as it stands.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const POLICY: &str = "edition = 5
entry = 'main'
[modules.main]
exports = ['main', 'size', 'label', 'sum', 'show', 'next']
imports = ['aiv/console', 'domain']
grants = ['Print']
[modules.domain]
";
const DOMAIN: &str = "Order(id String, stage Stage)\nStage = Paid | Held(String)\n";
const MAIN: &str = r#"main!Print = Paid |> size print
size s = case s
  Paid -> "paid"
  Held(why) -> note(why, 1)
label o Order = o.id
sum a b = a + b
note why n = why <> show(n)
show n = n |> f"$0:d"
next n =
  n < 0 -> Error("below")
  _ -> Ok(n + 1)
"#;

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
    // A command that refuses its arguments does not read this.
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    child.wait_with_output().unwrap()
}

fn project(main: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), POLICY).unwrap();
    fs::write(dir.path().join("src/domain.aivl"), DOMAIN).unwrap();
    fs::write(dir.path().join("src/main.aivl"), main).unwrap();
    dir
}

/// The module that `fill` and `compose` write for a body. Both must agree.
#[track_caller]
fn written(operation: &str, body: &str) -> Result<String, Value> {
    let dir = project(MAIN);
    let ticket = kit(dir.path(), &["ticket", operation], "");
    let ticket: Value = serde_json::from_slice(&ticket.stdout).expect("a ticket");
    let filled = kit(dir.path(), &["fill", operation, "--emit"], body);
    let edits = json!([{"operation":operation, "base":ticket["base"], "body":body}]);
    let args = ["compose", "--allow", operation];
    let composed = kit(dir.path(), &args, &edits.to_string());
    assert_eq!(filled.status.success(), composed.status.success());
    if !filled.status.success() {
        return Err(serde_json::from_slice(&filled.stderr).unwrap());
    }
    let source = String::from_utf8(filled.stdout).unwrap();
    let composed: Value = serde_json::from_slice(&composed.stdout).unwrap();
    assert_eq!(composed["modules"]["main"], source.as_str());
    Ok(source)
}

#[test]
fn a_body_that_says_less_keeps_the_type_in_its_header() {
    for (operation, body, header) in [
        ("main.size", "\"x\"", "size s Stage ="),
        ("main.size", "case s\n  _ -> \"z\"", "size s Stage ="),
        (
            "main.size",
            "case s\n  Paid -> \"a\"\n  _ -> \"b\"",
            "size s =",
        ),
        ("main.label", "\"n\"", "label o Order ="),
        ("main.label", "size(o.stage)", "label o Order ="),
        ("main.label", "case o\n  Order(id, ..) -> id", "label o ="),
        ("main.sum", "0", "sum a Int b Int ="),
        ("main.sum", "a", "sum a Int b Int ="),
        ("main.sum", "b + 1", "sum a Int b ="),
        ("main.show", "\"n\"", "show n Int ="),
    ] {
        let source = match written(operation, body) {
            Ok(source) => source,
            Err(error) => panic!("{operation} {body}\n{error}"),
        };
        let line = source.lines().find(|line| line.starts_with(header));
        assert!(line.is_some(), "{operation} {body}\n{source}");
        let dir = project(&source);
        let out = kit(dir.path(), &["check", "--json"], "");
        assert!(
            out.status.success(),
            "{operation} {body}\n{source}\n{out:?}"
        );
    }
}

#[test]
fn a_refused_body_reports_its_own_fault() {
    for (operation, body, code, says) in [
        ("main.size", "s.missing", "T001", "Unknown record field"),
        ("main.sum", "a.b", "T001", "Unknown record field"),
        // No header can write the type of a result, so the message says what can.
        (
            "main.next",
            "Ok(n + 1)",
            "C008",
            "gives Result(Int, String), and this body gives Result(Int, a).",
        ),
        (
            "main.next",
            "Ok(n + 1)",
            "C008",
            "Keep a row for the part that is missing.",
        ),
        ("main.sum", "a == b", "C008", "Every row has to give Int."),
        ("main.sum", "a\nother = 1", "C004", ""),
    ] {
        let error = written(operation, body).expect_err(body);
        assert_eq!(error["code"], code, "{operation} {body}\n{error}");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(says), "{operation} {body}\n{message}");
    }
}
