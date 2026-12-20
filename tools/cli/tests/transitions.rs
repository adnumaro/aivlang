//! Check the boundary between the independent transition compiler and the application.
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const POLICY: &str = include_str!("../../../examples/transfer/aiv.toml");
const SOURCE: &str = include_str!("../../../examples/transfer/src/inventory.aivl");
const MAIN: &str = include_str!("../../../examples/transfer/src/main.aivl");
const OP: &str = "inventory.step";
const FIXED: &str = r#"
[transitions."inventory.step".transfer]
amount = "qty"
by = "action"
routes = {1 = ["free", "held"], 2 = ["held", "free"], 3 = ["held", "sent"]}
"#;

fn fixture(policy: &str, body: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::create_dir(p.join("src")).unwrap();
    fs::write(p.join("aiv.toml"), policy).unwrap();
    fs::write(p.join("src/main.aivl"), MAIN).unwrap();
    if let Some(text) = body {
        fs::write(p.join("src/inventory.aivl"), text).unwrap();
    }
    dir
}

fn cli(p: &Path, args: &[&str], body: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .arg(p)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = body {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn ok(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn err(output: Output, code: &str) -> Value {
    assert!(
        !output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
    let d: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(d["code"], code, "{d}");
    d
}

#[test]
fn the_agent_delivery_runs_all_inventory_checks() {
    let dir = fixture(POLICY, Some(SOURCE));
    assert!(ok(cli(dir.path(), &["run"], None)).contains("checks passed"));
    let context = ok(cli(dir.path(), &["context", "inventory", "--json"], None));
    let j: Value = serde_json::from_str(&context).unwrap();
    assert!(j["local"][OP]["effects"].as_array().unwrap().is_empty());
    assert!(
        j["local"][OP]["signature"]
            .as_str()
            .unwrap()
            .starts_with("fn(#(Int")
    );
}

#[test]
fn first_fill_can_replace_a_missing_or_malformed_transition_but_never_edits_files() {
    for old in [None, Some(""), Some("garbage")] {
        let dir = fixture(POLICY, old);
        let p = dir.path();
        let card = ok(cli(p, &["teach", OP], None));
        assert!(card.contains("Balances: free, held, sent") && !card.contains("10 short 12"));
        let body = SOURCE.replace('\n', "\r\n");
        assert_eq!(ok(cli(p, &["fill", OP, "--emit"], Some(&body))), body);
        err(cli(p, &["fill", OP], Some(" ")), "C004");
        err(
            cli(
                p,
                &["fill", OP],
                Some(&format!("{body}pub pure extra() {{ 0 }}")),
            ),
            "R002",
        );
        assert_eq!(
            fs::read_to_string(p.join("src/inventory.aivl"))
                .ok()
                .as_deref(),
            old
        );
        fs::write(p.join("src/main.aivl"), "pub pure main() { 1 + True }").unwrap();
        err(cli(p, &["fill", OP], Some(SOURCE)), "T001");
    }
}

#[test]
fn generated_offsets_never_leak_into_original_source() {
    let body = format!("// λ\r\n{}", SOURCE.replace('\n', "\r\n"));
    let dir = fixture(POLICY, Some(&body));
    let view: Value = serde_json::from_str(&ok(cli(dir.path(), &["focus", OP], None))).unwrap();
    assert_eq!(view["source"], body);
    assert_eq!(view["transition"]["inputs"][1], "qty");
    let changed = body.replace("1: free -> held", "1: free -> free");
    let d = err(cli(dir.path(), &["fill", OP], Some(&changed)), "R006");
    assert_eq!(
        (d["line"].as_u64(), d["column"].as_u64()),
        (Some(5), Some(12))
    );
    assert_eq!(d["file"], "src/inventory.aivl");
}

#[test]
fn schema_requires_a_single_closed_module_and_portable_identifiers() {
    for policy in [
        POLICY.replace("edition = 2", "edition = 1"),
        POLICY.replace(
            "[modules.inventory]",
            "[modules.inventory]\ngrants=['Print']",
        ),
        POLICY.replace(
            "[modules.inventory]",
            "[modules.inventory]\nimports=['aiv/dict']",
        ),
        POLICY.replace("[\"step\"]", "[\"step\", \"extra\"]"),
        POLICY.replace("entry = \"main\"", "entry = \"inventory\""),
        POLICY.replace("previous", &"x".repeat(256)),
        POLICY.replace("step", &"x".repeat(256)),
        POLICY.replace("inventory", "aiv_rt"),
        POLICY.replace("inventory", "if"),
        POLICY
            .replace("[modules.inventory]", "[modules.'inventory']")
            .replace("inventory", &format!("abc/{}", "z".repeat(247))),
    ] {
        let dir = fixture(&policy, Some(SOURCE));
        err(cli(dir.path(), &["check", "--json"], None), "R010");
    }
    for (metadata, expected) in [("[]", "Metadata: (none)"), ("[\"none\"]", "Metadata: none")] {
        let dir = fixture(
            &POLICY.replace("[\"revision\", \"previous\"]", metadata),
            None,
        );
        assert!(ok(cli(dir.path(), &["teach", OP], None)).contains(expected));
    }
}

#[test]
fn trusted_policy_can_own_the_exact_movement() {
    let fixed = SOURCE
        .replace("move qty by action", "move")
        .lines()
        .filter(|l| !l.contains("->"))
        .collect::<Vec<_>>()
        .join("\n");
    let dir = fixture(&format!("{POLICY}{FIXED}"), Some(&fixed));
    let p = dir.path();
    assert!(ok(cli(p, &["run"], None)).contains("checks passed"));
    let card = ok(cli(p, &["teach", OP], None));
    let missing = err(cli(p, &["fill", OP], Some("stop 1 if qty <= 0")), "R009");
    assert!(
        missing["message"]
            .as_str()
            .unwrap()
            .contains("move invalid CODE short CODE")
    );
    assert!(card.contains("Policy fixes qty by action") && !card.contains("SOURCE -> DESTINATION"));
    for attempt in [
        SOURCE.to_owned(),
        SOURCE.replace("free -> held", "free -> sent"),
        fixed.replace("move invalid", "move qty + 1 by action invalid"),
        fixed.replace("short 12", "short 12\n1: free -> sent"),
    ] {
        err(cli(p, &["fill", OP], Some(&attempt)), "R011");
    }
    // A wrong rejection threshold is still an implementation error, detectable by the caller.
    let wrong = fixed.replace("qty <= 0", "qty <= 4");
    ok(cli(p, &["fill", OP], Some(&wrong)));
    fs::write(p.join("src/inventory.aivl"), wrong).unwrap();
    assert!(!cli(p, &["run"], None).status.success());
}

#[test]
fn policy_routes_use_real_balances_and_unambiguous_keys() {
    for bad in [
        FIXED.replace("1 =", "01 ="),
        FIXED.replace("\"qty\"", "\"revision\""),
        FIXED.replace("\"action\"", "\"qty\""),
        FIXED.replace("\"free\"", "\"held\""),
        FIXED.replace("\"sent\"", "\"missing\""),
    ] {
        let dir = fixture(&format!("{POLICY}{bad}"), None);
        err(cli(dir.path(), &["teach", OP, "--json"], None), "R010");
    }
}
