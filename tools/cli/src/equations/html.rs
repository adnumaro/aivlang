//! What to write when a part of a page does not fit. Everything here comes from the
//! definitions of `aiv/html`: what an element takes, where a part stands and which element
//! goes between two of them. So a new element is in these sentences from the start.
use super::{Spanned, Token, declarations, names::arguments, words::respelled};
use crate::Diagnostic;
use aiv_core::ast::{Definition, TypeAst, TypeAstConstructorName};
use std::{collections::BTreeSet, ops::Range, sync::OnceLock};

pub(crate) const MODULE: &str = "aiv/html";

/// A type. A name in lowercase stands for any type.
#[derive(Clone, Debug, PartialEq)]
struct Term {
    name: String,
    args: Vec<Term>,
}

impl Term {
    fn of(ast: &TypeAst) -> Term {
        let (name, args) = match ast {
            TypeAst::Constructor(ty) => match &ty.name {
                TypeAstConstructorName::Unqualified { name, .. } => (
                    name.to_string(),
                    ty.arguments.iter().map(Term::of).collect(),
                ),
                TypeAstConstructorName::Qualified { .. } => ("other".into(), vec![]),
            },
            TypeAst::Var(var) => (var.name.to_string(), vec![]),
            _ => ("other".into(), vec![]),
        };
        Term { name, args }
    }

    /// A type as the compiler prints it, without the names of modules.
    fn read(text: &str) -> Option<Term> {
        fn read(text: &str) -> Option<(Term, &str)> {
            // The name of a tuple is its `#`.
            let end = text.find(|c: char| !(c.is_alphanumeric() || "_.#".contains(c)));
            let (name, mut rest) = text.split_at(end.unwrap_or(text.len()));
            let name = name.rsplit('.').next()?.to_owned();
            let mut args = Vec::new();
            while let Some(inner) = rest.strip_prefix(if args.is_empty() { "(" } else { ", " }) {
                let (arg, after) = read(inner)?;
                args.push(arg);
                rest = after;
            }
            if !args.is_empty() {
                rest = rest.strip_prefix(')')?;
            }
            (!name.is_empty()).then_some((Term { name, args }, rest))
        }
        read(text)
            .filter(|(_, rest)| rest.is_empty())
            .map(|(term, _)| term)
    }

    fn open(&self) -> bool {
        self.name.starts_with(|c: char| c.is_lowercase())
    }

    fn fits(&self, other: &Term) -> bool {
        self.open()
            || other.open()
            || self.name == other.name && self.args.iter().zip(&other.args).all(|(a, b)| a.fits(b))
    }

    /// This type with what `known` says about the names that `like` leaves open.
    fn filled(&self, like: &Term, known: &Term) -> Term {
        if self.open() {
            let found = like
                .args
                .iter()
                .zip(&known.args)
                .find(|(name, _)| *name == self);
            return found.map_or_else(|| self.clone(), |(_, term)| term.clone());
        }
        let args = self
            .args
            .iter()
            .map(|arg| arg.filled(like, known))
            .collect();
        Term {
            name: self.name.clone(),
            args,
        }
    }

    /// The type without what it says about places, if it has a part in it.
    fn brief(&self) -> Option<String> {
        if self
            .place()
            .is_some_and(|(place, listed)| !listed && module().has(place))
        {
            return Some(self.name.clone());
        }
        let args: Vec<_> = self.args.iter().map(Term::brief).collect();
        args.iter().any(Option::is_some).then(|| {
            let args = args.into_iter().zip(&self.args);
            let args: Vec<_> = args
                .map(|(brief, arg)| brief.unwrap_or_else(|| arg.to_string()))
                .collect();
            format!("{}({})", self.name, args.join(", "))
        })
    }

    /// The place of a part, and whether it is a list of parts.
    fn place(&self) -> Option<(&Term, bool)> {
        match (self.name.as_str(), self.args.as_slice()) {
            ("Node", [place, _]) => Some((place, false)),
            ("List", [inner]) => inner
                .place()
                .filter(|(_, listed)| !listed)
                .map(|(p, _)| (p, true)),
            _ => None,
        }
    }
}

impl std::fmt::Display for Term {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let args: Vec<_> = self.args.iter().map(Term::to_string).collect();
        match args.is_empty() {
            true => write!(f, "{}", self.name),
            false => write!(f, "{}({})", self.name, args.join(", ")),
        }
    }
}

/// A function of the module.
struct Part {
    name: String,
    inputs: Vec<(String, Term)>,
    gives: Term,
}

impl Part {
    fn stands(&self) -> Option<&Term> {
        self.gives.place().map(|(place, _)| place)
    }

    fn takes(&self) -> Option<&Term> {
        let (_, last) = self.inputs.last()?;
        last.place().map(|(place, _)| place)
    }

    /// Whether it takes such a part while it stands in `place`. A link takes what its own
    /// place takes.
    fn holds(&self, place: &Term, gives: &Term) -> bool {
        let inner = self.stands().zip(self.takes());
        inner.is_some_and(|(stands, takes)| {
            stands.fits(place) && takes.filled(stands, place).fits(gives)
        })
    }

    fn call(&self) -> String {
        let inputs: Vec<_> = self.inputs.iter().map(|(name, _)| name.as_str()).collect();
        format!("html.{}({})", self.name, inputs.join(", "))
    }
}

/// A public constructor with its type and its fields.
struct Constructor {
    owner: String,
    name: String,
    fields: Vec<(Option<String>, Term)>,
}

struct Module {
    parts: Vec<Part>,
    /// The public types, by name.
    types: Vec<String>,
    constructors: Vec<Constructor>,
}

/// The definitions that give the types, as the compiler reads them.
fn module() -> &'static Module {
    static READ: OnceLock<Module> = OnceLock::new();
    READ.get_or_init(|| Module::read(aiv_standard::HTML))
}

impl Module {
    fn read(source: &str) -> Module {
        let ast = crate::backend::parse(MODULE, source).expect("a module of the Kit");
        let mut read = Module {
            parts: Vec::new(),
            types: Vec::new(),
            constructors: Vec::new(),
        };
        for item in ast.definitions {
            match item.definition {
                Definition::Function(fun) if fun.publicity.is_public() => {
                    let input = |arg: &aiv_core::ast::Arg<()>| {
                        let name = arg.get_variable_name()?.to_string();
                        Some((name, Term::of(arg.annotation.as_ref()?)))
                    };
                    let (Some((_, name)), Some(gives)) = (&fun.name, &fun.return_annotation) else {
                        continue;
                    };
                    read.parts.push(Part {
                        name: name.to_string(),
                        inputs: fun.arguments.iter().filter_map(input).collect(),
                        gives: Term::of(gives),
                    });
                }
                Definition::CustomType(ty) if ty.publicity.is_public() => {
                    read.types.push(ty.name.to_string());
                    for one in ty.constructors.iter().filter(|_| !ty.opaque) {
                        let field = |field: &aiv_core::ast::RecordConstructorArg<()>| {
                            let label = field.label.as_ref().map(|(_, label)| label.to_string());
                            (label, Term::of(&field.ast))
                        };
                        read.constructors.push(Constructor {
                            owner: ty.name.to_string(),
                            name: one.name.to_string(),
                            fields: one.arguments.iter().map(field).collect(),
                        });
                    }
                }
                _ => {}
            }
        }
        read.parts.sort_by(|a, b| a.name.cmp(&b.name));
        read
    }
}

/// `a, b or c`.
fn joined(names: &[String], word: &str) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} {word} {last}", first.join(", ")),
    }
}

/// A few names in full. More of them stand after a colon, without the module.
fn named(parts: &[&Part], few: &str, many: &str) -> String {
    match parts.len() {
        0..=4 => {
            let names: Vec<_> = parts
                .iter()
                .map(|part| format!("html.{}", part.name))
                .collect();
            format!("{few}{}", joined(&names, "or"))
        }
        _ => {
            let names: Vec<_> = parts.iter().map(|part| part.name.as_str()).collect();
            format!("{many}: {}", names.join(", "))
        }
    }
}

impl Module {
    fn part(&self, name: &str) -> Option<&Part> {
        self.parts.iter().find(|part| part.name == name)
    }

    /// Text and elements. An attribute stands anywhere, so its place is open.
    fn content(&self) -> impl Iterator<Item = &Part> {
        self.parts
            .iter()
            .filter(|part| part.stands().is_some_and(|place| !place.open()))
    }

    fn fitting(&self, place: &Term) -> Vec<&Part> {
        self.content()
            .filter(|part| part.stands().unwrap().fits(place))
            .collect()
    }

    /// Whether this is a place of the module, and not a type of the application.
    fn has(&self, place: &Term) -> bool {
        self.content()
            .any(|part| part.stands().unwrap().name == place.name)
            || self
                .parts
                .iter()
                .any(|part| part.takes().is_some_and(|takes| takes.name == place.name))
    }

    /// What a place takes, by the names of its parts or of the ones that it leaves out.
    fn taken(&self, place: &Term) -> String {
        let fitting = self.fitting(place);
        let others: Vec<_> = self
            .content()
            .filter(|part| !part.stands().unwrap().fits(place))
            .collect();
        if fitting.is_empty() {
            let own = self
                .parts
                .iter()
                .filter(|part| part.stands().is_some_and(Term::open));
            let names: Vec<_> = own.map(|part| format!("html.{}", part.name)).collect();
            return format!("only {}", joined(&names, "and"));
        }
        match others.len() < fitting.len() {
            true => named(&others, "every part except ", "every part except these"),
            false => named(&fitting, "", "these parts"),
        }
    }

    /// The function that turns a String into a part.
    fn text(&self) -> Option<&Part> {
        self.content()
            .find(|part| matches!(&part.inputs[..], [(_, input)] if input.name == "String"))
    }

    /// The element that takes no part of the kind that `gives` brings with it, however deep,
    /// if that is all that keeps the two apart.
    fn within(&self, place: &Term, gives: &Term) -> Option<(&Part, &Part)> {
        let (inner, outer) = (gives.args.last()?, place.args.last()?);
        let kind = |term: &Term| term.args[..term.args.len() - 1].to_vec();
        let same = place.name == gives.name
            && kind(place).iter().zip(&kind(gives)).all(|(a, b)| a.fits(b));
        let last = |term: Option<&Term>| term.and_then(|term| term.args.last()).cloned();
        let bringing = self
            .content()
            .find(|part| last(part.stands()).as_ref() == Some(inner));
        let refusing = self
            .content()
            .find(|part| last(part.takes()).as_ref() == Some(outer));
        (same && !inner.fits(outer)).then_some((refusing?, bringing?))
    }

    /// What is wrong between an element and a part, and the ways to repair it. `around` is the
    /// place of the element, if it is known.
    fn repair(
        &self,
        holder: &str,
        around: Option<&Term>,
        place: &Term,
        child: &str,
        gives: &Term,
    ) -> String {
        if let Some((outer, inner)) = self.within(place, gives) {
            return format!(
                "html.{} cannot stand inside html.{}, however deep. Take one of them out.",
                inner.name, outer.name
            );
        }
        let start = format!("{holder} cannot hold {child}.");
        // An element that needs an address as well is no mere wrapper.
        let holding = |place: &Term| -> Vec<_> {
            self.content()
                .filter(|part| part.inputs.len() == 1 && part.holds(place, gives))
                .collect()
        };
        let between = holding(place);
        if !between.is_empty() {
            return format!(
                "{start} Put {child} in {}.",
                named(&between, "", "one of these")
            );
        }
        if self.fitting(place).is_empty() {
            return format!("{start} It takes {}.", self.taken(place));
        }
        let stands = holder
            .strip_prefix("html.")
            .and_then(|name| self.part(name)?.stands());
        let instead = around.or(stands).map(holding).unwrap_or_default();
        if !instead.is_empty() {
            let (inner, outer) = match holder == child {
                true => (format!("the inner {child}"), format!("the outer {holder}")),
                false => (child.to_owned(), holder.to_owned()),
            };
            return format!(
                "{start} Take {inner} out, or replace {outer} with {}. {holder} takes {}.",
                named(&instead, "", "one of these"),
                self.taken(place)
            );
        }
        let anywhere = Term {
            name: "any".into(),
            args: Vec::new(),
        };
        let holders = holding(&anywhere);
        match holders.len() {
            1..=4 => format!("{start} {child} goes in {}.", named(&holders, "", "")),
            _ => format!(
                "{start} Take {child} out. Here {holder} takes {}.",
                self.taken(place)
            ),
        }
    }

    /// The ways to get a value of a type of the module that is no part, and those that
    /// give it only if a String is good.
    fn made(&self, ty: &Term) -> Option<(String, String)> {
        if !self.types.contains(&ty.name) {
            return None;
        }
        // The compiler makes an address of a page and of a text. See crate::pages.
        if ty.name == "Url" {
            let sure = "a page of the program, an address in quotes as \"https://example.org\", or html.fragment(id)";
            return Some((sure.into(), "html.url(text)".into()));
        }
        let own = self.constructors.iter().filter(|one| one.owner == ty.name);
        let own = own.map(|Constructor { name, fields, .. }| {
            let fields = fields.iter().map(|(label, ty)| match label {
                Some(label) => format!("{label}: ..."),
                None => ty.name.clone(),
            });
            let fields: Vec<_> = fields.collect();
            match fields.is_empty() {
                true => name.clone(),
                false => format!("{name}({})", fields.join(", ")),
            }
        });
        let calls = self
            .parts
            .iter()
            .filter(|part| part.gives == *ty)
            .map(Part::call);
        let sure: Vec<_> = own.chain(calls).collect();
        let result =
            |part: &&Part| part.gives.name == "Result" && part.gives.args.first() == Some(ty);
        let tried: Vec<_> = self.parts.iter().filter(result).map(Part::call).collect();
        (!sure.is_empty()).then(|| (joined(&sure, "or"), joined(&tried, "or")))
    }

    /// Where a value of a type of the module goes that is no part.
    fn goes(&self, ty: &Term) -> Option<String> {
        let fits = |own: &Term| own == ty || own.name == "List" && own.args.first() == Some(ty);
        let field = self.constructors.iter().find_map(|one| {
            let (label, _) = one.fields.iter().find(|(_, own)| fits(own))?;
            Some(format!("the {} of {}", label.as_ref()?, one.name))
        });
        let calls = self
            .parts
            .iter()
            .filter(|part| part.inputs.iter().any(|(_, own)| own.name == ty.name));
        let calls: Vec<_> = calls.map(Part::call).collect();
        let own = self.types.contains(&ty.name);
        field.or_else(|| (own && !calls.is_empty()).then(|| joined(&calls, "or")))
    }
}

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
            let fields = |one: &&Constructor| {
                one.fields
                    .iter()
                    .any(|(label, _)| label.as_deref() == Some(name))
            };
            let constructor = &self.module.constructors.iter().find(fields)?.name;
            return Some(format!("The {name} of {constructor}"));
        }
        let open = self.around(at)?;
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
            let mut header = own
                .skip(1)
                .take_while(|i| !matches!(self.tokens[*i].1, Equal | Bang));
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
                let last = arguments(self.tokens, own.start + 3)
                    .filter(|_| !rest.is_empty())?
                    .pop()?;
                let inner = part.takes()?.filled(stands, place);
                let mut found = self.find(last, &inner, seen)?;
                if found.holder.is_none() {
                    found.holder = Some(format!("html.{name}"));
                    found.around = Some(place.clone());
                }
                Some(found)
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
pub(super) fn explain(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    own: Range<usize>,
    (wanted, given): (&str, &str),
) -> Option<Result<Diagnostic, String>> {
    let page = self::module();
    let name = &source[own.clone()];
    if given.starts_with("fn(") && name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return Some(Err(format!("{name} needs its values here. Write them after it, as {name}(...).")));
    }
    let (wants, gives) = (Term::read(wanted)?, Term::read(given)?);
    if let ("Page", "String") | ("String", "Page") = (wants.name.as_str(), gives.name.as_str()) {
        return Some(Err(format!(
            "Expected {} and found {}. If both are addresses, write the link in each row: a page or a text becomes an address only as an argument.", wants.name, gives.name
        )));
    }
    if let ([to], [from]) = (&wants.args[..], &gives.args[..])
        && wants.name == "List" && gives.name == "List" && to.name == "Url"
        && ["Page", "String"].contains(&from.name.as_str())
    {
        return Some(Err(format!(
            "Expected a list of addresses and found a List({0}). Write the type of the parameter that takes it, as in items all List({0}).", from.name
        )));
    }
    let at = own.start;
    let first = tokens.iter().position(|t| t.0 as usize == at)?;
    let last = tokens.iter().position(|t| t.2 as usize == own.end)?;
    let range = first..last + 1;
    let reader = Reader {
        module: page,
        source,
        tokens,
    };
    let text = page.text()?;
    let say = |text: String| Some(Err(text));
    // Each of these becomes a part, with something around all of them.
    let written = |why: String, strings: Vec<(Range<usize>, String)>, around: [&str; 2]| {
        let change = strings.into_iter().map(|(one, string)| {
            let to = format!("{}html.{}({string}){}", around[0], text.name, around[1]);
            (
                tokens[one.start].0 as usize..tokens[one.end - 1].2 as usize,
                to,
            )
        });
        respelled("T001", module, source, at, why, change.collect())
    };
    let listing = || {
        let open = reader
            .around(first)
            .filter(|open| tokens[*open].1 == Token::LeftSquare)?;
        let ends = (open + 1..tokens.len()).filter(|end| tokens[*end].1 == Token::RightSquare);
        ends.map(|end| open..end + 1)
            .find(|list| reader.elements(list.clone()).is_some())
    };
    let goes_in = format!("a String goes in as {}", text.call());

    let Some((place, listed)) = wants.place().filter(|(place, _)| page.has(place)) else {
        // `["a", html.br]`: the first element has made it a list of Strings.
        if let (true, Some((place, false))) = (wants.name == "String", gives.place())
            && (place.open() || page.has(place))
            && let Some(list) = listing()
        {
            let before = reader
                .elements(list)?
                .into_iter()
                .take_while(|one| one.start < first);
            let before = before
                .map(|one| (one.clone(), reader.text(&one).to_owned()))
                .collect();
            let why = format!("This list holds parts of a page, and {goes_in}.");
            return Some(Ok(written(why, before, ["", ""]).likely()));
        }
        let ty = match (wants.name.as_str(), wants.args.first()) {
            ("List", Some(inner)) => inner,
            _ => &wants,
        };
        let name = &ty.name;
        let Some((sure, tried)) = page.made(ty) else {
            // Two parts inside a larger type, or a part where any other value goes.
            if let Some((place, stands)) = apart(&wants, &gives) {
                return say(page.repair("This place", None, place, "what stands here", stands));
            }
            let (brief, found) = (wants.brief(), gives.brief());
            if brief.is_none() && found.is_none() {
                return None;
            }
            let (wanted, given) = (
                brief.unwrap_or(wanted.into()),
                found.unwrap_or(given.into()),
            );
            let whole = page
                .parts
                .iter()
                .filter(|part| part.gives == wants && !part.inputs.is_empty());
            let whole =
                whole.map(|part| format!(" {} gives {name}, for a whole page.", part.call()));
            let whole: Vec<_> = whole.filter(|_| gives.place().is_some()).collect();
            return say(format!(
                "Expected {wanted} and found {given}.{}",
                whole.concat()
            ));
        };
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
            "Expected {name} and found {what}. Write {sure}.{tried}"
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
        let Some(all) =
            all.filter(|all| all.iter().all(|one| tokens[one.start].1 != Token::DotDot))
        else {
            return say(format!(
                "{name} takes parts, and this is a list of {} values. Write an equation that gives {} for each of them.",
                inner.name,
                text.call()
            ));
        };
        let strings: Vec<_> = all.into_iter().filter(|one| !reader.part(one)).collect();
        let alone = strings.len() == 1;
        // An Int needs its digits. Only a number and a name have one way to write them.
        let string = |one: &Range<usize>| match &tokens[one.clone()] {
            [(_, Token::String { .. }, _)] => Some((true, reader.text(one).to_owned())),
            [(_, Token::Int { .. }, _)] => Some((true, format!("\"{}\"", reader.text(one)))),
            [(_, Token::Name { name }, _)] if inner.name == "Int" => {
                alone.then(|| (false, format!("f\"${name}:d\"")))
            }
            _ if inner.name == "Int" => None,
            _ => Some((false, reader.text(one).to_owned())),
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
        let around = if listed && bare { ["[", "]"] } else { ["", ""] };
        let done = written(why, strings.into_iter().zip(found).collect(), around);
        return Some(Ok(if certain { done.known() } else { done.likely() }));
    }
    if inner.name == "List" && *inner != gives {
        let one = reader.elements(range.clone()).filter(|all| all.len() == 1);
        let one = one.map_or("one element of this list", |all| reader.text(&all[0]));
        return say(format!(
            "{name} takes one list, and {one} is a list already. Write it without brackets around it, or as ..rest at the end of the list."
        ));
    }
    let Some((stands, many)) = gives.place() else {
        let start = format!("{name} takes parts, and this is of type {}.", inner.name);
        return say(match page.goes(inner) {
            Some(place) => format!("{start} It goes in {place}."),
            None => format!("{start} Turn it into a String for {}.", text.call()),
        });
    };
    if listed && !many {
        return say(format!(
            "{name} takes a list. Write [{}].",
            shown.unwrap_or("...")
        ));
    }
    if many && !listed {
        let shown = shown.unwrap_or("this");
        return say(format!(
            "{name} takes one list, and {shown} is a list already. Write it as ..rest at the end of the list."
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
    let shown = shown.map_or_else(|| "what stands here".to_owned(), str::to_owned);
    say(page.repair(&name, None, place, &shown, stands))
}

/// A stage of a chain that takes parts, or gets one.
pub(super) fn stage(name: &str, takes: &str, gets: &str) -> Option<String> {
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
        (Some((place, true)), Some((stands, false))) if stands.fits(&place) => {
            format!(
                "{name} takes a list, and the chain gives it one part. Write {name}([...]) around that part."
            )
        }
        (Some((place, _)), Some((stands, _))) => {
            page.repair(name, None, &place, "what the chain gives it", &stands)
        }
        (Some(_), None) if gets.name == "String" => format!(
            "{name} takes parts, and the chain gives it a String. Write {name}([{}]).",
            text.call()
        ),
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

/// A call of the module with another number of values.
pub(super) fn arity(tokens: &[Spanned], at: usize) -> Option<String> {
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
    let made = part
        .inputs
        .iter()
        .filter_map(|(name, ty)| Some((name, page.made(ty)?.0)));
    let made: Vec<_> = made
        .map(|(name, sure)| format!(" For {name} write {sure}."))
        .collect();
    Some(format!(
        "{} takes {} values, and this call has {given}.{}",
        part.call(),
        part.inputs.len(),
        made.concat()
    ))
}

/// What a hole needs, in the names of the parts.
pub(crate) fn hole(ty: &str) -> Option<String> {
    let page = module();
    let ty = Term::read(ty)?;
    let Some((place, listed)) = ty.place().filter(|(place, _)| page.has(place)) else {
        return ty.brief();
    };
    let taken = page.taken(place);
    Some(if listed {
        format!("a list of {taken}")
    } else {
        taken
    })
}

/// A type in the scope of a hole.
pub(crate) fn brief(ty: &str) -> Option<String> {
    Term::read(ty)?.brief()
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(page: &Module, holder: &str, child: &str) -> Option<String> {
        let (outer, inner) = (page.part(holder)?.takes()?, page.part(child)?.stands()?);
        let names = [holder, child].map(|name| format!("html.{name}"));
        (!outer.fits(inner)).then(|| page.repair(&names[0], None, outer, &names[1], inner))
    }

    /// An element of a list that nobody has written a sentence for.
    #[test]
    fn a_new_element_is_in_the_sentences_from_the_start() {
        let menu = "
pub fn menu(children: List(Node(InList(links), act))) -> Node(Inside(FlowContent, links), act) {
  Element(\"menu\", placed(children))
}
pub fn time(children: List(Node(Inside(PhrasingContent, links), act))) -> Node(Inside(kind, links), act) {
  Element(\"time\", placed(children))
}
";
        let page = Module::read(&format!("{}{menu}", aiv_standard::HTML));
        let says = |holder, child| refused(&page, holder, child).unwrap();
        assert_eq!(
            says("div", "li"),
            "html.div cannot hold html.li. Put html.li in html.menu, html.ol or html.ul."
        );
        assert_eq!(
            says("menu", "p"),
            "html.menu cannot hold html.p. Put html.p in html.li."
        );
        assert!(
            says("p", "menu").ends_with("strong, sub, sup, text, time."),
            "{}",
            says("p", "menu")
        );
        assert!(refused(&page, "p", "time").is_none());
    }

    /// Every pair that the types refuse has a repair, and what it offers does fit.
    #[test]
    fn every_refused_pair_has_a_repair() {
        let page = module();
        let mut kinds: BTreeSet<&str> = BTreeSet::new();
        let elements: Vec<_> = page
            .content()
            .filter(|part| part.takes().is_some())
            .collect();
        for holder in &elements {
            for child in page.content() {
                let Some(text) = refused(page, &holder.name, &child.name) else {
                    continue;
                };
                let kind = ["Put ", "Take ", " goes in ", "It takes only "]
                    .iter()
                    .find(|kind| text.contains(*kind));
                assert!(kind.is_some(), "{text}");
                kinds.extend(kind);
                assert!(
                    !text.contains("Node") && !text.contains("Content") && !text.contains("Links"),
                    "{text}"
                );
                if let Some((_, offered)) = text.split_once(" in html.") {
                    for name in offered
                        .trim_end_matches('.')
                        .split([',', ' '])
                        .filter_map(|word| word.strip_prefix("html.").or(Some(word)))
                    {
                        let Some(between) = page.part(name) else {
                            continue;
                        };
                        assert!(
                            between.takes().unwrap().fits(child.stands().unwrap()),
                            "{text}"
                        );
                    }
                }
            }
        }
        assert_eq!(kinds.len(), 4, "{kinds:?}");
    }
}
