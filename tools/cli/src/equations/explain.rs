//! The checker of the core says what is wrong in its own words. Aiv says what to
//! write, and prints the line when only one is possible.
use super::{
    Spanned, Token, declarations, fit, foreign, forms, html, loops, names::Index, pipes, scan,
    words::respelled,
};
use crate::{Diagnostic, Policy, project, repair::Evidence};
use aiv_transition::show::Message;
use std::collections::{BTreeMap, BTreeSet};

type Text = std::string::String;

/// Start of the row that holds this token.
pub(super) fn row(tokens: &[Spanned], at: usize) -> usize {
    let before = tokens[..at].iter().rposition(|t| t.1 == Token::NewLine);
    before.map_or(0, |i| i + 1)
}

/// The complete expression of a row, after `=`, `->` or neither.
pub(super) fn result(tokens: &[Spanned], at: usize) -> Option<&[Spanned]> {
    let start = row(tokens, at);
    let head = tokens[start..at]
        .iter()
        .rposition(|t| matches!(t.1, Token::Equal | Token::RArrow));
    let start = start + head.map_or(0, |i| i + 1);
    let end = tokens[at..].iter().position(|t| t.1 == Token::NewLine);
    let end = end.map_or(tokens.len(), |i| at + i);
    (start < end).then(|| &tokens[start..end])
}

/// `f"total $n"` with an Int becomes `f"total $n:d"`, and `f"to $o.name"` becomes
/// `o.name |> f"to $0"`. `ty` is the type of the name.
fn slot(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
    ty: &str,
    fields: impl Fn(&str) -> bool,
) -> Option<Diagnostic> {
    use Token::*;
    // The checker points behind the dollar.
    let at = at
        .checked_sub(1)
        .filter(|at| source.as_bytes().get(*at) == Some(&b'$'))?;
    let inside = |t: &Spanned| matches!(t.1, String { .. }) && (t.0..t.2).contains(&(at as u32));
    let literal = tokens.iter().position(inside)?;
    let formatted = matches!(tokens.get(literal.checked_sub(1)?), Some((_, Name { name }, end))
        if name == "f" && *end == tokens[literal].0);
    let word = |text: &str| -> Text {
        text.chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect()
    };
    let mut name = word(&source[at + 1..]);
    let field = source[at + 1 + name.len()..].strip_prefix('.').map(word);
    // `$n.txt` is a name and a text, unless the value has that field.
    let field = field.filter(|field| fields(field));
    if !formatted || name.is_empty() || field.is_none() && ty != "Int" {
        return None;
    }
    let Some(field) = field else {
        let why = format!("{name} is an Int. A template writes it with :d.");
        let end = at + 1 + name.len();
        let change = vec![(end..end, ":d".to_owned())];
        return Some(respelled("T001", module, source, at, why, change).known());
    };
    name = format!("{name}.{field}");
    let why = "A string takes names. Give a field to it as an input.";
    let general = || {
        let message = format!("{why} Bind it first, as in {field} = {name}, and write ${field}.");
        Diagnostic::at("T001", module, at as u32, message)
    };
    let body = result(tokens, literal)?;
    let range = body[0].0 as usize..body[body.len() - 1].2 as usize;
    let start = tokens[literal - 1].0 as usize;
    let text = &source[start..tokens[literal].2 as usize];
    let cut = at - start;
    let written = |index: usize| {
        let rest = &text[cut + 1 + name.len()..];
        format!("{}${index}{rest}", &text[..cut])
    };
    let next = match body.iter().position(|t| t.1 == Pipe) {
        // The literal is a template already. Give it one more input.
        Some(pipe) if body.get(pipe + 1).is_some_and(|t| t.0 as usize == start) => {
            let inputs = super::positions(module, &body[..pipe], |t| *t == Comma).ok()?;
            let before = &source[range.start..body[pipe - 1].2 as usize];
            let after = &source[tokens[literal].2 as usize..range.end];
            format!("{before},{name} |> {}{after}", written(inputs.len() + 1))
        }
        Some(_) => return Some(general()),
        None if range.start == start && range.end == tokens[literal].2 as usize => {
            format!("{name} |> {}", written(0))
        }
        // The literal is the only input of the calls around it.
        None => match pipes::moved(&source[range.clone()]) {
            Some(chain) if chain.starts_with(&format!("{text} |> ")) => {
                format!("{name} |> {}{}", written(0), &chain[text.len() + 3..])
            }
            _ => return Some(general()),
        },
    };
    Some(respelled("T001", module, source, at, why, vec![(range, next)]).known())
}

/// Reading a field needs the type of the value. If one type alone has every field
/// that the equation reads, write it.
fn owner(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
    index: &Index,
    policy: &Policy,
) -> Option<Diagnostic> {
    use Token::*;
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let (_, Name { name }, _) = &tokens[place] else {
        return None;
    };
    let lines = declarations(source, tokens);
    let line = lines
        .iter()
        .find(|line| line[0].0 as usize <= at && at < line[line.len() - 1].2 as usize)?;
    let read = |window: &[Spanned]| match window {
        [
            (_, Name { name: own }, _),
            (_, Dot, _),
            (_, Name { name: field }, _),
        ] if own == name => Some(field.to_string()),
        _ => None,
    };
    let fields: BTreeSet<_> = line.windows(3).filter_map(read).collect();
    let list = fields.iter().cloned().collect::<Vec<_>>().join(", ");
    let owners = index.owners(module, policy, &fields);
    let equal = line.iter().position(|t| t.1 == Equal)?;
    let header = line.get(super::parameter_start(line)..equal)?;
    let parameter = header
        .iter()
        .find(|t| matches!(&t.1, Name { name: own } if own == name));
    let why = format!(
        "Reading {name}.{} needs the type of {name}.",
        fields.first()?
    );
    // An element of a list takes its type from the list.
    let element = || {
        let place = line.iter().position(|t| t.0 as usize == at)?;
        let start = row(line, place);
        let arrow = start + line[start..].iter().position(|t| t.1 == RArrow)?;
        let pattern = &line[start..arrow];
        let listed = matches!(pattern[0].1, LeftSquare)
            && pattern.windows(2).any(|w| {
                matches!(w[0].1, LeftSquare | Comma)
                    && matches!(&w[1].1, Name { name: own } if own == name)
            });
        let (_, Name { name: list }, _) = &line[line.iter().position(|t| t.1 == Case)? + 1] else {
            return None;
        };
        let list = header
            .iter()
            .find(|t| matches!(&t.1, Name { name } if name == list));
        list.filter(|_| listed)
    };
    let (parameter, listed) = match (parameter, element()) {
        (None, Some(list)) => (Some(list), true),
        (parameter, _) => (parameter, false),
    };
    let Some(parameter) = parameter else {
        let message = format!("{why} Give {name} to an equation whose parameter names the type.");
        return Some(Diagnostic::at("T001", module, at as u32, message));
    };
    // It has a type already, and that one lacks the field.
    let own = tokens.iter().skip_while(|t| t.0 != parameter.0).nth(1);
    if own.is_some_and(|t| matches!(t.1, UpName { .. })) {
        return None;
    }
    match owners.as_slice() {
        [only] => {
            let end = parameter.2 as usize;
            let ty = if listed {
                format!(" List({only})")
            } else {
                format!(" {only}")
            };
            let change = vec![(end..end, ty)];
            Some(respelled("T001", module, source, at, why, change).known())
        }
        [] => {
            let message = format!("{why} No type in scope has {list}.");
            Some(Diagnostic::at("T001", module, at as u32, message))
        }
        several => {
            let message = format!(
                "{why} {} have {list}. Write one after {name} in the header.",
                several.join(" and ")
            );
            Some(Diagnostic::at("T001", module, at as u32, message))
        }
    }
}

/// A type in a sentence.
fn one(ty: &str) -> Text {
    let vowel = ty.starts_with(['A', 'E', 'I', 'O', 'U']);
    format!("{} {ty}", if vowel { "an" } else { "a" })
}

/// The types of the parameters in `fn(Int, List(a)) -> Int`.
fn parameters(ty: &str) -> Option<Vec<&str>> {
    let rest = ty.strip_prefix("fn(")?;
    let (mut depth, mut start, mut found) = (0usize, 0usize, Vec::new());
    for (i, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ')' | ',' if depth == 0 => {
                let own = rest[start..i].trim();
                found.extend((!own.is_empty()).then_some(own));
                start = i + 1;
                if c == ')' {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

/// What a stage of a chain takes and gets, and what its author can do.
fn staged(
    source: &str,
    tokens: &[Spanned],
    at: usize,
    wanted: &str,
    given: &str,
    page: bool,
) -> Option<(Text, Text)> {
    use Token::*;
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let row = tokens[..place].iter().rev().take_while(|t| t.1 != NewLine);
    row.into_iter().find(|t| t.1 == Pipe)?;
    let starts = |t: &Spanned| matches!(t.1, NewLine | Equal | RArrow);
    let first = tokens[..place].iter().rposition(starts);
    let input = first.filter(|_| tokens[place - 1].1 == Pipe);
    let input = input.map(|first| first + 1..place - 1);
    let end = match &tokens[place..] {
        [(_, Name { .. }, _), (_, Dot, _), (_, Name { .. }, end), ..] => *end,
        [(_, Name { .. } | UpName { .. }, end), ..] => *end,
        _ => return None,
    };
    let name = &source[at..end as usize];
    // The author can change an equation of this module, and no other function.
    let own = end == tokens[place].2;
    let lines = declarations(source, tokens);
    let own = own && lines.iter().any(|line| line[0].1 == tokens[place].1);
    let (wanted, given) = (parameters(wanted)?, parameters(given)?);
    match (wanted.as_slice(), given.as_slice()) {
        ([takes], [gets]) if page && let Some(why) = html::stage(source, tokens, input, name, takes, gets) => {
            Some((why, Text::new()))
        }
        ([takes], [gets]) => Some((
            format!(
                "{name} takes {}, and the chain gives it {}.",
                one(takes),
                one(gets)
            ),
            match own {
                true => format!(
                    "What stands before {name} has to give {}, or {name} has to take {}.",
                    one(takes),
                    one(gets)
                ),
                false => format!("What stands before {name} has to give {}.", one(takes)),
            },
        )),
        // With another number of parameters, the compiler names the two the other way round.
        ([_], takes) if takes.len() > 1 => Some((
            format!(
                "{name} takes {} values, and the chain gives it one.",
                takes.len()
            ),
            format!("Write the others in parentheses after {name}."),
        )),
        _ => None,
    }
}

/// The equation of this module that a refused argument goes to, if one of its templates
/// decides the type: `show writes it as $s:d, and :d takes an Int.`
fn slotted(source: &str, tokens: &[Spanned], at: usize, wanted: &str, given: &str) -> Option<Text> {
    use Token::*;
    // Only an Int and a String can go into a slot, and `:d` tells them apart.
    let decimal = match () {
        _ if wanted.contains("Int") && given.contains("String") => true,
        _ if wanted.contains("String") && given.contains("Int") => false,
        _ => return None,
    };
    let lines = declarations(source, tokens);
    let equation = |token: &Spanned| {
        let line = lines.iter().find(|line| line[0].1 == token.1)?;
        match &line[0].1 {
            Name { name } => Some((name.as_str(), *line)),
            _ => None,
        }
    };
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let ((name, line), given) = match equation(&tokens[place]) {
        Some(stage) => (stage, None),
        // The call around this argument, and the place of the argument in it.
        None => {
            let (mut depth, mut k) = (0usize, 0usize);
            let open = tokens[..place].iter().rposition(|t| {
                match t.1 {
                    RightParen | RightSquare | RightBrace => depth += 1,
                    LeftParen | LeftSquare | LeftBrace if depth > 0 => depth -= 1,
                    LeftParen => return true,
                    Comma if depth == 0 => k += 1,
                    _ => {}
                }
                false
            })?;
            (equation(tokens.get(open.checked_sub(1)?)?)?, Some(k))
        }
    };
    let equal = line.iter().position(|t| t.1 == Equal)?;
    let header = line.get(super::parameter_start(line)..equal)?;
    let names = header.iter().enumerate().filter_map(|(i, t)| match &t.1 {
        // The module of a type is no parameter.
        Name { name } if !matches!(header.get(i + 1), Some((_, Dot, _))) => Some(name.as_str()),
        _ => None,
    });
    let names = names
        .enumerate()
        .filter(|(i, _)| given.is_none_or(|k| k == *i));
    for (_, parameter) in names {
        for pair in line[equal..].windows(2) {
            let [(_, Name { name: f }, end), (start, String { .. }, stop)] = pair else {
                continue;
            };
            if f != "f" || end != start {
                continue;
            }
            let text = &source[*start as usize..*stop as usize];
            for (i, _) in text.match_indices(&format!("${parameter}")) {
                let rest = &text[i + 1 + parameter.len()..];
                let whole = !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
                if whole && rest.starts_with(":d") == decimal {
                    return Some(match decimal {
                        true => format!(
                            "{name} writes it as ${parameter}:d, and :d takes an Int. Give {name} an Int, or write ${parameter} there."
                        ),
                        false => format!(
                            "{name} writes it as ${parameter}, and an Int needs ${parameter}:d."
                        ),
                    });
                }
            }
        }
    }
    None
}

/// `board(town: "Lima", gate: "B2")` with every parameter by its name and in its place.
fn labelled(module: &str, source: &str, tokens: &[Spanned], at: usize) -> Option<Diagnostic> {
    use Token::*;
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let mut depth = 0usize;
    let open = tokens[..place].iter().rposition(|t| {
        match t.1 {
            RightParen | RightSquare | RightBrace => depth += 1,
            LeftParen | LeftSquare | LeftBrace if depth > 0 => depth -= 1,
            LeftParen => return true,
            _ => {}
        }
        false
    })?;
    let called = &tokens[open.checked_sub(1)?];
    let qualified = open > 1 && tokens[open - 2].1 == Dot;
    let lines = declarations(source, tokens);
    let line = lines
        .iter()
        .find(|line| line[0].1 == called.1 && !qualified)?;
    let equal = line.iter().position(|t| t.1 == Equal)?;
    let header = line.get(super::parameter_start(line)..equal)?;
    // The module of a type is no parameter, and neither is a type variable.
    let names = header.iter().enumerate().filter_map(|(i, t)| match &t.1 {
        Name { name } if !matches!(header.get(i + 1), Some((_, Dot, _))) => Some(name),
        _ => None,
    });
    let parameters: Vec<_> = names.collect();
    let arguments = super::names::arguments(tokens, open)?;
    let labels: Option<Vec<_>> = arguments
        .iter()
        .map(|range| match &tokens[range.clone()] {
            [(start, Name { name }, _), (_, Colon, _), (value, ..), ..] => {
                Some((name, (*start as usize..*value as usize, Text::new())))
            }
            _ => None,
        })
        .collect();
    let (labels, changes): (Vec<_>, Vec<_>) = labels?.into_iter().unzip();
    let why = "Only the fields of a constructor have names.";
    (labels == parameters).then(|| respelled("T001", module, source, at, why, changes).known())
}

/// `"a" + "b"`, as other languages join text.
fn joined(module: &str, source: &str, plus: &Spanned) -> Diagnostic {
    let range = plus.0 as usize..plus.2 as usize;
    let why = "+ adds numbers. <> joins text.";
    respelled(
        "T001",
        module,
        source,
        range.start,
        why,
        vec![(range, "<>".into())],
    )
    .likely()
}

/// Why a guard cannot name this declaration.
pub(crate) fn guard(name: &str) -> Text {
    format!(
        "A guard compares local names and values. {name} has parameters or effects, or it calls this equation. Bind its result to a name above the case."
    )
}

pub(crate) const TEMPLATE: &str = " A template writes an Int, as in f\"$n:d\".";

pub(crate) const NUMBERS: &str = "<> joins two Strings, and these are two Int values. Compare them with !=, or join them in a template, as in f\"$a:d$b:d\".";

/// The two sides of a `<>` that joins two Int values. Its author can also mean `!=`, so
/// nobody knows whether they are texts.
pub(crate) fn unsure<'a>(
    source: &str,
    errors: impl Iterator<Item = &'a Diagnostic> + Clone,
) -> BTreeSet<u32> {
    let spans = errors.filter(|error| error.message.starts_with("Type mismatch"));
    let spans = spans.filter_map(|error| error.cause.as_ref()?.span);
    let mut found = BTreeSet::new();
    for left in spans.clone() {
        for right in spans.clone().filter(|right| left.end <= right.start) {
            if source[left.end as usize..right.start as usize].trim() == "<>" {
                found.extend([left.start, right.start]);
            }
        }
    }
    found
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Why `name.member` fails although a module of this name exists, and the modules for which
/// an import is enough.
fn beyond(
    policies: &BTreeMap<String, Policy>,
    index: &Index,
    module: &str,
    name: &str,
    member: &str,
) -> Option<(Text, Vec<String>)> {
    let has = |path: &str, source: &str| match path == crate::base::MODULE {
        true => crate::base::EXPORTS.contains(&member),
        false => source.contains(&format!("fn {member}(")),
    };
    let library = project::library().map(|(path, source)| (path, has(path, source)));
    let own = policies
        .iter()
        .filter(|(path, _)| *path != module && !path.starts_with("aiv/"));
    let own = own.map(|(path, policy)| (path.as_str(), policy.exports.contains(member)));
    // Exports list functions. A public type needs no entry.
    let ty = member.starts_with(|c: char| c.is_ascii_uppercase());
    // The module with the rule of a kind of record has the same name as its store.
    let store = format!("{}{name}", crate::resources::PREFIX);
    let stored = index.kept(&store).is_some_and(|source| match ty {
        true => source.contains(&format!("pub type {member} ")),
        false => source.contains(&format!("pub fn {member}(")) && !own.clone().any(|(path, has)| has && last(path) == name),
    });
    if stored && !project::reaches(policies, &store, module) {
        return Some((project::unimported(module, &store), vec![store]));
    }
    let (has, lacks): (Vec<_>, Vec<_>) = library
        .chain(own)
        .filter(|(path, _)| last(path) == name)
        .partition(|(_, has)| *has || ty);
    let (back, has): (Vec<_>, Vec<_>) = has
        .into_iter()
        .partition(|(path, _)| project::reaches(policies, path, module));
    let paths = |found: &[(&str, bool)]| {
        let paths: Vec<_> = found.iter().map(|(path, _)| *path).collect();
        paths.join(" or ")
    };
    if !has.is_empty() {
        let all = has.iter().map(|(path, _)| (*path).to_owned()).collect();
        return Some((project::unimported(module, &paths(&has)), all));
    }
    if !back.is_empty() {
        let why = format!(
            "{} depends on {module}, so {module} cannot import it.",
            paths(&back)
        );
        return Some((why, Vec::new()));
    }
    let lacks = (!lacks.is_empty()).then(|| paths(&lacks))?;
    let mut why = format!("{module} does not import {lacks}, and {lacks} exports no {member}.");
    if lacks.starts_with("aiv/") {
        why.push_str(&format!(" aivk teach --library={name} prints its functions."));
    }
    Some((why, Vec::new()))
}

/// `narrow` tells that a Float of this program has 32 bits.
pub(crate) fn explain(
    mut error: Diagnostic,
    source: &str,
    index: &Index,
    policies: &BTreeMap<String, Policy>,
    narrow: bool,
) -> Diagnostic {
    let policy = &policies[&error.module];
    let Ok(mut tokens) = scan(&error.module, source) else {
        return error;
    };
    super::reserved::free(source, &mut tokens);
    let at = error.offset as usize;
    if error.message.starts_with("Unknown type for record access")
        || error.message.contains("Gleam is not object oriented")
    {
        if let Some(better) = loops::method(&error.module, source, &tokens, at) {
            return better;
        }
    }
    let contract = error.cause.as_ref().and_then(|cause| cause.evidence.as_ref());
    let contract = contract.and_then(|evidence| match evidence {
        Evidence::Contract(contract) => Some(contract),
        _ => None,
    });
    let ty = |key: &str| contract?.get(key)?.as_str();
    let types = ty("type").zip(ty("given"));
    let message = error.message.to_string();
    if let Some((place, why)) = loops::explain(source, &tokens, at, &message, types) {
        (error.offset, error.message) = (place, why.into());
        return error;
    }
    if error.message.starts_with("Unknown type for record access") {
        if let Some(better) = owner(&error.module, source, &tokens, at, index, policy) {
            return better;
        }
        error.message = "Reading a field needs the type of the value. Give it to an equation whose parameter names the type.".into();
        return error;
    }
    if error.message.starts_with("Recursive type") {
        error.message = "This value would be a part of itself, so it has no type.".into();
        return error;
    }
    if let Some(end) = error.message.find("Gleam is not object oriented") {
        let start = error.message[..end].trim_end().to_owned();
        let ours = "A value has no methods. Give it to a function, as in f(x).";
        error.message = Message::compiler(&format!("{start}\n{ours}"));
        return error;
    }
    if error
        .message
        .starts_with("Private type used in public interface")
    {
        let name = |t: &Spanned| match &t.1 {
            Token::Name { name } => Some(name.to_string()),
            _ => None,
        };
        let equation = tokens.iter().find(|t| t.0 as usize == at).and_then(name);
        let ty = error
            .message
            .lines()
            .find_map(|line| line.strip_prefix("    "));
        if let (Some(equation), Some(ty)) = (equation, ty) {
            error.message = format!(
                "{equation} is exported and uses {ty}, which is private beside equations. Declare {ty} in a module that holds only types, or take {equation} out of exports."
            ).into();
        }
        return error;
    }
    if error.message.starts_with("Invalid guard variable") {
        let name = tokens
            .iter()
            .find(|t| t.0 as usize == at)
            .map(|t| match &t.1 {
                Token::Name { name } | Token::UpName { name } => name.to_string(),
                _ => Text::new(),
            });
        let name = name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "It".into());
        error.message = guard(&name).into();
        return error;
    }
    if error.message.contains("To join two strings together")
        && let Some(plus) = tokens.iter().find(|t| t.0 as usize == at)
    {
        return joined(&error.module, source, plus);
    }
    if error
        .message
        .contains("To index into a tuple we need to know its size")
        && let Some((_, Token::Name { name }, _)) = tokens.iter().find(|t| t.0 as usize == at)
    {
        error.message = format!(
            "Reading a part of {name} needs the type of {name}. Write it in the header, as in {name} #(Int, String), or match the tuple with case."
        )
        .into();
        return error;
    }
    // Names of other languages for what every module has.
    if error.message.starts_with("Unknown variable") || error.message.starts_with("Unknown type") {
        let names = [
            ("Err", "Error"),
            ("TRUE", "True"),
            ("FALSE", "False"),
            ("Boolean", "Bool"),
            ("Integer", "Int"),
        ];
        let written = |name: &str| {
            let rest = source[at..].strip_prefix(name);
            rest.is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        };
        let found = names.iter().find(|(name, _)| written(name));
        if let Some((name, right)) = found.filter(|(name, _)| index.elsewhere(name).is_none()) {
            let why = format!("There is no {name}. Aiv has {right}.");
            let change = vec![(at..at + name.len(), (*right).to_owned())];
            return respelled("T001", &error.module, source, at, why, change).known();
        }
    }
    // `Paid()` for a value without fields.
    if error.message.contains("being called as a function")
        && let Some(i) = tokens.iter().position(|t| t.0 as usize == at)
        && let [
            (_, Token::UpName { name }, end),
            (_, Token::LeftParen, _),
            (_, Token::RightParen, close),
            ..,
        ] = &tokens[i..]
    {
        let why = format!("{name} has no fields, so it has no parentheses.");
        let change = vec![(*end as usize..*close as usize, Text::new())];
        return respelled("T001", &error.module, source, at, why, change).known();
    }
    let page = policy.imports.contains(html::MODULE);
    if error.message.starts_with("Incorrect arity")
        && error.message.contains("type argument")
        && page
        && let Some(better) = html::header(&error.module, source, &tokens, at)
    {
        match better {
            Ok(corrected) => return corrected,
            Err(why) => error.message = why.into(),
        }
        return error;
    }
    // What a module of the Kit keeps to itself is not there for an author.
    let unknown = match error.message.starts_with("Unknown module value") {
        true => error.message.split_once("The module `aiv/"),
        false => {
            let private = error.message.starts_with("Use of private value");
            error.message.split_once("`aiv/").filter(|_| private)
        }
    };
    if let Some((start, rest)) = unknown
        && let [name, _, value, ..] = rest.split('`').collect::<Vec<_>>()[..]
    {
        // The core names the nearest one before that.
        let near = start.split('`').nth(1).map(|near| format!(" Did you mean {near}?"));
        // A store has what the program gives it, and only the project says that.
        let ask = match name.starts_with("store/") {
            true => format!("aivk context {} --types", error.module),
            false => format!("aivk teach --library={name}"),
        };
        error.message = format!(
            "aiv/{name} has no {value}.{} {ask} prints what it has.",
            near.unwrap_or_default()
        )
        .into();
        return error;
    }
    if page
        && error.message.starts_with("Incorrect arity")
        && let Some(better) = forms::settings(&error.module, source, &tokens, at)
    {
        return better;
    }
    if page
        && error.message.starts_with("Incorrect arity")
        && let Some(better) = html::several(&error.module, source, &tokens, at)
    {
        return better;
    }
    if page
        && error.message.starts_with("Incorrect arity")
        && let Some(why) = html::arity(&tokens, at)
    {
        error.message = why.into();
        return error;
    }
    if error.message.starts_with("Unexpected labelled argument")
        && let Some(better) = labelled(&error.module, source, &tokens, at)
    {
        return better;
    }
    let absent = [
        "Unknown variable\nThe custom type variant constructor",
        "Unknown type\nThe type",
    ];
    if let Some(name) = absent
        .iter()
        .any(|start| error.message.starts_with(start))
        .then(|| {
            let mut parts = error.message.split('`');
            parts.nth(1).unwrap_or_default().to_owned()
        })
        && let Some(path) = index.elsewhere(&name)
    {
        let module = error.module.clone();
        error.code = "A002".into();
        error.message =
            format!("{path} declares {name}, and {}", project::unimported(&module, path)).into();
        return error.importing(&["modules", &module, "imports", path]);
    }
    if error.message.starts_with("Constant todo found") {
        error.message =
            "A guard cannot have a hole. Leave the guard out and put the hole in the result."
                .into();
        return error;
    }
    if error.message.starts_with("Unknown module")
        && !error.message.starts_with("Unknown module ")
        && let Some((_, Token::Name { name }, _)) = tokens.iter().find(|t| t.0 as usize == at)
    {
        let member = tokens.iter().find(|t| t.0 as usize > at + name.len());
        // Inside a list or a tuple of a guard, the core takes any qualifier for a module. A type
        // is no field, and a parameter can have the name of a kind of record.
        let lines = declarations(source, &tokens);
        let own = |line: &&&[Spanned]| (line[0].0..line[line.len() - 1].2).contains(&(at as u32));
        let line = lines.iter().find(own);
        let typed = matches!(member, Some((_, Token::UpName { .. }, _)));
        if !typed && line.is_some_and(|line| super::words::bindings(line).1.contains(name.as_str())) {
            error.message = format!(
                "A guard reads a field of {name} alone. Inside a list, a tuple or a constructor, bind it to a name above the case."
            )
            .into();
            return error;
        }
        let member = match member {
            Some((_, Token::Name { name } | Token::UpName { name }, _)) => name.as_str(),
            _ => "",
        };
        let beyond = beyond(policies, index, &error.module, name, member);
        let known: Vec<_> = policy.imports.iter().map(|path| last(path)).collect();
        let known = match known.is_empty() {
            true => "It imports none".to_owned(),
            false => format!("It has {}", known.join(", ")),
        };
        let instead = match name.as_str() {
            "int" | "string" | "float" => TEMPLATE,
            "list" => " map(xs, f), filter, all, any, find and fold go through a list and need no module.",
            _ => "",
        };
        let (why, enough) = beyond.unwrap_or_else(|| {
            let why = format!("{} has no module {name}. {known}.", error.module);
            (why, Vec::new())
        });
        if enough.is_empty() {
            error.message = format!("{why}{instead}").into();
            return error;
        }
        // An import is all that is missing.
        error.code = "A002".into();
        error.message = why.into();
        let module = error.module.clone();
        return match &enough[..] {
            [path] => error.importing(&["modules", &module, "imports", path]),
            _ => error,
        };
    }
    if let Some(name) = crate::repair::unknown_value(&error)
        && super::arity(&error.module, source, name).is_some()
        && error.message.starts_with("Unknown variable")
    {
        let module = &error.module;
        let writes = matches!(name, "println" | "puts" | "printf" | "echo" | "putStrLn");
        if writes && policy.imports.contains("aiv/console") {
            let change = vec![(at..at + name.len(), "print".into())];
            let why = "print writes a String.";
            return respelled("T001", module, source, at, why, change).likely();
        }
        if let Some(form) = loops::elsewhere(&tokens, at) {
            error.message = format!("{name} does not exist. Aiv has {form} for the elements of a list.").into();
            return error;
        }
        error.message = format!(
            "{name} does not exist. If it is a missing equation, aivk skeleton {module}.{name} writes it."
        ).into();
        return error;
    }
    if error.message.contains("operator can only be used on Ints")
        && error.message.contains("instead")
        && let Some(better) = fit::operator(&error.module, source, &tokens, at)
    {
        return better;
    }
    let evidence = error
        .cause
        .as_ref()
        .and_then(|cause| cause.evidence.as_ref());
    let Some(Evidence::Contract(contract)) = evidence else {
        return error;
    };
    if let Some(missing) = contract.get("missing").and_then(|rows| rows.as_array()) {
        let rows = missing.iter().filter_map(|row| row.as_str());
        let first = Message::from("This case lacks rows. Add");
        error.message = rows.fold(first, |all, row| all.and(format!("  {row} -> ?")));
        return error;
    }
    let ty = |key: &str| {
        contract
            .get(key)
            .and_then(|ty| ty.as_str())
            .map(str::to_owned)
    };
    if let (Some(wanted), Some(given)) = (ty("type"), ty("given"))
        && error.message.starts_with("Invalid template slot")
    {
        // `$0` and `$name` take a String, and an Int with `:d`.
        let slot = source[at..].len()
            - source[at..]
                .trim_start_matches(|c: char| {
                    c == '$' || c == '.' || c == '_' || c.is_ascii_alphanumeric()
                })
                .len();
        let end = at + slot;
        let end = if source[..end].ends_with('.') {
            end - 1
        } else {
            end
        };
        let change = match (wanted.as_str(), given.as_str()) {
            ("String", "Int") => Some((end..end, ":d".to_owned())),
            ("Int", "String") => Some((end..end + 2, Text::new())),
            _ => None,
        };
        let why = format!("This input is {given}. A slot takes a String, or an Int with :d.");
        return match change {
            Some(change) => respelled("T001", &error.module, source, at, why, vec![change]).known(),
            None => {
                error.message = why.into();
                error
            }
        };
    }
    if let (Some(wanted), Some(given)) = (ty("type"), ty("given"))
        && error.message.starts_with("Type mismatch")
    {
        // A module can put parts together that come from others.
        let page = page || html::mentioned(&wanted) || html::mentioned(&given);
        let arrow = |t: &Spanned| t.0 as usize == at && t.1 == Token::RArrow;
        if given == "Bool" && tokens.iter().any(arrow) {
            error.message = format!(
                "The left side of a row is a condition. This one is {wanted} and not Bool. Compare it, or match the values with case."
            )
            .into();
            return error;
        }
        let has = |field: &str| {
            let owners = index.owners(&error.module, policy, &BTreeSet::from([field.to_owned()]));
            owners.contains(&given)
        };
        if let Some(better) = slot(&error.module, source, &tokens, at, &given, has) {
            return better;
        }
        let span = error.cause.as_ref().and_then(|cause| cause.span);
        let mut own = span.map(|span| span.start as usize..span.end as usize);
        let place = tokens.iter().position(|t| t.0 as usize == at);
        let (mut wanted, mut given) = (wanted, given);
        let element = |ty: &str| Some(ty.strip_prefix("List(")?.strip_suffix(')')?.to_owned());
        if let Some(one) = place.and_then(|i| foreign::after_spread(&tokens, i))
            && let (Some(wants), Some(gives)) = (element(&wanted), element(&given))
        {
            (wanted, given) = (wants, gives);
            own = Some(at..tokens[one.end - 1].2 as usize);
        }
        if page
            && let Some(better) = forms::explain(&error.module, source, &tokens, at, (&wanted, &given))
        {
            return better;
        }
        if page
            && let Some(own) = own.clone()
            && let Some(better) = html::explain(&error.module, source, &tokens, own, (&wanted, &given))
        {
            match better {
                Ok(corrected) => return corrected,
                Err(why) => error.message = why.into(),
            }
            return error;
        }
        let beside = place.into_iter().flat_map(|i| [i + 1, i.wrapping_sub(1)]);
        let plus = |i: &usize| matches!(tokens.get(*i), Some((_, Token::Plus, _)));
        let text = |i: usize| matches!(tokens.get(i), Some((_, Token::String { .. }, _)));
        if let Some(i) = beside.into_iter().find(plus)
            && (given == "String" || text(i - 1) || text(i + 1))
        {
            return joined(&error.module, source, &tokens[i]);
        }
        let better = match own {
            Some(own) if wanted.starts_with("fn(String)") && given.starts_with("fn(Int)") => {
                fit::stage(&error.module, source, &tokens, own.start)
            }
            Some(own) => {
                let types = (wanted.as_str(), given.as_str());
                fit::fitted(&error.module, source, &tokens, own, types, narrow)
            }
            None => None,
        };
        if let Some(better) = better {
            return better;
        }
        let stage = staged(source, &tokens, at, &wanted, &given, page);
        if let Some(why) = slotted(source, &tokens, at, &wanted, &given) {
            let first = match &stage {
                Some((first, _)) => first.clone(),
                None => format!("Expected {wanted} and found {given}."),
            };
            error.message = format!("{first} {why}").into();
            return error;
        }
        if let Some((first, then)) = stage {
            error.message = format!("{first} {then}").trim_end().to_owned().into();
            return error;
        }
        if wanted == "String" && given == "Int" {
            error.message = format!("Expected String and found Int.{TEMPLATE}").into();
            return error;
        }
        if wanted == "Float" && given == "Int" {
            let text = span.and_then(|span| source.get(span.start as usize..span.end as usize));
            let why = match text.and_then(fit::literal) {
                Some(_) => "No Float holds this number.",
                None => "Only a number in the source becomes a Float.",
            };
            error.message = format!("Expected Float and found Int. {why}").into();
            return error;
        }
        // The excerpt shows the place, so two types say the rest.
        if !error.message.contains("being called as a function") {
            error.message = format!("Expected {wanted} and found {given}.").into();
        }
    }
    error
}
