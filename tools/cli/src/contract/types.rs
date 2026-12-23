//! The provider's data as Aiv types, in `NAME.aivl`. The compiler reads the file
//! as it reads such a module of src/, and its diagnostics stand as they are. Here
//! are only the limits of what the host can decode. What a type cannot say stands
//! in the form: where the provider has a field, its text for an alternative, and
//! which text says the alternative. Everything that the form leaves out has a
//! default that follows from the names. Recorded replies judge both, in
//! `evidence`.
use super::{Fault, Problem, Res, TYPES, UNSEEN, file::Sheet, place, problem};
use crate::Diagnostic;
use aiv_core::{
    ast::{
        CustomType, Definition, RecordConstructor, RecordConstructorArg, TypeAst,
        TypeAstConstructorName, UntypedModule,
    },
    build::Target,
    strings::to_snake_case,
};
use aiv_transition::{input_type, limit, type_name};
use std::collections::{BTreeMap, BTreeSet};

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
    /// The path of a call takes this input.
    pub in_path: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Decl {
    pub line: usize,
    pub name: String,
    pub set: bool,
    /// The plain type under one that only keeps two inputs apart.
    pub wraps: Option<String>,
    /// One of several objects. A text in it says which. Its alternatives follow it.
    pub choice: bool,
    /// The place of that text, and the constructor that carries a text without one
    /// of its own. Nothing as long as nobody has said the place.
    pub by: Option<(String, Option<String>)>,
    pub other: Option<String>,
    /// Its other constructors, for a guess at the place.
    pub cases: Vec<String>,
    /// An alternative of the choice with this name. It is called `Choice.text`.
    pub of: Option<String>,
    /// What the program calls an alternative.
    pub constructor: String,
    /// The form says the text of this alternative.
    pub given: bool,
    pub items: Vec<Item>,
}

impl Item {
    pub fn row(&self) -> String {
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
    /// Neither a closed set, a choice nor a type around one value.
    pub fn record(&self) -> bool {
        !self.set && !self.choice && self.wraps.is_none()
    }

    /// Nobody has said yet which text chooses.
    pub fn open(&self) -> bool {
        self.choice && self.by.is_none()
    }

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

/// One declaration in the one spelling that a seal and a review have, whatever the
/// layout of the file.
pub struct Written {
    pub name: String,
    pub text: String,
    pub line: usize,
    /// The fields of each constructor that has some, in their order. The program
    /// passes and matches them by position.
    pub fields: Vec<(String, Vec<String>)>,
}

/// Every declaration of a file that `read` found nothing wrong with, by its name.
pub fn written(name: &str, source: &str) -> Vec<Written> {
    let Ok(module) = module(name, source) else {
        return Vec::new();
    };
    let line = |at: u32| 1 + source[..at as usize].matches('\n').count();
    let one = |ty: &CustomType<()>| {
        let mut fields = Vec::new();
        let constructor = |c: &RecordConstructor<()>| {
            let own = c.arguments.iter().map(|argument| match &argument.label {
                Some((_, label)) => format!("{label}: {}", shown(&argument.ast)),
                None => shown(&argument.ast),
            });
            let own: Vec<_> = own.collect();
            let labels = c.arguments.iter().filter_map(|a| a.label.as_ref());
            let labels: Vec<_> = labels.map(|(_, label)| label.to_string()).collect();
            if !labels.is_empty() {
                let title = match c.name == ty.name {
                    true => c.name.to_string(),
                    false => format!("{}.{}", ty.name, c.name),
                };
                fields.push((title, labels));
            }
            match own.is_empty() {
                true => c.name.to_string(),
                false => format!("{}({})", c.name, own.join(", ")),
            }
        };
        let all: Vec<_> = ty.constructors.iter().map(constructor).collect();
        Written {
            name: ty.name.to_string(),
            text: format!("pub type {} {{ {} }}", ty.name, all.join(" ")),
            line: line(ty.name_location.start),
            fields,
        }
    };
    let own = module.definitions.iter();
    let own = own.filter_map(|item| match &item.definition {
        Definition::CustomType(ty) => Some(one(ty)),
        _ => None,
    });
    let mut own: Vec<_> = own.collect();
    own.sort_by(|a, b| a.name.cmp(&b.name));
    own
}

/// A type as Aiv writes it. The host can decode none that has another form.
fn shown(ty: &TypeAst) -> String {
    match named(ty) {
        Some((name, [])) => name.into(),
        Some((name, inner)) => {
            let inner: Vec<_> = inner.iter().map(shown).collect();
            format!("{name}({})", inner.join(", "))
        }
        None => "_".into(),
    }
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

/// P007 of the compiler, for a file that has nothing but types.
const HOLDS: &str = "This file holds pub type declarations and nothing else: no function, constant or alias, no private or opaque type, no attribute and no comment.";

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
pub fn placed(text: &str) -> Option<Place> {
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

/// One name of a type that the form can say something about.
pub struct Named {
    /// The whole name, as Charge.order.
    pub name: String,
    /// The path of a call has it, so no place can be given.
    pub in_path: bool,
    /// What it has now. Nothing if nobody has said it and no name does.
    pub now: Option<String>,
}

/// The names of a type, in the order of its declaration.
pub fn names(of: &str, decls: &[Decl]) -> Vec<Named> {
    let named = |name: String, now: Option<String>| Named {
        name,
        in_path: false,
        now,
    };
    let field = |owner: &str, item: &Item| Named {
        in_path: item.place == Place::Path,
        ..named(format!("{owner}.{}", item.name), Some(item.at()))
    };
    let mut found = Vec::new();
    let own = |decl: &&Decl| decl.name == of && decl.wraps.is_none();
    for decl in decls.iter().filter(own) {
        if decl.choice {
            let by = decl.by.as_ref().map(|(by, _)| by.clone());
            found.push(named(format!("{of}.by"), by));
        }
        found.extend(decl.items.iter().map(|item| match decl.set {
            true => named(
                format!("{of}.{}", item.constructor),
                Some(item.name.clone()),
            ),
            false => field(of, item),
        }));
        for case in decls.iter().filter(|d| d.of.as_deref() == Some(of)) {
            found.push(named(case.title(), Some(case.text().into())));
            found.extend(case.items.iter().map(|item| field(&case.title(), item)));
        }
    }
    found
}

/// The inputs that the path of a call takes, by the name of its record.
fn in_path(sheet: &Sheet, record: &str) -> Vec<String> {
    let call = sheet.calls().iter().find(|call| input_type(call) == record);
    let path = call.and_then(|call| sheet.get(&format!("{call}.path")));
    pieces(path.unwrap_or(""))
}

/// The names in braces of a path.
pub fn pieces(path: &str) -> Vec<String> {
    let names = path.split('{').skip(1);
    let names = names.filter_map(|rest| rest.split_once('}'));
    names.map(|(name, _)| name.to_owned()).collect()
}

struct Reader<'a> {
    file: String,
    source: &'a str,
    sheet: &'a Sheet,
    /// The names that the file declares.
    declared: BTreeSet<String>,
    /// A name that no declaration has, by the place where a field needs it.
    missing: BTreeMap<u32, String>,
    /// Where the compiler has refused something.
    refused: Vec<u32>,
    decls: Vec<Decl>,
    found: Vec<Fault>,
}

/// The types of a destination with what its form says about them, and everything
/// that is wrong with them. A type that nobody has declared yet is no mistake.
pub fn read(name: &str, source: &str, sheet: &Sheet) -> (Vec<Decl>, Vec<Fault>) {
    let mut reader = Reader {
        file: place(name, TYPES),
        source,
        sheet,
        declared: BTreeSet::new(),
        missing: BTreeMap::new(),
        refused: Vec::new(),
        decls: Vec::new(),
        found: Vec::new(),
    };
    let module = match module(name, source) {
        Ok(module) => module,
        Err(why) => {
            reader.compiler(&why);
            return (reader.decls, reader.found);
        }
    };
    // The compiler judges the declarations like those of any module.
    let is_type = |item: &Definition<_, _, _>| matches!(item, Definition::CustomType(_));
    let mut alone = module.clone();
    alone.definitions.retain(|item| is_type(&item.definition));
    let types = |module: &UntypedModule| -> Vec<CustomType<()>> {
        let own = module.definitions.iter();
        let own = own.filter_map(|item| match &item.definition {
            Definition::CustomType(ty) => Some(ty.clone()),
            _ => None,
        });
        own.collect()
    };
    let own = types(&module);
    reader.declared = own.iter().map(|ty| ty.name.to_string()).collect();
    for ty in own.iter().flat_map(|ty| &ty.constructors) {
        for argument in &ty.arguments {
            reader.names(&argument.ast);
        }
    }
    let sources = BTreeMap::from([(name.to_owned(), source.to_owned())]);
    let alone = BTreeMap::from([(name.to_owned(), alone)]);
    if let Err(why) = crate::backend::infer(&[name.into()], alone, &sources, Target::Erlang) {
        let others = why.cause.as_ref().map_or(&[][..], |cause| &cause.others);
        for why in std::iter::once(&why).chain(others) {
            reader.compiler(why);
        }
    }
    for ty in &own {
        if let Err(why) = reader.declare(ty) {
            reader.wrong(why);
        }
    }
    for item in &module.definitions {
        if let Definition::Import(import) = &item.definition {
            let line = reader.line(import.location.start);
            reader.refuse(line, "", limit::IMPORT);
        }
    }
    (reader.decls, reader.found)
}

/// The compiler's reader is recursive, and no type is as deep as its stack.
fn module(name: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    let mut depth = 0_usize;
    for (at, byte) in source.bytes().enumerate() {
        match byte {
            b'(' | b'{' | b'[' => depth += 1,
            b')' | b'}' | b']' => depth = depth.saturating_sub(1),
            _ => continue,
        }
        if depth > 64 {
            return Err(Diagnostic::at("P001", name, at as u32, "Nested too deep."));
        }
    }
    crate::equations::data(name, source)
}

impl Reader<'_> {
    fn line(&self, offset: u32) -> usize {
        let before = &self.source.as_bytes()[..(offset as usize).min(self.source.len())];
        1 + before.iter().filter(|byte| **byte == b'\n').count()
    }

    fn wrong(&mut self, problem: Problem) {
        self.found.push(Fault::wrong(&self.file, problem));
    }

    fn refuse(&mut self, line: usize, field: &str, why: &'static str) {
        self.wrong(problem("U004", line, field, why));
    }

    /// What the compiler says, with its code. A name that no declaration has yet
    /// is still open: a recording says what belongs there.
    fn compiler(&mut self, why: &Diagnostic) {
        let line = self.line(why.offset);
        if why.code == "T001"
            && let Some(name) = self.missing.get(&why.offset)
        {
            let why = format!("{name} is not declared yet.");
            let open = Fault::open(&self.file, problem("T001", line, name, why));
            return self.found.push(open);
        }
        self.refused.push(why.offset);
        let words: Vec<_> = why.message.lines().map(str::trim).collect();
        let why = match why.code.as_str() {
            "P007" => problem("P007", line, "", HOLDS),
            code => problem(code, line, "", words.join(" ")),
        };
        self.wrong(why);
    }

    /// Remember each name of a type that this file does not declare.
    fn names(&mut self, ty: &TypeAst) {
        let TypeAst::Constructor(ty) = ty else {
            return;
        };
        if let TypeAstConstructorName::Unqualified { name, .. } = &ty.name
            && type_name(name)
            && !self.declared.contains(name.as_str())
        {
            self.missing.insert(ty.location.start, name.to_string());
        }
        for inner in &ty.arguments {
            self.names(inner);
        }
    }

    fn declare(&mut self, ty: &CustomType<()>) -> Res<()> {
        let name = ty.name.as_str();
        let line = self.line(ty.name_location.start);
        // The Kit keeps one name for a reply that nobody has named yet.
        if !type_name(name) || name == UNSEEN {
            return Err(problem("U004", line, name, limit::TYPE));
        }
        if !ty.parameters.is_empty() {
            return Err(problem("U004", line, name, limit::PARAMETERS));
        }
        if ty.constructors.iter().any(|c| c.name.len() > 64) {
            return Err(problem("U004", line, name, limit::CONSTRUCTOR));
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
                let under = under.ok_or_else(|| problem("U004", line, name, limit::UNNAMED))?;
                let wraps = Some(under.0);
                self.decls.push(Decl { wraps, ..decl });
                return Ok(());
            }
            let items = self.fields(name, &one.arguments);
            self.decls.push(Decl { items, ..decl });
            return Ok(());
        }
        let bare = ty.constructors.iter().all(|c| c.arguments.is_empty());
        let by = self.sheet.get(&format!("{name}.by")).map(str::to_owned);
        if bare && by.is_none() {
            let items = ty.constructors.iter().map(|constructor| {
                let own = format!("{name}.{}", constructor.name);
                let given = self.sheet.get(&own);
                Item {
                    line: self.line(constructor.name_location.start),
                    name: given.map_or_else(|| text_of(&constructor.name), str::to_owned),
                    constructor: constructor.name.to_string(),
                    kind: String::new(),
                    base: String::new(),
                    place: Place::Body(None),
                    given: given.is_some(),
                    in_path: false,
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
            return Err(problem("U004", line, name, limit::UNNAMED));
        }
        let other = others.first().map(|c| c.name.to_string());
        self.decls.push(Decl {
            choice: true,
            cases: cases.iter().map(|case| case.name.to_string()).collect(),
            by: by.map(|by| (by, other.clone())),
            other,
            ..decl
        });
        for case in cases {
            let own = format!("{name}.{}", case.name);
            let given = self.sheet.get(&own).map(str::to_owned);
            let text = given.clone().unwrap_or_else(|| text_of(&case.name));
            let items = self.fields(&own, &case.arguments);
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
        Ok(())
    }

    /// The fields of a record or an alternative. `own` is its name in the form.
    fn fields(&mut self, own: &str, arguments: &[RecordConstructorArg<()>]) -> Vec<Item> {
        let taken = in_path(self.sheet, own);
        let mut items = Vec::new();
        for argument in arguments {
            let line = self.line(argument.location.start);
            let Some((_, name)) = &argument.label else {
                self.refuse(line, own, limit::UNNAMED);
                continue;
            };
            let field = format!("{own}.{name}");
            if name.len() > 64 || name == "by" {
                self.refuse(line, own, limit::FIELD);
                continue;
            }
            let Some((kind, base)) = kind(&argument.ast) else {
                // One sentence is enough where the compiler has said it already.
                let ast = argument.ast.location();
                if !self
                    .refused
                    .iter()
                    .any(|at| (ast.start..ast.end).contains(at))
                {
                    self.refuse(line, &field, limit::KIND);
                }
                continue;
            };
            let given = self.sheet.get(&field);
            let in_path = taken.iter().any(|taken| *taken == **name);
            items.push(Item {
                line,
                name: name.to_string(),
                constructor: String::new(),
                kind,
                base,
                place: match given {
                    Some(text) => placed(text).expect("judged when it came in"),
                    None if in_path => Place::Path,
                    None => Place::Body(None),
                },
                given: given.is_some(),
                in_path,
            });
        }
        items
    }
}
