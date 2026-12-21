//! A failing project gets one checked action per diagnostic. Applying a repair
//! writes one file, or nothing when the project changed after the preview.
use serde_json::{Value, json};
use std::process::{Command, Output};
use std::{collections::BTreeMap, fs, path::Path};

const POLICY: &str = r#"edition = 4
entry = "main"

[modules.main]
exports = ["main", "allowed"]
imports = ["domain", "rules", "aiv/console"]
grants = ["Print"]

[modules.rules] # reviewed
exports = ["quorum"]

[modules.domain]
"#;
const DOMAIN: &str = "pub type Reader { Reader(String) }
pub type Policy { Policy(minimum: Int, label: String) }
";
const RULES: &str = "quorum count minimum = count >= minimum
double n = n * 2
";
const MAIN: &str = r#"main!Print =
  let policy = domain.Policy(2, "two")
  announce(allowed(3, policy))
allowed count policy:domain.Policy = rules.quorum(count, policy.minimum)
announce permit!Print = case permit
  True -> ~p"allowed"
  False -> ~p"denied"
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

fn preview(root: &Path) -> Value {
    success(&run(root, &["repair"]))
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
    assert_eq!(report["checked"], false);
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
    let after = success(&apply(root, &base, id));
    assert_eq!(after["checked"], true, "{after}");
    assert_eq!(after["applied"], id);
    assert_eq!(after["diagnostics"], json!([]));
    assert_ne!(after["base"], base);
    success(&run(root, &["check", "--json"]));
    found
}

#[test]
fn a_misspelled_name_returns_to_the_only_one_the_types_accept() {
    for (file, from, to, place) in [
        // A local value, a record field, a function, a qualifier and imported members.
        ("src/main.aivl", "policy.minimum", "polcy.minimum", (4, 58)),
        ("src/main.aivl", "policy.minimum", "policy.minimun", (4, 65)),
        ("src/main.aivl", "(allowed(3", "(alowed(3", (3, 12)),
        ("src/main.aivl", "rules.quorum", "ruels.quorum", (4, 38)),
        ("src/main.aivl", "rules.quorum", "rules.qourum", (4, 44)),
        (
            "src/main.aivl",
            "domain.Policy(2",
            "domain.Polcy(2",
            (2, 23),
        ),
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
        &format!("{RULES}limit policy:domain.Policy = policy.minimun\n"),
    );
    replace(
        root,
        "src/main.aivl",
        "policy.minimum",
        "rules.limit(policy)",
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

#[test]
fn a_missing_import_or_export_changes_only_its_list() {
    for (from, to, class, list, value, code) in [
        ("\"rules\", ", "", "import", "main.imports", "rules", "T001"),
        (
            ", \"aiv/console\"",
            "",
            "import",
            "main.imports",
            "aiv/console",
            "A002",
        ),
        ("\"main\", ", "", "export", "main.exports", "main", "A009"),
        (
            "[\"quorum\"]",
            "[ ]",
            "export",
            "rules.exports",
            "quorum",
            "T001",
        ),
        (
            "exports = [\"quorum\"]\n",
            "",
            "export",
            "rules.exports",
            "quorum",
            "T001",
        ),
    ] {
        let dir = broken("aiv.toml", from, to);
        let root = dir.path();
        let found = repaired(root, class);
        assert_eq!(found["code"], code);
        assert_eq!(
            found["expected"],
            json!({"manifest":format!("modules.{list}"), "value":value})
        );
        assert_eq!(found["actions"][0]["edits"].as_array().unwrap().len(), 1);
        // List order aside, the manifest is the approved one and keeps its comment.
        let text = fs::read_to_string(root.join("aiv.toml")).unwrap();
        assert!(text.contains("# reviewed"));
        let sorted = |text: &str| {
            let mut table: toml::Table = text.parse().unwrap();
            for (_, module) in table["modules"].as_table_mut().unwrap() {
                for (_, list) in module.as_table_mut().unwrap() {
                    list.as_array_mut()
                        .unwrap()
                        .sort_by_key(ToString::to_string);
                }
            }
            table
        };
        assert_eq!(sorted(&text), sorted(POLICY), "{to}");
        write(root, "aiv.toml", POLICY);
        assert_eq!(files(root), files(project().path()));
    }
}

#[test]
fn a_change_after_the_preview_is_refused_without_writes() {
    for (file, text) in [
        ("src/main.aivl", format!("{}\n", MAIN.replace("(allowed(3", "(alowed(3"))),
        ("src/rules.aivl", RULES.replace(">=", ">")),
        ("aiv.toml", format!("{POLICY}# revised\n")),
        ("decision.json", "{}".into()),
        (
            "product.toml",
            "requirement='Publish reviewed drafts.'\n[publication]\nminimum=2\ndistinct=true\ncurrent=true\nauthor_vote=false\ndelivery='inbox'\n".into(),
        ),
    ] {
        let dir = broken("src/main.aivl", "(allowed(3", "(alowed(3");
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
    let dir = broken("src/main.aivl", "(allowed(3", "(alowed(3");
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

    let after = success(&apply(root, &base, id));
    let fixed = files(root);
    rejected(&apply(root, &base, id), "F001");
    rejected(&apply(root, &after["base"], id), "F002");
    assert_eq!(files(root), fixed);
}

#[test]
fn decisions_get_no_repair() {
    // The types accept an inverted comparison, so there is nothing to report.
    let dir = broken("src/rules.aivl", "count >= minimum", "count < minimum");
    let report = preview(dir.path());
    assert_eq!(report["checked"], true);
    assert_eq!(report["diagnostics"], json!([]));

    // A repair next to it leaves the comparison for the author's tests.
    replace(
        dir.path(),
        "src/main.aivl",
        "policy.minimum",
        "policy.minimun",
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
        // Permissions and grants.
        ("aiv.toml", "grants = [\"Print\"]\n", "", "E301"),
        (
            "aiv.toml",
            "exports = [\"main\", \"allowed\"]",
            "exports = [\"main\", \"allowed\"]\ncalls = []",
            "A010",
        ),
    ] {
        decides(broken(file, from, to).path(), code);
    }
    // An import alone cannot carry the capability it would need.
    let dir = broken("aiv.toml", ", \"aiv/console\"]\ngrants = [\"Print\"]", "]");
    let found = decides(dir.path(), "A002");
    assert_eq!(found["expected"]["value"], "aiv/console");
    let reason = found["actions"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("E301"), "{reason}");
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

    // `invalid` fits the type and inverts the meaning. It is not a misspelling.
    let dir = project();
    replace(
        dir.path(),
        "src/rules.aivl",
        "count >= minimum",
        "valid(count - minimum)",
    );
    let rules = fs::read_to_string(dir.path().join("src/rules.aivl")).unwrap();
    write(
        dir.path(),
        "src/rules.aivl",
        &format!("{rules}invalid n = n < 0\n"),
    );
    let found = decides(dir.path(), "T001");
    assert_eq!(found["expected"], json!({"names":["invalid"]}));
}

#[test]
fn several_failures_are_listed_and_repaired_one_at_a_time() {
    let dir = broken("src/main.aivl", "domain.Policy(2", "domain.Polcy(2");
    let root = dir.path();
    replace(root, "src/main.aivl", "policy.minimum", "policy.minimun");
    let first = preview(root);
    let found = first["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{first}");
    assert_eq!(
        found[0]["actions"][0]["remaining"],
        json!(["T001 src/main.aivl:4:65"])
    );
    let id = |found: &Value| found["actions"][0]["id"].as_str().unwrap().to_owned();
    let next = success(&apply(root, &first["base"], &id(&found[0])));
    assert_eq!(next["checked"], false);
    // The second identifier belongs to the state before the first write.
    rejected(&apply(root, &first["base"], &id(&found[1])), "F001");
    rejected(&apply(root, &next["base"], &id(&found[1])), "F002");
    let last = success(&apply(root, &next["base"], &id(&next["diagnostics"][0])));
    assert_eq!(last["checked"], true);
    assert_eq!(files(root), files(project().path()));
}

#[test]
fn the_fingerprint_is_the_ticket_base() {
    let dir = project();
    let ticket = success(&run(dir.path(), &["ticket", "main.allowed"]));
    let clean = preview(dir.path());
    assert_eq!(clean["checked"], true);
    assert_eq!(clean["base"], ticket["base"]);
}

#[cfg(unix)]
#[test]
fn a_write_keeps_the_file_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = broken("src/main.aivl", "(allowed(3", "(alowed(3");
    let path = dir.path().join("src/main.aivl");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    repaired(dir.path(), "name");
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}
