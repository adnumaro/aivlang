// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Operator-approved HTTPS destinations and what the operator expects back.
//! A call that is absent from this table has no client, so no source text can
//! approve it. A reply that differs from the declaration arrives as Unknown.
use super::{Diagnostic, manifest::service_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
    pub host: String,
    #[serde(default = "https")]
    pub port: u16,
    /// Total budget for resolution, handshake, request and reply.
    pub timeout_ms: u32,
    pub max_bytes: u32,
    /// Name of the environment variable that holds a bearer credential.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_env: Option<String>,
    /// Reach a local test double, and only a loopback address.
    #[serde(default)]
    pub test_loopback: bool,
    /// Encoding of request bodies, "json" or "form".
    #[serde(default = "json")]
    pub body: String,
    /// Headers with a constant value, such as an API version.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fixed: BTreeMap<String, String>,
    /// Response headers that accompany every outcome with a response.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
    /// The digest of samples/NAME.toml as the Kit read it beside the form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<String>,
    /// The record that a declared refusal carries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub types: BTreeMap<String, Vec<String>>,
    /// What the program calls a text of the provider, as `Status.failed`. Only a
    /// contract says it, and it says every one. In aiv.toml the text itself
    /// becomes the constructor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constructors: Option<BTreeMap<String, String>>,
    /// Alternatives by name. Only a contract file declares them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub choices: BTreeMap<String, Choice>,
    pub calls: BTreeMap<String, Call>,
}

/// An object that has one of several forms. A text in it says which.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// The place of that text.
    pub by: String,
    /// The constructor that carries a text without a case of its own. Without
    /// one such a text is an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    pub cases: Vec<Case>,
}

/// One text of the provider, and the fields that an object with it has.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
}

/// Inputs named in the path or a header go there. The rest form the body.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub method: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Inputs that the program wraps in a type of their own, by type name. The
    /// provider still receives the plain value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub distinct: BTreeMap<String, String>,
    pub reply: String,
    #[serde(default = "ok")]
    pub accept: Vec<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refuse: Vec<u16>,
    /// How often one decision may lead to this call through the queue. An
    /// answer can ask for the next one until then. Once if it is not stated.
    #[serde(default = "once", skip_serializing_if = "is_once")]
    pub sequence: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    String,
    Int,
    Bool,
    Named(String),
    List(Box<Kind>),
    Optional(Box<Kind>),
}

/// `name:Type` or `name:Type@outer.inner` for another place in the body. In an
/// object whose keys are data, `@{key}` is the key of an entry and `@{value}`
/// the whole value beside it. No path has braces.
#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    /// Empty for a whole value.
    pub path: Vec<String>,
}

impl Field {
    pub fn is_key(&self) -> bool {
        self.path.first().is_some_and(|key| key == KEY)
    }
}

const KEY: &str = "{key}";
const VALUE: &str = "{value}";

/// What the provider writes and the constructor that the program sees.
#[derive(Debug)]
pub struct Text {
    pub text: String,
    pub name: String,
}

#[derive(Debug)]
pub enum Shape {
    /// Every text value that the operator expects.
    Set(Vec<Text>),
    Record(Vec<Field>),
    Choice {
        by: Vec<String>,
        /// The text of the provider and the fields that come with it.
        cases: Vec<(Text, Vec<Field>)>,
        /// The constructor that carries any other text.
        other: Option<String>,
    },
}

impl Shape {
    /// Every field, of each case.
    fn fields(&self) -> Vec<&Field> {
        match self {
            Self::Set(_) => Vec::new(),
            Self::Record(fields) => fields.iter().collect(),
            Self::Choice { cases, .. } => cases.iter().flat_map(|(_, fields)| fields).collect(),
        }
    }

    /// An entry of an object whose keys are data.
    pub fn is_entry(&self) -> bool {
        matches!(self, Self::Record(fields) if fields.iter().any(Field::is_key))
    }
}

pub enum Piece {
    Text(String),
    Input(usize),
}

/// The checked template. Each input index has exactly one place in the request.
pub struct Template {
    pub inputs: Vec<Field>,
    pub path: Vec<Piece>,
    pub headers: Vec<(String, usize)>,
    pub body: Vec<usize>,
}

/// Where a destination breaks a rule. Rows count from zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// A key of the destination, as host.
    Key(&'static str),
    /// All calls together.
    Calls,
    /// A call and its key, as path.
    Call(String, &'static str),
    /// A call and a name in its path.
    Piece(String, String),
    /// A call and the row of an input.
    Input(String, usize),
    /// A type and its row.
    Type(String, Option<usize>),
    /// A choice, one of its cases and a row of that.
    Case(String, usize, Option<usize>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub at: At,
    /// An earlier row that has a part in it.
    pub with: Option<usize>,
    pub why: &'static str,
}

impl Fault {
    fn new(at: At, why: &'static str) -> Self {
        let with = None;
        Self { at, with, why }
    }
}

/// What the compiler accepts as a type and the host cannot decode or send. A
/// contract refuses it with one of these sentences, and the book lists them all.
pub mod limit {
    pub const TYPE: &str = "A type has at most 64 letters and digits, and no name of the language or of outbound, such as List or Outcome.";
    pub const CONSTRUCTOR: &str = "A constructor has at most 64 letters and digits.";
    pub const FIELD: &str = "A field has at most 64 characters, and none is called by.";
    pub const PARAMETERS: &str = "A type has no parameters.";
    pub const EQUATION: &str = "The file holds only types and no functions.";
    pub const KIND: &str = "The type of a field is String, Int, Bool, a type of this file, List(T), or Result(T, Nil) for a value that may be missing.";
    pub const UNNAMED: &str = "Each field has a name, except the one value in a wrapper such as Order(String), and in Other(String), which carries any other text.";
    pub const COUNT: &str =
        "A type has 1 to 64 fields, or 1 to 64 constructors beside Other(String).";
    pub const DEPTH: &str = "Types nest at most six deep, and none contains itself.";
    pub const SIZE: &str = "A type has at most 4096 fields and constructors. Those of a type inside it count again wherever it is used.";
    pub const TAKEN: &str = "The name ChargeInput is reserved for the inputs of the call charge.";
    pub const INPUT: &str = "The inputs of a call are a record. Each is a String, Int, Bool, a type with only constructors such as Status, or a wrapper such as Order(String).";
    pub const INPUTS: &str = "A call has at most 32 inputs.";
    pub const REPLY: &str =
        "A reply holds no wrapper such as Order(String) and no inputs of a call.";
    pub const ALL: [&str; 14] = [
        TYPE,
        CONSTRUCTOR,
        FIELD,
        PARAMETERS,
        EQUATION,
        KIND,
        UNNAMED,
        COUNT,
        DEPTH,
        SIZE,
        TAKEN,
        INPUT,
        INPUTS,
        REPLY,
    ];
}

/// The rules about values and places, in the words of a contract.
pub mod rule {
    pub const VALUE: &str = "This value is not accepted.";
    pub const DOUBLE: &str = "localhost is the one host of a test double. With host=localhost set test_loopback=true, and with any other host set it to false.";
    pub const CALLS: &str = "A destination has at most 32 calls.";
    pub const ALIKE: &str = "Another call has inputs of the same name. Choose another name.";
    pub const UNKNOWN: &str = "It is no input of this call.";
    pub const CARRIES: &str = "A header and the path carry a String.";
    pub const PATH: &str = "A path holds letters, digits and / - . _ ~ : , @ |, and its query ? & = too. A text with any other character goes in as an input, as {id}.";
    pub const PERCENT: &str =
        "The host encodes what needs it, so with % one path could be written in two ways.";
    pub const HEADER: &str = "Use a lowercase header name that is not in fixed and that no other input uses. The host owns framing, cookies and authorization.";
    pub const KEYED: &str = "{key} and {value} read an object that the provider sends. An input has a place of its own.";
    pub const TWICE: &str = "The path of the call takes this value, and a value goes to one place. For the other, declare a second input of the same type.";
    pub const COVERED: &str = "Another input already fills this place in the body.";
    pub const BODILESS: &str = "This call sends no body. An input goes into the path or a header.";
    pub const RECORD: &str = "Name a record of the destination's types.";
    pub const STATUS: &str = "List each status once across accept and refuse.";
    pub const BODILESS_ANSWER: &str = "HTTP gives 204 and 205 no body, and an answer is read from its body. Without the status here such a reply is outbound.Unknown.";
    pub const ERROR: &str =
        "A call lists refuse, so name the record that a refusal carries, as error=Problem.";
    pub const TEXTS: &str = "Another constructor of this type has this text.";
    pub const ENTRY: &str = "A record with {key} has one such field, a String, and stands in a List. {value} stands beside a {key}.";
}

/// How many fields and texts a type has, with every type inside it written out,
/// as the plan of the host does.
const SIZE: usize = 4096;

fn https() -> u16 {
    443
}

fn json() -> String {
    "json".into()
}

fn ok() -> Vec<u16> {
    vec![200]
}

fn once() -> u16 {
    1
}

fn is_once(sequence: &u16) -> bool {
    *sequence == 1
}

impl Kind {
    // Only a complete field can be optional. A list never holds an absent item.
    fn parse(text: &str) -> Option<Self> {
        match text.strip_suffix('?') {
            Some(inner) => Some(Self::Optional(Box::new(Self::required(inner)?))),
            None => Self::required(text),
        }
    }

    fn required(text: &str) -> Option<Self> {
        if let Some(inner) = text.strip_prefix("List(") {
            // `List(T~)` comes from a contract file. An item that does not fit is
            // lost alone, and the program receives an error in its place.
            let inner = inner.strip_suffix(')')?;
            let item = match inner.strip_suffix('~') {
                Some(item) => Self::Optional(Box::new(Self::required(item)?)),
                None => Self::required(inner)?,
            };
            return Some(Self::List(Box::new(item)));
        }
        Some(match text {
            "String" => Self::String,
            "Int" => Self::Int,
            "Bool" => Self::Bool,
            name if type_name(name) => Self::Named(name.into()),
            _ => return None,
        })
    }

    /// What a list holds, and whether an item that does not fit is lost alone.
    pub fn item(&self) -> Option<(&Self, bool)> {
        match self {
            Self::List(inner) => Some(match &**inner {
                Self::Optional(item) => (item, true),
                item => (item, false),
            }),
            _ => None,
        }
    }

    /// A name that stands directly in a list, where an entry belongs.
    fn listed(&self) -> bool {
        match self {
            Self::List(_) => {
                let (item, _) = self.item().expect("a list");
                matches!(item, Self::Named(_)) || item.listed()
            }
            Self::Optional(inner) => inner.listed(),
            _ => false,
        }
    }

    fn reference(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            Self::List(inner) | Self::Optional(inner) => inner.reference(),
            _ => None,
        }
    }
}

/// A name that a type of a destination can have. The language and `outbound` own
/// the others.
pub fn type_name(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric())
        && !matches!(
            name,
            "String"
                | "Int"
                | "Bool"
                | "Float"
                | "List"
                | "Result"
                | "Nil"
                | "BitArray"
                | "Outcome"
        )
}

/// The keys of `outer.inner`, a place in a reply.
pub fn body_place(path: &str) -> Option<Vec<String>> {
    let path: Vec<_> = path.split('.').map(str::to_owned).collect();
    let valid = |key: &String| {
        (1..=64).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    (path.len() <= 8 && path.iter().all(valid)).then_some(path)
}

/// A dedicated variable. Never send a database URL, storage key or toolchain
/// setting away.
pub fn secret_name(env: &str) -> bool {
    (1..=63).contains(&env.len())
        && env.starts_with(|c: char| c.is_ascii_uppercase())
        && env
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        && !env.starts_with("AIV_")
        && !env.starts_with("ERL_")
        && !env.starts_with("LD_")
        && !env.starts_with("DYLD_")
        && !aiv_runtime::BEAM_ENV.contains(&env)
}

/// A text of the provider that becomes a constructor.
pub fn text_name(text: &str) -> bool {
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

/// The rows of a record. One that is not accepted is a fault and no field.
fn fields(rows: &[String], at: impl Fn(usize) -> At, found: &mut Vec<Fault>) -> Vec<Field> {
    let mut seen = BTreeSet::new();
    let mut fields = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let field = || {
            let (name, rest) = row.split_once(':')?;
            let (kind, path) = rest.split_once('@').unwrap_or((rest, name));
            let path = match path {
                KEY => vec![KEY.into()],
                VALUE => Vec::new(),
                path => body_place(path)?,
            };
            Some(Field {
                name: Some(name).filter(|name| service_name(name))?.into(),
                kind: Kind::parse(kind)?,
                path,
            })
        };
        match field().filter(|field| seen.insert(field.name.clone())) {
            Some(field) => fields.push(field),
            None => found.push(Fault::new(at(i), rule::VALUE)),
        }
    }
    fields
}

/// `charge_card` and `charge-card` both become `ChargeCard`.
pub fn pascal(text: &str) -> String {
    let mut name = String::new();
    for word in text.split(['_', '-', '.']) {
        let mut letters = word.chars();
        name.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        name.push_str(letters.as_str());
    }
    name
}

/// The request record that a queued call builds from a committed value.
pub fn input_type(call: &str) -> String {
    pascal(call) + "Input"
}

/// The headers with a constant text, and those of a reply that the program reads.
pub fn fixed_headers(all: &BTreeMap<String, String>) -> bool {
    all.len() <= 16
        && all
            .iter()
            .all(|(name, text)| request_header(name) && header_text(text))
}

pub fn kept_headers(all: &[String]) -> bool {
    let once: BTreeSet<_> = all.iter().collect();
    once.len() == all.len()
        && all.len() <= 8
        && all
            .iter()
            .all(|name| header_name(name) && name != "set-cookie")
}

pub fn dns_name(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        // A numeric final label could be read as an address.
        && host
            .rsplit('.')
            .next()
            .is_some_and(|last| last.starts_with(|c: char| c.is_ascii_lowercase()))
}

pub fn header_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Where a path template breaks its rule, by character from one, and the rest of
/// that sentence.
pub fn path_fault(path: &str) -> Option<(usize, String)> {
    let at = |byte: usize| path[..byte].chars().count() + 1;
    if !path.starts_with('/') || path.starts_with("//") {
        return Some((1, ". Start with one /. The host has its own field.".into()));
    }
    if path.len() > 512 {
        return Some((513, ". A path has at most 512 characters.".into()));
    }
    let (mut start, mut rest) = (0, path);
    loop {
        let (text, input) = match rest.split_once('{') {
            Some((text, input)) => (text, Some(input)),
            None => (rest, None),
        };
        let odd = |c: char| !c.is_ascii_alphanumeric() && !"/-._~?&=:,@|".contains(c);
        if let Some((i, c)) = text.char_indices().find(|(_, c)| odd(*c)) {
            let why = match c {
                '%' => format!(" is '%'. {} {}", rule::PERCENT, rule::PATH),
                c => format!(" is {c:?}. {}", rule::PATH),
            };
            return Some((at(start + i), why));
        }
        let Some(input) = input else { break };
        let open = start + text.len();
        // A value fills a whole segment or query value. It is percent-encoded.
        let whole = input.split_once('}').filter(|(_, after)| {
            text.ends_with(['/', '=']) && (after.is_empty() || after.starts_with(['/', '?', '&']))
        });
        let Some((name, after)) = whole else {
            let why = ". An input fills a whole segment or query value, as /{id} or ?page={page}.";
            return Some((at(open), why.into()));
        };
        if !service_name(name) {
            let why = ". An input has the name of a field, as {id}.";
            return Some((at(open), why.into()));
        }
        if path[..open].contains(&format!("{{{name}}}")) {
            let why =
                format!(". {{{name}}} is already in this path, and a value goes to one place.");
            return Some((at(open), why));
        }
        (start, rest) = (open + name.len() + 2, after);
    }
    let mut start = 0;
    for segment in path.split(['/', '?']) {
        if matches!(segment, "." | "..") {
            return Some((at(start), ". A segment is not . or ..".into()));
        }
        start += segment.len() + 1;
    }
    None
}

/// The text of a constant header.
pub fn header_text(value: &str) -> bool {
    (1..=256).contains(&value.len())
        && value.trim() == value
        && value
            .bytes()
            .all(|b| (b' '..=b'~').contains(&b) && b != b'"' && b != b'\\')
}

/// The host owns framing, identity and authentication.
pub fn request_header(name: &str) -> bool {
    header_name(name)
        && !name.starts_with("proxy-")
        && !matches!(
            name,
            "accept"
                | "accept-encoding"
                | "authorization"
                | "connection"
                | "content-encoding"
                | "content-length"
                | "content-type"
                | "cookie"
                | "expect"
                | "host"
                | "keep-alive"
                | "te"
                | "trailer"
                | "transfer-encoding"
                | "upgrade"
        )
}

impl Destination {
    /// Named types with resolved references. None for any invalid declaration.
    pub fn shapes(&self) -> Option<BTreeMap<String, Shape>> {
        let mut found = Vec::new();
        let shapes = self.shaped(&mut found);
        found.is_empty().then_some(shapes)
    }

    /// What the program calls a text of a type.
    fn constructor(&self, of: &str, text: &str) -> String {
        match &self.constructors {
            Some(names) => names.get(&format!("{of}.{text}")).cloned(),
            None => Some(pascal(text)),
        }
        .unwrap_or_default()
    }

    /// The types and everything that is not accepted in them.
    fn shaped(&self, found: &mut Vec<Fault>) -> BTreeMap<String, Shape> {
        let mut shapes = BTreeMap::new();
        // All constructors share the namespace of one generated module.
        let mut constructors: BTreeSet<_> = self.calls.keys().map(|c| input_type(c)).collect();
        let distinct = self.calls.values().flat_map(|c| c.distinct.values());
        for name in distinct.collect::<BTreeSet<_>>() {
            let at = At::Type(name.clone(), None);
            if !type_name(name) {
                found.push(Fault::new(at, limit::TYPE));
            } else if !constructors.insert(name.clone()) {
                found.push(Fault::new(at, limit::TAKEN));
            }
        }
        // A record is its own constructor, and so is what carries any other text.
        let records = self.types.iter();
        let records = records.filter(|(_, rows)| rows.iter().any(|row| row.contains(':')));
        let others = self.choices.iter();
        let others = others.filter_map(|(name, choice)| Some((name, choice.other.as_ref()?)));
        for (of, name) in records.map(|(name, _)| (name, name)).chain(others) {
            let nominal = name.starts_with(|c: char| c.is_ascii_uppercase())
                && name.bytes().all(|b| b.is_ascii_alphanumeric());
            let at = At::Type(of.clone(), None);
            if !nominal || name.len() > 64 {
                found.push(Fault::new(at, limit::CONSTRUCTOR));
            } else if !constructors.insert(name.clone()) {
                found.push(Fault::new(at, limit::TAKEN));
            }
        }
        // One text of a type, with the constructor that the program sees.
        let mut named = |of: &str, before: &[&Text], text: &str| {
            let name = self.constructor(of, text);
            let (mut with, mut why) = (None, None);
            if !text_name(text) || name.is_empty() {
                why = Some(rule::VALUE);
            } else if let Some(i) = before.iter().position(|known| known.text == text) {
                (with, why) = (Some(i), Some(rule::TEXTS));
            } else if !constructors.insert(name.clone()) {
                why = Some(limit::TAKEN);
            }
            let text = text.to_owned();
            (Text { text, name }, with, why)
        };
        for (name, rows) in &self.types {
            let row = |i| At::Type(name.clone(), Some(i));
            let whole = |why| Fault::new(At::Type(name.clone(), None), why);
            if !type_name(name) {
                found.push(whole(limit::TYPE));
            }
            if !(1..=64).contains(&rows.len()) {
                found.push(whole(limit::COUNT));
            }
            let shape = if rows.iter().any(|row| row.contains(':')) {
                Shape::Record(fields(rows, row, found))
            } else {
                let mut texts: Vec<Text> = Vec::new();
                for (i, text) in rows.iter().enumerate() {
                    let (text, with, why) = named(name, &texts.iter().collect::<Vec<_>>(), text);
                    found.extend(why.map(|why| Fault {
                        with,
                        ..Fault::new(row(i), why)
                    }));
                    texts.push(text);
                }
                Shape::Set(texts)
            };
            shapes.insert(name.clone(), shape);
        }
        for (name, choice) in &self.choices {
            let whole = |why| Fault::new(At::Type(name.clone(), None), why);
            let by = body_place(&choice.by);
            for (good, why) in [
                (type_name(name), limit::TYPE),
                (!shapes.contains_key(name), limit::TAKEN),
                ((1..=64).contains(&choice.cases.len()), limit::COUNT),
                (by.is_some(), rule::VALUE),
            ] {
                if !good {
                    found.push(whole(why));
                }
            }
            let mut cases: Vec<(Text, Vec<Field>)> = Vec::new();
            for (i, case) in choice.cases.iter().enumerate() {
                let at = |row| At::Case(name.clone(), i, row);
                let before: Vec<_> = cases.iter().map(|(text, _)| text).collect();
                let (text, with, why) = named(name, &before, &case.text);
                found.extend(why.map(|why| Fault {
                    with,
                    ..Fault::new(at(None), why)
                }));
                let rows = fields(&case.rows, |row| at(Some(row)), found);
                if rows.len() > 64 {
                    found.push(Fault::new(at(None), limit::COUNT));
                }
                // A case is an object with keys of its own.
                let entries = rows.iter().enumerate();
                let entries = entries.filter(|(_, f)| f.is_key() || f.path.is_empty());
                found.extend(entries.map(|(row, _)| Fault::new(at(Some(row)), rule::ENTRY)));
                cases.push((text, rows));
            }
            let by = by.unwrap_or_default();
            let other = choice.other.clone();
            shapes.insert(name.clone(), Shape::Choice { by, cases, other });
        }
        self.entries(&shapes, found);
        self.nested(&shapes, found);
        shapes
    }

    fn spot(&self, name: &str, row: usize) -> At {
        let Some(choice) = self.choices.get(name) else {
            return At::Type(name.into(), Some(row));
        };
        let mut left = row;
        for (i, case) in choice.cases.iter().enumerate() {
            if left < case.rows.len() {
                return At::Case(name.into(), i, Some(left));
            }
            left -= case.rows.len();
        }
        At::Type(name.into(), None)
    }

    /// A record with a key is an entry of an object. It has one key, a String,
    /// and stands in a list. Only an entry reads a whole value.
    fn entries(&self, shapes: &BTreeMap<String, Shape>, found: &mut Vec<Fault>) {
        for (name, shape) in shapes {
            let entry = shape.is_entry();
            let mut keys = 0;
            for (i, field) in shape.fields().into_iter().enumerate() {
                keys += usize::from(field.is_key());
                let inner = field.kind.reference().map(|name| shapes.get(name));
                if matches!(inner, Some(None)) {
                    found.push(Fault::new(self.spot(name, i), limit::REPLY));
                }
                let inner = inner.flatten();
                let alone = inner.is_some_and(Shape::is_entry) && !field.kind.listed();
                let whole = matches!(shape, Shape::Record(_)) && field.path.is_empty() && !entry;
                if field.is_key() && (keys > 1 || field.kind != Kind::String) || whole || alone {
                    found.push(Fault::new(self.spot(name, i), rule::ENTRY));
                }
            }
        }
    }

    /// A type nests at most six deep and never in itself. Written out in full it
    /// has a size that a build can hold. After each round one more level is known,
    /// so a wide type costs no more than a narrow one.
    fn nested(&self, shapes: &BTreeMap<String, Shape>, found: &mut Vec<Fault>) {
        let mut known: BTreeMap<&str, usize> = BTreeMap::new();
        for _ in 0..6 {
            let size = |shape: &Shape| {
                let texts = match shape {
                    Shape::Set(texts) => texts.len(),
                    Shape::Choice { cases, .. } => cases.len(),
                    Shape::Record(_) => 0,
                };
                shape.fields().iter().try_fold(texts, |sum, field| {
                    let inner = field.kind.reference();
                    let inner = inner.filter(|name| shapes.contains_key(*name));
                    let inner = inner.map_or(Some(0), |name| known.get(name).copied())?;
                    Some(sum.saturating_add(inner).saturating_add(1))
                })
            };
            let new = shapes.iter();
            let new = new.filter(|(name, _)| !known.contains_key(name.as_str()));
            let new: Vec<_> = new
                .filter_map(|(name, shape)| Some((name.as_str(), size(shape)?)))
                .collect();
            known.extend(new);
        }
        for name in shapes.keys() {
            let why = match known.get(name.as_str()) {
                None => limit::DEPTH,
                Some(size) if *size > SIZE => limit::SIZE,
                Some(_) => continue,
            };
            found.push(Fault::new(At::Type(name.clone(), None), why));
        }
    }
}

impl Call {
    pub fn template(&self, shapes: &BTreeMap<String, Shape>) -> Option<Template> {
        let mut found = Vec::new();
        let template = self.placed("", &BTreeMap::new(), shapes, &mut found);
        found.is_empty().then_some(template)
    }

    /// The template of the request, and everything that is not accepted in it.
    fn placed(
        &self,
        call: &str,
        fixed: &BTreeMap<String, String>,
        shapes: &BTreeMap<String, Shape>,
        found: &mut Vec<Fault>,
    ) -> Template {
        let key = |key| At::Call(call.into(), key);
        let row = |i| At::Input(call.into(), i);
        let bodiless = matches!(self.method.as_str(), "GET" | "DELETE");
        if !bodiless && !matches!(self.method.as_str(), "POST" | "PUT" | "PATCH") {
            found.push(Fault::new(key("method"), rule::VALUE));
        }
        if !(1..=1000).contains(&self.sequence) {
            found.push(Fault::new(key("sequence"), rule::VALUE));
        }
        let inputs = fields(&self.inputs, row, found);
        if inputs.len() > 32 {
            found.push(Fault::new(key("inputs"), limit::INPUTS));
        }
        let mut odd = BTreeSet::new();
        for (i, field) in inputs.iter().enumerate() {
            let sends = match &field.kind {
                Kind::String | Kind::Int | Kind::Bool => true,
                Kind::Named(name) => matches!(shapes.get(name), Some(Shape::Set(_))),
                Kind::List(_) | Kind::Optional(_) => false,
            };
            if !sends || field.is_key() || field.path.is_empty() {
                let why = if sends { rule::KEYED } else { limit::INPUT };
                found.push(Fault::new(row(i), why));
                odd.insert(i);
            }
        }
        let find = |name: &str| inputs.iter().position(|field| field.name == name);
        let text = |i: usize| inputs[i].kind == Kind::String;
        let mut path = Vec::new();
        let mut placed = BTreeSet::new();
        if path_fault(&self.path).is_some() {
            found.push(Fault::new(key("path"), rule::VALUE));
        } else {
            let mut rest = self.path.as_str();
            while let Some((before, tail)) = rest.split_once('{') {
                let (name, after) = tail.split_once('}').expect("a path without a fault");
                path.push(Piece::Text(before.into()));
                match find(name) {
                    Some(i) => {
                        if !text(i) {
                            let at = At::Piece(call.into(), name.into());
                            found.push(Fault::new(at, rule::CARRIES));
                        }
                        placed.insert(i);
                        path.push(Piece::Input(i));
                    }
                    None => {
                        let at = At::Piece(call.into(), name.into());
                        found.push(Fault::new(at, rule::UNKNOWN));
                    }
                }
                rest = after;
            }
            path.push(Piece::Text(rest.into()));
        }
        let mut headers = Vec::new();
        for (name, input) in &self.headers {
            let Some(i) = find(input) else {
                found.push(Fault::new(key("headers"), rule::UNKNOWN));
                continue;
            };
            if !request_header(name) || fixed.contains_key(name) {
                found.push(Fault::new(row(i), rule::HEADER));
            } else if !text(i) && !odd.contains(&i) {
                found.push(Fault::new(row(i), rule::CARRIES));
            }
            if !placed.insert(i) {
                found.push(Fault::new(row(i), rule::TWICE));
            }
            headers.push((name.clone(), i));
        }
        let body: Vec<_> = (0..inputs.len()).filter(|i| !placed.contains(i)).collect();
        for (n, &b) in body.iter().enumerate().filter(|(_, b)| !odd.contains(b)) {
            if bodiless {
                found.push(Fault::new(row(b), rule::BODILESS));
                continue;
            }
            // Two values cannot share a place, and one cannot contain another.
            let covers = |a: &&usize| {
                let (one, two) = (&inputs[**a].path, &inputs[b].path);
                !odd.contains(*a) && (one.starts_with(two) || two.starts_with(one))
            };
            if let Some(a) = body[..n].iter().find(covers) {
                let with = Some(*a);
                let fault = Fault::new(row(b), rule::COVERED);
                found.push(Fault { with, ..fault });
            }
        }
        let plain = |name: &String| {
            let own = find(name).map(|i| &inputs[i].kind);
            matches!(own, Some(Kind::String | Kind::Int | Kind::Bool))
        };
        if !self.distinct.keys().all(plain) {
            found.push(Fault::new(key("inputs"), rule::VALUE));
        }
        if !record(shapes.get(&self.reply)) {
            found.push(Fault::new(key("reply"), rule::RECORD));
        }
        Template {
            inputs,
            path,
            headers,
            body,
        }
    }

    /// The key at fault and its rule.
    fn statuses(&self) -> Option<(&'static str, &'static str)> {
        let within = |list: &[u16], low, high| list.iter().all(|s| (low..=high).contains(s));
        let distinct: BTreeSet<_> = self.accept.iter().chain(&self.refuse).collect();
        if self.accept.is_empty()
            || !within(&self.accept, 200, 299)
            || !within(&self.refuse, 400, 599)
        {
            return Some(("refuse", rule::VALUE));
        }
        // A form without this value stands for every success. Nobody lists those.
        let open = self.accept.iter().copied().eq(200..=299);
        if !open && self.accept.iter().any(|s| matches!(s, 204 | 205)) {
            return Some(("accept", rule::BODILESS_ANSWER));
        }
        (distinct.len() != self.accept.len() + self.refuse.len())
            .then_some(("refuse", rule::STATUS))
    }
}

/// A record that a body has as a whole.
fn record(shape: Option<&Shape>) -> bool {
    matches!(shape, Some(shape @ Shape::Record(_)) if !shape.is_entry())
}

impl Destination {
    /// Every rule that this destination breaks. The one place that has them, for
    /// aiv.toml and for contracts.
    pub fn faults(&self) -> Vec<Fault> {
        let d = self;
        let mut found = Vec::new();
        for (key, good) in [
            ("host", dns_name(&d.host)),
            ("port", d.port != 0),
            ("timeout_ms", (1..=60_000).contains(&d.timeout_ms)),
            ("max_bytes", (1..=1_048_576).contains(&d.max_bytes)),
            ("body", matches!(d.body.as_str(), "json" | "form")),
            ("fixed", fixed_headers(&d.fixed)),
            ("keep", kept_headers(&d.keep)),
        ] {
            if !good {
                found.push(Fault::new(At::Key(key), rule::VALUE));
            }
        }
        // Another name could lead anywhere, and the host looks it up before it
        // sees the address.
        if d.test_loopback != (d.host == "localhost") {
            found.push(Fault::new(At::Key("test_loopback"), rule::DOUBLE));
        }
        if !(1..=32).contains(&d.calls.len()) {
            found.push(Fault::new(At::Calls, rule::CALLS));
        }
        let mut names = BTreeSet::new();
        for call in d.calls.keys() {
            let at = || At::Call(call.clone(), "method");
            if !service_name(call) {
                found.push(Fault::new(at(), rule::VALUE));
            } else if !names.insert(input_type(call)) {
                found.push(Fault::new(at(), rule::ALIKE));
            }
        }
        let shapes = d.shaped(&mut found);
        if d.error
            .as_ref()
            .is_some_and(|error| !record(shapes.get(error)))
        {
            found.push(Fault::new(At::Key("error"), rule::RECORD));
        }
        for (call, spec) in &d.calls {
            spec.placed(call, &d.fixed, &shapes, &mut found);
            let fault = spec.statuses();
            found.extend(fault.map(|(key, why)| Fault::new(At::Call(call.clone(), key), why)));
        }
        let refuses = d.calls.values().any(|call| !call.refuse.is_empty());
        if refuses && d.error.is_none() {
            found.push(Fault::new(At::Key("error"), rule::ERROR));
        }
        found
    }

    /// The first of them: the key at fault and the advice of the manifest.
    pub fn fault(&self) -> Option<(String, String)> {
        const TYPES: &str = "Declare each type in contracts/outbound/NAME.aivl, a record as Charge(id String, code String) and a closed set as Status = Paid | Failed. Use String, Int, Bool, List(T) and other declared types. Keep constructors distinct and references acyclic.";
        let Fault { at, why, .. } = self.faults().into_iter().next()?;
        let row = |row: Option<usize>| row.map_or(String::new(), |row| format!(".{row}"));
        let statuses = |call: &str| {
            format!(
                "Invalid statuses for {call}. List accept from 200 to 299 without 204 and 205 (default 200) and refuse from 400 to 599, each once. Declare error for the body of a refusal."
            )
        };
        let (key, advice) = match &at {
            At::Key("error") if why == rule::ERROR => {
                let mut calls = self.calls.iter();
                let call = calls.find(|(_, call)| !call.refuse.is_empty());
                let call = call.map_or("", |(name, _)| name);
                (format!("calls.{call}.accept"), statuses(call))
            }
            At::Key(key) => {
                let advice = match *key {
                    "host" => {
                        "Set host to one lowercase DNS name. Omit the scheme, port, path, credentials, wildcards and numeric addresses."
                    }
                    "test_loopback" => {
                        "Set test_loopback=true with host=localhost, for a test double on this machine, and with no other host."
                    }
                    "error" => "Set error to a record declared in contracts/outbound/NAME.aivl.",
                    "body" | "fixed" | "keep" => {
                        "Use body=json or body=form. In fixed and keep use lowercase header names, at most 16 and 8. The host owns framing, cookies and authorization."
                    }
                    _ => {
                        "Set timeout_ms from 1 to 60000 and max_bytes from 1 to 1048576. Omit port for 443."
                    }
                };
                ((*key).into(), advice.into())
            }
            At::Calls => ("calls".into(), CALLS.into()),
            At::Call(_, "method") if why != rule::VALUE => ("calls".into(), CALLS.into()),
            At::Call(call, _) if !service_name(call) => ("calls".into(), CALLS.into()),
            At::Type(name, None) if self.choices.contains_key(name) => {
                (format!("choices.{name}"), TYPES.into())
            }
            At::Type(name, at) => (format!("types.{name}{}", row(*at)), TYPES.into()),
            At::Case(name, i, at) => (format!("choices.{name}.{i}{}", row(*at)), TYPES.into()),
            At::Call(call, "accept" | "refuse") => (format!("calls.{call}.accept"), statuses(call)),
            At::Call(call, _) | At::Input(call, _) | At::Piece(call, _) => (
                format!("calls.{call}"),
                format!(
                    "Invalid template for {call}. Use GET, POST, PUT, PATCH or DELETE and an absolute path. Declare the inputs in contracts/outbound/NAME.aivl with String, Int, Bool or a closed set, and reply as a declared record. Place each input once, as a String in {{name}} or a header, or in the body of a POST, PUT or PATCH."
                ),
            ),
        };
        Some((key, advice))
    }
}

const CALLS: &str =
    "Give 1 to 32 calls with distinct lowercase names, as aivk form outbound/NAME charge.method=POST.";

pub(crate) fn validate(destinations: &BTreeMap<String, Destination>) -> Result<(), Diagnostic> {
    for (name, d) in destinations {
        if !service_name(name) {
            return Err(Diagnostic::project(
                "N101",
                "Name each form in contracts/outbound/ with one lowercase identifier.",
            ));
        }
        if let Some((_, message)) = d.fault() {
            return Err(Diagnostic::project(
                "N101",
                format!("outbound/{name} · {message}"),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest;

    fn check(outbound: &str) -> Result<crate::Manifest, crate::Diagnostic> {
        manifest(&format!(
            "entry = 'main'\n[modules.main]\nexports = ['main']\n{outbound}"
        ))
    }

    const PAYMENTS: &str = "[outbound.payments]\nhost = 'pay.example.test'\ntimeout_ms = 1000\nmax_bytes = 4096\nsecret_env = 'PAY_TOKEN'\nbody = 'form'\nfixed = { api-version = '2026-11-01' }\nkeep = ['request-id']\nerror = 'Problem'\n\
        [outbound.payments.types]\nStatus = ['paid', 'in-review']\nCharge = ['id:String', 'status:Status', 'lines:List(Line)@data.lines']\nLine = ['amount:Int']\nProblem = ['code:String?@error.code']\n\
        [outbound.payments.calls.charge]\nmethod = 'POST'\npath = '/v1/{order}/charges?mode={mode}'\nheaders = { idempotency-key = 'key' }\ninputs = ['key:String', 'order:String', 'mode:String', 'amount:Int', 'note:String@metadata.note']\nreply = 'Charge'\nrefuse = [402]\n";

    #[test]
    fn every_input_has_one_approved_place() {
        let m = check(PAYMENTS).unwrap();
        let destination = &m.outbound["payments"];
        assert_eq!(destination.port, 443);
        assert!(!destination.test_loopback);
        let shapes = destination.shapes().unwrap();
        let call = &destination.calls["charge"];
        assert_eq!(call.accept, [200]);
        let template = call.template(&shapes).unwrap();
        assert_eq!(template.body, [3, 4]);
        assert_eq!(template.inputs[4].path, ["metadata", "note"]);
        assert_eq!(template.headers, [("idempotency-key".to_string(), 0)]);
        let Shape::Record(fields) = &shapes["Problem"] else {
            panic!()
        };
        assert_eq!(fields[0].kind, Kind::Optional(Box::new(Kind::String)));
        assert_eq!(fields[0].path, ["error", "code"]);
        assert_eq!(pascal("in-review"), "InReview");
    }

    #[test]
    fn invalid_destinations_never_reach_the_generator() {
        for (from, to) in [
            ("pay.example.test", "https://pay.example.test"),
            ("pay.example.test", "pay.example.test:443"),
            ("pay.example.test", "user@pay.example.test"),
            ("pay.example.test", "*.example.test"),
            ("pay.example.test", "169.254.169.254"),
            ("pay.example.test", "0x7f000001"),
            ("pay.example.test", "Pay.example.test"),
            ("timeout_ms = 1000", "timeout_ms = 0"),
            ("max_bytes = 4096", "max_bytes = 1048577"),
            ("max_bytes = 4096", "max_bytes = 4096\nport = 0"),
            ("'form'", "'multipart'"),
            ("api-version", "authorization"),
            ("api-version", "Api-Version"),
            // The same header cannot have a constant and an input.
            ("api-version", "idempotency-key"),
            ("'2026-11-01'", "\"a\\r\\nb: c\""),
            ("['request-id']", "['set-cookie']"),
            ("['request-id']", "['request-id', 'request-id']"),
            ("error = 'Problem'", "error = 'Status'"),
            ("error = 'Problem'", "error = 'Missing'"),
            ("error = 'Problem'\n", ""),
            ("['paid', 'in-review']", "['paid', 'paid']"),
            ("['paid', 'in-review']", "['paid', 'in review']"),
            // Constructors of one module must differ, even across types.
            ("['paid', 'in-review']", "['paid', 'charge']"),
            ("['paid', 'in-review']", "['paid', 'charge_input']"),
            ("['paid', 'in-review']", "[]"),
            ("'status:Status'", "'status:Missing'"),
            ("'status:Status'", "'status:List(String?)'"),
            ("'status:Status'", "'id:Status'"),
            ("Line = ['amount:Int']", "Line = ['amount:Charge']"),
            ("Line = ['amount:Int']", "Line = ['amount:Int@a..b']"),
            ("Line =", "line ="),
            ("'POST'", "'CONNECT'"),
            ("'POST'", "'post'"),
            // A GET has no body for the remaining inputs.
            ("'POST'", "'GET'"),
            ("/v1/{order}", "v1/{order}"),
            ("/v1/{order}", "//evil.test/{order}"),
            ("/v1/{order}", "/v1/../{order}"),
            ("/v1/{order}", "/v1/x{order}"),
            ("/v1/{order}", "/v1/{order}{order}"),
            ("/v1/{order}", "/v1/{missing}"),
            ("/v1/{order}", "/v1/{amount}"),
            ("/v1/{order}", "/v1/a b/{order}"),
            ("mode={mode}", "mode={order}"),
            ("{ idempotency-key", "{ host"),
            ("{ idempotency-key", "{ Idempotency-Key"),
            ("'amount:Int', 'note", "'amount:Float', 'note"),
            ("'amount:Int', 'note", "'amount:Int?', 'note"),
            ("'amount:Int', 'note", "'amount:Charge', 'note"),
            ("'amount:Int', 'note", "'amount:Int@metadata', 'note"),
            ("reply = 'Charge'", "reply = 'Status'"),
            ("[402]", "[402, 402]"),
            ("[402]", "[302]"),
            ("[402]", "[402]\naccept = []"),
            ("[402]", "[402]\nsequence = 0"),
            ("[402]", "[402]\nsequence = 1001"),
            ("[402]", "[402]\naccept = [302]"),
            ("[402]", "[402]\naccept = [200, 204]"),
        ] {
            let source = PAYMENTS.replacen(from, to, 1);
            assert_ne!(source, PAYMENTS, "{from}");
            let error = check(&source).err().unwrap_or_else(|| panic!("{to}"));
            assert_eq!(error.code, "N101", "{to}: {error:?}");
        }
    }

    #[test]
    fn shape_errors_never_quote_the_manifest() {
        for source in [
            PAYMENTS.replace("secret_env", "secret"),
            PAYMENTS.replace("'PAY_TOKEN'", "['synthetic-credential']"),
            PAYMENTS.replace("timeout_ms = 1000\n", ""),
            PAYMENTS.replace("max_bytes = 4096\n", ""),
            PAYMENTS.replace("'PAY_TOKEN'", "synthetic-credential"),
        ] {
            let error = check(&source).err().unwrap();
            assert!(!error.message.contains("synthetic"), "{error:?}");
            assert!(!error.message.contains("PAY_TOKEN"), "{error:?}");
        }
    }

    /// Entries and choices come from a contract file, never from aiv.toml. This
    /// is the one check of what such a file may combine.
    #[test]
    fn an_entry_and_a_choice_have_one_meaning() {
        let base: Destination = toml::from_str(
            "host = 'parts.example.test'\ntimeout_ms = 1\nmax_bytes = 1\n\
             [types]\nFound = ['parts:List(Part)']\nPart = ['id:String@{key}', 'datum:Datum']\nTag = ['text:String@{key}', 'names:List(String)@{value}']\n\
             [choices.Datum]\nby = 'type'\nother = 'Other'\n[[choices.Datum.cases]]\ntext = 'quantity'\nrows = ['amount:Int@value.amount']\n[[choices.Datum.cases]]\ntext = 'novalue'\n\
             [calls.find]\nmethod = 'GET'\npath = '/v1/parts'\nreply = 'Found'\n",
        )
        .expect("a destination");
        assert_eq!(base.fault(), None);
        type Change = fn(&mut Destination);
        let changes: [(&str, Change); 12] = [
            // An entry has one key, a String, and stands in a list.
            ("types.Part.0", |d| {
                d.types.get_mut("Part").unwrap()[0] = "id:Int@{key}".into()
            }),
            ("types.Part.1", |d| {
                d.types.get_mut("Part").unwrap()[1] = "two:String@{key}".into()
            }),
            ("types.Found.0", |d| {
                d.types.get_mut("Found").unwrap()[0] = "parts:Part".into()
            }),
            ("types.Found.0", |d| {
                d.types.get_mut("Found").unwrap()[0] = "parts:Part?".into()
            }),
            // A whole value stands beside a key.
            ("types.Found.0", |d| {
                d.types.get_mut("Found").unwrap()[0] = "all:Int@{value}".into()
            }),
            ("calls.find", |d| {
                d.calls.get_mut("find").unwrap().reply = "Part".into()
            }),
            ("error", |d| d.error = Some("Part".into())),
            // Every text is a constructor of the one module.
            ("choices.Datum.1", |d| {
                d.choices.get_mut("Datum").unwrap().cases[1].text = "part".into()
            }),
            ("choices.Datum.0", |d| {
                d.choices.get_mut("Datum").unwrap().other = Some("Quantity".into())
            }),
            ("choices.Datum", |d| {
                d.choices.get_mut("Datum").unwrap().cases.clear()
            }),
            ("choices.Datum", |d| {
                d.choices.get_mut("Datum").unwrap().by = "a b".into()
            }),
            ("choices.Datum.0.0", |d| {
                d.choices.get_mut("Datum").unwrap().cases[0].rows[0] = "id:String@{key}".into();
            }),
        ];
        for (at, change) in changes {
            let mut d = base.clone();
            change(&mut d);
            assert_eq!(d.fault().map(|(key, _)| key).as_deref(), Some(at));
        }
        // A contract names every constructor itself, so a text can be the name of
        // a record, of another set or of the language.
        let mut d = base.clone();
        let mut names = BTreeMap::new();
        for (text, name) in [
            ("Datum.quantity", "Quantity"),
            ("Datum.novalue", "Nothing"),
            ("Datum.part", "APart"),
            ("State.unknown", "Unsure"),
            ("State.part", "Partial"),
        ] {
            names.insert(text.to_owned(), name.to_owned());
        }
        d.constructors = Some(names);
        d.choices.get_mut("Datum").unwrap().cases.push(Case {
            text: "part".into(),
            rows: Vec::new(),
        });
        d.types
            .insert("State".into(), vec!["unknown".into(), "part".into()]);
        assert_eq!(d.fault(), None);
        assert_eq!(d.constructor("State", "unknown"), "Unsure");
        // Two texts never share one, and none goes without.
        for (name, at) in [("APart", "types.State.0"), ("", "types.State.0")] {
            let mut d = d.clone();
            let names = d.constructors.as_mut().unwrap();
            names.insert("State.unknown".into(), name.into());
            names.insert("Datum.part".into(), "Unsure2".into());
            names.insert("State.part".into(), "APart".into());
            let fault = d.fault().map(|(key, _)| key);
            let at = if name.is_empty() { at } else { "types.State.1" };
            assert_eq!(fault.as_deref(), Some(at));
        }
        // An alternative can hold others, and no declaration holds itself.
        let mut d = base.clone();
        d.choices.get_mut("Datum").unwrap().cases[0].rows[0] = "again:List(Part)".into();
        assert!(d.fault().is_some());
        // An input reads no reply.
        let mut d = base;
        d.calls.get_mut("find").unwrap().inputs = vec!["id:String@{key}".into()];
        assert_eq!(d.fault().map(|(key, _)| key).as_deref(), Some("calls.find"));
    }
}
