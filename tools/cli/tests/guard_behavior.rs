//! Check compiled string decisions against scalar sequences, including false positives.
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;

const SOURCE: &str = include_str!("../../../bench/guards/src/main.aivl");
const NAMES: [&str; 4] = ["starts", "rotated", "framed", "suffix"];

// No Aiv compiler or generated expression participates in the expected values.
// The suffix control binds a prefix but concatenates only a dynamic tail.
fn expected(s: &str, want: &str, full: bool) -> [bool; 4] {
    let mut scalars = s.chars();
    let Some(head) = scalars.next() else {
        return [false; 4];
    };
    let ends_in = |last| scalars.clone().chain([last]).eq(want.chars());
    [
        head == 'X',
        head == 'é' && ends_in('é'),
        (head == 'B' || (full && head == '\u{ffff}')) && s.chars().chain([head]).eq(want.chars()),
        head == 'Z' && ends_in('!'),
    ]
}

fn corpus() -> BTreeSet<(String, String)> {
    let mut pairs = BTreeSet::new();
    for prefix in [
        "",
        "X",
        "é",
        "e\u{301}",
        "B",
        "Z",
        "\u{fffe}",
        "\u{ffff}",
        r"\u{ffff}",
    ] {
        for tail in [
            "", "X", "a", "xy", "éa", "e\u{301}", "🙂", "Z🙂", "\0", "\n", "\u{fffe}", "\u{ffff}",
            "\\",
        ] {
            let input = format!("{prefix}{tail}");
            for want in [
                String::new(),
                input.clone(),
                tail.to_string(),
                format!("{tail}{prefix}"),
                format!("{input}{prefix}"),
                format!("{tail}!"),
                format!("{input}!"),
                format!("{tail}é"),
                format!("{tail}e\u{301}"),
                format!("{input}\u{ffff}"),
            ] {
                pairs.insert((input.clone(), want));
            }
        }
    }
    pairs
}

#[derive(Debug, Default, PartialEq)]
struct Disagreements {
    false_positives: [usize; 4],
    false_negatives: [usize; 4],
}

fn measure(kit: &str, label: &str, source: &str, full: bool) -> Disagreements {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        include_str!("../../../bench/guards/aiv.toml"),
    )
    .unwrap();
    fs::write(root.join("src/main.aivl"), source).unwrap();
    let cases = corpus();
    let input = root.join("cases.jsonl");
    let mut file = fs::File::create(&input).unwrap();
    for (s, want) in &cases {
        writeln!(file, "{}", json!({"input":s,"want":want})).unwrap();
    }
    drop(file);
    let output = aivlang::beam_command(kit, &[])
        .current_dir(root)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("run")
        .stdin(fs::File::open(input).unwrap())
        .output()
        .unwrap();
    // Reject malformed or incomplete output even for deliberately wrong programs.
    assert!(
        output.status.success(),
        "{label} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stream = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stream.lines().count(), cases.len(), "{label}");
    let mut wrong = Disagreements::default();
    let mut positives = [0; 4];
    let mut decisions = [0; 4];
    let mut starts = std::collections::BTreeMap::new();
    let mut first = None;
    for ((s, want), line) in cases.iter().zip(stream.lines()) {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(row.as_object().unwrap().len(), 4);
        for (i, answer) in expected(s, want, full).into_iter().enumerate() {
            let actual = row[NAMES[i]].as_bool().unwrap();
            // The first predicate has only one argument. Repeated calls must
            // agree, but varying an unrelated target adds no new decision.
            if i == 0
                && let Some(previous) = starts.insert(s, actual)
            {
                assert_eq!(previous, actual, "unstable predicate for {s:?}");
                continue;
            }
            decisions[i] += 1;
            positives[i] += usize::from(answer);
            if actual != answer {
                first.get_or_insert((s, want, NAMES[i], answer));
                if actual {
                    wrong.false_positives[i] += 1;
                } else {
                    wrong.false_negatives[i] += 1;
                }
            }
        }
    }
    // A reduced corpus must not accidentally pass as the original comparison.
    assert_eq!(decisions, [111, 1032, 1032, 1032]);
    assert_eq!(positives, [13, 13, if full { 26 } else { 13 }, 13]);
    eprintln!(
        "{label} pairs={} decisions={decisions:?} positive={positives:?} {wrong:?} first={first:?}",
        cases.len()
    );
    wrong
}

fn common() -> String {
    // dev.33 cannot compile the noncharacter literal. Keep the same input set.
    SOURCE
        .lines()
        .filter(|l| !l.contains(r#""\u{ffff}" as p"#))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn emitted_guards_preserve_decisions_and_expose_each_mutation() {
    let kit = env!("CARGO_BIN_EXE_aivk");
    assert_eq!(
        measure(kit, "common", &common(), false),
        Disagreements::default()
    );
    assert_eq!(
        measure(kit, "complete", SOURCE, true),
        Disagreements::default()
    );
    // Each mutation must compile, return all rows and fail only its own predicate.
    for (label, before, after, affected) in [
        ("fallthrough", "p <> t == s", "p <> t != s", 0),
        ("swap", "if t <> p == want", "if p <> t == want", 1),
        ("skip_target", "t <> p == want", "t <> p == t <> p", 1),
        ("drop_last", "p <> t <> p == want", "p <> t == want", 2),
        (
            "use_other_arm",
            r#""B" as p <> t if p <> t <> p"#,
            r#""B" as p <> t if p <> t <> "\u{ffff}""#,
            2,
        ),
        ("keep_prefix", r#"t <> "!""#, r#"s <> "!""#, 3),
    ] {
        let source = SOURCE.replacen(before, after, 1);
        assert_ne!(source, SOURCE);
        let wrong = measure(kit, label, &source, true);
        for i in 0..4 {
            assert_eq!(
                wrong.false_positives[i] + wrong.false_negatives[i] > 0,
                i == affected,
                "{label} {wrong:?}"
            );
        }
    }
}

#[test]
#[ignore = "requires AIV_TEST_LEGACY_KIT pointing to a trusted dev.33 aivk"]
fn reproduce_wrong_branches_with_released_compiler() {
    let kit = std::env::var("AIV_TEST_LEGACY_KIT").unwrap();
    let version = std::process::Command::new(&kit)
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert_eq!(version.stdout, b"aivk 0.2.0-dev.33\n");
    let legacy = measure(&kit, "dev.33", &common(), false);
    assert_eq!(legacy.false_positives, [0; 4]);
    assert_eq!(legacy.false_negatives, [13, 13, 13, 0]);
}
