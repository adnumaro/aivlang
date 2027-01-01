//! The pages of a program are the constructors of one type, `Page`. The contract of its
//! module gives each one an address, and one function gives its HTML. The Kit derives both
//! directions of the address from the two (packages/core/pages.erl). A page value, or an
//! address that the source writes, stands wherever `aiv/html` takes a `Url`.
mod build;
mod css;
mod drawing;
#[cfg(feature = "server")]
mod host;
mod reach;
mod style;
#[cfg(test)]
mod tests;
mod texts;

use crate::{
    Diagnostic, Policy,
    equations::names,
    project::Checked,
    record::{Question, Record},
    web::exported,
};
use aiv_core::{
    ast::{Statement, TypedCustomType, TypedExpr, TypedFunction, TypedModule},
    strings::to_snake_case,
    type_::{Conversion, PRELUDE_MODULE_NAME, Type, TypeVar, collapse_links},
};
use aiv_transition::{Acts, Pages, form, form::argument, show::Message};
pub(crate) use build::write;
pub(crate) use css::{DIR, Files, Looks, Word};
#[cfg(feature = "server")]
pub(crate) use css::{base64, encoded};
#[cfg(feature = "server")]
pub(crate) use reach::behind;
pub(crate) use reach::{function, said};
pub(crate) use style::prepare_styles;
#[cfg(feature = "server")]
pub(crate) use host::{host, sited, stage};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    sync::Arc,
};
pub(crate) use texts::{addresses, classes, drawings, links, local_styles, meant, shapes};

const HTML: &str = crate::equations::html::MODULE;
/// The first word of the addresses that belong to the host.
pub(crate) const OWN: &str = "aiv";
/// The Kit alone calls it. No source can import it.
pub(crate) const MODULE: &str = "aiv/pages";
pub(crate) const PAGE: &str = "Page";
/// Each store has a type of its own for the keys of its records.
pub(crate) const STORE: &str = crate::resources::PREFIX;
/// The module with the type of the key of a kind of record.
pub(crate) const KEYS: &str = crate::resources::KEYS;

/// What the compiler puts around a value that stands where a `Url` goes, or where a form or a
/// button takes what it asks.
pub(crate) fn conversions(
    policies: &BTreeMap<String, Policy>,
    spec: Option<&Pages>,
    acts: Option<&Acts>,
) -> Vec<Conversion> {
    if !policies
        .values()
        .any(|policy| policy.imports.contains(HTML))
    {
        return Vec::new();
    }
    let one = |from: (&str, &str), to: &str, by: &str| Conversion {
        from: (from.0.into(), from.1.into()),
        to: (HTML.into(), to.into()),
        by: (MODULE.into(), by.into()),
        only: Vec::new(),
    };
    let mut all = vec![one((PRELUDE_MODULE_NAME, "String"), "Url", "written")];
    if let Some(spec) = spec {
        let page = (spec.module.as_str(), PAGE);
        all.extend([
            one(page, "Url", "address"),
            one(page, "Target", "searched"),
            one(page, "Goal", "goal"),
        ]);
        if let Some(looks) = &spec.looks {
            all.push(one((&looks.module, "Look"), "Dressed", "dressed"));
        }
    }
    // The key of a record names the part that shows it. Nowhere else is a key a text.
    let imports = policies.values().flat_map(|policy| &policy.imports);
    let stores: BTreeSet<_> = imports.filter(|path| path.starts_with(STORE)).collect();
    // A kind of record has the type of its key in a module of its own.
    let keys = stores.iter().filter_map(|path| path.strip_prefix(STORE)).map(|name| format!("{KEYS}{name}"));
    let keys: Vec<_> = keys.chain(stores.iter().map(|path| (*path).clone())).collect();
    all.extend(keys.iter().map(|module| Conversion {
        to: (PRELUDE_MODULE_NAME.into(), "String".into()),
        only: ["id", "fragment", "at"].map(|name| (HTML.into(), name.into())).into(),
        ..one((module, "Key"), "", "id")
    }));
    if let Some(spec) = acts {
        let act = (spec.module.as_str(), crate::acts::ACT);
        all.extend([one(act, "Asked", "asked"), one(act, "Target", "asked")]);
    }
    all
}

/// The functions of the contracts that get a page as their last value, and how many they get.
pub(crate) fn given<'a>(spec: Option<&'a Pages>, acts: Option<&'a Acts>) -> Vec<(&'a str, usize)> {
    let enter = spec.and_then(|spec| spec.sign_in.as_deref()).map(|name| (name, 1));
    let acts = acts.into_iter().flat_map(|spec| {
        let refused = spec.refused.as_deref().map(|name| (name, 3));
        [Some((&*spec.done, 3)), Some((&*spec.say, 2)), refused]
    });
    acts.chain([enter]).flatten().collect()
}

/// How a text says a value, in an address or in a form.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    Text,
    Int,
    Bool,
    /// A day of aiv/day.
    Day,
    /// The constructors of a type that has no fields.
    Set(Vec<String>),
    /// The constructor of a type around one value.
    Own(String, Box<Kind>),
    Optional(Box<Kind>),
    List(Box<Kind>),
}

/// The kind of record whose key this type is.
fn record_of(ty: &Type) -> Option<String> {
    let (module, name) = ty.named_type_name()?;
    let own = module.strip_prefix(STORE).or(module.strip_prefix(KEYS))?;
    (name == "Key").then(|| own.to_owned())
}

/// What such a text can say, for whoever chose another type.
pub(crate) const CARRIED: &str = "It can be a String, an Int, a Bool, a Day of aiv/day, a type whose constructors have no fields, or a type around one String, Int or Bool in a module without equations.";

impl Kind {
    fn scalar(name: &str) -> Option<Kind> {
        match name {
            "String" => Some(Kind::Text),
            "Int" => Some(Kind::Int),
            "Bool" => Some(Kind::Bool),
            _ => None,
        }
    }

    pub(crate) fn of(ty: &Type, modules: &BTreeMap<String, TypedModule>) -> Option<Kind> {
        let (module, name, arguments) = match ty {
            Type::Named {
                module,
                name,
                arguments,
                ..
            } => (module, name, arguments),
            Type::Var { type_ } => match &*type_.borrow() {
                TypeVar::Link { type_ } => return Kind::of(type_, modules),
                _ => return None,
            },
            _ => return None,
        };
        if module == PRELUDE_MODULE_NAME {
            let inner = |ty: &Arc<Type>| {
                let kind = Kind::of(ty, modules)?;
                kind.single().then(|| Box::new(kind))
            };
            return match (name.as_str(), &arguments[..]) {
                ("List", [item]) => Some(Kind::List(inner(item)?)),
                ("Result", [item, none]) if none.is_nil() => Some(Kind::Optional(inner(item)?)),
                (name, []) => Kind::scalar(name),
                _ => None,
            };
        }
        if module == "aiv/day" && name == "Day" {
            return Some(Kind::Day);
        }
        // The key of a record is a type around one String, and only its store has it.
        if (module.starts_with(STORE) || module.starts_with(KEYS)) && name == "Key" {
            return Some(Kind::Own("Key".into(), Box::new(Kind::Text)));
        }
        let own = declared(modules.get(module.as_str())?, name)?;
        if own.constructors.iter().all(|one| one.arguments.is_empty()) {
            let names = own.constructors.iter().map(|one| one.name.to_string());
            return Some(Kind::Set(names.collect()));
        }
        // A module with equations alone says which values its type has.
        let [one] = &own.constructors[..] else {
            return None;
        };
        let [field] = &one.arguments[..] else {
            return None;
        };
        // A wrapper holds a scalar directly. Following another declaration can lead back here.
        let (module, name) = field.type_.named_type_name()?;
        if own.opaque || module != PRELUDE_MODULE_NAME {
            return None;
        }
        let inner = Kind::scalar(&name)?;
        Some(Kind::Own(one.name.to_string(), Box::new(inner)))
    }

    /// One text says it, so it can be a part of a path.
    pub(crate) fn single(&self) -> bool {
        !matches!(self, Kind::Optional(_) | Kind::List(_))
    }

    /// The Erlang term for `value` and `texts` of packages/core/pages.erl.
    pub(crate) fn term(&self) -> String {
        match self {
            Kind::Text => "string".into(),
            Kind::Int => "int".into(),
            Kind::Bool => "bool".into(),
            Kind::Day => "day".into(),
            Kind::Set(names) => {
                let one =
                    |name: &String| format!("{{<<\"{}\">>,'{}'}}", word(name), to_snake_case(name));
                format!(
                    "{{set,[{}]}}",
                    names.iter().map(one).collect::<Vec<_>>().join(",")
                )
            }
            Kind::Own(name, kind) => format!("{{own,'{}',{}}}", to_snake_case(name), kind.term()),
            Kind::Optional(kind) => format!("{{optional,{}}}", kind.term()),
            Kind::List(kind) => format!("{{list,{}}}", kind.term()),
        }
    }

    /// A value as the contract writes it: as an Erlang term and as Aiv.
    fn start(&self, text: &str) -> Option<(String, String)> {
        let plain = |ok: bool| ok.then(|| (text.to_owned(), text.to_owned()));
        match self {
            Kind::Text => {
                let own = text.strip_prefix('"')?.strip_suffix('"')?;
                Some((format!("<<\"{own}\"/utf8>>"), text.into()))
            }
            Kind::Int => plain(text.parse::<i64>().is_ok()),
            Kind::Bool => plain(matches!(text, "true" | "false")).map(|(term, _)| {
                let aiv = if text == "true" { "True" } else { "False" };
                (term, aiv.into())
            }),
            Kind::Day => {
                let (year, month, day) = day(text.strip_prefix('"')?.strip_suffix('"')?)?;
                Some((
                    format!("{{day,{year},{month},{day}}}"),
                    format!("Day(year: {year}, month: {month}, day: {day})"),
                ))
            }
            Kind::Set(names) => names
                .iter()
                .any(|name| name == text)
                .then(|| (format!("'{}'", to_snake_case(text)), text.into())),
            Kind::Own(name, kind) => {
                let (term, aiv) = kind.start(text)?;
                Some((
                    format!("{{'{}',{term}}}", to_snake_case(name)),
                    format!("{name}({aiv})"),
                ))
            }
            Kind::Optional(_) => {
                (text == "none").then(|| ("{error,nil}".into(), "Error(Nil)".into()))
            }
            Kind::List(_) => (text == "none").then(|| ("[]".into(), "[]".into())),
        }
    }

    /// What the contract can write as the value at the start.
    fn starts(&self) -> String {
        match self {
            Kind::Text => "a text in quotes, as \"all\"".into(),
            Kind::Int => "a whole number".into(),
            Kind::Bool => "true or false".into(),
            Kind::Day => "a day in quotes, as \"2026-12-31\"".into(),
            Kind::Set(names) => names.join(" or "),
            Kind::Own(_, kind) => kind.starts(),
            Kind::Optional(_) | Kind::List(_) => "none".into(),
        }
    }

    /// The Aiv value that a word of an address says.
    fn read(&self, text: &str) -> Option<String> {
        match self {
            Kind::Text => Some(format!("\"{text}\"")),
            Kind::Int => text.parse::<i64>().ok().map(|n| n.to_string()),
            Kind::Bool => matches!(text, "true" | "false")
                .then(|| self.start(text))?
                .map(|(_, aiv)| aiv),
            Kind::Day => self.start(&format!("\"{text}\"")).map(|(_, aiv)| aiv),
            Kind::Set(names) => names.iter().find(|name| word(name) == text).cloned(),
            Kind::Own(name, kind) => Some(format!("{name}({})", kind.read(text)?)),
            Kind::Optional(_) | Kind::List(_) => None,
        }
    }
}

/// The day that a text such as 2026-12-31 says, if the calendar has it.
pub(crate) fn day(text: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<_> = text.split('-').collect();
    let [year, month, day] = parts[..] else {
        return None;
    };
    let digits = |text: &str, length| {
        (text.len() == length && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())?
    };
    let (year, month, day): (u32, u32, u32) =
        (digits(year, 4)?, digits(month, 2)?, digits(day, 2)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=last).contains(&day).then_some((year, month, day))
}

/// How an address writes the name of a constructor: `how-it-works` for `HowItWorks`.
pub(crate) fn word(name: &str) -> String {
    form::text_of(name).replace('_', "-")
}

pub(crate) fn declared<'a>(module: &'a TypedModule, name: &str) -> Option<&'a TypedCustomType> {
    let mut types = module.definitions.custom_types.iter();
    types.find(|ty| ty.name == name && ty.parameters.is_empty())
}

#[derive(Clone)]
pub(crate) enum Part {
    Word(String),
    /// A field by its place, and the words reserved there by the host, service or another page.
    Field(usize, Vec<String>),
}

#[derive(Clone)]
pub(crate) struct Field {
    name: String,
    kind: Kind,
    /// The kind of record whose key it is.
    record: Option<String>,
    /// Its value at the start, in Erlang and in Aiv, if it is in the query.
    start: Option<(String, String)>,
}

/// One constructor of `Page`.
#[derive(Clone)]
pub(crate) struct Page {
    pub(crate) name: String,
    pub(crate) fields: Vec<Field>,
    pub(crate) path: Vec<Part>,
    /// What its view does, for this page and no other one.
    pub(crate) effects: BTreeSet<String>,
    /// The acts that its view offers.
    pub(crate) asks: BTreeSet<String>,
    /// Whether it has a form to sign in or out, which not everybody gets.
    pub(crate) session: bool,
    /// Whether nobody opens it without signing in.
    pub(crate) closed: bool,
}

/// The pages of a checked program.
#[derive(Clone)]
pub(crate) struct Site {
    /// The module of the type, and the equation that gives each page.
    pub(crate) module: String,
    pub(crate) view: String,
    pub(crate) looks: Option<style::Design>,
    pub(crate) write: Option<String>,
    /// What gives the page for an address that leads to none.
    pub(crate) missing: Option<String>,
    /// What gives the page for a view that fails.
    pub(crate) failed: Option<String>,
    /// What gives the page for somebody who has to sign in first.
    pub(crate) sign_in: Option<String>,
    /// How long a browser stays signed in to the service.
    #[cfg(feature = "server")]
    pub(crate) session_minutes: u32,
    /// The other sites whose images a page can show.
    pub(crate) img: Vec<String>,
    /// Whether the view gives a Result, so that a page may not exist.
    pub(crate) tries: bool,
    pub(crate) pages: Vec<Page>,
}

const MISSING: &str = "at an address that leads to no page";
const FAILED: &str = "when a view fails";
const SIGN_IN: &str = "who has to sign in first";

impl Site {
    /// The site of a service that only answers in JSON, for a program that wants to have one.
    #[cfg(feature = "server")]
    pub(crate) fn none() -> Self {
        Site {
            module: String::new(),
            view: "none.view".into(),
            looks: None,
            write: None,
            missing: None,
            failed: None,
            sign_in: None,
            session_minutes: 0,
            img: Vec::new(),
            tries: false,
            pages: Vec::new(),
        }
    }

    /// The pages without an address of their own, and when a person sees each of them.
    pub(crate) fn others(&self) -> impl Iterator<Item = (&str, &'static str)> {
        let all = [
            (&self.missing, MISSING),
            (&self.failed, FAILED),
            (&self.sign_in, SIGN_IN),
        ];
        all.into_iter()
            .filter_map(|(name, when)| Some((name.as_deref()?, when)))
    }

    /// Why no page shows an image from this address, if it is on another site that the contract
    /// does not list. The policy of the host stops it (packages/http/pages.hrl).
    pub(crate) fn unlisted(&self, address: &str) -> Option<String> {
        let (scheme, rest) = address.split_once("://")?;
        let safe = scheme.eq_ignore_ascii_case("https");
        if !safe && !scheme.eq_ignore_ascii_case("http") {
            return None;
        }
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        let origin = format!("https://{}", host.strip_suffix(":443").unwrap_or(&host));
        if safe && self.img.contains(&origin) {
            return None;
        }
        let list = match (safe, form::origin(&origin)) {
            (true, true) => format!(", or list that site: aivk form pages/{} img+={origin}", self.module),
            (true, false) => ". The contract can only list a site by its name in ASCII letters.".into(),
            (false, _) => ", or write https:// if that site has it there too.".into(),
        };
        Some(format!(
            "{} is an image of another site, and a page shows only those of the sites that its contract lists. Put the file in {DIR}/ and write its address there{list}",
            form::quote(address)
        ))
    }

    /// The pages for whoever asks what the program has. A page that reads a record says who
    /// opens it, and each field that it can show with who reads that field.
    pub(crate) fn report(&self, kinds: &[crate::kinds::Kind]) -> serde_json::Value {
        let page = |page: &Page| {
            let mut report = serde_json::json!({"page":page.name,"address":page.shown(),"effects":page.effects,"asks":page.asks});
            report["open_to"] = serde_json::json!(if page.closed { "signed_in" } else { "everybody" });
            let read = kinds.iter().filter(|kind| page.reads_kind(&kind.name));
            let read: BTreeMap<_, _> = read.map(|kind| (&kind.name, kind.readers())).collect();
            match read.values().next() {
                Some(only) if kinds.len() == 1 => report["can_show"] = serde_json::json!(only),
                Some(_) => report["can_show"] = serde_json::json!(read),
                None => {}
            }
            report
        };
        let pages: Vec<_> = self.pages.iter().map(page).collect();
        serde_json::json!({"type":format!("{}.{PAGE}", self.module),"view":self.view,"may_be_absent":self.tries,"pages":pages})
    }
}

/// The first word of each address of the service.
pub(crate) fn bases(app: &Checked) -> Vec<&str> {
    let one = app.web.iter().filter_map(|web| web.report["base"].as_str());
    let kinds = app.kinds.iter().filter_map(|kind| kind.served.as_ref()).map(|web| web.base.as_str());
    one.chain(kinds).filter_map(|base| base.strip_prefix('/')).collect()
}

impl Page {
    pub(crate) fn kind(&self, name: &str) -> Option<&Kind> {
        let mut fields = self.fields.iter();
        fields
            .find(|field| field.name == name)
            .map(|field| &field.kind)
    }

    pub(crate) fn in_path(&self, name: &str) -> bool {
        let field =
            |part: &Part| matches!(part, Part::Field(at, _) if self.fields[*at].name == name);
        self.path.iter().any(field)
    }

    /// Whether its view reads records of the service.
    pub(crate) fn reads(&self) -> bool {
        self.effects.iter().any(|effect| effect.starts_with("Read<"))
    }

    /// Whether its view reads records of this kind.
    pub(crate) fn reads_kind(&self, kind: &str) -> bool {
        self.effects.contains(&format!("Read<{kind}>"))
    }

    pub(crate) fn has_state(&self) -> bool {
        self.fields.iter().any(|field| field.start.is_some())
    }

    /// Whether the name alone is a value of this page.
    #[cfg(feature = "server")]
    pub(crate) fn plain(&self) -> bool {
        self.fields.is_empty()
    }

    /// Its address with the state at the start, if no field stands in the path.
    pub(crate) fn fixed(&self) -> Option<String> {
        self.filled(&|_| None)
    }

    /// The kinds of record whose keys stand in its path.
    #[cfg(feature = "server")]
    pub(crate) fn records(&self) -> BTreeSet<&str> {
        let record = |part: &Part| match part {
            Part::Word(_) => None,
            Part::Field(at, _) => self.fields[*at].record.as_deref(),
        };
        self.path.iter().filter_map(record).collect()
    }

    /// Its address with the key that `key` gives for a kind of record in the place of each one
    /// in its path, if the path has nothing else that somebody has to know.
    pub(crate) fn filled(&self, key: &dyn Fn(&str) -> Option<String>) -> Option<String> {
        let word = |part: &Part| match part {
            Part::Word(word) => Some(format!("{word}/")),
            Part::Field(at, taken) => {
                let key = key(self.fields[*at].record.as_deref()?)?;
                let mark = if taken.contains(&key) { "~" } else { "" };
                Some(format!("{mark}{key}/"))
            }
        };
        let path: String = self.path.iter().map(word).collect::<Option<_>>()?;
        Some(format!("/{path}"))
    }

    /// The address as the contract writes it, with the fields of the query.
    pub(crate) fn shown(&self) -> String {
        let part = |part: &Part| match part {
            Part::Word(word) => format!("{word}/"),
            Part::Field(at, _) => format!("{{{}}}/", self.fields[*at].name),
        };
        let query = self.fields.iter().filter(|field| field.start.is_some());
        let query: Vec<_> = query
            .map(|field| format!("{0}={{{0}}}", field.name))
            .collect();
        let query = if query.is_empty() {
            String::new()
        } else {
            format!("?{}", query.join("&"))
        };
        format!("/{}{query}", self.path.iter().map(part).collect::<String>())
    }

    /// Whether an address with these segments leads here. Data can be any word, and a word of
    /// the path is never data.
    fn leads(&self, segments: &[Segment]) -> bool {
        let one = |(own, segment): (&Part, &Segment)| match (own, segment) {
            (Part::Word(word), Segment::Word(text)) => word == text,
            (Part::Word(_), Segment::Data(_)) => false,
            (Part::Field(_, taken), Segment::Word(text)) => !taken.contains(text),
            (Part::Field(..), Segment::Data(_)) => true,
        };
        segments.len() == self.path.len() && self.path.iter().zip(segments).all(one)
    }

    /// The value of this page for an address without a query, as a source writes it.
    fn value(&self, name: &str, segments: &[Segment]) -> Option<String> {
        let start = |field: &Field| field.start.as_ref().map(|(_, aiv)| aiv.clone());
        let mut values: Vec<_> = self.fields.iter().map(start).collect();
        for (own, segment) in self.path.iter().zip(segments) {
            if let Part::Field(at, _) = own {
                let kind = &self.fields[*at].kind;
                values[*at] = Some(match (segment, kind) {
                    (Segment::Word(text), _) => kind.read(text)?,
                    (Segment::Data(text), Kind::Text) => text.clone(),
                    (Segment::Data(text), Kind::Own(own, kind)) if **kind == Kind::Text => {
                        format!("{own}({text})")
                    }
                    _ => return None,
                });
            }
        }
        let values: Vec<_> = values.into_iter().collect::<Option<_>>()?;
        Some(match &values[..] {
            [] => name.into(),
            [only] => format!("{name}({only})"),
            all => {
                let one = self.fields.iter().zip(all);
                let one = one.map(|(field, value)| format!("{}: {value}", field.name));
                format!("{name}({})", one.collect::<Vec<_>>().join(", "))
            }
        })
    }
}

/// A part of an address in a source: its text, or the expression that gives it.
pub(crate) enum Segment {
    Word(String),
    Data(String),
}

fn place(module: &str) -> String {
    form::PAGES.place(module, form::file::AIVF)
}

fn command(spec: &Pages, given: &[String]) -> String {
    let given: Vec<_> = given.iter().map(|one| argument(one)).collect();
    format!("aivk form pages/{} {}", spec.module, given.join(" "))
}

/// The contract and the type `Page` together, or everything that keeps them apart.
pub(crate) fn check(app: &Checked, spec: &Pages) -> Result<Site, Diagnostic> {
    let file = place(&spec.module);
    let refuse = |why: String| Diagnostic::project("H006", format!("{file} · {why}"));
    let source = format!("src/{}.{}", spec.module, crate::EXT);
    let Some(module) = app.modules.get(&spec.module) else {
        return Err(refuse(format!(
            "{source} does not exist. The form has the name of the module with the type Page."
        )));
    };
    let Some(own) = declared(module, PAGE) else {
        return Err(refuse(format!(
            "{source} has no type Page. Write one with a constructor for each page, as Page = Home | Post(slug String)."
        )));
    };
    if !app.shards().is_empty() {
        return Err(refuse("A service with several databases has no pages yet. Take the form away, or postgres.shards out of aiv.toml.".into()));
    }
    let mut faults: Vec<String> = Vec::new();
    let mut pages = Vec::new();
    let mut missing = Vec::new();
    let service = bases(app);
    for one in &own.constructors {
        let name = one.name.to_string();
        let mut fields = Vec::new();
        for field in &one.arguments {
            let Some((_, label)) = &field.label else {
                faults.push(format!("{name} has a field without a name. Give it one in {source}, as {name}(slug String)."));
                continue;
            };
            let Some(kind) = Kind::of(&field.type_, &app.modules) else {
                let mut ty = Default::default();
                field.ast.print(&mut ty);
                let own = field.type_.named_type_name();
                let own = own.filter(|(module, name)| {
                    let own = app
                        .modules
                        .get(module.as_str())
                        .and_then(|module| declared(module, name));
                    own.is_some_and(|ty| {
                        ty.opaque
                            && matches!(&ty.constructors[..], [one] if one.arguments.len() == 1)
                    })
                });
                let why = match own {
                    Some((module, _)) => format!(
                        "it would build a {ty}, and only {module} does that, because equations stand beside the type. Move {ty} to a module without equations, or make the field the value that is in it."
                    ),
                    None => format!(
                        "no text says a {ty}. {CARRIED} In the state of a page it can also be a Result(T, Nil) or a List(T) with one of these."
                    ),
                };
                return Err(Diagnostic::at(
                    "H007",
                    &spec.module,
                    field.location.start,
                    format!("An address cannot carry the field {label} of {name}: {why}"),
                ));
            };
            fields.push(Field {
                name: label.to_string(),
                kind,
                record: record_of(&field.type_),
                start: None,
            });
        }
        let Some(address) = spec.page.get(&name) else {
            let own: String = fields
                .iter()
                .map(|field| format!("/{{{}}}", field.name))
                .collect();
            missing.push(format!("{name}.path=/{}{own}/", word(&name)));
            continue;
        };
        for (state, text) in &address.state {
            let Some(field) = fields.iter_mut().find(|field| field.name == *state) else {
                faults.push(format!(
                    "{name}.state · {name} has no field {state}. {}",
                    listed(&fields)
                ));
                continue;
            };
            field.start = field.kind.start(text);
            if field.start.is_none() {
                faults.push(format!(
                    "{name}.state · {state} cannot start as {text}. Write {}.",
                    field.kind.starts()
                ));
                field.start = Some(Default::default());
            }
        }
        let parts = form::segments(&address.path).unwrap_or_default();
        let mut path = Vec::new();
        for (part, field) in &parts {
            let at = fields.iter().position(|own| own.name == *part);
            path.push(match (field, at) {
                (false, _) => Part::Word((*part).into()),
                (true, Some(at)) => Part::Field(at, Vec::new()),
                (true, None) => {
                    faults.push(format!(
                        "{name}.path · {name} has no field {part}. {}",
                        listed(&fields)
                    ));
                    continue;
                }
            });
        }
        // A wrong name leaves a field without a place too.
        let known = path.len() == parts.len();
        for (at, field) in fields.iter().enumerate().filter(|_| known) {
            let in_path = path
                .iter()
                .any(|part| matches!(part, Part::Field(own, _) if *own == at));
            let own = &field.name;
            match (in_path, &field.start) {
                (true, Some(_)) => faults.push(format!("{name} · {own} is in the path and in the state. Take it out of one of them.")),
                (true, None) if !field.kind.single() => faults.push(format!(
                    "{name}.path · {own} can have no text or several, and a part of a path is one text. Put it in the state, as {}.",
                    command(spec, &[format!("{name}.state+={own} none")])
                )),
                (false, None) => faults.push(format!(
                    "{name} · Nothing says {own}. If another value is another page, put {{{own}}} in {name}.path. If it is the same page in another state, add it to {name}.state with its value at the start, which is {}.",
                    field.kind.starts()
                )),
                _ => {}
            }
        }
        if let Some(Part::Word(word)) = path.first() {
            if word == OWN {
                faults.push(format!(
                    "{name}.path · /{OWN}/ is for the host, which serves its script there. Begin with another word."
                ));
            }
            if service.contains(&word.as_str()) {
                faults.push(format!(
                    "{name}.path · The service answers in JSON at /{word}. Begin with another word, or give the form web/{word} another name."
                ));
            }
        } else if let Some(Part::Field(_, taken)) = path.first_mut() {
            // The host chooses the service by the first word, whatever the length of the path.
            taken.push(OWN.into());
            taken.extend(service.iter().map(|word| (*word).to_owned()));
        }
        pages.push(Page {
            name,
            fields,
            path,
            effects: BTreeSet::new(),
            asks: BTreeSet::new(),
            session: false,
            closed: false,
        });
    }
    let gone: Vec<_> = spec
        .page
        .keys()
        .filter(|name| own.constructors.iter().all(|one| one.name != **name))
        .collect();
    for name in &gone {
        faults.push(format!(
            "{name} is no page of {source}. Take it out with aivk form pages/{}.{name} --remove.",
            spec.module
        ));
    }
    if let ([name], [given]) = (&gone[..], &missing[..]) {
        // Nobody sees that a new name in the type changes an address that others have.
        let new = given.split('.').next().unwrap_or_default();
        let address = &spec.page[*name].path;
        faults.push(format!(
            "If {new} is its new name, keep the address: {}. Otherwise give it one, as {given}.",
            command(spec, &[format!("{new}.path={address}")])
        ));
    } else if !missing.is_empty() {
        let names: Vec<_> = missing
            .iter()
            .filter_map(|given| given.split('.').next())
            .collect();
        let (names, has) = (
            names.join(", "),
            if missing.len() == 1 { "has" } else { "have" },
        );
        faults.push(format!(
            "{names} {has} no address yet. Give one, as {}.",
            command(spec, &missing)
        ));
    }
    if faults.is_empty() {
        faults.extend(apart(&mut pages));
    }
    if let Some(first) = faults.first() {
        let start = Message::from(format!("{file} · {first}"));
        let all = faults[1..]
            .iter()
            .fold(start, |all, fault| all.and(format!("  {fault}")));
        return Err(Diagnostic::project("H006", all));
    }
    let tries = view(app, spec, &pages)?;
    let reach = |page: &Page| reach::effects(app, &spec.view, &page.name);
    let found: Vec<_> = pages.iter().map(reach).collect();
    for (page, (effects, asks, session)) in pages.iter_mut().zip(found) {
        reads(app, &spec.view, Some(&page.name), &effects)?;
        (page.effects, page.asks, page.session) = (effects, asks, session);
    }
    for name in [&spec.missing, &spec.sign_in].into_iter().flatten() {
        reads(app, name, None, &app.effects[name])?;
    }
    // Somebody who has not signed in reads what is public, and gets no list of a person. A page
    // that asks who is there decides itself what it reads for whom.
    let mut stops = None;
    for page in &mut pages {
        let read = app.kinds.iter().filter(|kind| page.reads_kind(&kind.name));
        let stop = read.clone().any(|kind| {
            let name = &kind.name;
            let calls = |list: &str| {
                let own = format!("{}{name}.{list}", crate::resources::PREFIX);
                reach::calls(app, &spec.view, &page.name, &format!("Read<{name}>"), &own)
            };
            !kind.open() || kind.lists.iter().any(|list| *list != "public" && calls(list))
        });
        if stop {
            page.closed = !page.effects.contains("Person");
            stops.get_or_insert(page.name.clone());
        }
    }
    if spec.sign_in.is_none()
        && let Some(page) = stops
    {
        return Err(refuse(format!(
            "{} shows a record of the service, so somebody has to sign in first. Name the page that asks for it, as {}.",
            page,
            command(spec, &["sign_in=site.sign_in".into()])
        )));
    }
    Ok(Site {
        module: spec.module.clone(),
        view: spec.view.clone(),
        looks: spec.looks.as_ref().map(|form| style::check(app, form)).transpose()?,
        write: spec.write.clone(),
        missing: spec.missing.clone(),
        failed: spec.failed.clone(),
        sign_in: spec.sign_in.clone(),
        #[cfg(feature = "server")]
        session_minutes: spec.session_minutes,
        img: spec.img.clone(),
        tries,
        pages,
    })
}

fn listed(fields: &[Field]) -> String {
    let names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
    match names.is_empty() {
        true => "It has no fields.".into(),
        false => format!("It has {}.", names.join(", ")),
    }
}

/// Two pages whose addresses could be the same, or for each field of a path the words that
/// another page has in its place. A value that is such a word gets a mark in its address.
fn apart(pages: &mut [Page]) -> Vec<String> {
    let mut faults = Vec::new();
    let meets = |a: &Part, b: &Part| match (a, b) {
        (Part::Word(a), Part::Word(b)) => a == b,
        _ => true,
    };
    for i in 0..pages.len() {
        for j in 0..pages.len() {
            let (one, other) = (&pages[i], &pages[j]);
            if i == j || one.path.len() != other.path.len() {
                continue;
            }
            let pairs = || one.path.iter().zip(&other.path);
            let same = |(a, b): (&Part, &Part)| match (a, b) {
                (Part::Word(a), Part::Word(b)) => a == b,
                (Part::Field(..), Part::Field(..)) => true,
                _ => false,
            };
            if i < j && pairs().all(same) {
                faults.push(format!(
                    "{} and {} have the same address, {}. Give one of them another word.",
                    one.name,
                    other.name,
                    one.shown()
                ));
            }
            let mut taken = Vec::new();
            for (at, (a, b)) in pairs().enumerate() {
                let rest = || {
                    pairs()
                        .enumerate()
                        .all(|(own, (a, b))| own == at || meets(a, b))
                };
                if let (Part::Field(..), Part::Word(word)) = (a, b)
                    && rest()
                {
                    taken.push((at, word.clone()));
                }
            }
            for (at, word) in taken {
                if let Part::Field(_, words) = &mut pages[i].path[at]
                    && !words.contains(&word)
                {
                    words.push(word);
                }
            }
        }
    }
    faults
}

/// Whether the view gives a Result. It has one parameter, a page, and gives a document.
fn view(app: &Checked, spec: &Pages, pages: &[Page]) -> Result<bool, Diagnostic> {
    let file = place(&spec.module);
    let (module, name) = spec.view.split_once('.').expect("a judged name");
    let hidden = |field: &str, value: &str| {
        let (module, name) = value.split_once('.').expect("a judged name");
        Diagnostic::project(
            "H006",
            format!("{file} · {field} · {module} exports no {name}."),
        )
        .unapproved(&["modules", module, "exports", name])
    };
    let is = |ty: &Type, module: &str, name: &str| {
        ty.named_type_name()
            .is_some_and(|(own, ty)| own == module && ty == name)
    };
    let page = |ty: &Type| is(ty, &spec.module, PAGE);
    let own = exported(app, module, name).ok_or_else(|| hidden("view", &spec.view))?;
    let tries = own.return_type.result_ok_type();
    let gives = tries.as_deref().unwrap_or(&own.return_type);
    let takes = matches!(&own.arguments[..], [only] if page(&only.type_));
    if !takes || !is(gives, HTML, "Html") {
        let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
        return Err(Diagnostic::at(
            "H006",
            module,
            at,
            format!(
                "{} is the view of the pages, so it takes a Page and gives an Html, or a Result(Html, Nil) if a page with some values does not exist.",
                spec.view
            ),
        ));
    }
    let others = [
        ("missing", &spec.missing, MISSING),
        ("failed", &spec.failed, FAILED),
        ("sign_in", &spec.sign_in, SIGN_IN),
    ];
    for (field, value, when) in others {
        let Some(value) = value else { continue };
        let (module, name) = value.split_once('.').expect("a judged name");
        let own = exported(app, module, name).ok_or_else(|| hidden(field, value))?;
        let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
        // The language of a page and the way back can depend on what somebody asked for.
        let takes = match &own.arguments[..] {
            [only] => field == "sign_in" && (page(&only.type_) || matches!(&*collapse_links(only.type_.clone()), Type::Var { .. })),
            all => field != "sign_in" && all.is_empty(),
        };
        if !takes || !is(&own.return_type, HTML, "Html") {
            let why = match field {
                "sign_in" => format!(
                    "{value} is what a person sees {when}, so it takes the page that they asked for and gives an Html, as {name} page = Html(...)."
                ),
                _ => format!(
                    "{value} is what a person sees {when}, so it takes nothing and gives an Html."
                ),
            };
            return Err(Diagnostic::at("H006", module, at, why));
        }
        // An effect could fail for the same reason as the view.
        if field == "failed"
            && let Some(acts) = acts(&app.effects[value])
        {
            let why = format!("{value} is what a person sees {when}, so it needs nothing else, and it {acts}. Write it without one.");
            return Err(Diagnostic::at("H006", module, at, why));
        }
    }
    if let Some(files) = &spec.write {
        let (module, name) = files.split_once('.').expect("a judged name");
        let own = exported(app, module, name).ok_or_else(|| hidden("write", files))?;
        let item = collapse_links(own.return_type.clone()).list_type();
        let pure = app.effects.get(files).is_some_and(|row| row.is_empty());
        // What stands in the source as a value can be compared here, and the build has the rest.
        let values = literals(own);
        for (at, value) in values.iter().enumerate() {
            let Some((value, start)) = value else { continue };
            let same = |own: &Option<(String, u32)>| own.as_ref().is_some_and(|(own, _)| own == value);
            if let Some(first) = values[..at].iter().position(same) {
                let why = build::repeated(files, value, &(first + 1).to_string(), &(at + 1).to_string());
                return Err(Diagnostic::at("H010", module, *start, why));
            }
        }
        // An empty list says nothing about its items.
        let fits =
            |item: Arc<Type>| page(&item) || matches!(&*collapse_links(item), Type::Var { .. });
        if !own.arguments.is_empty() || !pure || !item.is_some_and(fits) {
            let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
            let one = pages
                .iter()
                .find(|page| !page.fields.is_empty())
                .or(pages.first());
            let one = one.map_or(String::new(), |page| match page.fields.is_empty() {
                true => page.name.clone(),
                false => format!("{}(...)", page.name),
            });
            return Err(Diagnostic::at(
                "H006",
                module,
                at,
                format!(
                    "{files} names the pages that aivk build writes, so it is a value without effects and a List(Page), as {name} = [{one}]."
                ),
            ));
        }
    }
    Ok(tries.is_some())
}

/// The values of the list that this equation gives, as the source writes each one, and none for
/// a value that depends on something else.
fn literals(own: &TypedFunction) -> Vec<Option<(String, u32)>> {
    fn written(value: &TypedExpr) -> Option<String> {
        match value {
            TypedExpr::String { value, .. } => Some(format!("\"{value}\"")),
            TypedExpr::Int { value, .. } => Some(value.to_string()),
            TypedExpr::Call { fun, arguments, .. } if crate::effects::is_constructor(fun) => {
                let all: Option<Vec<_>> = arguments.iter().map(|arg| written(&arg.value)).collect();
                Some(format!("{}({})", written(fun)?, all?.join(", ")))
            }
            TypedExpr::Var { name, .. } if crate::effects::is_constructor(value) => Some(name.to_string()),
            TypedExpr::ModuleSelect { label, .. } if crate::effects::is_constructor(value) => Some(label.to_string()),
            _ => None,
        }
    }
    let Some(Statement::Expression(TypedExpr::List { elements, .. })) = own.body.last() else {
        return Vec::new();
    };
    // A page without a field is one file however often somebody names it.
    let fields = |value: &&TypedExpr| matches!(value, TypedExpr::Call { .. });
    let one = |value: &TypedExpr| Some((written(Some(value).filter(fields)?)?, value.location().start));
    elements.iter().map(one).collect()
}

/// The page that an address leads to, as `module` writes it: its name, and its value if the
/// source has all of it.
pub(crate) fn named(
    app: &Checked,
    site: &Site,
    module: &str,
    segments: &[Segment],
) -> Option<(String, Option<String>)> {
    let page = site.pages.iter().find(|page| page.leads(segments))?;
    let name = names::written(&app.bare, module, &site.module, &page.name);
    let value = page.value(&name, segments);
    Some((name, value))
}

/// The segments of an address of this site that a source writes as one text.
pub(crate) fn split(path: &str) -> Option<Vec<Segment>> {
    let path = path.strip_prefix('/')?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let one = |part: &str| {
        let good = !part.trim_matches('.').is_empty() && part.chars().all(plain);
        good.then(|| Segment::Word(part.into()))
    };
    let parts = path.split('/').filter(|_| !path.is_empty());
    parts.map(one).collect()
}

/// The module that holds both directions, for a program that writes HTML.
pub(crate) fn source(app: &Checked) -> Result<String, Diagnostic> {
    let mut out = aiv_standard::PAGES.to_owned();
    let pages = app.pages.as_ref().map_or(&[][..], |site| &site.pages);
    let mut lengths = BTreeMap::<usize, Vec<&Page>>::new();
    for page in pages {
        let part = |part: &Part| match part {
            Part::Word(word) => format!("<<\"{word}\">>"),
            Part::Field(at, taken) => {
                let taken: Vec<_> = taken.iter().map(|word| format!("<<\"{word}\">>")).collect();
                format!(
                    "{{{},{},[{}]}}",
                    at + 2,
                    page.fields[*at].kind.term(),
                    taken.join(",")
                )
            }
        };
        let path: Vec<_> = page.path.iter().map(part).collect();
        let state = page.fields.iter().enumerate().filter_map(|(at, field)| {
            let (start, _) = field.start.as_ref()?;
            Some(format!(
                "{{<<\"{}\">>,{},{},{start}}}",
                field.name,
                at + 2,
                field.kind.term()
            ))
        });
        let state: Vec<_> = state.collect();
        writeln!(
            out,
            "page('{}') -> {{[{}],[{}]}};",
            to_snake_case(&page.name),
            path.join(","),
            state.join(",")
        )
        .unwrap();
        lengths.entry(page.path.len()).or_default().push(page);
    }
    out += "page(_) -> error(undeclared).\n";
    for (length, mut pages) in lengths {
        // A word is tried before a field in the same place.
        pages.sort_by_key(|page| {
            page.path
                .iter()
                .map(|part| matches!(part, Part::Field(..)))
                .collect::<Vec<_>>()
        });
        let tags: Vec<_> = pages
            .iter()
            .map(|page| format!("'{}'", to_snake_case(&page.name)))
            .collect();
        writeln!(out, "routes({length}) -> [{}];", tags.join(",")).unwrap();
    }
    out += "routes(_) -> [].\n";
    for (written, (name, id)) in &app.addresses {
        let files = app
            .statics
            .as_ref()
            .expect("the files that the check found");
        writeln!(
            out,
            "file({}) -> {};",
            binary(written),
            binary(&files.address(name, id)?)
        )
        .unwrap();
    }
    out += "file(Text) -> Text.\n";
    let mut sheet = String::new();
    if let Some(files) = &app.statics {
        for (name, drawing) in files.drawings() {
            let address = binary(&files.address(name, "")?);
            let all = [&drawing.own, &drawing.size, &drawing.class, &drawing.inside].map(|text| binary(text));
            writeln!(out, "drawing({address}) -> {{{}}};", all.join(",")).unwrap();
        }
        sheet = files.drawn_sheet()?;
    }
    out += "drawing(_) -> error(undeclared).\n";
    if let Some(files) = &app.statics {
        for (original, copy) in files.local_sheets() {
            let from = binary(&format!("/{}", css::encoded(original)));
            let to = binary(&files.address(copy, "")?);
            writeln!(out, "local_sheet({from}) -> {to};").unwrap();
        }
    }
    out += "local_sheet(_) -> none.\n";
    let origins: Vec<_> = app.pages.iter().flat_map(|site| &site.img).map(|s| binary(s)).collect();
    writeln!(out, "image_origins() -> [{}].", origins.join(",")).unwrap();
    writeln!(out, "drawn_sheet() -> {{url,{}}}.", binary(&sheet)).unwrap();
    Ok(out + &crate::acts::kept(app)? + &crate::acts::source(app.acts.as_ref()))
}

/// Any text as an Erlang binary.
pub(crate) fn binary(text: &str) -> String {
    let bytes: Vec<_> = text.bytes().map(|b| b.to_string()).collect();
    format!("<<{}>>", bytes.join(","))
}

/// A browser asks for a page whenever it likes, also twice and before a person wants it. So
/// what gives a page may look at something and may change nothing.
fn reads(
    app: &Checked,
    start: &str,
    page: Option<&str>,
    effects: &BTreeSet<String>,
) -> Result<(), Diagnostic> {
    // The records of a service have no other way into a page than a view.
    let service = !app.kinds.is_empty();
    let records: Vec<_> = app.kinds.iter().map(|kind| format!("Read<{}>", kind.name)).collect();
    let allowed = |effect: &&String| {
        matches!(effect.as_str(), "Abort" | "Clock" | "Trace")
            || page.is_some() && records.contains(effect)
            || *effect == "Person" && service
    };
    let Some(effect) = effects.iter().find(|effect| !allowed(effect)) else {
        return Ok(());
    };
    let kind = effect.split('<').next().unwrap_or_default();
    let why = match kind {
        "Person" => "nobody can sign in to a program without a service. Take it out".into(),
        "Print" => "nobody reads what a page prints. Take it out, or use trace, which the operator switches on".to_owned(),
        "Read" if page.is_none() && service => "this page is for somebody of whom the service knows nothing. Take it out".into(),
        "Read" => "that store is in memory and empty at each request, so it never has anything for a page. Take it out".into(),
        "Write" => "a browser can ask for a page at any time, also twice. A view only reads. Take it out".into(),
        "Http" => "a call can act outside, and a browser can ask for a page at any time. Make the call in main or through a queue, and take it out here".into(),
        _ => format!("no page can have the effect {effect}. Take it out"),
    };
    let (path, module, at) = reach::trail(app, start, page, effect);
    let of = page.map_or(String::new(), |page| format!(" for the page {page}"));
    let message = format!(
        "{start} has the effect {effect}{of} ({}), and {why}.",
        path.join(" → ")
    );
    Err(Diagnostic::at("H011", &module, at, message))
}

/// Only the host of the pages knows who is there, so main cannot ask it.
pub(crate) fn asks(app: &Checked) -> Result<(), Diagnostic> {
    let main = format!("{}.main", app.entry);
    if !app.effects.get(&main).is_some_and(|row| row.contains("Person")) {
        return Ok(());
    }
    let (path, module, at) = reach::trail(app, &main, None, "Person");
    let message = format!(
        "{main} has the effect Person ({}), and nobody opens a page there. Ask for it in the view of the pages.",
        path.join(" → ")
    );
    Err(Diagnostic::at("H011", &module, at, message))
}

/// The code of a question about who opens a page.
const OPENED: &str = "H013";

/// Who opens each page and who reads each field that a page can show.
pub(crate) fn readers(app: &Checked) -> Vec<(String, &str)> {
    let pages = app.pages.iter().flat_map(|site| &site.pages);
    let pages = pages.map(|page| {
        let who = if page.closed { "signed_in" } else { "everybody" };
        (format!("page {}", page.name), who)
    });
    let fields = app.kinds.iter().flat_map(|kind| {
        let own = move |(field, who)| (format!("access/{} {field}", kind.name), who);
        kind.readers().into_iter().map(own)
    });
    pages.chain(fields).collect()
}

/// One question for each field that an edit made public, and one for each page that it opened
/// to everybody for another reason.
pub(crate) fn opened(app: &Checked, old: &Record) -> Vec<Question> {
    let mut all = Vec::new();
    let pages = || app.pages.iter().flat_map(|site| &site.pages).filter(|page| !page.closed);
    for (name, who) in readers(app) {
        let before = ["member", "editor", "owner"].into_iter().find(|role| old.had(&name, role));
        let (Some(before), "public") = (before, who) else { continue };
        let (form, field) = name.split_once(' ').expect("a form and its field");
        let kind = form.strip_prefix("access/").unwrap_or(form);
        let shows: Vec<_> = pages().filter(|page| page.reads_kind(kind)).map(|page| &*page.name).collect();
        let shown = match shows.is_empty() {
            true => "No page shows it to them yet.".into(),
            false => format!("{} can show it to them.", sentence(shows.iter().copied())),
        };
        let message = format!(
            "{field} in the form {form} is public now, also for somebody who has not signed in. At the last check it was for the role {before}. {shown} Is this intended? If it is, do nothing. If not: aivk form {form} {field}={before}"
        );
        let report = serde_json::json!({"code":OPENED,"field":format!("{form}.{field}"),"pages":shows,"before":before,"message":message});
        all.push(Question { code: OPENED, message, report });
    }
    for page in pages().filter(|page| old.had(&format!("page {}", page.name), "signed_in")) {
        let why = match (page.reads(), page.effects.contains("Person")) {
            (true, true) => "its view asks person.signed_in() and decides itself who sees what",
            (true, false) if !all.is_empty() => continue,
            (true, false) => "its view reads only what is public",
            (false, _) => "its view reads no record any more, and what stands in the source is for everybody",
        };
        let message = format!(
            "Everybody can open {} now, because {why}. At the last check somebody had to sign in. Is this intended? If it is, do nothing. If not, undo that edit.",
            page.name
        );
        let report = serde_json::json!({"code":OPENED,"page":page.name,"before":"signed_in","message":message});
        all.push(Question { code: OPENED, message, report });
    }
    all
}

/// The effects of a function in a sentence about it.
fn acts(effects: &BTreeSet<String>) -> Option<String> {
    let names = sentence(effects.iter().map(String::as_str));
    (!effects.is_empty()).then(|| format!("has the effect {names}"))
}

/// The names of these pages in a sentence.
fn sentence<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: BTreeSet<_> = names.collect();
    names.into_iter().collect::<Vec<_>>().join(", ")
}
