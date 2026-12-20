//! Discover a necessary condition on the server's actor, never an authorization.
use serde_json::Value;
use std::{fs, process::Command};

const MANIFEST: &str = include_str!("../../../examples/records/aiv.toml");
const DOMAIN: &str = include_str!("../../../examples/records/src/domain.aivl");
const RULES: &str = include_str!("../../../examples/records/src/project.aivl");
const TASKS: &str = "/projects/{key}/tasks";

fn inspect(manifest: &str, domain: &str, rules: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    fs::write(src.join("domain.aivl"), domain).unwrap();
    fs::write(src.join("project.aivl"), rules).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(dir.path())
        .args(["inspect", "--web"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{rules}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn check_update(api: &Value, name: &str, expected: Option<&str>) {
    for path in [
        format!("{TASKS}/{{record}}/{name}"),
        format!("{TASKS}/{name}"),
    ] {
        let post = &api["paths"][&path]["post"];
        assert_eq!(post["x-aiv-write"], "editor", "{path}");
        let requirement = post.get("x-aiv-requires");
        match expected {
            Some(condition) => assert_eq!(requirement.unwrap(), condition, "{path}"),
            None => assert!(requirement.is_none(), "{path} advertised {requirement:?}"),
        }
    }
}

#[test]
fn record_writes_advertise_the_same_condition_for_one_item_and_a_batch() {
    let api = inspect(MANIFEST, DOMAIN, RULES);
    check_update(&api, "edit", Some("author"));
    check_update(&api, "approve", Some("other-actor"));
    let create = &api["paths"][TASKS]["post"];
    let read = &api["paths"][format!("{TASKS}/{{record}}")]["get"];
    assert_eq!(create["x-aiv-write"], "editor");
    assert_eq!(read["x-aiv-read"], "editor");
    assert!(create.get("x-aiv-requires").is_none());
    assert!(read.get("x-aiv-requires").is_none());
}

#[test]
fn reversed_context_operands_and_changed_rules_override_operation_names() {
    let rules = RULES
        .replace("ctx.actor == ctx.author", "ctx.author != ctx.actor")
        .replace("ctx.actor != ctx.author", "ctx.author == ctx.actor")
        .replace("ctx", "origin");
    let api = inspect(MANIFEST, DOMAIN, &rules);
    check_update(&api, "edit", Some("other-actor"));
    check_update(&api, "approve", Some("author"));
}

#[test]
fn an_alternative_success_path_removes_the_requirement() {
    let rules = RULES
        .replace(
            "ctx.actor == ctx.author",
            "(ctx.actor == ctx.author || input.title == \"open\")",
        )
        .replace(
            "  open(project, ctx.now) && ctx.actor !=",
            "  input.confirm && old.approved -> Ok(old)\n  open(project, ctx.now) && ctx.actor !=",
        );
    let api = inspect(MANIFEST, DOMAIN, &rules);
    check_update(&api, "edit", None);
    check_update(&api, "approve", None);
}

#[test]
fn reading_both_context_fields_is_insufficient() {
    let rules = RULES
        .replace(
            "ctx.actor == ctx.author",
            "ctx.actor != \"\" && ctx.author != \"\"",
        )
        .replace(
            "ctx.actor != ctx.author",
            "ctx.actor == old.title && ctx.author != \"\"",
        );
    let api = inspect(MANIFEST, DOMAIN, &rules);
    check_update(&api, "edit", None);
    check_update(&api, "approve", None);
}

#[test]
fn a_client_record_of_the_same_nominal_type_is_not_the_host_context() {
    let domain = DOMAIN.replace(
        "Title(title: String)",
        "Title(title: String, claim: Review)",
    );
    let rules = RULES.replace(
        "ctx.actor == ctx.author",
        "input.claim.actor == input.claim.author",
    );
    let api = inspect(MANIFEST, &domain, &rules);
    check_update(&api, "edit", None);
    check_update(&api, "approve", Some("other-actor"));
}
