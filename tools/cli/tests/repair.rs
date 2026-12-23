//! A failing project gets one checked action per diagnostic. Applying a repair
//! writes one source file, or nothing when the project changed after the preview.
//! The manifest belongs to the operator and stays byte-identical.
use serde_json::{Value, json};
use std::process::{Command, Output, Stdio};
use std::{collections::BTreeMap, fs, path::Path, thread, time::Duration};

const POLICY: &str = r#"entry = "main"

[modules.main]
exports = ["main", "allowed"]
imports = ["domain", "rules", "aiv/console"]
grants = ["Print"]

[modules.rules] # reviewed
exports = ["quorum"]

[modules.domain]
"#;
const DOMAIN: &str = "Reader(String)
Policy(minimum Int, label String)
";
const RULES: &str = "quorum count minimum = count >= minimum
double n = n * 2
";
const MAIN: &str = r#"main!Print =
  let policy = Policy(minimum: 2, label: "two")
  3, policy |> allowed announce
allowed count policy Policy = rules.quorum(count, policy.minimum)
announce permit!Print = case permit
  True -> print("allowed")
  False -> print("denied")
"#;

fn write(root: &Path, file: &str, text: &str) {
    fs::write(root.join(file), text).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    write(root, "aiv.toml", POLICY);
    write(root, "src/domain.aivl", DOMAIN);
    write(root, "src/rules.aivl", RULES);
    write(root, "src/main.aivl", MAIN);
    dir
}

/// Break exactly one occurrence in a working project.
fn broken(file: &str, from: &str, to: &str) -> tempfile::TempDir {
    let dir = project();
    success(&run(dir.path(), &["check", "--json"]));
    replace(dir.path(), file, from, to);
    dir
}

fn replace(root: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(root.join(file)).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{file} {from}");
    write(root, file, &text.replace(from, to));
}

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn success(out: &Output) -> Value {
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn rejected(out: &Output, code: &str) -> Value {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], code, "{error}");
    error
}

/// The report on stdout. Like `check`, its exit status and `ok` say whether the project checks.
fn report(out: &Output) -> Value {
    assert!(out.stderr.is_empty(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ok"], report["diagnostics"] == json!([]));
    assert_eq!(report["ok"], out.status.success());
    assert_eq!(out.status.code(), Some(i32::from(report["ok"] == false)));
    assert_eq!(report["scope"].is_string(), report["ok"] == false);
    report
}

fn preview(root: &Path) -> Value {
    report(&run(root, &["repair"]))
}

fn apply(root: &Path, base: &Value, id: &str) -> Output {
    let base = base.as_str().unwrap();
    run(root, &["repair", ".", "--base", base, "--apply", id])
}

/// Every file of the project, so a refusal also proves that no temporary file stays behind.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    for dir in ["", "src"] {
        for entry in fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                found.insert(name, fs::read(path).unwrap());
            }
        }
    }
    found
}

/// The single diagnostic of a preview that leaves every byte in place.
fn only(root: &Path) -> (Value, Value) {
    let before = files(root);
    let report = preview(root);
    assert_eq!(files(root), before);
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!(found[0]["actions"].as_array().unwrap().len(), 1);
    (report["base"].clone(), found[0].clone())
}

fn decides(root: &Path, code: &str) -> Value {
    let (_, found) = only(root);
    assert_eq!(found["code"], code, "{found}");
    assert_eq!(found["actions"][0]["action"], "decide", "{found}");
    assert!(!found["actions"][0]["reason"].as_str().unwrap().is_empty());
    assert!(found["actions"][0].get("id").is_none());
    found
}

/// Apply the only repair and require a project that checks.
fn repaired(root: &Path, class: &str) -> Value {
    rejected(&run(root, &["check", "--json"]), &{
        let (_, found) = only(root);
        found["code"].as_str().unwrap().to_owned()
    });
    let (base, found) = only(root);
    let action = &found["actions"][0];
    assert_eq!(action["action"], "repair", "{found}");
    assert_eq!(action["class"], class);
    assert_eq!(action["remaining"], json!([]));
    let id = action["id"].as_str().unwrap();
    assert!(action.get("new").is_none());
    let manifest = fs::read(root.join("aiv.toml")).unwrap();
    let after = report(&apply(root, &base, id));
    assert_eq!(after["ok"], true, "{after}");
    assert_eq!(after["applied"], id);
    assert_eq!(fs::read(root.join("aiv.toml")).unwrap(), manifest);
    assert_eq!(fs::read_dir(root.join("build")).unwrap().count(), 0);
    assert_ne!(after["base"], base);
    success(&run(root, &["check", "--json"]));
    found
}

#[test]
fn a_misspelled_name_returns_to_the_only_one_the_types_accept() {
    for (file, from, to, place) in [
        // A local value, a record field, a function, a qualifier and imported members.
        ("src/main.aivl", "policy.minimum", "polcy.minimum", (4, 51)),
        ("src/main.aivl", "policy.minimum", "policy.minmum", (4, 58)),
        ("src/main.aivl", "|> allowed", "|> alowed", (3, 16)),
        ("src/main.aivl", "rules.quorum", "ruels.quorum", (4, 31)),
        ("src/main.aivl", "rules.quorum", "rules.qourum", (4, 37)),
        ("src/main.aivl", "Policy(minimum", "Polcy(minimum", (2, 16)),
    ] {
        let dir = broken(file, from, to);
        let found = repaired(dir.path(), "name");
        assert_eq!(found["file"], file);
        assert_eq!(json!([found["line"], found["column"]]), json!(place));
        assert_eq!(found["expected"]["names"].as_array().unwrap().len(), 1);
        // The repair restores the original project and touches one file.
        assert_eq!(files(dir.path()), files(project().path()), "{to}");
    }
}

#[test]
fn a_dependent_module_can_settle_the_name() {
    // Either field fits inside `limit`. Only its caller needs an Int.
    let dir = project();
    let root = dir.path();
    replace(
        root,
        "aiv.toml",
        "[modules.rules] # reviewed\nexports = [\"quorum\"]",
        "[modules.rules]\nimports = [\"domain\"]\nexports = [\"quorum\", \"limit\"]",
    );
    write(
        root,
        "src/rules.aivl",
        &format!("{RULES}limit policy Policy = policy.minmum\n"),
    );
    replace(
        root,
        "src/main.aivl",
        "policy Policy = rules.quorum(count, policy.minimum)",
        "policy = rules.quorum(count, rules.limit(policy))",
    );
    let found = repaired(root, "name");
    assert_eq!(found["expected"], json!({"names":["minimum"]}));
}

#[test]
fn grouping_is_one_repair_with_the_same_edits_as_suggest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    write(
        root,
        "aiv.toml",
        "entry='main'\n[modules.main]\nexports=['main']\n",
    );
    let source = "// λ (a + b)\npub pure main() { (5 - 2) * ((4 + 8) - 1) }\n";
    write(root, "src/main.aivl", source);
    let suggested = success(&run(root, &["suggest"]));
    let found = repaired(root, "grouping");
    assert_eq!(found["actions"][0]["edits"], suggested["edits"]);
    assert_eq!(
        fs::read_to_string(root.join("src/main.aivl")).unwrap(),
        "// λ (a + b)\npub pure main() { {5 - 2} * {{4 + 8} - 1} }\n"
    );
}

/// A private operation of another module that holds a grant the caller lacks.
fn guarded(call: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    write(
        root,
        "aiv.toml",
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"rules\"]\n[modules.rules]\nexports = [\"safe\"]\nimports = [\"aiv/console\"]\ngrants = [\"Print\"]\n",
    );
    write(
        root,
        "src/rules.aivl",
        "safe!Print = print(\"safe\")\nsecret!Print = print(\"internal\")\n",
    );
    write(root, "src/main.aivl", &format!("main!Print = {call}\n"));
    dir
}

#[test]
fn a_call_never_obtains_its_own_approval() {
    let dir = guarded("rules.secret()");
    let found = decides(dir.path(), "T001");
    assert_eq!(
        found["expected"],
        json!({"manifest":"modules.rules.exports", "value":"secret"})
    );
    // A misspelled name returns to the approved operation, never to the private one.
    repaired(guarded("rules.saef()").path(), "name");
    let found = decides(guarded("rules.secert()").path(), "T001");
    assert_eq!(found["expected"], json!({"names":["safe"]}));
}

#[test]
fn a_missing_approval_names_its_manifest_entry_and_writes_nothing() {
    for (from, to, list, value, code) in [
        ("\"rules\", ", "", "main.imports", "rules", "T001"),
        (
            ", \"aiv/console\"",
            "",
            "main.imports",
            "aiv/console",
            "A002",
        ),
        ("\"main\", ", "", "main.exports", "main", "A009"),
        ("[\"quorum\"]", "[ ]", "rules.exports", "quorum", "T001"),
        (
            "exports = [\"quorum\"]\n",
            "",
            "rules.exports",
            "quorum",
            "T001",
        ),
        ("grants = [\"Print\"]\n", "", "main.grants", "Print", "E301"),
        (
            "exports = [\"main\", \"allowed\"]",
            "exports = [\"main\", \"allowed\"]\ncalls = []",
            "main.calls",
            "rules.quorum",
            "A010",
        ),
    ] {
        let dir = broken("aiv.toml", from, to);
        let found = decides(dir.path(), code);
        let list = format!("modules.{list}");
        assert_eq!(found["expected"], json!({"manifest":list, "value":value}));
        assert_eq!(found["file"], "src/main.aivl");
        let reason = found["actions"][0]["reason"].as_str().unwrap();
        assert!(
            reason.contains(&format!("ask the operator to add \"{value}\" to {list}.")),
            "{reason}"
        );
        assert!(!reason.contains("would then fail"), "{reason}");
    }
    // One entry can need another. Both belong to the operator.
    let dir = broken("aiv.toml", ", \"aiv/console\"]\ngrants = [\"Print\"]", "]");
    let found = decides(dir.path(), "A002");
    assert_eq!(found["expected"]["value"], "aiv/console");
    let reason = found["actions"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("would then fail with E301"), "{reason}");

    // An adapter outside Aiv is an approval too.
    let dir = broken(
        "src/main.aivl",
        "3, policy |> allowed announce",
        "announce(decimal.add(\"1\", \"2\"))",
    );
    let found = decides(dir.path(), "T001");
    assert_eq!(
        found["expected"],
        json!({"manifest":"modules.main.imports", "value":"aiv/external/decimal"})
    );
    // Two modules can share the qualifier. The operator knows which one is meant.
    let dir = broken("aiv.toml", "\"rules\", ", "");
    let root = dir.path();
    fs::create_dir(root.join("src/old")).unwrap();
    write(root, "src/old/rules.aivl", RULES);
    let manifest = fs::read_to_string(root.join("aiv.toml")).unwrap();
    write(
        root,
        "aiv.toml",
        &format!("{manifest}[modules.\"old/rules\"]\nexports = [\"quorum\"]\n"),
    );
    let found = decides(root, "T001");
    assert_eq!(found["expected"]["value"], json!(["old/rules", "rules"]));

    let dir = project();
    write(dir.path(), "src/extra.aivl", "one = 1\n");
    let found = decides(dir.path(), "A001");
    assert_eq!(
        found["expected"],
        json!({"manifest":"modules", "value":"extra"})
    );
}

// Only for old editions. The manifest no longer names one.
#[test]
fn gone_an_edition_has_its_own_failures() {
    let edition = |n| broken("aiv.toml", "entry = ", &format!("edition = {n}\nentry = "));
    let found = decides(edition(6).path(), "A000");
    assert_eq!(
        json!([found["line"], found["column"], found["expected"]]),
        json!([1, 1, {"edition":4}])
    );
    // Edition 3 rejects external adapters, which hides the failure without resolving it.
    let dir = edition(3);
    replace(dir.path(), "aiv.toml", ", \"aiv/console\"", "");
    let found = decides(dir.path(), "A002");
    assert_eq!(found["expected"]["value"], "aiv/console");
}

#[test]
fn a_manifest_failure_points_at_its_entry() {
    for (from, to, code, place, expected) in [
        (
            "[modules.domain]",
            "[modules.domain]\nx = [",
            "A000",
            (12, 6),
            None,
        ),
        (
            "[modules.domain]",
            "[modules.domain]\nexprts = []",
            "A000",
            (12, 1),
            None,
        ),
        (
            "entry = \"main\"",
            "entry = \"mian\"",
            "A005",
            (1, 1),
            Some(json!({"modules":["domain", "main", "rules"]})),
        ),
        (
            "\"rules\", ",
            "\"ruels\", ",
            "A005",
            (5, 22),
            Some(json!({"modules":["domain", "rules"]})),
        ),
        (
            "[modules.domain]",
            "[modules.domain]\n[modules.votes]",
            "A005",
            (12, 10),
            Some(json!({"file":"src/votes.aivl"})),
        ),
        ("\"Print\"", "\"Pritn\"", "A008", (6, 11), None),
    ] {
        let found = decides(broken("aiv.toml", from, to).path(), code);
        assert_eq!(
            json!([found["file"], found["line"], found["column"]]),
            json!(["aiv.toml", place.0, place.1]),
            "{to}"
        );
        if let Some(expected) = expected {
            assert_eq!(found["expected"], expected);
        }
        let reason = found["actions"][0]["reason"].as_str().unwrap();
        assert!(reason.contains("operator"), "{reason}");
    }
}

#[test]
fn the_contract_is_specific_to_the_failure() {
    for (line, expected) in [
        (
            "extra x Int = x(1)",
            json!({"type":"a function", "given":"Int"}),
        ),
        (
            "extra x Int = x.0",
            json!({"type":"a tuple", "given":"Int"}),
        ),
        ("extra x x = 1", json!({"unique":"x"})),
        ("extra x = double(x, 1)", json!({"arguments":1, "given":2})),
        (
            "extra x Int = x <> \"a\"",
            json!({"type":"String", "given":"Int"}),
        ),
    ] {
        let dir = project();
        write(dir.path(), "src/rules.aivl", &format!("{RULES}{line}\n"));
        assert_eq!(decides(dir.path(), "T001")["expected"], expected, "{line}");
    }
    let dir = project();
    write(dir.path(), "src/rules.aivl", &format!("{RULES}extra = (\n"));
    let found = decides(dir.path(), "P003");
    assert_eq!(found["expected"]["here"], "Expected a closing delimiter.");
    let dir = broken("src/domain.aivl", "label String)", "label String");
    let found = decides(dir.path(), "P003");
    assert_eq!(
        found["expected"]["here"],
        "Expected ',' or ')' after a type."
    );
}

#[test]
fn a_change_after_the_preview_is_refused_without_writes() {
    for (file, text) in [
        ("src/main.aivl", format!("{}\n", MAIN.replace("|> allowed", "|> alowed"))),
        ("src/rules.aivl", RULES.replace(">=", ">")),
        ("aiv.toml", format!("{POLICY}# revised\n")),
        ("decision.json", "{}".into()),
        (
            "product.toml",
            "requirement='Publish reviewed drafts.'\n[publication]\nminimum=2\ndistinct=true\ncurrent=true\nauthor_vote=false\ndelivery='inbox'\n".into(),
        ),
    ] {
        let dir = broken("src/main.aivl", "|> allowed", "|> alowed");
        let root = dir.path();
        let (base, found) = only(root);
        let id = found["actions"][0]["id"].as_str().unwrap();
        write(root, file, &text);
        let changed = files(root);
        let error = rejected(&apply(root, &base, id), "F001");
        assert!(error["message"].as_str().unwrap().contains("Preview again"));
        assert_eq!(files(root), changed, "{file}");

        // The new state gets its own identifiers. The old one stays unknown there.
        let next = preview(root);
        assert_ne!(next["base"], base, "{file}");
        rejected(&apply(root, &next["base"], id), "F002");
        assert_eq!(files(root), changed, "{file}");
    }
}

#[test]
fn unknown_and_reused_identifiers_are_refused_without_writes() {
    let dir = broken("src/main.aivl", "|> allowed", "|> alowed");
    let root = dir.path();
    let (base, found) = only(root);
    let id = found["actions"][0]["id"].as_str().unwrap();
    let before = files(root);
    for unknown in ["", "000000000000", &id[..11], &format!("{id}0")] {
        rejected(&apply(root, &base, unknown), "F002");
    }
    rejected(&apply(root, &json!("0"), id), "F001");
    // Neither half of a selection means anything alone.
    for args in [["repair", "--apply", id], ["repair", "--base", id]] {
        assert!(!run(root, &args).status.success());
    }
    assert_eq!(files(root), before);

    let after = report(&apply(root, &base, id));
    let fixed = files(root);
    rejected(&apply(root, &base, id), "F001");
    rejected(&apply(root, &after["base"], id), "F002");
    assert_eq!(files(root), fixed);
}

#[test]
fn decisions_get_no_repair() {
    // The types accept an inverted comparison, so there is nothing to report.
    let dir = broken("src/rules.aivl", "count >= minimum", "count < minimum");
    assert_eq!(preview(dir.path())["ok"], true);

    // A repair next to it leaves the comparison for the author's tests.
    replace(
        dir.path(),
        "src/main.aivl",
        "policy.minimum",
        "policy.minmum",
    );
    repaired(dir.path(), "name");
    let rules = fs::read_to_string(dir.path().join("src/rules.aivl")).unwrap();
    assert_eq!(rules, RULES.replace(">=", "<"));

    for (file, from, to, code) in [
        // A comparison, a connective, a negation, literals and a call shape.
        (
            "src/rules.aivl",
            "count >= minimum",
            "count >= \"2\"",
            "T001",
        ),
        (
            "src/rules.aivl",
            "count >= minimum",
            "count && minimum > 0",
            "T001",
        ),
        ("src/rules.aivl", "count >= minimum", "!count", "T001"),
        ("src/main.aivl", "  True ->", "  Treu ->", "T001"),
        (
            "src/main.aivl",
            "quorum(count, policy.minimum)",
            "quorum(count)",
            "T001",
        ),
        // The export is already listed. The definition is missing.
        ("src/main.aivl", "main!Print =", "mian!Print =", "A006"),
    ] {
        decides(broken(file, from, to).path(), code);
    }
}

#[test]
fn an_open_choice_or_a_missing_definition_stays_with_the_author() {
    // Both parameters are Int, so the types cannot choose.
    let dir = broken(
        "src/rules.aivl",
        "count >= minimum",
        "cuont >= minimum + count",
    );
    let found = decides(dir.path(), "T001");
    assert_eq!(found["expected"], json!({"names":["count", "minimum"]}));

    // More names than the Kit tries. The closest ones come first and nothing is chosen.
    let dir = broken(
        "src/rules.aivl",
        "count >= minimum",
        "dubble(count) >= minimum",
    );
    let mut rules = fs::read_to_string(dir.path().join("src/rules.aivl")).unwrap();
    for n in 0..130 {
        rules += &format!("helper_{n} n = n + {n}\n");
    }
    write(dir.path(), "src/rules.aivl", &rules);
    let found = decides(dir.path(), "T001");
    assert_eq!(found["expected"]["names"][0], "double");
}

#[test]
fn a_different_existing_name_is_listed_and_never_offered() {
    for (unknown, known) in [
        ("min_votes", "max_votes"),
        ("is_owner", "is_other"),
        ("valid", "invalid"),
        ("minimum_of", "maximum_of"),
    ] {
        let dir = broken(
            "src/rules.aivl",
            "count >= minimum",
            &format!("{unknown}(count - minimum)"),
        );
        let rules = fs::read_to_string(dir.path().join("src/rules.aivl")).unwrap();
        let rules = format!("{rules}{known} n = n < 0\n");
        write(dir.path(), "src/rules.aivl", &rules);
        let found = decides(dir.path(), "T001");
        assert_eq!(found["expected"], json!({"names":[known]}));
    }
    let dir = broken("src/domain.aivl", "minimum Int", "maximum Int");
    replace(dir.path(), "src/main.aivl", "minimum: 2", "maximum: 2");
    let found = decides(dir.path(), "T001");
    assert_eq!(found["expected"], json!({"names":["maximum"]}));
}

/// Break the call to `rules.quorum` and add one more module that main can or cannot import.
fn elsewhere(call: &str, main: &str, rules: &str, extra: &str) -> tempfile::TempDir {
    let dir = project();
    let root = dir.path();
    let policy = POLICY.replace(
        "exports = [\"quorum\"]",
        "exports = [\"quorum\", \"contract\"]",
    );
    write(root, "aiv.toml", &format!("{policy}{extra}"));
    write(root, "src/rules.aivl", &format!("{RULES}{rules}"));
    write(root, "src/main.aivl", &format!("{MAIN}{main}"));
    if !extra.is_empty() {
        write(root, "src/casual.aivl", "contract a b = a >= b\n");
    }
    replace(root, "src/main.aivl", "rules.quorum(", call);
    dir
}

#[test]
fn a_name_that_exists_elsewhere_is_never_replaced_by_a_neighbour() {
    let contract = "contract a b = a >= b\n";
    let contact = "contact a b Int = a != b\n";
    let casual = "[modules.casual]\nexports = [\"contract\"]\n";

    // The qualifier is a module that main does not import. Its neighbour is imported.
    let dir = elsewhere("casual.contract(", "", contract, casual);
    let root = dir.path();
    write(
        root,
        "src/causal.aivl",
        contact.replace("contact", "contract").as_str(),
    );
    let manifest = fs::read_to_string(root.join("aiv.toml")).unwrap();
    let manifest = manifest.replace("\"rules\", ", "\"rules\", \"causal\", ");
    let causal = "[modules.causal]\nexports = [\"contract\"]\n";
    write(root, "aiv.toml", &format!("{manifest}{causal}"));
    let found = decides(root, "T001");
    assert_eq!(
        found["expected"],
        json!({"manifest":"modules.main.imports", "value":"casual"})
    );

    // The qualifier is missing, and a local neighbour inverts the comparison.
    let dir = elsewhere("contract(", contact, contract, "");
    let found = decides(dir.path(), "T001");
    assert_eq!(found["expected"], json!({"names":["rules.contract"]}));

    // The qualifier is wrong, and that module has a neighbour.
    let dir = elsewhere("rules.contract(", "", contact, casual);
    let root = dir.path();
    replace(
        root,
        "aiv.toml",
        "\"quorum\", \"contract\"",
        "\"quorum\", \"contact\"",
    );
    let found = decides(root, "T001");
    assert_eq!(
        found["expected"],
        json!({"names":["casual.contract"], "manifest":"modules.main.imports", "value":"casual"})
    );
    let reason = found["actions"][0]["reason"].as_str().unwrap();
    assert!(
        reason.contains("add \"casual\" to modules.main.imports."),
        "{reason}"
    );
    replace(root, "aiv.toml", "\"rules\", ", "\"rules\", \"casual\", ");
    let found = decides(root, "T001");
    assert_eq!(found["expected"], json!({"names":["casual.contract"]}));

    // Somewhere else the name is only a parameter, a field or, in another case, a type.
    for (main, domain) in [
        ("other trial = trial <> \"!\"\n", ""),
        ("", "Task(trial Int)\n"),
        ("", "Trial = Of(Int)\n"),
        ("", ""),
    ] {
        let main_module = format!("{main}trail n = n + 2\n");
        let dir = elsewhere("rules.quorum(trial(1) + ", &main_module, contract, "");
        write(dir.path(), "src/domain.aivl", &format!("{DOMAIN}{domain}"));
        if main.is_empty() && domain.is_empty() {
            // Nothing else uses the name, so the same neighbour is a repair.
            repaired(dir.path(), "name");
            continue;
        }
        let found = decides(dir.path(), "T001");
        assert_eq!(found["expected"], json!({"names":["trail"]}));
        let reason = found["actions"][0]["reason"].as_str().unwrap();
        assert!(reason.contains("trial is already used at src/"), "{reason}");
    }
}

#[test]
fn a_missing_qualifier_names_the_qualified_candidate() {
    let found = decides(
        broken("src/main.aivl", "rules.quorum(", "quorum(").path(),
        "T001",
    );
    assert_eq!(found["expected"], json!({"names":["rules.quorum"]}));
    // A function of the Kit has a home too.
    let dir = broken(
        "src/main.aivl",
        "3, policy |> allowed announce",
        "announce(length(policy.label) > 2)",
    );
    let found = decides(dir.path(), "T001");
    assert_eq!(
        found["expected"],
        json!({"names":["text.length"], "manifest":"modules.main.imports", "value":"aiv/text"})
    );
    // A private function needs its own entry as well.
    let dir = broken("src/main.aivl", "rules.quorum(count, ", "double(");
    let found = decides(dir.path(), "T001");
    assert_eq!(found["expected"]["names"], json!([]));
    let dir = broken(
        "src/main.aivl",
        "3, policy |> allowed announce",
        "announce(double(3) > 2)",
    );
    let found = decides(dir.path(), "T001");
    assert_eq!(
        found["expected"],
        json!({"names":["rules.double"], "manifest":"modules.rules.exports", "value":"double"})
    );
    // With a second mistake nothing type-checks. The advice is still not to define it again.
    let dir = broken(
        "src/main.aivl",
        "rules.quorum(count, policy.minimum)",
        "quorum(count)",
    );
    let reason = decides(dir.path(), "T001")["actions"][0]["reason"].to_string();
    assert!(
        reason.contains("already used at modules.rules.exports"),
        "{reason}"
    );
}

// Only for old editions. The one syntax writes a type without its module.
#[test]
fn gone_a_type_without_its_module_names_the_qualified_one() {
    let edition = "edition = 4\nentry = ";
    let old = "pub type Reader { Reader(String) }\npub type Policy { Policy(minimum: Int, label: String) }\n";
    for main in [
        "main = Policy(2, \"two\").minimum\n",
        "main = domain.Policy(2, \"two\") |> size double\nsize policy:Policy = policy.minimum\ndouble n = n * 2\n",
    ] {
        let dir = broken("aiv.toml", "entry = ", edition);
        write(dir.path(), "src/domain.aivl", old);
        write(dir.path(), "src/main.aivl", main);
        let report = preview(dir.path());
        let found = &report["diagnostics"][0];
        assert_eq!(found["expected"], json!({"names":["domain.Policy"]}));
    }
}

#[test]
fn names_are_provisional_while_another_failure_hides_the_type() {
    let dir = broken(
        "src/main.aivl",
        "3, policy |> allowed",
        "3, polciy |> alowed",
    );
    let root = dir.path();
    let first = preview(root);
    let found = first["diagnostics"].as_array().unwrap();
    assert_eq!(found[0]["expected"]["provisional"], true, "{first}");
    assert!(found[1]["expected"].get("provisional").is_none());
    let reason = found[0]["actions"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("provisional"), "{reason}");
    let id = found[1]["actions"][0]["id"].as_str().unwrap();
    let next = report(&apply(root, &first["base"], id));
    assert_eq!(
        next["diagnostics"][0]["expected"],
        json!({"names":["policy"]})
    );
    assert_eq!(next["diagnostics"][0]["actions"][0]["action"], "repair");
}

#[test]
fn a_slip_is_repaired_when_the_name_is_known() {
    for (from, to) in [
        ("task.approved", "task.aproved"),
        ("task.title", "task.titel"),
        ("= Task(title", "= Tsk(title"),
    ] {
        let dir = project();
        let root = dir.path();
        let task = "Task(title String, approved Bool)\n";
        write(root, "src/domain.aivl", &format!("{DOMAIN}{task}"));
        let extra = "open task Task = !task.approved\nnamed task Task = task.title <> \"!\"\nmade = Task(title: \"a\", approved: True)\n";
        write(root, "src/main.aivl", &format!("{MAIN}{extra}"));
        success(&run(root, &["check", "--json"]));
        replace(root, "src/main.aivl", from, to);
        repaired(root, "name");
    }
}

#[test]
fn only_the_spelling_can_choose_a_type() {
    let dir = project();
    let line = |name: &str| format!("{RULES}extra x {name} = x\n");
    write(dir.path(), "src/rules.aivl", &line("Strng"));
    let found = repaired(dir.path(), "name");
    assert_eq!(found["expected"]["known_types"][0], "String");
    write(dir.path(), "src/rules.aivl", &line("Text"));
    let found = decides(dir.path(), "T001");
    assert!(found["expected"]["known_types"].as_array().unwrap().len() > 1);
}

#[test]
fn a_repair_marks_a_failure_it_reveals_or_causes() {
    // The only field fits inside `limit`, but its caller needs an Int.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    write(
        root,
        "aiv.toml",
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"domain\", \"rules\"]\n[modules.rules]\nexports = [\"limit\"]\nimports = [\"domain\"]\n[modules.domain]\n",
    );
    write(root, "src/domain.aivl", "Policy(label String)\n");
    write(
        root,
        "src/rules.aivl",
        "limit policy Policy = policy.lable\n",
    );
    write(
        root,
        "src/main.aivl",
        "main = rules.limit(Policy(\"two\")) + 1\n",
    );
    let (base, found) = only(root);
    let action = &found["actions"][0];
    assert_eq!(action["remaining"], json!(["T001 src/main.aivl:1:8"]));
    assert_eq!(action["new"], action["remaining"]);
    let after = report(&apply(root, &base, action["id"].as_str().unwrap()));
    // The write is confirmed, and the exit status still says that the project fails.
    assert_eq!(after["applied"], action["id"]);
    assert_eq!(after["ok"], false);
}

#[test]
fn several_failures_are_listed_and_repaired_one_at_a_time() {
    let dir = broken("src/main.aivl", "Policy(minimum: 2", "Polcy(minimum: 2");
    let root = dir.path();
    replace(root, "src/main.aivl", "policy.minimum", "policy.minmum");
    let first = preview(root);
    let found = first["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{first}");
    assert_eq!(
        found[0]["actions"][0]["remaining"],
        json!(["T001 src/main.aivl:4:58"])
    );
    // The preview already listed it.
    assert!(found[0]["actions"][0].get("new").is_none());
    let id = |found: &Value| found["actions"][0]["id"].as_str().unwrap().to_owned();
    let next = report(&apply(root, &first["base"], &id(&found[0])));
    assert_eq!(next["ok"], false);
    // The second identifier belongs to the state before the first write.
    rejected(&apply(root, &first["base"], &id(&found[1])), "F001");
    rejected(&apply(root, &next["base"], &id(&found[1])), "F002");
    let last = report(&apply(root, &next["base"], &id(&next["diagnostics"][0])));
    assert_eq!(last["ok"], true);
    assert_eq!(files(root), files(project().path()));
}

#[test]
fn the_fingerprint_is_the_ticket_base() {
    let dir = project();
    let ticket = success(&run(dir.path(), &["ticket", "main.allowed"]));
    let clean = preview(dir.path());
    assert_eq!(clean["ok"], true);
    assert_eq!(clean["base"], ticket["base"]);
}

/// Two failures with one repair each, so either can be applied first.
fn two() -> (tempfile::TempDir, Value, Vec<String>) {
    let dir = broken("src/main.aivl", "|> allowed", "|> alowed");
    replace(
        dir.path(),
        "src/main.aivl",
        "policy.minimum",
        "policy.minmum",
    );
    let first = preview(dir.path());
    let found = first["diagnostics"].as_array().unwrap();
    let ids = found
        .iter()
        .map(|d| d["actions"][0]["id"].as_str().unwrap().to_owned());
    let ids: Vec<_> = ids.collect();
    assert_eq!(ids.len(), 2);
    (dir, first["base"].clone(), ids)
}

#[cfg(unix)]
#[test]
fn a_repair_waits_for_the_project_lock_and_checks_again() {
    let dir = broken("src/main.aivl", "|> allowed", "|> alowed");
    let root = dir.path();
    let (base, found) = only(root);
    let lock = fs::File::open(root).unwrap();
    lock.lock().unwrap();
    let mut waiting = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(["repair", ".", "--base", base.as_str().unwrap(), "--apply"])
        .arg(found["actions"][0]["id"].as_str().unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_secs(2));
    assert!(waiting.try_wait().unwrap().is_none(), "ignored the lock");
    // The holder of the lock changes the project first.
    replace(root, "src/main.aivl", "policy.minimum", "2");
    let changed = files(root);
    lock.unlock().unwrap();
    rejected(&waiting.wait_with_output().unwrap(), "F001");
    assert_eq!(files(root), changed);
}

#[cfg(unix)]
#[test]
fn a_refused_write_says_what_it_waited_for() {
    let dir = broken("src/main.aivl", "|> allowed", "|> alowed");
    let root = dir.path();
    let (base, found) = only(root);
    let id = found["actions"][0]["id"].as_str().unwrap();
    let before = files(root);
    let lock = fs::File::open(root).unwrap();
    lock.lock().unwrap();
    let error = rejected(&apply(root, &base, id), "F003");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("lock on the project directory")
    );
    // A preview needs no lock.
    assert_eq!(preview(root)["base"], base);
    lock.unlock().unwrap();

    // Like every other output, the new file never leaves the project through a link.
    let other = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(other.path(), root.join("build")).unwrap();
    rejected(&apply(root, &base, id), "B003");
    assert_eq!(files(root), before);
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
}

#[test]
fn concurrent_repairs_with_one_base_apply_once() {
    for _ in 0..8 {
        let (dir, base, ids) = two();
        let root = dir.path();
        let out: Vec<_> = thread::scope(|scope| {
            let runs: Vec<_> = ids
                .iter()
                .map(|id| scope.spawn(|| apply(root, &base, id)))
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        let (done, refused): (Vec<_>, Vec<_>) = out.iter().partition(|o| o.stderr.is_empty());
        assert_eq!((done.len(), refused.len()), (1, 1), "{out:?}");
        assert!(ids.iter().any(|id| report(done[0])["applied"] == **id));
        rejected(refused[0], "F001");
        assert_eq!(preview(root)["diagnostics"].as_array().unwrap().len(), 1);
    }
}

#[cfg(unix)]
#[test]
fn a_write_replaces_the_file_whole_and_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = broken("src/main.aivl", "|> allowed", "|> alowed");
    let path = dir.path().join("src/main.aivl");
    let before = fs::read_to_string(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    // A reader that opened the file earlier never sees a partial write.
    let mut reader = fs::File::open(&path).unwrap();
    repaired(dir.path(), "name");
    assert_eq!(std::io::read_to_string(&mut reader).unwrap(), before);
    assert_ne!(fs::read_to_string(&path).unwrap(), before);
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}
