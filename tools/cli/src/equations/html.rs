//! What to write when a part of a page does not fit. Everything here comes from the
//! definitions of `aiv/html`: what an element takes, where a part stands and which element
//! goes between two of them. So a new element is in these sentences from the start.
use crate::{Diagnostic, repair::Evidence};
use aiv_core::{
    ast::{
        Definition, TypeAst, TypeAstConstructorName, TypedExpr, TypedFunction, TypedModule,
        visit::{self, Visit},
    },
    type_::{
        ModuleValueConstructor, Type, TypeVar, ValueConstructorVariant, collapse_links,
        printer::Printer,
    },
};
use aiv_transition::show::Message;
use std::sync::{Arc, OnceLock};

pub(crate) mod alone;
pub(crate) mod named;
mod refused;
pub(super) use refused::{arity, explain, header, several, stage};

pub(crate) const MODULE: &str = "aiv/html";
/// The function that makes a part of a String.
pub(crate) const TEXT: &str = "aiv/html.text";
const HINT_FOR: &str = "aiv/html.hint_for";

/// The types that no source writes, with the words that an author reads for them. The name
/// itself stays free for a type of the application, so the printer puts the module in front
/// and `plainly` takes it away.
pub(crate) const SILENT: [(&str, &str); 11] = [
    ("Asked", "Act"),
    ("Local", "Value"),
    ("Target", "ActOrPage"),
    ("Goal", "Page"),
    ("Dressed", "Look"),
    ("Field", "Field"),
    ("Choice", "Choice"),
    ("Secret", "Secret"),
    ("Done", "Done"),
    ("Refusal", "Refusal"),
    ("Case", "Case"),
];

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

    /// Whether this stands wherever `other` does.
    fn covers(&self, other: &Term) -> bool {
        self.open()
            || !other.open()
                && self.name == other.name
                && self.args.iter().zip(&other.args).all(|(a, b)| a.covers(b))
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

    /// A type of the checked program. Only the parts of this module have a place.
    fn typed(ty: &Arc<Type>) -> Term {
        let (name, args) = match collapse_links(ty.clone()).as_ref() {
            Type::Named { module, name, .. } if name == "Node" && module != MODULE => {
                ("other".into(), vec![])
            }
            Type::Named {
                name, arguments, ..
            } => (name.to_string(), arguments.clone()),
            Type::Tuple { elements } => ("#".into(), elements.clone()),
            Type::Fn { .. } => ("other".into(), vec![]),
            Type::Var { type_ } => match &*type_.borrow() {
                TypeVar::Unbound { id } | TypeVar::Generic { id } => (format!("v{id}"), vec![]),
                TypeVar::Link { .. } => ("other".into(), vec![]),
            },
        };
        let args = args.iter().map(Term::typed).collect();
        Term { name, args }
    }

    /// Whether this place takes the kind of part that `stands` leaves open.
    fn follows(&self, stands: &Term) -> bool {
        match (self.args.as_slice(), stands.args.as_slice()) {
            ([kind, _, ..], [own, _, ..]) => kind.open() && kind == own,
            _ => false,
        }
    }

    /// The type as an author reads it, without the place of a part.
    fn plain(&self) -> Term {
        let skip = usize::from(self.name == "Node" && self.args.len() == 1);
        let args = self.args[skip..].iter().map(Term::plain).collect();
        Term {
            name: self.name.clone(),
            args,
        }
    }

    /// The place of a part, and whether it is a list of parts.
    fn place(&self) -> Option<(&Term, bool)> {
        match (self.name.as_str(), self.args.as_slice()) {
            ("Node", [place]) => Some((place, false)),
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

/// What a function takes and gives of a page. The signature that an author reads does not
/// say it, and `rules` does.
#[derive(Clone, Default)]
pub(crate) struct Places {
    takes: Vec<(String, Term)>,
    gives: Option<Term>,
}

/// Whether an element takes a value of this type as its parts.
/// A part or a list of them.
fn gives_parts(ty: &Arc<Type>) -> bool {
    Term::typed(ty).place().is_some()
}

pub(super) fn is_list_of_parts(ty: &Arc<Type>) -> bool {
    Term::typed(ty).place().is_some_and(|(_, listed)| listed)
}

/// Where a part of this type goes, for a sentence that has named the type.
pub(crate) fn destination(ty: &Arc<Type>) -> String {
    let ty = Term::typed(ty);
    let place = ty.place().map(|(place, _)| module().goes_in(place, None));
    place.map_or_else(String::new, |place| format!(", which goes in {place}"))
}

pub(crate) fn places(fun: &TypedFunction) -> Places {
    let place = |ty: &Arc<Type>| Term::typed(ty).place().map(|(place, _)| place.clone());
    let takes = fun.arguments.iter().filter_map(|arg| {
        let name = arg.get_variable_name().map_or("_", |name| name.as_str());
        Some((name.to_owned(), place(&arg.type_)?))
    });
    Places {
        takes: takes.collect(),
        gives: place(&fun.return_type),
    }
}

/// A type of the checked program, for its printer, without the place of a part.
pub(crate) fn plain(ty: &Type) -> Arc<Type> {
    let all = |types: &[Arc<Type>]| types.iter().map(|ty| plain(ty)).collect::<Vec<_>>();
    Arc::new(match ty {
        Type::Named {
            publicity,
            package,
            module,
            name,
            arguments,
            inferred_variant,
        } => {
            let skip = usize::from(module == MODULE && name == "Node" && arguments.len() == 1);
            Type::Named {
                publicity: *publicity,
                package: package.clone(),
                module: module.clone(),
                name: name.clone(),
                arguments: all(&arguments[skip..]),
                inferred_variant: *inferred_variant,
            }
        }
        Type::Fn { arguments, return_ } => Type::Fn {
            arguments: all(arguments),
            return_: plain(return_),
        },
        Type::Tuple { elements } => Type::Tuple {
            elements: all(elements),
        },
        Type::Var { type_ } => match &*type_.borrow() {
            TypeVar::Link { type_ } => return plain(type_),
            _ => ty.clone(),
        },
    })
}

/// The same for the text of a type that names a place.
pub(crate) fn plainly(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("Node(") {
        let (before, inner) = rest.split_at(at + "Node".len());
        out += before;
        rest = inner;
        let mut depth = 0i32;
        let end = inner.char_indices().find(|(_, c)| {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            depth == 0
        });
        if let Some((end, _)) = end
            && Term::read(&inner[1..end]).is_some_and(|place| place.open() || module().has(&place))
        {
            rest = &inner[end + 1..];
        }
    }
    out += rest;
    for (name, words) in SILENT {
        out = out.replace(&format!("html.{name}"), words);
    }
    out
}

/// A type of the checked program as an author reads it.
pub(crate) fn shown(printer: &mut Printer, ty: &Type) -> String {
    plainly(&printer.print_type(&plain(ty)))
}

/// Whether a printed type names one that no source writes.
fn silent(text: &str) -> bool {
    let own = |(name, _): &(&str, &str)| text.contains(&format!("html.{name}"));
    SILENT.iter().any(own)
}

/// Whether a printed type names a place of the module.
pub(crate) fn mentioned(text: &str) -> bool {
    let word = |c: char| !c.is_alphanumeric();
    text.contains("Node(") && text.split(word).any(|word| module().hides(word))
}

/// A refusal as an author reads it. What the Kit says about a part has used its place by now.
/// In a module that builds no page, only the names of the places tell such a type from one of
/// the application.
pub(crate) fn told(mut error: Diagnostic, page: bool) -> Diagnostic {
    let mentioned = |text: &str| mentioned(text) || silent(text) || page && text.contains("Node(");
    if mentioned(&error.message) {
        error.message = Message::compiler(&plainly(&error.message));
    }
    let evidence = error
        .cause
        .as_mut()
        .and_then(|cause| cause.evidence.as_mut());
    if let Some(Evidence::Contract(contract)) = evidence
        && let Some(fields) = contract.as_object_mut()
    {
        for value in fields.values_mut() {
            if let Some(text) = value.as_str().filter(|text| mentioned(text)) {
                *value = plainly(text).into();
            }
        }
    }
    error
}

/// A field of a public constructor, as an author reads it.
pub(crate) fn field(ast: &TypeAst) -> String {
    Term::of(ast).plain().to_string()
}

/// Whether this public type only says where a part may stand, or has another name in a signature.
pub(crate) fn hidden(name: &str) -> bool {
    let other = |(own, words): &(&str, &str)| *own == name && own != words;
    SILENT.iter().any(other) || module().hides(name)
}

/// Whether this function is an element that takes one list and nothing else.
pub(crate) fn element(key: &str) -> bool {
    let name = key
        .strip_prefix(MODULE)
        .and_then(|rest| rest.strip_prefix('.'));
    let part = name.and_then(|name| module().part(name));
    part.is_some_and(|part| part.inputs.len() == 1 && part.takes().is_some())
}

/// What each of these functions takes and where its part goes, by the key and the name that
/// the reader sees. Functions with the same rule share a line. `whole` is the list of the
/// module, in which the other lines already say where a part goes.
pub(crate) fn rules<'a>(
    functions: impl IntoIterator<Item = (&'a str, String, &'a Places)>,
    whole: bool,
) -> Vec<String> {
    module().rules(functions, whole)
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
        let (_, own) = &self.inputs[self.held()?];
        own.place().map(|(place, _)| place)
    }

    /// Which input has its parts: the last one, or the one before the settings of a group.
    fn held(&self) -> Option<usize> {
        let place = |i: usize| self.inputs.get(i)?.1.place().map(|(place, _)| place);
        let last = self.inputs.len().checked_sub(1)?;
        place(last)?;
        let before = last
            .checked_sub(1)
            .filter(|i| place(*i).is_some_and(in_form));
        Some(before.unwrap_or(last))
    }

    /// Whether it stands only in a form.
    fn asks(&self) -> bool {
        self.stands().is_some_and(in_form)
    }

    /// Whether it stands only in a popover or a dialog.
    fn closes(&self) -> bool {
        self.stands().and_then(in_box) == Some(true)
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

/// What stands around a place, unless anything can: whether it can be pressed and whether a
/// form is around it.
fn beside(place: &Term) -> Option<&[Term; 2]> {
    let around = place.args.last().filter(|around| around.name == "Around")?;
    around.args.as_slice().try_into().ok()
}

fn in_form(place: &Term) -> bool {
    beside(place).is_some_and(|[_, form]| form.name == "InForm")
}

/// Whether only a group of a form takes what stands here, or this is inside of one.
fn chosen(place: &Term) -> bool {
    let group = beside(place).and_then(|[_, form]| form.args.first());
    group.is_some_and(|group| group.name == "InChoices")
}

/// Whether only one kind of element takes what stands here, such as the size of an image. It is
/// no answer for any other place.
fn setting(place: &Term) -> bool {
    let own = |own: &Term| matches!(own.name.as_str(), "InCell" | "InGroup" | "WithName");
    matches!(
        place.name.as_str(),
        "InControl" | "NoContent" | "InDetails" | "InFieldset" | "InDrawing"
    ) || place.args.get(1).is_some_and(own)
}

/// Whether what stands or is taken here is in a popover or a dialog, or is in none.
fn in_box(place: &Term) -> Option<bool> {
    let [press, _] = beside(place)?;
    let named = press.args.first().filter(|own| !own.open())?;
    Some(named.name == "InBox")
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
pub(super) fn joined(names: &[String], word: &str) -> String {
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

    /// Text and elements. An attribute stands anywhere, so its place is open. `named_by` is one that
    /// the judge places, and no String ever means it.
    fn content(&self) -> impl Iterator<Item = &Part> {
        self.parts
            .iter()
            .filter(|part| part.name != "named_by" && part.stands().is_some_and(|place| !place.open()))
    }

    /// The same for this place. What stands only in a form or sets one element is no answer
    /// anywhere else.
    fn known(&self, place: &Term) -> impl Iterator<Item = &Part> {
        let (asked, closed) = (in_form(place), in_box(place) == Some(true));
        self.content().filter(move |part| {
            let stands = part.stands().unwrap();
            (asked || !part.asks())
                && (closed || !part.closes())
                && (chosen(place) || !chosen(stands))
                && (!setting(stands) || stands.fits(place))
        })
    }

    fn fitting(&self, place: &Term) -> Vec<&Part> {
        self.known(place)
            .filter(|part| part.stands().unwrap().fits(place))
            .collect()
    }

    /// Whether a type is only a word for a place.
    fn hides(&self, name: &str) -> bool {
        fn within(place: &Term, name: &str) -> bool {
            !place.open() && (place.name == name || place.args.iter().any(|arg| within(arg, name)))
        }
        let parts = self.parts.iter();
        let parts = parts.flat_map(|part| part.stands().into_iter().chain(part.takes()));
        let fields = self.constructors.iter().flat_map(|one| &one.fields);
        let fields = fields.filter_map(|(_, own)| own.place().map(|(place, _)| place));
        parts.chain(fields).any(|place| within(place, name))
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

    /// The elements that a button in them can close.
    fn boxes(&self) -> Vec<String> {
        let takes = |part: &&Part| part.takes().and_then(in_box) == Some(true);
        let boxes = self.content().filter(takes);
        boxes.map(|part| format!("html.{}", part.name)).collect()
    }

    /// The groups of a form, which take choices.
    fn groups(&self) -> String {
        let takes = |part: &&Part| part.takes().is_some_and(chosen);
        let groups: Vec<_> = self.content().filter(takes).collect();
        named(&groups, "", "")
    }

    /// What a place takes, by the names of its parts or of the ones that it leaves out.
    fn taken(&self, place: &Term, holder: Option<&str>) -> String {
        // The two kinds of image share a place. A drawing in the page has no file left to load.
        if place.name == "NoContent" {
            match holder {
                Some("inline") => return "html.size".into(),
                Some("img") => {}
                _ => return "html.size or, for html.img only, html.lazy".into(),
            }
        }
        let fitting = self.fitting(place);
        let others: Vec<_> = self
            .known(place)
            .filter(|part| !part.stands().unwrap().fits(place))
            .collect();
        match others.len() < fitting.len() {
            true => named(&others, "every part except ", "every part except these"),
            false => named(&fitting, "", "these parts"),
        }
    }

    /// The elements that take a part of this kind, and the fields of the document.
    fn goes_in(&self, stands: &Term, child: Option<&str>) -> String {
        if stands.name == "NoContent" {
            match child {
                Some("lazy") => return "html.img".into(),
                Some("size") => {}
                _ => return "html.img or, for html.size only, html.inline".into(),
            }
        }
        if stands.open() {
            return "the list of any element".to_owned();
        }
        if chosen(stands) {
            return format!("the list of {}", self.groups());
        }
        if in_form(stands) {
            return "html.form, in the list that its function gives".to_owned();
        }
        if in_box(stands) == Some(true) {
            return format!("the list of {}", joined(&self.boxes(), "or"));
        }
        // One part, and no list of them.
        let alone = |part: &&Part| {
            let mut places = part.inputs.iter().filter_map(|(_, input)| input.place());
            places.any(|(place, listed)| !listed && place == stands)
        };
        let alone: Vec<_> = self.parts.iter().filter(alone).collect();
        if !alone.is_empty() {
            return format!("{}, before its list", named(&alone, "", ""));
        }
        // What a form takes comes from its function, and its message says so.
        let known: Vec<_> = match setting(stands) {
            true => self.content().collect(),
            false => self.known(stands).collect(),
        };
        let elements = known.into_iter().filter(|part| {
            part.takes()
                .is_some_and(|own| setting(stands) || !in_form(own))
        });
        let (take, others): (Vec<_>, Vec<_>) =
            elements.partition(|part| part.takes().is_some_and(|takes| takes.fits(stands)));
        let elements = match others.len() < take.len() {
            true => named(
                &others,
                "every element except ",
                "every element except these",
            ),
            false => named(&take, "", "these elements"),
        };
        let fields = self.constructors.iter().filter_map(|one| {
            let takes = |own: &Term| own.place().is_some_and(|(place, _)| place.fits(stands));
            let fields = one.fields.iter().filter(|(_, own)| takes(own));
            let fields: Vec<_> = fields.filter_map(|(label, _)| label.clone()).collect();
            (!fields.is_empty())
                .then(|| format!("{} of {}, and in ", joined(&fields, "and"), one.name))
        });
        fields.collect::<String>() + &elements
    }

    fn rules<'a>(
        &self,
        functions: impl IntoIterator<Item = (&'a str, String, &'a Places)>,
        whole: bool,
    ) -> Vec<String> {
        // The words for one function and for several, the rest of the line and the names. The
        // elements share a line of their own, where only the first one needs the module.
        let mut found: Vec<([&str; 2], String, bool, Vec<String>)> = Vec::new();
        let mut add = |verbs: [&'static str; 2], text: String, kit: bool, name: &str| {
            let same = |(own, rest, other, _): &&mut ([&str; 2], String, bool, Vec<String>)| {
                *own == verbs && *rest == text && *other == kit
            };
            match found.iter_mut().find(same) {
                Some((.., names)) => names.push(name.to_owned()),
                None => found.push((verbs, text, kit, vec![name.to_owned()])),
            }
        };
        let (takes, goes) = (["takes", "take"], ["goes in", "go in"]);
        for (key, name, places) in functions {
            let own = key
                .strip_prefix(MODULE)
                .and_then(|rest| self.part(rest.strip_prefix('.')?));
            if let Some(part) = own {
                let short = part.name.as_str();
                match (part.stands(), part.takes()) {
                    // A link takes what its own place takes.
                    (Some(stands), Some(place)) if place.follows(stands) => {
                        let less = self.fitting(stands).into_iter();
                        let less = less.filter(|part| {
                            let stands = part.stands().unwrap();
                            !stands.fits(place) && !setting(stands)
                        });
                        let less = named(&less.collect::<Vec<_>>(), "", "these");
                        add(
                            takes,
                            format!("what its own place takes, except {less}"),
                            true,
                            short,
                        );
                    }
                    (_, Some(place))
                        if in_form(place) && !part.asks() && part.inputs.len() == 2 =>
                    {
                        add(
                            takes,
                            "the name of a function that gives the list, see --acts".into(),
                            true,
                            short,
                        )
                    }
                    // The judge excludes other labelable controls anywhere in the label.
                    (_, Some(place)) if short == "toggle" => {
                        let label: Vec<_> = self.fitting(place).into_iter()
                            .filter(|part| part.name != "progress")
                            .collect();
                        add(takes, named(&label, "", "these parts"), true, short)
                    }
                    (_, Some(place)) => add(takes, self.taken(place, Some(short)), true, short),
                    (Some(stands), None) if stands.open() => {
                        add(goes, self.goes_in(stands, Some(short)), true, short)
                    }
                    _ => {}
                }
                // Of the whole module the line of the element says it, except for these.
                let boxed = |place: &Term| in_box(place) == Some(true);
                let own = |place: &Term| {
                    let control = matches!(place.name.as_str(), "InControl" | "NoContent");
                    boxed(place) || chosen(place) || setting(place) && !control
                };
                let stands = part.stands().filter(|stands| !stands.open());
                if let Some(stands) = stands.filter(|stands| !whole || own(stands)) {
                    let holders = self
                        .content()
                        .filter(|part| part.takes().is_some_and(|takes| takes.fits(stands)));
                    if own(stands) || holders.count() <= 4 {
                        add(goes, self.goes_in(stands, Some(short)), true, short);
                    }
                }
                continue;
            }
            let several = places.takes.len() > 1;
            for (input, place) in &places.takes {
                let input = if several {
                    format!(" in {input}")
                } else {
                    String::new()
                };
                add(takes, self.taken(place, None) + &input, false, &name);
            }
            if let Some(stands) = &places.gives {
                add(goes, self.goes_in(stands, None), false, &name);
            }
        }
        let line = |(verbs, text, kit, names): ([&str; 2], String, bool, Vec<String>)| {
            let start = if kit {
                format!("html.{}", names.join(" "))
            } else {
                names.join(", ")
            };
            format!("{start} {} {text}", verbs[usize::from(names.len() > 1)])
        };
        found.into_iter().map(line).collect()
    }

    /// The function that turns a String into a part.
    fn text(&self) -> Option<&Part> {
        self.content().find(|part| {
            let line = |place: &Term| place.name == "Inside" && !setting(place);
            let line = part.stands().is_some_and(line);
            line && matches!(&part.inputs[..], [(_, input)] if input.name == "String")
        })
    }

    /// The element that takes no part of the kind that `gives` brings with it, however deep,
    /// if that is all that keeps the two apart, and what the part brings.
    /// It is the one that holds the part, or else the first that can be around it.
    fn within(&self, holder: &str, place: &Term, gives: &Term) -> Option<(&Part, String)> {
        let (inner, outer) = (beside(gives)?, beside(place)?);
        let kind = |term: &Term| term.args[..term.args.len() - 1].to_vec();
        let same = place.name == gives.name
            && kind(place).iter().zip(&kind(gives)).all(|(a, b)| a.fits(b));
        let at = (0..inner.len()).find(|at| !inner[*at].fits(&outer[*at]));
        let at = at.filter(|_| same)?;
        // This element has the mark in what it takes, and not where it stands itself.
        let marks = |place: Option<&Term>| {
            let around = place.and_then(beside);
            // A group inside the form makes no other form.
            let same = |own: &Term| match own.name.as_str() {
                "InForm" => own.name == outer[at].name,
                _ => *own == outer[at],
            };
            around.is_some_and(|around| same(&around[at]))
        };
        let whole = |part: &&Part| {
            let around = part.takes().and_then(beside);
            around.is_some_and(|around| around.iter().zip(outer).all(|(a, b)| a.fits(b)))
        };
        let refusing = || {
            let all = self.content();
            all.filter(|part| marks(part.takes()) && !marks(part.stands()))
        };
        let own = |part: &&Part| holder.strip_prefix("html.") == Some(&part.name);
        let refusing = (refusing().find(own))
            .or_else(|| refusing().find(whole))
            .or_else(|| refusing().next())?;
        let brings = match &inner[1] {
            form if form.open() => "html.a",
            form if form.name == "InForm" => "A control",
            _ => "html.form or html.button",
        };
        Some((refusing, brings.to_owned()))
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
        if chosen(gives) && !beside(place).is_some_and(|[_, form]| form.open()) {
            return match chosen(place) {
                true => {
                    format!("The values of {child} are of another type than the field of {holder}.")
                }
                false => format!("{child} goes in {} only, however deep.", self.groups()),
            };
        }
        if in_form(gives) && beside(place).is_some_and(|[_, form]| form.name == "NoForm") {
            let own = holder
                .strip_prefix("html.")
                .and_then(|name| self.part(name));
            if own.is_some_and(Part::asks) {
                return format!(
                    "{child} cannot stand inside {holder}, which a person does not always see. Put it beside that."
                );
            }
            let alone = match child {
                "html.submit" | "html.choose" => {
                    " To ask something by itself, write html.button(act, [...])."
                }
                _ => "",
            };
            return format!(
                "{child} goes in html.form only, in the list that its function gives.{alone}"
            );
        }
        if in_box(gives) == Some(true) && in_box(place) == Some(false) {
            let boxes = joined(&self.boxes(), "or");
            return format!(
                "{child} goes in {boxes} only, however deep, and closes the one around it."
            );
        }
        if let Some((outer, inner)) = self.within(holder, place, gives) {
            // The part itself says more than what it can hold.
            let own = child.strip_prefix("html.").and_then(|name| self.part(name));
            let own = own.filter(|part| part.stands().and_then(beside).is_some());
            let inner = own.map_or(inner, |part| format!("html.{}", part.name));
            if (outer.name.as_str(), inner.as_str()) == ("form", "html.button") {
                return "html.button is a form of its own, and no form stands inside another one. Take it out, or write html.submit([...]) for a button of this form.".into();
            }
            return format!(
                "{inner} cannot stand inside html.{}, however deep. Take one of them out.",
                outer.name
            );
        }
        if setting(place) && child == "html.hint_for" {
            return format!(
                "{child} goes in the list of the form, beside the control, and says where the hint shows. The words of the hint stand in the settings, as in html.hint(\"At most 80 letters\")."
            );
        }
        let start = format!("{holder} cannot hold {child}.");
        // It stands in the list of a few elements and nowhere else.
        if setting(gives) && gives.name != "InControl" {
            let target = self.goes_in(gives, child.strip_prefix("html."));
            return format!("{start} {child} goes in {target}.");
        }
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
        let stands = holder
            .strip_prefix("html.")
            .and_then(|name| self.part(name)?.stands());
        // Nothing takes the place of an image or a control.
        let wrapper = !setting(place);
        let mut instead = around.or(stands).filter(|_| wrapper);
        let mut instead = instead.take().map(holding).unwrap_or_default();
        // The place may be known only in part. An element that stands in fewer places than
        // another one of them could be wrong there.
        let all = instead.clone();
        instead.retain(|part| {
            let own = part.stands().unwrap();
            let wider = |other: &&Part| {
                let stands = other.stands().unwrap();
                stands.covers(own) && !own.covers(stands)
            };
            !all.iter().any(wider)
        });
        if !instead.is_empty() {
            let (inner, outer) = match holder == child {
                true => (format!("the inner {child}"), format!("the outer {holder}")),
                false => (child.to_owned(), holder.to_owned()),
            };
            return format!(
                "{start} Take {inner} out, or replace {outer} with {}. {holder} takes {}.",
                named(&instead, "", "one of these"),
                self.taken(place, holder.strip_prefix("html."))
            );
        }
        let anywhere = Term {
            name: "any".into(),
            args: Vec::new(),
        };
        let holders = holding(&anywhere);
        match holders.len() {
            1..=4 => {
                // A phrase does not start a sentence.
                let child = if child.contains(' ') { "It" } else { child };
                format!("{start} {child} goes in {}.", named(&holders, "", ""))
            }
            _ => format!(
                "{start} Take {child} out. Here {holder} takes {}.",
                self.taken(place, holder.strip_prefix("html."))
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
        if ty.name == "Goal" {
            let sure = "a page of the program, such as Home. An act leads nowhere else";
            return Some((sure.into(), String::new()));
        }
        if ty.name == "Dressed" {
            let sure = "a value of the type Look in the module whose form is in contracts/looks/, as in html.look(Card)";
            return Some((sure.into(), String::new()));
        }
        // And what a form or a button asks. See crate::acts.
        if matches!(ty.name.as_str(), "Asked" | "Target") {
            let page = if ty.name == "Target" {
                " or a page"
            } else {
                ""
            };
            let sure = format!(
                "an act{page} of the program. An act is a value of the type Act in the module whose form is in contracts/acts/, as in html.button(Delete(task.id), \"Delete\")"
            );
            return Some((sure, String::new()));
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
        // One that takes such a value first is no way to get one.
        let from = |part: &&Part| part.inputs.iter().all(|(_, input)| input != ty);
        // A choice has the type of its field. A part has a place, and any other part is no way to it.
        let gives = |part: &&Part| match ty.name.as_str() {
            "Choice" => part.gives.name == ty.name,
            _ => part.gives == *ty,
        };
        let calls = self.parts.iter().filter(gives);
        let calls = calls.filter(from).map(Part::call);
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

/// The first text without a word where a person hears one: the name of a part, or what
/// stands for an image. Or the first line of a case that no page can have.
struct Blank(Option<(u32, String)>);

impl<'ast> Visit<'ast> for Blank {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let TypedExpr::Call { fun, arguments, .. } = expr
            && let Some((at, why)) = wordless(fun)
            && let Some(TypedExpr::String {
                value, location, ..
            }) = arguments.get(at).map(|arg| &arg.value)
            && value.trim().is_empty()
        {
            self.0.get_or_insert((location.start, why));
        }
        if let TypedExpr::Call { fun, arguments, .. } = expr
            && crate::effects::function_name(fun).is_some_and(|key| key == HINT_FOR)
            && let Some(parts) = arguments.get(1)
            && let TypedExpr::String { location, .. } = alone::inside(&parts.value)
        {
            let why = "html.hint_for holds the place of a hint and shows nothing without one. Write the words of the hint in the settings of the control, as in ui.input(title, \"Title\", [html.hint(\"At most 80 signs.\")]).";
            self.0.get_or_insert((location.start, why.into()));
        }
        if self.0.is_none() {
            self.0 = unread_lines(expr);
        }
        visit::visit_typed_expr(self, expr);
    }
}

/// Which value of this function or constructor needs words, and what to write in place of a
/// blank text.
fn wordless(fun: &TypedExpr) -> Option<(usize, String)> {
    let alt = match fun {
        TypedExpr::Var { constructor, .. } => matches!(&constructor.variant,
            ValueConstructorVariant::Record { name, module, .. } if name == "Alt" && module == MODULE),
        TypedExpr::ModuleSelect {
            constructor: ModuleValueConstructor::Record { name, .. },
            module_name,
            ..
        } => name == "Alt" && module_name == MODULE,
        _ => false,
    };
    if alt {
        return Some((0, "Alt needs the words that a person hears in place of the image. Write them, or write Decoration if the image adds nothing to the page.".into()));
    }
    let key = crate::effects::function_name(fun)?;
    let own = |module: &str| key.strip_prefix(module)?.strip_prefix('.');
    // A control of aiv/ui has the name of the one that it is made of.
    let (from, name) = match own(crate::base::MODULE) {
        Some(name) => ("ui", name),
        None => ("html", own(MODULE)?),
    };
    let part = module().part(name)?;
    let label = part.inputs.iter().position(|(input, _)| input == "label");
    let text =
        matches!(name, "option" | "wrong" | "refused" | "done").then(|| part.inputs.len() - 1);
    let text = text.or(matches!(name, "sign_in" | "label" | "progress").then_some(0));
    Some(match (label, text) {
        (Some(0), _) => (
            0,
            format!(
                "{from}.{name} needs the name that a person hears for it, as in {from}.{name}(\"Contents\", [...])."
            ),
        ),
        (Some(at), _) => (
            at,
            format!(
                "{from}.{name} needs the words that stand beside it and that a person hears for it, as in {from}.{name}(title, \"Title\", ...)."
            ),
        ),
        (None, Some(at)) => (at, format!("html.{name} needs words that a person reads.")),
        (None, None) => return None,
    })
}

/// Refuse a text without a word that stands in the source. One from data has none at run
/// time, and then `html.render` leaves the attribute out.
pub(crate) fn blank(module: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    let mut found = Blank(None);
    found.visit_typed_module(ast);
    match found.0 {
        Some((at, why)) => Err(Diagnostic::at("T001", module, at, why)),
        None => Ok(()),
    }
}

/// The words with which a line of a case can begin, with a name and without one.
fn words(list: &str) -> Vec<&'static str> {
    let (_, rest) = aiv_standard::HTML
        .split_once(&format!("\nconst {list} = ["))
        .expect("a list of aiv/html");
    let (list, _) = rest.split_once(']').expect("the end of a list");
    list.split('"').skip(1).step_by(2).collect()
}

/// What is wrong with a line of a case, as `word` of aiv/html says it at run time.
fn misfit(line: &str) -> Option<&'static str> {
    let line = line.split_ascii_whitespace().collect::<Vec<_>>();
    let line = line.strip_prefix(&["no"]).unwrap_or(&line);
    let role = line.first().copied().unwrap_or_default();
    let name = line.get(1).copied();
    if role == "heading" {
        let level = name.is_some_and(|level| matches!(level, "1" | "2" | "3" | "4" | "5" | "6"));
        return (!level).then_some("level");
    }
    match (words("with_name").contains(&role), name) {
        (true, None) if role == "text" => Some("wordless"),
        (true, _) => None,
        (_, name) if words("without_name").contains(&role) => name.and(Some("nameless")),
        _ => Some("role"),
    }
}

/// Why a line of a case can say nothing about a page.
pub(crate) fn unfit(why: &str, line: &str) -> String {
    let line = line.trim();
    let own = line.strip_prefix("no ").unwrap_or(line);
    let (role, name) = own.split_once(' ').unwrap_or((own, ""));
    let shown = crate::judge::quoted(line);
    match why {
        "empty" => "This case has no line, so it would hold for every page. Say what a person hears, as in html.expect(page, [\"heading 1 Tasks\", \"button Add\"]).".into(),
        "jump" => format!("{shown} has more than one space more than the line before it. One more space puts a line inside the one above, and the first line has none."),
        "leaf" => format!("{shown} stands inside a line with text, and nothing stands inside a text. Give both the same spaces."),
        "wordless" => format!("{shown} has no words. Write text with the words that a person hears."),
        "level" => format!("A heading has its level, as in \"heading 1 {}\". If the level does not matter, write \"text {0}\".", if name.is_empty() { "Tasks" } else { name }),
        "nameless" if matches!(role, "row" | "listitem") => format!("Nobody hears a name for {role}, so {shown} would never be there. \"item {name}\" is the part of a list or of a table in which a person hears these words."),
        "nameless" => format!("Nobody hears a name for {role}, so {shown} would never be there. Write {role} alone, and what is in it below it with one more space."),
        _ => format!("{shown} begins with no word for a part of a page. aivk judge --tree prints the lines that a case can have. If only the words count, write \"text {own}\"."),
    }
}

/// Refuse a line of a case that stands in the source and that no page could have.
fn unread_lines(expr: &TypedExpr) -> Option<(u32, String)> {
    let TypedExpr::Call { fun, arguments, .. } = expr else {
        return None;
    };
    let own = crate::effects::function_name(fun)?;
    if own.strip_prefix(MODULE) != Some(".expect") {
        return None;
    }
    let TypedExpr::List { elements, tail, .. } = &arguments.get(1)?.value else {
        return None;
    };
    if elements.is_empty() && tail.is_none() {
        return Some((expr.location().start, unfit("empty", "")));
    }
    // The spaces of the line before and whether it is a text, as long as the source has it.
    let mut before = Some(None);
    for element in elements {
        let TypedExpr::String {
            value, location, ..
        } = element
        else {
            before = None;
            continue;
        };
        let depth = value.len() - value.trim_start_matches(' ').len();
        let fault = match before {
            Some(None) if depth > 0 => Some("jump"),
            Some(Some((above, _))) if depth > above + 1 => Some("jump"),
            Some(Some((above, true))) if depth > above => Some("leaf"),
            _ => misfit(value),
        };
        if let Some(why) = fault {
            return Some((location.start, unfit(why, value)));
        }
        let text = value.trim_start().trim_start_matches("no ");
        before = Some(Some((depth, text.starts_with("text "))));
    }
    None
}

/// What a hole needs, in the names of the parts.
pub(crate) fn hole(ty: &str) -> Option<String> {
    let page = module();
    let ty = Term::read(ty)?;
    let Some((place, listed)) = ty.place().filter(|(place, _)| page.has(place)) else {
        return mentioned(&ty.to_string()).then(|| ty.plain().to_string());
    };
    let taken = page.taken(place, None);
    Some(if listed {
        format!("a list of {taken}")
    } else {
        taken
    })
}

/// Whether an element holds only what stands in a line of text, such as `html.p`.
pub(super) fn holds_lines(name: &str) -> bool {
    let takes = module().part(name).and_then(Part::takes);
    takes.is_some_and(|place| {
        place
            .args
            .first()
            .is_some_and(|kind| kind.name == "PhrasingContent")
    })
}

/// The parts that fit a place, each with the place of its own children there.
#[cfg(test)]
pub(crate) fn fitting(place: &str) -> Vec<(&'static str, Option<String>)> {
    let place = Term::read(place).expect("a place");
    let own = |part: &'static Part| {
        let takes = part.takes().zip(part.stands());
        let takes = takes.map(|(takes, stands)| takes.filled(stands, &place).to_string());
        (part.name.as_str(), takes)
    };
    module().fitting(&place).into_iter().map(own).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn refused(page: &Module, holder: &str, child: &str) -> Option<String> {
        let (outer, inner) = (page.part(holder)?.takes()?, page.part(child)?.stands()?);
        let names = [holder, child].map(|name| format!("html.{name}"));
        (!outer.fits(inner)).then(|| page.repair(&names[0], None, outer, &names[1], inner))
    }

    /// An element of a list that nobody has written a sentence for.
    #[test]
    fn a_new_element_is_in_the_sentences_from_the_start() {
        let menu = "
pub fn menu(children: List(Node(InList(around)))) -> Node(Inside(FlowContent, caption, around)) {
  Element(\"menu\", placed(children))
}
pub fn var(children: List(Node(Inside(PhrasingContent, NoCaption, around)))) -> Node(Inside(kind, caption, around)) {
  Element(\"var\", placed(children))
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
            says("p", "menu").ends_with("strong, sub, sup, svg, text, time, var."),
            "{}",
            says("p", "menu")
        );
        assert!(refused(&page, "p", "var").is_none());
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
                let kind = ["Put ", "Take ", " goes in "]
                    .iter()
                    .find(|kind| text.contains(*kind));
                assert!(kind.is_some(), "{text}");
                kinds.extend(kind);
                assert!(
                    ![
                        "Node",
                        "Content",
                        "Links",
                        "Caption",
                        "Around",
                        "InForm",
                        "InControl",
                        "InChoices",
                        "NoChoices",
                        "InButton",
                        "InSummary",
                        "InCell",
                        "InDetails"
                    ]
                    .iter()
                    .any(|word| text.contains(word)),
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
                        let mut places = between.inputs.iter().filter_map(|(_, own)| own.place());
                        let stands = child.stands().unwrap();
                        assert!(places.any(|(place, _)| place.fits(stands)), "{text}");
                    }
                }
            }
        }
        assert_eq!(kinds.len(), 3, "{kinds:?}");
    }
}
