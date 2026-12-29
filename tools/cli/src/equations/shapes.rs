//! What a recursion over a list does. A recursion whose step is one call says the same as a
//! form, so the Kit writes the form.
use super::{
    Diagnostic, Spanned, Token, loops,
    names::arguments,
    words::{Change, respelled},
};
use aiv_frontend::declarations;
use std::collections::BTreeSet;

/// An equation that goes through one of its parameters.
struct Walk<'a> {
    /// The name of the equation and its parameters.
    header: Vec<&'a str>,
    /// Which parameter is the list, counted from zero.
    list: usize,
    /// The result for the empty list.
    base: &'a [Spanned],
    rows: Vec<Row<'a>>,
}

/// A row for a list with elements.
struct Row<'a> {
    element: &'a [Spanned],
    rest: Option<&'a str>,
    /// Whether a condition chooses this row.
    chosen: bool,
    result: &'a [Spanned],
}

fn name(token: &Spanned) -> Option<&str> {
    match &token.1 {
        Token::Name { name } => Some(name),
        _ => None,
    }
}

fn names(tokens: &[Spanned], word: &str) -> bool {
    tokens.iter().any(|t| name(t) == Some(word))
}

/// The place of a sign outside every delimiter, from the left or from the right.
fn sign(tokens: &[Spanned], wanted: &Token) -> Vec<usize> {
    super::positions("", tokens, |t| t == wanted).unwrap_or_default()
}

/// The parameters of a header, without their types.
fn header(tokens: &[Spanned]) -> Option<Vec<&str>> {
    let end = tokens
        .iter()
        .position(|t| t.1 == Token::Bang)
        .unwrap_or(tokens.len());
    let mut found = vec![name(tokens.first()?)?];
    let mut i = 1;
    while i < end {
        found.push(name(&tokens[i]).unwrap_or("_"));
        i = super::parameter_end("", &tokens[..end], i).ok()?;
    }
    Some(found)
}

/// The rows of a case, with the column of each one.
fn rows<'a>(source: &str, body: &'a [Spanned]) -> Vec<(usize, &'a [Spanned])> {
    let mut depth = 0usize;
    let rows = body.split(|t| {
        match t.1 {
            Token::LeftParen | Token::LeftBrace | Token::LeftSquare | Token::LtLt => depth += 1,
            Token::RightParen | Token::RightBrace | Token::RightSquare | Token::GtGt => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        t.1 == Token::NewLine && depth == 0
    });
    let column = |at: u32| {
        let before = &source[..at as usize];
        before.len() - before.rfind('\n').map_or(0, |i| i + 1)
    };
    let rows = rows.filter(|row| !row.is_empty());
    rows.map(|row| (column(row[0].0), row)).collect()
}

/// `[x, ..rest] if x > 1`: the element, the name of the rest and whether there is a condition.
fn pattern(tokens: &[Spanned]) -> Option<(&[Spanned], Option<&str>, bool)> {
    use Token::*;
    let [(_, LeftSquare, _), ..] = tokens else {
        return None;
    };
    let mut depth = 0usize;
    let close = tokens.iter().position(|t| {
        match t.1 {
            LeftSquare | LeftParen => depth += 1,
            RightSquare | RightParen => depth -= 1,
            _ => {}
        }
        depth == 0
    })?;
    let chosen = match &tokens[close + 1..] {
        [] => false,
        [(_, If, _), ..] => true,
        _ => return None,
    };
    let (element, rest) = match &tokens[1..close] {
        [element @ .., (_, Comma, _), (_, DotDot, _), rest] => (element, name(rest)),
        [element @ .., (_, Comma, _), (_, DotDot, _)] => (element, None),
        _ => return None,
    };
    let single = !element.is_empty() && sign(element, &Comma).is_empty();
    single.then_some((element, rest, chosen))
}

impl<'a> Walk<'a> {
    /// Read `f a xs b = case xs` with a row for the empty list and rows for the others.
    fn read(source: &str, line: &'a [Spanned]) -> Option<Self> {
        use Token::*;
        let equal = line.iter().position(|t| t.1 == Equal)?;
        let header = header(&line[..equal])?;
        let [(_, Case, _), subject, (_, NewLine, _), body @ ..] = &line[equal + 1..] else {
            return None;
        };
        let subject = name(subject)?;
        let list = header[1..].iter().position(|own| *own == subject)?;
        let (mut base, mut found) = (None, Vec::new());
        // The element of the row above whose result chooses again, and the column of that row.
        let mut inner: Option<(usize, &[Spanned], Option<&str>)> = None;
        for (column, row) in rows(source, body) {
            let arrow = *sign(row, &RArrow).first()?;
            let (left, result) = (&row[..arrow], &row[arrow + 1..]);
            inner = inner.filter(|(outer, ..)| column > *outer);
            let (element, rest, chosen) = match inner {
                Some((_, element, rest)) => (element, rest, true),
                None => {
                    if let [(_, LeftSquare, _), (_, RightSquare, _)] = left {
                        // Keep a second empty row for the pattern checker.
                        if base.replace(result).is_some() {
                            return None;
                        }
                        continue;
                    }
                    pattern(left)?
                }
            };
            if let [(_, Case, _), ..] = result {
                inner = inner.or(Some((column, element, rest)));
                continue;
            }
            found.push(Row {
                element,
                rest,
                chosen,
                result,
            });
        }
        (!found.is_empty()).then_some(Self {
            header,
            list,
            base: base?,
            rows: found,
        })
    }

    /// The arguments of a call to itself that covers all of these tokens.
    fn itself<'t>(&self, tokens: &'t [Spanned]) -> Option<Vec<&'t [Spanned]>> {
        (name(tokens.first()?)? == self.header[0]).then_some(())?;
        let found = arguments(tokens, 1)?;
        let whole = found.last()?.end + 1 == tokens.len();
        let own = whole && found.len() + 1 == self.header.len();
        own.then(|| found.into_iter().map(|range| &tokens[range]).collect())
    }

    /// The other parameters that a call to itself on the rest changes, and whether one of
    /// them counts the elements.
    fn changes(&self, row: &Row, tokens: &[Spanned]) -> Option<(Vec<usize>, bool)> {
        let given = self.itself(tokens)?;
        let (mut changed, mut counts) = (Vec::new(), false);
        for (i, given) in given.iter().enumerate() {
            let own = self.header[i + 1];
            let same = matches!(given, [only] if name(only) == Some(own));
            if i == self.list {
                let [only] = given else { return None };
                (name(only)? == row.rest?).then_some(())?;
            } else if let [first, (_, Token::Plus, _), (_, Token::Int { value, .. }, _)] = given
                && name(first) == Some(own)
                && value == "1"
            {
                counts = true;
            } else if !same {
                changed.push(i);
            }
        }
        Some((changed, counts))
    }
}

/// What one row does with its element.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Goes on with the rest.
    Skip,
    /// Puts the element before the result of the rest.
    Same,
    /// Puts something else there.
    New,
    And,
    Or,
    /// Adds one to the result of the rest.
    One,
    /// Ends, with a result of its own.
    Stop,
    /// Goes on with another value for a parameter.
    Carry,
    /// Joins its own value and the result of the rest.
    Join,
    Other,
}

struct Taken<'a> {
    step: Step,
    /// What the step does with the element.
    own: &'a [Spanned],
    changed: Vec<usize>,
    counts: bool,
}

fn taken<'a>(walk: &Walk, row: &Row<'a>) -> Taken<'a> {
    use Token::*;
    let result = row.result;
    let plain = |step, own| Taken {
        step,
        own,
        changed: vec![],
        counts: false,
    };
    let rest = |tokens: &[Spanned]| row.rest.is_some_and(|rest| names(tokens, rest));
    let whole = |tokens: &[Spanned]| names(tokens, walk.header[walk.list + 1]) || rest(tokens);
    // The element alone decides, and nothing of the rest.
    let kept = |step, own: &'a [Spanned], call: &[Spanned]| match walk.changes(row, call) {
        Some((changed, counts)) if changed.is_empty() && !whole(own) => Taken {
            counts,
            ..plain(step, own)
        },
        _ => plain(Step::Other, own),
    };
    if let Some((changed, counts)) = walk.changes(row, result) {
        let step = if changed.is_empty() {
            Step::Skip
        } else {
            Step::Carry
        };
        let looks = walk.itself(result).is_some_and(|given| {
            let others = given.iter().enumerate().filter(|(i, _)| *i != walk.list);
            others.into_iter().any(|(_, given)| whole(given))
        });
        return Taken {
            step: if looks { Step::Other } else { step },
            own: result,
            changed,
            counts,
        };
    }
    let calls = result
        .iter()
        .filter(|t| name(t) == Some(walk.header[0]))
        .count();
    match result {
        _ if calls == 0 && whole(result) => return plain(Step::Other, result),
        _ if calls == 0 => return plain(Step::Stop, result),
        _ if calls > 1 => return plain(Step::Other, result),
        [(_, LeftSquare, _), .., (_, RightSquare, _)] => {
            let inside = &result[1..result.len() - 1];
            if let [comma] = sign(inside, &Comma)[..]
                && inside[comma + 1].1 == DotDot
            {
                let own = &inside[..comma];
                let text =
                    |tokens: &[Spanned]| tokens.iter().map(|t| t.1.clone()).collect::<Vec<_>>();
                let same = text(own) == text(row.element);
                let step = if same { Step::Same } else { Step::New };
                return kept(step, own, &inside[comma + 2..]);
            }
        }
        _ => {}
    }
    for (sign_, step) in [(VbarVbar, Step::Or), (AmperAmper, Step::And)] {
        // || binds less than &&, so a row with both belongs to ||.
        if let Some(at) = sign(result, &sign_).last() {
            return kept(step, &result[..*at], &result[at + 1..]);
        }
    }
    let one = |t: &[Spanned]| matches!(t, [(_, Int { value, .. }, _)] if value == "1");
    if let [at] = sign(result, &Plus)[..] {
        let (left, right) = (&result[..at], &result[at + 1..]);
        if one(left) || one(right) {
            let call = if one(left) { right } else { left };
            return kept(Step::One, left, call);
        }
    }
    plain(Step::Join, result)
}

/// What stands behind the last element, as a part of a longer list.
fn behind(base: &[Spanned], source: &str) -> Option<String> {
    let (first, last) = (base.first()?, base.last()?);
    let text = &source[first.0 as usize..last.2 as usize];
    let whole = |base| super::foreign::elements(base, 0).is_some_and(|(_, i)| i + 1 == base.len());
    Some(match first.1 {
        Token::LeftSquare if whole(base) => text[1..text.len() - 1].trim().to_owned(),
        _ => format!("..{text}"),
    })
}

/// The form that says the same as this recursion, if its step is one call that takes the
/// element first and nothing but values that stay the same.
fn form(walk: &Walk, source: &str, globals: &BTreeSet<&str>) -> Option<String> {
    let [row] = walk.rows.as_slice() else {
        return None;
    };
    let ([element], false, Some(rest)) = (row.element, row.chosen, row.rest) else {
        return None;
    };
    let element = name(element)?;
    let list = walk.header[walk.list + 1];
    // Removing the pattern must not hide a repeated name from the checker.
    let bound = |name: &str| walk.header.contains(&name) || globals.contains(name);
    if element == rest || bound(element) || bound(rest) {
        return None;
    }
    // At the base case the list is empty. A spread after the loop would
    // instead read the original list.
    if names(walk.base, list) {
        return None;
    }
    let taken = taken(walk, row);
    let base = |word: &str| matches!(walk.base, [(_, Token::UpName { name }, _)] if name == word);
    let empty = matches!(
        walk.base,
        [(_, Token::LeftSquare, _), (_, Token::RightSquare, _)]
    );
    let (form, call, start) = match (taken.step, taken.changed.as_slice()) {
        _ if taken.counts => return None,
        (Step::Same, []) if !empty => {
            return Some(format!("[..{list}, {}]", behind(walk.base, source)?));
        }
        (Step::New, []) => ("map", taken.own, None),
        (Step::And, []) if base("True") => ("all", taken.own, None),
        (Step::Or, []) if base("False") => ("any", taken.own, None),
        (Step::Carry, [i]) => {
            let result = walk.header[*i + 1];
            matches!(walk.base, [only] if name(only) == Some(result)).then_some(())?;
            ("fold", walk.itself(taken.own)?[*i], Some(result))
        }
        _ => return None,
    };
    let (function, given) = loops::parts(call)?;
    if matches!(name(&function[0]), Some(callee) if callee == element || callee == rest) {
        return None;
    }
    let function_name = &source[function[0].0 as usize..function[function.len() - 1].2 as usize];
    let first: Vec<_> = start.into_iter().chain([element]).collect();
    let (own, more) = given.split_at_checked(first.len())?;
    let same =
        |(given, name_): (&&[Spanned], &&str)| matches!(given, [only] if name(only) == Some(name_));
    own.iter().zip(&first).all(same).then_some(())?;
    // Only the unchanged parameters are already evaluated. A bare name
    // outside the header can itself be a call, even before () is added.
    let fixed = |value: &&[Spanned]| {
        loops::fixed(value, |name| {
            walk.header[1..].contains(&name) && name != list && Some(name) != start
        })
    };
    (function_name != walk.header[0] && more.iter().all(fixed)).then_some(())?;
    let more = more
        .iter()
        .map(|value| &source[value[0].0 as usize..value[value.len() - 1].2 as usize]);
    let more: Vec<_> = more.collect();
    let function = match more.is_empty() {
        true => function_name.to_owned(),
        false => format!("{function_name}({})", more.join(", ")),
    };
    let start = start.map_or(String::new(), |start| format!("{start}, "));
    let text = format!("{form}({list}, {start}{function})");
    Some(match form {
        "map" if !empty => format!("[..{text}, {}]", behind(walk.base, source)?),
        _ => text,
    })
}

/// Write the form in place of each recursion that says the same.
pub(super) fn check(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    let lines = declarations(source, tokens);
    let mut globals = None;
    let found = lines.iter().filter_map(|line| {
        let walk = Walk::read(source, line)?;
        let globals = globals.get_or_insert_with(|| loops::nullary(&lines));
        let form = form(&walk, source, globals)?;
        let body = line.iter().find(|t| t.1 == Token::Case)?.0 as usize;
        Some((body..line[line.len() - 1].2 as usize, form))
    });
    let changes: Vec<Change> = found.collect();
    let Some(at) = changes.first().map(|(range, _)| range.start) else {
        return Ok(());
    };
    let why = match changes[0].1.split_once('(') {
        Some((form, _)) if !form.starts_with('[') => format!("{form} says the same in one row."),
        _ => "A list can have a spread at any place, as in [..xs, x].".to_owned(),
    };
    Err(respelled("P007", module, source, at, why, changes).known())
}

/// What a whole recursion does, as the table of the evidence chapter names it.
#[cfg(test)]
fn shape(walk: &Walk) -> (&'static str, bool) {
    use Step::*;
    let taken: Vec<_> = walk.rows.iter().map(|row| taken(walk, row)).collect();
    let steps: Vec<_> = taken.iter().map(|t| t.step).collect();
    let only = |allowed: &[Step]| steps.iter().all(|step| allowed.contains(step));
    let has = |step| steps.contains(&step);
    let base = |word: &str| matches!(walk.base, [(_, Token::UpName { name }, _)] if name == word);
    let empty = matches!(
        walk.base,
        [(_, Token::LeftSquare, _), (_, Token::RightSquare, _)]
    );
    let stops = |word: &str| {
        let mut stops = taken.iter().filter(|t| t.step == Stop);
        stops.all(|t| matches!(t.own, [(_, Token::UpName { name }, _)] if name == word))
    };
    let mut changed: Vec<_> = taken.iter().flat_map(|t| t.changed.clone()).collect();
    changed.sort_unstable();
    changed.dedup();
    let counts = taken.iter().any(|t| t.counts);
    let shape = if has(Other) {
        "looks at the rest, or changes a value on the way"
    } else if only(&[New]) && empty {
        "transform each"
    } else if only(&[Same, Skip]) && has(Same) && has(Skip) && empty {
        "keep some"
    } else if only(&[New, Same, Skip]) && has(Skip) && empty {
        "keep some and transform them"
    } else if only(&[New, Same]) && empty {
        "transform each"
    } else if only(&[New, Same]) {
        "put a list before another one"
    } else if base("True") && only(&[And, Skip, Stop]) && stops("False") {
        "all"
    } else if base("False") && only(&[Or, Skip, Stop]) && stops("True") {
        "any"
    } else if only(&[One]) {
        "length"
    } else if only(&[One, Skip]) {
        "count those that hold"
    } else if only(&[Stop, Skip]) && has(Stop) && has(Skip) {
        "first that holds"
    } else if only(&[Carry, Skip]) && changed.len() == 1 {
        "fold"
    } else if only(&[Carry, Skip]) && changed.len() > 1 {
        "carry several values"
    } else if only(&[Join, Skip, New, Same, One]) && has(Join) {
        "join with what the rest gives"
    } else if only(&[Stop]) {
        "no recursion"
    } else {
        "another mixture"
    };
    (shape, counts)
}

#[cfg(test)]
mod corpus {
    use super::*;
    use crate::equations::{reserved, scan, types};
    use aiv_transition::show::page;
    use std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    };

    /// The texts of a file that can be Aiv: a source, the blocks of a page and the strings of
    /// a test.
    fn texts(path: &Path, text: &str) -> Vec<String> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("aivl") => vec![text.to_owned()],
            Some("md") => {
                let blocks = text.split("\n```").skip(1).step_by(2);
                let blocks = blocks.filter_map(|block| block.split_once('\n'));
                blocks.map(|(_, body)| format!("{body}\n")).collect()
            }
            Some("rs") => strings(text),
            _ => vec![],
        }
    }

    /// The string literals of a Rust source, as the program sees them.
    fn strings(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find(['"', '\'', '/']) {
            let hashes = rest[..at].len() - rest[..at].trim_end_matches('#').len();
            let raw = rest[..at - hashes].ends_with('r');
            rest = &rest[at..];
            if rest.starts_with("//") {
                rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
            } else if rest.starts_with("'\"'") || rest.starts_with("'\\\"'") {
                rest = &rest[3..];
            } else if !rest.starts_with('"') {
                rest = &rest[1..];
            } else if raw {
                let close = format!("\"{}", "#".repeat(hashes));
                let (body, after) = rest[1..].split_once(&close).unwrap_or((&rest[1..], ""));
                found.push(body.to_owned());
                rest = after;
            } else {
                let mut body = String::new();
                let mut chars = rest[1..].char_indices();
                let mut end = rest.len();
                while let Some((i, c)) = chars.next() {
                    match c {
                        '"' => {
                            end = i + 2;
                            break;
                        }
                        '\\' => match chars.next() {
                            Some((_, 'n')) => body.push('\n'),
                            Some((_, '\n')) => {
                                let spaces = |c: &char| c.is_whitespace();
                                let more = rest[1..][chars.offset()..].chars().take_while(spaces);
                                for _ in 0..more.count() {
                                    chars.next();
                                }
                            }
                            Some((_, c)) => body.push(c),
                            None => {}
                        },
                        c => body.push(c),
                    }
                }
                found.push(body);
                rest = &rest[end..];
            }
        }
        found
    }

    fn visit(path: &Path, found: &mut BTreeMap<String, BTreeSet<(String, String)>>) {
        if path.is_dir() {
            let hidden = |name: &str| name.starts_with('.') || name == "target" || name == "bin";
            if path
                .file_name()
                .is_some_and(|name| hidden(&name.to_string_lossy()))
            {
                return;
            }
            let mut inside: Vec<_> = std::fs::read_dir(path).unwrap().flatten().collect();
            inside.sort_by_key(|entry| entry.path());
            inside.iter().for_each(|entry| visit(&entry.path(), found));
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        for text in texts(path, &text) {
            let Ok(mut tokens) = scan("", &text) else {
                continue;
            };
            reserved::free(&text, &mut tokens);
            let Ok(lowered) = types::lower("", &text, &tokens) else {
                continue;
            };
            for line in declarations(&text, &lowered.tokens) {
                let own = &text[line[0].0 as usize..line[line.len() - 1].2 as usize];
                let place = path.display().to_string();
                for call in line.windows(2) {
                    if let [(_, Token::Name { name }, end), (at, Token::LeftParen, _)] = call
                        && end == at
                        && let Some(form) = crate::loops::FORMS.iter().find(|form| *form == name)
                    {
                        let row = found.entry(format!("uses of {form}")).or_default();
                        row.insert((format!("{own} {at}"), place.clone()));
                    }
                }
                let Some(equal) = line.iter().position(|t| t.1 == Token::Equal) else {
                    continue;
                };
                // A row takes a list apart and the equation calls itself.
                let listed = rows(&text, &line[equal..]).iter().any(|(_, row)| {
                    let arrow = row.iter().position(|t| t.1 == Token::RArrow);
                    row[..arrow.unwrap_or(0)]
                        .iter()
                        .any(|t| t.1 == Token::DotDot)
                });
                let word = name(&line[0]).unwrap_or_default();
                if !listed || !names(&line[equal..], word) {
                    continue;
                }
                let (shape, counts) =
                    Walk::read(&text, line).map_or(("another mixture", false), |walk| shape(&walk));
                found
                    .entry(shape.to_owned())
                    .or_default()
                    .insert((own.to_owned(), place.clone()));
                if counts {
                    found
                        .entry("with a position".to_owned())
                        .or_default()
                        .insert((own.to_owned(), place));
                }
            }
        }
    }

    /// The table of the evidence chapter. AIV_CORPUS names the folders to read, with spaces
    /// between them, and AIV_LIST prints the equations of one shape.
    #[test]
    #[ignore = "reads the folders in AIV_CORPUS"]
    fn the_recursions_of_a_tree() {
        let folders = std::env::var("AIV_CORPUS").expect("AIV_CORPUS");
        let list = std::env::var("AIV_LIST").unwrap_or_default();
        let mut found = BTreeMap::new();
        folders
            .split(' ')
            .for_each(|folder| visit(Path::new(folder), &mut found));
        for (shape, equations) in &found {
            let different: BTreeSet<_> = equations.iter().map(|(own, _)| own).collect();
            page(&format!(
                "{:4} {:4}  {shape}\n",
                equations.len(),
                different.len()
            ));
            for (own, place) in equations.iter().filter(|_| list == *shape) {
                page(&format!("--- {place}\n{own}\n"));
            }
        }
    }
}
