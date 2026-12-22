//! Parenthesized expressions are enabled by the project edition.
use serde_json::Value;
use std::{fs, process::Command};

fn project(edition: &str, body: &str, args: &[&str], success: bool) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), body).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!(
            "{edition}\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n"
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{body}\n{output:?}");
    if success {
        output.stdout
    } else {
        output.stderr
    }
}

fn reject(edition: &str, body: &str) -> Value {
    serde_json::from_slice(&project(edition, body, &["check", "--json"], false)).unwrap()
}

#[test]
fn edition_two_grouping_evaluates_calls_arithmetic_and_boolean_guards() {
    let output = project(
        "edition = 2",
        r#"import aiv/console
fn twice(n: Int) { n * 2 }
fn valid(x: Int) {
  case x {
    n if (n == 1 || n == 4) && n > 2 -> True
    _ -> False
  }
}
pub command main() -> Nil ! {Print} {
  let pair = #(twice((5 - 2) * 4), (5 - (2 + 1)))
  let amount = (pair.0 + pair.1) * (4 - 1)
  case (amount == 78) && ((False || valid(4)) && !valid(1)) {
    True -> console.println("ok")
    False -> console.println("wrong precedence")
  }
}"#,
        &["run"],
        true,
    );
    assert_eq!(output, b"ok\n");
}

#[test]
fn a_new_line_starts_a_group_after_a_binding() {
    let src = "pub pure main() -> Int { let n = 1 // comment\n (n + 2) * 3 }";
    project("edition = 2", src, &["check"], true);
    let src = "fn value(n) { n }\npub pure main() { value(\n  (3 + 4)\n) }";
    project("edition = 2", src, &["check"], true);
}

#[test]
fn projects_keep_their_edition_and_legacy_suggestions() {
    let body = "pub pure main() { (5 - 2) * 4 }";
    for edition in ["", "edition = 1"] {
        assert_eq!(reject(edition, body)["code"], "P001");
        let result: Value =
            serde_json::from_slice(&project(edition, body, &["suggest"], true)).unwrap();
        assert_eq!(result["edits"].as_array().unwrap().len(), 2);
    }
    let result: Value =
        serde_json::from_slice(&project("edition = 2", body, &["suggest"], true)).unwrap();
    assert_eq!(result["edits"], serde_json::json!([]));
    assert_eq!(reject("edition = 6", body)["code"], "A000");
}

#[test]
fn a_group_is_neither_a_statement_sequence_nor_an_implicit_tuple() {
    for bad in ["()", "(1, 2)", "(1 + 2", "(1 2)", "(let n = 1 n)"] {
        let body = format!("pub pure main() {{ {bad} }}");
        assert_eq!(reject("edition = 2", &body)["code"], "P001");
    }
    assert_eq!(
        reject("edition = 2", "pub pure main() { (1 + True) }")["code"],
        "T001"
    );
}

#[test]
fn grouping_does_not_hide_effects_or_grant_function_values() {
    let source = "import aiv/console\n// λ\npub pure main() { ((console.println(\"no\"))) }";
    let error = reject("edition = 2", source);
    assert_eq!(error["code"], "E201");
    assert_eq!(error["line"], 3);
    assert_eq!(error["column"], 21);
    assert_eq!(
        reject(
            "edition = 2",
            "import aiv/console\npub pure main() { (console.println) }"
        )["code"],
        "E203"
    );
}

#[test]
fn new_projects_select_equations_and_legacy_templates_remain_explicit() {
    let dir = tempfile::tempdir().unwrap();
    for edition in [None, Some("1"), Some("2"), Some("3"), Some("4"), Some("5")] {
        let root = dir.path().join(edition.unwrap_or("fresh"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
        command.arg("new").arg(&root);
        if let Some(value) = edition {
            command.args(["--edition", value]);
        }
        assert!(command.status().unwrap().success());
        let selected = edition.unwrap_or("4");
        assert!(
            fs::read_to_string(root.join("aiv.toml"))
                .unwrap()
                .contains(&format!("edition = {selected}"))
        );
        let body = fs::read_to_string(root.join("src/main.aivl")).unwrap();
        assert_eq!(
            body.starts_with("main!Print"),
            matches!(selected, "3" | "4" | "5")
        );
        if matches!(selected, "4" | "5") {
            assert!(!body.contains("console.println"));
            assert_eq!(body.contains("~p"), selected == "4");
            assert_eq!(body.contains("|> greeting print"), selected == "5");
        }
        assert!(
            Command::new(env!("CARGO_BIN_EXE_aivk"))
                .arg("check")
                .arg(root)
                .status()
                .unwrap()
                .success()
        );
    }
}
