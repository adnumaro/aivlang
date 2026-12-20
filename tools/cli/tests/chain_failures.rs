//! A spelling can be shorter without catching a dropped transformation.
//! Enumerate single lexer-token omissions in the computation only. The
//! entry, print, original signatures and independent expected output stay fixed.
use aiv_core::parse::lexer::make_equation_tokenizer;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

const STEPS: &str = r#"
one s = s <> "1"
two s = s <> "2"
three s = s <> "3"
four s = s <> "4"
five s = s <> "5"
six s = s <> "6"
"#;

// An existing language mechanism can make a skipped step a type error.
// The signatures and wrappers cost extra source and need separate review.
const TYPED: &str = r#"
First = First(String)
Second = Second(String)
Third = Third(String)
Fourth = Fourth(String)
Fifth = Fifth(String)
one s = First(s <> "1")
two x = case x
  First(s) -> Second(s <> "2")
three x = case x
  Second(s) -> Third(s <> "3")
four x = case x
  Third(s) -> Fourth(s <> "4")
five x = case x
  Fourth(s) -> Fifth(s <> "5")
six x = case x
  Fifth(s) -> s <> "6"
"#;

fn execute(root: &Path) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("run")
        .current_dir(root)
        .env("ERL_FLAGS", "+S 1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output.stdout
}

fn check(root: &Path) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["check", "--json"])
        .current_dir(root)
        .output()
        .unwrap();
    let result: Value = serde_json::from_slice(if output.status.success() {
        &output.stdout
    } else {
        &output.stderr
    })
    .unwrap();
    assert_eq!(output.status.success(), result["ok"]);
    result
}

#[test]
fn dropping_a_same_typed_step_needs_a_behavioral_or_contract_check() {
    for (edition, expr, expected_tokens) in [
        (3, r#"six(five(four(three(two(one("0"))))))"#, 19),
        (4, r#""0" |> one two three four five six"#, 8),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        let manifest = format!(
            "edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n"
        );
        let require_three = format!("{manifest}[intent.'main.main']\nvia='main.three'\n");
        let write = |e: &str, steps: &str| {
            let rhs = if edition == 3 {
                format!("~p({e})")
            } else {
                format!("{e} ~p")
            };
            fs::write(
                root.join("src/main.aivl"),
                format!("main!Print = {rhs}{steps}"),
            )
            .unwrap();
        };
        if edition == 4 {
            write(expr, TYPED);
            fs::write(root.join("aiv.toml"), &manifest).unwrap();
            assert_eq!(execute(root), b"0123456\n");
            let enc = tiktoken_rs::o200k_base_singleton();
            println!(
                "Helper tokens, plain {} and nominal {}",
                enc.encode_ordinary(STEPS).len(),
                enc.encode_ordinary(TYPED).len()
            );
        }
        write(expr, STEPS);
        fs::write(root.join("aiv.toml"), &require_three).unwrap();
        assert_eq!(execute(root), b"0123456\n");
        let tokens: Vec<_> = make_equation_tokenizer(expr)
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(tokens.len(), expected_tokens);
        let mut missed = Vec::new();
        let mut caught = Vec::new();
        for (start, _, end) in tokens {
            let removed = &expr[start as usize..end as usize];
            let mut candidate = expr.to_owned();
            candidate.replace_range(start as usize..end as usize, "");
            write(&candidate, STEPS);
            fs::write(root.join("aiv.toml"), &manifest).unwrap();
            let report = check(root);
            if report["ok"] == false {
                assert!(
                    matches!(
                        report["code"].as_str(),
                        Some("T001" | "P003" | "P005" | "P007")
                    ),
                    "{report}"
                );
                continue;
            }
            assert_ne!(execute(root), b"0123456\n", "{candidate}");
            if edition == 4 {
                write(&candidate, TYPED);
                let typed = check(root);
                assert_eq!(typed["code"], "T001", "{candidate}: {typed}");
                write(&candidate, STEPS);
            }
            missed.push(removed);
            fs::write(root.join("aiv.toml"), &require_three).unwrap();
            let guarded = check(root);
            if guarded["ok"] == false {
                assert_eq!(guarded["code"], "D001");
                caught.push(removed);
            }
        }
        missed.sort_unstable();
        assert_eq!(missed, ["five", "four", "one", "six", "three", "two"]);
        assert_eq!(caught, ["three"]);
        println!(
            "Edition {edition}: {expected_tokens} deletions, {} rejected, {} wrong outputs, {} wrong outputs with one required stage.",
            expected_tokens - missed.len(),
            missed.len(),
            missed.len() - caught.len()
        );
    }
}
