//! Exercise generation, checking and packaging without any database or socket.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const CANARY: &str = "never-copy-an-operator-setting";

mod projects;

fn run(dir: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("AIV_TASKS_KEY", CANARY)
        .env("AIV_RECORDS_KEY", CANARY)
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
        "main key next Task prior =",
        "main key String next Task prior Result(Task,Nil) =",
    );
    assert_ne!(explicit, source);
    for (name, encoder) in [
        ("o200k_base", tiktoken_rs::o200k_base_singleton()),
        ("cl100k_base", tiktoken_rs::cl100k_base_singleton()),
    ] {
        let generate = encoder.encode_ordinary("aivk new workshop --web\n").len();
        let start = encoder.encode_ordinary("aivk dev workshop\n").len();
        let generated = encoder.encode_ordinary(&source).len();
        let annotated = encoder.encode_ordinary(&explicit).len();
        println!("{name} new={generate} dev={start} explicit={annotated} generated={generated}");
        assert_eq!((generate, start, annotated, generated), (8, 6, 232, 226));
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
    // Who sees what is a contract, and the starter fills its forms. The rule is main of the
    // module with the name of the record, so nothing says where the service starts.
    for key in ["entry", "access", "web"] {
        assert!(!config.contains_key(key), "{key}");
    }
    assert_eq!(
        projects::forms(&app),
        [
            "access/task",
            "modules/domain",
            "modules/task",
            "queries/estimate",
            "web/tasks"
        ]
    );
    let reads = projects::listing(&app, "queries/estimate");
    assert!(reads.contains("\nreads=effort, status\n"), "{reads}");
    assert!(
        !fs::read_to_string(app.join("src/domain.aivl"))
            .unwrap()
            .contains("Summary")
    );
    assert_eq!(fs::read_dir(&app).unwrap().count(), 8);
    assert_eq!(fs::read_dir(app.join("src")).unwrap().count(), 2);
    for file in [
        "aiv.toml",
        "src/domain.aivl",
        "src/task.aivl",
        ".gitattributes",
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
fn web_starter_requires_a_new_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(run(root, &["new", "missing/app", "--web"], false).contains("IO02"));
    assert!(!root.join("missing").exists());
    fs::create_dir(root.join("empty")).unwrap();
    assert!(run(root, &["new", "empty", "--web"], false).contains("IO02"));
    assert_eq!(fs::read_dir(root.join("empty")).unwrap().count(), 0);
    run(root, &["new", "app", "--web"], true);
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
fn an_old_page_cannot_become_a_json_service_by_accident() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(run(root, &["new", "old", "--ui"], false).contains("--ui"));
    assert!(!root.join("old").exists());
    run(root, &["new", "app", "--web"], true);
    let app = root.join("app");
    let report = inspect(&app, "--json");
    assert!(report["web"].get("ui").is_none());
    let api = inspect(&app, "--web");
    assert!(api.get("x-aiv-ui").is_none());
    assert!(api["paths"].as_object().unwrap().keys().all(|route| !route.contains("/ui")));

    let manifest = app.join("aiv.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    for section in ["[ui]", "[web.ui]"] {
        fs::write(&manifest, format!("{original}\n{section}\ncompatibility = 'modern'\n")).unwrap();
        let refusal = run(&app, &["check"], false);
        assert!(refusal.contains("A000") && refusal.contains("cannot serve UI pages"), "{refusal}");
    }
    fs::write(&manifest, original).unwrap();
    let pages = app.join("contracts/pages");
    fs::create_dir(&pages).unwrap();
    fs::write(pages.join("tasks.aivf"), b"legacy input").unwrap();
    for command in [&["check"][..], &["inspect", "--web"], &["build"]] {
        let refusal = run(&app, command, false);
        assert!(refusal.contains("U000") && refusal.contains("contracts/pages"), "{refusal}");
    }
    assert!(!app.join("build/task.escript").exists());
    assert_eq!(fs::read(pages.join("tasks.aivf")).unwrap(), b"legacy input");
}

#[test]
fn record_starter_installs_checked_sources_and_one_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run(root, &["new", "app", "--web", "--records"], false);
    assert!(!root.join("app").exists());
    let message = run(root, &["new", "app", "--records"], true);
    assert!(message.ends_with("aivk teach --syntax --library --records\n"), "{message}");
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
