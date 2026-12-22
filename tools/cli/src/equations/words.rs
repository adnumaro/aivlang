//! Edition 5 prints with print(text), traces with trace(value) and fails with
//! Error(reason). The first two are functions in scope like any other. This pass
//! names the module behind each word, so a local name still shadows it, and refuses
//! every sigil with the line that replaces it.
use super::{Diagnostic, Policy, Spanned, Token, declarations, names::arguments};
use crate::{repair::Evidence, suggestions::Edit};
use aiv_transition::show::Message;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub(crate) type Change = (Range<usize>, String);

fn library(word: &str) -> Option<(&'static str, &'static str)> {
    match word {
        "print" => Some(("aiv/console", "console")),
        "trace" => Some(("aiv/observe", "observe")),
        _ => None,
    }
}

/// Refuse a spelling whose replacement needs no decision. The project check applies
/// it with every other one in the module and adds the finished line to the message.
pub(crate) fn respelled(
    code: &str,
    module: &str,
    source: &str,
    at: usize,
    why: impl Into<Message>,
    mut changes: Vec<Change>,
) -> Diagnostic {
    let why = why.into();
    // Apply from the end, so that earlier offsets stay valid.
    changes.sort_by_key(|(range, _)| std::cmp::Reverse((range.start, range.end)));
    let edits = changes.into_iter().map(|(range, to)| Edit {
        module: module.into(),
        start: range.start,
        from: source[range].into(),
        to,
    });
    let contract = json!({"here":why});
    Diagnostic::at(code, module, at as u32, why).because(Evidence::Edits {
        contract,
        options: vec![(String::new(), edits.collect())],
    })
}

/// The word that replaces a sigil. When the module uses the same name for something
/// else, the word needs its module. A later pass drops the module where it can.
fn spelled(tokens: &[Spanned], word: &str) -> String {
    let taken = tokens.windows(2).any(|w| {
        let member = matches!(w[0].1, Token::Tilde | Token::Dot | Token::At);
        !member && matches!(&w[1].1, Token::Name { name } if name == word)
    });
    match library(word) {
        Some((_, qualifier)) if taken => format!("{qualifier}.{word}"),
        _ => word.into(),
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
    let call = |end, value: &str| call(tokens, i, end, &spelled(tokens, word), value);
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
        [] => (from, spelled(tokens, word)),
        [(_, String { .. }, _)] if i > 0 && tokens[i - 1].1 == Pipe => {
            let print = spelled(tokens, word);
            (end, format!("f{} {print}", slice(source, value)))
        }
        [(at, LeftParen, _), ..] if *at == tokens[i + 1].2 => {
            let close = arguments(tokens, from).and_then(|args| Some(args.last()?.end));
            match close {
                Some(close) => (close + 1, call(close + 1, &text(&tokens[from + 1..close]))),
                None => (from, spelled(tokens, word)),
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
    use Token::*;
    if let Some(first) = tokens.iter().position(|t| t.1 == Tilde) {
        let mut changes = Vec::new();
        let mut i = first;
        while i < tokens.len() {
            if tokens[i].1 != Tilde {
                i += 1;
                continue;
            }
            let (end, text) = sigil(source, &tokens, i);
            changes.push((tokens[i].0 as usize..tokens[end - 1].2 as usize, text));
            i = end;
        }
        let at = tokens[first].0 as usize;
        let why = "Edition 5 has no sigils.";
        return Err(respelled("P005", module, source, at, why, changes));
    }
    let lines = declarations(source, &tokens);
    let own: BTreeSet<_> = lines
        .iter()
        .filter_map(|line| match &line[0].1 {
            Name { name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    let mut out = Vec::with_capacity(tokens.len());
    let mut sites = Sites::new();
    let mut next = lines.iter().peekable();
    let mut scope: (&str, BTreeSet<&str>, u32) = ("", BTreeSet::new(), 0);
    for (i, token) in tokens.iter().enumerate() {
        if let Some(line) = next.next_if(|line| line[0].0 == token.0 && line[0].1 == token.1) {
            scope = bindings(line);
        }
        let (function, bound, body) = &scope;
        let (at, Name { name }, end) = token else {
            out.push(token.clone());
            continue;
        };
        let before = i.checked_sub(1).map(|i| &tokens[i].1);
        let after = tokens.get(i + 1);
        let hidden = |word: &str| own.contains(word) || bound.contains(word);
        // console.print(x) and observe.trace(x) would be a second spelling, unless
        // this module or equation gives the word another meaning.
        if matches!(name.as_str(), "console" | "observe")
            && !matches!(before, Some(Dot | At))
            && let Some((_, Dot, _)) = after
            && let Some((place, Name { name: member }, stop)) = tokens.get(i + 2)
            && policy
                .imports
                .iter()
                .filter(|p| p.rsplit('/').next() == Some(name))
                .eq([&format!("aiv/{name}")])
        {
            let word = if name == "console" { "print" } else { "trace" };
            if hidden(word) && member == word {
                if word == "trace" {
                    sites.insert(*place, format!("{module}.{function}@{place}"));
                }
                out.push(token.clone());
                continue;
            }
            let range = *at as usize..*stop as usize;
            let (why, to) = match hidden(word) {
                true => (
                    format!("Edition 5 calls it {word}."),
                    format!("{name}.{word}"),
                ),
                false => (format!("{word} needs no module."), word.to_owned()),
            };
            let changes = vec![(range, to)];
            return Err(respelled(
                "P007",
                module,
                source,
                *at as usize,
                why,
                changes,
            ));
        }
        let library = library(name).filter(|_| {
            at >= body
                && !matches!(before, Some(Dot | At | Let))
                && !matches!(after, Some((_, Dot | Colon, _)))
                && !hidden(name)
        });
        let Some((path, qualifier)) = library else {
            out.push(token.clone());
            continue;
        };
        if !policy.imports.contains(path) {
            return Err(Diagnostic::at(
                "A002",
                module,
                *at,
                format!("{name} requires an approved {path} import."),
            ));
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
                let written = |text: std::string::String| Message::row(&text);
                let one = written(format!("{name}({inner}) {rest}"));
                let all = written(format!("{name}({inner} {rest})"));
                let mut message = Message::from("This has two readings.");
                if let Some((one, all)) = one.zip(all) {
                    let alone = format!("  For {inner} alone, write ");
                    let whole = Message::from("  For all of it, write ").more(all);
                    message = message.and(Message::from(alone).more(one)).and(whole);
                }
                return Err(Diagnostic::at("P007", module, *at, message));
            }
            let range = *at as usize..tokens[stop - 1].2 as usize;
            let value = slice(source, &tokens[i + 1..stop]);
            let text = call(&tokens, i, stop, name, value);
            let why = format!("{name} is called like every function.");
            let changes = vec![(range, text)];
            return Err(respelled(
                "P007",
                module,
                source,
                *at as usize,
                why,
                changes,
            ));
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

/// The name of an equation, every name it binds and where its body starts.
fn bindings(line: &[Spanned]) -> (&str, BTreeSet<&str>, u32) {
    use Token::*;
    let Name { name: function } = &line[0].1 else {
        return ("", BTreeSet::new(), u32::MAX);
    };
    let equal = line.iter().position(|t| t.1 == Equal).unwrap_or(line.len());
    let mut bound = BTreeSet::new();
    for row in std::iter::once(&line[1..equal]).chain(line[equal..].split(|t| t.1 == NewLine)) {
        let header = std::ptr::eq(row, &line[1..equal]);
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
