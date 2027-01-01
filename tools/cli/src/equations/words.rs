//! Aiv prints with print(text), traces with trace(value) and fails with
//! Error(reason). The first two are functions in scope like any other. This pass
//! names the module behind each word, so a local name still shadows it, and refuses
//! every sigil with the line that replaces it.
use super::{Diagnostic, Policy, Spanned, Token, declarations, loops, names::arguments};
use crate::repair::{Edit, Evidence, Known, Reading, Why};
use crate::project::Held;
use aiv_transition::show::Message;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub(crate) type Change = (Range<usize>, String);

pub(super) fn library(word: &str) -> Option<(&'static str, &'static str)> {
    match word {
        "print" => Some(("aiv/console", "console")),
        "trace" => Some(("aiv/observe", "observe")),
        _ => None,
    }
}

/// Refuse a spelling whose replacement needs no decision. The project check applies
/// it with every other one in the module and adds the finished line to the message.
#[track_caller]
pub(crate) fn respelled(
    code: &str,
    module: &str,
    source: &str,
    at: usize,
    why: impl Into<Message>,
    mut changes: Vec<Change>,
) -> Diagnostic {
    let why = why.into();
    let reason = Why::new(&why);
    // Apply from the end, so that earlier offsets stay valid.
    changes.sort_by_key(|(range, _)| std::cmp::Reverse((range.start, range.end)));
    let edits = changes.into_iter().map(|(range, to)| Edit {
        module: module.into(),
        start: range.start,
        from: source[range].into(),
        to,
        why: Some(reason.clone()),
    });
    let contract = json!({"here":why});
    Diagnostic::at(code, module, at as u32, why).because(Evidence::Edits {
        contract,
        options: vec![(String::new(), edits.collect())],
        known: Known::No,
    })
}

/// One reading of a refused row: what its author wants, the ways to write it, and what
/// to do if the Kit refuses that row too.
pub(super) fn reading(
    module: &str,
    source: &str,
    says: impl Into<String>,
    ways: Vec<Vec<Change>>,
    otherwise: impl Into<String>,
) -> Reading {
    let edit = |(range, to): Change| Edit {
        module: module.into(),
        start: range.start,
        from: source[range].into(),
        to,
        why: None,
    };
    let ways = ways.into_iter();
    Reading {
        says: says.into(),
        edits: ways
            .map(|way| way.into_iter().map(edit).collect())
            .collect(),
        note: None,
        otherwise: otherwise.into(),
        row: None,
    }
}

/// The end of the expression that starts at `from`, on the same row.
fn row(tokens: &[Spanned], from: usize) -> usize {
    use Token::*;
    let mut depth = 0usize;
    for (i, (_, token, _)) in tokens.iter().enumerate().skip(from) {
        match token {
            NewLine => return i,
            Comma if depth == 0 => return i,
            LeftParen | LeftBrace | LeftSquare | LtLt => depth += 1,
            RightParen | RightBrace | RightSquare | GtGt if depth == 0 => return i,
            RightParen | RightBrace | RightSquare | GtGt => depth -= 1,
            _ => {}
        }
    }
    tokens.len()
}

/// Whether this place holds a stage of a chain.
fn stage(tokens: &[Spanned], i: usize) -> bool {
    let row = tokens[..i]
        .iter()
        .rev()
        .take_while(|t| t.1 != Token::NewLine);
    row.into_iter().any(|t| t.1 == Token::Pipe)
}

fn slice<'a>(source: &'a str, tokens: &[Spanned]) -> &'a str {
    match (tokens.first(), tokens.last()) {
        (Some(first), Some(last)) => &source[first.0 as usize..last.2 as usize],
        _ => "",
    }
}

/// The source of these tokens with every sigil replaced.
fn respell(source: &str, tokens: &[Spanned]) -> String {
    let mut out = String::new();
    let mut cursor = tokens.first().map_or(0, |t| t.0 as usize);
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].1 != Token::Tilde {
            i += 1;
            continue;
        }
        let (end, text) = sigil(source, tokens, i);
        out += &source[cursor..tokens[i].0 as usize];
        out += &text;
        cursor = tokens[end - 1].2 as usize;
        i = end;
    }
    out + &source[cursor..tokens.last().map_or(cursor, |t| t.2 as usize)]
}

/// What replaces the sigil at `i`, and the token after it.
fn sigil(source: &str, tokens: &[Spanned], i: usize) -> (usize, String) {
    use Token::*;
    let word = match tokens.get(i + 1) {
        Some((_, Name { name }, _)) => match name.as_str() {
            "p" | "print" => "print",
            "t" | "trace" => "trace",
            "e" | "error" => "Error",
            _ => return (i + 2, format!("{name}")),
        },
        _ => return (i + 1, "".into()),
    };
    let call = |end, value: &str| call(tokens, i, end, word, value);
    let from = i + 2;
    let end = row(tokens, from);
    let value = &tokens[from..end];
    // Only the literal that is attached to a sigil interpolates.
    let text = |value: &[Spanned]| match value.first() {
        Some((at, String { value: text }, _))
            if word == "print" && text.contains('$') && *at == tokens[i + 1].2 =>
        {
            format!("f{}", respell(source, value))
        }
        _ => respell(source, value),
    };
    match value {
        [] => (from, word.into()),
        [(_, String { .. }, _)] if i > 0 && tokens[i - 1].1 == Pipe => {
            (end, format!("f{} {word}", slice(source, value)))
        }
        [(at, LeftParen, _), ..] if *at == tokens[i + 1].2 => {
            let close = arguments(tokens, from).and_then(|args| Some(args.last()?.end));
            match close {
                Some(close) => (close + 1, call(close + 1, &text(&tokens[from + 1..close]))),
                None => (from, word.into()),
            }
        }
        [(_, String { .. }, _), ..] if word == "Error" => {
            (from + 1, format!("Error({})", slice(source, &value[..1])))
        }
        _ => (end, call(end, &text(value))),
    }
}

/// The call that replaces the tokens from `i` to `end`. As a complete result, a call
/// inside another one is a chain.
fn call(tokens: &[Spanned], i: usize, end: usize, word: &str, value: &str) -> String {
    use Token::*;
    let mut value = value;
    while let Some(inner) = value.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
        let whole = super::scan("", value).is_ok_and(|tokens| {
            arguments(&tokens, 0)
                .and_then(|args| Some(args.last()?.end + 1 == tokens.len()))
                .unwrap_or_default()
        });
        if !whole {
            break;
        }
        value = inner;
    }
    let text = format!("{word}({value})");
    let first = matches!(
        i.checked_sub(1).map(|i| &tokens[i].1),
        None | Some(NewLine | Equal | RArrow)
    );
    let complete = first && matches!(tokens.get(end), None | Some((_, NewLine, _)));
    let chain = complete.then(|| super::pipes::chained(&text)).flatten();
    chain.unwrap_or(text)
}

/// Which function each trace belongs to, by the offset of its word.
pub(super) type Sites = BTreeMap<u32, String>;

pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    policy: &Policy,
) -> Result<(Vec<Spanned>, Sites), Diagnostic> {
    Held::all(|held| read(module, source, tokens, policy, held))
}

fn read(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    policy: &Policy,
    held: &mut Held,
) -> Result<(Vec<Spanned>, Sites), Diagnostic> {
    use Token::*;
    for line in declarations(source, &tokens) {
        if let Some(refused) = loops::taken(module, line) {
            return Err(refused);
        }
        let (_, bound, _) = bindings(line);
        let taken = line.iter().enumerate().find_map(|(i, t)| match &t.1 {
            Name { name } if library(name).is_some() => {
                (i == 0 || bound.contains(name.as_str())).then_some((t.0, name))
            }
            _ => None,
        });
        if let Some((at, name)) = taken {
            let message =
                format!("{name} {}", loops::TAKEN);
            return Err(Diagnostic::at("P007", module, at, message));
        }
    }
    if let Some(first) = tokens.iter().position(|t| t.1 == Tilde) {
        let mut changes = Vec::new();
        let mut i = first;
        while i < tokens.len() {
            if tokens[i].1 != Tilde {
                i += 1;
                continue;
            }
            let (end, mut text) = sigil(source, &tokens, i);
            // `keep~p` has its input in front, without a pipe.
            let before = &tokens[super::explain::row(&tokens, i)..i];
            let alone = end == i + 2
                && matches!(
                    before.last(),
                    Some((_, Name { .. } | String { .. } | Int { .. } | RightParen, _))
                );
            if alone && !before.iter().any(|t| t.1 == Pipe) {
                let message = format!("Aiv has no sigils. {text} is a function, as in {text}(x).");
                return Err(Diagnostic::at("P005", module, tokens[i].0, message));
            }
            if alone && before.last().is_some_and(|t| t.2 == tokens[i].0) {
                text.insert(0, ' ');
            }
            changes.push((tokens[i].0 as usize..tokens[end - 1].2 as usize, text));
            i = end;
        }
        let at = tokens[first].0 as usize;
        let why = "Aiv has no sigils.";
        return Err(respelled("P005", module, source, at, why, changes).likely());
    }
    let lines = declarations(source, &tokens);
    let values = super::patterns::values(&lines);
    for line in &lines {
        written_slot(module, source, line, &values)?;
    }
    let mut out = Vec::with_capacity(tokens.len());
    let mut hold = |at: u32, why: std::string::String, changes| {
        held.hold(respelled("P007", module, source, at as usize, why, changes).likely());
    };
    let mut sites = Sites::new();
    let mut next = lines.iter().peekable();
    let mut scope = ("", 0);
    for (i, token) in tokens.iter().enumerate() {
        if let Some(line) = next.next_if(|line| line[0].0 == token.0 && line[0].1 == token.1) {
            let (function, _, body) = bindings(line);
            scope = (function, body);
        }
        let (function, body) = &scope;
        let (at, Name { name }, end) = token else {
            out.push(token.clone());
            continue;
        };
        let before = i.checked_sub(1).map(|i| &tokens[i].1);
        let after = tokens.get(i + 1);
        // console.print(x) and observe.trace(x) would be a second spelling.
        if matches!(name.as_str(), "console" | "observe")
            && !matches!(before, Some(Dot | At))
            && let Some((_, Dot, _)) = after
            && let Some((_, Name { name: call }, stop)) = tokens.get(i + 2)
            && matches!(
                call.as_str(),
                "print" | "println" | "printf" | "puts" | "log" | "write" | "trace" | "tap"
            )
            && policy
                .imports
                .iter()
                .filter(|p| p.rsplit('/').next() == Some(name))
                .eq([&format!("aiv/{name}")])
        {
            let word = if name == "console" { "print" } else { "trace" };
            let range = *at as usize..*stop as usize;
            let why = format!("{word} needs no module.");
            let changes = vec![(range, word.to_owned())];
            hold(*at, why, changes);
            continue;
        }
        // list.append(xs, ys)
        if name == "list"
            && !matches!(before, Some(Dot | At))
            && !policy
                .imports
                .iter()
                .any(|p| p != "aiv/list" && p.rsplit('/').next() == Some(name))
            && let Some(change) = loops::append(source, &tokens, i)
        {
            let why = "Two lists join as [..xs, ..ys].".to_owned();
            hold(*at, why, vec![change]);
            continue;
        }
        // list.map(xs, f)
        if name == "list"
            && !matches!(before, Some(Dot | At))
            && matches!(after, Some((_, Dot, _)))
            && loops::called_as(&tokens, i + 2)
            && !policy.imports.iter().any(|p| p != "aiv/list" && p.rsplit('/').next() == Some(name))
        {
            let form = &tokens[i + 2];
            let why = "map, filter, all, any, find and fold need no module.".to_owned();
            hold(*at, why, vec![(*at as usize..form.0 as usize, "".into())]);
            continue;
        }
        let library = library(name).filter(|_| {
            at >= body
                && !matches!(before, Some(Dot | At | Let))
                && !matches!(after, Some((_, Dot | Colon, _)))
        });
        let Some((path, qualifier)) = library else {
            // `not (x == 1)` reads as a call of an equation that nobody wrote.
            let own = |line: &&[Spanned]| matches!(&line[0].1, Name { name } if name == "not");
            if name == "not"
                && at >= body
                && !matches!(before, Some(Dot | At | Let | Pipe))
                && let Some((open, LeftParen, _)) = after
                && !lines.iter().any(|line| own(&line))
            {
                let change = vec![(*at as usize..*open as usize, "!".into())];
                hold(*at, "! denies a condition.".into(), change);
                continue;
            }
            if at >= body
                && let Some((open, LeftParen, _)) = after
                && open != end
                // A value takes no () at all, which is another rule.
                && !matches!(tokens.get(i + 2), Some((_, RightParen, _)))
                && !matches!(name.as_str(), "and" | "or" | "not")
                && !stage(&tokens, i)
            {
                let why = format!("A call has no space before (, as in {name}(x).");
                let change = vec![(*end as usize..*open as usize, "".into())];
                hold(*at, why, change);
                continue;
            }
            out.push(token.clone());
            continue;
        };
        if !policy.imports.contains(path) {
            return Err(Diagnostic::at(
                "A002",
                module,
                *at,
                format!("{name} is a function of {path}, and {module} does not import {path}."),
            )
            .unapproved(&["modules", module, "imports", path]));
        }
        let spaced = match after {
            Some((open, LeftParen, _)) => open != end,
            Some((_, Name { .. } | UpName { .. } | String { .. } | Hash, _)) => true,
            Some((_, Int { .. } | Float { .. } | LeftSquare | Case, _)) => true,
            _ => false,
        };
        if spaced && !stage(&tokens, i) {
            let stop = row(&tokens, i + 1);
            // print (s) <> "!" prints s, or it prints all of it.
            let group = arguments(&tokens, i + 1).and_then(|args| Some(args.last()?.end + 1));
            if let Some(end) = group.filter(|end| *end < stop) {
                let inner = slice(source, &tokens[i + 2..end - 1]);
                let rest = slice(source, &tokens[end..stop]);
                let range = *at as usize..tokens[stop - 1].2 as usize;
                let row = |says: std::string::String, text| {
                    let otherwise = format!("write {name} with that value alone in a row.");
                    reading(
                        module,
                        source,
                        says,
                        vec![vec![(range.clone(), text)]],
                        otherwise,
                    )
                };
                let readings = vec![
                    row(
                        format!("For {inner} alone"),
                        format!("{name}({inner}) {rest}"),
                    ),
                    row("For all of it".into(), format!("{name}({inner} {rest})")),
                ];
                let asks = Diagnostic::at("P007", module, *at, "This has two readings.");
                return Err(asks.because(Evidence::Readings(readings)));
            }
            let range = *at as usize..tokens[stop - 1].2 as usize;
            let value = slice(source, &tokens[i + 1..stop]);
            let text = call(&tokens, i, stop, name, value);
            let why = format!("{name} is called like every function.");
            let changes = vec![(range, text)];
            hold(*at, why, changes);
            continue;
        }
        if name == "trace" {
            sites.insert(*at, format!("{module}.{function}@{at}"));
        }
        let qualifier = Name {
            name: qualifier.into(),
        };
        out.extend([(*at, qualifier, *at), (*at, Dot, *at), token.clone()]);
    }
    Ok((out, sites))
}

/// A plain String keeps its dollars. If one of them names a value in scope, its author
/// can expect that value, so show both programs.
fn written_slot(
    module: &str,
    source: &str,
    line: &[Spanned],
    values: &BTreeSet<&str>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let (_, bound, _) = bindings(line);
    for (i, (at, token, end)) in line.iter().enumerate() {
        let String { .. } = token else { continue };
        let before = i.checked_sub(1).map(|i| &line[i]);
        if matches!(before, Some((_, Name { name }, stop)) if name == "f" && stop == at) {
            continue;
        }
        let start = line[..i]
            .iter()
            .rposition(|t| t.1 == NewLine)
            .map_or(0, |i| i + 1);
        let row = &line[start..];
        let row = &row[..row.iter().position(|t| t.1 == NewLine).unwrap_or(row.len())];
        // In a pattern a String can only mean its characters.
        let arrow = row
            .iter()
            .position(|t| t.1 == RArrow)
            .filter(|arrow| i - start < *arrow);
        let compares = |t: &Spanned| matches!(t.1, EqualEqual | NotEqual | If);
        if arrow.is_some_and(|arrow| !row[..arrow].iter().any(compares)) {
            continue;
        }
        let text = &source[*at as usize + 1..*end as usize - 1];
        let mut parts = text.split('$');
        // An Int needs `:d` and a String has none. The types tell which way fits.
        // shortcut: 8 ways. A String with more than three names shows them as written.
        let mut ways = vec![parts.next().unwrap_or_default().to_owned()];
        let mut slot = None;
        for part in parts {
            let word = part.len()
                - part
                    .trim_start_matches(|c: char| {
                        c == '_' || c.is_ascii_lowercase() || c.is_ascii_digit()
                    })
                    .len();
            let word = &part[..word];
            let named = bound.contains(word) || values.contains(word);
            slot = slot.or(named.then_some(word));
            let other = match part[word.len()..].strip_prefix(":d") {
                Some(rest) => format!("${word}{rest}"),
                None => format!("${word}:d{}", &part[word.len()..]),
            };
            let written = if named {
                format!("${part}")
            } else {
                format!("$${part}")
            };
            let two = named && ways.len() < 8;
            let more = ways
                .iter()
                .filter(|_| two)
                .map(|way| format!("{way}{other}"));
            let more: Vec<_> = more.collect();
            ways.iter_mut().for_each(|way| *way += &written);
            ways.extend(more);
        }
        let Some(slot) = slot else { continue };
        let row = |says: std::string::String, ways: Vec<std::string::String>, otherwise: &str| {
            let change = |text| vec![(*at as usize..*end as usize, format!("f\"{text}\""))];
            let ways = ways.into_iter().map(change).collect();
            reading(module, source, says, ways, otherwise)
        };
        let readings = vec![
            row(
                format!("For the value of {slot}"),
                ways,
                "make a String of it first. A template takes a String or an Int.",
            ),
            row(
                "For the characters".into(),
                vec![text.replace('$', "$$")],
                "write $$ for each $ in a template.",
            ),
        ];
        let why = format!("This String prints ${slot} as it stands.");
        let asks = Diagnostic::at("P007", module, *at, why);
        return Err(asks.because(Evidence::Readings(readings)));
    }
    Ok(())
}

/// The name of an equation, every name it binds and where its body starts.
pub(super) fn bindings(line: &[Spanned]) -> (&str, BTreeSet<&str>, u32) {
    use Token::*;
    let Name { name: function } = &line[0].1 else {
        return ("", BTreeSet::new(), u32::MAX);
    };
    let equal = line.iter().position(|t| t.1 == Equal).unwrap_or(line.len());
    let mut bound = BTreeSet::new();
    let parameters = &line[super::parameter_start(line)..equal];
    for row in std::iter::once(parameters).chain(line[equal..].split(|t| t.1 == NewLine)) {
        let header = std::ptr::eq(row, parameters);
        let arrow = row.iter().position(|t| t.1 == RArrow).unwrap_or(0);
        for (i, (_, token, _)) in row.iter().enumerate() {
            let Name { name } = token else { continue };
            let call = matches!(row.get(i + 1), Some((_, LeftParen, _)));
            let bind = i > 0 && row[i - 1].1 == Let;
            if header || bind || i < arrow && !call {
                bound.insert(name.as_str());
            }
        }
    }
    let body = line.get(equal).map_or(u32::MAX, |t| t.2);
    (function, bound, body)
}

/// The compiler supplies the place of each trace. A stage receives its value first.
pub(super) fn place(tokens: Vec<Spanned>, sites: &Sites) -> Vec<Spanned> {
    use Token::*;
    if sites.is_empty() {
        return tokens;
    }
    let mut before: BTreeMap<usize, Vec<Spanned>> = BTreeMap::new();
    for (i, window) in tokens.windows(2).enumerate() {
        let [(_, Dot, point), (at, Name { name }, end)] = window else {
            continue;
        };
        let Some(site) = sites.get(at).filter(|_| name == "trace" && point == at) else {
            continue;
        };
        let value = String {
            value: site.as_str().into(),
        };
        let open = i + 2;
        match arguments(&tokens, open) {
            Some(args) => {
                let close = args.last().map_or(open + 1, |arg| arg.end);
                let at = tokens[close].0;
                let site = vec![(at, Comma, at), (at, value, at)];
                before.entry(close).or_default().splice(0..0, site);
            }
            None => {
                let site = [
                    (*end, LeftParen, *end),
                    (*end, value, *end),
                    (*end, RightParen, *end),
                ];
                before.entry(open).or_default().extend(site);
            }
        }
    }
    let mut out = Vec::with_capacity(tokens.len() + 3 * sites.len());
    for (i, token) in tokens.into_iter().enumerate() {
        out.extend(before.remove(&i).into_iter().flatten());
        out.push(token);
    }
    out.extend(before.into_values().flatten());
    out
}
