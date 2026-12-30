//! Every example as it stands: the reader of refused bodies gives it back, a spoiled
//! annotation is repaired by the printed lines, and two faults are both named.
use super::*;
use std::{fs, path::Path, sync::Mutex, thread};

mod finished;
mod meant;

type Sources = BTreeMap<String, String>;

/// Cases vary greatly in size. Take the next one as soon as a worker is free,
/// but write its result in input order for comparison with the expected answers.
fn each<T: Sync, R: Send>(items: &[T], check: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = match std::env::var("AIV_TEST_JOBS") {
        Err(std::env::VarError::NotPresent) => thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4),
        value => value
            .ok()
            .and_then(|s| s.parse().ok())
            .filter(|n| (1..=16).contains(n))
            .expect("AIV_TEST_JOBS must be an integer from 1 to 16"),
    };
    let mut results: Vec<_> = items.iter().map(|_| None).collect();
    let jobs = Mutex::new(items.iter().zip(&mut results));
    thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            scope.spawn(|| {
                for (item, result) in std::iter::from_fn(|| jobs.lock().unwrap().next()) {
                    *result = Some(check(item));
                }
            });
        }
    });
    results.into_iter().map(Option::unwrap).collect()
}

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

#[derive(Default)]
struct Counts {
    read: [usize; 3],
    obeyed: [usize; 3],
    pairs: usize,
    templates: usize,
}

fn example(root: &Path) -> Option<Counts> {
    let config = project::config(root).unwrap();
    let sources = project::load(root).unwrap();
    let beside = project::Beside::read(root).unwrap();
    // Native programs need another Kit. One example intentionally fails.
    let app = project::check_config(&config, &mut sources.clone(), &beside).ok()?;
    let mut counts = Counts::default();
    let clauses = |name: &str| app.policies.get(name).is_some_and(|p| p.generated);
    for (name, text) in sources.iter().filter(|(name, _)| !clauses(name)) {
        faithful(name, text, &mut counts.read);
    }
    if app.transitions.is_empty() {
        finished::obeyed(&config, &beside, &sources, &app, &mut counts.obeyed);
        counts.pairs = finished::both_named(&config, &beside, &sources);
        counts.templates = meant::templates(&config, &beside, &sources);
    }
    Some(counts)
}

#[test]
fn every_example_survives_what_a_refusal_prints() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut roots: Vec<_> = fs::read_dir(examples)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|root| root.join("aiv.toml").is_file())
        .collect();
    roots.sort();
    let (mut read, mut obeyed) = ([0; 3], [0; 3]);
    let (mut checked, mut pairs, mut templates) = (0, 0, 0);
    let mut skipped = Vec::new();
    let results = each(&roots, |root| example(root));
    for (root, counts) in roots.iter().zip(results) {
        let Some(counts) = counts else {
            skipped.push(root.file_name().unwrap().to_owned());
            continue;
        };
        for i in 0..3 {
            read[i] += counts.read[i];
            obeyed[i] += counts.obeyed[i];
        }
        pairs += counts.pairs;
        templates += counts.templates;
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
