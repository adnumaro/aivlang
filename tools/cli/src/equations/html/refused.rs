//! The part of a page that the types refuse: where it stands in the source, and the
//! sentence or the correction for it.
use super::{Module, SILENT, Term, alone, module, plainly};
use crate::{
    Diagnostic,
    equations::{Spanned, Token, declarations, loops, names::arguments, words::respelled},
    repair::Why,
};
use std::{collections::BTreeSet, ops::Range};

/// The part of a page that the types refuse, found from the outermost element inwards.
struct Culprit {
    /// The element that holds it, if it is not the outermost one.
    holder: Option<String>,
    /// The place of that element.
    around: Option<Term>,
    place: Term,
    child: String,
    /// The name of the application that stands for it.
    by: Option<String>,
    gives: Term,
}

struct Reader<'a> {
    module: &'static Module,
    source: &'a str,
    tokens: &'a [Spanned],
}

impl Reader<'_> {
    fn text(&self, range: &Range<usize>) -> &str {
        &self.source[self.tokens[range.start].0 as usize..self.tokens[range.end - 1].2 as usize]
    }

    /// The bracket around a token.
    fn around(&self, at: usize) -> Option<usize> {
        use Token::*;
        let mut depth = 0usize;
        self.tokens[..at].iter().rposition(|t| {
            match t.1 {
                RightParen | RightSquare | RightBrace | GtGt => depth += 1,
                LeftParen | LeftSquare | LeftBrace | LtLt if depth > 0 => depth -= 1,
                LeftParen | LeftSquare | LeftBrace | LtLt => return true,
                _ => {}
            }
            false
        })
    }

    /// The call or the field that takes the expression which starts here.
    fn holder(&self, at: usize) -> Option<String> {
        use Token::*;
        if let [.., (_, Name { name }, _), (_, Colon, _)] = &self.tokens[..at] {
            let fields = |one: &&super::Constructor| {
                one.fields
                    .iter()
                    .any(|(label, _)| label.as_deref() == Some(name))
            };
            let constructor = &self.module.constructors.iter().find(fields)?.name;
            return Some(format!("The {name} of {constructor}"));
        }
        let Some(open) = self.around(at) else {
            return self.stage(at);
        };
        if self.tokens[open].1 == LeftSquare {
            return self.holder(open);
        }
        match &self.tokens[..=open] {
            [
                ..,
                (_, Name { name: module }, _),
                (_, Dot, _),
                (_, Name { name }, _),
                (_, LeftParen, _),
            ] => Some(format!("{module}.{name}")),
            [.., (_, Name { name }, _), (_, LeftParen, _)] => Some(name.to_string()),
            _ => None,
        }
    }

    /// The first stage of the chain that takes the expression which starts here.
    fn stage(&self, at: usize) -> Option<String> {
        use Token::*;
        let row = self.tokens[at..].iter().take_while(|t| t.1 != NewLine);
        let pipe = at + row.into_iter().position(|t| t.1 == Pipe)?;
        let end = match &self.tokens[pipe + 1..] {
            [
                (_, Name { .. }, end),
                (dot, Dot, _),
                (_, Name { .. }, stop),
                ..,
            ] if end == dot => stop,
            [(_, Name { .. }, end), ..] => end,
            _ => return None,
        };
        let start = self.tokens[pipe + 1].0 as usize;
        Some(self.source[start..*end as usize].to_owned())
    }

    /// What the element around the one that holds this expression takes.
    fn outside(&self, at: usize) -> Option<&'static Term> {
        let open = self.around(at)?;
        match self.tokens[open].1 {
            Token::LeftSquare => self.outside(open),
            _ => {
                let outer = self.holder(open.checked_sub(3)?)?;
                self.module.part(outer.strip_prefix("html.")?)?.takes()
            }
        }
    }

    /// The equation around a token, from its name to its last token.
    fn equation(&self, at: usize) -> Option<Range<usize>> {
        let start = self.tokens[at].0;
        let lines = declarations(self.source, self.tokens);
        let line = lines
            .iter()
            .find(|line| line[0].0 <= start && start < line[line.len() - 1].2)?;
        self.place_of(line)
    }

    fn place_of(&self, line: &[Spanned]) -> Option<Range<usize>> {
        let first = self.tokens.iter().position(|t| t.0 == line[0].0)?;
        Some(first..first + line.len())
    }

    /// What a name stands for: the value that the equation gives to it, or each result of
    /// the equation with that name.
    fn meanings(&self, name: &str, at: usize) -> Vec<Range<usize>> {
        use Token::*;
        let is = |i: usize| matches!(&self.tokens[i].1, Name { name: own } if own == name);
        let rows = |range: Range<usize>| -> Vec<Range<usize>> {
            let ends = range
                .clone()
                .filter(|i| self.tokens[*i].1 == NewLine)
                .chain([range.end]);
            let mut start = range.start;
            let rows = ends.map(|end| std::mem::replace(&mut start, end + 1)..end);
            rows.filter(|row| row.start < row.end).collect()
        };
        if let Some(own) = self.equation(at) {
            let bound = rows(own.clone()).into_iter().skip(1).filter(|row| {
                row.start < at
                    && is(row.start)
                    && matches!(self.tokens.get(row.start + 1), Some((_, Equal, _)))
            });
            if let Some(row) = bound.last() {
                return vec![row.start + 2..row.end];
            }
            // Only the caller knows what a parameter stands for.
            let first = super::super::parameter_start(&self.tokens[own.clone()]);
            let mut header = own.skip(first).take_while(|i| self.tokens[*i].1 != Equal);
            if header.any(is) {
                return Vec::new();
            }
        }
        let lines = declarations(self.source, self.tokens);
        let own = lines
            .iter()
            .filter_map(|line| self.place_of(line))
            .find(|line| is(line.start));
        let Some(own) = own else {
            return Vec::new();
        };
        let result = |row: Range<usize>| {
            let mut depth = 0i32;
            let mark = row.clone().rev().find(|i| {
                match self.tokens[*i].1 {
                    RightParen | RightSquare | RightBrace => depth += 1,
                    LeftParen | LeftSquare | LeftBrace => depth -= 1,
                    _ => {}
                }
                depth == 0 && matches!(self.tokens[*i].1, RArrow | Equal)
            });
            let start = mark.map_or(row.start, |mark| mark + 1);
            (start < row.end).then_some(start..row.end)
        };
        rows(own).into_iter().filter_map(result).collect()
    }

    /// The first part of an expression that its place does not take.
    fn find(
        &self,
        own: Range<usize>,
        place: &Term,
        seen: &mut BTreeSet<String>,
    ) -> Option<Culprit> {
        use Token::*;
        if let Some((pipe, last)) = self.chain(&own) {
            // The part of a row is what its last stage gives, and not its first value.
            return match &self.tokens[pipe + 1..own.end] {
                [
                    before @ ..,
                    (_, Name { name: module }, _),
                    (_, Dot, _),
                    (_, Name { name }, _),
                ] if module == "html" => {
                    let last = match before {
                        [] => last,
                        _ => own.start..own.end - 3,
                    };
                    // The settings of a group come last, and its parts before them.
                    let alone =
                        |part: &super::Part| part.held() == part.inputs.len().checked_sub(1);
                    let last = self.module.part(name).is_some_and(alone).then_some(last);
                    self.element(name, last, place, seen)
                }
                _ => None,
            };
        }
        match &self.tokens[own.clone()] {
            [(_, LeftSquare, _), .., (_, RightSquare, _)] => {
                let elements = self.elements(own)?;
                elements
                    .into_iter()
                    .find_map(|one| self.find(one, place, seen))
            }
            [(_, DotDot, _), _, ..] => self.find(own.start + 1..own.end, place, seen),
            [
                (_, Name { name: module }, _),
                (_, Dot, _),
                (_, Name { name }, _),
                rest @ ..,
            ] if module == "html" => {
                let all = arguments(self.tokens, own.start + 3).filter(|_| !rest.is_empty());
                let held = self.module.part(name).and_then(super::Part::held);
                let last = held.zip(all).and_then(|(held, all)| all.get(held).cloned());
                self.element(name, last, place, seen)
            }
            [(_, Name { .. }, _), (_, LeftParen, _), ..]
                if let Some(one) = loops::elements(self.tokens, own.start) =>
            {
                self.find(one, place, seen)
            }
            [(_, Name { name }, _)] | [(_, Name { name }, _), (_, LeftParen, _), ..] => {
                if !seen.insert(name.to_string()) {
                    return None;
                }
                let meanings = self.meanings(name, own.start);
                let mut found = meanings
                    .into_iter()
                    .find_map(|one| self.find(one, place, seen))?;
                if found.holder.is_none() {
                    found.by = Some(name.to_string());
                }
                Some(found)
            }
            _ => None,
        }
    }

    /// The first part of an element that its place does not take, or the element itself.
    /// `last` is the value that holds its parts.
    fn element(
        &self,
        name: &str,
        last: Option<Range<usize>>,
        place: &Term,
        seen: &mut BTreeSet<String>,
    ) -> Option<Culprit> {
        let part = self.module.part(name)?;
        let stands = part.stands().filter(|stands| !stands.open())?;
        if !stands.fits(place) {
            return Some(Culprit {
                holder: None,
                around: None,
                place: place.clone(),
                child: format!("html.{name}"),
                by: None,
                gives: stands.clone(),
            });
        }
        let inner = part.takes()?.filled(stands, place);
        let mut found = self.find(last?, &inner, seen)?;
        if found.holder.is_none() {
            found.holder = Some(format!("html.{name}"));
            found.around = Some(place.clone());
        }
        Some(found)
    }

    /// The `|>` of a chain and the last value before it.
    fn chain(&self, own: &Range<usize>) -> Option<(usize, Range<usize>)> {
        use Token::*;
        let (mut depth, mut start) = (0i32, own.start);
        for i in own.clone() {
            match self.tokens[i].1 {
                LeftParen | LeftSquare | LeftBrace | LtLt => depth += 1,
                RightParen | RightSquare | RightBrace | GtGt => depth -= 1,
                Comma if depth == 0 => start = i + 1,
                Pipe if depth == 0 => return (start < i).then_some((i, start..i)),
                _ => {}
            }
        }
        None
    }

    /// Whether an expression is a part already, as far as the source shows.
    fn part(&self, own: &Range<usize>) -> bool {
        use Token::*;
        let known = |one: &Range<usize>| match &self.tokens[one.clone()] {
            [
                (_, Name { name: module }, _),
                (_, Dot, _),
                (_, Name { name }, _),
                ..,
            ] => {
                module == "html"
                    && self
                        .module
                        .part(name)
                        .is_some_and(|part| part.stands().is_some())
            }
            _ => false,
        };
        known(own)
            || matches!(&self.tokens[own.start].1, Name { name }
                if self.meanings(name, own.start).iter().any(known))
    }

    /// The elements of a list in the source.
    fn elements(&self, own: Range<usize>) -> Option<Vec<Range<usize>>> {
        use Token::*;
        if self.tokens[own.start].1 != LeftSquare {
            return None;
        }
        let (mut depth, mut start, mut found) = (0usize, own.start + 1, Vec::new());
        for i in own.clone() {
            match self.tokens[i].1 {
                LeftParen | LeftSquare | LeftBrace | LtLt => depth += 1,
                RightParen | RightSquare | RightBrace | GtGt => depth = depth.checked_sub(1)?,
                _ => {}
            }
            if depth == 0 && i + 1 < own.end {
                return None;
            }
            if depth == 0 || depth == 1 && self.tokens[i].1 == Comma {
                found.extend((start < i).then_some(start..i));
                start = i + 1;
            }
        }
        (depth == 0).then_some(found)
    }

    /// A name inside an equation that stands in two places. Its first use decides its type.
    fn shared(&self, own: Range<usize>) -> Option<String> {
        use Token::*;
        let all = self.equation(own.start)?;
        let listed = self.elements(own.clone()).unwrap_or_else(|| vec![own]);
        listed.into_iter().find_map(|one| {
            let [(_, Name { name }, _)] = &self.tokens[one] else {
                return None;
            };
            let same = |i: &usize| {
                let label = matches!(self.tokens.get(i + 1), Some((_, Colon, _)));
                !label && matches!(&self.tokens[*i].1, Name { name: own } if own == name)
            };
            // Its place in the header or before the `=`, and two uses.
            (all.clone().filter(same).count() > 2).then(|| name.to_string())
        })
    }
}

/// The first two places inside two types that do not fit.
fn apart<'a>(wants: &'a Term, gives: &'a Term) -> Option<(&'a Term, &'a Term)> {
    match (wants.place(), gives.place()) {
        (Some((place, false)), Some((stands, false))) => {
            (!place.fits(stands)).then_some((place, stands))
        }
        _ if wants.name != gives.name => None,
        _ => wants
            .args
            .iter()
            .zip(&gives.args)
            .find_map(|(wants, gives)| apart(wants, gives)),
    }
}

/// The corrected source, or the sentence with the repair. `own` is the refused expression,
/// and the two types are what its place wants and what it gives.
pub(in crate::equations) fn explain(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    own: Range<usize>,
    (wanted, given): (&str, &str),
) -> Option<Result<Diagnostic, String>> {
    let page = super::module();
    let name = &source[own.clone()];
    if given.starts_with("fn(") && name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return Some(Err(format!(
            "{name} needs its values here. Write them after it, as {name}(...)."
        )));
    }
    let (wants, gives) = (Term::read(wanted)?, Term::read(given)?);
    let at = own.start;
    let first = tokens.iter().position(|t| t.0 as usize == at)?;
    let reader = Reader {
        module: page,
        source,
        tokens,
    };
    // The compiler makes an address of a page and of a text, and only of an argument.
    if let ("Page", "String") | ("String", "Page") = (wants.name.as_str(), gives.name.as_str()) {
        return Some(Err(format!(
            "Expected {} and found {}. If both are addresses, write the link in each row: a page or a text becomes an address only as an argument.",
            wants.name, gives.name
        )));
    }
    if let ([to], [from]) = (&wants.args[..], &gives.args[..])
        && wants.name == "List"
        && gives.name == "List"
        && to.name == "Url"
        && ["Page", "String"].contains(&from.name.as_str())
    {
        return Some(Err(format!(
            "Expected a list of addresses and found a List({0}). Write the type of the parameter that takes it, as in items all List({0}).",
            from.name
        )));
    }
    let last = tokens.iter().position(|t| t.2 as usize == own.end)?;
    let range = first..last + 1;
    let text = page.text()?;
    let say = |text: String| Some(Err(text));
    // Each of these becomes a part.
    let written = |why: String, strings: Vec<(Range<usize>, String)>, alone: bool| {
        let change = strings.into_iter().map(|(one, string)| {
            // A text by itself needs nothing around it.
            let to = match alone {
                true => string,
                false => format!("html.{}({string})", text.name),
            };
            (
                tokens[one.start].0 as usize..tokens[one.end - 1].2 as usize,
                to,
            )
        });
        respelled("T001", module, source, at, why, change.collect())
    };
    // The list behind a spread, of which every String becomes a part.
    let mapped = |list: Range<usize>| {
        let place = range_of(tokens, &list);
        let list = reader.text(&list);
        let why = format!(
            "A String goes in as {}, and {list} is a list of them.",
            text.call()
        );
        let to = format!("map({list}, html.{})", text.name);
        let change = vec![(place, to)];
        Some(Ok(
            respelled("T001", module, source, at, why, change).likely()
        ))
    };
    let spread = |one: &Range<usize>| tokens[one.start].1 == Token::DotDot;
    let listing = || {
        let open = reader
            .around(first)
            .filter(|open| tokens[*open].1 == Token::LeftSquare)?;
        let ends = (open + 1..tokens.len()).filter(|end| tokens[*end].1 == Token::RightSquare);
        ends.map(|end| open..end + 1)
            .find(|list| reader.elements(list.clone()).is_some())
    };
    // A list among the elements of another one.
    let dots = |one: &Range<usize>| {
        let start = tokens[one.start].0 as usize;
        (start..start, "..".to_owned())
    };
    // One of them where a list of them goes.
    let bracketed = |why: String| {
        let change = vec![(
            range_of(tokens, &range),
            format!("[{}]", reader.text(&range)),
        )];
        Some(Ok(
            respelled("T001", module, source, at, why, change).known()
        ))
    };
    let goes_in = format!("a String goes in as {}", text.call());

    let Some((place, listed)) = wants.place().filter(|(place, _)| page.has(place)) else {
        // `["a", html.br]`: the first element has made it a list of Strings.
        if let (true, Some((place, false))) = (wants.name == "String", gives.place())
            && (place.open() || page.has(place))
            && let Some(list) = listing()
        {
            let all = reader.elements(list)?.into_iter();
            let mut before: Vec<_> = all.take_while(|one| one.start < first).collect();
            // What stands behind a spread has a type of its own until both meet.
            let own = before.iter().rposition(spread).map_or(0, |i| i + 1);
            if own > 0 && own == before.len() {
                return mapped(before[own - 1].start + 1..before[own - 1].end);
            }
            let why = format!("This list holds parts of a page, and {goes_in}.");
            let own = before.split_off(own).into_iter();
            let own = own.map(|one| (one.clone(), reader.text(&one).to_owned()));
            return Some(Ok(written(why, own.collect(), false).likely()));
        }
        let ty = match (wants.name.as_str(), wants.args.first()) {
            ("List", Some(inner)) => inner,
            _ => &wants,
        };
        let name = &ty.name;
        if name == "Asked" && gives.name == "Page" {
            let own = reader.text(&range);
            return say(format!(
                "{own} is a page, and a button asks an act. Write a link, as html.a({own}, [...])."
            ));
        }
        if matches!(name.as_str(), "Asked" | "Target") && gives.name == "Act" {
            return say("Nothing says yet what an act does here. Fill the contract of the module with the type Act, as aivk form acts/asks done=site.done say=site.say.".into());
        }
        let Some((sure, tried)) = page.made(ty) else {
            // Two parts inside a larger type, or a part where any other value goes.
            if let Some((place, stands)) = apart(&wants, &gives) {
                return say(page.repair("This place", None, place, "what stands here", stands));
            }
            // `html.nav(html.text("Contents"), [...])`: only the String is wanted. Elsewhere,
            // as in print(html.text(name)), somebody may want the HTML of the part.
            if wants.name == "String"
                && reader
                    .holder(first)
                    .is_some_and(|holder| holder.starts_with("html."))
                && let [
                    (_, Token::Name { name: from }, _),
                    (_, Token::Dot, _),
                    (_, Token::Name { name: made }, _),
                    ..,
                ] = &tokens[range.clone()]
                && from == "html"
                && *made == text.name
                && let Some([one]) = arguments(tokens, first + 3).as_deref()
                && one.end + 1 == range.end
            {
                let why =
                    format!("This place takes a String, and html.{made} makes a part of one.");
                let change = vec![(range_of(tokens, &range), reader.text(one).to_owned())];
                return Some(Ok(
                    respelled("T001", module, source, at, why, change).known()
                ));
            }
            let (wants_part, gives_part) = (super::mentioned(wanted), super::mentioned(given));
            if !wants_part && !gives_part && gives.place().is_none() {
                return None;
            }
            let given = match gives.place() {
                Some((_, false)) => "a part of a page".to_owned(),
                Some((_, true)) => "a list of parts".to_owned(),
                None => plainly(given),
            };
            let wanted = plainly(wanted);
            // What a person hears is a text too, and nobody means it here.
            let whole = page.parts.iter().filter(|part| {
                part.gives == wants && !part.inputs.is_empty() && part.name != "heard"
            });
            let whole =
                whole.map(|part| format!(" {} gives {name}, for a whole page.", part.call()));
            let whole: Vec<_> = whole.filter(|_| gives.place().is_some()).collect();
            return say(format!(
                "Expected {wanted} and found {given}.{}",
                whole.concat()
            ));
        };
        if wants.name == "List" && gives == *ty {
            return bracketed(format!("This place takes a list of {name}."));
        }
        if gives.name == "Result" && gives.args.first() == Some(ty) {
            return say(format!(
                "Expected {name} and found a Result with one. Match it with case, Ok(x) and Error(_)."
            ));
        }
        let what = match gives.place().is_some() {
            true => "a part of a page",
            false => gives.name.as_str(),
        };
        let tried = match tried.is_empty() {
            true => String::new(),
            false => format!(" For a String from data, {tried} gives a Result."),
        };
        return say(format!(
            "Expected {} and found {what}. Write {sure}.{tried}",
            SILENT
                .iter()
                .find(|(own, _)| own == name)
                .map_or(name.as_str(), |(_, words)| words)
        ));
    };

    let holder = reader.holder(first);
    let name = holder.clone().unwrap_or_else(|| "This place".into());
    let shown = Some(reader.text(&range)).filter(|text| text.len() <= 40);
    let inner = match (listed, gives.name.as_str(), gives.args.as_slice()) {
        (true, "List", [inner]) => inner,
        _ => &gives,
    };
    if matches!(inner.name.as_str(), "String" | "Int") {
        if !text.stands()?.fits(place) {
            let why = page.repair(
                &name,
                None,
                place,
                &format!("html.{}", text.name),
                text.stands()?,
            );
            return say(format!("{}. {why}", capital(&goes_in)));
        }
        let bare = *inner == gives;
        let all = if bare {
            Some(vec![range.clone()])
        } else {
            reader.elements(range.clone())
        };
        // A list behind a spread keeps its own type, and the elements beside it become parts.
        let all = all.unwrap_or_default();
        let strings = all
            .iter()
            .filter(|one| !spread(one) && !reader.part(one))
            .cloned();
        let strings: Vec<_> = strings.collect();
        if strings.is_empty() {
            let behind = all.iter().find(|one| spread(one));
            let behind = behind.map(|one| one.start + 1..one.end).or_else(|| {
                let dots = tokens[first.checked_sub(1)?].1 == Token::DotDot;
                dots.then(|| range.clone())
            });
            if let Some(list) = behind.filter(|_| inner.name == "String") {
                return mapped(list);
            }
            let write = match inner.name.as_str() {
                "String" => format!("map({}, html.{})", shown.unwrap_or("xs"), text.name),
                _ => format!("map(xs, f) with an equation f that gives {}", text.call()),
            };
            return say(format!(
                "{name} takes parts, and this is a list of {} values. Write {write}.",
                inner.name
            ));
        }
        let alone = strings.len() == 1;
        // The call that goes around a text takes the place of its parentheses.
        let ungrouped = |one: &Range<usize>| match arguments(tokens, one.start).as_deref() {
            Some([own]) if tokens[one.start].1 == Token::LeftParen && own.end + 1 == one.end => {
                own.clone()
            }
            _ => one.clone(),
        };
        // An Int needs its digits. Only a number and a name have one way to write them.
        let string = |one: &Range<usize>| {
            let one = ungrouped(one);
            match &tokens[one.clone()] {
                [(_, Token::String { .. }, _)] => Some((true, reader.text(&one).to_owned())),
                [(_, Token::Int { .. }, _)] => Some((true, format!("\"{}\"", reader.text(&one)))),
                [(_, Token::Name { name }, _)] if inner.name == "Int" => {
                    alone.then(|| (false, format!("f\"${name}:d\"")))
                }
                _ if inner.name == "Int" => None,
                _ => Some((false, reader.text(&one).to_owned())),
            }
        };
        let found: Option<Vec<_>> = strings.iter().map(string).collect();
        let why = format!("{name} takes parts, and {goes_in}.");
        let Some(found) = found else {
            return say(format!(
                "{why} Turn the Int into a String first, as in f\"$n:d\"."
            ));
        };
        let certain = found.iter().all(|(certain, _)| *certain);
        let found = found.into_iter().map(|(_, string)| string);
        // `.."a"` is one text and no list of them, so the dots go.
        let dots = first.checked_sub(1).map(|i| &tokens[i]);
        let dots = dots.filter(|dots| listed && bare && dots.1 == Token::DotDot);
        let found = strings.into_iter().zip(found);
        let done = match dots {
            Some((start, _, end)) => {
                let part = found.map(|(one, string)| {
                    let to = format!("html.{}({string})", text.name);
                    (range_of(tokens, &one), to)
                });
                let gone = (*start as usize..*end as usize, String::new());
                let change = part.chain([gone]).collect();
                respelled("T001", module, source, at, why, change)
            }
            // `["a"]` is one text, and no list goes around it.
            None if listed && !bare && all.len() == 1 => {
                let change = found.map(|(_, string)| (range_of(tokens, &range), string));
                let done = respelled("T001", module, source, at, why, change.collect());
                done.reasoned(&Why::fixed(alone::WHY))
            }
            None => written(why, found.collect(), listed && bare),
        };
        return Some(Ok(if certain { done.known() } else { done.likely() }));
    }
    if inner.name == "List" && *inner != gives {
        let all = reader.elements(range.clone()).unwrap_or_default();
        if let Some(one) = all.first().filter(|one| !spread(one)) {
            let list = reader.text(one);
            let why = format!("{name} takes one list, and {list} is a list already.");
            let change = match all.len() {
                1 => (range_of(tokens, &range), list.to_owned()),
                _ => dots(one),
            };
            return Some(Ok(
                respelled("T001", module, source, at, why, vec![change]).known()
            ));
        }
        return say(format!(
            "{name} takes one list, and this one holds lists. Give the parts in one list."
        ));
    }
    let Some((stands, many)) = gives.place() else {
        if inner.open() {
            return say(format!(
                "{name} takes parts, and the header says that this can be of any type. Take the type out of the header, and read the value with case."
            ));
        }
        if inner.name == "Result" {
            return say(format!(
                "{name} takes parts, and this is a Result. Match it with case, Ok(x) and Error(_)."
            ));
        }
        if inner.name == "Choice" {
            // Each option that stands here in the source is a choice.
            let options = range.clone().filter(|i| {
                matches!(tokens.get(*i..i + 3), Some([(_, Token::Name { name: from }, _), (_, Token::Dot, _), (_, Token::Name { name }, _)])
                    if from == "html" && name == "option")
            });
            let change = |i: usize| {
                (
                    tokens[i + 2].0 as usize..tokens[i + 2].2 as usize,
                    "choice".to_owned(),
                )
            };
            let change: Vec<_> = options.map(change).collect();
            let why = format!(
                "html.option is a row of html.select, and {name} takes html.choice(value, \"...\")."
            );
            return match change.is_empty() {
                true => say(why),
                false => Some(Ok(
                    respelled("T001", module, source, at, why, change).known()
                )),
            };
        }
        let start = format!("{name} takes parts, and this is of type {}.", inner.name);
        return say(match page.goes(inner) {
            Some(place) => format!("{start} It goes in {place}."),
            None => format!("{start} Turn it into a String for {}.", text.call()),
        });
    };
    if listed && !many {
        if let Some((from, Token::DotDot, to)) = first.checked_sub(1).map(|i| &tokens[i]) {
            let why = format!("{} is one part and no list.", shown.unwrap_or("This"));
            let dots = (*from as usize..*to as usize, String::new());
            return Some(Ok(
                respelled("T001", module, source, at, why, vec![dots]).known()
            ));
        }
        return bracketed(format!("{name} takes a list."));
    }
    if many && !listed {
        let shown = shown.unwrap_or("this");
        let listed = listing().and_then(|list| reader.elements(list));
        if listed.is_some_and(|all| all.contains(&range)) {
            let why = format!("{name} takes one list, and {shown} is a list already.");
            let change = vec![dots(&range)];
            return Some(Ok(
                respelled("T001", module, source, at, why, change).known()
            ));
        }
        return say(format!(
            "{name} takes one part, and {shown} is a list of parts."
        ));
    }
    // The part before this one can be the one that does not fit.
    let around = match listed {
        true => range.clone(),
        false => listing()
            .filter(|_| holder.is_some())
            .unwrap_or_else(|| range.clone()),
    };
    // What the element takes, and not what its first part has made of the list.
    let own = holder
        .as_deref()
        .and_then(|name| page.part(name.strip_prefix("html.")?)?.takes());
    for place in [Some(place), own].into_iter().flatten() {
        if let Some(found) = reader.find(around.clone(), place, &mut BTreeSet::new()) {
            let holder = found.holder.unwrap_or_else(|| name.clone());
            let around = found.around.as_ref().or_else(|| reader.outside(first));
            let why = page.repair(&holder, around, &found.place, &found.child, &found.gives);
            let by = found.by.map(|by| format!(" {by} gives {}.", found.child));
            return say(why + &by.unwrap_or_default());
        }
    }
    if let Some(shared) = reader.shared(around) {
        return say(format!(
            "{shared} stands in two kinds of place, and a name inside an equation is good for one. Make {shared} an equation of its own, or write its value in both places."
        ));
    }
    // The one part of a list says more than the list.
    let one = reader.elements(range.clone()).filter(|all| all.len() == 1);
    let one = one
        .map(|all| reader.text(&all[0]))
        .filter(|text| text.len() <= 40);
    let shown = one
        .or(shown)
        .map_or_else(|| "what stands here".to_owned(), str::to_owned);
    say(page.repair(&name, None, place, &shown, stands))
}

/// The place of these tokens in the source.
fn range_of(tokens: &[Spanned], range: &Range<usize>) -> Range<usize> {
    tokens[range.start].0 as usize..tokens[range.end - 1].2 as usize
}

/// A type of a part with another number of parameters than it has. An author sees only one
/// of the two, and never has to write either.
pub(in crate::equations) fn header(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
) -> Option<Result<Diagnostic, String>> {
    use Token::*;
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let named = tokens[place..]
        .iter()
        .take(3)
        .any(|t| matches!(&t.1, UpName { name } if name == "Node"));
    let page = super::module();
    let reader = Reader {
        module: page,
        source,
        tokens,
    };
    let own = reader.equation(place).filter(|_| named)?;
    let end = own.clone().find(|i| tokens[*i].1 == Equal);
    let end = end.filter(|end| matches!(tokens[own.start].1, Name { .. }) && place < *end);
    let Some(end) = end else {
        return Some(Err("A type that holds a part takes the type of the part as a variable, as in Card(part) = Card(title String, body List(part)). Read its fields with case.".into()));
    };
    let mut depth = 0usize;
    let mut parameters = Vec::new();
    for i in own.start + super::super::parameter_start(&tokens[own.clone()])..end {
        match &tokens[i].1 {
            LeftParen => depth += 1,
            RightParen => depth = depth.saturating_sub(1),
            // The module of a type is no parameter.
            Name { .. } if depth == 0 && tokens[i + 1].1 != Dot => parameters.push(i),
            _ => {}
        }
    }
    let own = parameters.iter().rposition(|i| *i < place)?;
    let last = parameters.get(own + 1).map_or(end, |next| *next) - 1;
    let range = tokens[parameters[own]].2 as usize..tokens[last].2 as usize;
    let why = "Aiv works out the type of a part, so a header does not write it.";
    Some(Ok(respelled(
        "T001",
        module,
        source,
        at,
        why,
        vec![(range, "".into())],
    )
    .known()))
}

/// A stage of a chain that takes parts, or gets one. `input` is what stands before the pipe,
/// if this is the first stage.
pub(in crate::equations) fn stage(
    source: &str,
    tokens: &[Spanned],
    input: Option<Range<usize>>,
    name: &str,
    takes: &str,
    gets: &str,
) -> Option<String> {
    let page = module();
    let (takes, gets) = (Term::read(takes)?, Term::read(gets)?);
    let known = |term: &Term| {
        let place = term
            .place()
            .filter(|(place, _)| place.open() || page.has(place));
        place.map(|(place, listed)| (place.clone(), listed))
    };
    let text = page.text()?;
    Some(match (known(&takes), known(&gets)) {
        (None, None) => return None,
        (Some((place, _)), Some((stands, _))) => {
            let reader = Reader {
                module: page,
                source,
                tokens,
            };
            let found = input.and_then(|own| reader.find(own, &place, &mut BTreeSet::new()));
            match found {
                Some(found) => {
                    let holder = found.holder.as_deref().unwrap_or(name);
                    let around = found.around.as_ref();
                    let why = page.repair(holder, around, &found.place, &found.child, &found.gives);
                    let by = found.by.map(|by| format!(" {by} gives {}.", found.child));
                    why + &by.unwrap_or_default()
                }
                None => page.repair(name, None, &place, "what the chain gives it", &stands),
            }
        }
        // A text goes in by itself wherever it can stand.
        (Some((place, _)), None) if gets.name == "String" => {
            let part = format!("html.{}", text.name);
            page.repair(name, None, &place, &part, text.stands()?)
        }
        (Some(_), None) => format!("{name} takes parts, and the chain gives it {}.", gets.name),
        (None, Some(_)) => {
            let made = page.made(&takes).map(|(sure, _)| format!(" Write {sure}."));
            let made = made.unwrap_or_default();
            format!(
                "{name} takes {}, and the chain gives it a part of a page.{made}",
                takes.name
            )
        }
    })
}

/// `html.p(html.strong("a"), more)`: several parts in place of the list that comes last.
pub(in crate::equations) fn several(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
) -> Option<Diagnostic> {
    use Token::*;
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let [
        (_, Name { name: from }, _),
        (_, Dot, _),
        (_, Name { name }, _),
        ..,
    ] = &tokens[place..]
    else {
        return None;
    };
    let part = super::module().part(name).filter(|_| from == "html")?;
    part.held().filter(|held| held + 1 == part.inputs.len())?;
    let given = arguments(tokens, place + 3)?;
    if given.len() <= part.inputs.len() {
        return None;
    }
    let more = &given[part.inputs.len() - 1..];
    // A text could be a class or a name that a person hears, and a list has its brackets.
    let clear = |one: &Range<usize>| !matches!(tokens[one.start].1, String { .. } | LeftSquare);
    if !more.iter().all(clear) {
        return None;
    }
    let start = tokens[more.first()?.start].0 as usize;
    let end = tokens[more.last()?.end - 1].2 as usize;
    let why = format!("{} takes its parts in one list.", part.call());
    let change = vec![(start..start, "[".to_owned()), (end..end, "]".to_owned())];
    Some(respelled("T001", module, source, at, why, change).known())
}

/// A call of the module with another number of values.
pub(in crate::equations) fn arity(tokens: &[Spanned], at: usize) -> Option<String> {
    use Token::*;
    let place = tokens.iter().position(|t| t.0 as usize == at)?;
    let [
        (_, Name { name: from }, _),
        (_, Dot, _),
        (_, Name { name }, _),
        ..,
    ] = &tokens[place..]
    else {
        return None;
    };
    let page = module();
    let part = page.part(name).filter(|_| from == "html")?;
    let given = arguments(tokens, place + 3).map_or(0, |all| all.len());
    let made = part.inputs.iter().filter_map(|(name, ty)| {
        let write = match name.as_str() {
            "label" => "the name that a person hears for it, such as \"Contents\"".to_owned(),
            _ => page.made(ty)?.0,
        };
        Some(format!(" For {name} write {write}."))
    });
    let made: Vec<_> = made.collect();
    if name == "hint" && given == 2 {
        return Some("html.hint takes only the words, in the settings of a control. html.hint_for(title, [...]) says where they show.".into());
    }
    let list = match part.takes().is_some() && given > part.inputs.len() {
        true => " Several parts stand in one list, as [html.class(\"a\"), html.text(\"b\")].",
        false => "",
    };
    let count = match part.inputs.len() {
        1 => "1 value".to_owned(),
        count => format!("{count} values"),
    };
    Some(format!(
        "{} takes {count}, and this call has {given}.{list}{}",
        part.call(),
        made.concat()
    ))
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
