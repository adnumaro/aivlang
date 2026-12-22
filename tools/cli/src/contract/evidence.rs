//! Every statement of a contract rests on one of three things. The definition
//! says what a value may be. An approval, listed in the seal, covers what the
//! program sends. This file is about the rest, what the provider sends back:
//! a recording shows it, or the contract marks it `claimed` and the seal lists
//! that claim. Nothing rests on the author's word alone.
//!
//! Only the Kit makes a recording. A sample that somebody wrote is a claim
//! itself: `samples` still decodes it, and here it proves nothing.
use super::{FORM, Lowered, Problem, Row, SHAPE, place, problem, report, shape::Decl};
use crate::{Diagnostic, runtime::shape_id};
use aiv_transition::{Destination, Kind, Shape};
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
                    if seen == mark(at, time, &call, &value) && matches!(by.len(), 0 | 2) =>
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
type Name = (String, String);

struct Seen<'a> {
    shapes: &'a BTreeMap<String, Shape>,
    unread: BTreeMap<&'a str, Vec<&'a str>>,
    decls: BTreeSet<String>,
    names: BTreeSet<Name>,
    /// A key that nothing reads, and the first recording that has it.
    extra: BTreeMap<Name, String>,
    /// How often each record arrived, and what its unread places held.
    totals: BTreeMap<String, usize>,
    leaves: BTreeMap<Name, Leaf>,
}

/// What the recordings hold at one place of a record.
#[derive(Default)]
pub struct Leaf {
    kinds: BTreeSet<String>,
    count: usize,
}

/// An Aiv type for a recorded value, or a word for one that has none.
fn kind(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::String(_) => "String".into(),
        Value::Bool(_) => "Bool".into(),
        Value::Number(n) if n.is_i64() => "Int".into(),
        Value::Number(_) => "a number with a fraction".into(),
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

impl Seen<'_> {
    fn show(&mut self, decl: &str, name: &str) {
        self.decls.insert(decl.into());
        self.names.insert((decl.into(), name.into()));
    }

    fn value(&mut self, kind: &Kind, value: &Value, at: &str) {
        match kind {
            Kind::Optional(inner) => self.value(inner, value, at),
            Kind::List(inner) => {
                for item in value.as_array().into_iter().flatten() {
                    self.value(inner, item, at);
                }
            }
            Kind::Named(name) => match &self.shapes[name] {
                Shape::Set(_) => {
                    if let Some(text) = value.as_str() {
                        self.show(name, text);
                    }
                }
                Shape::Record(fields) if value.is_object() => {
                    self.decls.insert(name.clone());
                    *self.totals.entry(name.clone()).or_default() += 1;
                    for field in fields {
                        let found = field.path.iter().try_fold(value, |v, key| v.get(key));
                        if let Some(found) = found.filter(|v| !v.is_null()) {
                            self.show(name, &field.name);
                            self.value(&field.kind, found, at);
                        }
                    }
                    let read: Vec<_> = fields.iter().map(|f| f.path.join(".")).collect();
                    self.keys(name, &read, value, "", at);
                }
                Shape::Record(_) => {}
            },
            Kind::String | Kind::Int | Kind::Bool => {}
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
        if let Some(fields) = value.as_object().filter(|fields| !fields.is_empty()) {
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
    pub names: BTreeSet<Name>,
    pub extra: BTreeMap<Name, String>,
    headers: BTreeSet<String>,
    statuses: BTreeSet<(String, String)>,
    totals: BTreeMap<String, usize>,
    leaves: BTreeMap<Name, Leaf>,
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
        let mut seen = Seen {
            shapes: &shapes,
            unread: unread
                .iter()
                .map(|(name, keys)| (name.as_str(), keys.iter().map(String::as_str).collect()))
                .collect(),
            decls: BTreeSet::new(),
            names: BTreeSet::new(),
            extra: BTreeMap::new(),
            totals: BTreeMap::new(),
            leaves: BTreeMap::new(),
        };
        let mut headers = BTreeSet::new();
        let mut statuses = BTreeSet::new();
        for sample in samples.iter().filter(|sample| sample.proves) {
            headers.extend(sample.entry.headers.keys().map(|h| h.to_ascii_lowercase()));
            // Unknown is what the product must not understand. It proves nothing.
            let reply = match sample.entry.expect.as_str() {
                "Answered" => d.calls.get(&sample.call).map(|call| &call.reply),
                "Refused" => d.error.as_ref(),
                _ => None,
            };
            if let (Some(reply), Ok(body)) = (reply, serde_json::from_str(&sample.entry.body)) {
                seen.value(&Kind::Named(reply.clone()), &body, &sample.name);
                statuses.insert((sample.call.clone(), sample.entry.status.to_string()));
            }
        }
        Self {
            decls: seen.decls,
            names: seen.names,
            extra: seen.extra,
            totals: seen.totals,
            leaves: seen.leaves,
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
        if reached == decl.claimed {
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
                decl.claimed || item.claimed,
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
            let list: Vec<_> = keys.iter().take(8).map(|(key, _)| *key).collect();
            let why = format!(
                "{at} has keys that nothing mentions: {}. Run aivk contract fill {name}.",
                list.join(", ")
            );
            issues.push((file.clone(), problem("U005", decl.line, &decl.name, why)));
        }
    }
    for sample in samples.iter().filter(|sample| sample.unsaid) {
        let why =
            format!("Nothing says where this reply came from. Run aivk contract fill {name}.");
        let file = format!("samples/{name}.toml");
        issues.push((file, problem("U009", 0, &sample.name, why)));
    }
    issues.sort_by_key(|(file, issue)| (file.ends_with(FORM), file.clone(), issue.line));
    (claims, issues)
}
