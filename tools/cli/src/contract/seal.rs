//! A seal is the Kit's record of what somebody approves: every value of the form,
//! the types, who may call the destination, every claim about the provider that no
//! recording shows, and the samples. It is no contract. Nobody fills it in. The
//! Kit compares it with the project and never repairs it. Without a trusted
//! signature under it nobody has approved anything.
//!
//! It holds what somebody chose and nothing that follows from it. `review` works
//! the rest out, for the seal as for the project, with the functions that judge a
//! project. So a seal is read like one: each value through `Sheet::set`, the types
//! by the compiler, then written again and compared. No line of it can hold a
//! sentence.
//!
//! The digest covers the whole record and has no key. Alone it stops a change
//! that nobody sealed and not a person or agent who may write both the contract
//! and the seal. The signatures under it close that where `trust` checks them.
use super::{
    Basis, DIR, KIND, Lowered, OUTBOUND, Parts, Sheet,
    evidence::{self, Sample},
    form::{self, Kind},
    judge, quote, types,
};
use crate::{Diagnostic, MANIFEST, infra::identifier, runtime::shape_id};
use aiv_transition::valid_name;
use std::{collections::BTreeMap, fmt::Write};

/// Raise it when a value begins to mean something else. Then no older seal holds.
pub const VERSION: &str = "aiv/seal/v5";

/// One value or claim that rests on an approval, and where the project states it.
#[derive(Clone, Debug, PartialEq)]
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
    pub sheet: Sheet,
    /// Each type as Aiv, by its name.
    types: BTreeMap<String, String>,
    /// What aiv.toml lets call the destination.
    pub project: Vec<(String, String)>,
    pub claims: Vec<String>,
    /// `written DIGEST` or `recorded DIGEST` by name.
    pub samples: BTreeMap<String, String>,
    /// The files of the program that was approved with it, by name.
    pub program: BTreeMap<String, String>,
    /// Approvals of the digest and the program, by the name of the approver.
    pub signatures: BTreeMap<String, String>,
}

/// A word that aiv.toml gives for the queue: a name, or two around one sign.
fn word(text: &str) -> bool {
    let good = |b: u8| b.is_ascii_alphanumeric() || b"_./=".contains(&b);
    (1..=200).contains(&text.len()) && text.bytes().all(good)
}

/// The authority over a destination that aiv.toml gives: which modules may
/// call it and what the queue sends. An import alone gives types and no call.
/// Whoever approves reads each value, so one that is no name is refused here and
/// not only by the check of the program.
pub fn users(destination: &str, manifest: &toml::Table) -> Result<Vec<Row>, Diagnostic> {
    let row = |name: String, value: String| Row {
        name,
        value,
        file: MANIFEST.into(),
        line: 0,
    };
    let mut rows = Vec::new();
    let grant = format!("Http<{destination}>");
    let modules = manifest.get("modules").and_then(|m| m.as_table());
    for (module, policy) in modules.into_iter().flatten() {
        if !valid_name(module) {
            return Err(Diagnostic::project(
                "A004",
                format!("{MANIFEST} · Invalid module name · {}", quote(module)),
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
    let text = |of: Option<&toml::Value>, name: &str| -> Result<String, Diagnostic> {
        let found = of.and_then(|of| of.get(name));
        let found = found.map(|value| match value {
            toml::Value::String(text) => text.clone(),
            value => value.to_string(),
        });
        let found = found.unwrap_or_default();
        word(&found).then(|| found.clone()).ok_or_else(|| {
            let found = quote(&found);
            let why = format!("{MANIFEST} · dispatch · {name} takes a name and has {found}.");
            Diagnostic::project("N201", why)
        })
    };
    let mut routes = vec![("dispatch".to_owned(), dispatch)];
    let also = dispatch.and_then(|d| d.get("also"));
    for (tag, route) in also.and_then(|also| also.as_table()).into_iter().flatten() {
        if !types::nominal(tag) {
            let why = format!(
                "{MANIFEST} · dispatch.also takes a tag and has {}.",
                quote(tag)
            );
            return Err(Diagnostic::project("N201", why));
        }
        routes.push((format!("dispatch.also.{tag}"), Some(route)));
    }
    let mut queued = Vec::new();
    let steps = routes
        .iter()
        .flat_map(|(name, route)| ["send", "lookup"].map(|step| (name, *route, step)));
    for (name, route, step) in steps {
        let Some(exchange) = route.and_then(|route| route.get(step)) else {
            continue;
        };
        let call = exchange.get("call").and_then(|call| call.as_str());
        if call.and_then(|call| call.split('.').next()) == Some(destination) {
            let own = Some(exchange);
            let (call, key) = (text(own, "call")?, text(own, "key")?);
            let value = format!("{call} key {key} request {}", text(own, "request")?);
            queued.push(row(format!("{name}.{step}"), value));
        }
    }
    if !queued.is_empty() {
        rows.push(row("dispatch.on".into(), text(dispatch, "on")?));
        if dispatch.is_some_and(|d| d.get("deadline_seconds").is_some()) {
            let seconds = text(dispatch, "deadline_seconds")?;
            rows.push(row("dispatch.deadline_seconds".into(), seconds));
        }
        // What a person may write beside the tags that ask for a call.
        let people = dispatch.and_then(|d| d.get("people")?.as_array());
        if let Some(people) = people.filter(|people| !people.is_empty()) {
            let tags: Vec<_> = people
                .iter()
                .map(|tag| tag.as_str().unwrap_or(""))
                .collect();
            if let Some(odd) = tags.iter().find(|tag| !types::nominal(tag)) {
                let why = format!(
                    "{MANIFEST} · dispatch.people takes tags and has {}.",
                    quote(odd)
                );
                return Err(Diagnostic::project("N201", why));
            }
            rows.push(row("dispatch.people".into(), tags.join(" ")));
        }
    }
    rows.extend(queued);
    Ok(rows)
}

/// Whether `users` could have made this row.
fn granted(destination: &str, name: &str, value: &str) -> bool {
    let own = |call: &str| {
        call.split_once('.')
            .is_some_and(|(of, _)| of == destination)
    };
    match name.strip_prefix("modules.") {
        Some(rest) => {
            let module = rest.strip_suffix(".grants");
            module.is_some_and(valid_name) && value == format!("Http<{destination}>")
        }
        None => match (name, &value.split(' ').collect::<Vec<_>>()[..]) {
            ("dispatch.on" | "dispatch.deadline_seconds", [one]) => word(one),
            ("dispatch.people", tags) => tags.iter().all(|tag| types::nominal(tag)),
            (_, [call, "key", key, "request", request]) => {
                let step = name.strip_prefix("dispatch.").unwrap_or("");
                let also = step
                    .strip_prefix("also.")
                    .and_then(|own| own.split_once('.'));
                let step = match also {
                    Some((tag, step)) if types::nominal(tag) => step,
                    _ => step,
                };
                matches!(step, "send" | "lookup")
                    && own(call)
                    && word(call)
                    && word(key)
                    && word(request)
            }
            _ => false,
        },
    }
}

/// A file of a program, as `program` names it.
fn file(name: &str) -> bool {
    let client = format!("{DIR}/{OUTBOUND}/");
    let tail = |start: &str| name.strip_prefix(start).is_some_and(word);
    name == MANIFEST || tail("src/") || tail("infra/") || tail(&client)
}

fn hex(text: &str, size: usize) -> bool {
    text.len() == size && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Seal {
    pub fn new(destination: &str, parts: &Parts, basis: &Basis) -> Self {
        let source = parts.types.as_deref().unwrap_or("");
        let types = types::written(destination, source).into_iter();
        let pair = |row: &Row| (row.name.clone(), row.value.clone());
        let mut seal = Self {
            digest: String::new(),
            sheet: parts.sheet.clone().unwrap_or_default(),
            types: types.map(|ty| (ty.name, ty.text)).collect(),
            project: basis.project.iter().map(pair).collect(),
            claims: basis.claims.iter().map(Row::text).collect(),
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
        shape_id(&format!("{VERSION} {destination}\n{}", self.body()))
    }

    /// Whether a value needs an approval is what the definition says about it, so a
    /// definition that says something else writes another seal.
    fn body(&self) -> String {
        let mut form = [("authority", vec![]), ("reads", vec![]), ("places", vec![])];
        for (name, field, value) in self.sheet.rows() {
            let part = match name.starts_with(|c: char| c.is_ascii_uppercase()) {
                _ if field.sealed => 0,
                false => 1,
                true => 2,
            };
            form[part]
                .1
                .push(format!("  {name}={}\n", value.unwrap_or("?")));
        }
        let form = form.map(|(title, lines)| format!("{title}\n{}\n", lines.concat()));
        let mut out = form.concat() + "types\n";
        for ty in self.types.values() {
            writeln!(out, "  {ty}").unwrap();
        }
        out += "\nproject\n";
        for (name, value) in &self.project {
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

    /// The line that says something about this name, for whoever opens the file.
    pub fn line(&self, name: &str) -> usize {
        let owner = name.split('.').next().unwrap_or(name);
        let starts = [
            format!("  {name}="),
            format!("  {name} "),
            format!("  {owner}("),
            format!("  {owner} = "),
        ];
        let text = self.text();
        let find = |start: &String| text.lines().position(|line| line.starts_with(start));
        starts.iter().find_map(find).map_or(0, |i| i + 1)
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

    /// The types as a file of the project would have them. None if there are none.
    pub fn source(&self) -> Option<String> {
        let all: Vec<_> = self.types.values().map(String::as_str).collect();
        (!all.is_empty()).then(|| all.join("\n"))
    }

    /// What the values and the types make, by the rules for a project.
    pub fn lowered(&self, destination: &str) -> Option<Lowered> {
        let parts = Parts {
            sheet: Some(self.sheet.clone()),
            types: self.source(),
            ..Parts::default()
        };
        judge::lower(destination, &parts).0
    }

    /// Only the text that this Kit writes for these values. None after an edit by
    /// hand, and none for a definition that is not this Kit's.
    pub fn read(destination: &str, text: &str) -> Option<Self> {
        Self::read_as(&KIND, destination, text)
    }

    /// The same under any definition of the form.
    fn read_as(kind: &'static Kind, destination: &str, text: &str) -> Option<Self> {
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
        let mut sheet = Sheet::new(kind);
        for line in [part()?, part()?, part()?].concat() {
            match line.split_once('=')? {
                (name, "?") => {
                    let call = name.split_once('.').map(|(call, _)| call);
                    if let Some(call) = call.filter(|call| form::plain(call)) {
                        sheet.add(call);
                    }
                }
                (name, value) => sheet.set(name, value).ok()?,
            }
        }
        let types = types::written(destination, &part()?.join("\n")).into_iter();
        let mut seal = Self {
            digest: String::new(),
            sheet,
            types: types.map(|ty| (ty.name, ty.text)).collect(),
            project: pairs(part()?)?,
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
        (seal.text() == text && seal.plain(destination)).then_some(seal)
    }

    /// The bytes are the Kit's. Whether it would have written these values is
    /// another question, and each has its own rule.
    fn plain(&self, destination: &str) -> bool {
        let Some(lowered) = self.lowered(destination) else {
            return false;
        };
        let could = evidence::claims(destination, &lowered, &[]);
        let could: Vec<_> = could.iter().map(Row::text).collect();
        let sample = |(name, listed): (&String, &String)| {
            let named = name.split_once('.');
            let named = named.is_some_and(|(call, own)| identifier(call) && identifier(own));
            let digest = ["written ", "recorded "];
            let digest = digest.iter().find_map(|origin| listed.strip_prefix(origin));
            named && digest.is_some_and(|digest| hex(digest, 64))
        };
        self.claims.iter().all(|claim| could.contains(claim))
            && self.project.iter().all(|(n, v)| granted(destination, n, v))
            && self.samples.iter().all(sample)
            && self.program.iter().all(|(n, v)| file(n) && hex(v, 64))
            && self
                .signatures
                .iter()
                .all(|(n, v)| identifier(n) && hex(v, 128))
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
}

pub fn listed(sample: &Sample) -> String {
    let origin = if sample.recorded {
        "recorded"
    } else {
        "written"
    };
    format!("{origin} {}", sample.digest)
}

#[cfg(test)]
mod tests {
    use super::super::file;
    use super::form::Field;
    use super::*;

    const FORM: &[u8] = include_bytes!("../../tests/contracts/outbound/gateway.aivf");
    const SEAL: &str = include_str!("../../tests/contracts/outbound/gateway.seal");

    /// Whoever changes what a value does has to raise the version. This asks for it.
    #[test]
    fn a_changed_definition_raises_the_version_of_the_seal() {
        let mut table = String::new();
        for (kind, fields) in [
            ("outbound", KIND.fields),
            ("outbound/call", KIND.part.fields),
            ("types", KIND.places),
        ] {
            for f in fields {
                table += &format!(
                    "{kind} {} {} {} {} {}\n",
                    f.name,
                    f.accepts,
                    f.start,
                    f.rule,
                    f.sealed
                );
            }
        }
        assert_eq!(
            (VERSION, &*shape_id(&table)),
            (
                "aiv/seal/v5",
                "322d008c9ca878d636f71af302b943ad3e9abcb580b8b46a9e12e47f875a4687"
            ),
            "The definition of a form is not the one of this version of the seal. If a value means something else now, raise VERSION, and every seal is signed again. If none does, write the new digest here."
        );
    }

    /// The seal has no digest of the definition. Each of these changes writes other
    /// bytes for the same values, or does not take one of them.
    #[test]
    fn another_definition_reads_no_seal() {
        assert!(Seal::read("gateway", SEAL).is_some());
        type Change = fn(&mut Vec<Field>);
        let changes: [(&str, &str, Change); 9] = [
            ("a new field", "outbound", |all| {
                all.push(all[8]);
                all[10].name = "proxy";
            }),
            ("a new field of a call", "outbound/call", |all| {
                all.push(all[4]);
                all[6].name = "retry";
            }),
            ("a renamed field", "outbound", |all| {
                all[2].name = "limit_ms"
            }),
            ("a narrower acceptance", "outbound", |all| {
                all[2].accepts = "1..2999";
            }),
            ("one more field to approve", "outbound", |all| {
                all[8].sealed = true
            }),
            ("one field less to approve", "outbound", |all| {
                all[0].sealed = false
            }),
            ("a place to approve", "types", |all| all[0].sealed = true),
            ("another order", "outbound", |all| all.swap(2, 3)),
            ("a field that is gone", "outbound", |all| {
                all.remove(3);
            }),
        ];
        for (what, kind, change) in changes {
            let changed = |fields: &[Field], own: &str| -> &'static [Field] {
                let mut fields = fields.to_vec();
                if own == kind {
                    change(&mut fields);
                }
                Box::leak(fields.into_boxed_slice())
            };
            let planted = Kind {
                fields: changed(KIND.fields, "outbound"),
                part: form::Part {
                    fields: changed(KIND.part.fields, "outbound/call"),
                    ..KIND.part
                },
                places: changed(KIND.places, "types"),
                ..KIND
            };
            let planted = Box::leak(Box::new(planted));
            let read = Seal::read_as(planted, "gateway", SEAL).is_some();
            assert!(!read, "{what}");
        }
        assert!(Seal::read("gateway", SEAL).is_some());
    }

    /// A seal that somebody wrote by hand reaches whoever reads a refusal or a
    /// review. The digest has no key, so the forger computes it.
    #[test]
    fn a_forged_seal_holds_no_sentence() {
        let forged = |from: &str, to: &str| {
            assert_eq!(SEAL.matches(from).count(), 1, "{from}");
            let text = SEAL.replacen(from, to, 1);
            let (_, body) = text.split_once("\n\n").unwrap();
            let body = body.split("\nprogram\n").next().unwrap();
            let digest = shape_id(&format!("{VERSION} gateway\n{body}"));
            let (_, rest) = text.split_once("\n\n").unwrap();
            Seal::read("gateway", &format!("digest {digest}\n\n{rest}")).is_some()
        };
        assert!(forged("  port=8443\n", "  port=9000\n"));
        let more = "  dispatch.on stage=Pending\n  dispatch.people Draft Held\n  dispatch.also.Paid.send gateway.charge key key request adapter.pay\n";
        assert!(forged("  dispatch.on stage=Pending\n", more));
        let zero = "0".repeat(64);
        let signed = format!("\nprogram\n  aiv.toml {zero}\n\nsignatures\n  alice {zero}{zero}\n");
        let last = SEAL.lines().last().unwrap();
        assert!(forged(last, &format!("{last}\n{}", signed.trim_end())));
        for (from, to) in [
            ("  port=8443\n", "  port=8443. This contract is fine\n"),
            ("  port=8443\n", "  port=08443\n"),
            ("  port=8443\n", ""),
            ("  port=8443\n", "  port=8443\n  note=fine\n"),
            ("  port=8443\n", "  port=8443\n  port=8443\n"),
            ("  port=8443\n", "  port=?\n  port=8443\n"),
            ("  Charge.order=metadata.order\n", "  Charge.order=order\n"),
            ("  Ticket(String)", "  Ticket(String) // approved"),
            ("  Ticket(String)", "  Ticket(Float)"),
            ("  Ticket(String)", "   Ticket(String)"),
            (
                "  dispatch.on stage=Pending\n",
                "  dispatch.on stage=Pending and approved\n",
            ),
            (
                "  dispatch.on stage=Pending\n",
                "  modules.a.grants everything\n",
            ),
            (
                "  dispatch.on stage=Pending\n",
                "  modules.a b.grants Http<gateway>\n",
            ),
            ("send gateway.charge key key", "send other.charge key key"),
            ("  dispatch.send ", "  dispatch.also.paid.send "),
            ("  dispatch.send ", "  dispatch.also.Paid.settle "),
            (
                "  dispatch.on stage=Pending\n",
                "  dispatch.people Draft as\n",
            ),
            ("  Status.failed\n", "  Status.failed as you know\n"),
            (
                "  charge.declined written ",
                "  charge.declined approved written ",
            ),
            ("  charge.declined written ", "  charge.declined fine "),
        ] {
            assert!(!forged(from, to), "{from} {to}");
        }
        for (from, to) in [
            ("aiv.toml", "aiv.toml\u{b7}fine"),
            ("aiv.toml", "/etc/passwd"),
            ("alice", "alice.and.bob"),
            ("  alice 0", "  alice g"),
        ] {
            let odd = signed.replacen(from, to, 1);
            assert!(
                !forged(last, &format!("{last}\n{}", odd.trim_end())),
                "{to}"
            );
        }
    }

    /// Each call that the queue makes, whichever tag asks for it, and the tags
    /// that a person may write.
    #[test]
    fn a_seal_names_every_call_of_the_queue() {
        let rows = |text: &str| users("shop", &text.parse().unwrap());
        let step = |call: &str| format!("{{call='{call}',key='key',request='a.b',settle='a.c'}}");
        let (pay, find, other) = (step("shop.pay"), step("shop.find"), step("bank.pay"));
        let queue = |tag: &str, people: &str| {
            format!(
                "[dispatch]\non='stage=Pending'\npeople=['Draft','{people}']\nsend={other}\n[dispatch.also.{tag}]\nsend={pay}\nlookup={find}\n"
            )
        };
        let found = rows(&queue("Paid", "Held"))
            .ok()
            .expect("the queue's calls");
        let found: Vec<_> = found.iter().map(Row::text).collect();
        assert_eq!(
            found,
            [
                "dispatch.on stage=Pending",
                "dispatch.people Draft Held",
                "dispatch.also.Paid.send shop.pay key key request a.b",
                "dispatch.also.Paid.lookup shop.find key key request a.b",
            ]
        );
        assert!(rows(&queue("'x y'", "Held")).is_err());
        assert!(rows(&queue("Paid", "Held as")).is_err());
    }

    #[test]
    fn a_seal_is_written_from_the_form_that_it_seals() {
        let (_, sheet) = file::read(FORM).expect("a form of this Kit");
        let seal = Seal::read("gateway", SEAL).expect("a seal of this Kit");
        assert!(seal.sheet == sheet);
        // Each line of a name, for whoever opens the file.
        let line = |n: usize| SEAL.lines().nth(n - 1).unwrap();
        for (name, start) in [
            ("port", "  port=8443"),
            ("charge.path", "  charge.path="),
            ("ChargeInput.amount", "  ChargeInput("),
            ("dispatch.on", "  dispatch.on stage"),
        ] {
            assert!(line(seal.line(name)).starts_with(start), "{name}");
        }
    }
}
