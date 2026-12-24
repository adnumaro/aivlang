//! Exercise compact reads through the installed compiler and the JSON worker.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use std::{fs, path::Path};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const JSON: &str = "['aiv/json']";

fn project(source: &str, imports: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("entry='main'\n[modules.main]\nexports=['main']\nimports={imports}\n"),
    )
    .unwrap();
    dir
}

fn check(dir: &Path) -> std::process::Output {
    Command::new(KIT)
        .current_dir(dir)
        .args(["check", "--json"])
        .output()
        .unwrap()
}

fn reject(source: &str, imports: &str, code: &str) -> Value {
    let out = check(project(source, imports).path());
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{source:?}: {out:?}"
    );
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{source:?}: {d}");
    d
}

fn worker(source: &str, cases: &[(Value, Value)]) {
    let dir = project(source, JSON);
    let mut child = Command::new(KIT)
        .current_dir(dir.path())
        .arg("run")
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for (input, _) in cases {
        writeln!(stdin, "{input}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), cases.len(), "{text:?}");
    for (line, (input, expected)) in text.lines().zip(cases) {
        let value: Value = serde_json::from_str(line).unwrap();
        assert_eq!(&value, expected, "{input}");
    }
}

#[test]
fn raw_fields_infer_the_authorized_import_even_without_explicit_json_calls() {
    worker(
        "main req = req@last@id",
        &[
            (json!({"last":{"id":{"key":1}}}), json!({"key":1})),
            (json!({"last":{"id":false}}), json!(false)),
            (json!({"last":[]}), Value::Null),
            (Value::Null, Value::Null),
        ],
    );
}

#[test]
fn fallbacks_match_json_types_and_never_parse_strings_as_integers() {
    worker(
        r#"main req =
  n = req@qty(-7)
  label = req@last@displayName("ñ")
  json.array([req@id, json.num(n), json.str(label), json.flag(req@ok(False)), json.flag(req@active(True))])"#,
        &[
            (
                json!({"id":"raw", "qty":9, "last":{"displayName":"λ"}, "ok":true, "active":false}),
                json!(["raw", 9, "λ", true, false]),
            ),
            (
                json!({"id":4, "qty":"9", "last":{"displayName":5}, "ok":"true"}),
                json!([4, -7, "ñ", false, true]),
            ),
            (
                json!({"qty":3.0, "last":null, "ok":1, "active":0}),
                json!([null, -7, "ñ", false, true]),
            ),
            (json!({"qty":-5}), json!([null, -5, "ñ", false, true])),
        ],
    );
}

#[test]
fn case_bound_names_let_values_and_rows_keep_local_scope() {
    worker(
        r#"main req = case json.items(req@rows)
  [row] -> check(row@product)
  _ -> json.null
check row =
  n = row@qty(0) + 1
  row@enabled(False) && n > 1 -> row@id
  _ -> json.str("literal@id")"#,
        &[
            (
                json!({"rows":[{"product":{"qty":2,"enabled":true,"id":5}}]}),
                json!(5),
            ),
            (
                json!({"rows":[{"product":{"qty":"2","enabled":true}}]}),
                json!("literal@id"),
            ),
            (json!({}), Value::Null),
        ],
    );
}

#[test]
fn malformed_receivers_keys_and_defaults_are_rejected() {
    for expr in [
        "req@",
        "req@@id",
        "req@Foo",
        "req@_id",
        "req@0",
        "req@\"a key\"",
        "req@id()",
        "req@id(1.0)",
        "req@id(Other)",
        "req@id(x)",
        "req@id(-x)",
        "req@id(- 1)",
        "req@id(1,2)",
        "req@id((1))",
        "req@id(1 + 1)",
        "req@id(1",
        "req@id(1)@child",
        "req@id(1)(0)",
        "req@id.extra",
        "other.req@id",
        "(req)@id",
        "get()@id",
        "[]@id",
        "Req@id",
        "someReq@id",
        "_@id",
    ] {
        reject(&format!("main req = {expr}"), JSON, "P004");
    }
    reject("main req = other.\n  req@id", JSON, "P004");
    reject("main req = req@id(1 } fn other() { 2)", JSON, "P007");
    for expr in ["req @id", "req@ id", "req@\"id\""] {
        let out = check(project(&format!("main req = {expr}"), JSON).path());
        assert!(out.status.success(), "{expr} {out:?}");
    }
    // The space goes, so this is a field with a fallback like any other.
    let spaced = check(project("main = 1\nid req Value = req@id (0)", JSON).path());
    assert!(spaced.status.success(), "{spaced:?}");
    let deep = format!("main req = req{}", "@key".repeat(16));
    let out = check(project(&deep, JSON).path());
    assert!(out.status.success(), "{out:?}");
    reject(&format!("{deep}@key"), JSON, "P004");
}

#[test]
fn generated_calls_require_the_json_grant_and_cannot_introduce_attributes() {
    for imports in ["[]", "['other/json']"] {
        reject("main req = req@id", imports, "A002");
    }
    reject("main req = req@id", "['other/json','aiv/json']", "P003");
    reject(
        "main req = req@id } @external(erlang, \"erlang\", \"abs\") fn hidden() { 1",
        JSON,
        "P007",
    );
    let out = check(project("main = \"req@id @external\"", "[]").path());
    assert!(out.status.success(), "{out:?}");
    reject(
        "@external(erlang, \"erlang\", \"abs\")\nmain = 1",
        JSON,
        "P007",
    );
}

#[test]
fn scoped_edits_replace_the_whole_path_and_preserve_neighboring_equations() {
    let source = "main req = req@last@id  \r\nhelper req = req@qty(-1)\r\n";
    let dir = project(source, JSON);
    let out = Command::new(KIT)
        .current_dir(dir.path())
        .args(["focus", "main.main"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let card: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(card["source"], "main req = req@last@id");
    let mut child = Command::new(KIT)
        .current_dir(dir.path())
        .args(["fill", "main.main", "--emit"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "req@next@id").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, source.replace("@last", "@next").as_bytes());
    assert_eq!(
        fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
        source
    );
}

#[test]
fn diagnostics_refer_to_the_original_receiver_and_fallback() {
    let d = reject("main =\r\n  n = 7\r\n  n@id", JSON, "T001");
    assert_eq!(d["line"], 3);
    assert_eq!(d["column"], 3);
    let d = reject(
        "main req =\n  n = 1\n  json.str(req@paid(False))",
        JSON,
        "T001",
    );
    assert_eq!(d["line"], 3);
    assert_eq!(d["column"], 12);
    let d = reject("main req =\n  n = 1\n  req@qty(\"x\", 0)", JSON, "P004");
    assert_eq!(d["line"], 3);
    assert_eq!(d["column"], 10);
}

#[test]
fn a_row_named_with_a_letter_outside_ascii_ends_in_a_diagnostic() {
    let dir = project("été = 1\n", "[]");
    let out = check(dir.path());
    let text = String::from_utf8_lossy(&out.stderr);
    // A fault inside the Kit ends with 101.
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(!text.contains("panicked"), "{text}");
}
