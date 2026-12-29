//! Intent belongs to the project. Facts come from checked code.
mod projects;
use serde_json::{Value, json};
use std::{fs, process::Command};

fn ask(props: &str, args: &[&str], success: bool) -> Value {
    ask_source(
        include_str!("../../../examples/equations/src/main.aivl"),
        &format!("imports=['aiv/console']\ngrants=['Print']\n{props}"),
        args,
        success,
    )
}

fn ask_source(source: &str, props: &str, args: &[&str], success: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    projects::modules(&dir.path(), &format!("entry='main'\n[modules.main]\nexports=['main']\n{props}\n"));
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
fn properties_do_not_invent_observations_or_add_comments_to_the_prompt() {
    let props =
        "[intent.'main.greeting']\ngoal='Redact the display name.'\nparams.name='Public label'";
    let result = ask(props, &["describe", "main.greeting"], true);
    assert_eq!(
        result["inferred"],
        json!({"public":false,"params":["name String"],"returns":"String","effects":[],"called_by":["main.main"],"calls":[]})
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
        json!(["main.greeting", "print"])
    );
    assert_eq!(entry["inferred"]["returns"], "String");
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
        "[intent.'main.greeting']\nvia='aiv/console.println'",
    ] {
        assert_eq!(ask(props, &["check"], false)["code"], "D001");
    }
    let long = "x".repeat(241);
    for (value, code) in [
        ("greeting.goal=  ", "U003"),
        ("greeting.params=name \"first\nsecond\"", "U003"),
        ("main.via=greeting", "U003"),
        (&format!("main.goal={long}"), "U003"),
        ("main.call=main.greeting", "U002"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("aiv.toml"), "entry = 'main'\n").unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["form", "modules/main", value, "--project"])
            .arg(dir.path())
            .output()
            .unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.starts_with(code), "{value} {said}");
    }
    let missing = ask("", &["describe", "main.none"], false);
    assert_eq!(missing["code"], "C002");
    assert_eq!(missing["message"], "main has no function none.");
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
    assert_eq!(output.stdout, b"main!Print = print(\"ok\")\n");
}
