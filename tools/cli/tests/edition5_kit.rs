//! Offline checks for opt-in project templates, project-aware cards and discovery.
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
fn every_starter_preserves_its_authority_and_domain_across_editions() {
    for flag in ["--web", "--records", "--ui"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        kit(root, &["new", "default", flag]);
        kit(root, &["new", "candidate", flag, "--edition", "5"]);
        let original = root.join("default");
        let candidate = root.join("candidate");
        let config = fs::read_to_string(original.join("aiv.toml")).unwrap();
        assert!(config.contains("edition = 4"));
        assert_eq!(
            fs::read_to_string(candidate.join("aiv.toml")).unwrap(),
            config.replacen("edition = 4", "edition = 5", 1)
        );
        // The spelling differs. The types, their fields and their order do not.
        let domain = |root: &std::path::Path| {
            let source = fs::read_to_string(root.join("src/domain.aivl")).unwrap();
            let words = source.split(|c: char| !c.is_alphanumeric() && c != '_');
            let mut words: Vec<_> = words
                .filter(|word| !matches!(*word, "" | "pub" | "type"))
                .map(str::to_owned)
                .collect();
            words.dedup();
            words
        };
        assert_eq!(domain(&original), domain(&candidate));
        assert_eq!(
            kit(&original, &["check", "--json"]),
            kit(&candidate, &["check", "--json"])
        );
        assert!(!candidate.join("build").exists());
    }
}

#[test]
fn topic_examples_remain_complete_worker_modules_in_each_edition() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("src")).unwrap();
    for edition in [4, 5] {
        fs::write(root.join("aiv.toml"), format!("edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n")).unwrap();
        for sample in ["--array", "--batch", "--worker"] {
            let mut args = vec!["teach", sample];
            if edition == 5 {
                args.push("--edition5");
            }
            fs::write(root.join("src/main.aivl"), kit(root, &args)).unwrap();
            kit(root, &["check", "--json"]);
        }
    }
}

#[test]
fn lessons_and_discovery_use_the_checked_edition() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    assert!(kit(root, &["teach", "--edition5"]).contains("size n Int"));
    assert!(kit(root, &["single", "--help"]).contains("teach --edition5"));
    assert!(kit(root, &["teach", "--edition5", "--bind"]).contains("let s = \"Aiv\" |> print"));
    assert!(kit(root, &["teach", "--edition5", "--pipe"]).contains("sum label print"));
    let lessons = kit(
        root,
        &[
            "teach",
            "--parameter",
            "--effect",
            "--edition5",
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
        "edition=5",
        "--web --edition 5",
        "raw |> json.items sum(0)",
    ] {
        assert!(lessons.contains(expected), "{lessons}");
    }
    for old in [
        "x:String",
        "~p(s)",
        "privacy.deny()",
        "edition=4",
        "next:domain.Item",
    ] {
        assert!(!lessons.contains(old), "{lessons}");
    }
    kit(root, &["new", "app", "--edition", "5"]);
    let app = root.join("app");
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
        full.contains("Aiv edition 5") && full.contains("print(String)->String"),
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
