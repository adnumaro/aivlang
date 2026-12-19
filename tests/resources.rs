//! Resource boundaries through the CLI and the compiled BEAM program.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const CLI: &str = env!("CARGO_BIN_EXE_aivk");

fn project(policy: &str, source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n{policy}\n"),
    )
    .unwrap();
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
            report(
                &project(&setting, "pub pure main() { Nil }"),
                &["check"],
                Some("A008"),
            );
        }
    }
}

#[test]
fn a_contract_cannot_introduce_a_misspelled_store() {
    let dir = project(
        r#"grants = ["Write<chapters>"]"#,
        "pub command main() ! {Write<chatpers>} { Nil }",
    );
    let error = report(&dir, &["check"], Some("E206"));
    assert!(error["message"].as_str().unwrap().contains("chatpers"));
}

#[test]
fn context_distinguishes_an_alias_from_an_unimported_store_with_the_same_name() {
    let dir = project(
        r#"grants = ["Write<chapters>", "Read<memberships>"]"#,
        r#"import aiv/store/chapters as memberships
pub pure main() { memberships.key("42") }"#,
    );
    let data = report(&dir, &["context", "main"], None);
    let available = &data["available"];
    assert_eq!(
        available["aiv/store/chapters.key"]["signature"],
        "fn(String) -> memberships.Key"
    );
    assert_eq!(
        available["aiv/store/memberships.key"]["signature"],
        "fn(String) -> aiv/store/memberships.Key"
    );
}

#[test]
fn a_scoped_query_needs_its_read_grant_and_cannot_access_the_adapter() {
    let source = r#"import aiv/store/chapters
pub query main() ! {Read<chapters>} { chapters.get(chapters.key("42")) }"#;
    let policy = r#"grants = ["Read<chapters>"]"#;
    report(&project(policy, source), &["check"], None);
    let restricted = project(r#"imports = ["aiv/store/chapters"]"#, source);
    report(&restricted, &["check"], Some("E301"));
    let bypass = project(
        policy,
        r#"import aiv/store/chapters
pub pure main() { chapters.write("memberships", "42", "active") }"#,
    );
    let error = report(&bypass, &["check"], Some("T001"));
    assert!(error["message"].as_str().unwrap().contains("private"));
}

#[test]
fn context_exposes_pure_accessors_and_only_authorized_store_operations() {
    let dir = project(
        r#"imports = ["aiv/store/memberships"]
grants = ["Read<chapters>"]
calls = []"#,
        r#"import aiv/store/memberships
pub pure main() { memberships.key("42") }"#,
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
        r#"import aiv/store/memberships.{put as save, key as id}
pub command main() ! {Write<memberships>} { save(id("42"), "member") }"#,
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
        r#"import aiv/store
pub command main() ! {Write} { store.put("42", "live") }"#,
    );
    report(&dir, &["check"], Some("E301"));
}

#[test]
fn scoped_keys_and_receipts_are_nominal_and_receipts_are_opaque() {
    for body in [
        r#"chapters.put("42", "live")"#,
        r#"chapters.put(memberships.key("42"), "live")"#,
        r#"memberships.put(memberships.key("42"), "member")"#,
        r#"chapters.Receipt(chapters.key("42"), "live")"#,
    ] {
        let dir = project(
            r#"grants = ["Write<chapters>", "Write<memberships>"]"#,
            &format!(
                r#"import aiv/store/chapters
import aiv/store/memberships
pub command main() -> chapters.Receipt ! {{Write<chapters>, Write<memberships>}} {{
  {body}
}}"#
            ),
        );
        let error = report(&dir, &["check"], Some("T001"));
        assert_eq!(error["file"], "src/main.aivl", "{body}");
        assert_eq!(error["line"], 4, "{body}");
        if body.starts_with("chapters.put(memberships.") {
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
        let dir = project(
            policy,
            &format!(
                "import service as svc\npub command main() ! {{{effect}}} {{ svc.publish() }}"
            ),
        );
        fs::write(
            dir.path().join("src/service.aivl"),
            r#"import aiv/store/chapters
pub command publish() ! {Write<chapters>} { save() }
fn save() { chapters.put(chapters.key("42"), "live") }"#,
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
        r#"import aiv/store
import aiv/store/chapters
import aiv/store/memberships
import aiv/console
pub command main() ! {Read, Write, Print, Read<chapters>, Write<chapters>, Read<memberships>, Write<memberships>} {
  let chapter = chapters.key("42")
  let member = memberships.key("42")
  let receipt = chapters.put(chapter, "live")
  let _ = memberships.put(member, "active")
  store.put("42", "legacy")
  case chapters.get(chapter), memberships.get(member), store.get("42") {
    Ok(a), Ok(b), Ok(c) -> console.println(a <> "|" <> b <> "|" <> c)
    _, _, _ -> console.println("missing")
  }
  case chapters.key_of(receipt) == chapter {
    True -> console.println(chapters.value(receipt))
    False -> console.println("wrong key")
  }
}"#,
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
    for (body, code) in [
        (r#"apply(issue("43", 7, "other"))"#, "A010"),
        (
            r#"let _ = chapters.stage("43", 7, "other")
  apply(req)"#,
            "A010",
        ),
        (r#"apply(chapters.Request("43", 7, "other"))"#, "T001"),
        (r#"apply("43:7")"#, "T001"),
        (r#"Ok(chapters.Receipt(req, "other"))"#, "T001"),
        (r#"Ok("published")"#, "T001"),
        (
            r#"chapters.commit_once("chapters", "43", 7, "other")"#,
            "T001",
        ),
    ] {
        let dir = project(
            COMMIT_ONLY,
            &format!(
                r#"import aiv/once/chapters.{{commit as apply, request as issue}}
pub pure main() {{ Nil }}
command publish(req: chapters.Request) -> Result(chapters.Receipt, chapters.Failure) ! {{Read<chapters>, Write<chapters>}} {{
  {body}
}}"#
            ),
        );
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
        (r#"imports = ["aiv/once/chapters"]"#, "A010"),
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
        let dir = project(policy, "pub pure main() { Nil }");
        report(&dir, &["check"], Some(code));
    }
    let dir = project(
        COMMIT_ONLY,
        "import aiv/store/chapters\npub pure main() { Nil }",
    );
    report(&dir, &["check"], Some("A002"));
}

#[test]
fn conditional_store_effects_and_context_follow_exact_permissions() {
    let dir = project(
        COMMIT_ONLY,
        r#"import aiv/once/chapters
pub pure main() { Nil }"#,
    );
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
        r#"import aiv/once/chapters
pub pure main() { Nil }
query peek(req: chapters.Request) ! {Read<chapters>} { chapters.commit(req) }"#,
    );
    let error = report(&restricted, &["check"], Some("E201"));
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("Write<chapters>")
    );
}

#[test]
fn requests_and_receipts_are_distinct_between_conditional_stores() {
    for body in ["members.commit(req)", "members.confirm(other, receipt)"] {
        let dir = project(
            r#"imports = ["aiv/once/chapters", "aiv/once/members"]
calls = ["aiv/once/members.commit", "aiv/once/members.confirm"]"#,
            &format!(
                r#"import aiv/once/chapters
import aiv/once/members
pub pure main() {{ Nil }}
fn mix(req: chapters.Request, other: members.Request, receipt: chapters.Receipt) {{ {body} }}"#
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
