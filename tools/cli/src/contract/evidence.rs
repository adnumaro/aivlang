//! Every statement of a contract rests on one of three things. The definition
//! says what a value may be. An approval, listed in the seal, covers what the
//! program sends. This file is about the rest, what the provider sends back:
//! a recording shows it, or the contract marks it `claimed` and the seal lists
//! that claim. Nothing rests on the author's word alone.
//!
//! Only the Kit makes a recording. A sample that somebody wrote is a claim
//! itself: `samples` still decodes it, and here it proves nothing.
use super::{Lowered, Problem, Row, SHAPE, UNSAID, place, problem, report, shape::Decl, short};
use crate::{Diagnostic, infra::identifier, runtime::shape_id};
use aiv_transition::{Destination, Field, Kind, Shape, show::Name};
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
    /// The file does not say where it came from. `fill` writes that nobody
    /// recorded it.
    pub unsaid: bool,
    /// Comments and spacing in the file do not count.
    pub digest: String,
    /// The mark that the Kit gave a recording, and who signed it.
    pub mark: String,
    pub signed: Option<(String, String)>,
    /// The Kit recorded it at the place that the contract names.
    pub proves: bool,
    call: String,
    entry: Entry,
}

/// A statement of a form about the provider: a status or a kept header.
pub struct Stated {
    pub row: Row,
    pub claimed: bool,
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
                        short(odd)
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
                        && [at, time].into_iter().all(|text| Name(text).plain()) =>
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
                unsaid: origin.is_empty(),
                digest,
                mark: given,
                signed,
                proves,
                call: call.clone(),
                entry,
            });
        }
    }
    if issues.is_empty() {
        Ok(found)
    } else {
        Err(report(&issues))
    }
}

/// A declaration and one name in it: a field, a text or an unread key.
type Spot = (String, String);

struct Seen<'a> {
    shapes: &'a BTreeMap<String, Shape>,
    unread: BTreeMap<&'a str, Vec<&'a str>>,
    decls: BTreeSet<String>,
    names: BTreeSet<Spot>,
    /// A key that nothing reads, and the first recording that has it.
    extra: BTreeMap<Spot, String>,
    /// How often each record arrived, and what its unread places held.
    totals: BTreeMap<String, usize>,
    leaves: BTreeMap<Spot, Leaf>,
    /// The texts of a choice that no line lists, and the first recording.
    unlisted: BTreeMap<Spot, String>,
    /// Every object of a record, to look for a text that says its form.
    objects: BTreeMap<String, Vec<&'a Value>>,
    /// A line that does not fit what a recording has there: the recording, and
    /// what it has.
    misfits: BTreeMap<Spot, (String, String)>,
    /// The line that `value` is reading for.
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
    fn new(shapes: &'a BTreeMap<String, Shape>, unread: BTreeMap<&'a str, Vec<&'a str>>) -> Self {
        Self {
            shapes,
            unread,
            decls: BTreeSet::new(),
            names: BTreeSet::new(),
            extra: BTreeMap::new(),
            totals: BTreeMap::new(),
            leaves: BTreeMap::new(),
            unlisted: BTreeMap::new(),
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
        // A choice without a line yet waits for its texts and refuses none.
        let listed = |choice: &str| match &self.shapes[choice] {
            Shape::Choice { cases, .. } => {
                cases.iter().any(|(text, _)| !text.text.starts_with(UNSAID))
            }
            _ => false,
        };
        let text = self.unlisted.keys().find(|(choice, _)| listed(choice));
        misfit.or(text.map(|(choice, text)| format!("{choice} has no line for {}", short(text))))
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
                    let why = format!("an entry that is no object, and record {name} reads one");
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
                    let mut one = Seen::new(self.shapes, self.unread.clone());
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
    /// says it by the line of the shape and before anybody marks a claim.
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
                            "an object and no list. If its keys are data, start record {name} with a line for them, as id String key"
                        ));
                    }
                    Value::Object(_) => entry,
                    _ => false,
                }
            }
            Kind::Named(name) => match shape(name) {
                Shape::Set(texts) => match value.as_str() {
                    Some(text) if !texts.iter().any(|t| t.text == text) => {
                        return Some(format!("{}, which set {name} does not list", short(text)));
                    }
                    text => text.is_some(),
                },
                Shape::Choice { by, .. } if value.is_object() => {
                    let text = by.iter().try_fold(value, |v, key| v.get(key));
                    if text.and_then(Value::as_str).is_none() {
                        let by = by.join(".");
                        return Some(format!("no text at {by}, and choice {name} needs one"));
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
            format!("{found}, and this line reads {ty}")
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
                    Some("no value. If it can be absent, write its type as Result(T, Nil)".into())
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
            let none = Vec::new();
            let unread = self.unread.get(decl).unwrap_or(&none);
            if unread.contains(&path.as_str()) {
                self.show(decl, &path);
            } else if read.contains(&path) {
            } else if read.iter().any(|r| r.starts_with(&inside))
                || unread.iter().any(|u| u.starts_with(&inside))
            {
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
    /// The place of the text that seems to choose the form of a record.
    pub choosers: BTreeMap<String, String>,
    misfits: BTreeMap<Spot, (String, String)>,
    items: BTreeMap<Spot, Items>,
}

/// A text that says which form an object has: objects with the same text have
/// a key with one kind of value, and objects with another text have another or
/// none. Every object has a different id too, so either a text repeats or its
/// key says what it is. The author decides.
fn chooser(objects: &[&Value]) -> Option<String> {
    let first = objects.first()?.as_object()?;
    let keys: BTreeSet<_> = objects
        .iter()
        .filter_map(|o| o.as_object())
        .flatten()
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let splits = |by: &&String| {
        let mut groups = BTreeMap::<&str, Vec<&Value>>::new();
        for object in objects {
            groups
                .entry(object.get(by.as_str())?.as_str()?)
                .or_default()
                .push(object);
        }
        let telling = ["type", "kind"]
            .iter()
            .any(|word| by.to_ascii_lowercase().ends_with(word));
        let split = keys.iter().filter(|key| key != &by).any(|key| {
            let kinds = groups.values().map(|group| {
                group
                    .iter()
                    .map(|o| o.get(key.as_str()).and_then(kind))
                    .collect::<BTreeSet<_>>()
            });
            let kinds: Vec<_> = kinds.collect();
            kinds.iter().all(|k| k.len() == 1) && kinds.iter().any(|k| *k != kinds[0])
        });
        (split && (telling || groups.len() < objects.len())).then_some((!telling, groups.len()))
    };
    let found = first.keys().filter_map(|by| Some((splits(&by)?, by)));
    found.min().map(|(_, by)| by.clone())
}

impl Survey {
    /// `listed` honours the unread keys of the shape. Without it they count as
    /// keys that nothing mentions.
    pub fn of(d: &Destination, decls: &[Decl], samples: &[Sample], listed: bool) -> Self {
        let shapes = d.shapes().expect("validated types");
        let keys = |decl: &'_ Decl| -> Vec<String> {
            let keys = decl.unread.iter().filter(|_| listed);
            keys.map(|(_, key)| key.clone()).collect()
        };
        let unread: Vec<_> = decls.iter().map(|decl| (&decl.name, keys(decl))).collect();
        let mut seen = Seen::new(
            &shapes,
            unread
                .iter()
                .map(|(name, keys)| (name.as_str(), keys.iter().map(String::as_str).collect()))
                .collect(),
        );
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
            misfits: seen.misfits,
            items: seen.items,
            choosers: seen
                .objects
                .into_iter()
                .filter_map(|(name, objects)| Some((name, chooser(&objects)?)))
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
    let seen = Survey::of(&lowered.destination, &lowered.decls, samples, true);
    let some = seen.items.iter().filter(|(_, items)| items.lost > 0);
    some.map(|((decl, field), items)| {
        let Items { all, lost, at, why } = items;
        format!(
            "{decl}.{field} · {lost} of {all} recorded items arrive as Error(Nil). In {at}, {why}."
        )
    })
    .collect()
}

/// Every line of a shape that a recording contradicts. What else has no basis
/// follows from these, so they come first and alone.
pub fn misfits(name: &str, lowered: &Lowered, samples: &[Sample]) -> Vec<(String, Problem)> {
    let seen = Survey::of(&lowered.destination, &lowered.decls, samples, true);
    let file = place(name, SHAPE);
    let line = |(decl, field): &Spot| {
        let decl = lowered.decls.iter().find(|d| d.name == *decl);
        let item = decl.and_then(|d| d.items.iter().find(|item| item.name == *field));
        // Without a field it is the whole reply.
        item.map(|item| item.line)
            .or(decl.map(|d| d.line))
            .unwrap_or(0)
    };
    let issue = |at: &Spot, why: String| {
        let field = format!("{}.{}", at.0, at.1);
        let field = field.trim_end_matches('.');
        (file.clone(), problem("U005", line(at), field, why))
    };
    let misfits = seen.misfits.iter();
    let misfits = misfits.map(|(line, (at, why))| issue(line, format!("{at} has {why}.")));
    // A list whose items may be lost still has to be the right list. If nothing
    // that arrived fits, the line is wrong and not the items.
    let empty = seen
        .items
        .iter()
        .filter(|(_, items)| items.lost == items.all);
    let empty = empty.map(|(line, items)| {
        let Items { all, at, why, .. } = items;
        let why = format!("{at} has {all} of these and none fits. In the first, {why}.");
        issue(line, why)
    });
    let mut found: Vec<_> = misfits.chain(empty).collect();
    found.sort_by_key(|(_, issue)| issue.line);
    found
}

/// The claims of a destination, and each statement that has no basis or two.
pub fn judge(
    name: &str,
    lowered: &Lowered,
    samples: &[Sample],
) -> (Vec<Row>, Vec<(String, Problem)>) {
    let Lowered {
        destination,
        decls,
        judged,
        stated,
        ..
    } = lowered;
    let contradicted = misfits(name, lowered, samples);
    if !contradicted.is_empty() {
        return (Vec::new(), contradicted);
    }
    let seen = Survey::of(destination, decls, samples, true);
    let file = place(name, SHAPE);
    let mut issues: Vec<(String, Problem)> = Vec::new();
    let mut claims = Vec::new();
    // A changed host or port leaves every recording behind. Say that first.
    let elsewhere = samples
        .iter()
        .find(|sample| sample.recorded)
        .filter(|_| !samples.iter().any(|sample| sample.proves))
        .and_then(|sample| sample.entry.origin.as_deref()?.split(' ').nth(1));
    let unseen = match elsewhere {
        Some(at) => format!(
            "The recordings are of {at}, and the contract names another host or port. Record that one, or run aivk contract fill {name}."
        ),
        None => format!("No recording shows this. Run aivk contract fill {name}."),
    };
    // One rule for every statement: shown or claimed, and never both.
    let mut state = |row: Row, shown: bool, claimed: bool| match (shown, claimed) {
        (true, false) => {}
        (false, true) => claims.push(row),
        (_, both) => {
            // A status or a header is one of several on its line.
            let field = if row.file.ends_with(SHAPE) {
                row.name.clone()
            } else {
                row.text()
            };
            let why = if both {
                format!("A recording shows this now. Run aivk contract fill {name}.")
            } else {
                unseen.clone()
            };
            issues.push((row.file.clone(), problem("U005", row.line, &field, why)));
        }
    };
    for decl in decls.iter().filter(|decl| judged.contains(&decl.name)) {
        let row = |name: String, value: String, line: usize| Row {
            name,
            value,
            file: file.clone(),
            line,
        };
        let reached = seen.decls.contains(&decl.name);
        let head = decl.of.as_ref();
        let head = head.and_then(|of| decls.iter().find(|decl| decl.name == *of));
        // A claim about a choice covers its alternatives.
        let claimed = decl.claimed || head.is_some_and(|head| head.claimed);
        if head.is_some() || decl.by.is_some() {
            state(
                row(decl.name.clone(), decl.chooses(), decl.line),
                reached,
                claimed,
            );
            if reached == claimed {
                continue;
            }
        } else if reached == decl.claimed {
            // The whole declaration has no basis, or a claim that is too wide.
            state(
                row(decl.name.clone(), String::new(), decl.line),
                reached,
                decl.claimed,
            );
            continue;
        }
        for item in &decl.items {
            let shown = seen.names.contains(&(decl.name.clone(), item.name.clone()));
            state(
                row(
                    format!("{}.{}", decl.name, item.name),
                    item.states(),
                    item.line,
                ),
                shown,
                claimed || item.claimed,
            );
        }
    }
    for stated in stated {
        state(stated.row.clone(), seen.shows(stated), stated.claimed);
    }
    for decl in decls {
        for (line, key) in &decl.unread {
            if !seen.names.contains(&(decl.name.clone(), key.clone())) {
                let why = match elsewhere {
                    Some(_) => unseen.clone(),
                    None => format!("No recording has this key. Run aivk contract fill {name}."),
                };
                let field = format!("{}.{key}", decl.name);
                issues.push((file.clone(), problem("U005", *line, &field, why)));
            }
        }
        let extra = seen.extra.iter().filter(|((d, _), _)| *d == decl.name);
        let keys: Vec<_> = extra.map(|((_, key), at)| (key.as_str(), at)).collect();
        if let Some((_, at)) = keys.first() {
            let list: Vec<_> = keys
                .iter()
                .take(8)
                .map(|(key, _)| Name(key).to_string())
                .collect();
            let why = format!(
                "{at} has keys that nothing mentions: {}. Run aivk contract fill {name}.",
                list.join(", ")
            );
            issues.push((file.clone(), problem("U005", decl.line, &decl.name, why)));
        }
    }
    for ((choice, text), at) in &seen.unlisted {
        let line = decls.iter().find(|decl| decl.name == *choice);
        let why = format!(
            "{at} has a text that no line lists: {}. Run aivk contract fill {name}, or name a constructor for any other text, as or Other.",
            short(text)
        );
        let line = line.map_or(0, |decl| decl.line);
        issues.push((file.clone(), problem("U005", line, choice, why)));
    }
    for sample in samples.iter().filter(|sample| sample.unsaid) {
        let why =
            format!("Nothing says where this reply came from. Run aivk contract fill {name}.");
        let file = format!("samples/{name}.toml");
        issues.push((file, problem("U009", 0, &sample.name, why)));
    }
    issues.sort_by_key(|(file, issue)| (!file.ends_with(SHAPE), file.clone(), issue.line));
    (claims, issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{May, Parts, lower};
    use std::fs;

    const REPLY: &str = r#"{"batch":"b","parts":{"-1":{"label":"Nut"},"9":{"label":"Bolt","size":4,"facts":[
        {"name":"mass","datum":{"type":"quantity","value":{"amount":12,"unit":"g"}}},
        {"name":"note","state":"new","datum":{"type":"string","value":"zinc"}},
        {"name":"origin","datum":{"type":"unknown"}}]}},"names":{"en":"Bolt","de":"Bolzen"}}"#;

    const SHAPE: &str = "record Found\n  batch String\n  parts List(Part)\n  names List(Spot)\n\nrecord Part\n  id String key\n  label Result(String, Nil)\n  size Result(Int, Nil)\n  facts Result(List(Fact), Nil)\n\nrecord Spot\n  language String key\n  text String value\n\nset State\n  new\n  used\n\nrecord Fact\n  name String\n  state Result(State, Nil)\n  datum Datum\n\nchoice Datum by type\n  quantity\n    amount Int at value.amount\n  string\n    text String at value\n  unknown\n";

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

    /// The shape is judged by its lines here and by the host's decoder where a
    /// reply arrives. Both must refuse the same replies and lose the same items.
    #[test]
    fn a_line_and_the_host_refuse_the_same_replies() {
        let reply: Value = serde_json::from_str(REPLY).unwrap();
        let mut replies = vec![reply.clone()];
        changed(&reply, &mut replies, &|new| new.expect("a value"));
        assert!(replies.len() > 400, "{}", replies.len());
        let alone = SHAPE
            .replace("List(Part)", "List(Result(Part, Nil))")
            .replace("List(Fact)", "List(Result(Fact, Nil))")
            .replace("List(Spot)", "List(Result(Spot, Nil))");
        let other = SHAPE.replace("by type", "by type or Other");
        for shape in [SHAPE.to_owned(), alone, other] {
            let form = "host: localhost\nport: 1\ntimeout_ms: 1\nmax_bytes: 1\nsecret_env: none\ntest_loopback: true\nbody: json\nfixed: none\nkeep: none\nerror: none\n";
            let call =
                "method: GET\npath: /\ninputs: none\nreply: Found\naccept: 200\nrefuse: none\n";
            let parts = Parts {
                sheet: Some(super::super::file::Sheet {
                    fields: super::super::file::values(form),
                    calls: BTreeMap::from([("find".to_owned(), super::super::file::values(call))]),
                }),
                shape: Some(shape.clone()),
                ..Parts::default()
            };
            let lowered = lower("parts", &parts, false)
                .map_err(|e| e.message)
                .unwrap();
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
            let out = std::process::Command::new("escript")
                .arg("judge.escript")
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            let host: Vec<i64> = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(host.len(), replies.len());
            assert!(host.iter().any(|n| *n < 0) && host.iter().any(|n| *n >= 0));
            for (reply, host) in replies.iter().zip(host) {
                let body = reply.to_string();
                let sample = Sample {
                    name: "find.one".into(),
                    recorded: true,
                    unsaid: false,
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
                };
                let seen = Survey::of(d, &lowered.decls, &[sample], true);
                let lost: usize = seen.items.values().map(|items| items.lost).sum();
                let refused = !seen.misfits.is_empty() || !seen.unlisted.is_empty();
                let line = if refused { -1 } else { lost as i64 };
                assert_eq!(line, host, "{body}\n{shape}\n{:?}", seen.misfits);
            }
        }
    }

    /// -1 for a refused reply, or how many items the program receives as lost.
    const JUDGE: &str = r#"#!/usr/bin/env escript
%%! -noinput
main([]) ->
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, export_all]),
    {module, M} = code:load_binary(M, "", Beam),
    #{reply := Type} = M:plan("parts.find"),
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
