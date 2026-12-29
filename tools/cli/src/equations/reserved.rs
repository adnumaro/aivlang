//! Aiv reserves only the words that its equations use. The other words of the
//! core are names like any other, and a refusal says which word is taken.
use super::{Diagnostic, Spanned, Token, declarations, words::respelled};
use aiv_core::parse::lexer::string_to_keyword;

fn keyword(source: &str, (start, token, end): &Spanned) -> Option<std::string::String> {
    let text = source.get(*start as usize..*end as usize)?;
    (string_to_keyword(text).as_ref() == Some(token)).then(|| text.to_owned())
}

/// Turn each word without a meaning here into a name. A key of an object or a field of
/// JSON belongs to somebody else, so there every word is free.
pub(super) fn free(source: &str, tokens: &mut [Spanned]) {
    use Token::*;
    let mut braces = Vec::new();
    for i in 0..tokens.len() {
        match &tokens[i].1 {
            LeftBrace => braces.push(i > 0 && tokens[i - 1].1 == Hash),
            LeftParen | LeftSquare => braces.push(false),
            RightBrace | RightParen | RightSquare => {
                braces.pop();
            }
            _ => {}
        }
        let Some(name) = keyword(source, &tokens[i]) else {
            continue;
        };
        let before = tokens[..i].iter().rev().find(|t| t.1 != NewLine);
        let before = before.map(|t| &t.1);
        let unused = matches!(
            tokens[i].1,
            Auto | Delegate | Derive | Echo | Else | Implement | Macro | Test
        );
        let key = braces.last() == Some(&true)
            && matches!(before, Some(LeftBrace | Comma))
            && matches!(tokens.get(i + 1), Some((_, Colon, _)));
        if unused || key || before == Some(&At) {
            tokens[i].1 = Name { name: name.into() };
        }
    }
}

/// Refuse a row such as `let x = 1`. In any other place the word is no name.
fn no_let(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    let rows = tokens.split(|t| t.1 == Token::NewLine);
    let written = rows.filter_map(|row| match row {
        [(at, Token::Let, end), (next, token, _), ..]
            if at < end
                && *token != Token::Equal
                && source[..*at as usize].ends_with([' ', '\t'])
                && row.iter().any(|t| t.1 == Token::Equal) =>
        {
            Some((*at as usize..*next as usize, std::string::String::new()))
        }
        _ => None,
    });
    let changes: Vec<_> = written.collect();
    let Some((first, _)) = changes.first() else {
        return Ok(());
    };
    let at = first.start;
    let why = "A name needs no let.";
    Err(respelled("P007", module, source, at, why, changes).known())
}

/// What only the author of a source can say.
enum Asks {
    Name(std::string::String),
    Hole,
    /// Whether braces in a template are text.
    Text,
}

/// What the braces of a template need.
enum Braces {
    None,
    /// The reason and the expression that says the same.
    Written(std::string::String, std::string::String),
    Asks(std::string::String),
}

/// Whether `<>` can join two parts in place of the template at `i`. The stages of a chain
/// and the guard of a pattern take no operator there.
fn movable(line: &[Spanned], i: usize) -> bool {
    use Token::*;
    let row = line[..i].iter().rev().take_while(|t| t.1 != NewLine);
    let last = row.into_iter().find(|t| matches!(t.1, Pipe | If | RArrow));
    !matches!(last, Some((_, Pipe | If, _)))
}

/// Python writes {name} in a template and JavaScript ${name}. `text` has its quotes.
fn braces(text: &str, known: impl Fn(&str) -> bool, movable: bool) -> Braces {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let first = |name: &str| known(name.split('.').next().unwrap_or(name));
    // A name or a field of it, and no other expression.
    let plain = |name: &str| {
        let word = |word: &str| {
            word.starts_with(|c: char| c == '_' || c.is_ascii_lowercase()) && word.chars().all(part)
        };
        name.split('.').count() < 3 && name.split('.').all(word)
    };
    let mut parts = Vec::new();
    let mut own = std::string::String::new();
    let mut cursor = 1;
    let mut why = None;
    let mut joins = None;
    for (open, _) in text.match_indices('{') {
        let before = &text[..open];
        let Some(close) = text[open..].find('}').map(|close| open + close) else {
            continue;
        };
        let name = &text[open + 1..close];
        // `\u{41}` is a character.
        if !first(name) || before.ends_with("\\u") {
            continue;
        }
        let says = format!("A template names a value as ${name}.");
        match before.len() - before.trim_end_matches('$').len() {
            0 => {
                return Braces::Asks(format!(
                    "{says} A String without f keeps {{{name}}} as text."
                ));
            }
            1 if plain(name) => {}
            // The lowering refuses it.
            1 => continue,
            _ => {
                return Braces::Asks(format!(
                    "{says} Two dollars write one, so $$${name} is a dollar and the value. A String without f keeps ${{{name}}} as text."
                ));
            }
        }
        why.get_or_insert(says);
        own += &text[cursor..open - 1];
        own += &format!("${name}");
        cursor = close + 1;
        // Without the braces these letters would belong to the name or say how to write it.
        let rest = &text[cursor..];
        let field = rest
            .strip_prefix('.')
            .is_some_and(|rest| rest.starts_with(part));
        if rest.starts_with(part) || rest.starts_with(":d") || field {
            let next = rest.split(['$', '{']).next().unwrap_or_default();
            joins.get_or_insert((name, next.trim_end_matches('"')));
            parts.push(std::mem::take(&mut own));
        }
    }
    let Some(why) = why else {
        return Braces::None;
    };
    own += &text[cursor..text.len() - 1];
    parts.push(own);
    let written = parts.iter().map(|part| {
        let text = part.replace("$$", "");
        match text.contains('$') {
            true => format!("f\"{part}\""),
            false => format!("\"{}\"", part.replace("$$", "$")),
        }
    });
    let written = written.collect::<Vec<_>>().join(" <> ");
    match joins {
        Some((name, next)) if !movable => Braces::Asks(format!(
            "What follows ${{{name}}} would belong to that name here. Join them in a row above, as in text = f\"${name}\" <> \"{next}\", and use text here."
        )),
        _ => Braces::Written(why, written),
    }
}

/// Refuse the signs and words of other languages, and a reserved word that the author used
/// as a name, with every use renamed. The Kit knows what the first ones mean. A name, a hole
/// and a brace in a template are for the author.
pub(super) fn refuse(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    use Token::*;
    no_let(module, source, tokens)?;
    let (mut names, mut holes) = (Vec::new(), Vec::new());
    let mut first: Option<(u32, std::string::String, Asks)> = None;
    let mut known = Vec::new();
    let mut sure: Option<(u32, std::string::String)> = None;
    let lines = declarations(source, tokens);
    let values = super::patterns::values(&lines);
    let own = |word: &str| {
        lines
            .iter()
            .any(|line| matches!(&line[0].1, Name { name } if name == word))
    };
    for line in &lines {
        let kind = matches!(line[0].1, UpName { .. } | Pub | Opaque)
            || matches!(line, [(_, Type, _), (_, UpName { .. }, _), ..]);
        // The body starts at = or, in another language, at a brace.
        let body = line
            .iter()
            .enumerate()
            .position(|(i, t)| t.1 == Equal || t.1 == LeftBrace && i > 0 && line[i - 1].1 != Bang);
        let equal = body.unwrap_or(line.len());
        let (_, bound, _) = super::words::bindings(line);
        // A parameter or a name for a value can be the condition of the last row.
        let given = |word: &str| {
            line.iter().enumerate().skip(1).any(|(i, t)| {
                (i < equal || line[i - 1].1 == Let) && matches!(&t.1, Name { name } if name == word)
            })
        };
        for (i, token) in line.iter().enumerate() {
            // Python writes {name} in a template and JavaScript ${name}.
            let (at, end) = (token.0 as usize, token.2 as usize);
            let template = matches!(token.1, String { .. })
                && i > 0
                && matches!(&line[i - 1], (_, Name { name }, stop) if name == "f" && *stop == token.0);
            if template {
                let known_name = |name: &str| bound.contains(name) || values.contains(name);
                let start = line[i - 1].0 as usize;
                match braces(&source[at..end], known_name, movable(line, i)) {
                    Braces::None => {}
                    Braces::Written(why, text) => {
                        sure.get_or_insert((token.0, why));
                        known.push((start..end, text));
                    }
                    Braces::Asks(why) => {
                        first.get_or_insert((token.0, why, Asks::Text));
                    }
                }
            }
            let arrow = |i: usize| {
                let pair = line.get(i..i + 2);
                matches!(pair, Some([(_, Equal, end), (at, Greater, _)]) if end == at)
            };
            // Rust, JavaScript and Scala write => in a row.
            if arrow(i) {
                sure.get_or_insert_with(|| (token.0, "A row has -> before its result.".into()));
                known.push((token.0 as usize..line[i + 1].2 as usize, "->".into()));
            }
            // The row for the rest. As a name it would be a condition.
            let rest = matches!(&token.1, Name { name }
                if matches!(name.as_str(), "else" | "otherwise" | "default")
                    && !own(name)
                    && !given(name));
            let row = i > 0 && matches!(line[i - 1].1, NewLine | LeftBrace | Comma);
            let result = matches!(line.get(i + 1), Some((_, RArrow, _))) || arrow(i + 1);
            if rest && row && result {
                sure.get_or_insert_with(|| (token.0, "The last row starts with _.".into()));
                known.push((token.0 as usize..token.2 as usize, "_".into()));
                continue;
            }
            let Some(name) = keyword(source, token) else {
                continue;
            };
            // Gleam writes todo where Aiv writes a hole.
            if token.1 == Todo && i > equal && !matches!(line[i - 1].1, Let | Dot) {
                let why = "A missing expression is a hole.";
                first.get_or_insert_with(|| (token.0, why.into(), Asks::Hole));
                holes.push((token.0 as usize..token.2 as usize, "?".into()));
                continue;
            }
            let before = i.checked_sub(1).map(|i| &line[i].1);
            let after = line.get(i + 1).map(|t| &t.1);
            let named = matches!(before, Some(Let | Dot))
                || matches!(before, Some(LeftParen | Comma))
                    && match after {
                        Some(Colon) => true,
                        // `print(if True then "a" else "b")` asks here.
                        Some(UpName { .. }) => !matches!(token.1, If | Case),
                        _ => false,
                    }
                || kind && matches!(before, Some(LeftParen | Comma)) && after != Some(&LeftParen);
            // These words mean nothing inside an equation.
            let alien = matches!(token.1, Type | Use | Const | Opaque | Assert | Import | Pub);
            let taken = match i {
                0 => !kind && alien && matches!(after, Some(Equal | Bang | Name { .. })),
                _ if kind => named,
                _ => named || alien || i < equal && !(token.1 == Fn && after == Some(&LeftParen)),
            };
            // `pub f x = x` starts an equation. The pass for types drops the word.
            let head = i == 0 && token.1 == Pub;
            if taken && !head {
                first.get_or_insert_with(|| {
                    let why = format!(
                        "{name} is a reserved word and cannot be used as a name. Choose another name, such as {name}_."
                    );
                    (token.0, why, Asks::Name(format!("{name}_")))
                });
                names.push((token.0 as usize..token.2 as usize, format!("{name}_")));
            }
        }
    }
    if let Some((at, why)) = sure {
        return Err(respelled("P003", module, source, at as usize, why, known).likely());
    }
    match first {
        Some((at, why, asks)) => {
            let start = at as usize;
            Err(match asks {
                Asks::Hole => respelled("P003", module, source, start, why, holes),
                Asks::Name(name) => {
                    respelled("P003", module, source, start, why, names).proposes(&name)
                }
                Asks::Text => Diagnostic::at("P003", module, at, why),
            })
        }
        None => Ok(()),
    }
}
