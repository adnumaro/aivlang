//! Resource boundaries through the CLI and the compiled BEAM program.
mod projects;
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const CLI: &str = env!("CARGO_BIN_EXE_aivk");

fn project(policy: &str, source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    projects::modules(&dir.path(), &format!("entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n{policy}\n"));
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    dir
}

fn report(dir: &TempDir, args: &[&str], expected_error: Option<&str>) -> Value {
    let out = Command::new(CLI)
        .current_dir(dir.path())
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(out.status.success(), expected_error.is_none(), "{out:?}");
    let data = if out.status.success() {
        &out.stdout
    } else {
        &out.stderr
    };
    let result: Value = serde_json::from_slice(data).unwrap_or_else(|_| panic!("{out:?}"));
    assert_eq!(result["ok"], expected_error.is_none(), "{result}");
    assert_eq!(result["code"].as_str(), expected_error, "{result}");
    result
}

#[test]
fn malformed_resource_names_are_rejected_before_module_generation() {
    for name in ["", "Chapters", "case", "two/parts", "*", "x>"] {
        for setting in [
            format!(r#"grants = ["Write<{name}>"]"#),
            format!(r#"imports = ["aiv/store/{name}"]"#),
        ] {
            // No form holds such a name.
            let dir = project("", "main = Nil");
            let text = format!("entry = 'main'\n[modules.main]\nexports = ['main']\n{setting}\n");
            match projects::tried(dir.path(), &text) {
                Err(refused) => assert_eq!(refused["code"], "U003", "{refused}"),
                // It could be the name of a module.
                Ok(()) => drop(report(&dir, &["check"], Some("A008"))),
            }
        }
    }
}

#[test]
fn a_contract_cannot_introduce_a_misspelled_store() {
    let dir = project(
        r#"grants = ["Write<chapters>"]"#,
        "main!Write<chatpers> = Nil",
    );
    let error = report(&dir, &["check"], Some("E206"));
    assert!(error["message"].as_str().unwrap().contains("chatpers"));
}

#[test]
fn a_scoped_query_needs_its_read_grant_and_cannot_access_the_adapter() {
    let source = r#"main!Read<chapters> = "42" |> chapters.key chapters.get"#;
    let policy = r#"grants = ["Read<chapters>"]"#;
    report(&project(policy, source), &["check"], None);
    let restricted = project(r#"imports = ["aiv/store/chapters"]"#, source);
    report(&restricted, &["check"], Some("E301"));
    let bypass = project(
        policy,
        r#"main = chapters.write("memberships", "42", "active")"#,
    );
    let error = report(&bypass, &["check"], Some("T001"));
    // What a store keeps to itself is not there for a program.
    let says = "aiv/store/chapters has no write. aivk context main --types prints what it has.";
    assert_eq!(error["message"], says);
}

#[test]
fn context_exposes_pure_accessors_and_only_authorized_store_operations() {
    let dir = project(
        r#"imports = ["aiv/store/memberships"]
grants = ["Read<chapters>"]
calls = []"#,
        r#"main = memberships.key("42")"#,
    );
    let data = report(&dir, &["context", "main"], None);
    let available = data["available"].as_object().unwrap();
    for store in ["chapters", "memberships"] {
        for op in ["key", "key_of", "value"] {
            assert_eq!(
                available[&format!("aiv/store/{store}.{op}")]["effects"],
                json!([])
            );
        }
        assert!(!available.contains_key(&format!("aiv/store/{store}.put")));
    }
    assert_eq!(
        available["aiv/store/chapters.get"]["effects"],
        json!(["Read<chapters>"])
    );
    assert!(!available.contains_key("aiv/store/memberships.get"));
    assert_eq!(available.len(), 7, "{available:?}");
}

#[test]
fn aliases_and_unscoped_grants_cannot_expand_authority() {
    let dir = project(
        r#"imports = ["aiv/store", "aiv/store/memberships"]
grants = ["Write", "Write<chapters>"]"#,
        r#"member = memberships.key("42")
main!Write<memberships> = memberships.put(member, "member")"#,
    );
    let error = report(&dir, &["check"], Some("E301"));
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("Write<memberships>")
    );
    assert_eq!(error["line"], 2);

    let dir = project(
        r#"imports = ["aiv/store"]
grants = ["Write<chapters>"]"#,
        r#"main!Write = store.put("42", "live")"#,
    );
    report(&dir, &["check"], Some("E301"));
}

#[test]
fn scoped_keys_and_receipts_are_nominal_and_receipts_are_opaque() {
    for body in [
        r#"chapters.put("42", "live")"#,
        r#"chapters.put(member, "live")"#,
        r#"member, "member" |> memberships.put chapters.value"#,
        r#"chapters.Receipt(chapters.key("42"), "live")"#,
    ] {
        let dir = project(
            r#"grants = ["Write<chapters>", "Write<memberships>"]"#,
            &format!(
                r#"member = memberships.key("42")
main!Write<chapters>,Write<memberships> = {body}"#
            ),
        );
        // Only the store builds a receipt.
        let code = if body.contains("Receipt(") { "T008" } else { "T001" };
        let error = report(&dir, &["check"], Some(code));
        assert_eq!(error["file"], "src/main.aivl", "{body}");
        assert_eq!(error["line"], 2, "{body}");
        if body.starts_with("chapters.put(member,") {
            let message = error["message"].as_str().unwrap();
            assert!(message.contains("chapters.Key") && message.contains("memberships.Key"));
        }
    }
}

#[test]
fn scoped_effect_propagates_through_delegation_without_granting_direct_access() {
    let policy = r#"imports = ["service", "aiv/store/memberships"]
calls = ["service.publish"]
[modules.service]
exports = ["publish"]
grants = ["Write<chapters>"]"#;
    for effect in ["Write<chapters>", "Write<memberships>", "Write"] {
        let dir = project(policy, &format!("main!{effect} = service.publish()"));
        fs::write(
            dir.path().join("src/service.aivl"),
            r#"publish!Write<chapters> = save()
save!Write<chapters> = "42" |> chapters.key chapters.put("live")"#,
        )
        .unwrap();
        if effect == "Write<chapters>" {
            let data = report(&dir, &["inspect"], None);
            assert_eq!(data["modules"]["main"]["grants"], json!([]));
            for name in ["main.main", "service.publish", "service.save"] {
                assert_eq!(data["effects"][name], json!([effect]));
            }
        } else {
            let error = report(&dir, &["check"], Some("E201"));
            let message = error["message"].as_str().unwrap();
            assert!(
                message.contains("Write<chapters>") && message.contains("service.publish"),
                "{message}"
            );
        }
    }
}

#[test]
fn beam_keeps_equal_ids_separate_and_returns_the_written_key_and_value() {
    let dir = project(
        r#"imports = ["aiv/store", "aiv/console"]
grants = ["Read", "Write", "Print", "Read<chapters>", "Write<chapters>", "Read<memberships>", "Write<memberships>"]"#,
        r#"main!Print,Read,Read<chapters>,Read<memberships>,Write,Write<chapters>,Write<memberships> =
  chapter = chapters.key("42")
  member = memberships.key("42")
  receipt = chapters.put(chapter, "live")
  _ = memberships.put(member, "active")
  _ = store.put("42", "legacy")
  _ = case chapters.get(chapter), memberships.get(member), store.get("42")
    Ok(a), Ok(b), Ok(c) -> print(a <> "|" <> b <> "|" <> c)
    _, _, _ -> print("missing")
  chapters.key_of(receipt) == chapter -> receipt |> chapters.value print
  _ -> print("wrong key")"#,
    );
    let output = Command::new(CLI)
        .arg("run")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"live|active|legacy\nlive\n");
}

const COMMIT_ONLY: &str = r#"imports = ["aiv/once/chapters"]
calls = ["aiv/once/chapters.commit"]"#;

#[test]
fn the_publisher_cannot_issue_or_retarget_a_request_even_through_an_alias() {
    // An equation states no result type. The comparison with a real commit gives publish one.
    let source = |publish: &str| {
        format!(
            "main = Nil\n{publish}\nagree req!Read<chapters>,Write<chapters> = publish(req) == chapters.commit(req)"
        )
    };
    let valid = source("publish req!Read<chapters>,Write<chapters> = chapters.commit(req)");
    report(&project(COMMIT_ONLY, &valid), &["check"], None);
    for (body, code) in [
        (
            r#" "43", 7, "other" |> chapters.request chapters.commit"#,
            "A010",
        ),
        (
            r#"
  _ = chapters.stage("43", 7, "other")
  chapters.commit(req)"#,
            "A010",
        ),
        (r#" chapters.commit(Request("43", 7, "other"))"#, "T008"),
        (r#" chapters.commit("43:7")"#, "T001"),
        (r#" Ok(Receipt(req, "other"))"#, "T008"),
        (r#" Ok("published")"#, "T001"),
        (
            r#" chapters.commit_once("chapters", "43", 7, "other")"#,
            "T001",
        ),
    ] {
        let publish = format!("publish req Request!Read<chapters>,Write<chapters> ={body}");
        let dir = project(COMMIT_ONLY, &source(&publish));
        let error = report(&dir, &["check"], Some(code));
        if code == "A010" {
            assert!(
                error["message"]
                    .as_str()
                    .unwrap()
                    .contains("aiv/once/chapters.commit")
            );
        }
    }
}

#[test]
fn conditional_stores_require_explicit_calls_and_exclude_raw_access() {
    for (policy, code) in [
        (
            r#"imports = ["aiv/once/chapters"]
calls = ["any"]"#,
            "A010",
        ),
        (
            r#"imports = ["aiv/once/chapters"]
calls = ["aiv/once/chapters.commit_once"]"#,
            "A010",
        ),
        (
            r#"imports = ["aiv/once/chapters"]
calls = []
grants = ["Write<chapters>"]"#,
            "A008",
        ),
        (
            r#"imports = ["aiv/once/chapters", "aiv/store/chapters"]
calls = []"#,
            "A008",
        ),
        (
            r#"imports = ["aiv/once/invalid/path"]
calls = []"#,
            "A008",
        ),
        (
            r#"[modules."aiv/once/chapters"]
exports = ["request"]"#,
            "A005",
        ),
    ] {
        let dir = project(policy, "main = Nil");
        report(&dir, &["check"], Some(code));
    }
    let dir = project(
        COMMIT_ONLY,
        r#"main!Write<chapters> = "42" |> chapters.key chapters.put("live")"#,
    );
    let error = report(&dir, &["check"], Some("T001"));
    assert!(error["message"].as_str().unwrap().contains("key"));
}

#[test]
fn conditional_store_effects_and_context_follow_exact_permissions() {
    let dir = project(COMMIT_ONLY, "main = Nil");
    let response = report(&dir, &["context", "main"], None);
    assert_eq!(response["grants"], json!([]));
    let available = response["available"].as_object().unwrap();
    assert_eq!(available.len(), 1);
    let budget = json!(["Read<chapters>", "Write<chapters>"]);
    assert_eq!(available["aiv/once/chapters.commit"]["effects"], budget);
    let library = report(&dir, &["context", "aiv/once/chapters"], None);
    assert_eq!(library["local"].as_object().unwrap().len(), 4);
    let info = report(&dir, &["inspect"], None);
    let effects = &info["effects"];
    assert_eq!(effects["aiv/once/chapters.stage"], budget);
    assert_eq!(effects["aiv/once/chapters.request"], json!([]));
    assert_eq!(
        effects["aiv/once/chapters.confirm"],
        json!(["Read<chapters>"])
    );
    let restricted = project(
        COMMIT_ONLY,
        "main req chapters.Request!Read<chapters> = chapters.commit(req)",
    );
    let error = report(&restricted, &["check"], Some("E201"));
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("Write<chapters>")
    );
    // A private function gets the write.
    let inherits = project(
        COMMIT_ONLY,
        "main = Nil\npeek req!Read<chapters> = chapters.commit(req)",
    );
    let effects = &report(&inherits, &["inspect"], None)["effects"];
    assert_eq!(effects["main.peek"], budget);
}

#[test]
fn requests_and_receipts_are_distinct_between_conditional_stores() {
    for body in ["members.commit(req)", "members.confirm(other, receipt)"] {
        let dir = project(
            r#"imports = ["aiv/once/chapters", "aiv/once/members"]
calls = ["aiv/once/members.commit", "aiv/once/members.confirm"]"#,
            &format!(
                "main = Nil\nmix req chapters.Request other members.Request receipt chapters.Receipt!Read<members>,Write<members> = {body}"
            ),
        );
        let error = report(&dir, &["check"], Some("T001"));
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("chapters.") && message.contains("members."),
            "{message}"
        );
    }
}

/// A conditional store is named in calls, and the message has a command that a form takes.
#[test]
fn the_message_about_a_conditional_store_can_be_followed() {
    let dir = project(
        "imports = [\"aiv/once/chapters\"]\ncalls = [\"any\"]",
        "main = 7",
    );
    let error = report(&dir, &["check"], Some("A010"));
    let said = error["message"].as_str().unwrap();
    let start = said.find("aivk form modules/main ").expect(said);
    let command = said[start..].split(", or give ").next().unwrap();
    assert_eq!(command, "aivk form modules/main calls=aiv/once/chapters.request");
    for values in ["calls=aiv/once/chapters.request", "calls=none"] {
        projects::fill(dir.path(), "modules/main", &[values]);
        report(&dir, &["check"], None);
    }
}
