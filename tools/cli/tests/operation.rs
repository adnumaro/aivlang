use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use std::{fs, path::Path};

const SOURCE: &str = "// λ\r\npub pure main() -> Int { 42 }\r\nfn secret() { 1 }\r\n";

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
        json!({"operation":"app.main","source":"pub pure main() -> Int { 42 }","grants":["Print"],"effects":[],"calls":null,"imports":["aiv/console"]})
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
    let body = "{ 8 + 1 } // end }";
    assert_eq!(
        run(SOURCE, "app.main", Some(body), true, false),
        SOURCE.replace(" 42 ", &format!("\n{body}\n"))
    );
    let response: Value =
        serde_json::from_str(&run(SOURCE, "app.main", Some("2"), false, false)).unwrap();
    assert_eq!(response, json!({"operation":"app.main","ok":true}));
}

#[test]
fn removing_the_only_conditional_write_changes_reachable_effects() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["fill", "narrative/publish.run", "../../examples/intent"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Error(chapters.Invalid)")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    let failure: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(failure["code"], "C005");
}

#[test]
fn reject_declaration_injection_and_wrong_answers_at_the_right_layer() {
    for (body, code) in [
        ("2 } fn rogue() -> Int { 4", "C004"),
        ("  \n", "C004"),
        ("True", "T001"),
        ("1 +", "P001"),
    ] {
        reject(SOURCE, "app.main", Some(body), code);
    }
    let source = "import aiv/console\npub pure main() -> Nil { Nil }";
    reject(source, "app.main", Some("console.println(\"hi\")"), "E201");
    let source =
        "import aiv/console\npub command main() -> Nil ! {Print} { console.println(\"hi\") }";
    reject(source, "app.main", Some("Nil"), "C005");
}
