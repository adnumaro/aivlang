//! Offline control. Run cargo test --offline --locked --test witness_synthesis -- --nocapture.
//! At execution time a complete reviewed table replaces model authoring. Its
//! correctness and the cost of obtaining it remain separate questions.
//! No new Kit syntax, deployment, authorization provider or blind human trial.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const OP: &str = "main.allow";
const INPUTS: [&str; 5] = ["owner", "member", "invited", "verified", "blocked"];
const HEADER: &str = "allow owner member invited verified blocked =";
const CONSTANT: &str = "allow owner Bool member Bool invited Bool verified Bool blocked Bool =";
// Lexicographic order, false before true. Both tables allow nine of 32 cases.
// The second grants the exception to a non-member instead of a member.
const REVIEWED: &str = "00000000000000101010101010101010";
const FAULTY: &str = "00000010000000001010101010101010";

// Separate product reference. No table, input ordinals or emitter are used here.
const REFERENCE: &str = "allow owner member invited verified blocked =
  blocked -> False
  owner -> True
  _ -> member && invited && verified
";

// Emit the true paths of a fixed-order decision tree. Collapse constant
// subtrees and skip a test if either value leads to the same subtable.
// This simple reduction has exponential worst-case size.
fn paths(names: &[&str], bits: &[u8], conditions: &mut Vec<String>, rows: &mut String) {
    if bits.iter().all(|&b| b == b'0') {
        return;
    }
    if bits.iter().all(|&b| b == b'1') {
        rows.push_str(&format!("  {} -> True\n", conditions.join(" && ")));
        return;
    }
    let (low, high) = bits.split_at(bits.len() / 2);
    if low == high {
        paths(&names[1..], low, conditions, rows);
    } else {
        for (condition, branch) in [(format!("!{}", names[0]), low), (names[0].to_owned(), high)] {
            conditions.push(condition);
            paths(&names[1..], branch, conditions, rows);
            conditions.pop();
        }
    }
}

fn synthesize(table: &str) -> String {
    assert_eq!(table.len(), 1 << INPUTS.len());
    assert!(table.bytes().all(|b| matches!(b, b'0' | b'1')));
    if !table.contains('0') {
        return format!("{CONSTANT} True\n");
    }
    if !table.contains('1') {
        return format!("{CONSTANT} False\n");
    }
    let mut source = format!("{HEADER}\n");
    paths(&INPUTS, table.as_bytes(), &mut vec![], &mut source);
    source.push_str("  _ -> False\n");
    source
}

fn project(predicate: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "entry='main'\n[modules.main]\nexports=['main','allow']\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.aivl"),
        format!("main = Nil\n{predicate}"),
    )
    .unwrap();
    dir
}

fn kit(args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    let (result, empty) = if success {
        (out.stdout, out.stderr)
    } else {
        (out.stderr, out.stdout)
    };
    assert!(empty.is_empty(), "{empty:?}");
    serde_json::from_slice(&result).unwrap()
}

// --expect with empty changes enforces exact agreement with a reference.
// Starting instead from False with explicit approvals verifies table fidelity.
fn gate(old: &Path, candidate: &Path, allow: Value, success: bool) -> Value {
    let dir = tempdir().unwrap();
    let file = dir.path().join("review.json");
    let base = kit(&["ticket", OP, old.to_str().unwrap()], true);
    let review = json!({"baseline_base":base["base"], "operation":OP, "parameters":INPUTS,
        "allow":allow, "deny":[]});
    fs::write(&file, review.to_string()).unwrap();
    kit(
        &[
            "witness",
            OP,
            candidate.to_str().unwrap(),
            "--against",
            old.to_str().unwrap(),
            "--expect",
            file.to_str().unwrap(),
        ],
        success,
    )
}

#[test]
fn compilation_can_reproduce_a_bad_review_exactly() {
    let none = project(&format!("{CONSTANT} False\n"));
    let reference = project(REFERENCE);
    let count = |s: &str| tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len();
    // Count just the exported predicate, including its type header and LF.
    // The raw bit string excludes the required legend. These are source
    // sizes, excluding review effort, model billing, scaffolding and tools.
    println!(
        "Reference predicate: {} o200k_base tokens",
        count(REFERENCE)
    );
    for (name, table, correct) in [("reviewed", REVIEWED, true), ("faulty", FAULTY, false)] {
        let generated = synthesize(table);
        assert_eq!(generated, synthesize(table));
        let candidate = project(&generated);
        // Ordinal decoding is separate from the emitter's recursive splits.
        let approved = table
            .bytes()
            .enumerate()
            .filter(|(_, b)| *b == b'1')
            .map(|(i, _)| {
                (0..INPUTS.len())
                    .rev()
                    .map(|bit| i & (1 << bit) != 0)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let exact = gate(none.path(), candidate.path(), json!(approved), true);
        assert_eq!(exact["expectation"]["status"], "match");
        assert_eq!(exact["cases"], 32);
        assert_eq!(exact["changed"], 9);

        let compared = gate(reference.path(), candidate.path(), json!([]), correct);
        if correct {
            assert_eq!(compared["cases"], 32);
            assert_eq!(compared["changed"], 0);
        } else {
            assert_eq!(compared["code"], "W007");
            let d = &compared["details"];
            assert_eq!(d["cases"], 32);
            assert_eq!(d["unexpected"], 2);
            assert_eq!(
                d["first_unexpected"],
                json!({
                    "inputs":[false,false,true,true,false],"before":false,"expected":false,"after":true
                })
            );
        }
        println!(
            "{name}: raw bits {} tokens, generated predicate {} tokens, 9/32 allowed, reference match {correct}\n{generated}",
            count(table),
            count(&generated)
        );
    }
}
