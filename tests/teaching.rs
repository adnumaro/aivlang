//! Verify the instructions an author receives from the installed compiler.
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn success(root: &Path, args: &[&str]) -> String {
    let out = run(root, args);
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn teaching(root: &Path, args: &[&str], operation: Option<&str>) -> String {
    let text = success(root, args);
    let result: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        result.get("operation").unwrap(),
        &serde_json::json!(operation)
    );
    assert!(result.get("source").is_none());
    result["markdown"].as_str().unwrap().to_string()
}

fn rejected(root: &Path, args: &[&str], code: &str) -> Value {
    let out = run(root, args);
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert_eq!(error["code"], code, "{error}");
    error
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=2\nentry='app'\n[modules.app]\nexports=['main']\nimports=['aiv/dict','aiv/console']\ngrants=['Print']\n",
    )
    .unwrap();
    fs::write(root.join("src/app.aivl"), source).unwrap();
    dir
}

#[test]
fn introduction_is_available_without_a_project_and_its_example_checks() {
    let dir = tempfile::tempdir().unwrap();
    let intro = success(dir.path(), &["teach"]);
    assert_eq!(teaching(dir.path(), &["teach", "--json"], None), intro);
    assert!(intro.contains(env!("CARGO_PKG_VERSION")));
    let sample = intro
        .split_once("```aiv\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    success(dir.path(), &["new", "sample"]);
    fs::write(dir.path().join("sample/src/main.aivl"), sample).unwrap();
    success(dir.path(), &["check", "sample", "--json"]);
}

#[test]
fn one_diagnostic_can_be_explained_without_reading_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let help = teaching(dir.path(), &["teach", "--error", "C003", "--json"], None);
    assert!(
        help.contains("C003") && help.contains("return type"),
        "{help}"
    );
    rejected(dir.path(), &["teach", "--error", "X999", "--json"], "C001");
}

#[test]
fn new_installs_one_bootstrap_and_leaves_existing_instructions_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bootstrap = success(root, &["teach", "--bootstrap"]);
    assert!(bootstrap.contains("aivk teach"));
    assert!(bootstrap.contains("aivk fill"));
    assert!(fs::read_dir(root).unwrap().next().is_none());
    success(root, &["new", "sample"]);
    let app = root.join("sample");
    let agents = app.join("AGENTS.md");
    assert_eq!(fs::read_to_string(&agents).unwrap(), bootstrap);
    for name in ["CLAUDE.md", "GEMINI.md"] {
        assert_eq!(fs::read_to_string(app.join(name)).unwrap(), "@AGENTS.md\n");
    }
    success(&app, &["teach", "main.main"]);
    fs::write(&agents, "Owner instructions").unwrap();
    let out = run(root, &["new", "sample"]);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(agents).unwrap(), "Owner instructions");
}

#[test]
fn intent_card_respects_the_operation_allowlist() {
    let op = "narrative/publish.run";
    let root = Path::new("examples/intent");
    let card = teaching(root, &["teach", op, "--json"], Some(op));
    assert!(
        card.contains("pub command run(request: chapters.Request)"),
        "{card}"
    );
    assert!(card.contains("aiv/once/chapters.commit fn("), "{card}");
    assert!(card.contains("Write<chapters>"), "{card}");
    assert!(card.contains("braces"), "{card}");
    for hidden in [
        ".stage",
        ".confirm",
        ".request",
        "chapters.commit(request)",
        "The Threshold",
    ] {
        assert!(!card.contains(hidden), "{card}");
    }
}

#[test]
fn aiv_card_excludes_comments_body_and_private_helpers() {
    let source = "// project_note\npub pure main( // header_note\n) -> Int { secret() }\npure secret() -> Int { 97931 }\n";
    let dir = project(source);
    let root = dir.path();
    let card = teaching(root, &["teach", "app.main", "--json"], Some("app.main"));
    assert!(
        card.contains("pub pure main(") && card.contains("-> Int"),
        "{card}"
    );
    assert!(card.contains("Parentheses can group expressions"), "{card}");
    for hidden in ["project_note", "header_note", "secret", "97931"] {
        assert!(!card.contains(hidden), "{card}");
    }
    rejected(root, &["teach", "app.secret", "--json"], "C002");
    assert_eq!(
        fs::read_to_string(root.join("src/app.aivl")).unwrap(),
        source
    );
}

#[test]
fn aiv_card_rejects_an_inferred_return_type() {
    let dir = project("pub pure main() { 97931 }");
    let err = rejected(dir.path(), &["teach", "app.main", "--json"], "C003");
    assert_eq!(err["file"], "src/app.aivl");
    assert!(!err.to_string().contains("97931"));
}

#[test]
fn body_card_omits_unused_permissions_and_filters_calls_by_effects() {
    let dir = project("import aiv/console\npub pure main() -> Int { 0 }");
    let card = success(dir.path(), &["teach", "app.main"]);
    assert!(!card.contains("aiv/dict."), "{card}");
    assert!(!card.contains("aiv/console."), "{card}");
}

#[test]
fn command_card_distinguishes_declared_effects_from_reachable_effects() {
    let dir = project("pub command main() -> Int ! {Print} { 0 }");
    let card = success(dir.path(), &["teach", "app.main"]);
    assert!(card.contains("Effects: Print"), "{card}");
    assert!(card.contains("Reachable: (none)"), "{card}");

    let active = project("pub command main() -> Int ! {Print} { echo 7 }");
    let card = success(active.path(), &["teach", "app.main"]);
    assert!(card.contains("Effects: Print"), "{card}");
    assert!(!card.contains("Reachable: (none)"), "{card}");
}

#[test]
fn cards_name_the_call_as_imported_including_a_discarded_module_alias() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"),"entry='app'\n[modules.app]\nexports=['main']\nimports=['other']\n[modules.other]\nexports=['value','extra']").unwrap();
    fs::write(
        root.join("src/other.aivl"),
        "pub pure value(n: Int) -> Int { n }\npub pure extra() -> Int { 2 }",
    )
    .unwrap();
    for (imports, call) in [
        ("import other.{value as chosen} as _", "chosen"),
        ("import other as dep", "dep.value"),
    ] {
        fs::write(
            root.join("src/app.aivl"),
            format!("{imports}\npub pure main() -> Int {{ {call}(1) }}"),
        )
        .unwrap();
        let card = success(root, &["teach", "app.main"]);
        assert!(
            card.contains(&format!("other.value fn(Int) -> Int as {call}")),
            "{card}"
        );
        if call == "chosen" {
            assert!(!card.contains("other.extra"), "{card}");
        }
    }
}

#[test]
fn worker_lesson_uses_the_checked_json_surface() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = success(root, &["teach", "--worker"]);
    assert!(card.contains("json.has(v,k)"));
    assert_eq!(teaching(root, &["teach", "--worker", "--json"], None), card);
    let code = card
        .split_once('\n')
        .unwrap()
        .1
        .split_once("Follow these shapes")
        .unwrap()
        .0;
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.aivl"), code).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=3\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n",
    )
    .unwrap();
    success(root, &["check", "--json"]);
    let local = success(root, &["teach", "main.main"]);
    assert!(local.contains("json.has(v,k)"));
    assert!(!local.contains("aiv/clock"));
}

#[test]
fn missing_fallback_includes_a_local_repair_in_the_diagnostic() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(root, &["new", "sample"]);
    fs::write(
        root.join("sample/src/main.aivl"),
        "main = cost(4)\ncost n = n > 0 -> 1\n",
    )
    .unwrap();
    let out = run(root, &["check", "--json", "sample"]);
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(report["code"], "P003");
    assert!(report["hint"].as_str().unwrap().contains("_ -> result"));
}

#[test]
fn json_hints_distinguish_field_types_from_container_types() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=3\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n",
    )
    .unwrap();
    for (body, expected) in [
        (
            "main v = json.obj([#(\"ok\",json.bool(True))])",
            "json.flag",
        ),
        ("main v = json.num(json.size(json.items(v)))", "xs == []"),
    ] {
        fs::write(root.join("src/main.aivl"), body).unwrap();
        let out = run(root, &["check", "--json"]);
        assert!(!out.status.success());
        let report: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(report["code"], "T001");
        assert!(
            report["hint"].as_str().unwrap_or("").contains(expected),
            "{report}"
        );
    }
}
