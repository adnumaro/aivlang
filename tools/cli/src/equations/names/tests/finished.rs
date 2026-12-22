//! Every line that the Kit prints is a line that checks. Spoil the annotations of a
//! project that checks, write only what each refusal prints, and get the project back.
use super::*;
use crate::starter::Profile;
use aiv_core::type_::printer::Printer;

type Text = std::string::String;

/// Replace these rows, counted from one.
fn write(source: &mut Text, rows: std::ops::RangeInclusive<usize>, text: &str) {
    let mut lines: Vec<_> = source.lines().map(str::to_owned).collect();
    let _ = lines.splice(
        rows.start() - 1..*rows.end(),
        text.lines().map(str::to_owned),
    );
    *source = lines.join("\n") + "\n";
}

/// Do what the message says, as an author does who reads nothing else. False if it
/// prints no line.
fn obey(sources: &mut Sources, error: &Diagnostic) -> bool {
    // The next fault follows the lines and says nothing about them.
    let lines = error.message.split("\nThen ").next().unwrap();
    let (first, rest) = lines.split_once("\nAlso replace\n").unwrap_or((lines, ""));
    // Without the line itself, the message explains what to write.
    if !project::finished(error) {
        return false;
    }
    let (_, line) = first.rsplit_once(" Write ").unwrap();
    let source = sources.get_mut(&error.module).unwrap();
    let row = crate::position(source, error.offset as usize).0;
    // A line without indentation that the excerpt does not show is a header.
    let name = line.split([' ', '!']).next().unwrap();
    let inside = source.lines().nth(row - 1).unwrap().starts_with(' ');
    let header = source.lines().position(|text| {
        text.strip_prefix(name)
            .is_some_and(|rest| rest.starts_with([' ', '!']))
    });
    let row = match header {
        Some(header) if inside && !line.contains(" -> ") => header + 1,
        _ => row,
    };
    let old = source.lines().nth(row - 1).unwrap();
    let indent = &old[..old.len() - old.trim_start().len()];
    let line = format!("{indent}{line}");
    write(source, row..=row, &line);
    for text in rest.lines().take_while(|text| text.starts_with("  ")) {
        let (place, text) = text[2..].split_once(": ").unwrap();
        let (module, row) = match place.split_once(' ') {
            Some((file, row)) => {
                let path = file.strip_prefix("src/").unwrap();
                (path.strip_suffix(".aivl").unwrap(), row)
            }
            None => (error.module.as_str(), place),
        };
        let row: usize = row.parse().unwrap();
        write(sources.get_mut(module).unwrap(), row..=row, text);
    }
    true
}

/// Change the annotations of every equation. `spoil` gets the text of one if there is any,
/// and the type that the checker found.
fn spoiled(
    sources: &Sources,
    app: &project::Checked,
    spoil: impl Fn(Option<&str>, &str) -> Option<Text>,
) -> (Sources, usize) {
    let mut next = sources.clone();
    let mut changed = 0;
    for (module, ast) in &app.modules {
        let Some(source) = next.get_mut(module) else {
            continue;
        };
        let mut edits = Vec::new();
        for fun in &ast.definitions.functions {
            let mut printer = Printer::new(&ast.names);
            for arg in &fun.arguments {
                let ty = printer.print_type(&arg.type_).to_string();
                let written = arg.annotation.as_ref().map(|ty| ty.location());
                // The host adds the type of an input at the place of its parameter.
                if written == Some(arg.location) {
                    continue;
                }
                let end = match written {
                    Some(at) => at.end as usize,
                    None => arg.location.end as usize,
                };
                let start = written.map_or(end, |at| source[..at.start as usize].trim_end().len());
                let old = written.map(|at| &source[at.start as usize..at.end as usize]);
                if let Some(text) = spoil(old, &ty) {
                    edits.push((start..end, text));
                }
            }
        }
        changed += edits.len();
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        for (range, text) in edits {
            source.replace_range(range, &text);
        }
    }
    (next, changed)
}

/// Follow the printed lines until the project checks or a refusal prints none.
fn follow(
    config: &str,
    beside: &project::Beside,
    mut sources: Sources,
) -> (Sources, Option<Diagnostic>, usize) {
    for round in 0..24 {
        let Err(error) = project::check_config(config, &mut sources.clone(), beside) else {
            return (sources, None, round);
        };
        let before = sources.clone();
        if !obey(&mut sources, &error) {
            return (sources, Some(error), round);
        }
        assert_ne!(before, sources, "{}", error.message);
    }
    panic!("24 rounds\n{sources:#?}");
}

pub(super) fn obeyed(
    config: &str,
    beside: &project::Beside,
    sources: &Sources,
    app: &project::Checked,
    totals: &mut [usize; 3],
) {
    // A type that says nothing, on every parameter without one.
    let (added, n) = spoiled(sources, app, |old, ty| {
        let open = ty.split(|c: char| !c.is_alphanumeric());
        let open = open.into_iter().any(|word| word.len() == 1);
        (old.is_none() && !open).then(|| format!(" {ty}"))
    });
    let (after, left, rounds) = follow(config, beside, added);
    // One refusal lists every needless annotation of the project.
    assert!(rounds <= 1, "{rounds} rounds");
    assert!(left.is_none(), "{left:?}\n{after:#?}");
    assert_eq!(after, *sources);
    totals[0] += n;
    // The same types in the spelling of another language.
    let (colons, n) = spoiled(sources, app, |old, _| Some(format!(": {}", old?)));
    let (after, left, _) = follow(config, beside, colons);
    assert!(left.is_none(), "{left:?}\n{after:#?}");
    assert_eq!(after, *sources);
    totals[1] += n;
    // Without any type, the Kit prints each header that only one type fits.
    let (bare, n) = spoiled(sources, app, |old, _| old.map(|_| Text::new()));
    let (after, left, _) = follow(config, beside, bare);
    match left {
        None => assert_eq!(after, *sources),
        // Several types fit, so the author chooses. No printed line was wrong.
        Some(error) => assert!(!error.code.starts_with('P'), "{error:?}\n{after:#?}"),
    }
    totals[2] += n;
}

#[test]
fn the_lines_printed_for_a_starter_check() {
    let mut totals = [0; 3];
    for profile in [Profile::Tasks, Profile::Records, Profile::Ui] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("starter");
        crate::starter::web(&root, 5, profile).unwrap();
        let config = project::config(&root).unwrap();
        let beside = project::Beside::read(&root).unwrap();
        let sources = project::load(&root).unwrap();
        let app = project::check_config(&config, &mut sources.clone(), &beside).unwrap();
        obeyed(&config, &beside, &sources, &app, &mut totals);
    }
    println!("starters: {totals:?}");
    assert!(totals.iter().all(|n| *n > 3), "{totals:?}");
}
