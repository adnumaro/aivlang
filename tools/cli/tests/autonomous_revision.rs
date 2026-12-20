//! Offline replay. The Aiv oracle owns the decisions. Rust supplies only the
//! frozen input product, exact author submissions and mutation checks.
use serde_json::{Value, json};
use std::io::{Seek, Write};
use std::{fs, process::Stdio};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const MANIFEST: &str = include_str!("../../../bench/revision/app.toml");
const ORACLE_MANIFEST: &str = include_str!("../../../bench/revision/oracle/aiv.toml");
const ORACLE: &str = include_str!("../../../bench/revision/oracle/src/main.aivl");

fn evaluate(manifest: &str, source: &str, inputs: &[Value]) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    // The full batch exceeds a pipe buffer on several platforms.
    let mut stream = tempfile::tempfile().unwrap();
    for input in inputs {
        writeln!(stream, "{input}").unwrap();
    }
    stream.rewind().unwrap();
    let result = aivlang::beam_command(KIT, &[])
        .arg("run")
        .arg(dir.path())
        .stdin(Stdio::from(stream))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let rows: Vec<_> = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), inputs.len());
    rows
}

fn matrix(phase: usize) -> Vec<Value> {
    let mut axes = vec![
        ("operation", json!(["publish", "reply", "other"])),
        ("editor", json!([false, true])),
        ("receipt", json!(["own", "none", "foreign"])),
        ("approvals", json!([0, 1, 2, 3, 4])),
        ("revision", json!([1, 2, 3])),
        ("request", json!([1, 2, 3])),
    ];
    let mut fixed = json!({"current":2, "latest":2});
    if phase == 2 {
        fixed["open"] = 2.into();
        axes.push(("view", json!([1, 2, 3])));
    }
    let mut rows = vec![fixed];
    for (field, values) in axes {
        let mut expanded = vec![];
        for row in rows {
            for value in values.as_array().unwrap() {
                let mut input = row.clone();
                input[field] = value.clone();
                expanded.push(input);
            }
        }
        rows = expanded;
    }
    rows
}

fn truth(phase: usize, inputs: &[Value]) -> Vec<Value> {
    let mut tagged = inputs.to_vec();
    for row in &mut tagged {
        row["phase"] = phase.into();
    }
    evaluate(ORACLE_MANIFEST, ORACLE, &tagged)
}

#[test]
fn the_unannounced_revision_preserves_receipts_and_rejects_stale_replies() {
    let mut sources = vec![];
    for (phase, raw) in [
        (1, include_str!("../../../bench/revision/initial.json")),
        (2, include_str!("../../../bench/revision/revised.json")),
    ] {
        let reply: Value = serde_json::from_str(raw).unwrap();
        let body = reply["source"].as_str().unwrap();
        for field in ["plan", "report"] {
            assert!(!reply[field].as_str().unwrap().trim().is_empty());
        }
        let examples = reply["tests"].as_array().unwrap();
        assert_eq!(examples.len(), if phase == 1 { 12 } else { 14 });
        let mut inputs = matrix(phase);
        let count = inputs.len();
        assert_eq!(count, if phase == 1 { 810 } else { 2430 });
        inputs.extend(examples.iter().map(|t| t["input"].clone()));
        let expected = truth(phase, &inputs);
        let actual = evaluate(MANIFEST, body, &inputs);
        for (i, (a, b)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(a, b, "phase {phase} input {}", inputs[i]);
        }
        for (example, out) in examples.iter().zip(&actual[count..]) {
            assert_eq!(example["expected"], *out, "author test {example}");
        }
        let tokens = tiktoken_rs::o200k_base_singleton()
            .encode_ordinary(body)
            .len();
        println!(
            "phase {phase}: {count} independent inputs, {} author cases, {tokens} source tokens",
            examples.len()
        );
        sources.push(body.to_owned());
        if phase == 2 {
            let revised = &sources[1];
            let mutants = [
                ("unchanged", sources[0].clone()),
                (
                    "quorum only",
                    revised.replace(" && r@view(0) == r@open(0)", ""),
                ),
                ("generation only", revised.replace(">= 3", ">= 2")),
                (
                    "always deny",
                    "main _input:json.Value = #{action:\"deny\"}\n".into(),
                ),
            ];
            for (name, mutant) in mutants {
                let found = evaluate(MANIFEST, &mutant, &inputs[..count]);
                let wrong = found.iter().zip(&expected).filter(|(a, b)| a != b).count();
                assert!(wrong > 0, "missed {name}");
                println!("{name}: {wrong} disagreements");
            }
        }
    }
}
