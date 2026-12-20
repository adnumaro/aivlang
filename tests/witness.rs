//! Two independently compiled packages, no service or database.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const MANIFEST: &str = r#"
edition = 3
entry = "main"
[modules.main]
exports = ["main", "allow"]
imports = ["aiv/console", "aiv/observe"]
grants = ["Print", "Trace"]
"#;

fn project(rule: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), MANIFEST).unwrap();
    fs::write(
        root.join("src/main.aivl"),
        format!("main!Print = ~p\"forbidden-startup-marker\"\n{rule}\n"),
    )
    .unwrap();
    dir
}

fn compare(old: &Path, new: &Path, op: &str, code: Option<&str>) -> Value {
    let output = Command::new(KIT)
        .args(["witness", op])
        .arg(new)
        .arg("--against")
        .arg(old)
        .env("AIV_TRACE", "1")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    assert_eq!(output.status.success(), code.is_none(), "{output:?}");
    if let Some(expected) = code {
        assert!(output.stdout.is_empty(), "{output:?}");
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["code"], expected, "{error}");
        error
    } else {
        assert!(output.stderr.is_empty(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

#[test]
fn the_same_operation_observes_a_changed_helper_in_both_directions() {
    let make = |body: &str| {
        project(&format!(
            "allow owner:Bool member:Bool = choose(owner, member)\nchoose a:Bool b:Bool = {body}"
        ))
    };
    let old = make("a");
    let new = make("b");
    let report = compare(old.path(), new.path(), "main.allow", None);
    assert_eq!(report["scope"], "compiled_boolean_operation");
    assert_eq!(report["exhaustive"], true);
    assert_eq!(report["parameters"], json!(["owner", "member"]));
    assert_ne!(report["baseline_base"], report["current_base"]);
    assert_eq!(report["cases"], 4);
    assert_eq!(report["changed"], 2);
    assert_eq!(report["newly_allowed"], 1);
    assert_eq!(report["newly_denied"], 1);
    assert_eq!(
        report["first_newly_allowed"],
        json!({"inputs":[false,true],"before":false,"after":true})
    );
    assert_eq!(
        report["first_newly_denied"],
        json!({"inputs":[true,false],"before":true,"after":false})
    );
    for dir in [old, new] {
        assert!(!dir.path().join("build").exists());
    }
}

#[test]
fn the_full_eight_parameter_table_can_match_or_differ_at_the_last_input() {
    let header = "allow a:Bool b:Bool c:Bool d:Bool e:Bool f:Bool g:Bool h:Bool";
    let p = project(&format!("{header} = a && b && c && d && e && f && g && h"));
    let report = compare(p.path(), p.path(), "main.allow", None);
    assert_eq!(report["cases"], 256);
    assert_eq!(report["changed"], 0);
    assert!(report["first_newly_allowed"].is_null());
    assert!(report["first_newly_denied"].is_null());
    assert!(report.get("equivalent").is_none());
    let new = project(&format!("{header} = False"));
    let last = compare(p.path(), new.path(), "main.allow", None);
    assert_eq!(last["cases"], 256);
    assert_eq!(last["changed"], 1);
    assert_eq!(last["first_newly_denied"]["inputs"], json!(vec![true; 8]));
    assert!(last["first_newly_allowed"].is_null());
}

#[test]
fn nullary_predicates_have_one_case() {
    let old = project("allow = False");
    let new = project("allow = True");
    let report = compare(old.path(), new.path(), "main.allow", None);
    assert_eq!(report["cases"], 1);
    assert_eq!(report["changed"], 1);
    assert_eq!(report["first_newly_allowed"]["inputs"], json!([]));
    assert!(report["first_newly_denied"].is_null());
}

#[test]
fn compare_public_labels_and_never_run_a_failing_entry_point() {
    let make = |label: &str| {
        let p = project("");
        fs::write(
            p.path().join("aiv.toml"),
            "edition=1\nentry='main'\n[modules.main]\nexports=['main','allow']\ngrants=['Abort']\n",
        )
        .unwrap();
        fs::write(p.path().join("src/main.aivl"), format!(
            "pub command main() -> Int ! {{Abort}} {{ panic }}\npub pure allow({label} x: Bool) -> Bool {{ x }}\n"
        )).unwrap();
        p
    };
    let old = make("owner");
    let new = make("member");
    let same = compare(old.path(), old.path(), "main.allow", None);
    assert_eq!(same["changed"], 0);
    compare(old.path(), new.path(), "main.allow", Some("W002"));
}

#[test]
fn changing_contracts_or_reordering_boolean_arguments_stops_the_comparison() {
    let rule = "allow owner:Bool member:Bool = owner";
    let old = project(rule);
    for changed in [
        "allow member:Bool owner:Bool = owner",
        "allow renamed:Bool member:Bool = renamed",
        "allow owner:Bool = owner",
    ] {
        compare(
            old.path(),
            project(changed).path(),
            "main.allow",
            Some("W002"),
        );
    }
    for (name, contents) in [
        ("decision.json", "{}"),
        (
            "product.toml",
            include_str!("../examples/review/product.toml"),
        ),
        (
            "aiv.toml",
            &MANIFEST.replace("\"Print\", \"Trace\"", "\"Print\""),
        ),
    ] {
        let new = project(rule);
        fs::write(new.path().join(name), contents).unwrap();
        compare(old.path(), new.path(), "main.allow", Some("W002"));
    }
}

#[test]
fn refuse_private_effectful_unresolved_or_out_of_scope_operations() {
    for (rule, op) in [
        ("allow x:Bool = x\nhidden x:Bool = x", "main.hidden"),
        ("allow x:Bool = x", "main.missing"),
        ("allow x:Bool!Trace = ~t(x)", "main.allow"),
        ("allow x:Int = x == 0", "main.allow"),
        ("allow x:Bool = 1", "main.allow"),
        ("allow x = x", "main.allow"),
        (
            "allow a:Bool b:Bool c:Bool d:Bool e:Bool f:Bool g:Bool h:Bool i:Bool = a",
            "main.allow",
        ),
    ] {
        let p = project(rule);
        compare(p.path(), p.path(), op, Some("W001"));
    }
}

#[test]
fn a_timeout_after_a_completed_case_never_returns_a_partial_comparison() {
    let old = project("allow x:Bool = x");
    let new = project("allow x:Bool = x && allow(x)");
    compare(old.path(), new.path(), "main.allow", Some("W003"));
}
