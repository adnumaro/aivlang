//! A seal is the Kit's record of what an operator approved for one
//! destination: every value that decides what may leave the program, and the
//! recordings that its shape was judged by. It is no contract. Nobody fills it
//! in. The build compares it with the contracts and never repairs it.
//!
//! The digest names the approved authority. It has no key, so it stops a
//! change that nobody sealed and not a person or agent who may write both the
//! contract and the seal. A signature over this file, checked against a key
//! that lives outside the project, would close that. `read` is its place.
use super::{Problem, problem};
use crate::{Diagnostic, MANIFEST, runtime::shape_id};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

/// One value that grants authority, and where the project states it.
pub struct Row {
    pub name: String,
    pub value: String,
    pub file: String,
    /// Zero when only the file is known.
    pub line: usize,
}

#[derive(Default, PartialEq)]
pub struct Seal {
    pub digest: String,
    rows: Vec<(String, String)>,
    samples: BTreeMap<String, String>,
}

/// The authority over a destination that aiv.toml gives: which modules may
/// call it and what the queue sends. An import alone gives types and no call.
pub fn users(destination: &str, manifest: &toml::Table) -> Vec<Row> {
    let row = |name: String, value: String| Row {
        name,
        value,
        file: MANIFEST.into(),
        line: 0,
    };
    let text =
        |value: Option<&toml::Value>| value.and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let mut rows = Vec::new();
    let grant = format!("Http<{destination}>");
    let modules = manifest.get("modules").and_then(|m| m.as_table());
    for (module, policy) in modules.into_iter().flatten() {
        let grants = policy.get("grants").and_then(|g| g.as_array());
        if grants
            .into_iter()
            .flatten()
            .any(|g| g.as_str() == Some(&grant))
        {
            rows.push(row(format!("modules.{module}.grants"), grant.clone()));
        }
    }
    let dispatch = manifest.get("dispatch");
    let mut queued = Vec::new();
    for step in ["send", "lookup"] {
        let Some(exchange) = dispatch.and_then(|d| d.get(step)) else {
            continue;
        };
        let call = text(exchange.get("call"));
        if call.split('.').next() == Some(destination) {
            queued.push(row(
                format!("dispatch.{step}"),
                format!(
                    "{call} key {} request {}",
                    text(exchange.get("key")),
                    text(exchange.get("request"))
                ),
            ));
        }
    }
    if !queued.is_empty() {
        let on = text(dispatch.and_then(|d| d.get("on")));
        rows.push(row("dispatch.on".into(), on));
    }
    rows.extend(queued);
    rows
}

/// A digest for each recording, by call and name. Comments and spacing in the
/// file do not count.
pub fn samples(root: &Path, destination: &str) -> Result<BTreeMap<String, String>, Diagnostic> {
    let file = format!("samples/{destination}.toml");
    let text = match fs::read_to_string(root.join(&file)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(e.into()),
    };
    let calls: BTreeMap<String, BTreeMap<String, serde_json::Value>> = toml::from_str(&text)
        .map_err(|_| Diagnostic::project("N104", format!("{file} · Invalid sample.")))?;
    Ok(calls
        .into_iter()
        .flat_map(|(call, samples)| {
            samples.into_iter().map(move |(name, sample)| {
                (format!("{call}.{name}"), shape_id(&sample.to_string()))
            })
        })
        .collect())
}

impl Seal {
    pub fn new(destination: &str, rows: &[Row], samples: BTreeMap<String, String>) -> Self {
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.name.clone(), row.value.clone()))
            .collect();
        Self {
            digest: digest(destination, &rows),
            rows,
            samples,
        }
    }

    pub fn text(&self) -> String {
        let mut out = format!("authority {}\n", self.digest);
        for (name, value) in &self.rows {
            writeln!(out, "  {name} {value}").unwrap();
        }
        out += "\nsamples\n";
        for (name, digest) in &self.samples {
            writeln!(out, "  {name} {digest}").unwrap();
        }
        out
    }

    /// Only the text that the Kit writes. None after an edit by hand.
    pub fn read(destination: &str, text: &str) -> Option<Self> {
        let (rows, samples) = text.split_once("\n\nsamples\n")?;
        let pairs = |text: &str| {
            text.lines()
                .map(|line| {
                    let (name, value) = line.strip_prefix("  ")?.split_once(' ')?;
                    Some((name.to_owned(), value.to_owned()))
                })
                .collect::<Option<Vec<_>>>()
        };
        let (_, rows) = rows.split_once('\n')?;
        let rows = pairs(rows)?;
        let seal = Self {
            digest: digest(destination, &rows),
            rows,
            samples: pairs(samples)?.into_iter().collect(),
        };
        (seal.text() == text).then_some(seal)
    }

    /// Every value that differs from the approved one, at its own place.
    pub fn differences(&self, file: &str, rows: &[Row]) -> Vec<(String, Problem)> {
        let old: BTreeMap<_, _> = self.rows.iter().map(|(n, v)| (n, v)).collect();
        let mut found = Vec::new();
        let mut differ = |row: &Row, why: String| {
            let why = format!("{why} Restore it, or an operator approves the change.");
            found.push((row.file.clone(), problem("U006", row.line, &row.name, why)));
        };
        for row in rows {
            match old.get(&row.name) {
                Some(value) if **value == row.value => {}
                Some(value) => differ(row, format!("Sealed as {value} and now {}.", row.value)),
                None => differ(row, format!("Not in the seal and now {}.", row.value)),
            }
        }
        for (i, (name, value)) in self.rows.iter().enumerate() {
            if !rows.iter().any(|row| row.name == *name) {
                let gone = Row {
                    name: name.clone(),
                    value: String::new(),
                    file: file.into(),
                    line: i + 2,
                };
                differ(
                    &gone,
                    format!("Sealed as {value} and gone from the project."),
                );
            }
        }
        if found.is_empty()
            && let Some((row, _)) = rows
                .iter()
                .zip(&self.rows)
                .find(|(row, (name, _))| row.name != *name)
        {
            // The program passes the inputs of a call by position.
            let why = "Sealed in another order. The program passes inputs by position. Restore it, or an operator approves the change.";
            found.push((row.file.clone(), problem("U006", row.line, &row.name, why)));
        }
        found
    }

    /// Sealed recordings that are gone or changed, and recordings that are
    /// newer than the seal. More evidence needs no approval. Less does.
    pub fn evidence(&self, now: &BTreeMap<String, String>) -> (Vec<String>, Vec<String>) {
        let lost = self
            .samples
            .iter()
            .filter(|(name, digest)| now.get(*name) != Some(digest));
        let new = now.keys().filter(|name| !self.samples.contains_key(*name));
        (
            lost.map(|(name, _)| name.clone()).collect(),
            new.cloned().collect(),
        )
    }

    /// What a new seal changes, for the operator who writes it.
    pub fn changes(&self, old: &Self) -> String {
        let lines = |seal: &Self| -> Vec<String> {
            let samples = seal
                .samples
                .iter()
                .map(|(name, digest)| format!("sample {name} {}", &digest[..8]));
            let rows = seal
                .rows
                .iter()
                .map(|(name, value)| format!("{name} {value}"));
            rows.chain(samples).collect()
        };
        let (before, after) = (lines(old), lines(self));
        let mut out = String::new();
        for line in before.iter().filter(|line| !after.contains(line)) {
            writeln!(out, "  - {line}").unwrap();
        }
        for line in after.iter().filter(|line| !before.contains(line)) {
            writeln!(out, "  + {line}").unwrap();
        }
        if out.is_empty() && self != old {
            out += "  The order of the inputs changes.\n";
        }
        out
    }
}

fn digest(destination: &str, rows: &[(String, String)]) -> String {
    let mut text = format!("aiv/seal/v1 {destination}\n");
    for (name, value) in rows {
        writeln!(text, "{name} {value}").unwrap();
    }
    shape_id(&text)
}
