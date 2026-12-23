//! The provider's data as Aiv types, in `NAME.aivl`. Aiv's own parser reads the
//! file, so a type has one spelling. What a type cannot say stands in the form:
//! where the provider has a field, its text for an alternative, and which text
//! says the alternative. Everything that the form leaves out has a default that
//! follows from the names. Recorded replies judge both, in `evidence`.
use super::{CALL, Problem, Res, file::Sheet, form, problem};
use crate::runtime::shape_id;
use aiv_core::ast::{
    CustomType, Definition, RecordConstructorArg, TypeAst, TypeAstConstructorName,
};
use aiv_core::strings::to_snake_case;
use aiv_transition::{input_type, show::Message, type_name};
use std::collections::BTreeSet;

/// The version of the rules below, as a seal names it.
pub fn mark() -> String {
    shape_id("aiv/contract-types/v1")
}

/// Where a value travels. Only an input of a call uses a header or the path.
/// Only a reply has an object whose keys are data. There a field reads the key
/// of an entry, or the whole value beside it.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Body(Option<String>),
    Header(String),
    Path,
    Key,
    Value,
}

/// A field of a record, or one text of a closed set.
#[derive(Clone, Debug)]
pub struct Item {
    pub line: usize,
    /// The field, or the provider's text.
    pub name: String,
    /// What the program calls a text.
    pub constructor: String,
    /// The type as the manifest writes it, and the innermost name in it.
    kind: String,
    pub base: String,
    pub place: Place,
    /// The form says the place or the text. Otherwise it follows from the name.
    pub given: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Decl {
    pub line: usize,
    pub name: String,
    pub set: bool,
    /// The plain type under one that only keeps two inputs apart.
    pub wraps: Option<String>,
    /// A choice: the place of the text that chooses, and the constructor that
    /// carries a text without one of its own. Its alternatives follow it.
    pub by: Option<(String, Option<String>)>,
    /// An alternative of the choice with this name. It is called `Choice.text`.
    pub of: Option<String>,
    /// What the program calls an alternative.
    pub constructor: String,
    /// The form says the text of this alternative.
    pub given: bool,
    /// Nobody has said yet which text chooses. The constructors, for a guess.
    pub open: Vec<String>,
    /// One of its fields is wrong, so nobody can judge the whole.
    pub broken: bool,
    pub items: Vec<Item>,
}

impl Item {
    fn row(&self) -> String {
        match self.kind.as_str() {
            "" => self.name.clone(),
            kind => self.row_as(kind),
        }
    }

    /// The manifest's row with a plain type in place of a wrapped one.
    pub fn row_as(&self, kind: &str) -> String {
        match &self.place {
            Place::Body(Some(place)) => format!("{}:{kind}@{place}", self.name),
            Place::Key => format!("{}:{kind}@{{key}}", self.name),
            Place::Value => format!("{}:{kind}@{{value}}", self.name),
            _ => format!("{}:{kind}", self.name),
        }
    }

    /// What this field states about the provider's data, for a seal.
    pub fn states(&self) -> String {
        match self.kind.is_empty() {
            true => String::new(),
            false => self.travels(&spelled(&self.kind)),
        }
    }

    /// An input as the seal states it: what leaves and where it travels.
    pub fn travels(&self, kind: &str) -> String {
        match &self.place {
            Place::Body(None) => kind.into(),
            Place::Body(Some(place)) => format!("{kind} at {place}"),
            Place::Header(header) => format!("{kind} header {header}"),
            Place::Path => format!("{kind} path"),
            Place::Key => format!("{kind} key"),
            Place::Value => format!("{kind} value"),
        }
    }

    /// The place in the spelling of the form.
    pub fn at(&self) -> String {
        match &self.place {
            Place::Header(header) => format!("header {header}"),
            Place::Path => "in the path".into(),
            Place::Key => "{key}".into(),
            Place::Value => "{value}".into(),
            Place::Body(_) => self.key().into(),
        }
    }

    /// Neither a list nor optional.
    pub fn single(&self) -> bool {
        self.kind == self.base
    }

    /// One value that may be missing.
    pub fn optional(&self) -> bool {
        self.kind.strip_suffix('?') == Some(&self.base)
    }

    /// The place in the body, as the provider spells it.
    pub fn key(&self) -> &str {
        match &self.place {
            Place::Body(Some(place)) => place,
            _ => &self.name,
        }
    }

    /// An item of this list can be lost alone.
    pub fn lenient(&self) -> bool {
        self.kind.contains('~')
    }

    pub fn travels_out(&self) -> bool {
        matches!(self.place, Place::Header(_) | Place::Path)
    }
}

impl Decl {
    pub fn rows(&self) -> Vec<String> {
        self.items.iter().map(Item::row).collect()
    }

    /// The provider's text for an alternative.
    pub fn text(&self) -> &str {
        self.name.split_once('.').map_or("", |(_, text)| text)
    }

    /// The alternative or the type as an author names it in the form.
    pub fn title(&self) -> String {
        match &self.of {
            Some(of) => format!("{of}.{}", self.constructor),
            None => self.name.clone(),
        }
    }

    /// How a choice reads its object, as a reader and a seal see it.
    pub fn chooses(&self) -> String {
        match &self.by {
            Some((by, None)) => format!("by {by}"),
            Some((by, Some(other))) => format!("by {by} or {other}"),
            None => String::new(),
        }
    }
}

pub fn plain(name: &str) -> bool {
    matches!(name, "String" | "Int" | "Bool")
}

/// `inner` holds `outer`, or is the same place.
pub fn covers(outer: &str, inner: &str) -> bool {
    inner
        .strip_prefix(outer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The names that the types of a contract have.
pub fn declared(decls: &[Decl]) -> BTreeSet<String> {
    let own = decls.iter().filter(|decl| decl.of.is_none());
    own.map(|decl| decl.name.clone()).collect()
}

/// The name of a type or a constructor.
pub fn nominal(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The text of a constructor if nobody says another one.
pub fn text_of(constructor: &str) -> String {
    to_snake_case(constructor).to_string()
}

/// Whether a text of the provider reads like the name of a constructor.
pub fn alike(text: &str, constructor: &str) -> bool {
    let letters = |text: &str| -> String {
        let kept = text.chars().filter(char::is_ascii_alphanumeric);
        kept.map(|c| c.to_ascii_lowercase()).collect()
    };
    letters(text) == letters(constructor)
}

/// The same type as Aiv writes it.
fn spelled(kind: &str) -> String {
    if let Some(inner) = kind.strip_suffix(['?', '~']) {
        return format!("Result({}, Nil)", spelled(inner));
    }
    match kind.strip_prefix("List(").and_then(|t| t.strip_suffix(')')) {
        Some(item) => format!("List({})", spelled(item)),
        None => kind.to_owned(),
    }
}

/// A declaration as the author would write it. The one place that spells it.
pub fn declaration(name: &str, fields: &[(String, String)]) -> String {
    let fields: Vec<_> = fields.iter().map(|(n, ty)| format!("{n}: {ty}")).collect();
    format!("pub type {name} {{ {name}({}) }}", fields.join(", "))
}

/// A type that keeps one input from being mistaken for another.
pub fn wrapper(name: &str, plain: &str) -> String {
    format!("pub type {name} {{ {name}({plain}) }}")
}

/// The manifest's text for a type and the innermost name that it refers to. Aiv
/// writes a value that may be missing as Result(T, Nil). The manifest writes T?
/// for a field, and T~ for an item of a list.
fn kind(ty: &TypeAst) -> Option<(String, String)> {
    match missing(ty) {
        Some(inner) => complete(inner).map(|(kind, base)| (format!("{kind}?"), base)),
        None => complete(ty),
    }
}

/// The name of a type without a module, and its arguments.
fn named(ty: &TypeAst) -> Option<(&str, &[TypeAst])> {
    let TypeAst::Constructor(ty) = ty else {
        return None;
    };
    match &ty.name {
        TypeAstConstructorName::Unqualified { name, .. } => Some((name, &ty.arguments)),
        _ => None,
    }
}

fn missing(ty: &TypeAst) -> Option<&TypeAst> {
    match named(ty)? {
        ("Result", [inner, nil]) if named(nil) == Some(("Nil", &[])) => Some(inner),
        _ => None,
    }
}

fn complete(ty: &TypeAst) -> Option<(String, String)> {
    match named(ty)? {
        ("List", [item]) => {
            let (kind, base) = complete(missing(item).unwrap_or(item))?;
            let mark = missing(item).map_or("", |_| "~");
            Some((format!("List({kind}{mark})"), base))
        }
        ("List" | "Result" | "Nil", _) => None,
        (name, []) if plain(name) || type_name(name) => Some((name.to_owned(), name.to_owned())),
        _ => None,
    }
}

const HOLDS: &str = "This file holds types only. A record names each field and its type. A closed set has constructors without fields. A type with one unnamed String, Int or Bool keeps an input from being mistaken for another.";

const FIELD: &str = "The type of a field is String, Int, Bool, a type of this file, List(T), or Result(T, Nil) for a value that may be missing.";

/// A place in the body: a.b, as the manifest accepts it.
pub fn body(place: &str) -> bool {
    let key = |key: &str| {
        (1..=64).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    place.split('.').count() <= 8 && place.split('.').all(key)
}

/// A text of the provider that a constructor can stand for.
pub fn text(text: &str) -> bool {
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

/// A place as an author gives it.
pub fn place(text: &str) -> Option<Place> {
    match text {
        "{key}" => Some(Place::Key),
        "{value}" => Some(Place::Value),
        text => match text.strip_prefix("header ") {
            Some(header) => {
                aiv_transition::header_name(header).then(|| Place::Header(header.into()))
            }
            None => body(text).then(|| Place::Body(Some(text.into()))),
        },
    }
}

/// What a name of the form can be about: a field, the text of a constructor, or
/// the place that chooses.
pub enum About {
    /// Its definition in the form.
    Field(&'static form::Field),
    /// The path of a call names it, so no place can be given.
    Path,
}

/// One name of a type that the form can say something about.
pub struct Named {
    pub name: String,
    pub about: About,
    /// What it has now. Nothing if nobody has said it and no name does.
    pub now: Option<String>,
    /// What its name says.
    pub usual: Option<String>,
}

/// The names of a type, in the order of its declaration.
pub fn names(of: &str, decls: &[Decl]) -> Vec<Named> {
    let [place, text, by] = form::TYPES else {
        unreachable!("three of them")
    };
    let field = |name: String, item: &Item| Named {
        name,
        about: match item.place {
            Place::Path => About::Path,
            _ => About::Field(place),
        },
        now: Some(item.at()),
        usual: Some(item.name.clone()),
    };
    let constructor = |name: &str, now: &str| Named {
        name: name.into(),
        about: About::Field(text),
        now: Some(now.into()),
        usual: Some(text_of(name)),
    };
    let mut found = Vec::new();
    let own = |decl: &&Decl| decl.name == of && decl.wraps.is_none();
    for decl in decls.iter().filter(own) {
        if decl.by.is_some() || !decl.open.is_empty() {
            found.push(Named {
                name: "by".into(),
                about: About::Field(by),
                now: decl.by.as_ref().map(|(by, _)| by.clone()),
                usual: None,
            });
        }
        found.extend(decl.items.iter().map(|item| match decl.set {
            true => constructor(&item.constructor, &item.name),
            false => field(item.name.clone(), item),
        }));
        for case in decls.iter().filter(|d| d.of.as_deref() == Some(of)) {
            found.push(constructor(&case.constructor, case.text()));
            let inner = case.items.iter();
            found.extend(inner.map(|i| field(format!("{}.{}", case.constructor, i.name), i)));
        }
    }
    found
}

/// Whether a name of the form is about something that the types declare.
pub fn knows(whole: &str, decls: &[Decl]) -> bool {
    let (ty, own) = whole.split_once('.').unwrap_or((whole, ""));
    names(ty, decls).iter().any(|known| known.name == own)
}

/// The inputs that the path of a call takes, by the name of its record.
fn in_path(sheet: &Sheet, record: &str) -> Vec<String> {
    let at = form::fields(CALL).iter().position(|f| f.name == "path");
    let call = sheet
        .calls
        .iter()
        .find(|(call, _)| input_type(call) == record);
    let path = call.and_then(|(_, values)| values[at.expect("a field")].as_deref());
    let names = path.unwrap_or("").split('{').skip(1);
    let names = names.filter_map(|rest| rest.split_once('}'));
    names.map(|(name, _)| name.to_owned()).collect()
}

/// Something wrong, in the form if the form says it, or in the file of types.
pub struct Wrong {
    pub form: bool,
    pub problem: Problem,
}

struct Reader<'a> {
    source: &'a str,
    sheet: &'a Sheet,
    draft: bool,
    decls: Vec<Decl>,
    wrong: Vec<Wrong>,
}

/// The types of a destination with what its form says about them, and
/// everything that is wrong with either. In a draft nobody has to know yet which
/// text chooses an alternative.
pub fn read(name: &str, source: &str, sheet: &Sheet, draft: bool) -> (Vec<Decl>, Vec<Wrong>) {
    let mut reader = Reader {
        source,
        sheet,
        draft,
        decls: Vec::new(),
        wrong: Vec::new(),
    };
    let module = match crate::backend::parse(name, source) {
        Ok(module) => module,
        // The parser says what it expected, in the words of any Aiv file.
        Err(why) => {
            let problem = problem("P001", reader.line(why.offset), "", why.message);
            reader.wrong.push(Wrong {
                form: false,
                problem,
            });
            return (reader.decls, reader.wrong);
        }
    };
    for item in &module.definitions {
        match &item.definition {
            Definition::CustomType(ty) if !ty.opaque && ty.parameters.is_empty() => {
                if let Err(why) = reader.declare(ty) {
                    reader.wrong.push(Wrong {
                        form: false,
                        problem: why,
                    });
                }
            }
            other => {
                let line = reader.line(other.location().start);
                reader.refuse(line, "", HOLDS);
            }
        }
    }
    (reader.decls, reader.wrong)
}

impl Reader<'_> {
    fn line(&self, offset: u32) -> usize {
        let before = &self.source.as_bytes()[..(offset as usize).min(self.source.len())];
        1 + before.iter().filter(|byte| **byte == b'\n').count()
    }

    fn refuse(&mut self, line: usize, field: &str, why: impl Into<Message>) {
        self.wrong.push(Wrong {
            form: false,
            problem: problem("U004", line, field, why),
        });
    }

    fn given(&self, name: &str) -> Option<&str> {
        self.sheet.places.get(name).map(|given| given.at.as_str())
    }

    fn declare(&mut self, ty: &CustomType<()>) -> Res<()> {
        let name = ty.name.as_str();
        let line = self.line(ty.name_location.start);
        let holds = |field: &str| problem("U004", line, field, HOLDS);
        if !type_name(name) {
            let why = "The language or outbound has a type of this name. Choose another.";
            return Err(problem("U004", line, name, why));
        }
        if ty.constructors.is_empty() {
            return Err(holds(name));
        }
        let decl = Decl {
            line,
            name: name.into(),
            ..Decl::default()
        };
        if let [one] = &ty.constructors[..]
            && one.name == ty.name
            && !one.arguments.is_empty()
        {
            // One unnamed value: a type that only keeps two inputs apart.
            if let [only] = &one.arguments[..]
                && only.label.is_none()
            {
                let under = kind(&only.ast).filter(|(kind, base)| kind == base && plain(base));
                let wraps = Some(under.ok_or_else(|| holds(name))?.0);
                self.decls.push(Decl { wraps, ..decl });
                return Ok(());
            }
            let before = self.wrong.len();
            let items = self.fields(name, &one.arguments);
            let broken = self.wrong.len() > before;
            self.decls.push(Decl {
                items,
                broken,
                ..decl
            });
            return Ok(());
        }
        let bare = ty.constructors.iter().all(|c| c.arguments.is_empty());
        let by = format!("{name}.by");
        if self.given(&by).is_some_and(|by| !body(by)) {
            let why = "The text that chooses is in the body, as type.";
            let problem = problem("U003", 0, &by, why);
            self.wrong.push(Wrong {
                form: true,
                problem,
            });
            return Ok(());
        }
        if bare && self.given(&by).is_none() {
            let items = ty.constructors.iter().map(|constructor| {
                let own = format!("{name}.{}", constructor.name);
                let given = self.given(&own);
                Item {
                    line: self.line(constructor.name_location.start),
                    name: given.map_or_else(|| text_of(&constructor.name), str::to_owned),
                    constructor: constructor.name.to_string(),
                    kind: String::new(),
                    base: String::new(),
                    place: Place::Body(None),
                    given: given.is_some(),
                }
            });
            let items = items.collect();
            self.decls.push(Decl {
                set: true,
                items,
                ..decl
            });
            return Ok(());
        }
        // The one that carries any other text has that text and no name for it.
        let carries = |arguments: &[RecordConstructorArg<()>]| {
            matches!(arguments, [only] if only.label.is_none()
                && named(&only.ast) == Some(("String", &[])))
        };
        let (others, cases): (Vec<_>, Vec<_>) =
            ty.constructors.iter().partition(|c| carries(&c.arguments));
        if others.len() > 1 {
            let why = "Only one constructor carries a text that has none of its own, as Other(String). Name the field of any other.";
            return Err(problem("U004", line, name, why));
        }
        let other = others.first().map(|c| c.name.to_string());
        let open = match self.given(&by) {
            Some(_) => Vec::new(),
            None => cases.iter().map(|c| c.name.to_string()).collect(),
        };
        if !open.is_empty() && !self.draft {
            self.wrong.push(Wrong {
                form: true,
                problem: problem("U001", 0, &by, OPEN),
            });
        }
        let by = self.given(&by).map(|by| (by.to_owned(), other));
        let chosen = by.is_some();
        self.decls.push(Decl { by, open, ..decl });
        for case in cases {
            let own = format!("{name}.{}", case.name);
            let given = self.given(&own).map(str::to_owned);
            let text = given.clone().unwrap_or_else(|| text_of(&case.name));
            let items = self.fields(&own, &case.arguments);
            // Without the text that chooses, nobody can say what an object is.
            if chosen {
                self.decls.push(Decl {
                    line: self.line(case.name_location.start),
                    name: format!("{name}.{text}"),
                    of: Some(name.into()),
                    constructor: case.name.to_string(),
                    given: given.is_some(),
                    items,
                    ..Decl::default()
                });
            }
        }
        Ok(())
    }

    /// The fields of a record or an alternative. `own` is its name in the form.
    fn fields(&mut self, own: &str, arguments: &[RecordConstructorArg<()>]) -> Vec<Item> {
        let taken = in_path(self.sheet, own);
        let mut items = Vec::new();
        for argument in arguments {
            let line = self.line(argument.location.start);
            let Some((_, name)) = &argument.label else {
                self.refuse(
                    line,
                    own,
                    "Name each field, so that the Kit finds its value.",
                );
                continue;
            };
            let field = format!("{own}.{name}");
            let Some((kind, base)) = kind(&argument.ast) else {
                self.refuse(line, &field, FIELD);
                continue;
            };
            let given = self.given(&field).map(str::to_owned);
            let in_path = taken.iter().any(|taken| *taken == **name);
            let place = match (&given, in_path) {
                (Some(_), true) => {
                    let why = "The path of the call takes this value, and a value goes to one place. For the other, declare a second input of the same type.";
                    let problem = problem("U004", 0, &field, why);
                    self.wrong.push(Wrong {
                        form: true,
                        problem,
                    });
                    continue;
                }
                (None, true) => Place::Path,
                (Some(text), _) => self::place(text).expect("judged when it was given or read"),
                (None, _) => Place::Body(None),
            };
            items.push(Item {
                line,
                name: name.to_string(),
                constructor: String::new(),
                kind,
                base,
                place,
                given: given.is_some(),
            });
        }
        items
    }
}

const OPEN: &str = "Still open. It takes key.key, the place of the text that says which constructor an object is. aivk contract fill finds it if a recording shows it.";
