//! Every statement of a contract rests on one of three things. The definition
//! says what a value may be. An approval, listed in the seal, covers what the
//! program sends. This file is about the rest, what the provider sends back:
//! a recording shows it, or it is a claim and the seal lists it. The Kit works
//! that out each time, so no file can say it wrong.
//!
//! Only the Kit makes a recording. A sample that somebody wrote is a claim
//! itself: `samples` still decodes it, and here it proves nothing.
use super::{
    FORM, Lowered, Problem, Row, TYPES, place, problem, quote, refusal,
    types::{self, Decl},
};
use crate::{Diagnostic, infra::identifier, runtime::shape_id};
use aiv_transition::{
    Destination, Field, Kind, Shape, body_place, dns_name,
    show::{Foreign, Message, Shown},
    shown,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// One entry of samples/DESTINATION.toml. `samples` refuses any other key.
#[derive(Deserialize)]
struct Entry {
    expect: String,
    status: u16,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    body: String,
    origin: Option<String>,
}

pub struct Sample {
    /// `call.name`
    pub name: String,
    /// The Kit recorded it, whatever the place.
    pub recorded: bool,
    /// Comments and spacing in the file do not count.
    pub digest: String,
    /// The mark that the Kit gave a recording, and who signed it.
    pub mark: String,
    pub signed: Option<(String, String)>,
    /// The Kit recorded it at the place that the contract names.
    pub proves: bool,
    call: String,
    entry: Entry,
    /// What a documentation says about the request that leads to it.
    request: Option<Value>,
}

impl Sample {
    /// Every part of it, for whoever approves. A reply is nobody's words but the
    /// provider's, so it is quoted, and whole.
    pub fn whole(&self) -> Vec<Shown> {
        let Entry {
            expect,
            status,
            headers,
            body,
            origin,
            ..
        } = &self.entry;
        let origin = origin.as_deref().unwrap_or("written");
        let mut words = origin.split(' ');
        let from = match (words.next(), words.next(), words.next()) {
            (Some("recorded"), Some(at), Some(time)) => format!("recorded at {at} on {time}"),
            _ => "written by somebody".into(),
        };
        let from = match &self.signed {
            Some((by, _)) => format!("{from}, signed by {by}"),
            None => from,
        };
        let from = Message::from(format!(
            "  {} · {from} · HTTP {status} · expected ",
            self.name
        ));
        let mut lines = vec![shown![&from, Foreign(expect)]];
        for (name, value) in headers {
            lines.push(shown!["    header ", Foreign(name), " = ", Foreign(value)]);
        }
        if let Some(request) = &self.request {
            lines.push(shown!["    request ", Shown::json(request)]);
        }
        lines.push(shown!["    body ", Foreign(body)]);
        lines
    }
}

/// A statement of a form about the provider: a status or a kept header.
pub struct Stated {
    pub row: Row,
    pub call: Option<String>,
}

/// The mark of a recording: a digest over where, when and what. It has no key,
/// so it tells an edited recording and not a forger who computes it. What the
/// product expects is not what the provider sent, so the mark leaves it out.
pub fn mark(at: &str, time: &str, call: &str, sample: &Value) -> String {
    let mut seen = sample.clone();
    if let Some(fields) = seen.as_object_mut() {
        fields.remove("origin");
        fields.remove("expect");
    }
    shape_id(&format!("aiv/recording/v1\n{at}\n{time}\n{call}\n{seen}"))
}

/// The place of a recording, as its origin names it.
pub fn here(d: &Destination) -> String {
    format!("{}:{}", d.host, d.port)
}

/// The samples of a destination, from the text of their file.
pub fn samples(name: &str, text: Option<&str>, d: &Destination) -> Result<Vec<Sample>, Diagnostic> {
    let file = format!("samples/{name}.toml");
    let Some(text) = text else {
        return Ok(Vec::new());
    };
    let invalid = || Diagnostic::project("N104", format!("{file} · Invalid sample."));
    let calls: BTreeMap<String, BTreeMap<String, Value>> =
        toml::from_str(text).map_err(|_| invalid())?;
    let here = here(d);
    let mut found = Vec::new();
    let mut issues = Vec::new();
    for (call, samples) in calls {
        for (sample, value) in samples {
            // A name goes on to every reader, and to the seal.
            if let Some(odd) = [&call, &sample].into_iter().find(|name| !identifier(name)) {
                return Err(Diagnostic::project(
                    "N104",
                    format!(
                        "{file} · {} · Name a sample with two lowercase identifiers, as [charge.paid].",
                        quote(odd)
                    ),
                ));
            }
            let name = format!("{call}.{sample}");
            let digest = shape_id(&value.to_string());
            let entry: Entry = serde_json::from_value(value.clone()).map_err(|_| invalid())?;
            let origin = entry.origin.clone().unwrap_or_default();
            let words: Vec<_> = origin.split(' ').collect();
            let mut signed = None;
            let mut given = String::new();
            let (recorded, proves) = match words[..] {
                ["written"] | [""] => (false, false),
                ["recorded", at, time, seen, ref by @ ..]
                    if seen == mark(at, time, &call, &value)
                        && matches!(by.len(), 0 | 2)
                        && by.first().is_none_or(|by| identifier(by))
                        && at_place(at)
                        && time.len() <= 32
                        && time
                            .bytes()
                            .all(|b| b.is_ascii_digit() || b"-:.TZ".contains(&b)) =>
                {
                    given = seen.into();
                    signed = by
                        .first()
                        .zip(by.last())
                        .map(|(n, s)| (n.to_string(), s.to_string()));
                    (true, at == here)
                }
                _ => {
                    let why = "Only the Kit writes an origin, and it did not write this one. Restore the sample.";
                    issues.push((file.clone(), problem("U009", 0, &name, why)));
                    continue;
                }
            };
            found.push(Sample {
                name,
                recorded,
                digest,
                mark: given,
                signed,
                proves,
                call: call.clone(),
                entry,
                request: value.get("request").cloned(),
            });
        }
    }
    if issues.is_empty() {
        Ok(found)
    } else {
        Err(refusal(issues))
    }
}

/// host:port, as `here` writes it. A reader sees it, so it holds nothing else.
fn at_place(at: &str) -> bool {
    let port = |port: &str| {
        port.parse::<u16>()
            .is_ok_and(|n| n > 0 && n.to_string() == port)
    };
    at.rsplit_once(':')
        .is_some_and(|(host, own)| dns_name(host) && port(own))
}

/// A declaration and one name in it: a field, a text or a key that nothing reads.
type Spot = (String, String);

struct Seen<'a> {
    shapes: &'a BTreeMap<String, Shape>,
    decls: BTreeSet<String>,
    names: BTreeSet<Spot>,
    /// A key that nothing reads, and the first recording that has it.
    extra: BTreeMap<Spot, String>,
    /// How often each record arrived, and what its unread places held.
    totals: BTreeMap<String, usize>,
    leaves: BTreeMap<Spot, Leaf>,
    /// The texts of a choice that no constructor has, and the first recording.
    unlisted: BTreeMap<Spot, String>,
    /// The first recording that reached each type.
    first: BTreeMap<String, String>,
    /// Every object of a record, to look for a text that says its form.
    objects: BTreeMap<String, Vec<&'a Value>>,
    /// A field that does not fit what a recording has there: the recording, and
    /// what it has.
    misfits: BTreeMap<Spot, (String, String)>,
    /// The field that `value` is reading for.
    owner: Spot,
    /// The items of each list whose items can be lost alone.
    items: BTreeMap<Spot, Items>,
}

/// How many items of a list arrived, and what was wrong with the first that
/// did not fit.
#[derive(Clone, Default)]
struct Items {
    all: usize,
    lost: usize,
    at: String,
    why: String,
}

/// What the recordings hold at one place of a record.
#[derive(Default)]
pub struct Leaf {
    kinds: BTreeSet<String>,
    count: usize,
    /// It is an object whose keys look like data.
    keyed: bool,
}

fn kind_name(kind: &Kind) -> &str {
    match kind {
        Kind::Named(name) => name,
        _ => "Entry",
    }
}

/// Whether the keys of an object are data and no names. It is only a
/// suggestion: the author decides, and the recording judges the decision.
/// shortcut: a key that starts with no letter, or three entries of one kind.
fn data(fields: &serde_json::Map<String, Value>) -> bool {
    let named = |key: &String| key.starts_with(|c: char| c.is_ascii_alphabetic());
    let kinds: BTreeSet<_> = fields.values().map(kind).collect();
    let nested = fields.values().all(|v| v.is_object() || v.is_array());
    !fields.keys().all(named) || fields.len() > 2 && nested && kinds.len() == 1
}

/// An Aiv type for a recorded value, or a word for one that has none.
fn kind(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::String(_) => "String".into(),
        Value::Bool(_) => "Bool".into(),
        Value::Number(n) if n.is_i64() => "Int".into(),
        Value::Number(_) => "a number with a fraction".into(),
        Value::Object(fields) if !fields.is_empty() => "Record".into(),
        Value::Object(_) => "an empty object".into(),
        Value::Array(items) => {
            let kinds: BTreeSet<_> = items
                .iter()
                .map(|item| match item {
                    Value::Object(_) => Some("Record".into()),
                    item => kind(item),
                })
                .collect();
            match kinds.into_iter().collect::<Vec<_>>()[..] {
                [Some(ref one)] => format!("List({one})"),
                [] => "an empty list".into(),
                _ => "a mixed list".into(),
            }
        }
    })
}

impl<'a> Seen<'a> {
    fn new(shapes: &'a BTreeMap<String, Shape>) -> Self {
        Self {
            shapes,
            decls: BTreeSet::new(),
            names: BTreeSet::new(),
            extra: BTreeMap::new(),
            totals: BTreeMap::new(),
            leaves: BTreeMap::new(),
            unlisted: BTreeMap::new(),
            first: BTreeMap::new(),
            objects: BTreeMap::new(),
            misfits: BTreeMap::new(),
            owner: Spot::default(),
            items: BTreeMap::new(),
        }
    }

    /// Why the host refuses what was read here.
    fn refused(&self) -> Option<String> {
        let misfit = self.misfits.iter().next();
        let misfit = misfit.map(|((decl, field), (_, why))| format!("{decl}.{field} has {why}"));
        let text = self.unlisted.keys().next();
        misfit
            .or(text
                .map(|(choice, text)| format!("{choice} has no constructor for {}", quote(text))))
    }

    /// Take over what one item showed.
    fn join(&mut self, one: Self) {
        self.decls.extend(one.decls);
        self.names.extend(one.names);
        for (name, at) in one.extra {
            self.extra.entry(name).or_insert(at);
        }
        for (name, count) in one.totals {
            *self.totals.entry(name).or_default() += count;
        }
        for (name, leaf) in one.leaves {
            let own = self.leaves.entry(name).or_default();
            own.kinds.extend(leaf.kinds);
            own.count += leaf.count;
            own.keyed |= leaf.keyed;
        }
        for (name, objects) in one.objects {
            self.objects.entry(name).or_default().extend(objects);
        }
        for (name, at) in one.first {
            self.first.entry(name).or_insert(at);
        }
        for (name, at) in one.unlisted {
            self.unlisted.entry(name).or_insert(at);
        }
        for (name, items) in one.items {
            self.count(name, items);
        }
    }

    fn count(&mut self, name: Spot, more: Items) {
        let own = self.items.entry(name).or_default();
        if own.lost == 0 {
            (own.at, own.why) = (more.at, more.why);
        }
        own.all += more.all;
        own.lost += more.lost;
    }

    /// One item of a list. An entry can hold any value, and reads it whole.
    fn item(&mut self, kind: &Kind, value: &'a Value, at: &str) {
        match kind {
            Kind::Named(name) => match &self.shapes[name] {
                Shape::Record(fields) if self.shapes[name].is_entry() => {
                    let whole = fields.iter().any(|field| field.path.is_empty());
                    if whole || value.is_object() {
                        return self.record(name, fields, &[], value, at);
                    }
                    let why = format!("an entry that is no object, and {name} reads one");
                    let owner = self.owner.clone();
                    self.misfits.entry(owner).or_insert((at.into(), why));
                }
                _ => self.value(kind, value, at),
            },
            _ => self.value(kind, value, at),
        }
    }

    fn show(&mut self, decl: &str, name: &str) {
        self.decls.insert(decl.into());
        self.names.insert((decl.into(), name.into()));
    }

    fn value(&mut self, kind: &Kind, value: &'a Value, at: &str) {
        match kind {
            Kind::Optional(inner) => self.value(inner, value, at),
            Kind::List(_) => {
                let (kind, alone) = kind.item().expect("a list");
                let entry = matches!(kind, Kind::Named(name) if self.shapes[name].is_entry());
                let list = value.as_array().into_iter().flatten();
                let object = value.as_object().filter(|_| entry);
                let items: Vec<_> = list
                    .chain(object.into_iter().flat_map(|o| o.values()))
                    .collect();
                let owner = self.owner.clone();
                for item in items {
                    if !alone {
                        self.owner = owner.clone();
                        self.item(kind, item, at);
                        continue;
                    }
                    // Only an item that the host accepts shows anything.
                    let mut one = Seen::new(self.shapes);
                    one.owner = owner.clone();
                    let whole = if entry { None } else { one.misfit(kind, item) };
                    one.item(kind, item, at);
                    let why = whole.map(|why| format!("an item is {why}"));
                    let why = why.or_else(|| one.refused());
                    let lost = usize::from(why.is_some());
                    if lost == 0 {
                        self.join(one);
                    }
                    let (at, why) = (at.to_owned(), why.unwrap_or_default());
                    self.count(
                        owner.clone(),
                        Items {
                            all: 1,
                            lost,
                            at,
                            why,
                        },
                    );
                }
            }
            Kind::Named(name) => match &self.shapes[name] {
                Shape::Set(_) => {
                    if let Some(text) = value.as_str() {
                        self.first.entry(name.clone()).or_insert_with(|| at.into());
                        self.show(name, text);
                    }
                }
                Shape::Record(fields) if value.is_object() => {
                    self.record(name, fields, &[], value, at);
                }
                Shape::Record(_) => {}
                Shape::Choice { by, cases, other } => {
                    let text = by.iter().try_fold(value, |v, key| v.get(key));
                    let Some(text) = text.and_then(Value::as_str) else {
                        return;
                    };
                    self.decls.insert(name.clone());
                    let case = format!("{name}.{text}");
                    let by = [by.join(".")];
                    match cases.iter().find(|(known, _)| known.text == text) {
                        Some((_, fields)) => self.record(&case, fields, &by, value, at),
                        None if other.is_none() => {
                            self.record(&case, &[], &by, value, at);
                            let name = (name.clone(), text.to_owned());
                            self.unlisted.entry(name).or_insert_with(|| at.into());
                        }
                        // The contract says what happens to it.
                        None => {}
                    }
                }
            },
            Kind::String | Kind::Int | Kind::Bool => {}
        }
    }

    /// What a recording has where a line reads a type, if the host would refuse
    /// it. The samples are decoded by the host's own client too, for N104. This
    /// says it by the field and before anybody seals a claim.
    fn misfit(&self, kind: &Kind, value: &Value) -> Option<String> {
        let shape = |name: &String| &self.shapes[name];
        let fits = match kind {
            Kind::Optional(inner) => return self.misfit(inner, value),
            Kind::String => value.is_string(),
            Kind::Bool => value.is_boolean(),
            // A number beyond 64 bits arrives here as a fraction.
            Kind::Int => {
                value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|n| n.abs() > 9e18)
            }
            Kind::List(_) => {
                let (item, alone) = kind.item().expect("a list");
                let entry = matches!(item, Kind::Named(name) if shape(name).is_entry());
                match value {
                    Value::Array(items) if entry => items.is_empty(),
                    Value::Array(_) if alone => true,
                    Value::Array(items) => return items.iter().find_map(|v| self.misfit(item, v)),
                    Value::Object(_) if !entry => {
                        let name = kind_name(item);
                        return Some(format!(
                            "an object and no list. If its keys are data, give the field of {name} that holds one the place {{key}}"
                        ));
                    }
                    Value::Object(_) => entry,
                    _ => false,
                }
            }
            Kind::Named(name) => match shape(name) {
                Shape::Set(texts) => match value.as_str() {
                    Some(text) if !texts.iter().any(|t| t.text == text) => {
                        return Some(format!(
                            "{}, and no constructor of {name} has this text",
                            quote(text)
                        ));
                    }
                    text => text.is_some(),
                },
                Shape::Choice { by, .. } if value.is_object() => {
                    let text = by.iter().try_fold(value, |v, key| v.get(key));
                    if text.and_then(Value::as_str).is_none() {
                        let by = by.join(".");
                        return Some(format!(
                            "no text at {by}, which says the constructor of {name}"
                        ));
                    }
                    true
                }
                Shape::Record(_) | Shape::Choice { .. } => value.is_object(),
            },
        };
        let found = match value {
            Value::Null => "null",
            Value::Bool(_) => "a Bool",
            Value::Number(n) if n.is_i64() || n.is_u64() => "an Int",
            Value::Number(_) => "a number with a fraction",
            Value::String(_) => "a String",
            Value::Array(_) => "a list",
            Value::Object(_) => "an object",
        };
        (!fits).then(|| {
            let ty = crate::outbound::aiv_type(kind);
            format!("{found}, and this field is {ty}")
        })
    }

    /// One object of the provider, or the value of an entry. `read` are places
    /// that the contract reads without a field.
    fn record(
        &mut self,
        name: &str,
        fields: &[Field],
        read: &[String],
        value: &'a Value,
        at: &str,
    ) {
        self.decls.insert(name.into());
        self.first.entry(name.into()).or_insert_with(|| at.into());
        *self.totals.entry(name.into()).or_default() += 1;
        self.objects.entry(name.into()).or_default().push(value);
        for field in fields {
            if field.is_key() {
                self.show(name, &field.name);
                continue;
            }
            let found = field.path.iter().try_fold(value, |v, key| v.get(key));
            let found = found.filter(|v| !v.is_null());
            let misfit = match found {
                Some(found) => self.misfit(&field.kind, found),
                None if matches!(field.kind, Kind::Optional(_)) => None,
                None => {
                    let keys = field.path.join(".");
                    Some(format!("no value at {keys}"))
                }
            };
            let own = (name.to_owned(), field.name.clone());
            if let Some(why) = misfit {
                let misfit = (at.to_owned(), why);
                self.misfits.entry(own.clone()).or_insert(misfit);
            }
            if let Some(found) = found {
                self.show(name, &field.name);
                self.owner = own;
                self.value(&field.kind, found, at);
            }
        }
        // A line that reads the whole value leaves no key unread.
        if fields.iter().all(|field| !field.path.is_empty()) {
            let fields = fields.iter().map(|f| f.path.join("."));
            let read: Vec<_> = fields.chain(read.iter().cloned()).collect();
            self.keys(name, &read, value, "", at);
        }
    }

    fn keys(&mut self, decl: &str, read: &[String], object: &Value, under: &str, at: &str) {
        for (key, value) in object.as_object().into_iter().flatten() {
            let path = format!("{under}{key}");
            let inside = format!("{path}.");
            if read.contains(&path) {
            } else if read.iter().any(|r| r.starts_with(&inside)) {
                self.keys(decl, read, value, &inside, at);
            } else {
                self.leaf(decl, &path, value);
                self.extra
                    .entry((decl.into(), path))
                    .or_insert_with(|| at.into());
            }
        }
    }

    fn leaf(&mut self, decl: &str, path: &str, value: &Value) {
        let object = value.as_object().filter(|fields| !fields.is_empty());
        if let Some(fields) = object.filter(|fields| data(fields)) {
            let inner: BTreeSet<_> = fields.values().map(kind).collect();
            let inner = match inner.into_iter().collect::<Vec<_>>()[..] {
                [Some(ref one)] => one.clone(),
                _ => "Record".into(),
            };
            let leaf = self.leaves.entry((decl.into(), path.into())).or_default();
            leaf.kinds.insert(format!("List({inner})"));
            leaf.count += 1;
            leaf.keyed = true;
            return;
        }
        if let Some(fields) = object {
            for (key, value) in fields {
                self.leaf(decl, &format!("{path}.{key}"), value);
            }
            return;
        }
        let leaf = self.leaves.entry((decl.into(), path.into())).or_default();
        if let Some(kind) = kind(value) {
            leaf.kinds.insert(kind);
            leaf.count += 1;
        }
    }
}

/// Everything that the recordings of a destination show.
pub struct Survey {
    pub decls: BTreeSet<String>,
    pub names: BTreeSet<Spot>,
    pub extra: BTreeMap<Spot, String>,
    headers: BTreeSet<String>,
    statuses: BTreeSet<(String, String)>,
    totals: BTreeMap<String, usize>,
    leaves: BTreeMap<Spot, Leaf>,
    pub unlisted: BTreeMap<Spot, String>,
    pub first: BTreeMap<String, String>,
    /// The keys with a text in every object of a type, and the texts.
    pub texts: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    misfits: BTreeMap<Spot, (String, String)>,
    items: BTreeMap<Spot, Items>,
}

/// The keys that hold a text in every object, and the texts that arrived there.
fn texts(objects: &[&Value]) -> BTreeMap<String, BTreeSet<String>> {
    let mut found: Option<BTreeMap<String, BTreeSet<String>>> = None;
    for object in objects {
        let own = object.as_object().into_iter().flatten();
        let own = own.filter_map(|(key, v)| Some((key.clone(), v.as_str()?.to_owned())));
        let own: BTreeMap<_, _> = own.collect();
        found = Some(match found {
            None => own
                .into_iter()
                .map(|(k, v)| (k, BTreeSet::from([v])))
                .collect(),
            Some(mut all) => {
                all.retain(|key, texts| {
                    let text = own.get(key).cloned();
                    text.is_some_and(|text| {
                        texts.insert(text);
                        true
                    })
                });
                all
            }
        });
    }
    found.unwrap_or_default()
}

impl Survey {
    pub fn of(d: &Destination, samples: &[Sample]) -> Self {
        let shapes = d.shapes().expect("validated types");
        let mut seen = Seen::new(&shapes);
        let bodies: Vec<_> = samples
            .iter()
            .map(|sample| serde_json::from_str::<Value>(&sample.entry.body))
            .collect();
        let mut headers = BTreeSet::new();
        let mut statuses = BTreeSet::new();
        for (sample, body) in samples
            .iter()
            .zip(&bodies)
            .filter(|(sample, _)| sample.proves)
        {
            headers.extend(sample.entry.headers.keys().map(|h| h.to_ascii_lowercase()));
            // Unknown is what the product must not understand. It proves nothing.
            let reply = match sample.entry.expect.as_str() {
                "Answered" => d.calls.get(&sample.call).map(|call| &call.reply),
                "Refused" => d.error.as_ref(),
                _ => None,
            };
            if let (Some(reply), Ok(body)) = (reply, body) {
                let kind = Kind::Named(reply.clone());
                if let Some(why) = seen.misfit(&kind, body) {
                    let whole = (reply.clone(), String::new());
                    let misfit = (sample.name.clone(), why);
                    seen.misfits.entry(whole).or_insert(misfit);
                }
                seen.value(&kind, body, &sample.name);
                statuses.insert((sample.call.clone(), sample.entry.status.to_string()));
            }
        }
        Self {
            decls: seen.decls,
            names: seen.names,
            extra: seen.extra,
            totals: seen.totals,
            leaves: seen.leaves,
            unlisted: seen.unlisted,
            first: seen.first,
            misfits: seen.misfits,
            items: seen.items,
            texts: seen
                .objects
                .into_iter()
                .map(|(name, objects)| (name, texts(&objects)))
                .collect(),
            headers,
            statuses,
        }
    }

    /// A status whose body the host decodes, or a header that arrived.
    pub fn shows(&self, stated: &Stated) -> bool {
        let value = &stated.row.value;
        match &stated.call {
            Some(call) => self.statuses.contains(&(call.clone(), value.clone())),
            None => self.headers.contains(value),
        }
    }

    /// The unread places of a type, each with its first recording.
    pub fn unread(&self, decl: &str) -> Vec<(&str, &str)> {
        let first = |path: &str| {
            let covers = |((d, key), _): &(&Spot, &String)| d == decl && types::covers(key, path);
            self.extra.iter().find(covers).map(|(_, at)| at.as_str())
        };
        let own = self.leaves.keys().filter(|(d, _)| d == decl);
        own.filter_map(|(_, path)| Some((path.as_str(), first(path)?)))
            .collect()
    }

    /// The unread places of a record that hold an object whose keys are data.
    pub fn keyed(&self, decl: &str) -> Vec<&str> {
        let leaves = self
            .leaves
            .iter()
            .filter(|((d, _), leaf)| d == decl && leaf.keyed);
        leaves.map(|((_, path), _)| path.as_str()).collect()
    }

    /// The unread places of a record, each with the type that would read it.
    pub fn types(&self, decl: &str) -> Vec<(String, String)> {
        let total = self.totals.get(decl).copied().unwrap_or(0);
        let leaves = self.leaves.iter().filter(|((d, _), _)| d == decl);
        leaves
            .map(|((_, path), leaf)| {
                let kinds: Vec<_> = leaf.kinds.iter().cloned().collect();
                let kind = match &kinds[..] {
                    [] => "always null".into(),
                    [kind] if leaf.count == total => kind.clone(),
                    [kind] => format!("Result({kind}, Nil)"),
                    _ => format!("either {}", kinds.join(" or ")),
                };
                (path.clone(), kind)
            })
            .collect()
    }
}

/// The recorded items that the program will not see, for each list that lets
/// one be lost alone. Nothing is dropped without a word.
pub fn lost(lowered: &Lowered, samples: &[Sample]) -> Vec<String> {
    let seen = Survey::of(&lowered.destination, samples);
    let some = seen.items.iter().filter(|(_, items)| items.lost > 0);
    some.map(|((decl, field), items)| {
        let Items { all, lost, at, why } = items;
        format!(
            "{decl}.{field} · {lost} of {all} recorded items arrive as Error(Nil). In {at}, {why}."
        )
    })
    .collect()
}

/// Every field that a recording contradicts. What else has no basis follows from
/// these, so they stand alone.
pub fn misfits(name: &str, lowered: &Lowered, samples: &[Sample]) -> Vec<(String, Problem)> {
    let seen = Survey::of(&lowered.destination, samples);
    let decls = &lowered.decls;
    let issue = |(owner, field): &Spot, why: String| {
        let decl = decls.iter().find(|decl| decl.name == *owner);
        let item = decl.and_then(|d| d.items.iter().find(|item| item.name == *field));
        let given = item.is_some_and(|item| item.given);
        // Without a field it is the whole reply.
        let line = item.map(|item| item.line).or(decl.map(|d| d.line));
        let file = place(name, if given { FORM } else { TYPES });
        let line = line.filter(|_| !given).unwrap_or(0);
        let field = decl.map_or(owner.clone(), |decl| super::field(decl, item));
        (file, problem("U005", line, &field, why))
    };
    let absent = |spot: &Spot, why: &str| match why.starts_with("no value at ") {
        true => sought(name, decls, &seen, spot),
        false => String::new(),
    };
    let misfits = seen.misfits.iter();
    let misfits = misfits
        .map(|(spot, (at, why))| issue(spot, format!("{at} has {why}.{}", absent(spot, why))));
    // A list whose items may be lost still has to be the right list. If nothing
    // that arrived fits, the type is wrong and not the items.
    let empty = seen
        .items
        .iter()
        .filter(|(_, items)| items.lost == items.all);
    let empty = empty.map(|(spot, items)| {
        let Items { all, at, why, .. } = items;
        let why = format!("{at} has {all} of these and none fits. In the first, {why}.");
        issue(spot, why)
    });
    let unlisted = seen.unlisted.iter().map(|((choice, text), at)| {
        let why = format!(
            "{at} has a text that no constructor of it has: {}. Declare one, or one that carries any other text, as Other(String).",
            quote(text)
        );
        issue(&(choice.clone(), String::new()), why)
    });
    let mut found: Vec<_> = misfits.chain(empty).chain(unlisted).collect();
    found.sort_by_key(|(file, issue)| (file.ends_with(TYPES), issue.line));
    found
}

/// The places that nothing reads and that end in the name of a field.
pub fn ends<'a>(seen: &'a Survey, decl: &str, field: &str) -> Vec<(&'a str, &'a str)> {
    let snake = |text: &str| aiv_core::strings::to_snake_case(text).to_string();
    let named = |path: &str| {
        let last = path.rsplit('.').next().unwrap_or("");
        body_place(path).is_some()
            && (snake(last) == field || snake(&path.replace('.', "_")) == field)
    };
    let unread = seen.unread(decl);
    let whole: Vec<_> = unread
        .iter()
        .copied()
        .filter(|(path, _)| named(path))
        .collect();
    if !whole.is_empty() {
        return whole;
    }
    // An object that has a type of its own, by the keys inside it.
    let mut outer = BTreeMap::new();
    for (path, from) in unread {
        for (end, _) in path
            .match_indices('.')
            .filter(|(end, _)| named(&path[..*end]))
        {
            outer.entry(&path[..end]).or_insert(from);
        }
    }
    outer.into_iter().collect()
}

/// What to do about a value that is not where the contract looks.
fn sought(name: &str, decls: &[Decl], seen: &Survey, (owner, field): &Spot) -> String {
    let found = ends(seen, owner, field);
    let title = decls.iter().find(|decl| decl.name == *owner);
    let title = title.map_or(owner.clone(), Decl::title);
    match found[..] {
        [(path, _)] => format!(" It has {path}. aivk contract fill {name} takes it."),
        _ => format!(
            " Say where it is, as aivk form {name} {title}.{field}=key.key. If it can be absent, its type is Result(T, Nil)."
        ),
    }
}

/// The claims of a destination: what no recording shows.
pub fn claims(name: &str, lowered: &Lowered, samples: &[Sample]) -> Vec<Row> {
    let Lowered {
        destination,
        decls,
        judged,
        stated,
        ..
    } = lowered;
    let seen = Survey::of(destination, samples);
    let file = place(name, TYPES);
    let mut claims = Vec::new();
    let row = |name: String, value: String, line: usize| Row {
        name,
        value,
        file: file.clone(),
        line,
    };
    for decl in decls.iter().filter(|decl| judged.contains(&decl.name)) {
        // An alternative without a field is a statement too.
        let whole = decl.of.is_some() || decl.by.is_some();
        if whole && !seen.decls.contains(&decl.name) {
            claims.push(row(decl.name.clone(), decl.chooses(), decl.line));
        }
        for item in &decl.items {
            if !seen.names.contains(&(decl.name.clone(), item.name.clone())) {
                let name = format!("{}.{}", decl.name, item.name);
                claims.push(row(name, item.states(), item.line));
            }
        }
    }
    let stated = stated.iter().filter(|s| !seen.shows(s));
    claims.extend(stated.map(|s| s.row.clone()));
    claims
}

/// The first recording that shows each name of the form where the contract has it,
/// whoever gave it its place. That is computed each time and stands in no file.
pub fn showing(lowered: &Lowered, samples: &[Sample]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for sample in samples.iter().filter(|sample| sample.proves) {
        let seen = Survey::of(&lowered.destination, std::slice::from_ref(sample));
        for decl in &lowered.decls {
            let mut show = |name: String| {
                found.entry(name).or_insert_with(|| sample.name.clone());
            };
            if seen.decls.contains(&decl.name) {
                if decl.of.is_some() {
                    show(decl.title());
                } else if decl.by.is_some() {
                    show(format!("{}.by", decl.name));
                }
            }
            for item in &decl.items {
                if seen.names.contains(&(decl.name.clone(), item.name.clone())) {
                    show(super::field(decl, Some(item)));
                }
            }
        }
    }
    found
}

/// The place of the recordings, if the contract names another one.
pub fn elsewhere(samples: &[Sample]) -> Option<&str> {
    let recorded = samples.iter().find(|sample| sample.recorded)?;
    let left = !samples.iter().any(|sample| sample.proves);
    let origin = recorded.entry.origin.as_deref().filter(|_| left)?;
    origin.split(' ').nth(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{May, Parts, complete, file};
    use std::fs;

    const REPLY: &str = r#"{"batch":"b","parts":{"-1":{"label":"Nut"},"9":{"label":"Bolt","size":4,"facts":[
        {"name":"mass","datum":{"type":"quantity","value":{"amount":12,"unit":"g"}}},
        {"name":"note","state":"new","datum":{"type":"string","value":"zinc"}},
        {"name":"origin","datum":{"type":"unknown"}}]}},"names":{"en":"Bolt","de":"Bolzen"}}"#;

    const DATA: &str = "pub type Found { Found(batch: String, parts: List(Part), names: List(Spot)) }
pub type Part { Part(id: String, label: Result(String, Nil), size: Result(Int, Nil), facts: Result(List(Fact), Nil)) }
pub type Spot { Spot(language: String, text: String) }
pub type State { New Used }
pub type Fact { Fact(name: String, state: Result(State, Nil), datum: Datum) }
pub type Datum { Quantity(amount: Int) Note(text: String) Unknown }
";

    const PLACES: [(&str, &str); 7] = [
        ("Part.id", "{key}"),
        ("Spot.language", "{key}"),
        ("Spot.text", "{value}"),
        ("Datum.by", "type"),
        ("Datum.Note", "string"),
        ("Datum.Quantity.amount", "value.amount"),
        ("Datum.Note.text", "value"),
    ];

    /// Every reply with one value replaced, or one key gone.
    fn changed(value: &Value, out: &mut Vec<Value>, put: &dyn Fn(Option<Value>) -> Value) {
        for other in [
            "null",
            "true",
            "7",
            "1.5",
            "\"x\"",
            "\"unknown\"",
            "\"colour\"",
            "[]",
            "[null]",
            "[7]",
            "{}",
            "{\"a\":1}",
            "{\"type\":\"string\"}",
            "{\"type\":7}",
        ] {
            out.push(put(Some(serde_json::from_str(other).unwrap())));
        }
        match value {
            Value::Object(fields) => {
                for (key, inner) in fields {
                    changed(inner, out, &|new| {
                        let mut fields = fields.clone();
                        match new {
                            Some(new) => fields.insert(key.clone(), new),
                            None => fields.remove(key),
                        };
                        put(Some(Value::Object(fields)))
                    });
                    let mut fields = fields.clone();
                    fields.remove(key);
                    out.push(put(Some(Value::Object(fields))));
                }
            }
            Value::Array(items) => {
                for i in 0..items.len() {
                    changed(&items[i], out, &|new| {
                        let mut items = items.clone();
                        items[i] = new.expect("a value");
                        put(Some(Value::Array(items)))
                    });
                }
            }
            _ => {}
        }
    }

    /// The types are judged by their fields here and by the host's decoder where a
    /// reply arrives. Both must refuse the same replies and lose the same items.
    #[test]
    fn a_field_and_the_host_refuse_the_same_replies() {
        let reply: Value = serde_json::from_str(REPLY).unwrap();
        let mut replies = vec![reply.clone()];
        changed(&reply, &mut replies, &|new| new.expect("a value"));
        assert!(replies.len() > 400, "{}", replies.len());
        let alone = DATA
            .replace("List(Part)", "List(Result(Part, Nil))")
            .replace("List(Fact)", "List(Result(Fact, Nil))")
            .replace("List(Spot)", "List(Result(Spot, Nil))");
        let other = DATA.replace(" Unknown }", " Unknown Other(String) }");
        assert!(alone != DATA && other != DATA);
        for types in [DATA.to_owned(), alone, other] {
            let form = [
                ("host", "localhost"),
                ("port", "1"),
                ("timeout_ms", "1"),
                ("max_bytes", "1"),
                ("secret_env", "none"),
                ("test_loopback", "true"),
                ("body", "json"),
                ("fixed", "none"),
                ("error", "none"),
                ("find.method", "GET"),
                ("find.path", "/"),
                ("find.inputs", "none"),
                ("find.reply", "Found"),
                ("find.accept", "200"),
                ("find.refuse", "none"),
            ];
            let parts = Parts {
                sheet: Some(file::given(&[&form[..], &PLACES].concat())),
                types: Some(types.clone()),
                ..Parts::default()
            };
            let lowered = complete("parts", &parts).map_err(|e| e.message).unwrap();
            let d = &lowered.destination;
            let dir = tempfile::tempdir().unwrap();
            let host =
                crate::outbound::host(&BTreeMap::from([("parts".to_owned(), d.clone())]), &|_| {
                    May::Send
                });
            fs::write(dir.path().join("aiv_outbound.erl"), host).unwrap();
            fs::write(
                dir.path().join("replies.json"),
                serde_json::to_vec(&replies).unwrap(),
            )
            .unwrap();
            fs::write(dir.path().join("judge.escript"), JUDGE).unwrap();
            let mut judge = std::process::Command::new("escript");
            judge.arg("judge.escript").current_dir(dir.path());
            let out = crate::runtime::held(&mut judge).unwrap();
            assert!(out.status.success(), "{out:?}");
            let host: Vec<i64> = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(host.len(), replies.len());
            assert!(host.iter().any(|n| *n < 0) && host.iter().any(|n| *n >= 0));
            for (reply, host) in replies.iter().zip(host) {
                let body = reply.to_string();
                let sample = Sample {
                    name: "find.one".into(),
                    recorded: true,
                    digest: String::new(),
                    mark: String::new(),
                    signed: None,
                    proves: true,
                    call: "find".into(),
                    entry: Entry {
                        expect: "Answered".into(),
                        status: 200,
                        headers: BTreeMap::new(),
                        body: body.clone(),
                        origin: None,
                    },
                    request: None,
                };
                let seen = Survey::of(d, &[sample]);
                let lost: usize = seen.items.values().map(|items| items.lost).sum();
                let refused = !seen.misfits.is_empty() || !seen.unlisted.is_empty();
                let line = if refused { -1 } else { lost as i64 };
                assert_eq!(line, host, "{body}\n{types}\n{:?}", seen.misfits);
            }
        }
    }

    /// -1 for a refused reply, or how many items the program receives as lost.
    const JUDGE: &str = r#"#!/usr/bin/env escript
%%! -noinput +hmax 33554432 +hmaxk true
main([]) ->
    Test = self(),
    spawn(fun() -> P = open_port({fd, 0, 0}, [in, eof]), Test ! held, receive {P, eof} -> halt(70) end end),
    receive held -> ok end,
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, export_all]),
    {module, M} = code:load_binary(M, "", Beam),
    #{reply := Type} = M:plan("parts.find"),
    %% No build gives the host a double under another name. It asks no resolver.
    denied = try M:out_address("foreign.example.test", true) catch throw:Why -> Why end,
    {ok, File} = file:read_file("replies.json"),
    io:put_chars(json:encode([judge(M, Type, Reply) || Reply <- json:decode(File)])).

judge(M, Type, Reply) ->
    try M:out_field(Type, Reply, none) of Value -> lost(Type, Value) catch _:_ -> -1 end.

lost({optional, Type}, {ok, Value}) -> lost(Type, Value);
lost({optional, _}, _) -> 0;
lost({_, {item, _}}, []) -> 0;
lost({Tag, {item, Type}}, [Item | Rest]) ->
    lost({Tag, {item, Type}}, Rest) + case Item of {error, nil} -> 1; {ok, Value} -> lost(Type, Value) end;
lost({list, Type}, Values) -> lists:sum([lost(Type, Value) || Value <- Values]);
lost({entries, Type}, Values) -> lists:sum([lost(Type, Value) || Value <- Values]);
lost({record, _, Fields}, Record) ->
    lists:sum([lost(Type, Value) || {{_, Type}, Value} <- lists:zip(Fields, tl(tuple_to_list(Record)))]);
lost({choice, By, Cases, Other}, Value) when is_tuple(Value) ->
    case lists:keyfind(element(1, Value), 2, Cases) of
        {_, Tag, Fields} -> lost({record, Tag, Fields}, Value);
        false when By =/= [], Other =/= none -> 0
    end;
lost(_, _) -> 0.
"#;
}
