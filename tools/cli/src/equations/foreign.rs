//! Spellings of other languages that can mean one thing in Aiv. Each one is found where the
//! Kit refuses it, so a program without a mistake never asks. The caller parses the text
//! again and drops the correction if the row is still wrong.
use super::{
    Diagnostic, Spanned, Token, scan,
    words::{Change, respelled},
};
use std::{collections::BTreeSet, ops::Range};

type Found = (&'static str, Vec<Change>);

const COMMENTS: &str = "Keep source free of comments. Use the operation contract for intent.";

/// Rows that say nothing to the Kit.
pub(super) fn unneeded(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    let refused = comments(module, source, tokens);
    let refused = refused.or_else(|| imports(module, source, tokens));
    let refused = refused.or_else(|| super::loops::unnamed(module, source, tokens));
    refused.map_or(Ok(()), Err)
}

/// Aiv has no comments, and the program is the same without them.
fn comments(module: &str, source: &str, tokens: &[Spanned]) -> Option<Diagnostic> {
    use Token::*;
    // The token holds the text after the slashes.
    let slashes = |token: &Token| match token {
        CommentNormal => Some(2),
        CommentDoc { .. } => Some(3),
        CommentModule => Some(4),
        _ => None,
    };
    let found = tokens
        .iter()
        .filter_map(|(at, token, end)| Some(*at as usize - slashes(token)?..*end as usize));
    let found: Vec<_> = found.collect();
    let first = found.first()?.start;
    if let Some(at) = (0..tokens.len()).find(|i| divides(source, tokens, *i)) {
        let at = tokens[at].0 - 2;
        return Some(Diagnostic::at("P007", module, at, DIVIDES));
    }
    let changes = without(source, found);
    Some(respelled("P007", module, source, first, COMMENTS, changes).known())
}

const DIVIDES: &str = "// starts a comment, and Aiv has none. / divides two Int values.";

/// `n // 2` divides in Python, and nothing else tells it from a comment. So a comment after a
/// value is one for certain only if its text is no expression, whatever names it has. The
/// value of a String cannot be divided.
fn divides(source: &str, tokens: &[Spanned], i: usize) -> bool {
    use Token::*;
    let (at, CommentNormal, end) = &tokens[i] else {
        return false;
    };
    let value = i
        .checked_sub(1)
        .is_some_and(|i| !matches!(tokens[i].1, String { .. }) && super::rows::ends(&tokens[i].1));
    let Ok(text) = scan("", &source[*at as usize..*end as usize]) else {
        return false;
    };
    // `n // size and ready` and `n // 2 if n > 0 else 1` go on after the division.
    let joins = |t: &Spanned| match &t.1 {
        If | Else => true,
        Name { name } => matches!(
            name.as_str(),
            "and" | "or" | "not" | "rem" | "mod" | "div" | "then"
        ),
        _ => false,
    };
    let apart = |pair: &[Spanned]| {
        let call = pair[1].1 == LeftParen && pair[0].2 == pair[1].0;
        let ends = super::rows::ends(&pair[0].1) && !joins(&pair[0]);
        ends && super::rows::starts(&pair[1].1) && !joins(&pair[1]) && !call
    };
    let starts = text
        .first()
        .is_some_and(|t| super::rows::starts(&t.1) || matches!(t.1, Minus));
    // `// price: each` and `// half.` are no expressions, and neither is a line of signs.
    let ends = text.last().is_some_and(|t| t.1 != Dot);
    let holds = text.iter().any(|t| super::rows::ends(&t.1));
    let colon = text.iter().any(|t| t.1 == Colon);
    value && starts && ends && holds && !colon && !text.windows(2).any(apart)
}

/// A row that only imports a module does nothing. Each name finds its module.
fn imports(module: &str, source: &str, tokens: &[Spanned]) -> Option<Diagnostic> {
    use Token::*;
    let mut found = Vec::new();
    let mut plain = true;
    for row in tokens.split(|t| t.1 == NewLine) {
        let [(at, Import, _), path @ ..] = row else {
            continue;
        };
        // `.{print}` lists names, and each of them finds its module too.
        let (path, names) =
            path.split_at(path.iter().position(|t| t.1 == Dot).unwrap_or(path.len()));
        plain &= path.iter().all(|t| matches!(t.1, Name { .. } | Slash));
        plain &= match names {
            [] => true,
            [
                (_, Dot, _),
                (_, LeftBrace, _),
                names @ ..,
                (_, RightBrace, _),
            ] => {
                let name = |t: &Spanned| matches!(t.1, Name { .. } | UpName { .. } | Comma | Type);
                names.iter().all(name)
            }
            _ => false,
        };
        found.push(*at as usize..row[row.len() - 1].2 as usize);
    }
    let first = tokens.iter().find(|t| t.1 == Import)?.0 as usize;
    let why = "Omit import lines. Each name selects its authorised module.";
    Some(match plain {
        true => respelled("P007", module, source, first, why, without(source, found)).known(),
        false => Diagnostic::at("P007", module, first as u32, why),
    })
}

/// Take these parts away, with their rows if nothing else is in them.
fn without(source: &str, parts: Vec<Range<usize>>) -> Vec<Change> {
    let mut rows: Vec<(Range<usize>, bool)> = Vec::new();
    for Range { start, end } in parts {
        let line = source[..start].rfind('\n').map_or(0, |i| i + 1);
        let before = source[line..start].trim_end();
        if !before.is_empty() {
            rows.push((line + before.len()..end, false));
            continue;
        }
        let end = source[end..]
            .find('\n')
            .map_or(source.len(), |i| end + i + 1);
        match rows
            .last_mut()
            .filter(|(above, whole)| *whole && above.end == line)
        {
            Some((above, _)) => above.end = end,
            None => rows.push((line..end, true)),
        }
    }
    // Between two empty rows one of them goes too.
    for (row, _) in rows.iter_mut().filter(|(_, whole)| *whole) {
        let above = source[..row.start].trim_end_matches('\r');
        if above.is_empty() || above.ends_with("\n\n") || above.ends_with("\n\r\n") {
            let rest = &source[row.end..];
            row.end += rest.len() - rest.trim_start_matches(['\n', '\r']).len();
        }
    }
    rows.into_iter().map(|(row, _)| (row, "".into())).collect()
}

/// The elements between the delimiters that open here, and the place of the closing one.
pub(super) fn elements(tokens: &[Spanned], open: usize) -> Option<(Vec<Range<usize>>, usize)> {
    use Token::*;
    let mut depth = 0usize;
    let mut start = open + 1;
    let mut found = Vec::new();
    for (i, (_, token, _)) in tokens.iter().enumerate().skip(open) {
        match token {
            LeftParen | LeftBrace | LeftSquare => depth += 1,
            RightParen | RightBrace | RightSquare => {
                depth -= 1;
                if depth == 0 {
                    found.extend((start < i).then_some(start..i));
                    return Some((found, i));
                }
            }
            Comma if depth == 1 => {
                found.push(start..i);
                start = i + 1;
            }
            _ => {}
        }
    }
    None
}

const WRITTEN: &str = "A list writes its elements without a list inside.";

/// The element that starts here, if it is the first one after a spread, as in `[..xs, x]`. The
/// core takes it and what follows for a list of its own.
pub(super) fn after_spread(tokens: &[Spanned], first: usize) -> Option<Range<usize>> {
    let open = around(tokens, first).filter(|open| tokens[*open].1 == Token::LeftSquare)?;
    let (all, _) = elements(tokens, open)?;
    let place = all.iter().position(|one| one.start == first)?;
    let before = &all[place.checked_sub(1)?];
    (tokens[before.start].1 == Token::DotDot).then(|| all[place].clone())
}

/// `[..["Ada"], "Bo"]`. Each place is the bracket of a list behind a spread.
pub(super) fn written_out(
    module: &str,
    source: &str,
    places: &BTreeSet<u32>,
) -> Option<Diagnostic> {
    use Token::*;
    let first = *places.first()? as usize;
    let tokens = scan("", source).ok()?;
    let mut changes = Vec::new();
    for open in places
        .iter()
        .filter_map(|at| tokens.iter().position(|t| t.0 == *at))
    {
        let dots = open.checked_sub(1).filter(|i| tokens[*i].1 == DotDot)?;
        let (own, close) = elements(&tokens, open)?;
        let none = std::string::String::new;
        if !own.is_empty() {
            changes.push((tokens[dots].0 as usize..tokens[open].2 as usize, none()));
            changes.push((tokens[close].0 as usize..tokens[close].2 as usize, none()));
        } else if tokens[close + 1].1 == Comma {
            changes.push((
                tokens[dots].0 as usize..tokens[close + 2].0 as usize,
                none(),
            ));
        } else {
            // The comma before it goes too.
            let before = &tokens[dots.checked_sub(1)?];
            changes.push((before.0 as usize..tokens[close].2 as usize, none()));
        }
    }
    Some(respelled("P007", module, source, first, WRITTEN, changes).known())
}

/// `[..names]`, which is `names`.
fn alone(tokens: &[Spanned], open: usize) -> Option<Vec<Change>> {
    let (own, close) = elements(tokens, open)?;
    let [only] = own.as_slice() else { return None };
    let first = tokens
        .get(only.start + 1)
        .filter(|_| tokens[only.start].1 == Token::DotDot)?;
    let none = std::string::String::new;
    Some(vec![
        (tokens[open].0 as usize..first.0 as usize, none()),
        (tokens[close].0 as usize..tokens[close].2 as usize, none()),
    ])
}

/// The delimiter that is open at this token.
fn around(tokens: &[Spanned], i: usize) -> Option<usize> {
    use Token::*;
    let mut depth = 0usize;
    tokens[..i].iter().rposition(|t| {
        match t.1 {
            RightParen | RightSquare | RightBrace => depth += 1,
            LeftParen | LeftSquare | LeftBrace if depth == 0 => return true,
            LeftParen | LeftSquare | LeftBrace => depth -= 1,
            _ => {}
        }
        false
    })
}

/// Whether this module calls an equation or a parameter of this row by this word.
fn named(source: &str, tokens: &[Spanned], i: usize) -> bool {
    let word = &tokens[i].1;
    super::declarations(source, tokens).iter().any(|line| {
        let header = line.iter().take_while(|t| t.1 != Token::Equal);
        let here = line[0].0 <= tokens[i].0 && tokens[i].0 < line[line.len() - 1].2;
        line[0].1 == *word || here && header.into_iter().any(|t| t.1 == *word)
    })
}

/// Whether this is the sign of a number and joins nothing.
fn positive(tokens: &[Spanned], i: usize) -> bool {
    use Token::*;
    let before = i
        .checked_sub(1)
        .is_some_and(|i| super::rows::ends(&tokens[i].1));
    let number = matches!(
        tokens.get(i..i + 2),
        Some([(_, Plus, end), (at, Int { .. } | Float { .. }, _)]) if end == at
    );
    number && !before
}

/// What a token that cannot stand here has to be.
pub(super) fn spelled(source: &str, at: usize) -> Option<Found> {
    let tokens = scan("", source).ok()?;
    let i = tokens
        .iter()
        .position(|t| t.0 as usize == at && t.2 > t.0)?;
    // `x !== 1` has a sign too much, which makes the rest of its row hard to read.
    let row = super::explain::row(&tokens, i);
    let row = tokens[row..].split(|t| t.1 == Token::NewLine).next()?;
    let signs = row.windows(2).filter(|pair| {
        pair[0].1 == Token::NotEqual && pair[1].1 == Token::Equal && pair[0].2 == pair[1].0
    });
    let signs = signs.map(|pair| (pair[1].0 as usize..pair[1].2 as usize, "".into()));
    let signs: Vec<Change> = signs.collect();
    if !signs.is_empty() {
        return Some(("Two signs compare, as in x != 1.", signs));
    }
    if tokens[i].1 != Token::Equal {
        return token(source, &tokens, i);
    }
    // Two values without a sign between them. The refusal gives the place of the equation.
    let rest = tokens[i + 1..]
        .iter()
        .position(|t| t.0 == t.2 || source[..t.0 as usize].ends_with('\n'));
    let end = rest.map_or(tokens.len(), |rest| i + 1 + rest);
    let beside =
        |i: &usize| super::rows::ends(&tokens[*i - 1].1) && super::rows::starts(&tokens[*i].1);
    (i + 2..end)
        .filter(beside)
        .find_map(|i| token(source, &tokens, i))
}

fn token(source: &str, tokens: &[Spanned], i: usize) -> Option<Found> {
    use Token::*;
    let at = tokens[i].0 as usize;
    let own = at..tokens[i].2 as usize;
    let before = i.checked_sub(1).map(|i| &tokens[i]);
    let after = tokens.get(i + 1);
    let operand = before.is_some_and(|t| super::rows::ends(&t.1));
    let replace = |why, text: &str| Some((why, vec![(own.clone(), text.to_owned())]));
    match &tokens[i].1 {
        LeftSquare if let Some(changes) = alone(tokens, i) => Some((
            "A list without other elements needs no brackets around it.",
            changes,
        )),
        VbarVbar => replace("A pattern joins its alternatives with |.", "|"),
        Name { name } if matches!(name.as_str(), "when" | "rem") && named(source, tokens, i) => {
            None
        }
        Name { name } if name == "when" && operand => {
            replace("A pattern has its condition after if.", "if")
        }
        Name { name } if name == "rem" && operand => replace("The remainder is %.", "%"),
        // `x == +1`. The refusal can be at the sign before it.
        _ if let Some(plus) = (i..=i + 1).find(|i| positive(tokens, *i)) => {
            let range = tokens[plus].0 as usize..tokens[plus].2 as usize;
            Some(("A positive number has no sign.", vec![(range, "".into())]))
        }
        // `...rest`, as in other languages.
        Dot if matches!(before, Some((_, DotDot, end)) if *end as usize == at) => {
            replace("The rest of a list has two dots, as in [x, ..rest].", "")
        }
        // `["Ada" ..rest]`
        DotDot if operand && matches!(tokens[around(tokens, i)?].1, LeftSquare) => {
            let range = before?.2 as usize..at;
            Some((
                "The elements of a list have a comma between them.",
                vec![(range, ", ".into())],
            ))
        }
        // `[x | rest]`
        Vbar if matches!(tokens[around(tokens, i)?].1, LeftSquare) => {
            let next = after?;
            let last = matches!(tokens.get(i + 2), Some((_, RightSquare, _)));
            let named = matches!(next.1, Name { .. } | DiscardName { .. });
            let range = before?.2 as usize..next.0 as usize;
            (last && named).then(|| {
                let why = "The rest of a list has two dots, as in [x, ..rest].";
                (why, vec![(range, ", ..".into())])
            })
        }
        // `("B", 7)`
        Comma | LeftParen => {
            let pair = |open: &usize| elements(tokens, *open).is_some_and(|(own, _)| own.len() > 1);
            let open = match tokens[i].1 {
                Comma => around(tokens, i)?,
                _ => Some(i).filter(pair)?,
            };
            let start = tokens[open].0;
            let called = open
                .checked_sub(1)
                .is_some_and(|i| super::rows::ends(&tokens[i].1));
            let hashed = open.checked_sub(1).is_some_and(|i| tokens[i].1 == Hash);
            let (_, close) = elements(tokens, open)?;
            // Before a pipe the parentheses can hold several inputs.
            let fed = matches!(tokens.get(close + 1), Some((_, Pipe, _)));
            (tokens[open].1 == LeftParen && !called && !hashed && !fed).then(|| {
                let place = start as usize..start as usize;
                (
                    "A tuple starts with #, as in #(\"B\", 7).",
                    vec![(place, "#".into())],
                )
            })
        }
        // `25e-1`
        Name { name }
            if name.starts_with('e')
                && matches!(before, Some((_, Int { .. }, end)) if *end as usize == at) =>
        {
            let power = source[at + 1..].trim_start_matches(['-', '+']);
            power.starts_with(|c: char| c.is_ascii_digit()).then(|| {
                let why = "An exponent needs a point before it, as in 2.0e3.";
                (why, vec![(at..at, ".0".into())])
            })
        }
        // `Error "missing"`
        String { .. } | Int { .. } | Float { .. } | Name { .. } | UpName { .. }
            if matches!(before, Some((_, UpName { name }, end))
                if (*end as usize) < at && !matches!(name.as_str(), "True" | "False" | "Nil")) =>
        {
            let alone = matches!(
                after,
                None | Some((
                    _,
                    NewLine | RArrow | RightParen | RightSquare | Comma | If,
                    _
                ))
            );
            let text = format!("({})", &source[own.clone()]);
            let range = before?.2 as usize..own.end;
            alone.then(|| {
                (
                    "A constructor has its value in parentheses, as in Ok(x).",
                    vec![(range, text)],
                )
            })
        }
        _ => None,
    }
}

/// A field of a JSON value with something too much, as in `data @seat` or `data@"seat"`.
pub(super) fn field(source: &str, at: usize) -> Option<Found> {
    use Token::*;
    let tokens = scan("", source).ok()?;
    let i = tokens.iter().position(|t| t.0 as usize == at)?;
    let (before, sign, next) = (
        tokens.get(i.checked_sub(1)?)?,
        &tokens[i],
        tokens.get(i + 1)?,
    );
    match (&sign.1, &next.1) {
        (At, Name { .. }) if super::rows::ends(&before.1) => {
            let gaps = [before.2 as usize..at, sign.2 as usize..next.0 as usize];
            let changes = gaps.into_iter().filter(|gap| !gap.is_empty());
            let changes: Vec<_> = changes.map(|gap| (gap, "".into())).collect();
            (!changes.is_empty())
                .then_some(("Write the field without spaces, as in req@id.", changes))
        }
        (At, String { value }) if super::canonical::field(value) => {
            let range = next.0 as usize..next.2 as usize;
            Some((
                "A field has no quotes, as in req@id.",
                vec![(range, value.to_string())],
            ))
        }
        _ => None,
    }
}

/// `===` compares as `==` does. `at` is its place.
pub(super) fn strict(source: &str, at: usize) -> Option<Found> {
    let rest = source[at..].strip_prefix("===")?;
    let why = "Two equal signs compare, as in x == 1.";
    (!rest.starts_with('=')).then(|| (why, vec![(at..at + 1, "".into())]))
}

/// Where the name, field or call that ends with this token starts, if it is a whole operand.
fn operand(tokens: &[Spanned], last: usize) -> Option<usize> {
    use Token::*;
    let mut start = last;
    if tokens[last].1 == RightParen {
        let mut depth = 0usize;
        start = tokens[..=last].iter().rposition(|t| {
            match t.1 {
                RightParen | RightSquare | RightBrace => depth += 1,
                LeftParen | LeftSquare | LeftBrace => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        start = start.checked_sub(1)?;
    }
    matches!(tokens[start].1, Name { .. }).then_some(())?;
    while let Some([(_, Name { .. }, _), (_, Dot, _)]) =
        start.checked_sub(2).map(|from| &tokens[from..start])
    {
        start -= 2;
    }
    let before = start.checked_sub(1).map(|i| &tokens[i].1);
    let whole = matches!(
        before,
        Some(Equal | RArrow | LeftParen | Comma | LeftSquare | DotDot)
    );
    whole.then_some(start)
}

/// `["Ada"] ++ queue` and `queue ++ ["Ada"]` join two lists, and the one that is written there
/// says that they are lists. `at` is the place of the sign.
pub(super) fn joined(source: &str, at: usize) -> Option<Vec<Change>> {
    use Token::*;
    let rest = source.get(at..)?.strip_prefix("++")?;
    // The lexer knows no such sign, so a comma stands in for each. The places stay the same.
    let text = format!("{}, {}", &source[..at], rest.replace("++", ", "));
    let tokens = scan("", &text).ok()?;
    let sign = tokens.iter().position(|t| t.0 as usize == at)?;
    let last = sign.checked_sub(1)?;
    // What goes in front of the first list and where it ends. A list that is written out
    // gives its elements, and any other one stands behind two dots.
    let (left, from) = match tokens[last].1 {
        RightSquare => {
            let (own, _) = elements(&tokens, around(&tokens, last)?)?;
            (!own.is_empty()).then_some((None, tokens[last].0 as usize))?
        }
        _ => {
            let start = tokens[operand(&tokens, last)?].0 as usize;
            (
                Some((start..start, "[..".to_owned())),
                tokens[last].2 as usize,
            )
        }
    };
    let next = sign + 1;
    let (end, right) = match &tokens.get(next)? {
        (_, LeftSquare, after) => {
            let (own, close) = elements(&tokens, next)?;
            (!own.is_empty()).then_some(())?;
            (close, vec![(from..*after as usize, ", ".to_owned())])
        }
        (start, Name { .. }, _) if left.is_none() => {
            let mut end = next;
            while let Some([(_, Dot, _), (_, Name { .. }, _)]) = tokens.get(end + 1..end + 3) {
                end += 2;
            }
            if let Some(found) = super::names::arguments(&tokens, end + 1) {
                end = found.last()?.end;
            }
            let after = tokens[end].2 as usize;
            let dots = (from..*start as usize, ", ..".to_owned());
            (end, vec![dots, (after..after, "]".to_owned())])
        }
        _ => return None,
    };
    let after = tokens.get(end + 1).map(|t| &t.1);
    let ends = matches!(after, None | Some(NewLine | RightParen | Comma | Pipe));
    ends.then(|| left.into_iter().chain(right).collect())
}

/// `List<List<a>>` and `List[a]` with the parentheses of Aiv. `[a]` alone is a list too.
pub(super) fn arguments(source: &str, at: usize) -> Option<Vec<Change>> {
    let (open, close) = match source[at..].chars().next()? {
        '<' => ('<', '>'),
        _ => ('[', ']'),
    };
    let named = source[..at].ends_with(|c: char| c.is_alphanumeric());
    let mut depth = 0usize;
    let mut changes: Vec<Change> = Vec::new();
    let row = source[at..].lines().next()?;
    for (i, sign) in row.char_indices() {
        let place = at + i..at + i + 1;
        if sign == open {
            let before = source[..place.start].ends_with(|c: char| c.is_alphanumeric());
            let list = if before { "(" } else { "List(" };
            depth += 1;
            changes.push((place, list.into()));
        } else if sign == close {
            depth -= 1;
            changes.push((place, ")".into()));
        } else if !named && sign == ',' {
            // Several types between brackets are no list.
            return None;
        }
        if depth == 0 {
            return Some(changes);
        }
    }
    None
}
