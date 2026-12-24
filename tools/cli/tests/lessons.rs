//! Offline checks for project-aware cards and discovery.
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
    fs::write(
        root.join("aiv.toml"),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n",
    )
    .unwrap();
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
    assert!(kit(root, &["teach", "--bind"]).contains("let s = \"Aiv\" |> print"));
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
    fs::write(own.join("aiv.toml"), grants).unwrap();
    fs::write(
        own.join("src/main.aivl"),
        program.trim_end().to_owned() + "\n",
    )
    .unwrap();
    assert!(kit(&own, &["check"]).starts_with("OK · 1 module · 2 functions"));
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
    let config = app.join("aiv.toml");
    let manifest = fs::read_to_string(&config)
        .unwrap()
        .replace("[\"main\"]", "[\"main\", \"greet\"]");
    fs::write(config, manifest).unwrap();
    let card = kit(&app, &["teach", "main.greet"]);
    assert!(card.contains("greet name String->String"), "{card}");
    assert!(card.contains("f\"$0 $1:d\""), "{card}");
}
