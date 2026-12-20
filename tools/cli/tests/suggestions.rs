use serde_json::Value;
use std::{fs, process::Command};

fn suggest(text: &str, expected: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("main.aivl"), text).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        "entry='main'\n[modules.main]\nexports=['main']\n",
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("suggest")
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(run.status.success(), expected, "{run:?}");
    assert_eq!(fs::read_to_string(src.join("main.aivl")).unwrap(), text);
    assert!(!dir.path().join("build").exists());
    let json: Value =
        serde_json::from_slice(if expected { &run.stdout } else { &run.stderr }).unwrap();
    assert_eq!(json["ok"], expected);
    json
}

fn check_edits(input: &str, expected: &str) {
    let proposal = suggest(input, true);
    let mut patched = input.to_owned();
    for edit in proposal["edits"].as_array().unwrap() {
        let start = edit["start"].as_u64().unwrap() as usize;
        assert_eq!(edit["file"], "src/main.aivl");
        assert_eq!(edit["from"], &patched[start..start + 1]);
        patched.replace_range(start..start + 1, edit["to"].as_str().unwrap());
    }
    assert_eq!(patched, expected);
    assert_eq!(suggest(&patched, true)["edits"], serde_json::json!([]));
}

#[test]
fn arithmetic_repairs_are_checked_read_only_and_use_original_byte_positions() {
    check_edits(
        "// λ (a + b)\npub pure main() { #(\"(1 + 1)\", (5 - 2) * (4 + 8)) }",
        "// λ (a + b)\npub pure main() { #(\"(1 + 1)\", {5 - 2} * {4 + 8}) }",
    );
}

#[test]
fn nested_boolean_groups_preserve_calls_tuples_and_strings() {
    let input = r#"fn editor(_history, _project, actor) { actor > 1 }
pub pure main() {
  let actor = 2
  let op = 3
  case actor == 1 || ((op == 2 || op == 3) && editor(#(1, "λ)"), 9, actor)) {
    True -> 0
    False -> 10
  }
}"#;
    check_edits(
        input,
        &input
            .replace("((op == 2 || op == 3)", "{{op == 2 || op == 3}")
            .replace("actor))", "actor)}"),
    );
}

#[test]
fn nested_repair_still_requires_a_complete_valid_expression() {
    for input in [
        "pub pure main() { ((1 == 2) || True }",
        "pub pure main() { ((1 == 2) || 3) }",
        "pub pure main() { ((1 == 2) || True, False) }",
        "pub pure main() { ((1 == 2) || echo True) }",
        "pub pure main() { ((1 == 2) ||\n True) }",
        "pub pure main() { (True False || True) }",
    ] {
        assert!(suggest(input, false).get("edits").is_none());
    }
}

#[test]
fn incomplete_or_forbidden_fixes_never_produce_a_patch() {
    for input in [
        "pub pure main() { (1, 2) }",
        "pub pure main() { (1 + 2 }",
        "pub pure main() { (1 + 2) <> \"oops\" }",
        "pub pure main() { echo (1 + 2) }",
        "pub pure main() { (1 + 2) + (call(3) + 1) }",
        &format!("pub pure main() {{ {}0 }}", "(1 + 2) + ".repeat(17)),
    ] {
        assert!(suggest(input, false).get("edits").is_none());
    }
}
