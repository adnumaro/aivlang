//! A shape is judged by what the provider sent. `samples` has already run each
//! recording through the host's own decoder, so here every body matches its
//! declared record. This file only asks what the recordings leave unsaid: a
//! declaration that none of them shows, and a key that no declaration reads.
use super::{Lowered, Parts, Problem, SHAPE, lower, place, problem, report, shape::Place};
use crate::Diagnostic;
use aiv_transition::{Kind, Shape};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// The part of a sample that is evidence. `samples` refuses any other key.
#[derive(Deserialize)]
struct Sample {
    expect: String,
    #[serde(default)]
    body: String,
    request: Option<Request>,
}

#[derive(Deserialize)]
struct Request {
    inputs: BTreeMap<String, Value>,
    path: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    body: Option<String>,
}

/// A declaration and one name in it: a field, a text or an unread key.
type Name = (String, String);

struct Seen<'a> {
    shapes: &'a BTreeMap<String, Shape>,
    unread: BTreeMap<&'a str, Vec<&'a str>>,
    decls: BTreeSet<String>,
    names: BTreeSet<Name>,
    /// A key that nothing reads, and the first sample that has it.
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

/// The places that a stated body fills, spelled as a shape spells them.
fn stated(body: &str, form: bool) -> BTreeSet<String> {
    fn leaves(value: &Value, under: &str, out: &mut BTreeSet<String>) {
        match value.as_object() {
            Some(object) => {
                for (key, value) in object {
                    let dot = if under.is_empty() { "" } else { "." };
                    leaves(value, &format!("{under}{dot}{key}"), out);
                }
            }
            None => {
                out.insert(under.into());
            }
        }
    }
    let mut out = BTreeSet::new();
    if form {
        for (key, _) in body.split('&').filter_map(|pair| pair.split_once('=')) {
            let key = key.replace("%5B", "[").replace("%5D", "]");
            out.insert(key.replace('[', ".").replace(']', ""));
        }
    } else if let Ok(value) = serde_json::from_str(body) {
        leaves(&value, "", &mut out);
    }
    out
}

/// The declarations that no recording reaches, by shape file. A recording that
/// reaches a declaration and does not agree with it is a refusal.
pub fn judge(
    root: &Path,
    contracts: &BTreeMap<String, Parts>,
) -> Result<Vec<(String, Vec<String>)>, Diagnostic> {
    let mut unproven = Vec::new();
    for (name, parts) in contracts {
        let Lowered {
            destination, decls, ..
        } = lower(name, parts)?;
        let shapes = destination.shapes().expect("validated types");
        let recorded = format!("samples/{name}.toml");
        let samples: BTreeMap<String, BTreeMap<String, Sample>> =
            match fs::read_to_string(root.join(&recorded)) {
                Ok(text) => toml::from_str(&text).map_err(|_| {
                    Diagnostic::project("N104", format!("{recorded} · Invalid sample."))
                })?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
                Err(e) => return Err(e.into()),
            };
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
        for (call, samples) in &samples {
            let Some(spec) = destination.calls.get(call) else {
                continue; // `samples` refuses it by name.
            };
            let record = aiv_transition::input_type(call);
            for (sample, found) in samples {
                let at = format!("{call}.{sample}");
                // Unknown is what the product must not understand. It proves nothing.
                let reply = match found.expect.as_str() {
                    "Answered" => Some(&spec.reply),
                    "Refused" => destination.error.as_ref(),
                    _ => None,
                };
                if let (Some(reply), Ok(body)) = (reply, serde_json::from_str(&found.body)) {
                    seen.value(&Kind::Named(reply.clone()), &body, &at);
                }
                let (Some(request), Some(decl)) =
                    (&found.request, decls.iter().find(|d| d.name == record))
                else {
                    continue;
                };
                seen.decls.insert(record.clone());
                let body = stated(
                    request.body.as_deref().unwrap_or(""),
                    destination.body == "form",
                );
                for item in &decl.items {
                    let shown = match &item.place {
                        Place::Path => request.path.is_some(),
                        Place::Header(header) => request
                            .headers
                            .keys()
                            .any(|h| h.eq_ignore_ascii_case(header)),
                        Place::Body(_) => body.contains(item.key()),
                    };
                    if shown {
                        seen.show(&record, &item.name);
                        if let (Some(Shape::Set(_)), Some(Value::String(text))) =
                            (shapes.get(&item.base), request.inputs.get(&item.name))
                        {
                            seen.show(&item.base, text);
                        }
                    }
                }
            }
        }
        let file = place(name, SHAPE);
        let mut issues: Vec<Problem> = Vec::new();
        let mut silent = Vec::new();
        // A newtype is the program's own and never travels.
        for decl in decls.iter().filter(|decl| decl.wraps.is_none()) {
            if !seen.decls.contains(&decl.name) {
                silent.push(decl.name.clone());
                continue;
            }
            let shown = |name: &str| seen.names.contains(&(decl.name.clone(), name.into()));
            let mut keys: Vec<(&str, &str)> = Vec::new();
            for ((_, key), at) in seen.extra.iter().filter(|((d, _), _)| *d == decl.name) {
                keys.push((key, at));
            }
            if let Some((_, at)) = keys.first() {
                let list: Vec<_> = keys.iter().take(8).map(|(key, _)| *key).collect();
                issues.push(problem(
                    "U005",
                    decl.line,
                    &decl.name,
                    format!(
                        "The provider sends keys here that the shape does not mention, first in {recorded} {at}. Read each as a field, or add this line under the record: {} unread",
                        list.join(", ")
                    ),
                ));
            }
            let input = destination
                .calls
                .keys()
                .any(|call| aiv_transition::input_type(call) == decl.name);
            let next = if input {
                "Record a request that states it, or remove the line."
            } else {
                "Record a reply that has it, or remove the line. What a shape does not declare arrives as Unknown."
            };
            for item in decl.items.iter().filter(|item| !shown(&item.name)) {
                issues.push(problem(
                    "U005",
                    item.line,
                    &format!("{}.{}", decl.name, item.name),
                    format!("No sample in {recorded} shows this. {next}"),
                ));
            }
            for (line, key) in decl.unread.iter().filter(|(_, key)| !shown(key)) {
                issues.push(problem(
                    "U005",
                    *line,
                    &format!("{}.{key}", decl.name),
                    format!(
                        "No sample in {recorded} has this unread key. Remove it from the line."
                    ),
                ));
            }
        }
        issues.sort_by_key(|issue| issue.line);
        if !issues.is_empty() {
            let issues: Vec<_> = issues.into_iter().map(|p| (file.clone(), p)).collect();
            return Err(report(&issues));
        }
        if !silent.is_empty() {
            unproven.push((file, silent));
        }
    }
    Ok(unproven)
}

#[cfg(test)]
mod tests {
    use super::stated;

    #[test]
    fn a_stated_body_fills_the_places_of_its_encoding() {
        let places = |body, form| stated(body, form).into_iter().collect::<Vec<_>>();
        let expected = ["amount", "meta.order"];
        assert_eq!(
            places(r#"{"amount":1,"meta":{"order":"o"}}"#, false),
            expected
        );
        assert_eq!(places("amount=1&meta[order]=o", true), expected);
        assert_eq!(places("amount=1&meta%5Border%5D=o", true), expected);
        assert!(places("", true).is_empty() && places("", false).is_empty());
    }
}
