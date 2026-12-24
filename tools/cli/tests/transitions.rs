//! Check the boundary between the independent transition compiler and the application.
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const POLICY: &str = include_str!("../../../examples/transfer/aiv.toml");
const SOURCE: &str = include_str!("../../../examples/transfer/src/inventory.aivl");
const OP: &str = "inventory.step";
const TYPES: &str = include_str!("../../../examples/transfer/contracts/transitions/inventory.aivl");
const FORM: &str = "transitions/inventory";
/// The contract that fixes the move, so the function only refuses one.
const FIXED: [&str; 3] = [
    "amount=qty",
    "by=action",
    "routes=1 free->held, 2 held->free, 3 held->sent",
];

mod projects;

/// The same project with a shorter console module.
const MAIN5: &str = r#"main!Print =
  reserved = #(6,4,0,10,9)
  shipped = inventory.step(reserved,3,4,10)
  case inventory.step(#(10,0,0,9,2),1,4,9), shipped
    #(6, 4, 0, 10, 9, 0), #(6, 0, 4, 11, 10, 0) -> print("Reserve and ship.")
    _, _ -> print("Unexpected result.")
"#;

fn fixture(policy: &str, body: Option<&str>) -> tempfile::TempDir {
    let dir = projects::example("transfer");
    let p = dir.path();
    fs::write(p.join("aiv.toml"), policy).unwrap();
    match body {
        Some(text) => fs::write(p.join("src/inventory.aivl"), text).unwrap(),
        None => fs::remove_file(p.join("src/inventory.aivl")).unwrap(),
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
            cli(p, &["fill", OP], Some(&format!("{body}extra = 0"))),
            "R002",
        );
        assert_eq!(
            fs::read_to_string(p.join("src/inventory.aivl"))
                .ok()
                .as_deref(),
            old
        );
        fs::write(p.join("src/main.aivl"), "main = 1 + True").unwrap();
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
    ] {
        let dir = fixture(&policy, Some(SOURCE));
        err(cli(dir.path(), &["check", "--json"], None), "R010");
    }
    // The module has the name of the form, and only a name of a module is one.
    for name in ["if", "Inventory", "a.b", "../inventory"] {
        let dir = fixture(POLICY, None);
        let form = format!("transitions/{name}");
        let out = cli(dir.path(), &["form", &form, "balances=free", "--project"], None);
        assert!(!out.status.success(), "{name}");
    }
    for (metadata, expected) in [
        ("", "Metadata: (none)"),
        (", extra Int", "Metadata: extra"),
    ] {
        let dir = fixture(POLICY, None);
        types(dir.path(), ", revision Int, previous Int", metadata);
        assert!(ok(cli(dir.path(), &["teach", OP], None)).contains(expected));
    }
}

fn types(root: &Path, from: &str, to: &str) {
    projects::edit(root, "contracts/transitions/inventory.aivl", from, to);
}

/// The types beside the form say every number, and nothing that nobody reads.
#[test]
fn the_types_of_a_transition_are_the_state_and_one_request() {
    let long = "x".repeat(65);
    for (from, to, why) in [
        ("held Int", "held String", "and Int fields alone"),
        ("held Int", "held Int, held Int", "State has two fields with the name held."),
        ("previous", long.as_str(), "and Int fields alone"),
        ("free Int, ", "", "State has no field free. It has held, sent"),
        ("free Int, held Int, sent Int, revision", "free Int, held Int, revision", "State has no field sent."),
        ("sent Int, revision Int", "revision Int, sent Int", "The balances come first in State"),
        ("StepInput", "Step", "Step is neither State nor the inputs"),
        ("StepInput", "Other(qty Int)\nStepInput", "line 2 · Other is neither"),
        ("StepInput", "MoveInput(qty Int)\nStepInput", "StepInput is neither"),
        ("StepInput(action Int, qty Int, expected Int)", "", "It needs both State(..) and the inputs"),
    ] {
        let dir = fixture(POLICY, Some(SOURCE));
        types(dir.path(), from, to);
        let out = cli(dir.path(), &["check"], None);
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.contains(why), "{to} · {said}");
    }
    let dir = fixture(POLICY, Some(SOURCE));
    fs::remove_file(dir.path().join("contracts/transitions/inventory.aivl")).unwrap();
    let out = cli(dir.path(), &["check"], None);
    let said = String::from_utf8(out.stderr).unwrap();
    let start = "U001 · contracts/transitions/inventory.aivl · This file is missing. Write";
    assert!(said.starts_with(start), "{said}");
    // Types without a form would say something that nobody reads.
    fs::write(dir.path().join("contracts/transitions/inventory.aivl"), TYPES).unwrap();
    fs::remove_file(dir.path().join("contracts/transitions/inventory.aivf")).unwrap();
    let out = cli(dir.path(), &["check"], None);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("Fill it with aivk form transitions/inventory"), "{said}");
}

#[test]
fn trusted_policy_can_own_the_exact_movement() {
    let fixed = SOURCE
        .replace("move qty by action", "move")
        .lines()
        .filter(|l| !l.contains("->"))
        .collect::<Vec<_>>()
        .join("\n");
    let dir = fixture(POLICY, Some(&fixed));
    let p = dir.path();
    projects::fill(p, FORM, &FIXED);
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
    assert_eq!(ok(cli(p, &["run"], None)), "Unexpected result.\n");
}

#[test]
fn policy_routes_use_real_balances_and_unambiguous_keys() {
    // The form refuses what is no route, and what goes with two others.
    for bad in ["routes=01 free->held", "routes=1 held->held", "routes=1 free", "amount=qty"] {
        let dir = fixture(POLICY, None);
        let out = cli(dir.path(), &["form", FORM, bad, "--project"], None);
        assert!(!out.status.success(), "{bad}");
    }
    for (bad, code) in [
        ("amount=revision", "U003"),
        ("by=qty", "R010"),
        ("routes=1 free->missing", "R010"),
    ] {
        let dir = fixture(POLICY, None);
        projects::fill(dir.path(), FORM, &FIXED);
        projects::fill(dir.path(), FORM, &[bad]);
        err(cli(dir.path(), &["teach", OP, "--json"], None), code);
    }
}

/// The clauses belong to the transition compiler, so no equation rule reads or writes them.
#[test]
fn a_program_calls_a_transition_and_the_kit_never_respells_its_clauses() {
    let dir = fixture(POLICY, Some(SOURCE));
    let p = dir.path();
    let main = |text: &str| fs::write(p.join("src/main.aivl"), text).unwrap();
    let clauses = |text: &str| fs::write(p.join("src/inventory.aivl"), text).unwrap();
    main(MAIN5);
    assert_eq!(ok(cli(p, &["run"], None)), "Reserve and ship.\n");
    let focus = ok(cli(p, &["focus", OP], None));
    assert!(focus.contains("stop 10 if action < 1"), "{focus}");
    assert!(ok(cli(p, &["teach", OP], None)).contains("Return only clauses"));
    let none = cli(p, &["skeleton", OP], None);
    assert!(!none.status.success());
    let text = String::from_utf8(none.stderr).unwrap();
    assert!(text.contains("clauses of a transition"), "{text}");

    // A wrong clause is the only fault of its round, and nothing offers to replace it.
    clauses(&SOURCE.replace("expected != revision", "expected ! revision"));
    let wrong = err(cli(p, &["check", "--json"], None), "R002");
    assert_eq!(
        (&wrong["file"], &wrong["line"]),
        (&Value::from("src/inventory.aivl"), &Value::from(2))
    );
    let message = wrong["message"].as_str().unwrap();
    assert_eq!(
        message,
        "Invalid token. Write one transition clause per line."
    );
    let plan: Value = serde_json::from_slice(&cli(p, &["repair"], None).stdout).unwrap();
    assert!(
        plan["diagnostics"][0]["actions"][0].get("id").is_none(),
        "{plan}"
    );

    // A clause module takes no equation, and `fill` still writes clauses.
    clauses("step state action qty expected = state\n");
    err(cli(p, &["check", "--json"], None), "R002");
    ok(cli(p, &["fill", OP], Some(SOURCE)));

    // A wrong call is a fault of the caller. Its spelling is still corrected.
    clauses(SOURCE);
    main(&MAIN5.replace("(reserved,3,4,10)", "(reserved,3,4)"));
    let arity = err(cli(p, &["check", "--json"], None), "T001");
    assert_eq!(
        (&arity["file"], &arity["line"]),
        (&Value::from("src/main.aivl"), &Value::from(3))
    );
    main(&MAIN5.replace("print(\"Unexpected", "println(\"Unexpected"));
    ok(cli(p, &["build"], None));
    let left = fs::read_to_string(p.join("src/main.aivl")).unwrap();
    assert_eq!(left, MAIN5);
    let left = fs::read_to_string(p.join("src/inventory.aivl")).unwrap();
    assert_eq!(left, SOURCE);
}
