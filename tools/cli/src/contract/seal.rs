//! A seal is the Kit's record of what one destination needs an approval for:
//! every value that decides what may leave the program, every claim about the
//! provider that no recording shows, and the samples. It is no contract. Nobody
//! fills it in. The Kit compares it with the contracts and never repairs it.
//! Without a trusted signature under it nobody has approved anything.
//!
//! The digest covers the whole record and has no key. Alone it stops a change
//! that nobody sealed and not a person or agent who may write both the contract
//! and the seal. The signatures under it close that where `trust` checks them.
use super::{Basis, Problem, Read, evidence::Sample, problem, short};
use crate::{Diagnostic, MANIFEST, runtime::shape_id};
use aiv_transition::show::Name;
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

#[derive(Clone, Default, PartialEq)]
pub struct Seal {
    pub digest: String,
    rows: Vec<(String, String)>,
    claims: Vec<String>,
    /// What the program reads of a reply, and the values that need no approval. No
    /// value of a contract changes behind a digest.
    reads: Vec<String>,
    /// `written DIGEST` or `recorded DIGEST` by name.
    samples: BTreeMap<String, String>,
    /// The files of the program that was approved with it, by name.
    pub program: BTreeMap<String, String>,
    /// Approvals of the digest and the program, by the name of the approver.
    pub signatures: BTreeMap<String, String>,
}

/// The authority over a destination that aiv.toml gives: which modules may
/// call it and what the queue sends. An import alone gives types and no call.
/// A value of aiv.toml can hold any text, and a seal has one line for each. So
/// the row holds the form that a reader sees, which differs whenever the text
/// does. A module has a name and is refused without one.
pub fn users(destination: &str, manifest: &toml::Table) -> Result<Vec<Row>, Diagnostic> {
    let row = |name: String, value: String| Row {
        name,
        value,
        file: MANIFEST.into(),
        line: 0,
    };
    let text = |value: Option<&toml::Value>| {
        Name(value.and_then(|v| v.as_str()).unwrap_or("-")).to_string()
    };
    let mut rows = Vec::new();
    let grant = format!("Http<{destination}>");
    let modules = manifest.get("modules").and_then(|m| m.as_table());
    for (module, policy) in modules.into_iter().flatten() {
        if !aiv_transition::valid_name(module) {
            return Err(Diagnostic::project(
                "A004",
                format!("{MANIFEST} · Invalid module name · {}", short(module)),
            ));
        }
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
        let call = exchange.get("call").and_then(|call| call.as_str());
        if call.and_then(|call| call.split('.').next()) == Some(destination) {
            queued.push(row(
                format!("dispatch.{step}"),
                format!(
                    "{} key {} request {}",
                    text(exchange.get("call")),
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
            let seconds = Name(seconds.to_string().trim()).to_string();
            rows.push(row("dispatch.deadline_seconds".into(), seconds));
        }
    }
    rows.extend(queued);
    Ok(rows)
}

/// The closed list of what an approval is about. Each file above is there with
/// its digest, and nothing that is not a file of the project is.
const COVERS: &str = "Eight digits after a name stand for a file. Open it. For contracts/ they stand for the client that the values above make. It covers these contracts and samples, aiv.toml, src/ and infra/. It does not cover the Kit, OTP, a credential, the database, or how long it holds: an older approval stays valid.\n";

/// Authority rows start after the digest, a blank line and their heading.
const FIRST: usize = 4;

impl Seal {
    pub fn new(destination: &str, basis: &Basis) -> Self {
        let mut seal = Self {
            digest: String::new(),
            rows: basis
                .authority
                .iter()
                .map(|row| (row.name.clone(), row.value.clone()))
                .collect(),
            claims: basis.claims.iter().map(Row::text).collect(),
            reads: basis.reads.iter().map(|read| read.row.text()).collect(),
            samples: basis
                .samples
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
        shape_id(&format!("aiv/seal/v4 {destination}\n{}", self.body()))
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
        out += "\nreads\n";
        for read in &self.reads {
            writeln!(out, "  {read}").unwrap();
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

    /// Only the text that the Kit writes. None after an edit by hand. Its lines
    /// reach the approver, and the Kit writes nothing but printable ASCII.
    pub fn read(destination: &str, text: &str) -> Option<Self> {
        if !text.bytes().all(|b| matches!(b, b' '..=b'~' | b'\n')) {
            return None;
        }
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
            reads: part()?.into_iter().map(str::to_owned).collect(),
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
        reads: &[Read],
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
        // Where a claim says it, once is enough.
        let told = |name: &Option<String>| {
            claims
                .iter()
                .any(|claim| Some(&claim.name) == name.as_ref())
        };
        for Read { row, claim } in reads {
            if !self.reads.contains(&row.text()) && !told(claim) {
                let why = format!("Not in the seal: {}.", row.value);
                differ(&row.file, row.line, &row.name, why);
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

    /// Everything that the seal states, one entry a line. A digest of the Kit has
    /// a short label beside it. Only the whole entry is compared.
    fn entries(&self) -> Vec<Entry> {
        let digest = |words: String, digest: &str| Entry {
            label: format!("{words} {}", &digest[..digest.len().min(8)]),
            whole: format!("{words} {digest}"),
        };
        let words = |whole: String| Entry {
            label: whole.clone(),
            whole,
        };
        let rows = self.rows.iter().map(|(name, value)| match is_file(name) {
            true => digest(name.clone(), value),
            false => words(format!("{name} {value}")),
        });
        let claims = self
            .claims
            .iter()
            .map(|claim| words(format!("claimed {claim}")));
        let reads = self.reads.iter().map(|read| words(format!("reads {read}")));
        let samples = self.samples.iter().map(|(name, sample)| {
            let (origin, mark) = sample.rsplit_once(' ').unwrap_or(("", sample));
            digest(format!("sample {name} {origin}"), mark)
        });
        let program = self.program.iter();
        let program = program.map(|(name, mark)| digest(format!("program {name}"), mark));
        rows.chain(claims)
            .chain(reads)
            .chain(samples)
            .chain(program)
            .collect()
    }

    /// What a new seal changes, for the operator who writes it.
    pub fn changes(&self, old: &Self) -> String {
        let (before, after) = (old.entries(), self.entries());
        let gone = |these: &[Entry], those: &[Entry]| -> Vec<usize> {
            let missing = |entry: &Entry| !those.iter().any(|other| other.whole == entry.whole);
            (0..these.len()).filter(|i| missing(&these[*i])).collect()
        };
        let mut out = String::new();
        for (mark, these, those) in [('-', &before, &after), ('+', &after, &before)] {
            for i in gone(these, those) {
                // A label that both sides have would show no difference.
                let entry = &these[i];
                let alike = those.iter().any(|other| other.label == entry.label);
                let text = if alike { &entry.whole } else { &entry.label };
                writeln!(out, "  {mark} {text}").unwrap();
            }
        }
        if out.is_empty() && self.rows != old.rows {
            out += "  The order of the inputs changes.\n";
        }
        out
    }
}

struct Entry {
    label: String,
    whole: String,
}

/// The rows that name a contract file by its folder. Their value is a digest of
/// the Kit. No field, module or setting has a name with a folder in front.
fn is_file(name: &str) -> bool {
    name.starts_with("outbound/")
}

fn listed(sample: &Sample) -> String {
    let origin = if sample.recorded {
        "recorded"
    } else {
        "written"
    };
    format!("{origin} {}", sample.digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seal(program: &str, sample: &str, form: &str) -> Seal {
        let mut seal = Seal {
            rows: vec![
                ("outbound/shop.aivf".into(), form.into()),
                ("host".into(), "a.example".into()),
            ],
            samples: BTreeMap::from([("find.one".into(), format!("written {sample}"))]),
            ..Seal::default()
        };
        seal.program.insert("src/main.aivl".into(), program.into());
        seal
    }

    /// An approver signs what the review shows. Digests that start alike are
    /// cheap to make, so the whole one decides, and a label that both sides
    /// have is written out.
    #[test]
    fn a_review_compares_whole_digests() {
        let digest = |end: char| format!("a8cab066{}", end.to_string().repeat(56));
        let (one, two) = (digest('1'), digest('2'));
        let base = seal(&one, &one, &one);
        assert_eq!(base.changes(&base), "");
        for (changed, name) in [
            (seal(&two, &one, &one), "program src/main.aivl"),
            (seal(&one, &two, &one), "sample find.one written"),
            (seal(&one, &one, &two), "outbound/shop.aivf"),
        ] {
            let shown = format!("  - {name} {one}\n  + {name} {two}\n");
            assert_eq!(changed.changes(&base), shown);
            assert!(changed.review("shop", Some(&base)).contains(&shown));
        }
        // Otherwise eight digits are enough to tell them apart by eye.
        let other = seal(&"b".repeat(64), &one, &one);
        let shown = "  - program src/main.aivl a8cab066\n  + program src/main.aivl bbbbbbbb\n";
        assert_eq!(other.changes(&base), shown);
        // A value of the author is never shortened, whatever it looks like.
        let mut key = base.clone();
        key.rows[1].1 = one.clone();
        assert!(key.changes(&base).ends_with(&format!("  + host {one}\n")));
    }

    /// A seal that somebody wrote by hand reaches the approver too.
    #[test]
    fn a_seal_holds_nothing_but_plain_lines() {
        let base = seal(&"1".repeat(64), &"2".repeat(64), &"3".repeat(64));
        for odd in ["a\u{1b}[2J", "a\rb", "a\u{9b}", "a\u{b7}b"] {
            let mut forged = base.clone();
            forged.signatures.insert("alice".into(), "0".into());
            forged.rows[1].1 = odd.into();
            forged.digest = forged.identity("shop");
            assert!(Seal::read("shop", &forged.text()).is_none(), "{odd:?}");
        }
    }
}
