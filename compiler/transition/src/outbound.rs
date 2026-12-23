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
    /// The recorded replies in samples/NAME.toml that an operator approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<Approval>,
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

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Approval {
    Stated(Samples),
    /// Only the digest, as an earlier Kit wrote it. It approves nothing and
    /// is read so that the refusal can say what changed.
    Earlier(String),
}

/// The count shows a shrunken file to whoever reads a change to the manifest.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Samples {
    pub replies: usize,
    pub sha256: String,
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

fn https() -> u16 {
    443
}

fn json() -> String {
    "json".into()
}

fn ok() -> Vec<u16> {
    vec![200]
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

/// The keys of `outer.inner`.
fn place(path: &str) -> Option<Vec<String>> {
    let path: Vec<_> = path.split('.').map(str::to_owned).collect();
    let valid = |key: &String| {
        (1..=64).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    (path.len() <= 8 && path.iter().all(valid)).then_some(path)
}

/// A text of the provider that becomes a constructor.
fn text_name(text: &str) -> bool {
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

/// The rows of a record, or the index of the first that is not accepted.
fn fields(rows: &[String]) -> Result<Vec<Field>, usize> {
    let mut seen = BTreeSet::new();
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let mut field = || {
                let (name, rest) = row.split_once(':')?;
                let (kind, path) = rest.split_once('@').unwrap_or((rest, name));
                let path = match path {
                    KEY => vec![KEY.into()],
                    VALUE => Vec::new(),
                    path => place(path)?,
                };
                (service_name(name) && seen.insert(name)).then_some(())?;
                Some(Field {
                    name: name.into(),
                    kind: Kind::parse(kind)?,
                    path,
                })
            };
            field().ok_or(i)
        })
        .collect()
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
        let odd = |c: char| !c.is_ascii_alphanumeric() && !"/-._~?&=".contains(c);
        if let Some((i, c)) = text.char_indices().find(|(_, c)| odd(*c)) {
            let why = format!(
                " is {c:?}. A path holds letters, digits and / - . _ ~, and its query ? & = too."
            );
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
        self.shaped().ok()
    }

    /// What the program calls a text of a type.
    fn constructor(&self, of: &str, text: &str) -> String {
        match &self.constructors {
            Some(names) => names.get(&format!("{of}.{text}")).cloned(),
            None => Some(pascal(text)),
        }
        .unwrap_or_default()
    }

    /// The same, or the key of the first declaration that is not accepted:
    /// `types.Charge`, or `types.Charge.2` for its third row.
    fn shaped(&self) -> Result<BTreeMap<String, Shape>, String> {
        let mut shapes = BTreeMap::new();
        // All constructors share the namespace of one generated module.
        let mut constructors: BTreeSet<_> = self.calls.keys().map(|c| input_type(c)).collect();
        let distinct = self.calls.values().flat_map(|c| c.distinct.values());
        for name in distinct.collect::<BTreeSet<_>>() {
            if !type_name(name) || !constructors.insert(name.clone()) {
                return Err(format!("types.{name}"));
            }
        }
        for (name, rows) in &self.types {
            let whole = || format!("types.{name}");
            let row = |i: usize| format!("types.{name}.{i}");
            if !type_name(name) || !(1..=64).contains(&rows.len()) {
                return Err(whole());
            }
            let shape = if rows.iter().any(|row| row.contains(':')) {
                if !constructors.insert(name.clone()) {
                    return Err(whole());
                }
                Shape::Record(fields(rows).map_err(row)?)
            } else {
                let mut texts = Vec::new();
                for (i, text) in rows.iter().enumerate() {
                    let constructor = self.constructor(name, text);
                    let named = text_name(text) && !constructor.is_empty();
                    if !named || !constructors.insert(constructor.clone()) {
                        return Err(row(i));
                    }
                    let (text, name) = (text.clone(), constructor);
                    texts.push(Text { text, name });
                }
                Shape::Set(texts)
            };
            shapes.insert(name.clone(), shape);
        }
        for (name, choice) in &self.choices {
            let whole = || format!("choices.{name}");
            let other = choice.other.as_ref();
            let valid = other.is_none_or(|other| type_name(other));
            let other = other.cloned();
            let free = valid && other.iter().all(|o| constructors.insert(o.clone()));
            let by = place(&choice.by).filter(|_| {
                free && type_name(name)
                    && !shapes.contains_key(name)
                    && (1..=64).contains(&choice.cases.len())
            });
            let by = by.ok_or_else(whole)?;
            let mut cases = Vec::new();
            for (i, case) in choice.cases.iter().enumerate() {
                let at = format!("choices.{name}.{i}");
                let constructor = self.constructor(name, &case.text);
                let named = text_name(&case.text) && !constructor.is_empty();
                if !named || !constructors.insert(constructor.clone()) {
                    return Err(at);
                }
                let rows = fields(&case.rows).map_err(|row| format!("{at}.{row}"))?;
                // A case is an object with keys of its own.
                if let Some(row) = rows.iter().position(|f| f.is_key() || f.path.is_empty()) {
                    return Err(format!("{at}.{row}"));
                }
                let (text, name) = (case.text.clone(), constructor);
                cases.push((Text { text, name }, rows));
            }
            shapes.insert(name.clone(), Shape::Choice { by, cases, other });
        }
        self.entries(&shapes)?;
        // References resolve and cannot form a cycle.
        fn depth(name: &str, shapes: &BTreeMap<String, Shape>, left: usize) -> Option<()> {
            let left = left.checked_sub(1)?;
            for field in shapes.get(name)?.fields() {
                if let Some(next) = field.kind.reference() {
                    depth(next, shapes, left)?;
                }
            }
            Some(())
        }
        for name in shapes.keys() {
            depth(name, &shapes, 6).ok_or_else(|| self.named(name))?;
        }
        Ok(shapes)
    }

    fn named(&self, name: &str) -> String {
        let kind = match self.choices.contains_key(name) {
            true => "choices",
            false => "types",
        };
        format!("{kind}.{name}")
    }

    /// A record with a key is an entry of an object. It has one key, a String,
    /// and stands in a list. Only an entry reads a whole value.
    fn entries(&self, shapes: &BTreeMap<String, Shape>) -> Result<(), String> {
        for (name, shape) in shapes {
            let entry = shape.is_entry();
            let mut keys = 0;
            for (i, field) in shape.fields().into_iter().enumerate() {
                keys += usize::from(field.is_key());
                let inner = field.kind.reference().and_then(|name| shapes.get(name));
                let alone = inner.is_some_and(Shape::is_entry) && !field.kind.listed();
                let wrong = field.is_key() && (keys > 1 || field.kind != Kind::String)
                    || field.path.is_empty() && !entry
                    || alone;
                if wrong {
                    // The row of a record. A case is named as a whole.
                    return Err(match shape {
                        Shape::Record(_) => format!("types.{name}.{i}"),
                        _ => self.named(name),
                    });
                }
            }
        }
        Ok(())
    }
}

impl Call {
    fn pieces(&self, find: impl Fn(&str) -> Option<usize>) -> Option<Vec<Piece>> {
        if path_fault(&self.path).is_some() {
            return None;
        }
        let mut pieces = Vec::new();
        let mut rest = self.path.as_str();
        while let Some((text, tail)) = rest.split_once('{') {
            let (name, after) = tail.split_once('}')?;
            pieces.extend([Piece::Text(text.into()), Piece::Input(find(name)?)]);
            rest = after;
        }
        pieces.push(Piece::Text(rest.into()));
        Some(pieces)
    }

    pub fn template(&self, shapes: &BTreeMap<String, Shape>) -> Option<Template> {
        let inputs = fields(&self.inputs).ok()?;
        let sendable = |field: &Field| {
            !field.is_key()
                && !field.path.is_empty()
                && match &field.kind {
                    Kind::String | Kind::Int | Kind::Bool => true,
                    Kind::Named(name) => matches!(shapes.get(name), Some(Shape::Set(_))),
                    Kind::List(_) | Kind::Optional(_) => false,
                }
        };
        let text = |name: &str| {
            inputs
                .iter()
                .position(|field| field.name == name && field.kind == Kind::String)
        };
        let path = self.pieces(text)?;
        let headers = self
            .headers
            .iter()
            .map(|(name, input)| request_header(name).then_some((name.clone(), text(input)?)))
            .collect::<Option<Vec<_>>>()?;
        let mut placed: Vec<_> = path
            .iter()
            .filter_map(|p| match p {
                Piece::Input(i) => Some(*i),
                Piece::Text(_) => None,
            })
            .chain(headers.iter().map(|(_, i)| *i))
            .collect();
        placed.sort_unstable();
        let distinct = placed.windows(2).all(|pair| pair[0] != pair[1]);
        let body: Vec<_> = (0..inputs.len()).filter(|i| !placed.contains(i)).collect();
        // Two values cannot share a place, and one cannot contain another.
        let separate = body.iter().enumerate().all(|(n, &a)| {
            body[n + 1..].iter().all(|&b| {
                let (a, b) = (&inputs[a].path, &inputs[b].path);
                !a.starts_with(b) && !b.starts_with(a)
            })
        });
        let method = match self.method.as_str() {
            "GET" | "DELETE" => body.is_empty(),
            "POST" | "PUT" | "PATCH" => true,
            _ => false,
        };
        (distinct
            && separate
            && method
            && inputs.len() <= 32
            && inputs.iter().all(sendable)
            && self.distinct.keys().all(|name| {
                inputs.iter().any(|input| {
                    input.name == *name
                        && matches!(input.kind, Kind::String | Kind::Int | Kind::Bool)
                })
            })
            && matches!(shapes.get(&self.reply), Some(s @ Shape::Record(_)) if !s.is_entry()))
        .then_some(Template {
            inputs,
            path,
            headers,
            body,
        })
    }

    fn statuses(&self) -> bool {
        let distinct: BTreeSet<_> = self.accept.iter().chain(&self.refuse).collect();
        !self.accept.is_empty()
            && distinct.len() == self.accept.len() + self.refuse.len()
            && self.accept.iter().all(|s| (200..=299).contains(s))
            && self.refuse.iter().all(|s| (400..=599).contains(s))
    }
}

impl Destination {
    /// The first rule that this destination breaks: the key at fault and the
    /// advice of the manifest. A contract file maps the key to its own line.
    pub fn fault(&self) -> Option<(String, String)> {
        let d = self;
        let at = |key: &str, message: &str| Some((key.to_owned(), message.to_owned()));
        if !dns_name(&d.host) {
            return at(
                "host",
                "Set host to one lowercase DNS name. Omit the scheme, port, path, credentials, wildcards and numeric addresses.",
            );
        }
        for (key, valid) in [
            ("port", d.port != 0),
            ("timeout_ms", (1..=60_000).contains(&d.timeout_ms)),
            ("max_bytes", (1..=1_048_576).contains(&d.max_bytes)),
        ] {
            if !valid {
                return at(
                    key,
                    "Set timeout_ms from 1 to 60000 and max_bytes from 1 to 1048576. Omit port for 443.",
                );
            }
        }
        let kept: BTreeSet<_> = d.keep.iter().collect();
        for (key, valid) in [
            ("body", matches!(d.body.as_str(), "json" | "form")),
            (
                "fixed",
                d.fixed
                    .iter()
                    .all(|(k, v)| request_header(k) && header_text(v)),
            ),
            (
                "keep",
                kept.len() == d.keep.len()
                    && kept.len() <= 8
                    && d.keep.iter().all(|k| header_name(k) && k != "set-cookie"),
            ),
        ] {
            if !valid {
                return at(
                    key,
                    "Use body = \"json\" or \"form\". In fixed and keep use lowercase header names. The host owns framing, cookies and authorization.",
                );
            }
        }
        let mut names = BTreeSet::new();
        if !(1..=32).contains(&d.calls.len())
            || !d
                .calls
                .keys()
                .all(|call| service_name(call) && names.insert(input_type(call)))
        {
            return at(
                "calls",
                "Declare 1 to 32 calls with distinct lowercase names in [outbound.name.calls.name].",
            );
        }
        let shapes = match d.shaped() {
            Ok(shapes) => shapes,
            Err(key) => {
                return at(
                    &key,
                    "Invalid [outbound.name.types]. Declare a record as Charge = ['id:String', 'code:String?@error.code'] or a closed set as Status = ['paid', 'failed']. Use String, Int, Bool, List(T) and other declared types. Keep constructors distinct and references acyclic.",
                );
            }
        };
        if d.error
            .as_ref()
            .is_some_and(|e| !matches!(shapes.get(e), Some(s @ Shape::Record(_)) if !s.is_entry()))
        {
            return at(
                "error",
                "Set error to a record declared in [outbound.name.types].",
            );
        }
        for (call, spec) in &d.calls {
            if spec.template(&shapes).is_none()
                || spec
                    .headers
                    .keys()
                    .any(|header| d.fixed.contains_key(header))
            {
                return at(
                    &format!("calls.{call}"),
                    &format!(
                        "Invalid template for {call}. Use GET, POST, PUT, PATCH or DELETE and an absolute path. Declare inputs as ['name:String'] with String, Int, Bool or a closed set, and reply as a declared record. Place each input once, as a String in {{name}} or a header, or in the body of a POST, PUT or PATCH."
                    ),
                );
            }
            if !spec.statuses() || !spec.refuse.is_empty() && d.error.is_none() {
                return at(
                    &format!("calls.{call}.accept"),
                    &format!(
                        "Invalid statuses for {call}. List accept from 200 to 299 (default 200) and refuse from 400 to 599, each once. Declare error for the body of a refusal."
                    ),
                );
            }
        }
        None
    }
}

pub(crate) fn validate(destinations: &BTreeMap<String, Destination>) -> Result<(), Diagnostic> {
    for (name, d) in destinations {
        if !service_name(name) {
            return Err(Diagnostic::project(
                "N101",
                "Name each [outbound.name] with one lowercase identifier.",
            ));
        }
        if let Some((_, message)) = d.fault() {
            return Err(Diagnostic::project(
                "N101",
                format!("outbound.{name} · {message}"),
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
            "edition = 4\nentry = 'main'\n[modules.main]\nexports = ['main']\n{outbound}"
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
            ("[402]", "[402]\naccept = [302]"),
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

    #[test]
    fn outbound_requires_edition_four() {
        let source =
            format!("edition = 3\nentry = 'main'\n[modules.main]\nexports = ['main']\n{PAYMENTS}");
        assert_eq!(manifest(&source).err().unwrap().code, "N101");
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
