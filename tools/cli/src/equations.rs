//! Equation headers. The ordinary parser still owns every expression.
//! Inserted punctuation occupies zero bytes, except the opening brace at '='.
pub(crate) mod annotations;
mod blocks;
pub(crate) mod canonical;
mod chain;
mod closers;
pub(crate) mod endless;
pub(crate) mod explain;
mod fit;
mod foreign;
pub(crate) mod forms;
pub(crate) mod html;
mod loops;
pub(crate) mod names;
pub(crate) mod owned;
pub(crate) mod patterns;
mod pipes;
mod reserved;
mod rows;
mod shapes;
pub(crate) mod types;
pub(crate) mod words;
use crate::{Diagnostic, Effects, Policy, backend, syntax};
use aiv_core::{
    ast::{Definition, Publicity, Statement, UntypedModule},
    parse::{
        Token,
        lexer::{Lexer, Spanned, make_open_equation_tokenizer, string_to_keyword},
        parse_aiv_tokens,
    },
};
use aiv_frontend::{declarations, lower_expressions};
use aiv_transition::{limit, show::Message};
use std::collections::{BTreeMap, BTreeSet, HashSet};

fn error(module: &str, at: u32, message: impl Into<Message>) -> Diagnostic {
    Diagnostic::at("P003", module, at, message)
}

/// Only a qualified use can select an existing grant. Unmatched names may
/// denote local record values, so leave those to ordinary name resolution.
fn imports<'a>(
    module: &str,
    tokens: &[Spanned],
    policy: &'a Policy,
) -> Result<BTreeMap<&'a str, (u32, u32)>, Diagnostic> {
    use Token::*;
    let mut found = BTreeMap::new();
    // The parser accepts continuations on either side of a qualifier's dot.
    let tokens: Vec<_> = tokens.iter().filter(|t| t.1 != NewLine).collect();
    for (i, window) in tokens.windows(3).enumerate() {
        let [
            (start, Name { name }, end),
            (_, Dot, _),
            (_, Name { .. } | UpName { .. }, _),
        ] = window
        else {
            continue;
        };
        if i > 0 && tokens[i - 1].1 == Dot {
            continue;
        }
        let mut matches = policy
            .imports
            .iter()
            .filter(|path| path.rsplit('/').next() == Some(name.as_str()));
        let Some(path) = matches.next() else { continue };
        if let Some(other) = matches.next() {
            return Err(error(
                module,
                *start,
                format!(
                    "Ambiguous qualifier {name} matches {path} and {other}. Take one out with aivk form modules/{module} imports-={other}, or rename a module."
                ),
            ));
        }
        if !aiv_transition::valid_name(path)
            || path.split('/').any(|s| string_to_keyword(s).is_some())
        {
            return Err(error(
                module,
                *start,
                format!("Invalid import path {path}."),
            ));
        }
        found.entry(path.as_str()).or_insert((*start, *end));
    }
    Ok(found)
}

enum Expected<'a> {
    Function(Equation<'a>),
    Variant {
        name: &'a str,
        span: src_span::SrcSpan,
        end: u32,
    },
}

struct Equation<'a> {
    name: &'a str,
    start: u32,
    name_end: u32,
    arity: usize,
    equal: u32,
    end: u32,
}

/// Count the tokens of the effect list that starts here. A comma can only bring
/// another effect. Without one, the name of an effect goes on with the list, and
/// every other name belongs to a parameter.
/// parse_effect checks each effect before it can enter the contract.
fn effect_len<'a>(tokens: impl IntoIterator<Item = &'a Spanned>) -> usize {
    use Token::*;
    let (mut len, mut open, mut resource) = (0, true, false);
    for (i, token) in tokens.into_iter().enumerate() {
        match &token.1 {
            Bang if i == 0 => (),
            _ if i == 0 => return 0,
            Less => resource = true,
            Greater => resource = false,
            Name { .. } if resource => (),
            UpName { name } if open || syntax::effect(name) => open = false,
            Comma => {
                open = true;
                continue;
            }
            LeftBrace | RightBrace => (),
            _ => break,
        }
        len = i + 1;
    }
    len
}

/// The first parameter, or the end of the header if there are none.
fn parameter_start(line: &[Spanned]) -> usize {
    1 + effect_len(line.iter().skip(1))
}

// Find the next parameter without interpreting the type itself. Commas
// belong only to nested type arguments. The core validates the annotation.
fn parameter_end(module: &str, header: &[Spanned], start: usize) -> Result<usize, Diagnostic> {
    use Token::*;
    let mut i = start + 1;
    if !matches!(header.get(i), Some((_, Colon, _))) {
        return Ok(i);
    }
    i += 1;
    let annotation = i;
    let mut depth = 0usize;
    while let Some((at, token, _)) = header.get(i) {
        match token {
            Name { .. } | DiscardName { .. }
                if depth == 0 && i > annotation && header[i - 1].1 != RArrow =>
            {
                break;
            }
            LeftParen => depth += 1,
            RightParen if depth > 0 => depth -= 1,
            Comma if depth > 0 => (),
            Name { .. } | DiscardName { .. } | UpName { .. } | Dot | Hash | Fn | RArrow => (),
            _ => {
                return Err(error(
                    module,
                    *at,
                    "Expected a parameter type or a space before the next parameter.",
                ));
            }
        }
        i += 1;
    }
    if i == annotation || depth > 0 {
        return Err(error(
            module,
            header[annotation - 1].0,
            "Expected a complete parameter type.",
        ));
    }
    Ok(i)
}

// The RHS may be a regular expression containing its own case clauses.
// Never treat an arrow inside a delimiter as a decision separator.
fn arrows(module: &str, body: &[Spanned]) -> Result<Vec<usize>, Diagnostic> {
    positions(module, body, |token| *token == Token::RArrow)
}

fn positions(
    module: &str,
    body: &[Spanned],
    select: impl Fn(&Token) -> bool,
) -> Result<Vec<usize>, Diagnostic> {
    use Token::*;
    let mut stack = Vec::new();
    let mut found = Vec::new();
    for (i, (at, token, _)) in body.iter().enumerate() {
        let open = match token {
            LeftParen => RightParen,
            LeftBrace => RightBrace,
            LeftSquare => RightSquare,
            LtLt => GtGt,
            RightParen | RightBrace | RightSquare | GtGt => {
                if stack.pop().as_ref() != Some(token) {
                    return Err(error(module, *at, "Unmatched closing delimiter."));
                }
                continue;
            }
            token if stack.is_empty() && select(token) => {
                found.push(i);
                continue;
            }
            _ => continue,
        };
        stack.push(open);
    }
    if !stack.is_empty() {
        return Err(error(
            module,
            body.last().unwrap().2,
            "Expected a closing delimiter.",
        ));
    }
    Ok(found)
}

fn grouped(out: &mut Vec<Spanned>, expression: &[Spanned]) {
    let start = expression[0].0;
    let end = expression[expression.len() - 1].2;
    out.push((start, Token::LeftParen, start));
    out.extend_from_slice(expression);
    out.push((end, Token::RightParen, end));
}

/// The type in `n: Int = 1` or `n Int = 1`, where a body names a value.
fn typed<'a>(source: &'a str, line: &[Spanned]) -> Option<&'a str> {
    use Token::*;
    let start = 2 + usize::from(matches!(line.get(2), Some((_, Colon, _))));
    let equal = line.iter().position(|t| t.1 == Equal)?;
    let ty = line.get(start..equal)?;
    let named = matches!(ty.first(), Some((_, UpName { .. }, _)));
    named.then(|| &source[ty[0].0 as usize..ty[ty.len() - 1].2 as usize])
}

pub(crate) fn binding_line(line: &[Spanned]) -> bool {
    use Token::*;
    matches!(
        line,
        [(_, Let, _), (_, Name { .. }, _), (_, Equal, _), _, ..]
    ) || matches!(line, [(_, Let, _), (_, DiscardName{name}, _), (_, Equal, _), _, ..] if name == "_")
}

// A single layout match can span physical lines. Only its synthetic brace
// opens the exception. Other leading bindings still occupy one line.
fn binding_end(rest: &[Spanned]) -> usize {
    use Token::*;
    let mut depth = 0usize;
    for (i, (at, token, end)) in rest.iter().enumerate() {
        match token {
            NewLine if depth == 0 => return i,
            LeftBrace if depth > 0 || (at == end && matches!(rest.get(3), Some((_, Case, _)))) => {
                depth += 1
            }
            RightBrace if depth > 0 => depth -= 1,
            _ => {}
        }
    }
    rest.len()
}

// Keep the entire sequence inside one block expression. Group each value
// separately so a second statement cannot hide on the same line, and keep
// real newlines so the final group cannot become a call on the last value.
fn equation_body(
    module: &str,
    source: &str,
    body: &[Spanned],
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let Some(first) = body.iter().position(|t| t.1 != NewLine) else {
        return Err(error(module, body[0].0, "Expected an expression."));
    };
    let mut rest = &body[first..];
    if rest[0].1 != Let {
        return expression(module, source, body, out);
    }
    let start = rest[0].0;
    let end = body.last().unwrap().2;
    out.push((start, LeftBrace, start));
    while rest[0].1 == Let {
        let split = binding_end(rest);
        let (line, after) = rest.split_at(split);
        if !binding_line(line) || !arrows(module, &line[3..])?.is_empty() {
            let message = match line.get(1) {
                Some((_, Token::DiscardName { name }, _)) if name != "_" => {
                    "A value that nothing reads has no name. Write _ = before it.".to_owned()
                }
                // `n: Int = 1`
                Some((_, Token::Name { name }, _)) if let Some(ty) = typed(source, line) => {
                    format!("{name} has the type of its value. Leave {ty} out if that is the type.")
                }
                _ => {
                    "A row names one value, as in total = n + 1. Write a function as an equation of its own, from column one.".to_owned()
                }
            };
            return Err(error(module, line[0].0, message));
        }
        out.extend_from_slice(&line[..3]);
        grouped(out, &line[3..]);
        let Some(next) = after.iter().position(|t| t.1 != NewLine) else {
            return Err(canonical::error(module, line[0].0, canonical::NO_RESULT));
        };
        out.extend_from_slice(&after[..next]);
        rest = &after[next..];
    }
    // The value of a guard is bound at the place where the body starts. There a
    // parenthesis would call it, and a brace opens the next expression.
    let (open, close) = match body[first + 2].0 == body[first + 2].2 {
        true => (LeftBrace, RightBrace),
        false => (LeftParen, RightParen),
    };
    out.push((rest[0].0, open, rest[0].0));
    expression(module, source, rest, out)?;
    out.extend([(end, close, end), (end, RightBrace, end)]);
    Ok(())
}

// A decision is one ordinary case per condition. Later conditions appear
// only in the preceding False branch, preserving short-circuit evaluation.
fn expression(
    module: &str,
    source: &str,
    body: &[Spanned],
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let first = body.iter().find(|t| t.1 != NewLine);
    if arrows(module, body)?.is_empty() || matches!(first, Some((_, Fn, _))) {
        out.extend_from_slice(body);
        return Ok(());
    }
    let mut depth = 0usize;
    let mut rows = body
        .split(|t| {
            match t.1 {
                LeftParen | LeftBrace | LeftSquare | LtLt => depth += 1,
                RightParen | RightBrace | RightSquare | GtGt => depth = depth.saturating_sub(1),
                _ => {}
            }
            // The rows of a case stay inside the result that holds them.
            t.1 == NewLine && depth == 0
        })
        .filter(|line| !line.is_empty())
        .peekable();
    // A set, so that a decision with thousands of rows is not compared row against row.
    let mut guards: HashSet<Vec<&Token>> = HashSet::new();
    while let Some(line) = rows.next() {
        let start = line[0].0;
        let positions = arrows(module, line)?;
        let &[split] = positions.as_slice() else {
            return Err(error(
                module,
                start,
                "Write one condition -> result per line.",
            ));
        };
        let guard = &line[..split];
        let result = &line[split + 1..];
        let arrow = line[split].0;
        if guard.is_empty() || result.is_empty() {
            return Err(error(
                module,
                arrow,
                "Supply an expression on both sides of '->'.",
            ));
        }
        let fallback = matches!(guard, [(_, DiscardName { name }, _)] if name == "_");
        if fallback && (guards.is_empty() || rows.peek().is_some()) {
            return Err(error(
                module,
                start,
                "Place one '_' fallback after all conditions.",
            ));
        }
        if !guards.is_empty() {
            out.push((
                start,
                UpName {
                    name: "False".into(),
                },
                start,
            ));
            if fallback {
                out.push(line[split].clone());
                grouped(out, result);
                let end = line.last().unwrap().2;
                out.extend(std::iter::repeat_n((end, RightBrace, end), guards.len()));
                return Ok(());
            }
            out.push((start, RArrow, start));
        }
        let mut atom = guard;
        while let [(_, LeftParen, _), inner @ .., (_, RightParen, _)] = atom {
            atom = inner;
        }
        if let [(_, UpName { name }, _)] = atom
            && matches!(name.as_str(), "True" | "False")
        {
            let why = "A literal Boolean is not a decision condition. Use '_' for the fallback.";
            let last = !guards.is_empty() && rows.peek().is_none() && name == "True";
            let range = start as usize..guard[guard.len() - 1].2 as usize;
            return Err(match last {
                true => {
                    let change = vec![(range, "_".into())];
                    words::respelled("P003", module, source, start as usize, why, change).known()
                }
                false => error(module, start, why),
            });
        }
        if !guards.insert(guard.iter().map(|t| &t.1).collect()) {
            return Err(error(module, start, "Repeated decision condition."));
        }
        out.push((start, Case, start));
        grouped(out, guard);
        out.push((arrow, LeftBrace, arrow));
        out.push((
            arrow,
            UpName {
                name: "True".into(),
            },
            arrow,
        ));
        out.push(line[split].clone());
        grouped(out, result);
    }
    Err(error(
        module,
        body.last().unwrap().2,
        "Finish the decision with '_ -> result'.",
    ))
}

fn lower<'a>(
    module: &str,
    source: &str,
    line: &'a [Spanned],
    policy: &Policy,
    out: &mut Vec<Spanned>,
    effects: &mut Effects,
    // What a guard can name besides local values.
    scope: &patterns::Scope,
) -> Result<Equation<'a>, Diagnostic> {
    use Token::*;
    let (start, Name { name }, name_end) = &line[0] else {
        return Err(error(
            module,
            line[0].0,
            "Start each equation with a function name.",
        ));
    };
    let (start, name_end) = (*start, *name_end);
    let Some(split) = line.iter().position(|t| t.1 == Equal) else {
        return Err(error(
            module,
            start,
            "Start the equation with a name and write '=' on the same line.",
        ));
    };
    let (equal, _, after) = line[split];
    let body = &line[split + 1..];
    let Some(&(_, _, end)) = body.last() else {
        return Err(error(
            module,
            after,
            "Write an expression after '=' or indent it on the next line.",
        ));
    };
    let header = &line[..split];
    let first = parameter_start(header);
    if policy.exports.contains(name.as_str()) {
        out.push((start, Pub, start));
    }
    out.extend([
        (start, Fn, start),
        line[0].clone(),
        (name_end, LeftParen, name_end),
    ]);
    let mut arity = 0;
    let mut i = first;
    while i < header.len() {
        let at = header[i].0;
        if !matches!(header[i].1, Name { .. } | DiscardName { .. }) || at == header[i - 1].2 {
            return Err(error(
                module,
                at,
                "Separate equation parameters with spaces.",
            ));
        }
        if arity > 0 {
            out.push((at, Comma, at));
        }
        let next = parameter_end(module, header, i)?;
        out.extend_from_slice(&header[i..next]);
        i = next;
        arity += 1;
    }
    let mut row = BTreeSet::new();
    if first > 1 {
        i = 2;
        loop {
            let at = line[i].0;
            if i >= first {
                return Err(error(module, at, "Expected an effect name."));
            }
            let effect = syntax::parse_effect(module, &header[..first], &mut i)?;
            if row.last().is_some_and(|prev| prev > &effect) {
                return Err(canonical::error(
                    module,
                    at,
                    "List effects in alphabetical order.",
                ));
            }
            if let Some(duplicate) = row.replace(effect) {
                return Err(error(module, at, format!("Duplicate effect {duplicate}.")));
            }
            if i == first {
                break;
            }
            if line[i].1 != Comma {
                return Err(error(module, line[i].0, "Separate effects with commas."));
            }
            i += 1;
        }
    }
    if effects.insert(format!("{module}.{name}"), row).is_some() {
        return Err(error(
            module,
            start,
            format!("Duplicate equation for {name}."),
        ));
    }
    out.extend([(equal, RightParen, equal), (equal, LeftBrace, after)]);
    let guarded = patterns::guards(name, &header[first..], body, scope);
    let body = guarded.as_deref().unwrap_or(body);
    equation_body(module, source, body, out)?;
    out.push((end, RightBrace, end));
    Ok(Equation {
        name,
        start,
        name_end,
        arity,
        equal,
        end,
    })
}

/// Whether this name means the same in every module, so that no equation can have it.
pub(crate) fn taken(name: &str) -> bool {
    crate::loops::FORMS.contains(&name) || words::library(name).is_some()
}

/// Nested calls as the chain that a row needs, if it needs one.
pub(crate) fn chained(source: &str) -> Option<std::string::String> {
    pipes::chained(source)
}

/// A file that holds types and nothing else, read like such a module of src/.
pub fn data(module: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    let (policy, names) = (Policy::default(), names::Index::default());
    let read = |source: &str| parse(module, source, &policy, None, &names);
    match read(source).map_err(|why| laid_out(why, source, |next| read(next).err()))? {
        None => canonical::declared_types(module, source, &names, &policy),
        Some(_) => {
            // A type starts with a capital letter, and both start their row.
            let mut rows = source.split_inclusive('\n').scan(0, |at, row| {
                *at += row.len();
                Some((*at - row.len(), row))
            });
            let other =
                rows.find(|(_, row)| row.starts_with(|c: char| c.is_lowercase() || c == '_'));
            let at = other.map_or(0, |(at, _)| at as u32);
            Err(Diagnostic::at("U004", module, at, limit::EQUATION))
        }
    }
}

/// The tokens of a source, which can have holes.
fn scan(module: &str, source: &str) -> Result<Vec<Spanned>, Diagnostic> {
    let tokens = read(module, make_open_equation_tokenizer(source));
    let tokens = tokens.map_err(|error| signs(module, error, source))?;
    Ok(mark_bindings(source, tokens, false))
}

/// Start each row that binds a name with a `Let` of no width, which every later pass
/// reads. No expression has a single `=`, so an indented row with one binds, unless it
/// has an arrow too. In a `body` alone the rows can start at column one.
pub(crate) fn mark_bindings(source: &str, tokens: Vec<Spanned>, body: bool) -> Vec<Spanned> {
    use Token::*;
    let mut out = Vec::with_capacity(tokens.len());
    let mut depth = 0usize;
    for line in tokens.split_inclusive(|t| t.1 == NewLine) {
        let (at, first, _) = &line[0];
        let inside = body || source[..*at as usize].ends_with([' ', '\t']);
        if !inside && *first != NewLine {
            depth = 0;
        }
        let top = depth == 0;
        let mut equal = false;
        let mut arrow = false;
        for (_, token, _) in line {
            match token {
                LeftParen | LeftBrace | LeftSquare | LtLt => depth += 1,
                RightParen | RightBrace | RightSquare | GtGt => depth = depth.saturating_sub(1),
                Equal if depth == 0 => equal = true,
                RArrow if depth == 0 => arrow = true,
                _ => {}
            }
        }
        // A type can go on with `=`. A written `let` is refused with the row that replaces it.
        let other = match first {
            Let => !matches!(line.get(1), Some((_, Equal, _))),
            // `if n = 1 then`, as in another language, compares.
            first => matches!(first, Equal | If | Else),
        };
        if inside && top && equal && !arrow && !other {
            out.push((*at, Let, *at));
        }
        out.extend_from_slice(line);
    }
    out
}

/// The opening quote of the first String that its row does not close. The lexer goes on to
/// the next quote and blames a later row.
fn unclosed(source: &str) -> Option<usize> {
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let mut open = None;
        let mut escaped = false;
        for (i, c) in line.char_indices() {
            match c {
                _ if escaped => escaped = false,
                '\\' if open.is_some() => escaped = true,
                '"' => open = open.xor(Some(start + i)),
                '/' if open.is_none() && line[i..].starts_with("//") => break,
                _ => {}
            }
        }
        if open.is_some() {
            return open;
        }
        start += line.len();
    }
    None
}

/// Every sign of another language up to the first that its author has to settle. The lexer
/// stops at each one.
fn signs(module: &str, error: Diagnostic, source: &str) -> Diagnostic {
    let mut first = sign(error, source);
    let mut text = source.to_owned();
    let mut edits = Vec::new();
    let mut next = first.is_known().then(|| known_edits(&first));
    // Each correction takes one of these signs away, so this ends.
    while let Some(more) = next.take() {
        more.iter().for_each(|edit| edit.apply(&mut text));
        edits.extend(more);
        if let Err(error) = read(module, make_open_equation_tokenizer(&text)) {
            let error = sign(error, &text);
            next = error.is_known().then(|| known_edits(&error));
        }
    }
    if !edits.is_empty() {
        first = first.with_edits(edits);
    }
    first
}

fn known_edits(error: &Diagnostic) -> Vec<crate::repair::Edit> {
    crate::project::mechanical(error)
        .unwrap_or_default()
        .to_vec()
}

/// A sign of another language, with what Aiv writes instead.
fn sign(mut error: Diagnostic, source: &str) -> Diagnostic {
    if let Some(at) = unclosed(source).filter(|at| *at <= error.offset as usize) {
        error.offset = at as u32;
        error.message = "This String has no closing quote on its row.".into();
        return error;
    }
    let at = error.offset as usize;
    let Some(rest) = source.get(at..) else {
        return error;
    };
    let quoted = || {
        let end = rest[1..].find(['\'', '\n', '"'])?;
        rest[1 + end..].starts_with('\'').then(|| &rest[1..1 + end])
    };
    // In the middle of a row a sign can part two expressions, and after a name it is no quote.
    let after = rest.trim_start_matches(';').lines().next();
    let ends = after.is_none_or(|rest| rest.trim().is_empty());
    let named = source[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
    let sure = match rest.chars().next() {
        Some(';') => ends,
        Some('\'') => !named,
        _ => true,
    };
    let (why, change) = match rest.chars().next() {
        Some(';') => (
            "A row ends without a sign.",
            Some((1, std::string::String::new())),
        ),
        Some('\'') => (
            "A String stands in double quotes.",
            quoted().map(|text| (text.len() + 2, format!("\"{text}\""))),
        ),
        Some('+')
            if source[..at].trim_end().ends_with(']')
                || rest[1..]
                    .trim_start_matches('+')
                    .trim_start()
                    .starts_with('[') =>
        {
            let why = "Two lists join as [..xs, ..ys], and one more element goes in as [..xs, x].";
            if let Some(changes) = foreign::joined(source, at) {
                return words::respelled("P001", &error.module, source, at, why, changes).known();
            }
            (why, None)
        }
        Some('=') if let Some((why, changes)) = foreign::strict(source, at) => {
            return words::respelled("P001", &error.module, source, at, why, changes).known();
        }
        Some('+') if rest.starts_with("++") || source[..at].ends_with('+') => (
            "<> joins two Strings, and [..xs, ..ys] two lists.",
            rest.starts_with("++").then(|| (2, "<>".into())),
        ),
        Some('\\') => (NO_LAMBDA, None),
        Some(sign) => {
            error.message = format!("{sign} means nothing in an equation.").into();
            return error;
        }
        None => return error,
    };
    match change {
        Some((len, text)) if sure => {
            let start = match text.is_empty() {
                true => source[..at].trim_end_matches(' ').len(),
                false => at,
            };
            let change = vec![(start..at + len, text)];
            words::respelled("P001", &error.module, source, at, why, change).likely()
        }
        _ => {
            error.message = why.into();
            error
        }
    }
}

fn read(module: &str, lexer: Lexer<'_>) -> Result<Vec<Spanned>, Diagnostic> {
    lexer
        .map(|token| {
            token.map_err(|e| {
                Diagnostic::at(
                    "P001",
                    module,
                    e.location.start,
                    format!("Invalid token in source ({:?})", e.error),
                )
            })
        })
        .collect()
}

/// After the name of a checked equation, the effect list is one contiguous word.
pub(crate) fn written_effects(after_name: &str) -> &str {
    if after_name.starts_with('!') {
        let stop = after_name.find(|c: char| c == '=' || c.is_whitespace());
        &after_name[..stop.unwrap_or(after_name.len())]
    } else {
        ""
    }
}

/// Replace the body of one equation with a hole and return its header, up to `=`.
pub(crate) fn open_body(
    module: &str,
    source: &mut std::string::String,
    name: &str,
) -> Result<Option<std::string::String>, Diagnostic> {
    let mut tokens = scan(module, source)?;
    reserved::free(source, &mut tokens);
    let lines = declarations(source, &tokens);
    let own = |line: &&[Spanned]| matches!(&line[0].1, Token::Name { name: own } if own == name);
    let Some(line) = lines.into_iter().find(own) else {
        return Ok(None);
    };
    let Some(equal) = line.iter().find(|t| t.1 == Token::Equal) else {
        return Ok(None);
    };
    let (start, body, end) = (line[0].0, equal.2 as usize, line[line.len() - 1].2 as usize);
    let header = source[start as usize..body].to_owned();
    source.replace_range(body..end, " ?");
    Ok(Some(header))
}

/// The rows of the declaration at this offset, without the empty space after it. The text can
/// be too broken for tokens. A declaration starts at column one.
pub(crate) fn declaration(source: &str, at: usize) -> std::ops::Range<usize> {
    let starts = |line: &str| line.starts_with(|c: char| c.is_alphabetic() || c == '_');
    let mut start = 0;
    let mut end = source.len();
    let mut place = 0;
    for line in source.split_inclusive('\n') {
        if starts(line) {
            match place <= at {
                true => start = place,
                false => {
                    end = place;
                    break;
                }
            }
        }
        place += line.len();
    }
    start..start + source[start..end].trim_end().len()
}

/// Equations that a hole stands for, because each one has a fault of its own.
#[derive(Default)]
pub(crate) struct Closed {
    names: BTreeSet<std::string::String>,
    /// Their header is wrong too, so nothing is left of them.
    gone: BTreeSet<std::string::String>,
}

impl Closed {
    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Put a hole in place of the equation at this offset. The text keeps its length, so
    /// every other place stays where it is. A type declaration cannot have a hole.
    pub(crate) fn close(&mut self, source: &mut std::string::String, at: usize) -> bool {
        let std::ops::Range { start, end } = declaration(source, at);
        let text = &source[start..end];
        let name = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next();
        let equation = |name: &&str| {
            name.starts_with(|c: char| c.is_lowercase() || c == '_') && !types::head(text)
        };
        let Some(name) = name.filter(equation) else {
            return false;
        };
        let name = name.to_owned();
        let header = text.lines().next().unwrap_or_default();
        let equal = header.char_indices().map(|(i, _)| i).find(|i| {
            // Only after this character is the next byte the start of another one.
            header[*i..].starts_with('=')
                && !header[i + 1..].starts_with(['=', '>'])
                && !header[..*i].ends_with(['=', '!', '<', '>'])
        });
        let end = start + text.len();
        // The same fault again: a hole in its body did not help.
        let again = self.names.contains(&name);
        let body = equal.map(|equal| start + equal + 1);
        let keep = body.filter(|body| *body <= at && *body < end && !again);
        if again && self.gone.contains(&name) {
            return false;
        }
        let from = keep.unwrap_or(start);
        let mut hole = " ".repeat(end - from);
        if keep.is_some() {
            hole.replace_range(..(end - from).min(2), &" ?"[2 - (end - from).min(2)..]);
        } else {
            self.gone.insert(name.clone());
        }
        source.replace_range(from..end, &hole);
        self.names.insert(name);
        true
    }

    /// Whether a hole and not the author left this open.
    pub(crate) fn causes(&self, module: &str, source: &str, error: &Diagnostic) -> bool {
        if self.is_empty() {
            return false;
        }
        if crate::repair::unknown_value(error).is_some_and(|name| self.gone.contains(name)) {
            return true;
        }
        let message = &error.message;
        // The equation that is closed was the only one.
        if message.starts_with("Declare a type or write an equation") {
            return true;
        }
        if !message.starts_with("Unknown type for record access")
            && !message.starts_with("Reading ")
        {
            return false;
        }
        // The type can come from an equation that is closed now, or through others.
        let Ok(tokens) = scan(module, source) else {
            return true;
        };
        let lines = declarations(source, &tokens);
        let mut seen = BTreeSet::new();
        let mut next: Vec<&[Spanned]> = lines
            .iter()
            .copied()
            .filter(|line| line[0].0 <= error.offset && error.offset < line[line.len() - 1].2)
            .collect();
        while let Some(line) = next.pop() {
            for token in line {
                let Token::Name { name } = &token.1 else {
                    continue;
                };
                if token.0 != line[0].0 && self.names.contains(name.as_str()) {
                    return true;
                }
                if seen.insert(name.as_str()) {
                    let own = |line: &&&[Spanned]| matches!(&line[0].1, Token::Name { name: own } if own == name);
                    next.extend(lines.iter().find(own).copied());
                }
            }
        }
        false
    }
}

/// How many arguments the first use of a missing equation gives it.
pub(crate) fn arity(module: &str, source: &str, name: &str) -> Option<usize> {
    use Token::*;
    let mut tokens = scan(module, source).ok()?;
    reserved::free(source, &mut tokens);
    for line in declarations(source, &tokens) {
        // A field or a parameter can have the same name.
        let Some(equal) = line.iter().position(|t| t.1 == Equal) else {
            continue;
        };
        if !matches!(line[0].1, Name { .. }) {
            continue;
        }
        for row in line[equal..].split(|t| t.1 == NewLine) {
            let uses = |(i, t): (usize, &Spanned)| {
                matches!(&t.1, Name { name: own } if own == name)
                    && !matches!(i.checked_sub(1).map(|i| &row[i].1), Some(Dot | At | Let))
                    && !matches!(row.get(i + 1), Some((_, Colon, _)))
            };
            let Some(at) = row.iter().enumerate().position(uses) else {
                continue;
            };
            let written = names::arguments(row, at + 1).map_or(0, |args| args.len());
            if let Some(given) = loops::given(row, at) {
                return Some(given + written);
            }
            let start = row[..at]
                .iter()
                .rposition(|t| matches!(t.1, Equal | RArrow));
            let expression = &row[start.map_or(0, |i| i + 1)..];
            let at = at - (row.len() - expression.len());
            let stage = positions(module, expression, |t| *t == Pipe).ok()?;
            return Some(match stage.first() {
                Some(pipe) if *pipe + 1 == at => {
                    positions(module, &expression[..*pipe], |t| *t == Comma)
                        .ok()?
                        .len()
                        + 1
                }
                Some(pipe) if *pipe < at => written + 1,
                _ => written,
            });
        }
    }
    None
}

/// The imports that the uses in one module selected.
fn import(out: &mut Vec<Spanned>, path: &str, (start, end): (u32, u32), alias: Option<&str>) {
    let name = |text: &str, end| (start, Token::Name { name: text.into() }, end);
    out.push((start, Token::Import, start));
    let mut segments = path.split('/').peekable();
    while let Some(segment) = segments.next() {
        let last = segments.peek().is_none();
        out.push(name(segment, if last { end } else { start }));
        if !last {
            out.push((start, Token::Slash, start));
        }
    }
    if let Some(alias) = alias {
        out.extend([(start, Token::As, start), name(alias, start)]);
    }
}

/// Give a refused layout its finished rows, if they parse. If the Kit knows them, go on with
/// the next equation, so that one refusal holds the rows of all.
pub(crate) fn laid_out(
    error: Diagnostic,
    source: &str,
    parses: impl Fn(&str) -> Option<Diagnostic>,
) -> Diagnostic {
    let error = closers::parsed(error, source, &parses);
    let first = finished_rows(error, source, &parses, FAULTS);
    if !matches!(first.code.as_str(), "P003" | "P004" | "P006" | "P007") || !first.is_known() {
        return first;
    }
    let mut text = source.to_owned();
    let mut edits = known_edits(&first);
    edits.iter().for_each(|edit| edit.apply(&mut text));
    // One layout for each equation, and no module has more of them than rows.
    for _ in 0..source.lines().count() {
        let Some(error) = parses(&text) else { break };
        let error = finished_rows(error, &text, &parses, FAULTS);
        if error.how_known() != first.how_known() {
            break;
        }
        let more = known_edits(&error);
        more.iter().for_each(|edit| edit.apply(&mut text));
        edits.extend(more);
    }
    first.with_edits(edits)
}

// Spellings of other languages come together in a row, as in `[x | rest] when x > 1`.
const FAULTS: usize = 8;

/// `faults` bounds how many corrections one row can need.
fn finished_rows(
    error: Diagnostic,
    source: &str,
    parses: &dyn Fn(&str) -> Option<Diagnostic>,
    faults: usize,
) -> Diagnostic {
    // Whether something else is wrong in the same rows after a correction, and the Kit does
    // not know what to write. A rule that rewrites itself can follow.
    let fails = |next: &str, rows: std::ops::RangeInclusive<usize>| {
        parses(next).is_some_and(|error| {
            let inside = rows.contains(&(error.offset as usize));
            let layout = matches!(error.code.as_str(), "P001" | "P003" | "P006" | "P007");
            let open = |error: &Diagnostic| crate::project::mechanical(error).is_none();
            let settled =
                || faults > 0 && !open(&finished_rows(error.copy(), next, parses, faults - 1));
            inside && layout && open(&error) && !settled()
        })
    };
    if error.code == "P004"
        && let Some(change) = rows::fallback(source, error.offset as usize)
    {
        let why = "A field without a fallback gives its value, or null if it is absent.";
        let (at, same) = (
            change.0.start,
            source[change.0.clone()].starts_with(&change.1),
        );
        let refused = words::respelled("P004", &error.module, source, at, why, vec![change]);
        // With an empty list the author wants the items, unless their place takes a Value.
        return if same {
            refused.known()
        } else {
            refused.likely()
        };
    }
    if crate::project::mechanical(&error).is_some()
        || closers::found(&error)
        || !matches!(error.code.as_str(), "P003" | "P004" | "P006" | "P007")
    {
        return error;
    }
    if error.code == "P003"
        && let Ok(tokens) = scan(&error.module, source)
        && let Some(refused) = loops::mark(&error.module, &tokens, error.offset as usize)
    {
        return refused;
    }
    let found = match error.code.as_str() {
        "P003" => foreign::spelled(source, error.offset as usize),
        "P004" => foreign::field(source, error.offset as usize),
        _ => None,
    };
    if let Some((why, changes)) = found {
        let (code, at) = (error.code.clone(), error.offset as usize);
        let refused = words::respelled(&code, &error.module, source, at, why, changes);
        let mut next = source.to_owned();
        let edits = known_edits(&refused);
        edits.iter().for_each(|edit| edit.apply(&mut next));
        // The place of the refusal can move, but it stays in its row.
        let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = start + next[start..].find('\n').unwrap_or(next.len() - start);
        if !fails(&next, start..=end) {
            return refused.known();
        }
    }
    if error.code == "P004" {
        return error;
    }
    let error = said(error, source);
    let at = error.offset as usize;
    let Some((range, text, sure)) = rows::rewrite(source, at) else {
        return error;
    };
    let (start, end) = (range.start, range.start + text.len());
    let mut next = source.to_owned();
    next.replace_range(range.clone(), &text);
    if fails(&next, start..=end) {
        return error;
    }
    let (code, why) = (error.code.clone(), error.message.clone());
    // The author decides what stands in a hole. Without one, rows that can say something else
    // are only a guess, so no message prints them.
    let holes = |text: &str| {
        let tokens = scan(&error.module, text).unwrap_or_default();
        tokens.iter().filter(|t| t.1 == Token::Todo).count()
    };
    if !sure && holes(&text) <= holes(&source[range.clone()]) {
        return error;
    }
    let refused = words::respelled(&code, &error.module, source, at, why, vec![(range, text)]);
    if sure { refused.known() } else { refused }
}

const NO_LAMBDA: &str = "A function is no value. Give it a name as an equation of its own.";

const PATHS: &str = "There is no ::. A module takes a point, as in store.find(x). A constructor stands alone, as in Paid.";

const CONDITION: &str = "The condition of a row joins no lists. Give the list a name before the case, and compare with that name.";

/// What the parser of the core says in the first person, in the words of the Kit.
const PLAIN: &[(&str, &str)] = &[
    (
        "Pattern\nmatch on the start",
        "A pattern for a list ends with ..rest. It reads the start of the list, as in [x, ..rest]. For the last element write a row for [x] and one for [_, ..rest].",
    ),
    // Only a condition still reads a list as the parser of the core does.
    ("expecting elements after", CONDITION),
    ("expecting a second list", CONDITION),
    (
        "after this spread",
        "A list is missing after the dots, as in [x, ..rest].",
    ),
    ("a '=' after", "A name is missing its =."),
    (
        "an expression after",
        "An expression is missing after this.",
    ),
    ("a pattern after", "A pattern is missing after this."),
    (
        "a pattern here",
        "A pattern is a value, a name or a constructor.",
    ),
    ("a type after", "A type is missing after this."),
    ("a value after", "A value is missing after this."),
    (
        "a type name here",
        "The name of a type is missing here. It starts with a capital letter.",
    ),
    ("a lowercase name", "A name starts with a small letter."),
    ("a name here", "A name is missing here."),
    (
        "generic parameters",
        "The arguments of a type are missing here.",
    ),
    ("`(` here", "( is missing here."),
    (
        "a record update",
        "A pattern cannot copy a record. Name the fields, as in Order(id, ..).",
    ),
];

fn plain(text: &str) -> Option<&'static str> {
    let first = ["I was", "I'm", "I don't", "I can't"];
    first.iter().any(|start| text.contains(start)).then(|| {
        let known = PLAIN.iter().find(|(said, _)| text.contains(said));
        known.map_or("This cannot stand here.", |(_, ours)| ours)
    })
}

/// The first `if` of these tokens whose other result nobody wrote, as its author wrote it.
/// An `else` belongs to the `if` whose row starts in the same column.
fn open_if(source: &str, tokens: &[Spanned]) -> Option<std::string::String> {
    use Token::*;
    let indent = |i: usize| {
        let before = &source[..tokens[i].0 as usize];
        let row = before.rfind('\n').map_or(0, |at| at + 1);
        source[row..].len() - source[row..].trim_start_matches(' ').len()
    };
    let mut open: Vec<(usize, usize)> = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let after = i > 0 && tokens[i - 1].1 == Else;
        if token.1 == If && !after {
            open.push((i, indent(i)));
        } else if token.1 == Else {
            let same = open.iter().rposition(|(_, column)| *column == indent(i));
            if let Some(own) = same.or(open.len().checked_sub(1)) {
                let (_, column) = open.remove(own);
                if tokens.get(i + 1).is_some_and(|t| t.1 == If) {
                    open.insert(own, (i + 1, column));
                }
            }
        }
    }
    let (first, _) = *open.first()?;
    let branch = |t: &&Spanned| match &t.1 {
        Name { name } => matches!(name.as_str(), "then" | "return"),
        token => matches!(token, NewLine | LeftBrace),
    };
    let condition = tokens[first..].iter().take_while(|t| !branch(t)).last()?;
    Some(source[tokens[first].0 as usize..condition.2 as usize].to_owned())
}

/// Why the Kit cannot write the rows of the `if` at this place.
fn no_rows(source: &str, at: usize) -> std::string::String {
    use Token::*;
    let tokens = scan("", source).unwrap_or_default();
    let lines = declarations(source, &tokens);
    let line = lines.iter().rfind(|line| line[0].0 as usize <= at);
    let (before, rest) = line.map_or((&[][..], &[][..]), |line| {
        line.split_at(line.partition_point(|t| (t.0 as usize) < at))
    });
    let value = |t: &Spanned| matches!(t.1, NewLine | Equal | RArrow | Else | LeftBrace);
    let named = |t: &Spanned, word: &str| matches!(&t.1, Name { name } if name == word);
    let leaves = |t: &Spanned| named(t, "return");
    // Each token with the one after it.
    let next = |i: usize| rest.get(i + 1).map_or(&NewLine, |t| &t.1);
    let any = |found: &dyn std::ops::Fn(&Spanned, &Token) -> bool| {
        let mut all = rest.iter().enumerate();
        all.any(|(i, t)| found(t, next(i)))
    };
    // The next row that starts no further in than this `if` does.
    let column = |at: usize| at - source[..at].rfind('\n').map_or(0, |i| i + 1);
    let first = before.last().is_some_and(|t| t.1 == NewLine);
    let mut rows = rest.windows(2).filter(|pair| pair[0].1 == NewLine);
    let below = rows.find(|pair| {
        column(pair[1].0 as usize) <= column(at)
            && !matches!(pair[1].1, NewLine | Else | LeftBrace | RightBrace)
            && !named(&pair[1], "then")
    });
    let follows = first && below.is_some_and(|pair| column(pair[1].0 as usize) == column(at));
    let why = if before.last().is_some_and(|t| !value(t)) {
        "An if cannot stand inside another expression."
    } else if !rest.iter().any(|t| t.1 == Else || leaves(t)) {
        "This if has no else."
    } else if any(&|t, next| t.1 == If && matches!(next, NewLine | LeftBrace)) {
        "An if here has no condition."
    } else if any(&|t, next| leaves(t) && matches!(next, NewLine | RightBrace | Else)) {
        "A return in this if has no value."
    } else if any(&|t, next| t.1 == LeftBrace && *next == RightBrace) {
        "A branch of this if is empty, so it has no value."
    } else if follows {
        "Lines follow this if, so each of its branches has to end with a return and a value."
    } else if let Some(open) = open_if(source, rest) {
        // A text inside the quotes would end them.
        let own = match open.contains('"') {
            true => "An if here".to_owned(),
            false => format!("\"{open}\""),
        };
        return format!("{own} has no else, so nothing says what the result is if it is false.");
    } else {
        "The Kit rewrites an if that has an else or whose branches all return, and each branch has to end with a value."
    };
    why.into()
}

/// The parser of the core lists the signs that it could read next. They belong to the
/// lowered text, so name only the one that the author wrote.
fn said(mut error: Diagnostic, source: &str) -> Diagnostic {
    let at = error.offset as usize;
    let written = scan(&error.module, source).ok().and_then(|tokens| {
        let token = tokens.iter().find(|t| t.0 as usize == at && t.2 > t.0)?;
        Some(source[at..token.2 as usize].to_owned())
    });
    let row = source[..at].rsplit('\n').next().unwrap_or_default();
    let ternary = source[at..].starts_with(':') && row.contains(" ? ");
    if error.message.contains("if expressions") || source[at..].starts_with("if ") || ternary {
        let why = if ternary {
            "The Kit rewrites a ? b : c only if all three parts are there and it is the whole result."
                .into()
        } else {
            no_rows(source, at)
        };
        error.message = format!(
            "{why} Write one row for each condition, as in x > 1 -> \"a\", and end with _ -> for the rest."
        )
        .into();
    } else if source[at..].starts_with('{') && row.contains("fn(") {
        error.message = NO_LAMBDA.into();
    } else if error.message.contains("There must be a 'let'") {
        error.message = "A name with = starts a row of its own. == compares two values.".into();
    } else if let Some(rest) = error.message.strip_prefix("Syntax error\n") {
        error.message = match written.filter(|text| !text.contains('\n')) {
            // The core explains it, in part for the language that it comes from.
            _ if !rest.starts_with("I was not expecting this") && plain(rest).is_some() => {
                plain(rest).unwrap_or_default().into()
            }
            _ if !rest.starts_with("I was not expecting this") => {
                let ours = |line: &&str| !line.to_lowercase().contains("gleam");
                Message::compiler(&rest.lines().filter(ours).collect::<Vec<_>>().join("\n"))
            }
            Some(written) => format!("{written} cannot stand here.").into(),
            None => "This row ends too soon.".into(),
        };
    }
    error
}

/// How deep one expression can be. The stack of `main` holds one of this depth, also in a
/// build without optimisations.
const DEPTH: usize = 5_000;
const DEEP: &str = "This equation is too long. The rows of a decision, the operators of an expression and the parentheses inside each other count together, and one equation can have 5000 of them. Move a part into an equation of its own, or use a case.";

/// Where an expression goes deeper than the later passes can follow.
fn deep(tokens: &[Spanned]) -> Option<u32> {
    use Token::*;
    // What is open around this token: the operators in front of it at each level.
    let mut around: Vec<usize> = Vec::new();
    let mut here = 0usize;
    let mut depth = 0usize;
    let joins =
        |t: Option<&Spanned>| t.is_some_and(|t| t.1 == Pipe || t.1.guard_precedence().is_some());
    for (i, (at, token, _)) in tokens.iter().enumerate() {
        match token {
            LeftParen | LeftBrace | LeftSquare | LtLt => {
                around.push(std::mem::take(&mut here));
                depth += 1;
            }
            RightParen | RightBrace | RightSquare | GtGt => {
                depth = depth.saturating_sub(1 + here);
                here = around.pop().unwrap_or_default();
            }
            // An expression can go on after an operator, or with one.
            NewLine if joins(tokens.get(i + 1)) || i > 0 && joins(tokens.get(i - 1)) => {}
            NewLine | Comma | RArrow | Equal => {
                depth = depth.saturating_sub(std::mem::take(&mut here));
            }
            Pipe | Bang => (here, depth) = (here + 1, depth + 1),
            token if token.guard_precedence().is_some() => {
                (here, depth) = (here + 1, depth + 1);
            }
            _ => {}
        }
        if depth > DEPTH {
            return Some(*at);
        }
    }
    None
}

/// `names` holds the public names that a source writes without a module.
pub fn parse(
    module: &str,
    source: &str,
    policy: &Policy,
    inputs: Option<&crate::inputs::ModuleInputs>,
    names: &names::Index,
) -> Result<Option<(UntypedModule, Effects)>, Diagnostic> {
    let mut tokens = scan(module, source)?;
    foreign::unneeded(module, source, &tokens)?;
    closers::check(module, source, &tokens)?;
    reserved::free(source, &mut tokens);
    let types::Lowered {
        tokens: typed,
        data,
        ..
    } = types::lower(module, source, &tokens)?;
    // Types and headers drop it. In a body it can join a module or a type.
    let joined = |pair: &[Spanned]| matches!(pair, [(_, Token::Colon, end), (at, Token::Colon, _)] if end == at);
    if let Some(at) = tokens.windows(2).position(joined) {
        return Err(error(module, tokens[at].0, PATHS));
    }
    canonical::surface(
        module,
        source,
        &tokens,
        data,
        policy.imports.contains("aiv/json"),
    )?;
    if data {
        if inputs.is_some() {
            return Err(Diagnostic::project(
                "D002",
                format!("Input contracts in {module} require equation declarations."),
            ));
        }
        return Ok(None);
    }
    let long = |(at, token, end): &&Spanned| {
        let string = matches!(token, Token::String { .. });
        string && source[*at as usize..*end as usize].contains(['\n', '\r'])
    };
    if let Some((at, ..)) = tokens.iter().find(long) {
        let why = "Keep strings on one physical line in equations.";
        return Err(error(module, *at, why));
    }
    let typed = forms::blanks(typed, policy);
    let index = names;
    let names::Lowered { tokens, aliases } =
        names::lower(module, source, &typed, index, policy, false)?;
    let (kinds, tokens) = types::split(source, &tokens);
    shapes::check(module, source, &tokens)?;
    let (tokens, sites) = words::lower(module, source, tokens, policy)?;
    let tokens = blocks::lower(source, tokens);
    let tokens = crate::case_layout::lower(module, source, tokens)?;
    let tokens = words::place(pipes::lower(module, source, tokens)?, &sites);
    let (tokens, forms) = loops::lower(module, source, tokens)?;
    let (tokens, asked) = forms::lower(module, source, tokens, index, policy, &aliases)?;
    let tokens = lower_expressions(module, source, tokens, &policy.imports)?;
    let mut paths = imports(module, &tokens, policy)?;
    for kind in &kinds {
        for (path, span) in imports(module, kind, policy)? {
            paths.entry(path).or_insert(span);
        }
    }
    for (path, (_, at)) in &aliases {
        paths.entry(path).or_insert((*at, *at));
    }
    // The forms belong to the language, so no contract lists their module.
    if let Some(at) = forms {
        paths.insert(crate::loops::MODULE, (at, at));
    }
    if let Some(at) = asked {
        paths.insert(forms::MODULE, (at, at));
    }
    // An input type can be the sole reference to an approved module.
    if let Some(inputs) = inputs {
        for field in inputs.values().flatten() {
            paths.entry(&field.module).or_insert((0, 0));
        }
    }
    let mut out = Vec::new();
    let alias = |path: &str| aliases.get(path).map(|(alias, _)| alias.as_str());
    for (path, span) in &paths {
        import(&mut out, path, *span, alias(path));
    }
    let mut effects = Effects::new();
    let mut expected = Vec::new();
    for kind in &kinds {
        let [.., (_, _, end)] = kind.as_slice() else {
            continue;
        };
        if let Some((start, Token::UpName { name }, name_end)) = kind.get(1) {
            let span = src_span::SrcSpan::new(*start, *name_end);
            expected.push(Expected::Variant {
                name,
                span,
                end: *end,
            });
        }
        out.extend_from_slice(kind);
    }
    let lines = declarations(source, &tokens);
    let scope = patterns::Scope::new(&lines, &policy.imports);
    for line in lines {
        let equation = lower(module, source, line, policy, &mut out, &mut effects, &scope)?;
        expected.push(Expected::Function(equation));
    }
    if let Some(at) = deep(&out) {
        return Err(error(module, at, DEEP));
    }
    let mut ast =
        backend::finish_parse(module, source, parse_aiv_tokens(out)).map_err(|mut d| {
            d.code = "P003".into();
            if d.message.contains("We can't tell what size this prefix should be") {
                d.message = "A pattern for text starts with a literal, as in \"id-\" <> rest. For one character of any kind, count or split the text first.".into();
            }
            d
        })?;
    // A closing brace or another declaration on the right must never escape
    // the synthetic function, even if the resulting module would parse.
    let mut defs = ast.definitions.iter();
    for (path, &(start, end)) in &paths {
        let valid = defs.next().is_some_and(|d| {
            let Definition::Import(import) = &d.definition else {
                return false;
            };
            d.target.is_none()
                && import.module.as_str() == *path
                && import.location == src_span::SrcSpan::new(start, end)
                && import.as_name.is_some() == aliases.contains_key(*path)
                && import.unqualified_values.is_empty()
                && import.unqualified_types.is_empty()
        });
        if !valid {
            return Err(error(
                module,
                start,
                "Unexpected import in an equation module.",
            ));
        }
    }
    for item in expected {
        let eq = match item {
            Expected::Variant { name, span, end } => {
                let valid = defs.next().is_some_and(|d| {
                    let Definition::CustomType(t) = &d.definition else {
                        return false;
                    };
                    d.target.is_none()
                        && t.name == name
                        && t.name_location == span
                        && t.location == span
                        && t.end_position == end
                        && matches!(t.publicity, Publicity::Private)
                        && !t.opaque
                        && !t.constructors.is_empty()
                        && t.external_erlang.is_none()
                        && t.external_javascript.is_none()
                });
                if !valid {
                    return Err(error(
                        module,
                        span.start,
                        "Expected exactly one private variant declaration.",
                    ));
                }
                continue;
            }
            Expected::Function(eq) => eq,
        };
        let bad = || {
            error(
                module,
                eq.equal,
                "Expected exactly one expression on the right of '='.",
            )
        };
        let Some(def) = defs.next() else {
            return Err(bad());
        };
        let Definition::Function(fun) = &def.definition else {
            return Err(bad());
        };
        let Some((span, name)) = &fun.name else {
            return Err(bad());
        };
        if def.target.is_some()
            || name != eq.name
            || *span != src_span::SrcSpan::new(eq.start, eq.name_end)
            || fun.location.start != eq.start
            || fun.body_start != Some(eq.equal)
            || fun.end_position != eq.end
            || fun.arguments.len() != eq.arity
            || fun.publicity.is_public() != policy.exports.contains(eq.name)
            || !matches!(fun.body.as_slice(), [Statement::Expression(_)])
        {
            return Err(bad());
        }
    }
    if let Some(extra) = defs.next() {
        return Err(error(
            module,
            extra.definition.location().start,
            "Unexpected extra declaration.",
        ));
    }
    for item in &mut ast.definitions {
        if let Definition::CustomType(t) = &mut item.definition {
            (t.publicity, t.opaque) = (Publicity::Public, true);
        }
    }
    if let Some(inputs) = inputs {
        canonical::contract_parameters(module, source, &ast, inputs)?;
        crate::inputs::bind(module, &mut ast, inputs)?;
    }
    Ok(Some((ast, effects)))
}

#[cfg(test)]
mod tests {
    /// The parser of the core has these texts, and an author of Aiv never reads one.
    #[test]
    fn no_text_of_the_parser_speaks_in_the_first_person() {
        let parser = include_str!("../../../compiler/core/src/parse/error.rs");
        let speaks = |text: &str| {
            ["I was", "I'm", "I don't", "I can't"]
                .iter()
                .any(|i| text.contains(i))
        };
        let texts = parser
            .split('"')
            .filter(|text| speaks(text) && !text.contains('\n'));
        // Attributes, targets and imports are no part of Aiv.
        let other = [
            "definition",
            "target",
            "attribute",
            "either `/`",
            "constant expression",
            "escape code",
            "this character",
            "I was not expecting this",
        ];
        let mut found = 0;
        for text in texts.filter(|text| !other.iter().any(|other| text.contains(other))) {
            let ours = super::plain(text).expect("a text in the first person");
            assert_ne!(ours, "This cannot stand here.", "{text}");
            assert!(!speaks(ours), "{ours}");
            found += 1;
        }
        assert!(found > 15, "{found}");
    }
}
