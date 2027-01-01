//! The list forms, as in `map(tasks, row(user))`. The last argument names
//! an equation and gives its further values, as a stage of a chain does. This pass writes
//! what the checker of the core reads: a call of [`crate::loops`] with a function that calls
//! the equation. No other place takes the name of a function.
use super::{
    Diagnostic, Spanned, Token, chain,
    names::arguments,
    words::{Change, respelled},
};
use crate::loops::{ELEMENT, FORMS, MODULE, POSITION, RESULT};
use std::{collections::BTreeSet, ops::Range};

/// Whether the call at `i` is a form.
pub(super) fn is_form(tokens: &[Spanned], i: usize) -> bool {
    use Token::*;
    let before = i.checked_sub(1).map(|i| &tokens[i].1);
    matches!(tokens.get(i..i + 2), Some([(_, Name { name }, end), (at, LeftParen, _)])
        if end == at && FORMS.contains(&name.as_str()))
        && !matches!(before, Some(Dot | At | Let))
}

/// Whether the name at `i` is the one of a form that is called, whatever stands before it.
pub(super) fn called_as(tokens: &[Spanned], i: usize) -> bool {
    tokens.get(i..).is_some_and(|rest| is_form(rest, 0))
}

/// How many arguments a form takes, with its list.
pub(super) fn count(form: &str) -> usize {
    2 + usize::from(form == "fold")
}

fn word(token: &Spanned) -> &str {
    match &token.1 {
        Token::Name { name } | Token::UpName { name } => name,
        _ => "",
    }
}

/// How a form is written.
fn written(form: &str) -> &'static str {
    match form {
        "fold" => "fold(xs, 0, f)",
        "filter" => "filter(xs, f)",
        "all" => "all(xs, f)",
        "any" => "any(xs, f)",
        "find" => "find(xs, f)",
        _ => "map(xs, f)",
    }
}

pub(super) fn stage_of(form: &str) -> String {
    match form {
        "fold" => "fold(0, f)".to_owned(),
        _ => format!("{form}(f)"),
    }
}

/// The name of an equation or a constructor, and its further values.
pub(super) struct Named {
    pub name: Range<usize>,
    pub values: Vec<Range<usize>>,
}

pub(super) fn named(tokens: &[Spanned], own: Range<usize>) -> Option<Named> {
    use Token::*;
    let name = match &tokens[own.clone()] {
        [
            (_, Name { .. }, _),
            (_, Dot, _),
            (_, Name { .. } | UpName { .. }, _),
            ..,
        ] => 3,
        [(_, Name { .. } | UpName { .. }, _), ..] => 1,
        _ => return None,
    };
    let open = own.start + name;
    let values = match open == own.end {
        true => vec![],
        false => {
            let found = arguments(tokens, open)?;
            // f() has no values, and the call has to end where the argument does.
            (!found.is_empty() && found.last()?.end + 1 == own.end).then_some(found)?
        }
    };
    Some(Named {
        name: own.start..open,
        values,
    })
}

/// The name of a call that covers all of these tokens, and its arguments.
pub(super) fn parts(tokens: &[Spanned]) -> Option<(&[Spanned], Vec<&[Spanned]>)> {
    let own = named(tokens, 0..tokens.len())?;
    let values = own.values.into_iter().map(|value| &tokens[value]);
    Some((&tokens[own.name], values.collect()))
}

/// Whether a stage of a chain can hold this as the function of a form.
pub(super) fn simple(tokens: &[Spanned]) -> bool {
    named(tokens, 0..tokens.len()).is_some_and(|own| {
        let mut values = own.values.iter().map(|value| &tokens[value.clone()]);
        values.all(|value| {
            // The lowering takes a _ for the element away.
            matches!(
                value,
                [(_, Token::Hash | Token::Todo | Token::DiscardName { .. }, _)]
            ) || chain::simple_arguments(value, false)
                || own.name.len() == 1 && is_form(tokens, 0) && simple(value)
        })
    })
}

/// `f` in `map(xs, fn(x) { f(x, y) })`, `x => f(x, y)` or `x -> f(x, y)`: the parameters and
/// the body.
fn anonymous(tokens: &[Spanned]) -> Option<(Vec<&Spanned>, &[Spanned])> {
    use Token::*;
    let (header, body) = match tokens {
        [(_, Fn, _), (_, LeftParen, _), ..] => {
            let close = tokens.iter().position(|t| t.1 == RightParen)?;
            let [(_, LeftBrace, _), body @ .., (_, RightBrace, _)] = &tokens[close + 1..] else {
                return None;
            };
            (&tokens[2..close], body)
        }
        _ => {
            let arrow = tokens.iter().position(|t| matches!(t.1, RArrow | Equal))?;
            let after = match &tokens[arrow..] {
                [(_, RArrow, _), ..] => 1,
                [(_, Equal, end), (at, Greater, _), ..] if end == at => 2,
                _ => return None,
            };
            let header = match &tokens[..arrow] {
                [(_, LeftParen, _), header @ .., (_, RightParen, _)] => header,
                header => header,
            };
            (header, &tokens[arrow + after..])
        }
    };
    let names = header.iter().filter(|t| t.1 != Comma);
    let names: Vec<_> = names.collect();
    let plain = !names.is_empty()
        && names
            .iter()
            .all(|t| matches!(t.1, Name { .. } | DiscardName { .. }));
    plain.then_some((names, body))
}

/// A bare reference to one of these may be a call. At this stage the
/// compiler has not yet inferred effects or supplied missing ().
pub(super) fn nullary<'a>(lines: &[&'a [Spanned]]) -> BTreeSet<&'a str> {
    use Token::*;
    lines
        .iter()
        .filter_map(|line| match line {
            [(_, Name { name }, _), ..]
                if matches!(line.get(super::parameter_start(line)), Some((_, Equal, _))) =>
            {
                Some(name.as_str())
            }
            _ => None,
        })
        .collect()
}

/// A further argument moves out of the repeated call. Even a computation
/// without effects can fail, and the list can be empty.
pub(super) fn fixed(tokens: &[Spanned], local: impl Fn(&str) -> bool) -> bool {
    use Token::*;
    match tokens {
        [(_, Name { name }, _)] => local(name),
        [(_, Int { .. } | Float { .. } | String { .. } | UpName { .. }, _)] => true,
        _ => false,
    }
}

/// The function of a form in place of an anonymous one that only calls it. `first` counts
/// the values that the form gives before the position.
fn direct(
    source: &str,
    tokens: &[Spanned],
    first: usize,
    local: impl Fn(&str) -> bool,
) -> Option<String> {
    let (parameters, body) = anonymous(tokens)?;
    let own = named(body, 0..body.len())?;
    // The form supplies its arguments and, optionally, the position.
    // Removing the parameters must not resolve a different callee.
    if !(first..=first + 1).contains(&parameters.len()) {
        return None;
    }
    let distinct = parameters.iter().enumerate().all(|(i, parameter)| {
        parameter.1 != body[own.name.start].1
            && parameters[..i].iter().all(|other| other.1 != parameter.1)
    });
    if !distinct {
        return None;
    }
    let text =
        |tokens: &[Spanned]| &source[tokens[0].0 as usize..tokens[tokens.len() - 1].2 as usize];
    let (given, more) = own.values.split_at_checked(first)?;
    let same = |(value, parameter): (&Range<usize>, &&Spanned)| {
        body[value.clone()].len() == 1 && body[value.start].1 == parameter.1
    };
    given.iter().zip(&parameters).all(same).then_some(())?;
    let mut values = Vec::new();
    for value in more {
        let value = &body[value.clone()];
        let uses = |t: &Spanned| parameters.iter().any(|own| own.1 == t.1);
        match value {
            [only] if parameters.get(first).is_some_and(|own| own.1 == only.1) => values.push("#"),
            value if !value.iter().any(uses) && fixed(value, &local) => values.push(text(value)),
            _ => return None,
        }
    }
    let name = text(&body[own.name]);
    Some(match values.is_empty() {
        true => name.to_owned(),
        false => format!("{name}({})", values.join(", ")),
    })
}

const NAME: &str = "A function is no value. Write an equation and name it here";

/// An anonymous function in a form. The parser of the core would refuse its braces or its
/// arrow without saying what to write.
pub(super) fn unnamed(module: &str, source: &str, tokens: &[Spanned]) -> Option<Diagnostic> {
    let mut changes: Vec<Change> = Vec::new();
    let mut first = None;
    let mut globals = None;
    for i in (0..tokens.len()).filter(|i| is_form(tokens, *i)) {
        let Some(last) = arguments(tokens, i + 1).and_then(|found| found.last().cloned()) else {
            continue;
        };
        // A lambda with two parameters and no parentheses has a comma, so take it whole.
        let own = &tokens[last.clone()];
        if anonymous(own).is_none() {
            continue;
        }
        let at = own[0].0 as usize;
        let given = 1 + usize::from(word(&tokens[i]) == "fold");
        let globals = globals.get_or_insert_with(|| nullary(&super::declarations(source, tokens)));
        let local = |name: &str| !globals.contains(name);
        match direct(source, own, given, local) {
            Some(text) => changes.push((at..own[own.len() - 1].2 as usize, text)),
            None => {
                let form = written(word(&tokens[i]));
                let more = form.replace("f)", "f(y))");
                let why = format!(
                    "{NAME}, as in {form}, or {more} with a further value. Further values are computed once, even for an empty list. Put work for each element inside the named equation."
                );
                return Some(Diagnostic::at("P007", module, at as u32, why));
            }
        }
        first = first.or(Some(at));
    }
    let first = first?;
    let form = tokens
        .iter()
        .rfind(|t| (t.0 as usize) < first && FORMS.contains(&word(t)));
    let form = form.map_or("map", word);
    let why = format!(
        "{form} takes the name of a function and gives it the element first. Further values follow the name."
    );
    Some(respelled("P007", module, source, first, why, changes).known())
}

/// The first list that goes on after a spread, as in `[..xs, x]`. In a pattern the parser of
/// the core refuses it.
fn joined(tokens: &[Spanned]) -> Option<u32> {
    let lists = (0..tokens.len()).filter(|i| tokens[*i].1 == Token::LeftSquare);
    let mut spreads = lists.filter_map(|i| {
        let (elements, _) = super::foreign::elements(tokens, i)?;
        let (_, before) = elements.split_last()?;
        let spread = |one: &&Range<usize>| tokens[one.start].1 == Token::DotDot;
        Some(tokens[before.iter().find(spread)?.start].0)
    });
    spreads.next()
}

/// Write every form as a call of the loops. The place tells where the source first needs them,
/// for a form or for a list that goes on after a spread.
pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
) -> Result<(Vec<Spanned>, Option<u32>), Diagnostic> {
    let first = (0..tokens.len()).find(|i| is_form(&tokens, *i));
    let Some(first) = first else {
        let place = joined(&tokens);
        return Ok((tokens, place));
    };
    let mut out = Vec::with_capacity(tokens.len() + 16);
    Lower {
        module,
        source,
        tokens: &tokens,
    }
    .copy(0..tokens.len(), &mut out)?;
    Ok((out, Some(tokens[first].0)))
}

struct Lower<'a> {
    module: &'a str,
    source: &'a str,
    tokens: &'a [Spanned],
}

impl Lower<'_> {
    fn error(&self, at: u32, why: impl Into<String>) -> Diagnostic {
        Diagnostic::at("P003", self.module, at, why.into())
    }

    fn copy(&self, range: Range<usize>, out: &mut Vec<Spanned>) -> Result<(), Diagnostic> {
        let mut i = range.start;
        while i < range.end {
            i = match is_form(self.tokens, i) {
                true => self.form(i, None, out)?,
                false => {
                    out.push(self.tokens[i].clone());
                    i + 1
                }
            };
        }
        Ok(())
    }

    /// Write the form at `i` and give back the place after it. `inside` holds what a form
    /// around this one gives to it.
    fn form(
        &self,
        i: usize,
        inside: Option<&[Spanned]>,
        out: &mut Vec<Spanned>,
    ) -> Result<usize, Diagnostic> {
        use Token::*;
        let (at, _, end) = self.tokens[i];
        let form = word(&self.tokens[i]);
        let form = FORMS.into_iter().find(|own| *own == form).expect("a form");
        let Some(found) = arguments(self.tokens, i + 1) else {
            return Err(self.error(at, "Expected a closing delimiter."));
        };
        let close = match found.last() {
            Some(last) => last.end,
            None => i + 2,
        };
        let before = i.checked_sub(1).map(|i| &self.tokens[i].1);
        // A stage and a form around this one give the list.
        let given = match inside {
            Some(inside) => inside.iter().filter(|t| t.1 != Comma).count(),
            None => usize::from(before == Some(&Pipe)),
        };
        if found.len() + given != count(form) {
            return Err(self.error(at, self.takes(form, &found, given > 0)));
        }
        let name = |text: &str| (at, Name { name: text.into() }, at);
        out.extend([
            name(MODULE.rsplit('/').next().unwrap_or_default()),
            (at, Dot, at),
            self.tokens[i].clone(),
            self.tokens[i + 1].clone(),
        ]);
        if let Some(inside) = inside {
            out.extend_from_slice(inside);
            out.push((end, Comma, end));
        }
        let (own, values) = found.split_last().expect("a form has arguments");
        for value in values {
            self.copy(value.clone(), out)?;
            out.push(self.tokens[value.end].clone());
        }
        self.function(form, own.clone(), out)?;
        out.push(self.tokens[close].clone());
        Ok(close + 1)
    }

    /// `row(user)` becomes a function that gives the element to `row` before `user`.
    fn function(
        &self,
        form: &str,
        own: Range<usize>,
        out: &mut Vec<Spanned>,
    ) -> Result<(), Diagnostic> {
        use Token::*;
        let (at, end) = (self.tokens[own.start].0, self.tokens[own.end - 1].2);
        // The hole says which function is missing.
        if matches!(self.tokens[own.clone()], [(_, Todo, _)]) {
            out.push(self.tokens[own.start].clone());
            return Ok(());
        }
        let found = named(self.tokens, own.clone());
        let Some(function) = found else {
            return Err(self.error(at, self.nameless(form, &self.tokens[own])));
        };
        let given: &[&str] = match form {
            "fold" => &[RESULT, ELEMENT],
            _ => &[ELEMENT],
        };
        let name = |text: &str, at: u32| (at, Name { name: text.into() }, at);
        out.extend([(at, Fn, at), (at, LeftParen, at)]);
        // Later passes tell two names apart by their places. The shortest function, `f)`, has
        // three, and no source binds a name there.
        for (own, place) in given.iter().zip(at..) {
            out.extend([name(own, place), (place, Comma, place)]);
        }
        let last = at + given.len() as u32;
        out.extend([
            name(POSITION, last),
            (at, RightParen, at),
            (at, LeftBrace, at),
        ]);
        let after = self.tokens[function.name.end - 1].2;
        let mut inside = Vec::new();
        for own in given {
            if !inside.is_empty() {
                inside.push((after, Comma, after));
            }
            inside.push(name(own, after));
        }
        if function.name.len() == 1 && is_form(self.tokens, function.name.start) {
            // map(rows, map(cell)) goes through each row in turn.
            self.form(function.name.start, Some(&inside), out)?;
            out.push((end, RightBrace, end));
            return Ok(());
        }
        out.extend_from_slice(&self.tokens[function.name.clone()]);
        out.push((after, LeftParen, after));
        out.extend(inside);
        for value in function.values {
            let place = self.tokens[value.start].0;
            out.push((place, Comma, place));
            match &self.tokens[value.clone()] {
                [(_, Hash, _)] => out.push(name(POSITION, place)),
                value
                    if value
                        .iter()
                        .any(|t| matches!(&t.1, DiscardName { name } if name == "_")) =>
                {
                    return Err(self.marked(&function.name, value));
                }
                _ => self.copy(value, out)?,
            }
        }
        out.extend([(end, RightParen, end), (end, RightBrace, end)]);
        Ok(())
    }

    /// `row(_, user)` marks the place of the element, as in another language.
    fn marked(&self, name: &Range<usize>, value: &[Spanned]) -> Diagnostic {
        let (at, _, end) = value[0];
        let open = self.tokens[name.end].2;
        let next = self.tokens.iter().find(|t| t.0 >= end);
        let first = value.len() == 1 && at == open;
        let why = "The element is always the first value, so only the others are written.";
        match next {
            Some((_, Token::Comma, comma)) if first => {
                let after = self.tokens.iter().find(|t| t.0 >= *comma);
                let to = after.map_or(*comma, |t| t.0) as usize;
                let change = vec![(at as usize..to, "".into())];
                respelled("P007", self.module, self.source, at as usize, why, change).known()
            }
            Some((_, Token::RightParen, close)) if first => {
                let from = self.tokens[name.end].0 as usize;
                let change = vec![(from..*close as usize, "".into())];
                respelled("P007", self.module, self.source, at as usize, why, change).known()
            }
            _ => {
                let name = &self.source
                    [self.tokens[name.start].0 as usize..self.tokens[name.end - 1].2 as usize];
                self.error(at, format!("{why} Let {name} take the element first."))
            }
        }
    }

    /// What a form takes, if it has another number of arguments.
    fn takes(&self, form: &str, found: &[Range<usize>], given: bool) -> String {
        let whole = written(form);
        let stage = stage_of(form);
        let functions = |range: &Range<usize>| named(self.tokens, range.clone()).is_some();
        match form {
            _ if given => format!("After |> the list is already there, as in xs |> {stage} g."),
            // f = map(row), or tally(map(row)).
            _ if found.len() + 1 == count(form) && found.last().is_some_and(functions) => format!(
                "{form} needs its list and gives a result, never a function. Write {whole}, or give the list with a pipe, as in xs |> {stage} g."
            ),
            "fold" => format!(
                "fold takes a list, the first result and the name of a function, as in {whole}."
            ),
            _ if found.len() > 2 => format!(
                "{form} takes a list and the name of a function. Further values go to the function, as in {}.",
                whole.replace("f)", "f(y))")
            ),
            _ => format!("{form} takes a list and the name of a function, as in {whole}."),
        }
    }

    /// Why this is no name of a function.
    fn nameless(&self, form: &str, own: &[Spanned]) -> String {
        let whole = written(form);
        match own {
            [
                (_, Token::Name { .. } | Token::UpName { .. }, _),
                (_, Token::LeftParen, _),
                (_, Token::RightParen, _),
            ] => {
                format!("The function of {form} has no () without further values. Write {whole}.")
            }
            _ if anonymous(own).is_some() => format!("{NAME}, as in {whole}."),
            _ => format!(
                "{form} ends with the name of a function, as in {whole}. Write this as an equation of its own and name it here."
            ),
        }
    }
}

/// A form that a chain can hold: the place of its list and its stage.
pub(super) fn stage(tokens: &[Spanned], source: &str) -> Option<(Range<usize>, String)> {
    let found = arguments(tokens, 1).filter(|_| is_form(tokens, 0))?;
    let (function, values) = found.split_last()?;
    let whole = function.end + 1 == tokens.len() && found.len() == count(word(&tokens[0]));
    let mut values = values.iter().skip(1).map(|value| &tokens[value.clone()]);
    let plain = values.all(|value| chain::simple_arguments(value, false));
    (whole && plain && simple(&tokens[function.clone()])).then(|| {
        let rest = tokens[found[1].start].0 as usize..tokens[function.end].2 as usize;
        let stage = format!("{}({}", word(&tokens[0]), &source[rest]);
        (found[0].clone(), stage)
    })
}

/// The list goes in front of a stage that stands alone: `xs |> map(f)` is `map(xs, f)`.
pub(super) fn called(source: &str, stage: &[Spanned], inputs: &str) -> Option<String> {
    is_form(stage, 0).then(|| {
        let (open, end) = (stage[1].2 as usize, stage[stage.len() - 1].2 as usize);
        format!("{}({inputs}, {}", word(&stage[0]), &source[open..end])
    })
}

/// What the checker of the core says about the function of a form, in the words of the form.
/// `types` are the type that the place needs and the one that is there. Gives back the place
/// of the function too.
pub(super) fn explain(
    source: &str,
    tokens: &[Spanned],
    at: usize,
    message: &str,
    types: Option<(&str, &str)>,
) -> Option<(u32, String)> {
    let used = |i: &usize| {
        let own = arguments(tokens, i + 1)?.last()?.clone();
        let own = named(tokens, own)?;
        let (from, to) = (
            tokens[own.name.start].0 as usize,
            tokens[own.name.end - 1].2 as usize,
        );
        (from <= at && at <= to).then(|| (word(&tokens[*i]), from as u32, &source[from..to]))
    };
    let mut forms = (0..tokens.len()).filter(|i| is_form(tokens, *i));
    let (form, place, name) = forms.find_map(|i| used(&i))?;
    if message.contains("being called as a function") {
        let why = format!(
            "{name} is a value here, and {form} needs the name of a function, as in {}.",
            written(form)
        );
        return Some((place, why));
    }
    if message.starts_with("Incorrect arity") {
        let numbers = message.split(|c: char| !c.is_ascii_digit());
        let mut numbers = numbers.filter_map(|text| text.parse::<usize>().ok());
        let (takes, gets) = (numbers.next()?, numbers.next()?);
        let (first, given) = match form {
            "fold" => ("the result so far, the element", 2),
            _ => ("the element", 1),
        };
        let values = |n: usize| match n {
            1 => "1 value".to_owned(),
            n => format!("{n} values"),
        };
        let more = match gets - given {
            0 => String::new(),
            n => format!(" and {n} from its parentheses"),
        };
        let write = match takes > gets {
            true => format!(
                " Write the others after its name, as in {}.",
                written(form).replace("f)", "f(y))")
            ),
            false => String::new(),
        };
        let (takes, gets) = (values(takes), values(gets));
        let why =
            format!("{name} takes {takes}, and {form} gives it {gets}: {first}{more}.{write}");
        return Some((place, why));
    }
    let (wanted, given) = types.filter(|_| message.starts_with("Type mismatch"))?;
    let result = |ty: &str| Some(ty.strip_prefix("fn(")?.rsplit_once(") -> ")?.1.to_owned());
    let why = match (result(wanted), result(given)) {
        (Some(wanted), Some(given)) if form == "fold" => format!(
            "The result of fold is {wanted}, as its first result is, and {name} gives {given}."
        ),
        (Some(wanted), Some(given)) => {
            format!("{name} gives {given}, and {form} needs a function that gives {wanted}.")
        }
        _ if given == "Int" && name.starts_with("html.") && wanted.starts_with("List(") => format!(
            "{name} takes parts, and {form} gives it an Int. Write an equation that turns it into a String and name it here, as in item n = {name}(f\"$n:d\")."
        ),
        _ => format!("{name} takes {wanted}, and {form} gives it {given}."),
    };
    Some((place, why))
}

/// Where the elements of the result of a form come from: the function of map, or the list of
/// filter.
pub(super) fn elements(tokens: &[Spanned], i: usize) -> Option<Range<usize>> {
    let found = arguments(tokens, i + 1).filter(|_| is_form(tokens, i))?;
    match word(&tokens[i]) {
        "map" if found.len() == 2 => found.last().cloned(),
        "filter" if found.len() == 2 => found.first().cloned(),
        _ => None,
    }
}

/// How many values the form around this name gives to it, if it is the function of one.
pub(super) fn given(tokens: &[Spanned], at: usize) -> Option<usize> {
    let mut forms = (0..at).filter(|i| is_form(tokens, *i));
    let form = forms.rfind(|i| {
        let last = arguments(tokens, i + 1).and_then(|found| found.last().cloned());
        last.is_some_and(|own| own.start == at)
    })?;
    Some(1 + usize::from(word(&tokens[form]) == "fold"))
}

/// `xs.map(f)`, as in another language. `at` is the place of the refusal.
pub(super) fn method(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
) -> Option<Diagnostic> {
    use Token::*;
    let value = |t: &Spanned| matches!(t.1, Name { .. } | Dot | At);
    let dots = (1..tokens.len()).filter(|i| tokens[i - 1].1 == Dot && called_as(tokens, *i));
    let start = |i: usize| {
        let mut start = i - 1;
        while start > 0 && value(&tokens[start - 1]) && tokens[start - 1].2 == tokens[start].0 {
            start -= 1;
        }
        start
    };
    let mut found = dots.map(|i| (start(i), i));
    let (from, i) = found.find(|(from, i)| {
        tokens[*from].0 as usize <= at && at <= tokens[*i].2 as usize && *from + 1 < *i
    })?;
    let form = word(&tokens[i]);
    let start = tokens[from].0 as usize;
    let why = format!(
        "A value has no methods. {form} takes its list first, as in {}.",
        written(form)
    );
    let changes = vec![
        (start..start, format!("{form}(")),
        (
            tokens[i - 1].0 as usize..tokens[i + 1].2 as usize,
            ", ".into(),
        ),
    ];
    Some(respelled("P007", module, source, start, why, changes).known())
}

/// The form that says what this name says in another language.
pub(super) fn elsewhere(tokens: &[Spanned], at: usize) -> Option<&'static str> {
    let i = tokens.iter().position(|t| t.0 as usize == at)?;
    let form = match word(&tokens[i]) {
        "reduce" | "foldl" | "fold_left" => "fold",
        "some" | "exists" => "any",
        "every" => "all",
        "keep" | "select" | "where" => "filter",
        "each" | "foreach" | "for_each" | "collect" => "map",
        "detect" | "first" => "find",
        "append" | "concat" => return Some("[..xs, ..ys]"),
        _ => return None,
    };
    // It takes the name of an equation as its last value.
    let last = arguments(tokens, i + 1)?.last()?.clone();
    let own = &tokens[named(tokens, last)?.name.start].1;
    let equation = |i: usize| tokens[i].1 == *own && (i == 0 || tokens[i - 1].1 == Token::NewLine);
    (0..tokens.len()).any(equation).then(|| written(form))
}

const MARK: &str = "# is the position of an element, from 0. It stands alone after the name of a function, as in map(xs, f(#)).";

/// A position in any other place.
pub(super) fn mark(module: &str, tokens: &[Spanned], at: usize) -> Option<Diagnostic> {
    use Token::*;
    let i = tokens.iter().position(|t| t.0 as usize == at)?;
    let i = i.checked_sub(1).filter(|i| tokens[*i].1 == Hash)?;
    let opens = matches!(tokens[i + 1].1, LeftParen | LeftBrace);
    (!opens).then(|| Diagnostic::at("P003", module, tokens[i].0, MARK))
}

/// `list.append(xs, ys)`, as in another language.
pub(super) fn append(source: &str, tokens: &[Spanned], i: usize) -> Option<Change> {
    let name = tokens.get(i + 2).map_or("", word);
    let found = arguments(tokens, i + 3).filter(|_| matches!(name, "append" | "concat"))?;
    let [xs, ys] = found.as_slice() else {
        return None;
    };
    let text =
        |own: &Range<usize>| &source[tokens[own.start].0 as usize..tokens[own.end - 1].2 as usize];
    let whole = tokens[i].0 as usize..tokens[ys.end].2 as usize;
    Some((whole, format!("[..{}, ..{}]", text(xs), text(ys))))
}

pub(super) const TAKEN: &str = "means the same in every module. Choose another name here.";

/// An equation with a name that every module has.
pub(super) fn taken(module: &str, line: &[Spanned]) -> Option<Diagnostic> {
    let name = word(&line[0]);
    let own = matches!(line[0].1, Token::Name { .. }) && FORMS.contains(&name);
    own.then(|| Diagnostic::at("P007", module, line[0].0, format!("{name} {TAKEN}")))
}
