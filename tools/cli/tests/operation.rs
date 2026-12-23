use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use std::{fs, path::Path};

const SOURCE: &str = "secret = \"λ\"\r\nmain = 42\r\n";

fn run(source: &str, name: &str, body: Option<&str>, emit: bool, error: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let manifest =
        "entry='app'\n[modules.app]\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n";
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), manifest).unwrap();
    let file = root.join("src/app.aivl");
    fs::write(&file, source).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.arg(if body.is_some() { "fill" } else { "focus" })
        .arg(name)
        .arg(root);
    if emit {
        cmd.arg("--emit");
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = body {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.success(), !error, "{output:?}");
    assert_eq!(fs::read_to_string(file).unwrap(), source);
    assert_eq!(fs::read_to_string(root.join("aiv.toml")).unwrap(), manifest);
    assert!(!Path::new(root).join("build").exists());
    String::from_utf8(if error {
        assert!(output.stdout.is_empty());
        output.stderr
    } else {
        output.stdout
    })
    .unwrap()
}

fn reject(source: &str, name: &str, body: Option<&str>, expected: &str) {
    let text = run(source, name, body, false, true);
    let error: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(error["code"], expected, "{text}");
}

#[test]
fn context_is_one_public_declaration_and_its_policy() {
    let s = run(SOURCE, "app.main", None, false, false);
    let view: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(
        view,
        json!({"operation":"app.main","source":"main = 42","grants":["Print"],"effects":[],"calls":null,"imports":["aiv/console"]})
    );
    for name in ["app.secret", "app.missing", "main", "aiv/console.println"] {
        reject(SOURCE, name, None, "C002");
    }
}

#[test]
fn inferred_or_partly_annotated_signatures_cannot_be_delegated() {
    for s in [
        "pub pure main() { 1 }",
        "pub pure main() -> _ { 1 }",
        "pub pure main() -> List(_) { [1] }",
    ] {
        reject(s, "app.main", None, "C003");
    }
}

#[test]
fn checked_emission_preserves_other_bytes_and_is_read_only() {
    let body = "case \"β }\"\n  \"\" -> 1\n  _ -> 8 + 1";
    assert_eq!(
        run(SOURCE, "app.main", Some(body), true, false),
        SOURCE.replace("42", body)
    );
    let response: Value =
        serde_json::from_str(&run(SOURCE, "app.main", Some("2"), false, false)).unwrap();
    assert_eq!(response, json!({"operation":"app.main","ok":true}));
}

#[test]
fn removing_the_only_conditional_write_changes_reachable_effects() {
    for (operation, body, code) in [
        // Without a row that commits, nothing says the type of a receipt.
        ("narrative/publish.run", "Error(Invalid)", "C008"),
        ("main.main", "print(\"Revision rejected.\")", "C005"),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["fill", operation, "../../examples/intent"])
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(!output.status.success());
        let failure: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(failure["code"], code, "{failure}");
    }
}

#[test]
fn reject_declaration_injection_and_wrong_answers_at_the_right_layer() {
    for (body, code) in [
        ("2\nrogue = 4", "C004"),
        ("2 } fn rogue() -> Int { 4", "C004"),
        ("  \n", "C004"),
        ("True", "C008"),
        ("1 + True", "T001"),
        ("1 +", "P003"),
    ] {
        reject(SOURCE, "app.main", Some(body), code);
    }
    let source = "main = \"\"";
    reject(source, "app.main", Some("print(\"hi\")"), "E201");
    let source = "main!Print = print(\"hi\")";
    reject(source, "app.main", Some("\"\""), "C005");
}
