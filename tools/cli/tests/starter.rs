//! Exercise generation, checking and packaging without any database or socket.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const CANARY: &str = "never-copy-an-operator-setting";

fn run(dir: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("AIV_TASKS_KEY", CANARY)
        .env("AIV_RECORDS_KEY", CANARY)
        .env("AIV_EDITORIAL_KEY", CANARY)
        .env("AIV_DATABASE_URL", CANARY)
        .env("AIV_ADMIN_DATABASE_URL", CANARY)
        .env("AIV_IDENTITY_FILE", CANARY)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?} {out:?}");
    let (main, other) = if success {
        (out.stdout, out.stderr)
    } else {
        (out.stderr, out.stdout)
    };
    assert!(other.is_empty(), "{args:?} {other:?}");
    let text = String::from_utf8(main).unwrap();
    assert!(!text.contains(CANARY));
    text
}

fn inspect(root: &Path, flag: &str) -> Value {
    serde_json::from_str(&run(root, &["inspect", flag], true)).unwrap()
}

#[test]
#[cfg(feature = "server")]
fn dev_rejects_an_unguarded_project_before_provisioning() {
    let dir = tempfile::tempdir().unwrap();
    run(dir.path(), &["new", "console"], true);
    assert!(run(dir.path(), &["dev", "console"], false).contains("P425"));
    assert!(!dir.path().join("console/build").exists());
}

#[test]
fn count_the_request_separately_from_the_generated_program() {
    let dir = tempfile::tempdir().unwrap();
    run(dir.path(), &["new", "workshop", "--web"], true);
    let source = ["aiv.toml", "src/domain.aivl", "src/task.aivl"]
        .map(|name| fs::read_to_string(dir.path().join("workshop").join(name)).unwrap())
        .concat();
    let explicit = source.replace(
        "main key next:domain.Task prior =",
        "main key:String next:domain.Task prior:Result(domain.Task,Nil) =",
    );
    for (name, encoder) in [
        ("o200k_base", tiktoken_rs::o200k_base_singleton()),
        ("cl100k_base", tiktoken_rs::cl100k_base_singleton()),
    ] {
        let generate = encoder.encode_ordinary("aivk new workshop --web\n").len();
        let start = encoder.encode_ordinary("aivk dev workshop\n").len();
        let generated = encoder.encode_ordinary(&source).len();
        let annotated = encoder.encode_ordinary(&explicit).len();
        println!("{name} new={generate} dev={start} explicit={annotated} generated={generated}");
        assert_eq!((generate, start, annotated, generated), (8, 6, 326, 318));
    }
}

#[test]
fn web_starter_is_a_checked_two_module_application() {
    let dir = tempfile::tempdir().unwrap();
    let name = "my app";
    run(dir.path(), &["new", name, "--web"], true);
    let app = dir.path().join(name);
    let manifest = fs::read_to_string(app.join("aiv.toml")).unwrap();
    let config = manifest.parse::<toml::Table>().unwrap();
    assert_eq!(config["edition"].as_integer(), Some(4));
    assert!(!config.contains_key("entry") && !config.contains_key("modules"));
    assert_eq!(config["web"]["service"].as_str(), Some("task"));
    assert_eq!(
        json!(config["web"]["queries"]["estimate"]),
        json!(["effort", "status"])
    );
    assert!(
        !fs::read_to_string(app.join("src/domain.aivl"))
            .unwrap()
            .contains("Summary")
    );
    assert_eq!(fs::read_dir(&app).unwrap().count(), 6);
    assert_eq!(fs::read_dir(app.join("src")).unwrap().count(), 2);
    for file in [
        "aiv.toml",
        "src/domain.aivl",
        "src/task.aivl",
        ".gitignore",
        "AGENTS.md",
        "CLAUDE.md",
        "GEMINI.md",
    ] {
        assert!(!fs::read_to_string(app.join(file)).unwrap().contains(CANARY));
    }
    let check: Value = serde_json::from_str(&run(&app, &["check", "--json"], true)).unwrap();
    assert_eq!(check, json!({"ok":true,"entry":"task","modules":2}));
    let reference = Path::new("../../examples/tasks");
    let report = inspect(&app, "--json");
    assert_eq!(report, inspect(reference, "--json"));
    assert_eq!(report["web"]["transport"], "loopback");
    assert_eq!(report["web"]["authentication"], "bearer");
    assert_eq!(report["access"]["read"]["notes"], "owner");
    assert_eq!(report["access"]["sql_plaintext"], json!([]));
    assert_eq!(report["access"]["write"], "owner");
    assert_eq!(
        report["web"]["queries"]["estimate"]["read"],
        json!(["effort", "status"])
    );
    assert_eq!(inspect(&app, "--web"), inspect(reference, "--web"));

    #[cfg(feature = "server")]
    {
        run(&app, &["build"], true);
        let executable = fs::read(app.join("build/task.escript")).unwrap();
        assert!(executable.starts_with(b"#!"));
        assert!(
            !executable
                .windows(CANARY.len())
                .any(|s| s == CANARY.as_bytes())
        );
    }
}

#[test]
fn web_starter_requires_edition_four_and_a_new_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for edition in ["1", "2", "3"] {
        let err = run(root, &["new", "app", "--web", "--edition", edition], false);
        assert!(err.contains("edition 4"));
        assert!(!root.join("app").exists());
    }
    assert!(run(root, &["new", "missing/app", "--web"], false).contains("IO02"));
    assert!(!root.join("missing").exists());
    fs::create_dir(root.join("empty")).unwrap();
    assert!(run(root, &["new", "empty", "--web"], false).contains("IO02"));
    assert_eq!(fs::read_dir(root.join("empty")).unwrap().count(), 0);
    run(root, &["new", "app", "--web", "--edition", "4"], true);
    let source = root.join("app/src/task.aivl");
    fs::write(&source, "my changes").unwrap();
    assert!(run(root, &["new", "app", "--web"], false).contains("IO02"));
    assert_eq!(fs::read_to_string(source).unwrap(), "my changes");
}

#[cfg(unix)]
#[test]
fn web_starter_refuses_symlinks_even_if_the_target_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::os::unix::fs::symlink("target", root.join("app")).unwrap();
    assert!(run(root, &["new", "app", "--web"], false).contains("IO02"));
    assert!(!root.join("target").exists());
    fs::create_dir(root.join("target")).unwrap();
    assert!(run(root, &["new", "app", "--web"], false).contains("IO02"));
    assert_eq!(fs::read_dir(root.join("target")).unwrap().count(), 0);
}

#[test]
fn ui_starter_matches_the_editor_and_needs_no_optional_packages() {
    let dir = tempfile::tempdir().unwrap();
    run(dir.path(), &["new", "page editor", "--ui"], true);
    let app = dir.path().join("page editor");
    let reference = Path::new("../../examples/editor");
    let sources = [
        "aiv.toml",
        "src/domain.aivl",
        "src/page.aivl",
        "src/screen.aivl",
    ];
    for file in sources {
        let contents = fs::read_to_string(app.join(file)).unwrap();
        assert_eq!(contents, fs::read_to_string(reference.join(file)).unwrap());
        assert!(!contents.contains(CANARY));
    }
    let common = [".gitignore", "AGENTS.md", "CLAUDE.md", "GEMINI.md"];
    for file in common {
        assert!(!fs::read_to_string(app.join(file)).unwrap().contains(CANARY));
    }
    // The Kit provides aiv/ui. The starter needs no local copy or deployment inputs.
    assert_eq!(fs::read_dir(&app).unwrap().count(), common.len() + 2);
    assert_eq!(
        fs::read_dir(app.join("src")).unwrap().count(),
        sources.len() - 1
    );
    let report = inspect(&app, "--json");
    assert_eq!(report, inspect(reference, "--json"));
    let ui = &report["web"]["ui"];
    assert_eq!(ui["path"], "/pages/{key}/ui");
    assert_eq!(ui["transport"], "https");
    assert_eq!(ui["authentication"], "cookie");
    assert_eq!(ui["postgres"], "embedded");
    assert_eq!(ui["fields"], json!(["body", "stage", "title"]));
    assert_eq!(ui["inputs"], json!(["body", "stage", "title"]));
    assert_eq!(ui["multiline"], json!(["body"]));
    assert_eq!(ui["writers"], json!(["owner", "editor"]));
    assert_eq!(ui["merge_window"], 16);
    assert_eq!(ui["live"]["script"], "/pages/ui/live.mjs");
    assert_eq!(ui["live"]["stream"], "text/event-stream");
    assert_eq!(ui["live"]["draft_scope"], "session-tab");
    assert_eq!(report["access"]["read"]["notes"], "owner");
    assert_eq!(report["access"]["sql_plaintext"], json!([]));
    assert_eq!(&inspect(&app, "--web")["x-aiv-ui"], ui);
    let plan: Value = serde_json::from_str(&run(&app, &["prepare", "--plan"], true)).unwrap();
    assert_eq!(
        plan,
        json!({"ok":true,"plan":true,"kit":"server","required":[],"installed":[]})
    );
}

#[test]
fn ui_compatibility_is_closed_and_only_changes_presentation() {
    let dir = tempfile::tempdir().unwrap();
    run(dir.path(), &["new", "editor", "--ui"], true);
    let root = dir.path().join("editor");
    let manifest = root.join("aiv.toml");
    let config = fs::read_to_string(&manifest).unwrap();
    let set = |value: &str| {
        fs::write(&manifest, format!("{config}\ncompatibility = {value}\n")).unwrap();
    };
    let mut report = inspect(&root, "--json");
    assert_eq!(report["web"]["ui"]["compatibility"], "baseline");
    set("\"baseline\"");
    assert_eq!(inspect(&root, "--json"), report);
    set("\"modern\"");
    report["web"]["ui"]["compatibility"] = json!("modern");
    assert_eq!(inspect(&root, "--json"), report);
    assert_eq!(inspect(&root, "--web")["x-aiv-ui"], report["web"]["ui"]);
    for bad in [
        "true",
        "[]",
        "{modern = {}}",
        "'Modern'",
        &format!("'{CANARY}'"),
    ] {
        set(bad);
        let error = run(&root, &["check"], false);
        assert!(error.starts_with("A000") && error.contains("compatibility"));
        assert!(error.contains("baseline") && error.contains("modern"));
    }
}

#[test]
fn ui_starter_requires_one_profile_edition_four_and_a_new_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for other in ["--web", "--records"] {
        for flags in [["--ui", other], [other, "--ui"]] {
            run(root, &["new", "app", flags[0], flags[1]], false);
            assert!(!root.join("app").exists());
        }
    }
    for edition in ["1", "2", "3"] {
        let err = run(root, &["new", "app", "--ui", "--edition", edition], false);
        assert!(err.contains("edition 4"));
        assert!(!root.join("app").exists());
    }
    run(root, &["new", "app", "--ui", "--edition", "4"], true);
    let screen = root.join("app/src/screen.aivl");
    fs::write(&screen, "local edits").unwrap();
    assert!(run(root, &["new", "app", "--ui"], false).contains("IO02"));
    assert_eq!(fs::read_to_string(screen).unwrap(), "local edits");
}

#[test]
fn record_starter_installs_checked_sources_and_one_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for flags in [
        &["--web", "--records"][..],
        &["--records", "--edition", "3"][..],
    ] {
        let mut args = vec!["new", "app"];
        args.extend_from_slice(flags);
        run(root, &args, false);
        assert!(!root.join("app").exists());
    }
    let message = run(root, &["new", "app", "--records"], true);
    assert!(message.contains("aivk teach --records=context"));
    let app = root.join("app");
    let reference = Path::new("../../examples/records").canonicalize().unwrap();
    let mut source = String::new();
    for file in ["aiv.toml", "src/domain.aivl", "src/project.aivl"] {
        let text = fs::read_to_string(app.join(file)).unwrap();
        assert_eq!(text, fs::read_to_string(reference.join(file)).unwrap());
        source.push_str(&text);
    }
    assert_eq!(inspect(&app, "--web"), inspect(&reference, "--web"));
    assert_eq!(
        inspect(&app, "--json")["access"]["policy"],
        inspect(&reference, "--json")["access"]["policy"]
    );
    assert!(!source.contains(CANARY));
    assert!(app.join("AGENTS.md").is_file());
    assert!(run(root, &["new", "app", "--records"], false).contains("IO02"));
    for (name, encoder) in [
        ("o200k_base", tiktoken_rs::o200k_base_singleton()),
        ("cl100k_base", tiktoken_rs::cl100k_base_singleton()),
    ] {
        let create = encoder.encode_ordinary("aivk new app --records\n").len();
        let launch = encoder.encode_ordinary("aivk dev app\n").len();
        let template = encoder.encode_ordinary(&source).len();
        println!("{name} records new={create} dev={launch} generated={template}");
    }
}
