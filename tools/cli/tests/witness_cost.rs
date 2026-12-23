//! Offline control for the cost and limits of reviewing a Boolean change.
//! Run with cargo test --offline --locked --test witness_cost -- --nocapture.
//! Counts are visible source tokens. They exclude authoring, review, tool calls,
//! setup, reasoning, retries and billing. These synthetic fixtures share a single author.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const OP: &str = "main.allow";
const PARAMETERS: [&str; 5] = ["owner", "member", "invited", "verified", "blocked"];
const HEADER: &str = "allow owner member invited verified blocked";
// A product rule written separately from the changed expression. A block
// takes precedence even for an owner. No grant provider or host is involved.
const REFERENCE: &str = "
  blocked -> False
  owner -> True
  _ -> member && invited && verified";
// All ordered results for the same rule, false before true, blocked varies fastest.
// Check this independent fixture against compiled Aiv below before costing it.
const ANSWERS: &str = "00000000000000101010101010101010";

fn project(rule: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "entry='main'\n[modules.main]\nexports=['main','allow']\n",
    )
    .unwrap();
    fs::write(root.join("src/main.aivl"), format!("main = Nil\n{rule}\n")).unwrap();
    dir
}

fn kit(args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn compare(old: &Path, new: &Path, allow: Option<Value>) -> Value {
    let dir = tempdir().unwrap();
    let file = dir.path().join("review.json");
    let mut args = vec![
        "witness",
        OP,
        new.to_str().unwrap(),
        "--against",
        old.to_str().unwrap(),
    ];
    if let Some(rows) = allow {
        let base = kit(&["ticket", OP, old.to_str().unwrap()]);
        let review = json!({"baseline_base":base["base"], "operation":OP, "parameters":PARAMETERS,
                            "allow":rows, "deny":[]});
        fs::write(&file, review.to_string()).unwrap();
        args.extend(["--expect", file.to_str().unwrap()]);
    }
    let report = kit(&args);
    assert_eq!(report["cases"], 32);
    report
}

#[test]
fn the_reviewed_change_can_preserve_eight_wrong_baseline_answers() {
    // The existing rule wrongly lets blocked owners through. The reviewer
    // authorizes only an invited, verified, unblocked non-owner member.
    let old =
        project("allow owner Bool member Bool invited Bool verified Bool blocked Bool = owner");
    let candidate = project(&format!(
        "{HEADER} = owner || (member && invited && verified && !blocked)"
    ));
    let reference = project(&format!("{HEADER} ={REFERENCE}"));
    let delta = compare(
        old.path(),
        candidate.path(),
        Some(json!([[false, true, true, true, false]])),
    );
    assert_eq!(delta["expectation"]["status"], "match");
    assert_eq!(delta["changed"], 1);
    assert_eq!(
        delta["first_newly_allowed"]["inputs"],
        json!([false, true, true, true, false])
    );

    let comparison = compare(reference.path(), candidate.path(), None);
    assert_eq!(comparison["changed"], 8);
    assert_eq!(comparison["newly_allowed"], 8);
    assert_eq!(comparison["newly_denied"], 0);
    assert_eq!(
        comparison["first_newly_allowed"],
        json!({"inputs":[true,false,false,false,true],"before":false,"after":true})
    );
    println!(
        "32 inputs. Reviewed delta matched 1 change. Full reference caught 8 excess approvals."
    );
}

#[test]
fn compare_sparse_dense_named_and_executable_reviews() {
    let rows = ANSWERS
        .bytes()
        .enumerate()
        .map(|(i, b)| {
            assert!(matches!(b, b'0' | b'1'));
            let inputs = (0..5)
                .rev()
                .map(|bit| i & (1 << bit) != 0)
                .collect::<Vec<_>>();
            (inputs, b == b'1')
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 32);
    let allowed = rows
        .iter()
        .filter(|(_, yes)| *yes)
        .map(|(x, _)| x)
        .collect::<Vec<_>>();
    let full = compare(
        project("allow owner Bool member Bool invited Bool verified Bool blocked Bool = False")
            .path(),
        project(&format!("{HEADER} ={REFERENCE}")).path(),
        Some(json!(allowed)),
    );
    assert_eq!(full["expectation"]["status"], "match");
    assert_eq!(full["changed"], 9);

    // Keep an identical, realistic-length pin in each JSON rendering. A live Kit
    // fingerprint changes with every source edit and would move token counts.
    // The synthetic pin is for counting only. Both real checks used fresh tickets.
    let header = json!({
        "baseline_base":"9646a7ef208d4f930162b739aa8232bc16cd1fb738d5cfcc34e8b40db3051769",
        "operation":OP, "parameters":PARAMETERS
    });
    let payload = |extra: Value| {
        let mut document = header.clone();
        document
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        document.to_string()
    };
    let named = json!({"owner":false,"member":true,"invited":true,"verified":true,"blocked":false});
    let named_delta = json!({"allow":[named],"deny":[]});
    let mut named_once = header.clone();
    named_once.as_object_mut().unwrap().remove("parameters");
    named_once
        .as_object_mut()
        .unwrap()
        .extend(named_delta.as_object().unwrap().clone());

    let outputs = rows.iter().map(|(_, y)| *y).collect::<Vec<_>>();
    // A denser change against the all-false baseline, separately checked above.
    let nine = payload(json!({"allow":allowed,"deny":[]}));
    let table = rows
        .into_iter()
        .map(|(mut x, y)| {
            x.push(y);
            x
        })
        .collect::<Vec<_>>();
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    println!("format | bytes | o200k_base | cl100k_base");
    // Only the positional delta is the CLI format. Others are spelling
    // controls. The ordered vector and bit string assume the legend above.
    for (name, text, expected) in [
        ("shared header only", header.to_string(), (59, 58)),
        (
            "positional delta",
            payload(json!({"allow":[[false,true,true,true,false]],"deny":[]})),
            (72, 71),
        ),
        ("named delta with header", payload(named_delta), (87, 85)),
        (
            "named delta without repeated parameter names",
            named_once.to_string(),
            (73, 72),
        ),
        (
            "full rows with result last",
            payload(json!({"rows":table})),
            (287, 286),
        ),
        (
            "ordered Boolean outputs",
            payload(json!({"outputs":outputs})),
            (94, 93),
        ),
        (
            "ordered bit string",
            payload(json!({"outputs":ANSWERS})),
            (73, 72),
        ),
        (
            "reference Aiv with header",
            payload(json!({"body":REFERENCE})),
            (82, 81),
        ),
        (
            "standalone Aiv predicate without pin",
            format!("{HEADER} ={REFERENCE}\n"),
            (26, 26),
        ),
        ("nine positional changes from all false", nine, (120, 119)),
    ] {
        let cost = (
            o.encode_ordinary(&text).len(),
            c.encode_ordinary(&text).len(),
        );
        println!("{name} | {} | {} | {}", text.len(), cost.0, cost.1);
        assert_eq!(cost, expected, "{name}");
    }
}
