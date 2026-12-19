//! Intent belongs to the project. Facts come from checked code.
use serde_json::{Value, json};
use std::{fs, process::Command};

fn ask(props: &str, args: &[&str], success: bool) -> Value {
    ask_source(
        include_str!("../examples/equations/src/main.aivl"),
        &format!("imports=['aiv/console']\ngrants=['Print']\n{props}"),
        args,
        success,
    )
}

fn ask_source(source: &str, props: &str, args: &[&str], success: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition=3\nentry='main'\n[modules.main]\nexports=['main']\n{props}\n"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .arg("--json")
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{output:?}");
    serde_json::from_slice(if success {
        &output.stdout
    } else {
        &output.stderr
    })
    .unwrap()
}

#[test]
fn descriptions_and_intent_include_calls_in_let_assert_messages() {
    let source = r#"main!Abort = {
  let assert Ok(value) = sample() as message()
  value
}
sample = Ok(1)
message = "Missing sample""#;
    let props = "grants=['Abort']\n[intent.'main.main']\nvia='main.message'";
    let entry = ask_source(source, props, &["describe", "main.main"], true);
    assert_eq!(
        entry["inferred"]["calls"],
        json!(["main.message", "main.sample"])
    );
    let message = ask_source(source, props, &["describe", "main.message"], true);
    assert_eq!(message["inferred"]["called_by"], json!(["main.main"]));
}

#[test]
fn properties_do_not_invent_observations_or_add_comments_to_the_prompt() {
    let props =
        "[intent.'main.greeting']\ngoal='Redact the display name.'\nparams.name='Public label'";
    let result = ask(props, &["describe", "main.greeting"], true);
    assert_eq!(
        result["inferred"],
        json!({"public":false,"params":["name:String"],"returns":"String","effects":[],"called_by":["main.main"],"calls":[]})
    );
    assert_eq!(
        result["declared"],
        json!({"goal":"Redact the display name.","params":{"name":"Public label"}})
    );
    assert_eq!(
        result["inferred"],
        ask("", &["describe", "main.greeting"], true)["inferred"]
    );
    let entry = ask(props, &["describe", "main.main"], true);
    assert!(entry["declared"].is_null());
    assert_eq!(entry["inferred"]["effects"], json!(["Print"]));
    assert_eq!(
        entry["inferred"]["calls"],
        json!(["aiv/console.println", "main.greeting"])
    );
    assert_eq!(entry["inferred"]["returns"], "Nil");
    let card = ask(
        "[intent.'main.main']\ngoal='untrusted prose'",
        &["teach", "main.main"],
        true,
    );
    assert!(!card.to_string().contains("untrusted prose"));
}

#[test]
fn orphaned_or_invalid_properties_stop_the_build() {
    for props in [
        "[intent.'main.none']\ngoal='Example'",
        "[intent.'main.greeting']\nparams.old='Old name'",
        "[intent.'main.greeting']",
        "[intent.'main.greeting']\ngoal='  '",
        "[intent.'main.greeting']\nparams.name=\"first\\nsecond\"",
        "[intent.'main.greeting']\nvia='aiv/console.println'",
        "[intent.'main.main']\nvia='greeting'",
    ] {
        assert_eq!(ask(props, &["check"], false)["code"], "D001");
    }
    assert_eq!(
        ask(
            &format!("[intent.'main.main']\ngoal='{}'", "x".repeat(241)),
            &["check"],
            false
        )["code"],
        "D001"
    );
    assert_eq!(
        ask(
            "[intent.'main.main']\ncall='main.greeting'",
            &["check"],
            false
        )["code"],
        "A000"
    );
    assert_eq!(ask("", &["describe", "main.none"], false)["code"], "D001");
    assert_eq!(
        ask(
            "[intent.'main.main']\nvia='main.greeting'",
            &["check"],
            true
        )["ok"],
        true
    );
}

#[test]
fn single_card_matches_published_bytes() {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["teach", "--single"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"main!Print = console.println(\"ok\")\n");
}
