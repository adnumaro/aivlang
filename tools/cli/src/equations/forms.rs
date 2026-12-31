//! The form of a page, as in `html.form(Rename(key: task.key, title: task.title), renaming)`.
//! The last argument names an equation and gives its further values, as the function of a list
//! form does. This pass gives it the fields of the constructor first and writes a direct call,
//! so no target ever has a value that is a function. The type of each field comes from its
//! declaration, and the checker of the core compares it with the control.
use super::{
    Diagnostic, Policy, Spanned, Token, html,
    loops::named,
    names::{Index, Parameter, arguments},
};
use std::{cell::RefCell, collections::BTreeMap, ops::Range};

/// No source can write this name. See packages/core/form.gleam.
pub(crate) const MODULE: &str = "aiv/$form";
pub(crate) const SOURCE: &str = aiv_standard::FORM;
/// The function for a value that a person still has to give.
pub(crate) const BLANK: &str = "blank";
/// The function around the value of a form that stays in the browser.
pub(crate) const LOCAL: &str = "local";

const SHAPE: &str = "html.form takes what it asks and the name of a function, as in html.form(Rename(key: task.key, title: task.title), renaming). The function gets the fields: renaming _ title = [ui.input(title, \"Title\", []), html.submit(\"Rename\")].";
const SIGN_IN: &str = "html.sign_in takes the words for a key that is not known and the name of a function, as in html.sign_in(\"This key is not known.\", signing). The function gets one field: signing token = [ui.password(token, \"Your key\", []), html.submit(\"Sign in\")].";
const WRITTEN: &str = "html.form needs its act or its page written out here, as in html.form(Rename(key: task.key, title: task.title), renaming), because the function gets its fields. A button takes any act, as in html.button(act, \"Delete\").";

const LOCAL_SHAPE: &str = "html.local_form takes a value of a type of the program and the name of a function, as in html.local_form(Slip(name: _, email: _), filling), with Slip(name String, email String). The function gets the fields: filling name email = [...].";

const WHOLE: &str = "A control of aiv/html is the control alone, and nothing shows its label. The one of aiv/ui has its label, its hint and its error with it.";

/// The controls that aiv/ui has too, and the two of them that hold choices.
const CONTROLS: &[&str] = crate::base::EXPORTS;
const GROUPS: [&str; 2] = ["radios", "checkboxes"];

fn hidden() -> &'static str {
    MODULE.rsplit('/').next().unwrap_or_default()
}

/// Whether the call of this function of aiv/html starts here.
fn calls(tokens: &[Spanned], i: usize, function: &str) -> bool {
    use Token::*;
    let before = i.checked_sub(1).map(|i| &tokens[i].1);
    matches!(tokens.get(i..i + 4), Some([(_, Name { name: from }, _), (_, Dot, _), (_, Name { name }, _), (_, LeftParen, _)])
        if from == "html" && name == function)
        && before != Some(&Dot)
}

fn is_form(tokens: &[Spanned], i: usize) -> bool {
    calls(tokens, i, "form") || is_local(tokens, i)
}

/// A form that asks nobody and stays in the browser.
fn is_local(tokens: &[Spanned], i: usize) -> bool {
    calls(tokens, i, "local_form")
}

fn signs_in(tokens: &[Spanned], i: usize) -> bool {
    calls(tokens, i, "sign_in")
}

/// Whether the chain with this pipe starts with a form.
pub(super) fn starts(tokens: &[Spanned], pipe: usize) -> bool {
    use Token::*;
    matches!(&tokens[pipe..], [(_, Pipe, _), (_, Name { name: from }, _), (_, Dot, _), (_, Name { name }, _), ..]
        if from == "html" && matches!(name.as_str(), "form" | "local_form"))
}

/// What the form at this place asks: its first argument, or the first input of the chain that
/// starts with it.
fn asks(tokens: &[Spanned], i: usize) -> Option<Range<usize>> {
    use Token::*;
    if is_form(tokens, i) {
        return arguments(tokens, i + 3)?.into_iter().next();
    }
    if !starts(tokens, i) {
        return None;
    }
    let before = |t: &Spanned| matches!(t.1, NewLine | Equal | RArrow);
    let start = tokens[..i].iter().rposition(before)? + 1;
    let mut depth = 0usize;
    let end = (start..i).find(|i| {
        match tokens[*i].1 {
            LeftParen | LeftSquare | LeftBrace | LtLt => depth += 1,
            RightParen | RightSquare | RightBrace | GtGt => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && tokens[*i].1 == Comma
    });
    Some(start..end.unwrap_or(i))
}

/// A `_` in the first argument stands for a value that a person gives. Everywhere else it
/// skips the field of a pattern, so take it away before a pass reads it so.
pub(super) fn blanks(mut tokens: Vec<Spanned>, policy: &Policy) -> Vec<Spanned> {
    if !policy.imports.contains(html::MODULE) {
        return tokens;
    }
    let marks: Vec<_> = (0..tokens.len())
        .filter_map(|i| asks(&tokens, i))
        .flatten()
        .filter(|i| matches!(&tokens[*i].1, Token::DiscardName { name } if name == "_"))
        .collect();
    for i in marks.into_iter().rev() {
        let (at, _, end) = tokens[i];
        let name = |text: &str, at, end| (at, Token::Name { name: text.into() }, end);
        let blank = [
            name(hidden(), at, at),
            (at, Token::Dot, at),
            name(BLANK, at, end),
        ];
        tokens.splice(i..i + 1, blank);
    }
    tokens
}

/// How the function gets a field of this declared type.
enum Shape {
    /// The function of the hidden module that gives it.
    Named(&'static str),
    /// The type of the value says it, inside a Result or not.
    Like(bool),
}

fn shape(names: &Index, ty: &str) -> Shape {
    let inner = ty
        .strip_prefix("Result(")
        .and_then(|ty| ty.strip_suffix(')'));
    let inner = inner.and_then(|ty| ty.rsplit_once(','));
    let inner = inner.filter(|(_, none)| none.trim() == "Nil");
    let (ty, optional) = inner.map_or((ty, false), |(ty, _)| (ty.trim(), true));
    match names.around(ty).unwrap_or(ty) {
        "String" => Shape::Named("words"),
        "Int" => Shape::Named("whole"),
        "Bool" => Shape::Named("truth"),
        _ => Shape::Like(optional),
    }
}

/// Write each form as a call. The place tells where the source first needs the hidden module.
pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    names: &Index,
    policy: &Policy,
    aliases: &BTreeMap<String, (String, u32)>,
) -> Result<(Vec<Spanned>, Option<u32>), Diagnostic> {
    let first = (0..tokens.len()).find(|i| is_form(&tokens, *i) || signs_in(&tokens, *i));
    let Some(first) = first.filter(|_| policy.imports.contains(html::MODULE)) else {
        return Ok((tokens, None));
    };
    let mut out = Vec::with_capacity(tokens.len() + 64);
    let pass = Lower {
        whole: Default::default(),
        module,
        source,
        tokens: &tokens,
        names,
        policy,
        aliases,
    };
    pass.copy(0..tokens.len(), &mut out)?;
    let whole = pass.whole.into_inner();
    if let Some(at) = whole.iter().map(|(place, _)| place.start).min() {
        return Err(super::words::respelled("H012", module, source, at, WHOLE, whole).known());
    }
    Ok((out, Some(tokens[first].0)))
}

/// A field of the constructor with its value in the source.
struct Field {
    name: String,
    /// The first token of the argument. No other name of the source starts there.
    at: u32,
    value: Range<usize>,
    shape: Shape,
}

struct Lower<'a> {
    /// The controls of the forms that become a field of aiv/ui.
    whole: RefCell<Vec<(Range<usize>, String)>>,
    module: &'a str,
    source: &'a str,
    tokens: &'a [Spanned],
    names: &'a Index,
    policy: &'a Policy,
    aliases: &'a BTreeMap<String, (String, u32)>,
}

impl Lower<'_> {
    fn error(&self, at: u32, why: impl Into<String>) -> Diagnostic {
        Diagnostic::at("P003", self.module, at, why.into())
    }

    fn copy(&self, range: Range<usize>, out: &mut Vec<Spanned>) -> Result<(), Diagnostic> {
        let mut i = range.start;
        while i < range.end {
            i = if is_form(self.tokens, i) {
                self.form(i, out)?
            } else if signs_in(self.tokens, i) {
                self.sign_in(i, out)?
            } else {
                out.push(self.tokens[i].clone());
                i + 1
            };
        }
        Ok(())
    }

    /// The name of the constructor that this argument builds, and the places of its values.
    fn constructor(&self, asks: &Range<usize>) -> Option<(Option<&str>, &str, Vec<Range<usize>>)> {
        use Token::*;
        let (module, name, open) = match &self.tokens[asks.clone()] {
            [
                (_, Name { name: from }, _),
                (_, Dot, _),
                (_, UpName { name }, _),
                ..,
            ] => (Some(from.as_str()), name.as_str(), asks.start + 3),
            [(_, UpName { name }, _), ..] => (None, name.as_str(), asks.start + 1),
            _ => return None,
        };
        let values = match open == asks.end {
            true => vec![],
            false => {
                let found = arguments(self.tokens, open)?;
                (found.last()?.end + 1 == asks.end).then_some(found)?
            }
        };
        Some((module, name, values))
    }

    fn fields(&self, asks: &Range<usize>, written: &str) -> Result<Vec<Field>, Diagnostic> {
        use Token::*;
        let at = self.tokens[asks.start].0;
        let Some((from, name, values)) = self.constructor(asks) else {
            return Err(self.error(at, written));
        };
        let known = self
            .names
            .fields(self.module, self.policy, self.aliases, from, name);
        let known = known.map_or(&[][..], Vec::as_slice);
        if known.is_empty() && !values.is_empty() {
            return Err(self.error(
                at,
                format!("{name} has a field without a name, so no function can get it. Name it where the type stands, as in {name}(text String)."),
            ));
        }
        let mut fields = Vec::new();
        for (field, ty) in known {
            let given = values.iter().find_map(|value| {
                let label = match &self.tokens[value.clone()] {
                    [(_, Name { name }, _), (_, Colon, _), ..] => Some(name.as_str()),
                    _ => None,
                };
                let own = match (label, value.len()) {
                    // A variable with the name of the field.
                    (Some(label), 2) if label == field => Some(value.start..value.start + 1),
                    (Some(label), _) if label == field => Some(value.start + 2..value.end),
                    (None, _) if known.len() == 1 => Some(value.clone()),
                    _ => None,
                };
                own.map(|own| (self.tokens[value.start].0, own))
            });
            let Some((at, value)) = given else {
                let all: Vec<_> = known.iter().map(|(name, _)| format!("{name}: _")).collect();
                return Err(self.error(
                    at,
                    format!("A form needs every field of {name}, and {field} is missing. Write _ for a value that the person gives, as in {name}({}).", all.join(", ")),
                ));
            };
            fields.push(Field {
                name: field.clone(),
                at,
                value,
                shape: shape(self.names, ty),
            });
        }
        Ok(fields)
    }

    /// Whether the function has a parameter for each field, with the name of that field, and
    /// one for each further value. Without this check the names of two fields could change
    /// places, or the checker would count values that no source writes.
    fn fits(
        &self,
        asks: &str,
        own: &super::loops::Named,
        fields: &[Field],
    ) -> Result<(), Diagnostic> {
        use Token::*;
        let (from, name) = match &self.tokens[own.name.clone()] {
            [(_, Name { name: from }, _), _, (_, Name { name }, _)] => (Some(from.as_str()), name),
            [(_, Name { name }, _)] => (None, name),
            _ => return Ok(()),
        };
        let found = self.names.parameters(self.module, self.policy, from, name);
        let Some((home, all)) = found else {
            return Ok(());
        };
        let at = self.tokens[own.name.start].0;
        let refuse = |module: &str, at: u32, why| Err(Diagnostic::at("H012", module, at, why));
        let has = |field: &Field| {
            all.iter()
                .any(|own| own.name.as_deref() == Some(field.name.as_str()))
        };
        let order: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
        let order = order.join(", ");
        // The head as it has to be, with a name for each field that has one or needs one.
        let open = |field: &Field| {
            let blank = &self.tokens[field.value.clone()];
            matches!(blank, [.., (_, Name { name }, _)] if name == BLANK)
        };
        let word = |field: &Field| match has(field) || open(field) {
            true => field.name.clone(),
            false => "_".to_owned(),
        };
        // A further value keeps the name that its parameter has.
        let extra = |(i, value): (usize, &Range<usize>)| {
            let known = all.get(fields.len() + i).and_then(|own| own.name.clone());
            let known = known.filter(|name| fields.iter().all(|field| field.name != *name));
            known.unwrap_or_else(|| match &self.tokens[value.clone()] {
                [(_, Name { name }, _)] => name.to_string(),
                _ => "more".into(),
            })
        };
        let more = own.values.iter().enumerate().map(extra);
        let words: Vec<_> = fields.iter().map(word).chain(more).collect();
        let write = format!("{name} {} = ...", words.join(" "));
        let count = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            _ => format!("{n} {one}s"),
        };
        let (takes, gets) = (all.len(), fields.len() + own.values.len());
        // Any name fits the key, because nothing else comes.
        if fields
            .iter()
            .all(|field| matches!(field.shape, Shape::Named("secret")))
        {
            return match takes == gets {
                true => Ok(()),
                false => refuse(
                    self.module,
                    at,
                    format!(
                        "{name} takes {}, and html.sign_in gives it {}, first the key that a person writes. Write {write}",
                        count(takes, "value"),
                        count(gets, "value")
                    ),
                ),
            };
        }
        if takes != gets {
            let further = match own.values.len() {
                0 => "".to_owned(),
                n => format!(" and then {}", count(n, "further value")),
            };
            let start = format!(
                "{name} takes {}, and html.form gives it the {} of {asks}{further}. The order of the fields is {order}.",
                count(takes, "value"),
                count(fields.len(), "field"),
            );
            let without: Vec<_> = fields.iter().filter(|field| !has(field)).collect();
            let mut without: Vec<_> = without.iter().map(|field| field.name.as_str()).collect();
            // A `_` can stand for each of them, and then a value behind the fields is alone.
            if all.iter().filter(|own| own.name.is_none()).count() >= without.len() {
                without.clear();
            }
            let known = |own: &&Parameter| {
                let name = own.name.as_deref();
                name.is_some_and(|name| fields.iter().all(|field| field.name != name))
            };
            let end = match (takes < gets, without.as_slice(), all.iter().find(known)) {
                (true, [], _) => format!("A further value has no parameter. Write {write}"),
                (true, [one], _) => {
                    format!(
                        "{one} has no parameter. Write its name in its place, or _ if nobody changes it, as in {write}"
                    )
                }
                (true, some, _) => format!(
                    "{} have no name there. Write the name of each field that has a control, and _ for every other one, as in {write}",
                    some.join(" and ")
                ),
                (false, _, Some(other)) => format!(
                    "{} is no field of {asks}. Take it out, or give its value behind the function, as in {name}({}).",
                    other.name.as_deref().unwrap_or_default(),
                    other.name.as_deref().unwrap_or_default(),
                ),
                (false, ..) => format!("Write {write}"),
            };
            return refuse(self.module, at, format!("{start} {end}"));
        }
        let wrong = fields
            .iter()
            .zip(all)
            .enumerate()
            .find(|(_, (field, own))| {
                let name = own.name.as_deref();
                name.is_some_and(|name| name != field.name)
            });
        let Some((i, (field, own_name))) = wrong else {
            return Ok(());
        };
        let place = match i {
            0 => "first".to_owned(),
            1 => "second".into(),
            2 => "third".into(),
            _ => format!("{}th", i + 1),
        };
        let why = format!(
            "The {place} parameter of {name} gets the field {} of {asks}, and it is called {}. The fields come in this order: {order}. Write {write}",
            field.name,
            own_name.name.as_deref().unwrap_or_default(),
        );
        // Every name is one of a field, so only their order is wrong. Another use of the
        // function could need the order that it has.
        let head = &all[..fields.len()];
        let named = |own: &Parameter| {
            let name = own.name.as_deref();
            name.is_none_or(|name| fields.iter().any(|field| field.name == name))
        };
        let mut skipped = head.iter().filter(|own| own.name.is_none());
        let moved = fields.iter().map(|field| {
            let same = |own: &&Parameter| own.name.as_deref() == Some(field.name.as_str());
            head.iter().find(same).or_else(|| skipped.next())
        });
        let moved: Option<Vec<_>> = moved.collect();
        let uses = self
            .tokens
            .iter()
            .filter(|t| matches!(&t.1, Name { name: own } if own == name));
        let once = home == self.module && uses.count() == 2;
        if let Some(moved) = moved.filter(|_| once && head.iter().all(named)) {
            let change = head
                .iter()
                .zip(moved)
                .filter(|(own, new)| own.span != new.span);
            let change = change
                .map(|(own, new)| (own.span.clone(), self.source[new.span.clone()].to_owned()));
            let place = own_name.span.start;
            let better =
                super::words::respelled("H012", home, self.source, place, why, change.collect());
            return Err(better.known());
        }
        refuse(home, own_name.span.start as u32, why)
    }

    /// A control that stands in the function of its form and has no other part of its field
    /// becomes the whole field. One with a placeholder shows its words without a label.
    fn complete(&self, own: &super::loops::Named, count: usize) {
        use Token::*;
        let [(_, Name { name: function }, _)] = &self.tokens[own.name.clone()] else {
            return;
        };
        let found = self
            .names
            .parameters(self.module, self.policy, None, function);
        let Some((_, all)) = found else {
            return;
        };
        let lines = super::declarations(self.source, self.tokens);
        let line = lines
            .iter()
            .find(|line| matches!(&line[0].1, Name { name } if name == function));
        let Some(line) = line else {
            return;
        };
        for field in all.iter().take(count).filter_map(|own| own.name.as_deref()) {
            // Count the parameter and its one use. In html.number(number, ...),
            // the name after the dot belongs to the module.
            let same = |pair: &&[Spanned]| {
                pair[0].1 != Dot && matches!(&pair[1].1, Name { name } if name == field)
            };
            if line.windows(2).filter(same).count() != 2 {
                continue;
            }
            let control = (0..line.len()).find(|i| {
                matches!(line.get(*i..i + 6), Some([(_, Name { name: from }, _), (_, Dot, _), (_, Name { name }, _), (_, LeftParen, _), (_, Name { name: own }, _), (_, Comma, _)])
                    if from == "html" && own == field && CONTROLS.contains(&name.as_str()))
            });
            let Some(i) = control.filter(|i| !in_a_line(line, *i)) else {
                continue;
            };
            let Some(end) = arguments(line, i + 3).and_then(|all| Some(all.last()?.end)) else {
                continue;
            };
            let calls = |at: &usize, what: &str| calls(line, *at, what);
            if (i..end).any(|at| calls(&at, "placeholder")) {
                continue;
            }
            let mut whole = self.whole.borrow_mut();
            let place = |i: usize| line[i].0 as usize..line[i].2 as usize;
            // Two forms can have the same function.
            if whole.iter().any(|(own, _)| *own == place(i)) {
                continue;
            }
            whole.push((place(i), "ui".to_owned()));
            if matches!(&line[i + 2].1, Name { name } if GROUPS.contains(&name.as_str())) {
                let options = (i..end).filter(|at| calls(at, "option"));
                whole.extend(options.map(|at| (place(at + 2), "choice".to_owned())));
            }
        }
    }

    /// Call the function with the fields and then with its further values.
    fn function(
        &self,
        function: &Range<usize>,
        own: super::loops::Named,
        fields: &[Field],
        out: &mut Vec<Spanned>,
    ) -> Result<(), Diagnostic> {
        use Token::*;
        let word = |text: &str, at: u32| (at, Name { name: text.into() }, at);
        let variable = |field: &Field| word(&format!("_aiv_{}", field.name), field.at);
        out.extend_from_slice(&self.tokens[own.name.clone()]);
        let after = self.tokens[own.name.end - 1].2;
        let mut first = true;
        let mut comma = |out: &mut Vec<Spanned>, at: u32| {
            let token = if std::mem::take(&mut first) {
                LeftParen
            } else {
                Comma
            };
            out.push((at, token, at));
        };
        for field in fields {
            comma(out, after);
            let (function, value) = match field.shape {
                Shape::Named(function) => (function, None),
                Shape::Like(false) => ("like", Some(variable(field))),
                Shape::Like(true) => ("liked", Some(variable(field))),
            };
            let place = field.at;
            let text = String {
                value: field.name.as_str().into(),
            };
            out.extend([
                word(hidden(), place),
                (place, Dot, place),
                word(function, place),
                (place, LeftParen, place),
                (place, text, place),
            ]);
            if let Some(value) = value {
                out.extend([(place, Comma, place), value]);
            }
            out.push((place, RightParen, place));
        }
        for value in own.values {
            let marked = |t: &Spanned| match &t.1 {
                Hash => true,
                DiscardName { name } => name == "_",
                _ => false,
            };
            if let Some((at, ..)) = self.tokens[value.clone()].iter().find(|t| marked(t)) {
                let why = "The function of a form gets every field first, so only the values after them are written.";
                return Err(self.error(*at, why));
            }
            comma(out, self.tokens[value.start].0);
            self.copy(value, out)?;
        }
        if !first {
            let end = self.tokens[function.end - 1].2;
            out.push((end, RightParen, end));
        }
        Ok(())
    }

    /// `html.sign_in("This key is not known.", signing)` gives `signing` the one field.
    fn sign_in(&self, i: usize, out: &mut Vec<Spanned>) -> Result<usize, Diagnostic> {
        let at = self.tokens[i].0;
        let shape = || self.error(at, SIGN_IN);
        let found = arguments(self.tokens, i + 3).ok_or_else(shape)?;
        let piped = i
            .checked_sub(1)
            .is_some_and(|i| self.tokens[i].1 == Token::Pipe);
        // The stage before gives the words.
        let (words, function) = match (&found[..], piped) {
            ([words, function], false) => (Some(words), function),
            ([function], true) => (None, function),
            _ => return Err(shape()),
        };
        let own = named(self.tokens, function.clone()).ok_or_else(shape)?;
        out.extend_from_slice(&self.tokens[i..i + 4]);
        if let Some(words) = words {
            self.copy(words.start..words.end + 1, out)?;
        }
        let first = words.unwrap_or(function);
        let place = self.tokens[first.start].0;
        let field = Field {
            name: "token".into(),
            at: place,
            value: first.clone(),
            shape: Shape::Named("secret"),
        };
        let fields = [field];
        self.fits("a sign-in", &own, &fields)?;
        self.complete(&own, 1);
        self.function(function, own, &fields, out)?;
        out.push(self.tokens[function.end].clone());
        Ok(function.end + 1)
    }

    /// Write the form at `i` and give back the place after it.
    fn form(&self, i: usize, out: &mut Vec<Spanned>) -> Result<usize, Diagnostic> {
        use Token::*;
        let at = self.tokens[i].0;
        let Some(found) = arguments(self.tokens, i + 3) else {
            return Err(self.error(at, "Expected a closing delimiter."));
        };
        let piped = i.checked_sub(1).is_some_and(|i| self.tokens[i].1 == Pipe);
        let local = is_local(self.tokens, i);
        let (shape, written) = if local { (LOCAL_SHAPE, LOCAL_SHAPE) } else { (SHAPE, WRITTEN) };
        let [asks, function] = &found[..] else {
            return Err(self.error(at, if piped { written } else { shape }));
        };
        if piped {
            return Err(self.error(at, written));
        }
        let fields = self.fields(asks, written)?;
        let start = self.tokens[function.start].0;
        let own_function = named(self.tokens, function.clone());
        // The hole says which function is missing.
        let hole = matches!(self.tokens[function.clone()], [(_, Todo, _)]);
        if own_function.is_none() && !hole {
            return Err(self.error(start, shape));
        }
        let word = |text: &str, at: u32| (at, Name { name: text.into() }, at);
        let variable = |field: &Field| word(&format!("_aiv_{}", field.name), field.at);
        let likes = || {
            fields
                .iter()
                .filter(|field| matches!(field.shape, Shape::Like(_)))
        };
        let bound = likes().next().is_some();
        if bound {
            out.push((at, LeftBrace, at));
        }
        // A value whose type the field needs is computed once and stands in two places. Each
        // name has the place of its argument, because later passes tell names apart by it.
        for field in likes() {
            out.extend([
                (field.at, Let, field.at),
                variable(field),
                (field.at, Equal, field.at),
            ]);
            self.copy(field.value.clone(), out)?;
        }
        out.extend_from_slice(&self.tokens[i..i + 4]);
        // Nothing gives such a value back, so only its place says which type it has.
        if local {
            let first = self.tokens[asks.start].0;
            let place = String { value: format!("{}:{first}", self.module).into() };
            out.extend([
                word(hidden(), first),
                (first, Dot, first),
                word(LOCAL, first),
                (first, LeftParen, first),
                (first, place, first),
                (first, Comma, first),
            ]);
        }
        let mut next = asks.start;
        while next < asks.end {
            let Some(field) = likes().find(|field| field.value.start == next) else {
                out.push(self.tokens[next].clone());
                next += 1;
                continue;
            };
            // `size:` alone is the variable with the name of the field.
            let short = self.tokens[field.value.end].1 == Colon;
            if short {
                out.extend_from_slice(&self.tokens[next..next + 2]);
            }
            out.push(variable(field));
            next = field.value.end + usize::from(short);
        }
        if local {
            let end = self.tokens[asks.end].0;
            out.push((end, RightParen, end));
        }
        out.push(self.tokens[asks.end].clone());
        match own_function {
            None => out.push(self.tokens[function.start].clone()),
            Some(own) => {
                let name = self.constructor(asks).map_or("", |(_, name, _)| name);
                self.fits(name, &own, &fields)?;
                // A field of aiv/ui has no words for a mistake, and a local form needs them.
                if !local {
                    self.complete(&own, fields.len());
                }
                self.function(function, own, &fields, out)?;
            }
        }
        out.push(self.tokens[function.end].clone());
        if bound {
            let end = self.tokens[function.end].2;
            out.push((end, RightBrace, end));
        }
        Ok(function.end + 1)
    }
}

/// Whether an element that holds only a line of text is around this token.
fn in_a_line(tokens: &[Spanned], at: usize) -> bool {
    use Token::*;
    let mut depth = 0usize;
    for i in (0..at).rev() {
        match tokens[i].1 {
            RightParen | RightSquare | RightBrace | GtGt => depth += 1,
            LeftParen | LeftSquare | LeftBrace | LtLt if depth > 0 => depth -= 1,
            LeftParen => {
                return matches!(&tokens[..i], [.., (_, Name { name: from }, _), (_, Dot, _), (_, Name { name }, _)]
                    if from == "html" && html::holds_lines(name));
            }
            _ => {}
        }
    }
    false
}

/// The controls that give a value of this type and take only a label and their settings, and
/// those that take choices too.
fn controls(ty: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match ty {
        "String" => (&["input", "textarea"], &["select", "radios"]),
        "Int" => (&["number"], &["select", "radios"]),
        "Bool" => (&["checkbox"], &["select", "radios"]),
        "Day" => (&["date"], &["select", "radios"]),
        ty if ty.starts_with("List(") => (&[], &["checkboxes"]),
        _ => (&[], &["select", "radios"]),
    }
}

/// A control for a field of another type. `at` is the place of the field in the form, and the
/// two types are what the function wants and what the act has.
pub(super) fn explain(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
    (wanted, given): (&str, &str),
) -> Option<Diagnostic> {
    use Token::*;
    let inner = |ty: &str| {
        let own = ty
            .rsplit_once("Field(")
            .filter(|(start, _)| !start.contains('('))?;
        Some(own.1.strip_suffix(')')?.to_owned())
    };
    let (wanted, given) = (inner(wanted)?, inner(given)?);
    let holds = |range: &Range<usize>| {
        tokens[range.start].0 as usize <= at && at < tokens[range.end - 1].2 as usize
    };
    let forms = (0..tokens.len()).filter(|i| is_form(tokens, *i));
    let mut forms = forms.filter_map(|i| arguments(tokens, i + 3));
    let form = forms.find(|found| found.len() == 2 && holds(&found[0]))?;
    let text = |range: &Range<usize>| {
        &source[tokens[range.start].0 as usize..tokens[range.end - 1].2 as usize]
    };
    let function = text(&named(tokens, form[1].clone())?.name);
    let field = match tokens.iter().position(|t| t.0 as usize == at) {
        Some(i) => match &tokens[i..] {
            [
                (_, Name { name }, _),
                (_, Colon | Comma | RightParen, _),
                ..,
            ] => Some(name.as_str()),
            _ => None,
        },
        None => None,
    };
    // `html.input(title, ` in the equation with this name.
    let lines = super::declarations(source, tokens);
    let mut own = lines
        .iter()
        .filter(|line| matches!(&line[0].1, Name { name } if name == function));
    let used = own.find_map(|line| {
        let mut uses = line.windows(6).filter_map(|window| match window {
            [
                (_, Name { name: from }, _),
                (_, Dot, _),
                (start, Name { name }, end),
                (_, LeftParen, _),
                (_, Name { name: own }, _),
                (_, Comma, _),
            ] if ["html", "ui"].contains(&from.as_str())
                && CONTROLS.contains(&name.as_str())
                && field.is_none_or(|field| own == field) =>
            {
                let place = *start as usize..*end as usize;
                Some((from.as_str(), place, name.as_str(), own.as_str()))
            }
            _ => None,
        });
        uses.next()
    });
    let (plain, chosen) = controls(&given);
    let from = used.as_ref().map_or("ui", |(from, ..)| *from);
    let name = used
        .as_ref()
        .map(|(.., own)| *own)
        .or(field)
        .unwrap_or("This field");
    if let Some((_, place, control, _)) = &used
        && let [only] = plain
        && ["input", "textarea", "number", "date", "checkbox"].contains(control)
    {
        let why = format!(
            "{name} is of type {given}, and {from}.{control} gives a {wanted}. {from}.{only} gives this one."
        );
        let change = vec![(place.clone(), (*only).to_owned())];
        return Some(
            super::words::respelled("T001", module, source, place.start, why, change).known(),
        );
    }
    let mut fits: Vec<_> = plain.iter().map(|own| format!("{from}.{own}")).collect();
    fits.extend(chosen.iter().map(|own| {
        let row = if GROUPS.contains(own) { "choice" } else { "option" };
        format!("{from}.{own} with its choices, as in {from}.{own}({name}, \"...\", [html.{row}(..., \"...\")], [])")
    }));
    let (last, others) = fits.split_last()?;
    let fits = match others.is_empty() {
        true => last.clone(),
        false => format!("{} or {last}", others.join(", ")),
    };
    let start = match &used {
        Some((_, _, control, _)) => {
            format!("{name} is of type {given}, and {from}.{control} gives a {wanted}.")
        }
        None => {
            format!("{name} is of type {given}, and {function} takes a field of type {wanted}.")
        }
    };
    let place = used.as_ref().map_or(at, |(_, place, ..)| place.start);
    Some(Diagnostic::at(
        "T001",
        module,
        place as u32,
        format!("{start} Write {fits}."),
    ))
}

/// `html.input(title, "Title")` without its settings.
pub(super) fn settings(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
) -> Option<Diagnostic> {
    use Token::*;
    let i = tokens.iter().position(|t| t.0 as usize == at)?;
    let [
        (_, Name { name: from }, _),
        (_, Dot, _),
        (_, Name { name }, _),
        ..,
    ] = &tokens[i..]
    else {
        return None;
    };
    let takes = match name.as_str() {
        "input" | "textarea" | "number" | "date" | "checkbox" | "password" => 3,
        "select" | "radios" | "checkboxes" => 4,
        _ => return None,
    };
    let found = arguments(tokens, i + 3).filter(|found| found.len() + 1 == takes)?;
    ["html", "ui"].contains(&from.as_str()).then_some(())?;
    let end = tokens[found.last()?.end - 1].2 as usize;
    let why = format!("{from}.{name} ends with the list of its settings, which can be empty.");
    let change = vec![(end..end, ", []".to_owned())];
    Some(super::words::respelled("T001", module, source, at, why, change).known())
}
