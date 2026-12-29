//! Offline spelling experiment. Only the original five-field positional
//! review reaches the Kit. These counts exclude authoring and review effort,
//! model calls, retries, tools and billing. No new input format is accepted.
mod projects;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

const GALLERY: &str = include_str!("fixtures/gallery/review.json");
const MASK_LEGEND: &str =
    "Union of patterns in parameter order. 0 means false, 1 means true, * means either.\n";
const NAMED_LEGEND: &str = "Union of selectors. Each omitted parameter matches either Boolean.\n";

// Each implicant fixes a subset of the eight Boolean coordinates.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Cube {
    fixed: u8,
    bits: u8,
}

impl Cube {
    fn contains(self, row: u8) -> bool {
        row & self.fixed == self.bits
    }

    fn pattern(self) -> String {
        (0..8)
            .rev()
            .map(|bit| {
                if self.fixed & (1 << bit) == 0 {
                    '*'
                } else if self.bits & (1 << bit) == 0 {
                    '0'
                } else {
                    '1'
                }
            })
            .collect()
    }
}

// Quine–McCluskey. Merge only siblings whose two halves are both approved
// in this direction. At most 3^8 distinct cubes occur across all layers.
fn primes(rows: &[u8]) -> Vec<Cube> {
    let mut layer = rows
        .iter()
        .map(|&bits| Cube { fixed: 255, bits })
        .collect::<BTreeSet<_>>();
    let mut primes = Vec::new();
    while !layer.is_empty() {
        let mut next = BTreeSet::new();
        for &cube in &layer {
            let mut merged = false;
            for bit in 0..8 {
                let mask = 1 << bit;
                if cube.fixed & mask != 0
                    && layer.contains(&Cube {
                        bits: cube.bits ^ mask,
                        ..cube
                    })
                {
                    merged = true;
                    next.insert(Cube {
                        fixed: cube.fixed & !mask,
                        bits: cube.bits & !mask,
                    });
                }
            }
            if !merged {
                primes.push(cube);
            }
        }
        layer = next;
    }
    primes
}

// Exact minimum number of cubes, not minimum serialized size. Branch on
// the least flexible remaining row. Exhausting the bound invalidates the run.
fn search(
    rows: &[u8],
    primes: &[Cube],
    chosen: &mut Vec<Cube>,
    best: &mut Vec<Cube>,
    budget: &mut usize,
) {
    *budget = budget
        .checked_sub(1)
        .expect("cover search exceeded its node budget");
    if chosen.len() >= best.len() {
        return;
    }
    let Some(&next) = rows
        .iter()
        .min_by_key(|&&r| primes.iter().filter(|c| c.contains(r)).count())
    else {
        best.clone_from(chosen);
        return;
    };
    for &cube in primes.iter().filter(|c| c.contains(next)) {
        let rest = rows
            .iter()
            .copied()
            .filter(|&r| !cube.contains(r))
            .collect::<Vec<_>>();
        chosen.push(cube);
        search(&rest, primes, chosen, best, budget);
        chosen.pop();
    }
}

fn minimize(raw: &Value) -> Value {
    let mut masks = raw.clone();
    for key in ["allow", "deny"] {
        let rows = raw[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let cells = row.as_array().unwrap();
                assert_eq!(cells.len(), 8);
                cells
                    .iter()
                    .fold(0u8, |bits, v| (bits << 1) | u8::from(v.as_bool().unwrap()))
            })
            .collect::<Vec<_>>();
        let primes = primes(&rows);
        let mut best = primes.clone();
        search(&rows, &primes, &mut vec![], &mut best, &mut 50_000);
        masks[key] = json!(best.into_iter().map(Cube::pattern).collect::<Vec<_>>());
    }
    masks
}

fn named(masks: &Value) -> Value {
    let mut selectors = masks.clone();
    let names = masks["parameters"].as_array().unwrap();
    for key in ["allow", "deny"] {
        for entry in selectors[key].as_array_mut().unwrap() {
            let mut fields = json!({});
            for (name, cell) in names.iter().zip(entry.as_str().unwrap().chars()) {
                if cell != '*' {
                    fields[name.as_str().unwrap()] = json!(cell == '1');
                }
            }
            *entry = fields;
        }
    }
    selectors
}

// Independent decoder. No cube representation, optimizer or Aiv source
// participates. Reconstruct both direction lists over all 256 inputs.
fn expand(encoded: &Value) -> Value {
    let names = encoded["parameters"].as_array().unwrap();
    assert_eq!(names.len(), 8);
    let mut result = encoded.clone();
    for key in ["allow", "deny"] {
        let mut rows = vec![];
        for i in 0..256 {
            let row = (0..8).map(|pos| i & (128 >> pos) != 0).collect::<Vec<_>>();
            let matched = encoded[key].as_array().unwrap().iter().any(|entry| {
                if let Some(pattern) = entry.as_str() {
                    assert_eq!(pattern.len(), 8);
                    return pattern.chars().zip(&row).all(|(c, &v)| match c {
                        '*' => true,
                        '0' => !v,
                        '1' => v,
                        _ => panic!("invalid pattern"),
                    });
                }
                entry.as_object().unwrap().iter().all(|(k, v)| {
                    let pos = names.iter().position(|name| name == k).unwrap();
                    v.as_bool().unwrap() == row[pos]
                })
            });
            if matched {
                rows.push(row);
            }
        }
        result[key] = json!(rows);
    }
    result
}

#[test]
fn exact_covers_help_grouped_changes_but_parity_needs_every_row() {
    let gallery: Value = serde_json::from_str(GALLERY).unwrap();
    // Same compact symbols and legend, one pattern per row. This measures
    // the effect of spelling booleans as bits before any grouping.
    let mut ungrouped = gallery.clone();
    for key in ["allow", "deny"] {
        for row in ungrouped[key].as_array_mut().unwrap() {
            let pattern = row
                .as_array()
                .unwrap()
                .iter()
                .map(|v| if v.as_bool().unwrap() { '1' } else { '0' })
                .collect::<String>();
            *row = Value::String(pattern);
        }
    }
    // Independent hand grouping. Sixteen grants in one paused block,
    // six preview grants, two regular grants and one denial.
    let mut manual = gallery.clone();
    manual["allow"] = json!([
        "1***1*01", "00011*00", "00101*00", "01011000", "01101000", "00110100", "01110000"
    ]);
    manual["deny"] = json!(["01001100"]);
    let mut single = gallery.clone();
    single["allow"] = json!([gallery["allow"][0]]);
    single["deny"] = json!([]);
    let mut parity = single.clone();
    parity["allow"] = json!(
        (0u8..=255)
            .filter(|i| i.count_ones() % 2 == 1)
            .map(|i| (0..8)
                .rev()
                .map(|bit| i & (1 << bit) != 0)
                .collect::<Vec<_>>())
            .collect::<Vec<_>>()
    );
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    println!("fixture | spelling | bytes | o200k_base | cl100k_base");
    for (name, raw, masks, grants, denials, counts) in [
        (
            "gallery ungrouped",
            &gallery,
            ungrouped,
            24,
            1,
            [(300, 299), (194, 191), (961, 958)],
        ),
        (
            "gallery hand",
            &gallery,
            manual,
            7,
            1,
            [(300, 299), (130, 127), (340, 337)],
        ),
        (
            "gallery minimum",
            &gallery,
            minimize(&gallery),
            7,
            1,
            [(300, 299), (132, 129), (332, 329)],
        ),
        (
            "singleton",
            &single,
            minimize(&single),
            1,
            0,
            [(83, 82), (98, 96), (120, 118)],
        ),
        (
            "odd parity",
            &parity,
            minimize(&parity),
            128,
            0,
            [(1226, 1225), (606, 604), (4565, 4563)],
        ),
    ] {
        assert_eq!(masks["allow"].as_array().unwrap().len(), grants);
        assert_eq!(masks["deny"].as_array().unwrap().len(), denials);
        let selectors = named(&masks);
        assert_eq!(expand(&masks), *raw);
        assert_eq!(expand(&selectors), *raw);
        for ((spelling, text), expected) in [
            ("raw", raw.to_string()),
            ("masks", format!("{MASK_LEGEND}{masks}")),
            ("named", format!("{NAMED_LEGEND}{selectors}")),
        ]
        .into_iter()
        .zip(counts)
        {
            let a = o.encode_ordinary(&text).len();
            let b = c.encode_ordinary(&text).len();
            println!("{name} | {spelling} | {} | {a} | {b}", text.len());
            assert_eq!((a, b), expected, "{name} {spelling}");
        }
    }
}

#[test]
fn the_original_review_still_rejects_the_gallery_near_miss() {
    let kit = env!("CARGO_BIN_EXE_aivk");
    let old = Path::new("tests/fixtures/gallery");
    let ticket = Command::new(kit)
        .args(["ticket", "main.visible"])
        .arg(old)
        .output()
        .unwrap();
    assert!(ticket.status.success(), "{ticket:?}");
    let mut review: Value = serde_json::from_str(GALLERY).unwrap();
    assert_eq!(expand(&named(&minimize(&review))), review);
    // As in the frozen public replay, refresh only the Kit-dependent pin.
    review["baseline_base"] =
        serde_json::from_slice::<Value>(&ticket.stdout).unwrap()["base"].clone();
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("review.json");
    fs::write(&file, review.to_string()).unwrap();
    let project = work.path().join("candidate");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::copy(old.join("aiv.toml"), project.join("aiv.toml")).unwrap();
    projects::copy(&old.join("contracts"), &project.join("contracts"));
    for (source, success) in [("reference.aivl", true), ("near_miss.aivl", false)] {
        fs::copy(old.join(source), project.join("src/main.aivl")).unwrap();
        let out = Command::new(kit)
            .args(["witness", "main.visible"])
            .arg(&project)
            .arg("--against")
            .arg(old)
            .arg("--expect")
            .arg(&file)
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .output()
            .unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        if success {
            assert!(out.stderr.is_empty());
            let ok: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(ok["expectation"]["status"], "match");
            assert_eq!(ok["cases"], 256);
            assert_eq!(ok["changed"], 25);
        } else {
            assert!(out.stdout.is_empty());
            let err: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(err["code"], "W007");
            let d = &err["details"];
            assert_eq!(d["cases"], 256);
            assert_eq!(d["missing"], 0);
            assert_eq!(d["unexpected"], 1);
            assert_eq!(
                d["first_unexpected"]["inputs"],
                json!([false, false, true, true, true, true, false, false])
            );
        }
    }
}
