//! Two independently compiled packages, no service or database.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const MANIFEST: &str = r#"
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
        format!("main!Print = print(\"forbidden-startup-marker\")\n{rule}\n"),
    )
    .unwrap();
    dir
}

fn compare(old: &Path, new: &Path, op: &str, code: Option<&str>) -> Value {
    witness(old, new, op, None, code)
}

fn witness(old: &Path, new: &Path, op: &str, review: Option<&Path>, code: Option<&str>) -> Value {
    let mut cmd = Command::new(KIT);
    cmd.args(["witness", op]).arg(new).arg("--against").arg(old);
    if let Some(file) = review {
        cmd.arg("--expect").arg(file);
    }
    let output = cmd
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
            "allow owner member = choose(owner, member)\nchoose a Bool b Bool = {body}"
        ))
    };
    let old = make("a");
    let new = make("b");
    let report = compare(old.path(), new.path(), "main.allow", None);
    assert_eq!(report["scope"], "compiled_boolean_operation");
    assert_eq!(report["exhaustive"], true);
    assert!(report.get("expectation").is_none());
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
    let p = project("allow a b c d e f g h = a && b && c && d && e && f && g && h");
    let report = compare(p.path(), p.path(), "main.allow", None);
    assert_eq!(report["cases"], 256);
    assert_eq!(report["changed"], 0);
    assert!(report["first_newly_allowed"].is_null());
    assert!(report["first_newly_denied"].is_null());
    assert!(report.get("equivalent").is_none());
    let new = project("allow a Bool b Bool c Bool d Bool e Bool f Bool g Bool h Bool = False");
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
            "entry='main'\n[modules.main]\nexports=['main','allow']\ngrants=['Abort']\n",
        )
        .unwrap();
        fs::write(
            p.path().join("src/main.aivl"),
            format!("main!Abort = panic\nallow {label} Bool = {label}\n"),
        )
        .unwrap();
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
    let rule = "allow owner Bool member Bool = owner";
    let old = project(rule);
    for changed in [
        "allow member Bool owner Bool = owner",
        "allow renamed Bool member Bool = renamed",
        "allow owner Bool = owner",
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
            include_str!("../../../examples/review/product.toml"),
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
        ("allow x Bool = x\nhidden x Bool = x", "main.hidden"),
        ("allow x Bool = x", "main.missing"),
        ("allow x Bool!Trace = trace(x)", "main.allow"),
        ("allow x = x == 0", "main.allow"),
        ("allow x Bool = 1", "main.allow"),
        ("allow x = x", "main.allow"),
        (
            "allow a Bool b Bool c Bool d Bool e Bool f Bool g Bool h Bool i Bool = a",
            "main.allow",
        ),
    ] {
        let p = project(rule);
        compare(p.path(), p.path(), op, Some("W001"));
    }
}

#[test]
fn a_timeout_after_a_completed_case_never_returns_a_partial_comparison() {
    let old = project("allow x Bool = x");
    let new = project("allow x = x && again(x)\nagain x = allow(x)");
    compare(old.path(), new.path(), "main.allow", Some("W003"));
}

// The reviewer derives a pin from the old tree and chooses rows independently.
// Never fill this list from a candidate's observed changes.
fn reviewed(old: &Path, parameters: &[&str]) -> Value {
    let output = Command::new(KIT)
        .args(["ticket", "main.allow"])
        .arg(old)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let ticket: Value = serde_json::from_slice(&output.stdout).unwrap();
    json!({"baseline_base":ticket["base"], "operation":"main.allow",
        "parameters":parameters,"allow":[], "deny":[]})
}

const DOMAIN: &str = "Role = TeamLead | Admin | Reader\nStage = InReview | Draft";

fn finite(domain: &str, rule: &str) -> TempDir {
    let dir = project(rule);
    let manifest = MANIFEST.replace("\"aiv/observe\"", "\"aiv/observe\", \"domain\", \"other\"");
    fs::write(
        dir.path().join("aiv.toml"),
        format!("{manifest}\n[modules.domain]\nexports=[]\n[modules.other]\nexports=[]\n"),
    )
    .unwrap();
    fs::write(dir.path().join("src/domain.aivl"), domain).unwrap();
    fs::write(
        dir.path().join("src/other.aivl"),
        "Role = TeamLead | Admin | Reader",
    )
    .unwrap();
    dir
}

#[test]
fn mixed_domains_compare_exact_rows_in_declaration_order() {
    let make = |rule: &str| finite(DOMAIN, rule);
    let old = make("allow role verified stage Stage = role == domain.TeamLead && !verified");
    let new = make("allow role domain.Role verified stage = verified && stage == InReview");
    let dir = tempdir().unwrap();
    let path = dir.path().join("review.json");
    let mut review = reviewed(old.path(), &["role", "verified", "stage"]);
    // Review order is independent of enumeration order.
    review["allow"] = json!([
        ["Reader", true, "InReview"],
        ["Admin", true, "InReview"],
        ["TeamLead", true, "InReview"]
    ]);
    review["deny"] = json!([
        ["TeamLead", false, "Draft"],
        ["TeamLead", false, "InReview"]
    ]);
    fs::write(&path, review.to_string()).unwrap();
    let check =
        |candidate: &Path, code| witness(old.path(), candidate, "main.allow", Some(&path), code);
    let report = check(new.path(), None);
    assert_eq!(report["cases"], 12);
    assert_eq!(report["changed"], 5);
    assert_eq!(report["newly_allowed"], 3);
    assert_eq!(report["newly_denied"], 2);
    assert_eq!(report["expectation"]["status"], "match");
    assert_eq!(
        report["first_newly_allowed"]["inputs"],
        json!(["TeamLead", true, "InReview"])
    );
    assert_eq!(
        report["first_newly_denied"]["inputs"],
        json!(["TeamLead", false, "InReview"])
    );

    let wrong = make("allow role domain.Role verified stage = verified && stage == Draft");
    let mismatch = check(wrong.path(), Some("W007"));
    let details = &mismatch["details"];
    assert_eq!(details["missing"], 3);
    assert_eq!(details["unexpected"], 3);
    assert_eq!(
        details["first_missing"]["inputs"],
        json!(["TeamLead", true, "InReview"])
    );
    assert_eq!(
        details["first_unexpected"]["inputs"],
        json!(["TeamLead", true, "Draft"])
    );
    review["allow"] = json!([["TeamLead", false, "InReview"]]);
    review["deny"] = json!([]);
    fs::write(&path, review.to_string()).unwrap();
    check(new.path(), Some("W006"));
}

#[test]
fn reject_wrong_enum_or_boolean_cells_before_observation() {
    let old = finite(
        DOMAIN,
        "allow role domain.Role verified = verified && again(role,verified)\nagain role verified = allow(role,verified)",
    );
    let dir = tempdir().unwrap();
    let path = dir.path().join("review.json");
    let mut review = reviewed(old.path(), &["role", "verified"]);
    for bad in [
        json!([["Admin", false], ["Admin", false]]),
        json!([["Draft", true]]),
        json!([["team_lead", false]]),
        json!([["domain.Reader", false]]),
        json!([["Reader", "false"]]),
        json!([[true, false]]),
        json!([[0, false]]),
        json!([["Reader"]]),
        json!([[["Reader"], false]]),
    ] {
        review["allow"] = bad;
        fs::write(&path, review.to_string()).unwrap();
        witness(
            old.path(),
            old.path(),
            "main.allow",
            Some(&path),
            Some("W004"),
        );
    }
}

#[test]
fn nominal_identity_and_constructor_order_are_part_of_the_contract() {
    let rule = "allow role domain.Role = True";
    let old = finite(DOMAIN, rule);
    for new in [
        finite(DOMAIN, "allow role other.Role = True"),
        finite(DOMAIN, "allow role Bool = True"),
        finite("Rank = TeamLead | Admin | Reader", "allow role Rank = True"),
        finite("Role = Admin | TeamLead | Reader", rule),
        finite("Role = TeamLead | Admin | Author", rule),
        finite("Role = TeamLead | Admin", rule),
    ] {
        compare(old.path(), new.path(), "main.allow", Some("W002"));
    }
}

#[test]
fn repeated_enum_parameters_can_reach_the_exact_table_limit() {
    let domain = "Role = TeamLead | Admin | Reader | Author";
    let old = finite(
        domain,
        "allow a domain.Role b domain.Role c domain.Role d domain.Role = False",
    );
    let new = finite(
        domain,
        "allow a domain.Role b domain.Role c d = d == Author || c == domain.Admin",
    );
    let report = compare(old.path(), new.path(), "main.allow", None);
    assert_eq!(report["cases"], 256);
    assert_eq!(report["changed"], 112);
    assert_eq!(
        report["first_newly_allowed"]["inputs"],
        json!(["TeamLead", "TeamLead", "TeamLead", "Author"])
    );
}

#[test]
fn reject_unsupported_enums_colliding_tags_and_excess_combinations() {
    let rule = "allow role domain.Role = True";
    for (domain, rule) in [
        ("Role = Guest | Member(Int)", rule),
        (
            "Role(a) = Guest | Member(a)",
            "allow role domain.Role(Int) = True",
        ),
        (DOMAIN, "allow a domain.Role b other.Role = True"),
        (
            DOMAIN,
            "allow a domain.Role b domain.Role c domain.Role d domain.Role e domain.Role f Bool = True",
        ),
        (
            "One = Unit",
            "allow a One b One c One d One e One f One g One h One i One = True",
        ),
    ] {
        let p = finite(domain, rule);
        compare(p.path(), p.path(), "main.allow", Some("W001"));
    }
    // Only domain looks inside a type beside its equations.
    let p = finite("Role = Guest | Member\nfirst = Guest", rule);
    let manifest = fs::read_to_string(p.path().join("aiv.toml")).unwrap();
    let shared = manifest.replace(
        "[modules.domain]\nexports=[]",
        "[modules.domain]\nexports=['first']",
    );
    assert_ne!(shared, manifest);
    fs::write(p.path().join("aiv.toml"), shared).unwrap();
    compare(p.path(), p.path(), "main.allow", Some("W001"));
}

#[test]
fn one_invited_member_exception_does_not_authorize_another_person() {
    let old =
        project("allow owner member Bool invited Bool verified Bool blocked = owner && !blocked");
    let file = tempdir().unwrap();
    let path = file.path().join("review.json");
    let mut review = reviewed(
        old.path(),
        &["owner", "member", "invited", "verified", "blocked"],
    );
    review["allow"] = json!([[false, true, true, true, false]]);
    let text = review.to_string();
    fs::write(&path, &text).unwrap();
    let check = |rule, code| {
        witness(
            old.path(),
            project(rule).path(),
            "main.allow",
            Some(&path),
            code,
        )
    };
    let matching = check(
        "allow owner member invited verified blocked = !blocked && (owner || (member && invited && verified))",
        None,
    );
    assert_eq!(matching["expectation"]["status"], "match");
    assert_eq!(matching["cases"], 32);
    assert_eq!(matching["changed"], 1);
    use sha2::{Digest, Sha256};
    assert_eq!(
        matching["expectation"]["sha256"],
        Sha256::digest(&text)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );

    let widened = check(
        "allow owner member Bool invited verified blocked = !blocked && (owner || (invited && verified))",
        Some("W007"),
    );
    let d = &widened["details"];
    assert_eq!(d["baseline_base"].as_str().unwrap().len(), 64);
    assert_ne!(d["current_base"], d["baseline_base"]);
    assert_eq!(d["current_base"].as_str().unwrap().len(), 64);
    assert_eq!(d["missing"], 0);
    assert_eq!(d["unexpected"], 1);
    assert!(d["first_missing"].is_null());
    assert_eq!(
        d["first_unexpected"],
        json!({
            "inputs":[false,false,true,true,false],"before":false,"expected":false,"after":true
        })
    );

    // Same total change count and direction, wrong membership.
    let replacement = check(
        "allow owner member invited verified blocked = !blocked && (owner || (!member && invited && verified))",
        Some("W007"),
    );
    let d = &replacement["details"];
    assert_eq!(d["missing"], 1);
    assert_eq!(d["unexpected"], 1);
    assert_eq!(
        d["first_missing"],
        json!({
            "inputs":[false,true,true,true,false],"before":false,"expected":true,"after":false
        })
    );
    assert_eq!(
        d["first_unexpected"],
        widened["details"]["first_unexpected"]
    );
}

#[test]
fn both_directions_are_required_and_a_redundant_change_is_an_error() {
    let old = project("allow owner Bool member Bool = owner");
    let new = project("allow owner Bool member Bool = member");
    let dir = tempdir().unwrap();
    let path = dir.path().join("review.json");
    let mut review = reviewed(old.path(), &["owner", "member"]);
    let run = |data: &Value, code| {
        fs::write(&path, data.to_string()).unwrap();
        witness(old.path(), new.path(), "main.allow", Some(&path), code)
    };
    let frozen = run(&review, Some("W007"));
    assert_eq!(frozen["details"]["unexpected"], 2);
    review["allow"] = json!([[false, true]]);
    review["deny"] = json!([[true, false]]);
    assert_eq!(run(&review, None)["changed"], 2);
    review["allow"] = json!([[true, true]]);
    run(&review, Some("W006"));
    review["allow"] = json!([]);
    review["deny"] = json!([[false, false]]);
    run(&review, Some("W006"));
}

#[test]
fn reject_ambiguous_malformed_or_stale_reviews_before_execution() {
    let old = project("allow a b Bool = a && again(a,b)\nagain a b = allow(a,b)");
    let dir = tempdir().unwrap();
    let path = dir.path().join("review.json");
    let valid = reviewed(old.path(), &["a", "b"]);
    let reject = |text: &str, code| {
        fs::write(&path, text).unwrap();
        let error = witness(
            old.path(),
            old.path(),
            "main.allow",
            Some(&path),
            Some(code),
        );
        assert!(!error.to_string().contains("secret_marker"));
    };
    for (field, invalid, code) in [
        ("extra", json!("secret_marker"), "W004"),
        ("operation", json!("main.typo"), "W005"),
        ("baseline_base", json!("0".repeat(64)), "W005"),
        ("parameters", json!(["b", "a"]), "W005"),
        ("parameters", json!(["a", "c"]), "W005"),
        ("allow", json!([[false, true], [false, true]]), "W004"),
        ("deny", json!([[false]]), "W004"),
        ("allow", json!([[false, true, false]]), "W004"),
        ("allow", json!([[0, 1]]), "W004"),
        ("deny", json!([["false", true]]), "W004"),
        ("deny", Value::Null, "W004"),
    ] {
        let mut bad = valid.clone();
        bad[field] = invalid;
        reject(&bad.to_string(), code);
    }
    let mut both = valid.clone();
    both["allow"] = json!([[false, true]]);
    both["deny"] = both["allow"].clone();
    reject(&both.to_string(), "W004");
    let mut missing = valid.clone();
    missing.as_object_mut().unwrap().remove("deny");
    reject(&missing.to_string(), "W004");
    reject(
        &valid.to_string().replacen('{', r#"{"allow":[],"#, 1),
        "W004",
    );
    reject(
        &json!([valid["baseline_base"], "main.allow", ["a", "b"], [], []]).to_string(),
        "W004",
    );
    reject(&format!("{valid}{}", " ".repeat(65536)), "W004");
    #[cfg(unix)]
    {
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        fs::write(&path, valid.to_string()).unwrap();
        witness(
            old.path(),
            old.path(),
            "main.allow",
            Some(&link),
            Some("W004"),
        );
    }
}
