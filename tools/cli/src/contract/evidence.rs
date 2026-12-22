//! Every statement of a contract rests on one of three things. The definition
//! says what a value may be. An approval, listed in the seal, covers what the
//! program sends. This file is about the rest, what the provider sends back:
//! a recording shows it, or the contract marks it `claimed` and the seal lists
//! that claim. Nothing rests on the author's word alone.
//!
//! Only the Kit makes a recording. A sample that somebody wrote is a claim
//! itself: `samples` still decodes it, and here it proves nothing.
use super::{FORM, Lowered, Problem, Row, SHAPE, place, problem, report};
use crate::{Diagnostic, runtime::shape_id};
use aiv_transition::{Destination, Kind, Shape};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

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
    /// The Kit recorded it at the place that the contract names.
    proves: bool,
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
/// so it tells an edited recording and not a forger who computes it.
fn mark(at: &str, time: &str, call: &str, sample: &Value) -> String {
    shape_id(&format!("aiv/recording/v1\n{at}\n{time}\n{call}\n{sample}"))
}

pub fn samples(root: &Path, name: &str, d: &Destination) -> Result<Vec<Sample>, Diagnostic> {
    let file = format!("samples/{name}.toml");
    let text = match fs::read_to_string(root.join(&file)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let invalid = || Diagnostic::project("N104", format!("{file} · Invalid sample."));
    let calls: BTreeMap<String, BTreeMap<String, Value>> =
        toml::from_str(&text).map_err(|_| invalid())?;
    let here = format!("{}:{}", d.host, d.port);
    let mut found = Vec::new();
    let mut issues = Vec::new();
    for (call, samples) in calls {
        for (sample, mut value) in samples {
            let name = format!("{call}.{sample}");
            let digest = shape_id(&value.to_string());
            let entry: Entry = serde_json::from_value(value.clone()).map_err(|_| invalid())?;
            let origin = entry.origin.clone().unwrap_or_default();
            if let Some(fields) = value.as_object_mut() {
                fields.remove("origin");
            }
            let words: Vec<_> = origin.split(' ').collect();
            let (recorded, proves) = match words[..] {
                ["written"] => (false, false),
                ["recorded", at, time, given] if given == mark(at, time, &call, &value) => {
                    (true, at == here)
                }
                _ => {
                    let why = if words[0] == "recorded" {
                        "This says that the Kit recorded it, and its text is not what the Kit wrote. Restore the recording, or say origin = \"written\"."
                    } else {
                        "Say where this reply came from. Only the Kit records one. For a reply that somebody wrote, add origin = \"written\". It is a claim, and the seal lists it."
                    };
                    issues.push((file.clone(), problem("U009", 0, &name, why)));
                    continue;
                }
            };
            found.push(Sample {
                name,
                recorded,
                digest,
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
            let unread = &self.unread[decl];
            if unread.contains(&path.as_str()) {
                self.show(decl, &path);
            } else if read.contains(&path) {
            } else if read.iter().any(|r| r.starts_with(&inside))
                || unread.iter().any(|u| u.starts_with(&inside))
            {
                self.keys(decl, read, value, &inside, at);
            } else {
                self.extra
                    .entry((decl.into(), path))
                    .or_insert_with(|| at.into());
            }
        }
    }
}

/// The claims of a destination. A statement without a basis is a refusal, and
/// so is one with two.
pub fn judge(name: &str, lowered: &Lowered, samples: &[Sample]) -> Result<Vec<Row>, Diagnostic> {
    let Lowered {
        destination: d,
        decls,
        judged,
        stated,
        ..
    } = lowered;
    let shapes = d.shapes().expect("validated types");
    let mut seen = Seen {
        shapes: &shapes,
        unread: decls
            .iter()
            .map(|d| {
                let keys = d.unread.iter().map(|(_, key)| key.as_str());
                (d.name.as_str(), keys.collect())
            })
            .collect(),
        decls: BTreeSet::new(),
        names: BTreeSet::new(),
        extra: BTreeMap::new(),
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

    let file = place(name, SHAPE);
    let mut issues: Vec<(String, Problem)> = Vec::new();
    let mut claims = Vec::new();
    // One rule for every statement: shown or claimed, and never both.
    let mut state = |row: Row, shown: bool, claimed: bool| match (shown, claimed) {
        (true, false) => {}
        (false, true) => claims.push(row),
        (_, both) => {
            let what = row.text();
            let why = if both {
                format!("A recording shows {what}, so it is no claim. Remove claimed.")
            } else {
                format!(
                    "No recording shows {what}. If the program relies on it, mark it claimed. The seal lists each claim, so an operator approves it."
                )
            };
            issues.push((row.file.clone(), problem("U005", row.line, &row.name, why)));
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
    for Stated { row, claimed, call } in stated {
        let shown = match call {
            Some(call) => statuses.contains(&(call.clone(), row.value.clone())),
            None => headers.contains(&row.value),
        };
        state(row.clone(), shown, *claimed);
    }
    for decl in decls {
        for (line, key) in &decl.unread {
            if !seen.names.contains(&(decl.name.clone(), key.clone())) {
                let why = "No recording has this unread key. Remove it from the line.";
                let field = format!("{}.{key}", decl.name);
                issues.push((file.clone(), problem("U005", *line, &field, why)));
            }
        }
        let extra = seen.extra.iter().filter(|((d, _), _)| *d == decl.name);
        let keys: Vec<_> = extra.map(|((_, key), at)| (key.as_str(), at)).collect();
        if let Some((_, at)) = keys.first() {
            let list: Vec<_> = keys.iter().take(8).map(|(key, _)| *key).collect();
            let why = format!(
                "The provider sends keys here that the shape does not mention, first in {at}. Read each as a field, or add this line under the record: {} unread",
                list.join(", ")
            );
            issues.push((file.clone(), problem("U005", decl.line, &decl.name, why)));
        }
    }
    issues.sort_by_key(|(file, issue)| (file.ends_with(FORM), file.clone(), issue.line));
    if issues.is_empty() {
        Ok(claims)
    } else {
        Err(report(&issues))
    }
}
