//! Verify worker modes at the checked entry and on the packaged pipe.
mod projects;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const IDENTITY: &str = "main v Value = v";
const WORKER: &str = r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/json", "aiv/tx", "aiv/clock"]
grants = ["Clock"]
"#;
const STORE: &str = "
[encryption]
cipher='aes-256-gcm'
key_id='v1'
key_env='AIV_SECRET'
[postgres]
role='aiv_test'";

fn configured(manifest: &str, body: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &manifest);
    fs::write(root.join("src/main.aivl"), body).unwrap();
    dir
}

fn project(body: &str) -> TempDir {
    configured(WORKER, body)
}

fn transaction(body: &str) -> TempDir {
    configured(&format!("{WORKER}{STORE}"), body)
}

fn reject(dir: TempDir, code: &str) {
    let body = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    let output = Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success(), "{body}");
    let d: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(d["code"], code, "{d} for {body}");
}

fn build(dir: &Path) -> Command {
    let status = Command::new(KIT).arg("build").arg(dir).output().unwrap();
    assert!(status.status.success(), "{status:?}");
    let mut command = Command::new("escript");
    command
        .arg(dir.join("build/main.escript"))
        .env("ERL_FLAGS", "+S 1");
    command
}

fn lines(cmd: &mut Command, input: &[u8]) -> Vec<Value> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| {
            if s.is_empty() {
                json!({"blank":true})
            } else {
                serde_json::from_str(s).unwrap()
            }
        })
        .collect()
}

#[test]
fn rejects_impure_workers_even_with_granted_effects() {
    reject(
        project("main v Value!Clock = json.num(clock.now())"),
        "A009",
    );
    reject(transaction("main v Value s Value!Clock = Commit"), "A009");
    reject(
        project("hidden!Clock = clock.now()\nmain v Value = json.num(hidden())"),
        "E201",
    );
}

#[test]
fn rejects_structural_impostors_and_replacement_payloads() {
    // P008 refuses a second Decision beside aiv/tx, so the impostor stands without it.
    reject(
        configured(
            &WORKER.replace("\"aiv/tx\", ", ""),
            "Decision = Commit\nmain v Value s Value = Commit",
        ),
        "A009",
    );
    reject(
        project("Decision = Commit\nmain v Value s Value = Commit"),
        "P008",
    );
    reject(project("main v Value s Value = v"), "A009");
    reject(project("main v = v"), "A009");
    reject(transaction("main v Value s Value = Commit(v)"), "T001");
}

#[test]
fn malformed_frames_cannot_poison_the_next_decision() {
    let dir = project(IDENTITY);
    let mut program = build(dir.path());
    let input = "null\nbad\n{\"nested\":{\"a\":1,\"\\u0061\":2}}\n{}[]\n{\"query\":\"CAFÉ 🫖\",\"a\":[1.25,2,true,null]}\n";
    assert_eq!(
        lines(&mut program, input.as_bytes()),
        vec![
            Value::Null,
            json!({"blank":true}),
            json!({"blank":true}),
            json!({"blank":true}),
            json!({"query":"CAFÉ 🫖","a":[1.25,2,true,null]})
        ]
    );
}

/// JSON has four characters of white space. The services refuse the others too.
#[test]
#[ignore = "audit: worker accepts white space that is not JSON"]
fn only_json_white_space_may_follow_a_value() {
    let dir = project(IDENTITY);
    let mut program = build(dir.path());
    assert_eq!(
        lines(&mut program, "1 \t\r\n2\u{b}\n3\u{2028}\n".as_bytes()),
        vec![json!(1), json!({"blank":true}), json!({"blank":true})]
    );
}

#[test]
fn oversized_input_is_rejected_without_truncating_the_stream() {
    let dir = project(IDENTITY);
    let mut input = vec![b' '; 1 << 20];
    input.extend_from_slice(b"1\n2\n");
    assert_eq!(
        lines(&mut build(dir.path()), &input),
        vec![json!({"blank":true}), json!(2)]
    );
}

#[test]
fn workers_cannot_answer_on_the_transaction_pipe() {
    let dir = project(IDENTITY);
    let output = build(dir.path()).arg("--transaction").output().unwrap();
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
}

#[test]
fn consoles_cannot_answer_on_the_transaction_pipe() {
    let dir = project("main = Nil");
    let output = build(dir.path()).arg("--transaction").output().unwrap();
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
}

#[test]
#[cfg(feature = "server")]
fn transaction_requires_both_documents_and_no_extra_keys() {
    let dir = transaction("main i s =\n  i@tag == s@tag -> Commit\n  _ -> Reject(\"changed\")");
    let mut program = build(dir.path());
    assert_eq!(program.output().unwrap().status.code(), Some(64));
    let input = b"{}\n{\"intent\":{},\"state\":{},\"smuggle\":1}\n{\"intent\":{\"tag\":1},\"state\":{}}\n{\"intent\":{},\"state\":{}}\n";
    assert_eq!(
        lines(program.arg("--transaction"), input),
        vec![
            json!({"blank":true}),
            json!({"blank":true}),
            json!({"reject":"changed"}),
            json!({"commit":true})
        ]
    );
}

#[test]
#[cfg(feature = "server")]
fn kit_run_selects_the_checked_transaction_mode() {
    let mut program = Command::new(KIT);
    program.args(["run", "../../examples/reservation"]);
    assert_eq!(
        lines(&mut program, b"{\"intent\":{},\"state\":{}}\n"),
        vec![json!({"reject":"invalid"})]
    );
}

#[test]
fn json_has_distinguishes_absence_from_present_values_on_tagged_inputs() {
    let dir = project(r#"main v = json.array([v@tag, json.flag(json.has(v, "value")), v@value])"#);
    let input = br#"{"tag":"omit"}
{"tag":"clear","value":null}
{"tag":"set","value":false}
{"tag":"set","value":0}
{"tag":"set","value":""}
{"tag":"set","value":[]}
{"tag":"set","value":{}}
{"tag":"nested","child":{"value":true}}
null
false
0
"value"
["value"]
"#;
    let mut expected = vec![
        json!(["omit", false, null]),
        json!(["clear", true, null]),
        json!(["set", true, false]),
        json!(["set", true, 0]),
        json!(["set", true, ""]),
        json!(["set", true, []]),
        json!(["set", true, {}]),
        json!(["nested", false, null]),
    ];
    expected.extend(vec![json!([null, false, null]); 5]);
    assert_eq!(lines(&mut build(dir.path()), input), expected);
    reject(
        project("main v Value = json.flag(json.has(v, True))"),
        "T001",
    );
}

#[test]
fn erlang_literals_preserve_noncharacters_from_json() {
    let source = r#"main v =
  input = json.text(v, "")
  expected = "e\u{301}\u{00FfFf}RAW!"
  rest = case input
    "e\u{301}\u{ffff}" <> tail if tail == "\u{fffe}!" -> tail
    _ -> ""
  matched = case <<"\u{ffff}":utf8>>
    <<"\u{ffff}" as part:utf8>> if (part) <> input == "\u{ffff}" <> input -> True
    _ -> False
  json.array([json.str(expected), json.flag(input == expected), json.str(rest), json.flag(matched), json.str("\\u{ffff}"), json.str("\\\u{ffff}"), json.str(input <> "\u{fffe}x")])"#
    .replace("RAW", "\u{fffe}");
    let dir = project(&source);
    let mut program = build(dir.path());
    let literal = "e\u{301}\u{ffff}\u{fffe}!";
    let composed = "é\u{ffff}\u{fffe}!";
    let wire = format!("\"e\\u0301\\uffff\\ufffe!\"\n\"{composed}\"\n");
    let reply = |input: &str, equal: bool, rest: &str| {
        let appended = format!("{input}\u{fffe}x");
        json!([
            literal,
            equal,
            rest,
            true,
            r"\u{ffff}",
            "\\\u{ffff}",
            appended
        ])
    };
    assert_eq!(
        lines(&mut program, wire.as_bytes()),
        vec![
            reply(literal, true, "\u{fffe}!"),
            reply(composed, false, ""),
        ]
    );
}

#[test]
fn value_helpers_keep_types_and_unicode_distinct() {
    let dir = project(
        r#"main v =
  t = v@text, "" |> json.text json.trim
  a = v@array
  json.array([json.str(t), json.num(json.utf16(t)), json.num(json.size(json.str(t))), json.flag(json.matches(t, "\\A.\\z")), json.flag(json.matches(t, "[")), json.num(json.int(json.at(a, 0), 9)), json.num(json.int(json.at(a, 1), 9)), json.num(json.int(json.at(a, 2), 9)), json.at(a, -1), json.at(a, 8), json.flag(json.bool(json.at(a, 2), False))])"#,
    );
    let data = "{\"text\":\"  🫖 \",\"array\":[\"34\",1.0,true]}\n";
    assert_eq!(
        lines(&mut build(dir.path()), data.as_bytes()),
        vec![json!(["🫖", 2, 1, true, false, 34, 9, 9, null, null, true])]
    );
}

/// A number has at most 8192 bits. Writing one that fills a line would take half a minute.
#[test]
fn a_long_integer_does_not_hold_a_worker() {
    let dir = project(IDENTITY);
    let mut run = build(dir.path());
    let long = |digits| "7".repeat(digits);
    let input = format!(
        "{}\n-{}\n[{}]\n{{\"n\":{}}}\n1\n",
        long(2466),
        long(2466),
        long(2467),
        long(1_000_000)
    );
    fs::write(dir.path().join("lines"), input).unwrap();
    run.stdin(fs::File::open(dir.path().join("lines")).unwrap());
    let out = run.output().unwrap();
    let expected = format!("{}\n-{}\n\n\n1\n", long(2466), long(2466));
    assert!(
        out.status.success() && out.stdout == expected.as_bytes(),
        "{out:?}"
    );
}

/// JSON has four characters of white space. The services refuse the others too.
#[test]
fn only_json_white_space_may_follow_a_value() {
    let dir = project(IDENTITY);
    let mut program = build(dir.path());
    assert_eq!(
        lines(&mut program, "1 \t\r\n2\u{b}\n3\u{2028}\n".as_bytes()),
        vec![json!(1), json!({"blank":true}), json!({"blank":true})]
    );
}
