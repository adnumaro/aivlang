//! Offline checks for project-aware cards and discovery.
mod projects;
use std::{fs, path::Path, process::Command};

#[track_caller]
fn kit(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn topic_examples_remain_complete_worker_modules() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n");
    for sample in ["--array", "--batch", "--worker"] {
        fs::write(root.join("src/main.aivl"), kit(root, &["teach", sample])).unwrap();
        kit(root, &["check", "--json"]);
    }
}

#[test]
fn lessons_and_discovery_use_the_checked_program() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    assert!(kit(root, &["teach", "--syntax"]).contains("size n Int"));
    assert!(kit(root, &["teach", "--bind"]).contains("s = \"Aiv\" |> print"));
    assert!(kit(root, &["teach", "--pipe"]).contains("sum label print"));
    let lessons = kit(
        root,
        &[
            "teach",
            "--parameter",
            "--effect",
            "--returns",
            "--privacy",
            "--service",
            "--starter",
            "--array",
        ],
    );
    for expected in [
        "x String",
        "print(s)",
        "privacy.deny refuses",
        "aivk new app --web",
        "raw |> json.items sum(0)",
    ] {
        assert!(lessons.contains(expected), "{lessons}");
    }
    for old in [
        "x:String",
        "~p(s)",
        "privacy.deny()",
        "edition",
        "next:domain.Item",
    ] {
        assert!(!lessons.contains(old), "{lessons}");
    }
    kit(root, &["new", "app"]);
    let app = root.join("app");
    // The last rows of this lesson are a program.
    let dict = kit(root, &["teach", "--dict"]);
    let (_, program) = dict.split_once("beside it.\n").unwrap();
    let grants = "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/dict']\n";
    let own = root.join("counted");
    fs::create_dir_all(own.join("src")).unwrap();
    projects::modules(&own, &grants);
    fs::write(
        own.join("src/main.aivl"),
        program.trim_end().to_owned() + "\n",
    )
    .unwrap();
    assert!(kit(&own, &["check"]).starts_with("OK · 1 module · 2 functions"));
    // So are the equations of this one, from the first to the last.
    let html = kit(root, &["teach", "--html"]);
    let program = html.split_once("and after.\n").unwrap().1.split_once("An element").unwrap().0;
    let own = root.join("page");
    fs::create_dir_all(own.join("src")).unwrap();
    projects::modules(&own, &grants.replace("aiv/dict", "aiv/html"));
    fs::write(own.join("src/main.aivl"), program).unwrap();
    assert!(kit(&own, &["check"]).starts_with("OK · 1 module · 3 functions"));
    // Every function of the module is in the lesson.
    let context: serde_json::Value = serde_json::from_str(&kit(&own, &["context", "main", "--json"])).unwrap();
    for name in context["available"].as_object().unwrap().keys().filter_map(|name| name.strip_prefix("aiv/html.")) {
        assert!(html.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word == name), "{name}");
    }
    fs::write(
        app.join("src/main.aivl"),
        "main!Print = print(ready)\nready = greet(\"Ana\")\ngreet name String = name\n",
    )
    .unwrap();
    let card = kit(&app, &["teach", "main.main"]);
    assert!(
        card.contains("print(String)->String") && card.contains("ready->String"),
        "{card}"
    );
    assert!(!card.contains("ready()") && !card.contains('~'), "{card}");
    assert!(card.contains("f\"$0 $1:d\""), "{card}");
    let full = kit(&app, &["teach", "main.main", "--reference"]);
    assert!(
        full.starts_with("# Aiv · Kit") && full.contains("print(String)->String"),
        "{full}"
    );
    let functions = kit(&app, &["discover", "main.main", "--all"]);
    assert!(functions.contains("ready->String"), "{functions}");
    assert!(
        functions.contains("print(String)->String!Print"),
        "{functions}"
    );
    projects::fill(&app, "modules/main", &["exports+=greet"]);
    let card = kit(&app, &["teach", "main.greet"]);
    assert!(card.contains("greet name String->String"), "{card}");
    assert!(card.contains("f\"$0 $1:d\""), "{card}");
}
