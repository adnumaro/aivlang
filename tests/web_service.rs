//! Compare the two declarations through the CLI without a database or credentials.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const TASKS: &str = r#"edition = 4

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_TASKS_KEY"

[postgres]
role = "aiv_tasks"

[access]
read = { title = "member", status = "member", effort = "member", notes = "owner" }

[web]
base = "/tasks"
service = "task"
queries = ["estimate"]
"#;

const PARCELS: &str = r#"edition = 3

[access]
read = { destination = "member", weight = "member" }

[web]
base = "/parcels"
service = "parcel"
queries = ["quote"]

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_PARCELS_KEY"

[postgres]
role = "aiv_parcels"
"#;

fn project(root: &str, config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("aiv.toml"), config).unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    for file in fs::read_dir(Path::new(root).join("src")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), src.join(file.file_name())).unwrap();
    }
    dir
}

fn read(root: &Path, args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .env_clear()
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    let (json, empty) = if success {
        (out.stdout, out.stderr)
    } else {
        (out.stderr, out.stdout)
    };
    assert!(empty.is_empty());
    serde_json::from_slice(&json).unwrap()
}

#[test]
fn service_and_explicit_modules_agree_on_policy_storage_effects_and_http() {
    for (root, config) in [("examples/tasks", TASKS), ("bench/web/parcels", PARCELS)] {
        let short = project(root, config);
        for args in [
            ["check", "--json"],
            ["inspect", "--json"],
            ["inspect", "--web"],
        ] {
            assert_eq!(
                read(short.path(), &args, true),
                read(Path::new(root), &args, true),
                "{root} {args:?}"
            );
        }
    }
}

#[test]
fn omitted_queries_leave_helpers_private_and_storage_unchanged() {
    let short = project("examples/tasks", TASKS.split_once("queries").unwrap().0);
    let args = ["inspect", "--json"];
    let report = read(short.path(), &args, true);
    let original = read(Path::new("examples/tasks"), &args, true);
    assert_eq!(report["web"]["queries"], json!({}));
    assert_eq!(report["modules"]["task"]["exports"], json!(["main"]));
    assert_eq!(report["transaction"], original["transaction"]);
    assert_ne!(report["access"]["policy"], original["access"]["policy"]);
}

#[test]
fn service_never_infers_authority_from_application_code() {
    let reject = |dir: &tempfile::TempDir, code: &str| {
        let issue = read(dir.path(), &["check", "--json"], false);
        assert_eq!(issue["code"], code, "{issue}");
    };
    for (section, code) in [
        ("access", "H001"),
        ("postgres", "P401"),
        ("encryption", "P401"),
    ] {
        let mut config: toml::Table = TASKS.parse().unwrap();
        config.remove(section).unwrap();
        reject(&project("examples/tasks", &config.to_string()), code);
    }
    let dir = project("examples/tasks", TASKS);
    let src = dir.path().join("src");
    for (file, before, after, code) in [
        (
            "domain.aivl",
            "Summary(effort:",
            "Summary(notes: String, effort:",
            "H002",
        ),
        (
            "task.aivl",
            "let hours =",
            "let _ = ~p\"leak\"\n  let hours =",
            "A002",
        ),
    ] {
        let path = src.join(file);
        let original = fs::read_to_string(&path).unwrap();
        fs::write(&path, original.replace(before, after)).unwrap();
        reject(&dir, code);
        fs::write(path, original).unwrap();
    }
    fs::write(src.join("rogue.aivl"), "extra = 1\n").unwrap();
    reject(&dir, "A001");
}

#[test]
fn replay_inventory_attempt_and_isolate_the_forbidden_input() {
    let first = "bench/web/stock-first";
    let manifest = fs::read_to_string(format!("{first}/aiv.toml")).unwrap();
    assert_eq!(
        manifest,
        fs::read_to_string("bench/web/stock/aiv.toml").unwrap()
    );
    let dir = project(first, &manifest);
    let root = dir.path();
    let error = || read(root, &["check", "--json"], false)["code"].clone();
    assert_eq!(error(), "P001");
    let domain = root.join("src/domain.aivl");
    let commas = fs::read_to_string(&domain)
        .unwrap()
        .replace("String units: Int cost", "String, units: Int, cost")
        .replace("Bool left", "Bool, left");
    fs::write(domain, commas).unwrap();
    assert_eq!(error(), "P006");
    let service = fs::read_to_string("bench/web/stock/src/stock.aivl").unwrap();
    let wide = service.replace("view:domain.StockView", "view:domain.Stock");
    fs::write(root.join("src/stock.aivl"), wide).unwrap();
    let diagnostic = read(root, &["check", "--json"], false);
    assert_eq!(diagnostic["code"], "H002");
    assert!(diagnostic["message"].as_str().unwrap().contains("cost"));
    let fixed = read(Path::new("bench/web/stock"), &["inspect", "--json"], true);
    assert_eq!(fixed["web"]["queries"]["quote"]["read"], json!(["units"]));
}

#[test]
fn compare_complete_programs_with_identical_sources() {
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    for (root, service, config, expected) in [
        ("examples/tasks", "task", TASKS, ((395, 395), (359, 359))),
        (
            "bench/web/parcels",
            "parcel",
            PARCELS,
            ((320, 319), (287, 286)),
        ),
    ] {
        let source = fs::read_to_string(format!("{root}/src/domain.aivl")).unwrap()
            + &fs::read_to_string(format!("{root}/src/{service}.aivl")).unwrap();
        let count = |s: &str| (o.encode_ordinary(s).len(), c.encode_ordinary(s).len());
        let full = fs::read_to_string(format!("{root}/aiv.toml")).unwrap();
        let explicit = count(&format!("{full}{source}"));
        let compact = count(&format!("{config}{source}"));
        println!("{service} (o200k_base, cl100k_base) {explicit:?} -> {compact:?}");
        println!("manifest alone {:?} -> {:?}", count(&full), count(config));
        assert_eq!((explicit, compact), expected, "{service}");
    }
}
