//! Synthetic, offline comparison of a changed priority rule. Rust stages
//! checked modules and counts differences. The decisions and models are Aiv.
mod projects;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Seek, Write},
    path::Path,
    process::Output,
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const OP: &str = "waitlist.offer";
const FIXTURES: &str = "../../bench/priority";

fn kit(root: &Path, args: &[&str], input: &[u8]) -> Output {
    execute(KIT, root, args, input)
}

fn execute(tool: &str, root: &Path, args: &[&str], input: &[u8]) -> Output {
    // The full matrix can exceed a pipe buffer before the first reply.
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(input).unwrap();
    file.rewind().unwrap();
    aivlang::beam_command(tool, &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .current_dir(root)
        .args(args)
        .stdin(file)
        .output()
        .unwrap()
}

fn success(out: Output) -> Value {
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn project(spec: &toml::Table, revision: &str) -> (TempDir, Value) {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    for file in ["aiv.toml", "src/main.aivl", "src/waitlist.aivl"] {
        fs::copy(Path::new(FIXTURES).join(file), root.join(file)).unwrap();
    }
    projects::copy(&Path::new(FIXTURES).join("contracts"), &root.join("contracts"));
    let product = toml::Table::from_iter([
        ("requirement".to_owned(), spec[revision].clone()),
        ("identity".to_owned(), spec["identity"].clone()),
    ]);
    fs::write(
        root.join("product.toml"),
        toml::to_string(&product).unwrap(),
    )
    .unwrap();
    success(kit(root, &["advise", ".", "--strict", "--json"], b""));
    let ticket = success(kit(root, &["ticket", OP], b""));
    (dir, ticket)
}

fn compose(dir: &TempDir, ticket: &Value, body: &str) -> Output {
    let batch = json!([{"base":ticket["base"], "operation":OP, "body":body}]);
    kit(
        dir.path(),
        &["compose", "--allow", OP],
        batch.to_string().as_bytes(),
    )
}

fn harness() -> (TempDir, Vec<String>) {
    let spec: toml::Table =
        toml::from_str(include_str!("../../../bench/priority/profiles.toml")).unwrap();
    let (old, prior) = project(&spec, "before");
    let (new, current) = project(&spec, "after");
    assert_ne!(prior["base"], current["base"]);
    assert_eq!(prior["markdown"], current["markdown"]);
    let bodies = spec["bodies"].as_table().unwrap();
    let fit = bodies["old_fit"].as_str().unwrap();
    let stale = compose(&new, &prior, fit);
    assert!(!stale.status.success() && stale.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&stale.stderr).unwrap()["code"],
        "C006"
    );

    // Give each self-contained module its own filename in a single pure
    // observer. No candidate can import the observer or the reference.
    let dir = tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    let mut imports = vec!["aiv/json"];
    let mut manifest = String::from("entry='judge'\n");
    for name in ["oracle", "projection", "compact", "judge"] {
        let file = format!("{name}.aivl");
        fs::copy(Path::new(FIXTURES).join(&file), src.join(&file)).unwrap();
        if name != "judge" {
            imports.push(name);
            manifest += &format!("[modules.{name}]\nexports=['main']\nimports=['aiv/json']\n");
        }
    }
    let flawed = fit.replace("first <= free", "first < free");
    let old_cases = [
        ("prior", compose(&old, &prior, fit)),
        ("flawed", compose(&old, &prior, &flawed)),
    ];
    let new_cases = bodies.iter().map(|(name, body)| {
        (
            name.as_str(),
            compose(&new, &current, body.as_str().unwrap()),
        )
    });
    for (name, output) in old_cases.into_iter().chain(new_cases) {
        let result = success(output);
        assert!(result["ok"].as_bool().unwrap());
        let module = result["modules"]["waitlist"].as_str().unwrap();
        fs::write(src.join(format!("{name}.aivl")), module).unwrap();
        imports.push(name);
        manifest += &format!("[modules.{name}]\nexports=['offer']\n");
    }
    manifest += &format!("[modules.judge]\nexports=['main']\nimports={imports:?}\ncalls=['any']\n");
    projects::modules(&dir.path(), &manifest);
    (dir, bodies.keys().cloned().collect())
}

fn cases(input: &mut Vec<u8>, profile: Option<&str>) {
    let mut emit = |free, first, second, a, b| {
        let mut frame = json!({"free":free,"first":first,"second":second,"a":a,"b":b});
        if let Some(name) = profile {
            frame["profile"] = json!(name);
        }
        writeln!(input, "{frame}").unwrap();
    };
    for free in 0..=4 {
        for first in 1..=4 {
            for second in 1..=4 {
                for a in [false, true] {
                    for b in [false, true] {
                        emit(free, first, second, a, b);
                    }
                }
            }
        }
    }
    // Two additional observations lie outside the original grid.
    emit(5, 6, 1, true, false);
    emit(5, 6, 1, true, true);
}

#[test]
fn fresh_tickets_do_not_prove_priority_and_a_bad_baseline_can_invert_acceptance() {
    let (dir, names) = harness();
    let mut input = Vec::new();
    for name in &names {
        cases(&mut input, Some(name));
    }
    let out = kit(dir.path(), &["run"], &input);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let mut replies = text.lines();
    let mut table = BTreeMap::new();
    for name in names {
        let mut counts = [0; 5];
        for i in 0..322 {
            let row: Value = serde_json::from_str(replies.next().unwrap()).unwrap();
            assert_eq!(row["profile"], name);
            assert_eq!(row["clean_anchor"], true);
            assert_eq!(row["flawed_anchor"], false);
            let vote = &row["vote"];
            assert!(matches!(vote.as_u64(), Some(0..=2)), "{name} {i}");
            assert_eq!(row["model"], row["compact"]);
            assert_eq!(row["model"]["offer"], row["clean"]);
            let mismatch = vote != &row["model"]["offer"];
            if i < 320 {
                counts[0] += usize::from(mismatch);
                counts[1] += usize::from(!row["same"].as_bool().unwrap());
                counts[2] += usize::from(!row["priority"].as_bool().unwrap());
                counts[3] += usize::from(vote != &row["flawed"]);
            } else {
                counts[4] += usize::from(mismatch);
            }
        }
        println!("{name}\t{counts:?}");
        table.insert(name, counts);
    }
    assert!(replies.next().is_none());
    // Direct oracle (= clean transfer), unequal pairs, priority inversions,
    // discrepancies with flawed transfer, out-of-grid discrepancies.
    let expected = [
        ("fifo", [0, 0, 0, 32, 0]),
        ("old_fit", [10, 10, 10, 42, 1]),
        ("one_patch", [9, 9, 9, 41, 1]),
        ("one_seat", [6, 6, 6, 38, 1]),
        ("last_fit", [40, 40, 40, 62, 1]),
        ("ignore_b", [80, 0, 10, 112, 2]),
        ("outside", [0, 0, 0, 32, 1]),
        ("false_veto", [10, 10, 0, 30, 0]),
        ("equality", [32, 0, 0, 0, 0]),
        ("overbook", [80, 0, 0, 112, 2]),
        ("empty", [120, 0, 0, 88, 0]),
        ("never_skip", [40, 0, 0, 72, 0]),
    ];
    assert_eq!(table.len(), expected.len());
    for (name, counts) in expected {
        assert_eq!(table[name], counts, "{name}");
    }
}

// Exercise the real entry in a different VM from the oracle. These are
// trusted public fixtures, not a sandbox for running untrusted submissions.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    offer: u8,
}

fn offers(bytes: &[u8], count: usize) -> Option<Vec<u8>> {
    let rows = bytes
        .strip_suffix(b"\n")?
        .split(|b| *b == b'\n')
        .map(|line| {
            let value = serde_json::from_slice::<Offer>(line).ok()?.offer;
            (value <= 2).then_some(value)
        })
        .collect::<Option<Vec<_>>>()?;
    (rows.len() == count).then_some(rows)
}

#[test]
fn partial_duplicate_extra_or_invalid_frames_cannot_pass_as_a_vote() {
    let valid = "{\"offer\":0}\n";
    assert_eq!(offers(valid.as_bytes(), 1), Some(vec![0]));
    assert_eq!(offers(valid.as_bytes(), 2), None);
    for row in [
        "",
        "\n",
        "null\n",
        "{\"offer\":1}",
        "{\"offer\":-1}\n",
        "{\"offer\":3}\n",
        "{\"offer\":0,\"offer\":0}\n",
        "{\"offer\":0,\"other\":0}\n",
        &valid.repeat(2),
    ] {
        assert_eq!(offers(row.as_bytes(), 1), None, "{row:?}");
    }
}

fn build_and_observe(root: &Path, input: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let built = kit(root, &["build"], b"");
    assert!(built.status.success(), "{built:?}");
    let path = "build/main.escript";
    let fingerprint = || Sha256::digest(fs::read(root.join(path)).unwrap()).to_vec();
    let tested = fingerprint();
    let actual = execute("escript", root, &[path], input);
    assert!(
        actual.status.success() && actual.stderr.is_empty(),
        "{actual:?}"
    );
    assert_eq!(tested, fingerprint());
    (
        tested,
        offers(&actual.stdout, 322).expect("one valid offer per case"),
    )
}

#[test]
fn the_reviewer_runs_the_original_entry_before_accepting_a_specific_artifact() {
    // Freeze expected outcomes and their order before composing any candidate.
    let mut input = Vec::new();
    cases(&mut input, None);
    let oracle = tempdir().unwrap();
    fs::create_dir(oracle.path().join("src")).unwrap();
    fs::write(
        oracle.path().join("src/main.aivl"),
        include_str!("../../../bench/priority/oracle.aivl"),
    )
    .unwrap();
    projects::modules(&oracle.path(), &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n");
    let (_, expected) = build_and_observe(oracle.path(), &input);
    let reference = Sha256::new()
        .chain_update(&input)
        .chain_update(&expected)
        .finalize();
    // Recorded after the first separate run. A changed fixture or model
    // must be reviewed before changing the pinned observations.
    assert_eq!(
        &reference[..],
        &[
            0xd0, 0x61, 0x0c, 0x64, 0xe0, 0x33, 0x56, 0x3b, 0xdf, 0xc8, 0x2e, 0xf8, 0x59, 0x66,
            0x6e, 0xae, 0x2c, 0x4a, 0xd9, 0xc2, 0xa3, 0x55, 0x50, 0x81, 0xf4, 0x3e, 0xcb, 0xcc,
            0x75, 0x62, 0x02, 0x37,
        ]
    );

    let spec: toml::Table =
        toml::from_str(include_str!("../../../bench/priority/profiles.toml")).unwrap();
    for (name, errors) in [
        ("fifo", 0),
        ("old_fit", 11),
        ("one_patch", 10),
        ("outside", 1),
    ] {
        let (dir, ticket) = project(&spec, "after");
        let body = spec["bodies"][name].as_str().unwrap();
        let result = success(compose(&dir, &ticket, body));
        assert_eq!(result["base"], ticket["base"]);
        assert_eq!(result["modules"].as_object().unwrap().len(), 1);
        let root = dir.path();
        fs::write(
            root.join("src/waitlist.aivl"),
            result["modules"]["waitlist"].as_str().unwrap(),
        )
        .unwrap();
        let (artifact, votes) = build_and_observe(root, &input);
        let disagreements = votes.iter().zip(&expected).filter(|(a, b)| a != b).count();
        assert_eq!(disagreements, errors, "{name}");
        if disagreements == 0 {
            // Same accepted body, wrong entry. An earlier good transcript
            // does not authorize a different executable.
            let entry = root.join("src/main.aivl");
            let replaced = fs::read_to_string(&entry)
                .unwrap()
                .replace("row@b(False))}", "row@b(False)) * 0}");
            fs::write(&entry, replaced).unwrap();
            let (changed, received) = build_and_observe(root, &input);
            assert_ne!(artifact, changed);
            assert_ne!(received, expected);
        }
    }
}

#[test]
fn compare_source_tokens_excluding_the_shared_runner() {
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    for (source, expected) in [
        (
            include_str!("../../../bench/priority/oracle.aivl"),
            (110, 106),
        ),
        (
            include_str!("../../../bench/priority/compact.aivl"),
            (70, 68),
        ),
        (
            include_str!("../../../bench/priority/projection.aivl"),
            (56, 55),
        ),
        ("offer(1,1,True,1,False)==1", (13, 11)),
    ] {
        let count = (
            o.encode_ordinary(source).len(),
            c.encode_ordinary(source).len(),
        );
        assert_eq!(count, expected);
    }
}
