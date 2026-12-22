//! A seal is the Kit's record of what one destination needs an approval for:
//! every value that decides what may leave the program, every claim about the
//! provider that no recording shows, and the samples. It is no contract. Nobody
//! fills it in. The Kit compares it with the contracts and never repairs it.
//! Without a trusted signature under it nobody has approved anything.
//!
//! The digest covers the whole record and has no key. Alone it stops a change
//! that nobody sealed and not a person or agent who may write both the contract
//! and the seal. The signatures under it close that where `trust` checks them.
use super::{Problem, evidence::Sample, problem};
use crate::{MANIFEST, runtime::shape_id};
use std::{collections::BTreeMap, fmt::Write};

/// One value or claim that rests on an approval, and where the project states it.
#[derive(Clone)]
pub struct Row {
    pub name: String,
    pub value: String,
    pub file: String,
    /// Zero when only the file is known.
    pub line: usize,
}

impl Row {
    pub fn text(&self) -> String {
        format!("{} {}", self.name, self.value).trim_end().into()
    }
}

#[derive(Default, PartialEq)]
pub struct Seal {
    pub digest: String,
    rows: Vec<(String, String)>,
    claims: Vec<String>,
    /// `written DIGEST` or `recorded DIGEST` by name.
    samples: BTreeMap<String, String>,
    /// The files of the program that was approved with it, by name.
    pub program: BTreeMap<String, String>,
    /// Approvals of the digest and the program, by the name of the approver.
    pub signatures: BTreeMap<String, String>,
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
        if let Some(seconds) = dispatch.and_then(|d| d.get("deadline_seconds")) {
            rows.push(row("dispatch.deadline_seconds".into(), seconds.to_string()));
        }
    }
    rows.extend(queued);
    rows
}

/// The closed list of what an approval is about. Each file above is there with
/// its digest, and nothing that is not a file of the project is.
const COVERS: &str = "It covers these contracts and samples, aiv.toml, src/ and infra/. It does not cover the Kit, OTP, a credential, the database, or how long it holds: an older approval stays valid.\n";

/// Authority rows start after the digest, a blank line and their heading.
const FIRST: usize = 4;

impl Seal {
    pub fn new(destination: &str, rows: &[Row], claims: &[Row], samples: &[Sample]) -> Self {
        let mut seal = Self {
            digest: String::new(),
            rows: rows
                .iter()
                .map(|row| (row.name.clone(), row.value.clone()))
                .collect(),
            claims: claims.iter().map(Row::text).collect(),
            samples: samples
                .iter()
                .map(|sample| (sample.name.clone(), listed(sample)))
                .collect(),
            program: BTreeMap::new(),
            signatures: BTreeMap::new(),
        };
        seal.digest = seal.identity(destination);
        seal
    }

    fn identity(&self, destination: &str) -> String {
        shape_id(&format!("aiv/seal/v2 {destination}\n{}", self.body()))
    }

    fn body(&self) -> String {
        let mut out = String::from("authority\n");
        for (name, value) in &self.rows {
            writeln!(out, "  {name} {value}").unwrap();
        }
        out += "\nclaims\n";
        for claim in &self.claims {
            writeln!(out, "  {claim}").unwrap();
        }
        out += "\nsamples\n";
        for (name, sample) in &self.samples {
            writeln!(out, "  {name} {sample}").unwrap();
        }
        out
    }

    pub fn text(&self) -> String {
        let mut out = format!("digest {}\n\n{}", self.digest, self.body());
        // Only a signature makes a statement about the code. Without one the
        // author can change it freely, and the seal is about the contracts.
        let signed = [("program", &self.program), ("signatures", &self.signatures)];
        for (title, rows) in signed.into_iter().filter(|_| !self.signatures.is_empty()) {
            write!(out, "\n{title}\n").unwrap();
            for (name, value) in rows {
                writeln!(out, "  {name} {value}").unwrap();
            }
        }
        out
    }

    /// One name for the files that were approved together.
    pub fn program_digest(&self) -> String {
        let rows = self
            .program
            .iter()
            .map(|(name, digest)| format!("{name} {digest}\n"));
        shape_id(&format!("aiv/program/v1\n{}", rows.collect::<String>()))
    }

    /// Each file that is not as it was approved.
    pub fn moved(&self, now: &BTreeMap<String, String>) -> Vec<(String, &'static str)> {
        let names: std::collections::BTreeSet<_> = self.program.keys().chain(now.keys()).collect();
        let change = |name: &String| match (self.program.get(name), now.get(name)) {
            (Some(before), Some(after)) if before == after => None,
            (Some(_), Some(_)) => Some("changed"),
            (None, _) => Some("new"),
            (_, None) => Some("gone"),
        };
        names
            .into_iter()
            .filter_map(|name| Some((name.clone(), change(name)?)))
            .collect()
    }

    /// Only the text that the Kit writes. None after an edit by hand.
    pub fn read(destination: &str, text: &str) -> Option<Self> {
        let mut parts = text.split("\n\n").skip(1).map(|part| {
            let lines = part.lines().skip(1).map(|line| line.strip_prefix("  "));
            lines.collect::<Option<Vec<_>>>()
        });
        let mut part = || parts.next()?;
        let pairs = |lines: Vec<&str>| {
            let pair = |line: &str| {
                let (name, value) = line.split_once(' ')?;
                Some((name.to_owned(), value.to_owned()))
            };
            lines.into_iter().map(pair).collect::<Option<Vec<_>>>()
        };
        let mut seal = Self {
            digest: String::new(),
            rows: pairs(part()?)?,
            claims: part()?.into_iter().map(str::to_owned).collect(),
            samples: pairs(part()?)?.into_iter().collect(),
            program: BTreeMap::new(),
            signatures: BTreeMap::new(),
        };
        if let Some(lines) = part() {
            seal.program = pairs(lines)?.into_iter().collect();
            seal.signatures = pairs(part()?)?.into_iter().collect();
        }
        seal.digest = seal.identity(destination);
        (seal.text() == text).then_some(seal)
    }

    /// Every value that differs from the approved one and every claim that the
    /// seal does not list, each at its own place.
    pub fn differences(
        &self,
        file: &str,
        rows: &[Row],
        claims: &[Row],
        samples: (&str, &[Sample]),
    ) -> Vec<(String, Problem)> {
        let old: BTreeMap<_, _> = self.rows.iter().map(|(n, v)| (n, v)).collect();
        let mut found = Vec::new();
        let mut differ = |file: &str, line: usize, name: &str, why: String| {
            found.push((file.to_owned(), problem("U006", line, name, why)));
        };
        for row in rows {
            let now = &row.value;
            let why = match old.get(&row.name) {
                Some(value) if *value == now => continue,
                Some(value) => format!("Sealed as {value}, now {now}."),
                None => format!("Not in the seal: {now}."),
            };
            differ(&row.file, row.line, &row.name, why);
        }
        for (i, (name, value)) in self.rows.iter().enumerate() {
            if !rows.iter().any(|row| row.name == *name) {
                let why = format!("Sealed as {value} and gone.");
                differ(file, i + FIRST, name, why);
            }
        }
        // A claim that a recording proved or that nobody makes any more needs
        // no approval. A new one does.
        for claim in claims {
            if !self.claims.contains(&claim.text()) {
                let why = format!(
                    "Not in the seal, and no recording shows it: {}.",
                    claim.text()
                );
                differ(&claim.file, claim.line, &claim.name, why);
            }
        }
        for sample in samples.1 {
            if !sample.recorded && !self.samples.contains_key(&sample.name) {
                let why = "Not in the seal. Somebody wrote this reply.";
                differ(samples.0, 0, &sample.name, why.into());
            }
        }
        if found.is_empty()
            && let Some((row, _)) = rows
                .iter()
                .zip(&self.rows)
                .find(|(row, (name, _))| row.name != *name)
        {
            // The program passes the inputs of a call by position.
            let why = "Sealed in another order. Inputs go by position.";
            found.push((row.file.clone(), problem("U006", row.line, &row.name, why)));
        }
        found
    }

    /// Sealed samples that are gone or changed, and recordings that are newer
    /// than the seal. More evidence needs no approval. Less does.
    pub fn evidence(&self, now: &[Sample]) -> (Vec<String>, Vec<String>) {
        let kept = |name: &str, sealed: &str| {
            now.iter().any(|sample| {
                sample.name == name
                    && (listed(sample) == *sealed
                        || sample.recorded && sealed.starts_with("written "))
            })
        };
        let lost = self
            .samples
            .iter()
            .filter(|(name, sealed)| !kept(name, sealed));
        let new = now
            .iter()
            .filter(|sample| !self.samples.contains_key(&sample.name));
        (
            lost.map(|(name, _)| name.clone()).collect(),
            new.map(|sample| sample.name.clone()).collect(),
        )
    }

    /// What an approver is about to sign: all of it the first time, and later
    /// what differs from the last text that the same key signed.
    pub fn review(&self, name: &str, last: Option<&Self>) -> String {
        let nothing = Self::default();
        let mut out = match last {
            Some(_) => format!("Review · {name} · changes since your last approval\n"),
            None => format!("Review · {name} · your first approval, so all of it\n"),
        };
        let changes = self.changes(last.unwrap_or(&nothing));
        out += if changes.is_empty() {
            "  none\n"
        } else {
            &changes
        };
        out += COVERS;
        out
    }

    /// What a new seal changes, for the operator who writes it.
    pub fn changes(&self, old: &Self) -> String {
        let lines = |seal: &Self| -> Vec<String> {
            let rows = seal
                .rows
                .iter()
                .map(|(name, value)| format!("{name} {value}"));
            let claims = seal.claims.iter().map(|claim| format!("claimed {claim}"));
            let samples = seal.samples.iter().map(|(name, sample)| {
                let short = sample.len() - 56;
                format!("sample {name} {}", &sample[..short])
            });
            let program = seal
                .program
                .iter()
                .map(|(name, digest)| format!("program {name} {}", &digest[..8]));
            rows.chain(claims).chain(samples).chain(program).collect()
        };
        let (before, after) = (lines(old), lines(self));
        let mut out = String::new();
        for line in before.iter().filter(|line| !after.contains(line)) {
            writeln!(out, "  - {line}").unwrap();
        }
        for line in after.iter().filter(|line| !before.contains(line)) {
            writeln!(out, "  + {line}").unwrap();
        }
        if out.is_empty() && self.rows != old.rows {
            out += "  The order of the inputs changes.\n";
        }
        out
    }
}

fn listed(sample: &Sample) -> String {
    let origin = if sample.recorded {
        "recorded"
    } else {
        "written"
    };
    format!("{origin} {}", sample.digest)
}
