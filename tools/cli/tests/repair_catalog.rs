//! Discover diagnostics from source, including the native runner, without running a project.
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

const CANARY: &str = "private_repair_catalog_canary";

fn collect_codes(dir: &Path, codes: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        let path = entry.path();
        if kind.is_dir() {
            collect_codes(&path, codes);
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("rs" | "cpp")
            )
        {
            // Rust uses standalone literals. The C++ runner embeds the code in "R014 · ...".
            let source = fs::read_to_string(path).unwrap();
            for literal in source.split('"') {
                let code = literal.split_once(" · ").map_or(literal, |(id, _)| id);
                let Some(i) = code.find(|c: char| c.is_ascii_digit()) else {
                    continue;
                };
                let (prefix, number) = code.split_at(i);
                if !prefix.is_empty()
                    && prefix.bytes().all(|c| c.is_ascii_uppercase())
                    && number.len() >= 2
                    && number.bytes().all(|c| c.is_ascii_digit())
                {
                    codes.insert(code.to_owned());
                }
            }
        }
    }
}

fn broken_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in ["aiv.toml", "product.toml", "src/main.aivl"] {
        fs::write(dir.path().join(file), format!("{CANARY} = [")).unwrap();
    }
    dir
}

fn query(root: &Path, args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .env_clear()
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    for stream in [&output.stdout, &output.stderr] {
        assert!(
            !String::from_utf8_lossy(stream).contains(CANARY),
            "{args:?}"
        );
    }
    assert_eq!(output.status.success(), success, "{args:?} {output:?}");
    let (data, other) = if success {
        (output.stdout, output.stderr)
    } else {
        (output.stderr, output.stdout)
    };
    assert!(other.is_empty(), "{args:?}");
    let response: Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(response["ok"], success, "{args:?}");
    assert!(response.get("source").is_none(), "{args:?}");
    response
}

#[test]
fn each_diagnostic_has_a_short_project_independent_repair() {
    let mut codes = BTreeSet::new();
    collect_codes(Path::new("../../compiler/transition/src"), &mut codes);
    // Guard both literal formats before adding identifiers from the Kit itself.
    for code in ["R010", "R014", "N004"] {
        assert!(codes.contains(code), "missed transition diagnostic {code}");
    }
    let mut frontend = BTreeSet::new();
    collect_codes(Path::new("../../compiler/frontend/src"), &mut frontend);
    for code in ["P003", "P004", "A002"] {
        assert!(frontend.contains(code), "missed frontend diagnostic {code}");
    }
    codes.extend(frontend);
    collect_codes(Path::new("src"), &mut codes);
    for code in ["P005", "E201", "IO01", "ID01", "DOC01", "PUB01"] {
        assert!(codes.contains(code), "missed Kit diagnostic {code}");
    }

    let root = broken_project();
    let tokenizer = tiktoken_rs::o200k_base_singleton();
    let mut longest = (0, "");
    for code in &codes {
        let reply = query(root.path(), &["teach", "--error", code], true);
        assert!(reply["operation"].is_null(), "{code}");
        let card = reply["markdown"].as_str().unwrap();
        let (_, repair) = card
            .split_once(code)
            .unwrap_or_else(|| panic!("missing diagnostic identifier {code}"));
        assert!(!repair.trim().is_empty(), "{code} needs a repair");
        assert!(!repair.contains(&format!("teach --error {code}")), "{code}");
        // Check essential actions where an unqualified retry could violate a contract.
        let safeguard = match code.as_str() {
            "C006" => Some("fresh ticket"),
            "F001" | "F003" => Some("nothing was written"),
            "L004" => Some("cancel"),
            "P404" => Some("stop serving"),
            "Q502" => Some("delivery key"),
            _ => None,
        };
        if let Some(action) = safeguard {
            assert!(
                repair.to_ascii_lowercase().contains(action),
                "{code} needs {action}"
            );
        }
        let tokens = tokenizer.encode_ordinary(card).len();
        assert!(tokens <= 128, "{code} returned {tokens} o200k tokens");
        longest = longest.max((tokens, code.as_str()));

        if ["ID", "PUB", "DOC", "SPEC"]
            .iter()
            .any(|prefix| code.starts_with(prefix))
        {
            let advice = query(root.path(), &["advise", "--explain", code], true);
            let rule = &advice["findings"][0];
            assert_eq!(rule["code"], code.as_str());
            for key in ["path", "action"] {
                let expected = rule[key].as_str().unwrap();
                assert!(
                    !expected.is_empty() && repair.contains(expected),
                    "{code} {key}"
                );
            }
        }
    }
    eprintln!(
        "{} repairs, longest {} o200k tokens ({})",
        codes.len(),
        longest.0,
        longest.1
    );
}

#[test]
fn unknown_diagnostics_and_partial_rule_names_still_fail_closed() {
    let root = broken_project();
    for code in ["X999", "DOC", "PUB01extra", "ID01extra"] {
        let error = query(root.path(), &["teach", "--error", code], false);
        assert_eq!(error["code"], "C001", "{code}");
        assert!(error.get("markdown").is_none(), "{code}");
    }
}

#[test]
fn each_explained_diagnostic_is_printed_by_some_source() {
    // The explanations are the arms of one match in teach.rs, and those of a finding are in advice.rs.
    let explained = fs::read_to_string("src/teach.rs").unwrap();
    let mut known = BTreeSet::new();
    let copy = tempfile::tempdir().unwrap();
    fs::write(copy.path().join("teach.rs"), explained).unwrap();
    collect_codes(copy.path(), &mut known);
    assert!(known.contains("T006") && known.contains("X107"));

    let mut printed = BTreeSet::new();
    collect_codes(Path::new("../../compiler/transition/src"), &mut printed);
    collect_codes(Path::new("../../compiler/frontend/src"), &mut printed);
    for entry in fs::read_dir("src").unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_codes(&path, &mut printed);
        } else if path.file_name().is_some_and(|name| name != "teach.rs") {
            fs::copy(&path, copy.path().join("teach.rs")).unwrap();
            collect_codes(copy.path(), &mut printed);
        }
    }
    let unused: Vec<_> = known.difference(&printed).collect();
    assert!(unused.is_empty(), "{unused:?}");
}

#[test]
fn an_explanation_is_about_what_the_kit_refused() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("src")).unwrap();
    fs::write(root.path().join("src/main.aivl"), "main = 1\n").unwrap();
    fs::write(root.path().join("aiv.toml"), "entry = \n").unwrap();
    let machine = Path::new("../../examples/arm64").canonicalize().unwrap();
    let machine = machine.to_str().unwrap();
    // The native Kit accepts a Machine program.
    let refused = [(".", "A000", "aiv.toml"), (machine, "N001", "Machine")];
    let kits = if cfg!(feature = "native") { 1 } else { 2 };
    let mut silent = Vec::new();
    for (project, code, about) in &refused[..kits] {
        let error = query(root.path(), &["check", project], false);
        assert_eq!(error["code"], *code);
        assert!(error["message"].as_str().unwrap().contains(about));
        let card = query(root.path(), &["teach", "--error", code], true);
        if !card["markdown"].as_str().unwrap().contains(about) {
            silent.push(*code);
        }
    }
    assert!(silent.is_empty(), "{silent:?}");
}

/// Whoever records reads the code alone. One of the two says that nothing happened, and the
/// other that a second request can charge twice.
#[test]
fn a_request_that_may_have_left_has_a_code_of_its_own() {
    let root = broken_project();
    let card = |code: &str| {
        let answer = query(root.path(), &["teach", "--error", code], true);
        answer["markdown"].as_str().unwrap().to_owned()
    };
    assert!(card("U010").contains("Nothing was sent"));
    assert!(card("U024").contains("repeating it can charge twice"));
    let source = fs::read_to_string("src/contract/record.rs").unwrap();
    // Every sentence that says that the request left comes with that code.
    for (at, _) in source.match_indices("\"The request left") {
        let before = &source[..at];
        let call = before.rfind("left(").max(before.rfind("wrong("));
        assert_eq!(call, before.rfind("left("), "{}", &source[at..at + 60]);
    }
}
