//! An equation whose brackets do not close as they open. The message names what is still open
//! and where, and the places where the closers can stand go along with it. The project check
//! tries each one, see `project::decided`: with exactly one that is right the Kit corrects the
//! source, and otherwise its author chooses.
use super::{
    Diagnostic, Spanned, Token, declarations, error,
    words::{Change, reading, respelled},
};
use crate::{
    position,
    repair::{Evidence, Why},
};
use std::collections::BTreeSet;

/// More right places than a row of a common size has. Each one costs a check of the project.
const PLACES: usize = 12;

/// shortcut: the time to find the places grows with the square of the tokens. A longer
/// equation gets the message alone. Go through it once if such equations become common.
const LONGEST: usize = 1_000;

pub(super) fn closing(open: &Token) -> Option<(Token, &'static str)> {
    Some(match open {
        Token::LeftParen => (Token::RightParen, ")"),
        Token::LeftSquare => (Token::RightSquare, "]"),
        Token::LeftBrace => (Token::RightBrace, "}"),
        Token::LtLt => (Token::GtGt, ">>"),
        _ => return None,
    })
}

pub(super) fn closes(token: &Token) -> bool {
    use Token::*;
    matches!(token, RightParen | RightSquare | RightBrace | GtGt)
}

/// The opening ones that stay open, or the closer that does not fit with what is open there.
fn open<'a>(tokens: impl Iterator<Item = &'a Token>) -> Result<Vec<usize>, (usize, Vec<usize>)> {
    let mut stack: Vec<(usize, Token)> = Vec::new();
    let places = |stack: Vec<(usize, Token)>| stack.into_iter().map(|(i, _)| i).collect();
    for (i, token) in tokens.enumerate() {
        if let Some((close, _)) = closing(token) {
            stack.push((i, close));
        } else if closes(token) && stack.pop_if(|(_, close)| close == token).is_none() {
            return Err((i, places(stack)));
        }
    }
    Ok(places(stack))
}

/// The tokens of an equation, or of some rows of it.
struct Equation<'a> {
    source: &'a str,
    tokens: Vec<&'a Spanned>,
}

impl Equation<'_> {
    fn kinds(&self) -> impl Iterator<Item = &Token> {
        self.tokens.iter().map(|t| &t.1)
    }

    fn place(&self, i: usize) -> String {
        let (row, column) = position(self.source, self.tokens[i].0 as usize);
        format!("{row}:{column}")
    }

    fn text(&self, i: usize) -> &str {
        &self.source[self.tokens[i].0 as usize..self.tokens[i].2 as usize]
    }

    /// `html.p( at 4:12`
    fn opened(&self, i: usize) -> String {
        let mut first = i;
        while first > 0
            && self.tokens[first - 1].2 == self.tokens[first].0
            && matches!(
                self.tokens[first - 1].1,
                Token::Name { .. } | Token::UpName { .. } | Token::Dot | Token::Hash
            )
        {
            first -= 1;
        }
        let from = self.tokens[first].0 as usize;
        let text = &self.source[from..self.tokens[i].2 as usize];
        format!("{text} at {}", self.place(i))
    }

    /// Everything that is open, the innermost one first.
    fn all(&self, open: &[usize]) -> String {
        let mut all: Vec<_> = open.iter().rev().map(|i| self.opened(*i)).collect();
        if all.len() > 6 {
            let more = all.len() - 5;
            all.truncate(5);
            all.push(format!("{more} more"));
        }
        super::html::joined(&all, "and")
    }

    /// The same closers with the right one in each place, if one run of them is wrong or each
    /// run only has its own in another order. The openers leave one way to write a run.
    fn exchanged(&self) -> Option<Vec<Change>> {
        let mut stack = Vec::new();
        let mut changes = Vec::new();
        // The run of closers that goes on, what it has and what it needs.
        let mut runs: Vec<(Vec<&str>, Vec<&str>)> = Vec::new();
        let mut run = false;
        for (i, token) in self.kinds().enumerate() {
            if let Some((_, close)) = closing(token) {
                stack.push(close);
            }
            if !closes(token) {
                run = false;
                continue;
            }
            let (own, close) = (self.text(i), stack.pop()?);
            if !std::mem::replace(&mut run, true) {
                runs.push(Default::default());
            }
            let (has, needs) = runs.last_mut()?;
            has.push(own);
            needs.push(close);
            if own != close {
                let at = self.tokens[i].0 as usize;
                changes.push((at..at + own.len(), close.to_owned()));
            }
        }
        runs.retain(|(has, needs)| has != needs);
        let order = |(mut has, mut needs): (Vec<_>, Vec<_>)| {
            has.sort_unstable();
            needs.sort_unstable();
            has == needs
        };
        (stack.is_empty() && (runs.len() == 1 || runs.into_iter().all(order))).then_some(changes)
    }

    /// Every place where the closers that are missing can stand, all of them together.
    fn missing(&self, count: usize) -> Vec<Change> {
        use Token::*;
        let mut found = Vec::new();
        for i in 0..self.tokens.len() {
            let ends = match self.tokens[i].1 {
                Name { .. } | UpName { .. } | DiscardName { .. } | Todo => true,
                Int { .. } | Float { .. } | String { .. } => true,
                // An empty list or object, and the rest of a pattern.
                LeftSquare | LeftBrace | DotDot => true,
                ref token => closes(token),
            };
            let goes_on = self.tokens.get(i + 1).is_some_and(|next| {
                matches!(next.1, Dot | At) || next.1 == LeftParen && next.0 == self.tokens[i].2
            });
            let Ok(open) = open(self.kinds().take(i + 1)) else {
                break;
            };
            let Some(own) = self.closers(&open, count) else {
                continue;
            };
            if !ends || goes_on || self.groups_one(i) {
                continue;
            }
            let kinds = self
                .kinds()
                .take(i + 1)
                .chain(own.iter().map(|(token, _)| token));
            let kinds = kinds.chain(self.kinds().skip(i + 1));
            if self.whole(kinds) {
                let at = self.tokens[i].2 as usize;
                let text = own.iter().map(|(_, text)| *text).collect();
                found.push((at..at, text));
            }
        }
        found
    }

    /// Every run of closers that can have that many less, each with the kinds that its openers
    /// ask for.
    fn extra(&self, count: usize) -> Vec<Change> {
        let mut found = Vec::new();
        let mut end = 0;
        while let Some(start) = (end..self.tokens.len()).find(|i| closes(&self.tokens[*i].1)) {
            let long = self.kinds().skip(start).take_while(|t| closes(t)).count();
            end = start + long;
            let Ok(open) = open(self.kinds().take(start)) else {
                break;
            };
            let Some(own) = long
                .checked_sub(count)
                .and_then(|own| self.closers(&open, own))
            else {
                continue;
            };
            let kinds = self
                .kinds()
                .take(start)
                .chain(own.iter().map(|(token, _)| token));
            if self.whole(kinds.chain(self.kinds().skip(end))) {
                let range = self.tokens[start].0 as usize..self.tokens[end - 1].2 as usize;
                found.push((range, own.iter().map(|(_, text)| *text).collect()));
            }
        }
        found
    }

    /// The closers of the innermost ones that are open.
    fn closers(&self, open: &[usize], count: usize) -> Option<Vec<(Token, &'static str)>> {
        let own = &open[open.len().checked_sub(count)?..];
        let own = own.iter().rev();
        own.map(|i| closing(&self.tokens[*i].1)).collect()
    }

    /// The rows that belong together. One with an `=` or an arrow is a row of its own, so no
    /// bracket stays open across its start.
    fn rows(self) -> Vec<Self> {
        let source = self.source;
        let starts = |i: usize| {
            i == 0
                || source[self.tokens[i - 1].2 as usize..self.tokens[i].0 as usize].contains('\n')
        };
        let starts: Vec<_> = (0..self.tokens.len()).filter(|i| starts(*i)).collect();
        let mut found: Vec<Vec<&Spanned>> = Vec::new();
        for (n, start) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(self.tokens.len());
            let row = &self.tokens[*start..end];
            let mut depth = 0i32;
            let own = row.iter().any(|t| {
                depth += i32::from(closing(&t.1).is_some()) - i32::from(closes(&t.1));
                depth == 0 && matches!(t.1, Token::Equal | Token::RArrow)
            });
            match found.last_mut() {
                Some(last) if !own => last.extend(row),
                _ => found.push(row.to_vec()),
            }
        }
        let rows = found.into_iter();
        rows.map(|tokens| Self { source, tokens }).collect()
    }

    /// `(3)`. No author groups one value.
    fn groups_one(&self, i: usize) -> bool {
        let opens = |i: usize| self.tokens[i].1 == Token::LeftParen;
        let called = |i: usize| {
            let before = self.tokens[i - 1];
            let name = matches!(before.1, Token::Name { .. } | Token::UpName { .. });
            name && before.2 == self.tokens[i].0
        };
        i > 1 && opens(i - 1) && !called(i - 1)
    }

    /// Whether these tokens close as they open, and no comma parts a row that has no chain.
    fn whole<'a>(&self, tokens: impl Iterator<Item = &'a Token>) -> bool {
        let tokens: Vec<_> = tokens.collect();
        let mut depth = 0usize;
        let mut parts = false;
        for token in &tokens {
            match token {
                token if closing(token).is_some() => depth += 1,
                token if closes(token) => depth = depth.saturating_sub(1),
                Token::Comma if depth == 0 => parts = true,
                _ => {}
            }
        }
        (!parts || tokens.contains(&&Token::Pipe))
            && open(tokens.into_iter()).is_ok_and(|open| open.is_empty())
    }
}

/// Whether this refusal names the places of closers.
pub(super) fn found(error: &Diagnostic) -> bool {
    let evidence = error.cause.as_ref().map(|cause| &cause.evidence);
    matches!(evidence, Some(Some(Evidence::Places(_))))
}

/// The places whose row the parser reads. The equation itself can hold another fault.
pub(super) fn parsed(
    mut error: Diagnostic,
    source: &str,
    parses: &dyn Fn(&str) -> Option<Diagnostic>,
) -> Diagnostic {
    let evidence = error.cause.as_mut().map(|cause| &mut cause.evidence);
    let Some(Some(Evidence::Places(places))) = evidence else {
        return error;
    };
    // Only the equation, because a large module takes long to read.
    places.retain(|own| {
        let Some(edit) = own.edits.iter().flatten().next() else {
            return false;
        };
        let rows = super::declaration(source, edit.start);
        let mut text = source[rows.clone()].to_owned();
        let at = edit.start - rows.start;
        text.replace_range(at..at + edit.from.len(), &edit.to);
        let error =
            parses(&text).map(|error| super::finished_rows(error, &text, parses, super::FAULTS));
        error.is_none_or(|error| crate::project::mechanical(&error).is_some())
    });
    if places.is_empty() || places.len() > PLACES {
        error.cause = None;
    }
    error
}

pub(super) fn check(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    for line in declarations(source, tokens) {
        // A type declaration says for itself what it misses. A brace without its #
        // belongs to another language, and that is the fault to name.
        let brace = |pair: &[Spanned]| pair[1].1 == Token::LeftBrace && pair[0].1 != Token::Hash;
        if !matches!(line[0].1, Token::Name { .. }) || line.windows(2).any(brace) {
            continue;
        }
        let written = line.iter().filter(|t| t.0 < t.2 && t.1 != Token::NewLine);
        let whole = Equation {
            source,
            tokens: written.collect(),
        };
        let closed = |own: &Equation<'_>| open(own.kinds()).is_ok_and(|open| open.is_empty());
        if closed(&whole) {
            continue;
        }
        let name = whole.text(0).to_owned();
        let end = whole.tokens.last().map(|t| t.2);
        let mut rows = whole.rows().into_iter();
        let Some(equation) = rows.find(|own| !closed(own)) else {
            continue;
        };
        let (at, why) = match open(equation.kinds()) {
            Ok(open) => {
                let own = match open.len() {
                    1 => "Its closer is missing",
                    _ => "Their closers are missing",
                };
                let is = if open.len() == 1 { "is" } else { "are" };
                let all = equation.all(&open);
                let last = equation.tokens.last().map(|t| t.2);
                let ends = match last == end {
                    true => name,
                    false => format!("Row {}", position(source, last.unwrap_or(0) as usize).0),
                };
                (
                    open[open.len() - 1],
                    format!("{ends} ends, and {all} {is} still open. {own}."),
                )
            }
            Err((i, open)) => {
                let found = format!("{} at {}", equation.text(i), equation.place(i));
                match open.as_slice() {
                    [] => (
                        i,
                        format!("{found} closes nothing. All that opens before it is closed."),
                    ),
                    [others @ .., inner] => {
                        let close = closing(&equation.tokens[*inner].1).map_or("", |own| own.1);
                        let around = match others {
                            [] => String::new(),
                            others => format!(" Around it, {} open too.", {
                                let is = if others.len() == 1 { "is" } else { "are" };
                                format!("{} {is}", equation.all(others))
                            }),
                        };
                        let why = format!(
                            "{} is still open where {found} stands, and {close} closes it.{around}",
                            equation.opened(*inner)
                        );
                        (*inner, why)
                    }
                }
            }
        };
        let place = equation.tokens[at].0 as usize;
        if let Some(changes) = equation.exchanged() {
            let reason = Why::fixed("Each closer has the kind of its opener.");
            let mut refused = respelled("P003", module, source, place, why, changes);
            refused = refused.reasoned(&reason);
            return Err(refused.known());
        }
        let count = |own: fn(&Token) -> bool| equation.kinds().filter(|t| own(t)).count();
        let (opens, closers) = (count(|t| closing(t).is_some()), count(closes));
        let mut places = match opens > closers {
            _ if equation.tokens.len() > LONGEST => Vec::new(),
            true => equation.missing(opens - closers),
            false if opens < closers => equation.extra(closers - opens),
            false => Vec::new(),
        };
        // A closer beside others of its kind gives the same text in each of their places, also
        // if they stand on rows of their own.
        let mut texts = BTreeSet::new();
        places.retain(|(range, to)| {
            let mut text = source.to_owned();
            text.replace_range(range.clone(), to);
            text.retain(|c| !c.is_whitespace());
            texts.insert(text)
        });
        let refused = error(module, place as u32, why);
        // The parser takes most of them away, see `parsed`.
        if places.is_empty() || places.len() > 5 * PLACES {
            return Err(refused);
        }
        let reason = match opens > closers {
            true => Why::fixed("A closer was missing."),
            false => Why::fixed("There was a closer too many."),
        };
        let ways = places.into_iter().map(|(range, to)| {
            let before = source[..range.start].trim_end();
            let last = equation
                .tokens
                .iter()
                .rfind(|t| t.2 as usize <= before.len());
            let last = last.map_or("", |t| &source[t.0 as usize..t.2 as usize]);
            let (row, column) = position(source, range.start);
            let says = match (&source[range.clone()], to.as_str()) {
                (written, "") => format!("Without {written} at {row}:{column}"),
                ("", to) => format!("With {to} after {last} at {row}:{column}"),
                (written, to) => format!("With {to} in place of {written} at {row}:{column}"),
            };
            // Only a place that is right gets this far, see `project::decided`.
            let otherwise = "the program is right.";
            let mut own = reading(module, source, says, vec![vec![(range, to)]], otherwise);
            let edits = own.edits.iter_mut().flatten();
            edits.for_each(|edit| edit.why = Some(reason.clone()));
            own
        });
        return Err(refused.because(Evidence::Places(ways.collect())));
    }
    Ok(())
}
