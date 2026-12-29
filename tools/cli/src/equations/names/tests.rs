//! Every example as it stands: the reader of refused bodies gives it back, a spoiled
//! annotation is repaired by the printed lines, and two faults are both named.
use super::*;
use std::{fs, path::Path};

mod finished;
mod meant;

type Sources = BTreeMap<String, String>;

/// The reader of refused bodies must never change what an equation says. It gives a
/// correct body back as it is, and a mangled one as it was or not at all.
fn faithful(module: &str, source: &str, read: &mut [usize; 3]) {
    let tokens = scan(module, source).unwrap();
    for line in declarations(source, &tokens) {
        let Some(equal) = line.iter().find(|t| t.1 == Token::Equal) else {
            continue;
        };
        if !matches!(line[0].1, Token::Name { .. }) {
            continue;
        }
        let (at, start) = (line[0].0 as usize, equal.2 as usize);
        let body = &source[start..line[line.len() - 1].2 as usize];
        let rewritten = super::super::rows::rewrite(source, at);
        assert_eq!(
            rewritten,
            None,
            "{module}\n{}",
            &source[at..start + body.len()]
        );
        read[0] += 1;
        let header = &source[at..start];
        let joined = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let piped = body.replace(" |> ", "\n    |> ");
        let braces = format!(" {{{body}\n}}");
        for mangled in [format!(" {joined}"), piped, braces] {
            // A string with two spaces in a row does not survive the first mangling.
            if mangled == body || body.contains("  \"") || body.contains("\"  ") {
                continue;
            }
            match super::super::rows::rewrite(&format!("{header}{mangled}\n"), 0) {
                Some((_, text, _)) => {
                    assert_eq!(text, body, "{module}\n{header}{mangled}");
                    read[1] += 1;
                }
                None => read[2] += 1,
            }
        }
    }
}

/// Only the blog has a binding below an arrow, before a list of parts.
#[test]
fn the_reader_gives_bindings_below_an_arrow_back() {
    let mut read = [0; 3];
    let source = "f n = case n\n  5 ->\n    y = case n\n      5 -> 1\n      _ -> 2\n    case y\n      1 ->\n        z = y + 6\n        z * 10\n      _ -> 3\n  _ -> 0\ng n =\n  n > 9 -> 1\n  n > 3 ->\n    y = n + 1\n    z = y * 2\n    y + z\n  _ -> 0\n";
    faithful("main", source, &mut read);
    assert_eq!(read[0], 2, "{read:?}");
    // On one row the arrow of the next case is no reason to read a comparison.
    let source = "f x = case x\n  Ok(n) ->\n    y = g(n)\n    [y] |> h\n  Error(Nil) -> []\n";
    faithful("main", source, &mut read);
    assert_eq!(read[0], 3, "{read:?}");
}

#[test]
fn every_example_survives_what_a_refusal_prints() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut roots: Vec<_> = fs::read_dir(examples)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    roots.sort();
    let (mut read, mut obeyed) = ([0; 3], [0; 3]);
    let (mut checked, mut pairs, mut templates) = (0, 0, 0);
    let mut skipped = Vec::new();
    for root in roots {
        if !root.join("aiv.toml").is_file() {
            continue;
        }
        // The manifest with what contracts/ declares.
        let config = project::config(&root).unwrap();
        let sources = project::load(&root).unwrap();
        let beside = project::Beside::read(&root).unwrap();
        // Native programs need another Kit. One example intentionally fails.
        let Ok(app) = project::check_config(&config, &mut sources.clone(), &beside) else {
            skipped.push(root.file_name().unwrap().to_owned());
            continue;
        };
        let clauses = |name: &str| app.policies.get(name).is_some_and(|p| p.generated);
        for (name, text) in sources.iter().filter(|(name, _)| !clauses(name)) {
            faithful(name, text, &mut read);
        }
        if app.transitions.is_empty() {
            finished::obeyed(&config, &beside, &sources, &app, &mut obeyed);
            pairs += finished::both_named(&config, &beside, &sources);
            templates += meant::templates(&config, &beside, &sources);
        }
        checked += 1;
    }
    let native = cfg!(feature = "native");
    let expected: &[&str] = if native {
        &["rejected"]
    } else {
        &["arm64", "qwen", "rejected"]
    };
    assert_eq!(skipped, expected);
    // Every equation as it stands, on one row, and with its pipe on several rows.
    println!("bodies read as written, mangled and given back, mangled and left alone: {read:?}");
    assert!(read[0] > 150 && read[1] > 150, "{read:?}");
    println!("annotations added, spelled with a colon and left out: {obeyed:?}");
    assert!(obeyed.iter().all(|n| *n > 30), "{obeyed:?}");
    println!("pairs of damaged equations, both named and no other: {pairs}");
    assert!(pairs > 60, "{pairs}");
    println!("templates without their f: {templates}");
    assert!(templates > 5, "{templates}");
    assert!(checked > 25, "{checked}");
}
