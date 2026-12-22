//! Every Edition 4 example, rewritten by a mechanical rule, must compile to the
//! same BEAM instructions under Edition 5.
use super::*;
use std::{fs, path::Path};
use tiktoken_rs::o200k_base_singleton;

type Sources = BTreeMap<String, String>;

/// Drop each module that a unique name does not need and name each field.
fn convert(module: &str, source: &str, index: &Index, policy: &Policy, fields: bool) -> String {
    use Token::*;
    let tokens = scan(module, source).unwrap();
    let types_only = ordinary(&tokens);
    let lines = declarations(source, &tokens);
    let places = match types_only {
        true => vec![Place::Type; tokens.len()],
        false => super::places(&tokens, &lines),
    };
    let own = match types_only {
        true => index.0[module].clone(),
        false => variants(module, source, &lines).unwrap(),
    };
    let mut edits: Vec<(usize, usize, std::string::String)> = Vec::new();
    for (i, window) in tokens.windows(3).enumerate() {
        match window {
            // A header writes name::Type.
            [
                (_, Name { .. } | DiscardName { .. }, _),
                (at, Colon, end),
                _,
            ] if !types_only && places[i] == Place::Type => {
                edits.push((*at as usize, *end as usize, "::".into()));
            }
            // A print takes the rest of its row.
            [(_, Tilde, _), (_, Name { name }, _), (open, LeftParen, _)] if name == "p" => {
                let args = arguments(&tokens, i + 2).expect("a print");
                let close = &tokens[args[0].end];
                let text = matches!(tokens[i + 3].1, String { .. });
                let space = if text { "" } else { " " };
                edits.push((*open as usize, *open as usize + 1, space.into()));
                edits.push((close.0 as usize, close.2 as usize, "".into()));
            }
            _ => {}
        }
    }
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

/// Name and arguments of a call that starts the text, and where it ends.
fn call(text: &str) -> Option<(&str, Vec<&str>, usize)> {
    let tokens = scan("call", text).ok()?;
    let open = tokens.iter().position(|t| t.1 == Token::LeftParen)?;
    let name = &text[..tokens[open].0 as usize];
    if !name
        .chars()
        .all(|c| c.is_alphanumeric() || "_.".contains(c))
        || name.is_empty()
    {
        return None;
    }
    let args = arguments(&tokens, open)?;
    let close = args.last().map_or(open + 1, |arg| arg.end);
    let slice =
        |arg: &Range<usize>| &text[tokens[arg.start].0 as usize..tokens[arg.end - 1].2 as usize];
    Some((
        name,
        args.iter().map(slice).collect(),
        tokens[close].2 as usize,
    ))
}

/// `f(g(x),2)` as `x |> g f(2)`.
fn stages(text: &str) -> (std::string::String, Vec<std::string::String>) {
    let whole = call(text).filter(|(_, args, end)| *end == text.len() && !args.is_empty());
    let Some((name, args, _)) = whole else {
        return (text.into(), vec![]);
    };
    let (inputs, mut found) = match call(args[0]) {
        // Only a literal or a variable can follow a later stage.
        Some((_, inner, end))
            if end == args[0].len()
                && !inner.is_empty()
                && args[1..]
                    .iter()
                    .all(|arg| scan("extra", arg).unwrap().len() == 1) =>
        {
            stages(args[0])
        }
        // A pipe takes an input with an operator in parentheses.
        _ => {
            let grouped = args.iter().map(|arg| {
                let tokens = scan("input", arg).unwrap();
                let operator = |t: &Token| t.guard_precedence().is_some();
                match crate::equations::positions("input", &tokens, operator)
                    .unwrap()
                    .is_empty()
                {
                    true => (*arg).to_owned(),
                    false => format!("({arg})"),
                }
            });
            return (grouped.collect::<Vec<_>>().join(","), vec![name.into()]);
        }
    };
    let rest = args[1..].join(",");
    found.push(if rest.is_empty() {
        name.into()
    } else {
        format!("{name}({rest})")
    });
    (inputs, found)
}

/// Apply what a refusal of the merged grammar asks for.
fn repair(source: &mut std::string::String, error: &Diagnostic) -> bool {
    let at = error.offset as usize;
    let row = source[at..].find('\n').map_or(source.len(), |n| at + n);
    if error.message.contains("without ()") {
        source.replace_range(at..at + 2, "");
    } else if error.message.contains("directly with ~p") {
        let name = source[at + 4..row].trim_end_matches('"').to_owned();
        source.replace_range(at..row, &format!("~p {name}"));
    } else if error.message.contains("|>") {
        let printed = source[at..row].starts_with("~p ") || source[..at].ends_with("~p ");
        let start = if source[..at].ends_with("~p ") {
            at - 3
        } else {
            at
        };
        let from = if printed { start + 3 } else { start };
        let end = from + call(&source[from..row]).expect("a call").2;
        let (inputs, found) = stages(&source[from..end]);
        let print = if printed { " ~p" } else { "" };
        let chain = format!("{inputs} |> {}{print}", found.join(" "));
        source.replace_range(start..end, &chain);
    } else {
        return false;
    }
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
    let mut totals = [0; 3];
    let mut compared = 0;
    let mut skipped = Vec::new();
    for root in roots {
        let Ok(config) = fs::read_to_string(root.join("aiv.toml")) else {
            continue;
        };
        if project::edition(&config) != Some(4) {
            continue;
        }
        let sources = project::load(&root).unwrap();
        let before = match project::check_config(&config, &mut sources.clone()) {
            Ok(app) => app,
            // The native programs need another Kit. The others lack a generated module.
            Err(error) => {
                skipped.push(root.file_name().unwrap().to_owned());
                println!("{root:?} skipped · {}", error.message);
                continue;
            }
        };
        let config = config.replacen("edition = 4", "edition = 5", 1);
        let manifest = aiv_transition::manifest(&config).unwrap();
        let destinations = manifest.outbound;
        let mut index = Index::build(&sources, &before.policies, &destinations).unwrap();
        if let Some(web) = &manifest.web {
            let inputs = inputs::parse(manifest.inputs, &before.policies).unwrap();
            let entry = &manifest.entry;
            index
                .views(entry, &sources[entry], &web.projections, inputs.get(entry))
                .unwrap();
        }
        let rewrite = |fields| -> Sources {
            let convert = |(name, source): (&std::string::String, &std::string::String)| {
                let policy = &before.policies[name];
                (name.clone(), convert(name, source, &index, policy, fields))
            };
            sources.iter().map(convert).collect()
        };
        let (bare, mut after) = (rewrite(false), rewrite(true));
        let app = loop {
            match project::check_config(&config, &mut after.clone()) {
                Ok(app) => break app,
                Err(error) => {
                    let source = after.get_mut(&error.module);
                    let fixed = source.is_some_and(|source| repair(source, &error));
                    assert!(fixed, "{root:?} {error:?}\n{after:#?}");
                }
            }
        };
        let (old, new) = (beam(&before), beam(&app));
        assert!(old.keys().eq(new.keys()), "{root:?}");
        for (function, code) in &old {
            assert_eq!(code, &new[function], "{root:?} {function}");
        }
        assert_eq!(before.effects, app.effects, "{root:?}");
        let counts = [count(&sources), count(&bare), count(&after)];
        println!("{:?} {counts:?}", root.file_name().unwrap());
        for (total, n) in totals.iter_mut().zip(counts) {
            *total += n;
        }
        compared += 1;
    }
    println!("edition 4, names without modules, edition 5: {totals:?} in {compared} projects");
    let native = cfg!(feature = "native");
    let expected: &[&str] = if native {
        &["prisma", "selector"]
    } else {
        &["arm64", "prisma", "qwen", "selector"]
    };
    assert_eq!(skipped, expected);
    assert!(compared > 12, "{compared}");
}
