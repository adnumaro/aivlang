//! Verify worker modes at the checked entry and on the packaged pipe.
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const IDENTITY: &str = "pub pure main(v: j.Value) -> j.Value { v }";

fn project(body: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let config = if body.contains("import aiv/tx") {
        "\n[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_SECRET'\n[postgres]\nrole='aiv_test'"
    } else {
        ""
    };
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        format!(
            r#"edition = 2
entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/json", "aiv/tx", "aiv/clock"]
grants = ["Clock"]
{config}"#
        ),
    )
    .unwrap();
    fs::write(
        root.join("src/main.aivl"),
        format!("import aiv/json as j\n{body}"),
    )
    .unwrap();
    dir
}

fn reject(body: &str, code: &str) {
    let dir = project(body);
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
        "import aiv/clock\npub fn main(v: j.Value) -> j.Value ! {Clock} { j.num(clock.now()) }",
        "A009",
    );
    reject(
        "import aiv/tx\npub fn main(v: j.Value, s: j.Value) -> tx.Decision ! {Clock} { tx.Commit }",
        "A009",
    );
    reject(
        "import aiv/clock\nfn hidden() { clock.now() }\npub pure main(v: j.Value) -> j.Value { j.num(hidden()) }",
        "E201",
    );
}

#[test]
fn rejects_structural_impostors_and_replacement_payloads() {
    reject(
        "pub type Decision { Commit }\npub pure main(v: j.Value, s: j.Value) -> Decision { Commit }",
        "A009",
    );
    reject(
        "pub pure main(v: j.Value, s: j.Value) -> j.Value { v }",
        "A009",
    );
    reject("pub pure main(v) { v }", "A009");
    reject(
        "import aiv/tx\npub pure main(v: j.Value, s: j.Value) -> tx.Decision { tx.Commit(v) }",
        "T001",
    );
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
    let dir = project("pub pure main() { Nil }");
    let output = build(dir.path()).arg("--transaction").output().unwrap();
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
}

#[test]
#[cfg(feature = "server")]
fn transaction_requires_both_documents_and_no_extra_keys() {
    let dir = project("import aiv/tx\npub pure main(i: j.Value, s: j.Value) -> tx.Decision {
        case j.get(i, \"tag\") == j.get(s, \"tag\") { True -> tx.Commit False -> tx.Reject(\"changed\") }
    }");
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
    let dir = project(
        r#"pub pure main(v: j.Value) -> j.Value {
        j.array([j.get(v, "tag"), j.flag(j.has(v, "value")), j.get(v, "value")])
    }"#,
    );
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
        "pub pure main(v: j.Value) -> j.Value { j.flag(j.has(v, 1)) }",
        "T001",
    );
}

#[test]
fn erlang_literals_preserve_noncharacters_from_json() {
    let source = r#"pub pure main(v: j.Value) -> j.Value {
        let input = j.text(v, "")
        let expected = "e\u{301}\u{00FfFf}RAW!"
        let rest = case input {
            "e\u{301}\u{ffff}" <> tail if tail == "\u{fffe}!" -> tail
            _ -> ""
        }
        let matched = case <<"\u{ffff}":utf8>> {
            <<"\u{ffff}" as part:utf8>> if { part } <> input == "\u{ffff}" <> input -> True
            _ -> False
        }
        j.array([j.str(expected), j.flag(input == expected), j.str(rest), j.flag(matched),
                 j.str("\\u{ffff}"), j.str("\\\u{ffff}"), j.str(input <> "\u{fffe}x")])
    }"#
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
        r#"pub pure main(v: j.Value) -> j.Value {
        let t = j.trim(j.text(j.get(v, "text"), ""))
        let a = j.get(v, "array")
        j.array([j.str(t), j.num(j.utf16(t)), j.num(j.size(j.str(t))),
                 j.flag(j.matches(t, "\\A.\\z")), j.flag(j.matches(t, "[")),
                 j.num(j.int(j.at(a, 0), 9)), j.num(j.int(j.at(a, 1), 9)),
                 j.num(j.int(j.at(a, 2), 9)), j.at(a, -1), j.at(a, 8),
                 j.flag(j.bool(j.at(a, 2), False))])
    }"#,
    );
    let data = "{\"text\":\"  🫖 \",\"array\":[\"34\",1.0,true]}\n";
    assert_eq!(
        lines(&mut build(dir.path()), data.as_bytes()),
        vec![json!(["🫖", 2, 1, true, false, 34, 9, 9, null, null, true])]
    );
}

#[test]
fn guidance_uses_the_imported_transaction_alias() {
    let dir = project(
        "import aiv/tx as vote\npub pure main(v: j.Value, s: j.Value) -> vote.Decision { vote.Commit }",
    );
    let card = Command::new(KIT)
        .args(["teach", "--reference", "main.main"])
        .arg(dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8(card.stdout).unwrap();
    assert!(text.contains("vote.Commit or vote.Reject(reason)") && text.contains("j.kind(v)"));
    let compact = Command::new(KIT)
        .args(["teach", "main.main"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(compact.status.success());
    let text = String::from_utf8(compact.stdout).unwrap();
    assert!(text.contains("vote.Commit | vote.Reject(String)"));
    assert!(!text.contains("j.kind"));
}

#[test]
fn scoped_transaction_names_unqualified_constructors_with_discarded_module_alias() {
    let dir = project(
        "import aiv/tx.{type Decision, Commit as Yes, Reject as No} as _\npub pure main(v: j.Value, s: j.Value) -> Decision { Yes }",
    );
    let compact = Command::new(KIT)
        .args(["teach", "main.main"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(compact.status.success(), "{compact:?}");
    let text = String::from_utf8(compact.stdout).unwrap();
    assert!(text.contains("Yes | No(String)"), "{text}");
}
