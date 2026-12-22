//! Every Edition 4 example, rewritten by a mechanical rule, must compile to the
//! same BEAM instructions under Edition 5.
use super::*;
use std::{fs, path::Path};
use tiktoken_rs::o200k_base_singleton;

mod finished;

type Sources = BTreeMap<String, String>;

/// Drop each module that a unique name does not need and name each field.
fn convert(module: &str, source: &str, index: &Index, policy: &Policy, fields: bool) -> String {
    use Token::*;
    let lowered = types::lower(module, source, &scan(module, source).unwrap()).unwrap();
    let (tokens, types_only) = (lowered.tokens, lowered.data);
    let lines = declarations(source, &tokens);
    let places = match types_only {
        true => vec![Place::Type; tokens.len()],
        false => super::places(&tokens, &lines),
    };
    let own = match types_only {
        true => index.0[module].clone(),
        false => variants(source, &lines),
    };
    let mut edits: Vec<(usize, usize, std::string::String)> = Vec::new();
    for (i, (at, token, _)) in tokens.iter().enumerate() {
        let UpName { name } = token else { continue };
        if places[i] == Place::Effect {
            continue;
        }
        let qualifier = match tokens[..i] {
            [.., (start, Name { name: ref q }, _), (_, Dot, _)] => Some((start, q)),
            _ => None,
        };
        let found = index.find(policy, &own, name);
        let owner = qualifier.and_then(|(_, q)| {
            let declares = |p: &&std::string::String| {
                last(p) == q
                    && index
                        .0
                        .get(*p)
                        .is_some_and(|n| n.contains_key(name.as_str()))
            };
            policy.imports.iter().find(declares)
        });
        if let (Some((start, _)), Found::One(_)) = (qualifier, found) {
            edits.push((start as usize, *at as usize, std::string::String::new()));
        }
        let names = match owner {
            Some(path) => &index.0[path],
            None => &own,
        };
        let labels = names.get(name.as_str()).filter(|labels| labels.len() > 1);
        let (Some(labels), true, Place::Value) = (labels, fields, places[i]) else {
            continue;
        };
        let args = arguments(&tokens, i + 1).expect("a call");
        let update = matches!(tokens[args[0].start].1, DotDot);
        let mut skipped = false;
        for (k, range) in args.iter().enumerate() {
            let arg = &tokens[range.clone()];
            let (start, end) = (arg[0].0 as usize, arg.last().unwrap().2 as usize);
            let final_argument = k + 1 == args.len();
            match arg {
                [(_, DotDot, _), ..] => {}
                [(_, Name { name: label }, _), (_, Colon, _), value @ ..] => {
                    assert!(update);
                    if matches!(value, [(_, Name { name }, _)] if name == label) {
                        edits.push((start, end, label.to_string()));
                    }
                }
                [(_, DiscardName { .. }, _)] if final_argument => {
                    edits.push((start, end, "..".into()));
                    skipped = false;
                }
                [(_, DiscardName { .. }, _)] => {
                    let next = tokens[args[k + 1].start].0 as usize;
                    edits.push((start, next, std::string::String::new()));
                    skipped = true;
                }
                [(_, Name { name }, _)] if *name == labels[k].0 => {}
                _ => edits.push((start, start, format!("{}: ", labels[k].0))),
            }
            if final_argument && skipped {
                edits.push((end, end, ", ..".into()));
            }
        }
    }
    // From the end. A cut and an insertion at one place keep the insertion first.
    edits.sort_by_key(|(start, end, _)| std::cmp::Reverse((*start, *end)));
    let mut text = source.to_owned();
    for (start, end, to) in edits {
        text.replace_range(start..end, &to);
    }
    text
}

/// Declare every type, and annotate every parameter, as Edition 5 does.
fn declare(module: &str, source: &str) -> std::string::String {
    let mut source = source.to_owned();
    while let Err(error) = types::lower(module, &source, &scan(module, &source).unwrap()) {
        assert!(repair(&mut source, &error), "{error:?}\n{source}");
    }
    source
}

/// Apply the repair that a refusal of the merged grammar carries.
fn repair(source: &mut std::string::String, error: &Diagnostic) -> bool {
    let evidence = error
        .cause
        .as_ref()
        .and_then(|cause| cause.evidence.as_ref());
    let Some(Evidence::Edits { options, .. }) = evidence else {
        return false;
    };
    let [(_, edits)] = options.as_slice() else {
        return false;
    };
    edits.iter().for_each(|edit| edit.apply(source));
    true
}

/// The BEAM instructions of every function. A chain names its intermediate value and
/// moves functions in the generated Erlang, so compare what OTP makes of both.
fn beam(app: &project::Checked) -> BTreeMap<std::string::String, std::string::String> {
    let dir = tempfile::tempdir().unwrap();
    let mut erlc = std::process::Command::new("erlc");
    erlc.current_dir(dir.path()).arg("-S");
    for (name, ast) in &app.modules {
        let file = format!("{}.erl", backend::beam_name(name));
        fs::write(dir.path().join(&file), backend::generate(ast)).unwrap();
        erlc.arg(file);
    }
    let out = erlc.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut found = BTreeMap::new();
    for name in app.modules.keys() {
        let file = dir.path().join(format!("{}.S", backend::beam_name(name)));
        let text = fs::read_to_string(file).unwrap();
        for body in text.split("\n\n\n").filter(|b| b.contains("{function, ")) {
            let start = body.find("{function, ").unwrap();
            let (head, lines) = body[start..].split_once('\n').unwrap();
            // Positions in the generated file and label numbers carry no meaning.
            let lines: Vec<_> = lines.lines().filter(|l| !l.contains("{line,")).collect();
            let text = lines.join("\n").replace("{label,", "{f,");
            let mut labels: Vec<&str> = Vec::new();
            let mut code = std::string::String::new();
            for (i, part) in text.split("{f,").enumerate() {
                let digits =
                    part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let (number, rest) = part.split_at(if i == 0 { 0 } else { digits });
                if i > 0 {
                    let known = labels.iter().position(|label| *label == number);
                    code += &format!("L{}", known.unwrap_or(labels.len()));
                    if known.is_none() {
                        labels.push(number);
                    }
                }
                code += rest;
            }
            let head = head.rsplit_once(", ").unwrap().0;
            found.insert(format!("{name} {head}"), code);
        }
    }
    found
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
                Some((_, text)) => {
                    assert_eq!(text, body, "{module}\n{header}{mangled}");
                    read[1] += 1;
                }
                None => read[2] += 1,
            }
        }
    }
}

/// No example has a binding below an arrow yet.
#[test]
fn the_reader_gives_bindings_below_an_arrow_back() {
    let mut read = [0; 3];
    let source = "f n = case n\n  5 ->\n    let y = case n\n      5 -> 1\n      _ -> 2\n    case y\n      1 ->\n        let z = y + 6\n        z * 10\n      _ -> 3\n  _ -> 0\ng n =\n  n > 9 -> 1\n  n > 3 ->\n    let y = n + 1\n    let z = y * 2\n    y + z\n  _ -> 0\n";
    faithful("main", source, &mut read);
    assert_eq!(read[0], 2, "{read:?}");
}

#[test]
fn every_edition_4_example_compiles_to_the_same_program() {
    let count = |sources: &Sources| -> usize {
        let encode =
            |text: &std::string::String| o200k_base_singleton().encode_ordinary(text).len();
        sources.values().map(encode).sum()
    };
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut roots: Vec<_> = fs::read_dir(examples)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    roots.sort();
    let mut totals = [0; 4];
    let mut compared = 0;
    let mut read = [0; 3];
    let mut obeyed = [0; 3];
    let mut pairs = 0;
    let mut skipped = Vec::new();
    for root in roots {
        let Ok(config) = fs::read_to_string(root.join("aiv.toml")) else {
            continue;
        };
        if project::edition(&config) != Some(4) {
            continue;
        }
        let sources = project::load(&root).unwrap();
        let beside = project::Beside::read(&root).unwrap();
        let before = match project::check_config(&config, &mut sources.clone(), &beside) {
            Ok(app) => app,
            // The native programs need another Kit. The others lack a generated module.
            Err(error) => {
                skipped.push(root.file_name().unwrap().to_owned());
                println!("{root:?} skipped · {}", error.message);
                continue;
            }
        };
        let config = config
            .replacen("edition = 4", "edition = 5", 1)
            .replace("via = \"~p\"", "via = \"print\"");
        let manifest = aiv_transition::manifest(&config).unwrap();
        let destinations = manifest.outbound;
        let typed: Sources = sources
            .iter()
            .map(|(name, source)| (name.clone(), declare(name, source)))
            .collect();
        let mut index = Index::build(&typed, &before.policies, &destinations).unwrap();
        if let Some(web) = &manifest.web {
            let inputs = inputs::parse(manifest.inputs, &before.policies).unwrap();
            let entry = &manifest.entry;
            index
                .views(entry, &typed[entry], &web.projections, inputs.get(entry))
                .unwrap();
        }
        let rewrite = |fields| -> Sources {
            let convert = |(name, source): (&std::string::String, &std::string::String)| {
                let policy = &before.policies[name];
                (name.clone(), convert(name, source, &index, policy, fields))
            };
            typed.iter().map(convert).collect()
        };
        let (bare, mut after) = (rewrite(false), rewrite(true));
        let app = loop {
            match project::check_config(&config, &mut after.clone(), &beside) {
                Ok(app) => break app,
                Err(error) => {
                    let source = after.get_mut(&error.module);
                    let fixed = source.is_some_and(|source| repair(source, &error));
                    assert!(fixed, "{root:?} {error:?}\n{after:#?}");
                }
            }
        };
        // Edition 5 prints with a function that also returns the text. The call is the
        // one difference that this comparison allows.
        let words = |code: std::string::String| {
            code.replace(
                "{extfunc,aiv_rt,println,1}",
                "{extfunc,aiv@console,print,1}",
            )
        };
        for (name, text) in after.iter().filter(|(name, _)| !name.starts_with("aiv/")) {
            faithful(name, text, &mut read);
        }
        let mut old = beam(&before);
        old.values_mut()
            .for_each(|code| *code = words(std::mem::take(code)));
        let new = beam(&app);
        assert!(old.keys().eq(new.keys()), "{root:?}");
        for (function, code) in &old {
            assert_eq!(code, &new[function], "{root:?} {function}");
        }
        assert_eq!(before.effects, app.effects, "{root:?}");
        finished::obeyed(&config, &beside, &after, &app, &mut obeyed);
        pairs += finished::both_named(&config, &beside, &after);
        let counts = [&sources, &typed, &bare, &after].map(count);
        println!("{:?} {counts:?}", root.file_name().unwrap());
        for (total, n) in totals.iter_mut().zip(counts) {
            *total += n;
        }
        compared += 1;
    }
    println!(
        "edition 4, types, names without modules, edition 5: {totals:?} in {compared} projects"
    );
    let native = cfg!(feature = "native");
    let expected: &[&str] = if native {
        &["prisma", "selector"]
    } else {
        &["arm64", "prisma", "qwen", "selector"]
    };
    assert_eq!(skipped, expected);
    // Every equation as it stands, on one row, and with its pipe on several rows.
    println!("bodies read as written, mangled and given back, mangled and left alone: {read:?}");
    assert!(read[0] > 150 && read[1] > 100, "{read:?}");
    println!("annotations added, spelled with a colon and left out: {obeyed:?}");
    assert!(obeyed.iter().all(|n| *n > 30), "{obeyed:?}");
    println!("pairs of damaged equations, both named and no other: {pairs}");
    assert!(pairs > 60, "{pairs}");
    assert!(compared > 12, "{compared}");
}
