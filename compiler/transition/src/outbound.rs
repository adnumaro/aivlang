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
    /// SHA-256 of samples/NAME.toml, the recorded replies that were approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<String>,
    /// The record that a declared refusal carries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub types: BTreeMap<String, Vec<String>>,
    pub calls: BTreeMap<String, Call>,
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

/// `name:Type` or `name:Type@outer.inner` for another place in the body.
#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    pub path: Vec<String>,
}

#[derive(Debug)]
pub enum Shape {
    /// Every text value that the operator expects.
    Set(Vec<String>),
    Record(Vec<Field>),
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
            return Some(Self::List(Box::new(Self::required(
                inner.strip_suffix(')')?,
            )?)));
        }
        Some(match text {
            "String" => Self::String,
            "Int" => Self::Int,
            "Bool" => Self::Bool,
            name if type_name(name) => Self::Named(name.into()),
            _ => return None,
        })
    }

    fn reference(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            Self::List(inner) | Self::Optional(inner) => inner.reference(),
            _ => None,
        }
    }
}

fn type_name(name: &str) -> bool {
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

/// The rows of a record, or the index of the first that is not accepted.
fn fields(rows: &[String]) -> Result<Vec<Field>, usize> {
    let mut seen = BTreeSet::new();
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let mut field = || {
                let (name, rest) = row.split_once(':')?;
                let (kind, path) = rest.split_once('@').unwrap_or((rest, name));
                let path: Vec<_> = path.split('.').map(str::to_owned).collect();
                let place = path.len() <= 8
                    && path.iter().all(|key| {
                        (1..=64).contains(&key.len())
                            && key
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    });
                (place && service_name(name) && seen.insert(name)).then_some(())?;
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
                for (i, value) in rows.iter().enumerate() {
                    let valid = value.len() <= 64
                        && value.starts_with(|c: char| c.is_ascii_alphabetic())
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
                    if !valid || !constructors.insert(pascal(value)) {
                        return Err(row(i));
                    }
                }
                Shape::Set(rows.clone())
            };
            shapes.insert(name.clone(), shape);
        }
        // References resolve and cannot form a cycle.
        fn depth(name: &str, shapes: &BTreeMap<String, Shape>, left: usize) -> Option<()> {
            let left = left.checked_sub(1)?;
            if let Shape::Record(fields) = shapes.get(name)? {
                for field in fields {
                    if let Some(next) = field.kind.reference() {
                        depth(next, shapes, left)?;
                    }
                }
            }
            Some(())
        }
        for name in shapes.keys() {
            depth(name, &shapes, 6).ok_or_else(|| format!("types.{name}"))?;
        }
        Ok(shapes)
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
        let sendable = |field: &Field| match &field.kind {
            Kind::String | Kind::Int | Kind::Bool => true,
            Kind::Named(name) => matches!(shapes.get(name), Some(Shape::Set(_))),
            Kind::List(_) | Kind::Optional(_) => false,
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
            && matches!(shapes.get(&self.reply), Some(Shape::Record(_))))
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
        let text = |value: &str| {
            (1..=256).contains(&value.len())
                && value.trim() == value
                && value
                    .bytes()
                    .all(|b| (b' '..=b'~').contains(&b) && b != b'"' && b != b'\\')
        };
        let kept: BTreeSet<_> = d.keep.iter().collect();
        for (key, valid) in [
            ("body", matches!(d.body.as_str(), "json" | "form")),
            (
                "fixed",
                d.fixed.iter().all(|(k, v)| request_header(k) && text(v)),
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
            .is_some_and(|e| !matches!(shapes.get(e), Some(Shape::Record(_))))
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
}
