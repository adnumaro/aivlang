//! One approval for every form that is not of a service outside: who reads a record,
//! what a program offers, and what a module may do. Each value that somebody has to
//! approve stands in `contracts/project.seal` as text, so a review of the repository
//! shows it. The seal is about the contracts and not about the program, so a change
//! in src/ needs no new signature. An environment without a trust file asks for none.
use super::{
    hold, say,
    seal::hex,
    trust::{self, Key, Role, Trust},
};
use crate::{Diagnostic, infra::identifier, runtime::shape_id};
use aiv_transition::{
    form::{self, ACCESS, OUTBOUND, lower::Forms, store},
    show::{self, Message, Name},
    shown,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub const FILE: &str = "contracts/project.seal";

/// Which forms there are, what they grant, a line for each value, and who signed for it.
#[derive(Default)]
struct Approval {
    rows: Vec<String>,
    /// The declarations beside the forms, each with the form in front.
    types: Vec<String>,
    signatures: BTreeMap<String, String>,
}

impl Approval {
    /// A line for each form, because a form does something by being there: it opens an
    /// address, or it keeps everybody but the owner out. Then only what differs from the
    /// value that grants nothing. A new field of the Kit starts with that value, so it
    /// takes no approval away.
    fn of(forms: &Forms) -> Result<Self, Diagnostic> {
        let mut rows = Vec::new();
        for (whole, sheet) in forms.iter() {
            rows.push(whole.to_owned());
            for (name, field, value) in sheet.rows() {
                let value = value.unwrap_or("?");
                if field.sealed && value != field.start {
                    rows.push(format!("{whole} {name}={value}"));
                }
            }
        }
        let types = forms.declared()?.into_iter();
        rows.sort();
        Ok(Self {
            rows,
            types: types.map(|(whole, own)| format!("{whole} {own}")).collect(),
            signatures: BTreeMap::new(),
        })
    }

    fn body(&self) -> String {
        let part = |name: &str, rows: &[String]| {
            let rows: String = rows.iter().map(|row| format!("  {row}\n")).collect();
            format!("\n{name}\n{rows}")
        };
        part("approved", &self.rows) + &part("types", &self.types)
    }

    fn digest(&self) -> String {
        shape_id(&format!("aiv/project-seal/v1\n{}", self.body()))
    }

    fn text(&self) -> String {
        let signed = self.signatures.iter();
        let signed: String = signed.map(|(name, by)| format!("  {name} {by}\n")).collect();
        format!("digest {}\n{}\nsignatures\n{signed}", self.digest(), self.body())
    }

    /// Only a text that this Kit writes for values that a form can have. After an edit by
    /// hand it is none, and no line of it can hold a sentence.
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split("\n\n").skip(1).map(|part| {
            let lines = part.lines().skip(1).map(|line| line.strip_prefix("  "));
            lines.map(|line| line.map(str::to_owned)).collect::<Option<Vec<_>>>()
        });
        let mut part = || parts.next()?;
        let (rows, types) = (part()?, part()?);
        let signed = part()?.into_iter().map(|line| {
            let (name, by) = line.split_once(' ')?;
            Some((name.to_owned(), by.to_owned()))
        });
        let own = Self {
            rows,
            types,
            signatures: signed.collect::<Option<_>>()?,
        };
        (own.text() == text && own.plain()).then_some(own)
    }

    /// The digest has no key, so whoever writes the project can compute it for any line.
    fn plain(&self) -> bool {
        let row = |row: &String| {
            let (whole, value) = row.split_once(' ').unwrap_or((row, ""));
            let Some((kind, _)) = form::find(whole).filter(|(kind, _)| **kind != OUTBOUND) else {
                return false;
            };
            if whole == row {
                return true;
            }
            value.split_once('=').is_some_and(|(name, value)| {
                let sealed = kind.about(name).is_some_and(|field| field.sealed);
                let same = || kind.judge(name, value).is_ok_and(|same| same == value);
                sealed && (value == "?" || same())
            })
        };
        let declared = |row: &String| {
            row.split_once(' ').is_some_and(|(whole, own)| {
                let one = Forms::default().beside(whole, own);
                form::find(whole).is_some() && one.declared().is_ok_and(|all| all == [(whole, own.to_owned())])
            })
        };
        let ordered = |rows: &[String]| rows.is_sorted_by(|a, b| a < b);
        let signed = |(name, by): (&String, &String)| identifier(name) && hex(by, 128);
        ordered(&self.rows)
            && ordered(&self.types)
            && self.rows.iter().all(row)
            && self.types.iter().all(declared)
            && self.signatures.iter().all(signed)
    }

    /// The lines that one of the two has and the other has not.
    fn changes(&self, before: &Self) -> Vec<String> {
        let all = |of: &Self| of.rows.iter().chain(&of.types).cloned().collect::<BTreeSet<_>>();
        let (now, old) = (all(self), all(before));
        let mut lines: Vec<_> = old.difference(&now).map(|row| (row.clone(), '-')).collect();
        lines.extend(now.difference(&old).map(|row| (row.clone(), '+')));
        lines.sort();
        lines.into_iter().map(|(row, sign)| format!("  {sign} {row}")).collect()
    }

    /// The signatures of listed approvers that hold for these lines.
    fn holding(&self, trust: &Trust) -> Result<Vec<String>, Diagnostic> {
        let message = trust.contracts(&self.digest());
        let signed: Vec<_> = self
            .signatures
            .iter()
            .map(|(name, by)| (name.clone(), message.clone(), by.clone()))
            .collect();
        let good = trust.verify(Role::Approver, &signed)?;
        let good = signed.iter().zip(good).filter(|(_, good)| *good);
        Ok(good.map(|((name, ..), _)| trust.approver(name)).collect())
    }
}

/// What the seal of the project says, if there is one that the Kit wrote.
fn sealed(root: &Path) -> Result<Option<Approval>, Diagnostic> {
    let Some(text) = store::text(root, FILE)? else {
        return Ok(None);
    };
    let why = format!("{FILE} · This is no seal that this Kit writes. Take it back from git, or an operator seals it again.");
    let own = Approval::read(&text).ok_or_else(|| Diagnostic::project("U000", why))?;
    Ok(Some(own))
}

/// Who approved the forms of a project here, or why nobody did. None if nothing asks
/// for it: no trust file, or no form.
pub fn judge(
    root: &Path,
    forms: &Forms,
    trust: Option<&Trust>,
) -> Result<Option<Result<Vec<String>, Diagnostic>>, Diagnostic> {
    let now = Approval::of(forms)?;
    let Some(trust) = trust.filter(|_| !(now.rows.is_empty() && now.types.is_empty())) else {
        return Ok(None);
    };
    let sign = "An operator reviews the forms with aivk contract seal --key FILE.";
    let old = match sealed(root) {
        Ok(Some(old)) => old,
        Ok(None) => {
            let why = format!("{FILE} · Nobody has approved the forms of this project. {sign}");
            return Ok(Some(Err(Diagnostic::project("U011", why))));
        }
        Err(why) => return Ok(Some(Err(why))),
    };
    // The signature is of the whole text, so the whole text has to be the same.
    if now.digest() != old.digest() {
        let changes = now.changes(&old);
        const SHOWN: usize = 12;
        let mut lines = vec![shown![FILE, " · The forms are not as they were approved:"]];
        lines.extend(changes.iter().take(SHOWN).map(|line| Name(line.trim_start()).into()));
        if changes.len() > SHOWN {
            lines.push(shown!["and ", changes.len() - SHOWN, " more"]);
        }
        lines.push(shown!["Undo what you did not mean. ", sign]);
        return Ok(Some(Err(Diagnostic::project("U006", Message::lines(&lines)))));
    }
    let by = old.holding(trust)?;
    if by.len() < trust.approvals {
        let why = format!(
            "{FILE} · {} of {} approvals of a key that this environment trusts. {sign}",
            by.len(),
            trust.approvals
        );
        return Ok(Some(Err(Diagnostic::project("U011", why))));
    }
    Ok(Some(Ok(by)))
}

/// The seal of the forms as they are now, without a signature. None if the one that lies
/// there is of the same forms.
pub fn unsigned(root: &Path) -> Result<Option<String>, Diagnostic> {
    let now = Approval::of(&Forms::read(root)?)?;
    let same = sealed(root).ok().flatten().is_some_and(|old| old.digest() == now.digest());
    Ok((!same).then(|| now.text()))
}

/// What the program tells somebody today who may not read it. Whoever says who reads a field wants
/// to know that, and no author has to run the walk for it. It is no part of the approval.
fn today(root: &Path, forms: &Forms) -> Vec<String> {
    if !forms.iter().any(|(whole, _)| form::find(whole).is_some_and(|(kind, _)| *kind == ACCESS)) {
        return Vec::new();
    }
    #[cfg(feature = "server")]
    let told = crate::project::load(root)
        .and_then(|mut sources| crate::project::check(root, &mut sources))
        .and_then(crate::judge::walk::sentences);
    #[cfg(not(feature = "server"))]
    let told = crate::project::load(root).and_then(|_| Err::<Vec<String>, _>(crate::server_required()));
    let told = match told {
        Ok(told) => told,
        // Its text can quote a source file. The code is enough here.
        Err(why) => return vec![format!("Nobody has looked at what this program tells somebody about a field that they may not read · {} · See aivk walk.", why.code)],
    };
    let mut lines = vec!["What this program does today. No approval covers it, and another program under the same contracts can do more:".to_owned()];
    if told.is_empty() {
        lines.push("  aivk walk has found nobody who learns a field that they may not read. That proves nothing.".into());
    }
    lines.extend(told.iter().map(|text| format!("  {text}")));
    lines
}

const COVERS: &str = "Decide from this text. An approval covers what these lines grant and nothing of src/, so another program under the same contracts needs no new one. It does not cover the Kit, a credential, the database, or how long it holds: an older approval stays valid.";

/// Write what the forms grant, or review and sign it with a key.
pub fn seal(root: &Path, key: Option<&Path>, expect: Option<&str>) -> Result<(), Diagnostic> {
    // Two approvers can sign at the same time, and each adds a signature.
    let held = hold(root)?;
    let forms = Forms::read(root)?;
    let mut new = Approval::of(&forms)?;
    let old = sealed(root).ok().flatten();
    // An approval is of one text. Another text loses it.
    if let Some(old) = old.as_ref().filter(|old| old.digest() == new.digest()) {
        new.signatures = old.signatures.clone();
    }
    let digest = new.digest();
    let Some(key) = key else {
        held.put(FILE, new.text())?;
        match &old {
            Some(old) if old.digest() == digest => say(format!("Unchanged {FILE} · {digest}")),
            _ => say(format!("Sealed {FILE} · {digest} · Nobody has approved it.")),
        }
        new.changes(&old.unwrap_or_default()).into_iter().for_each(say);
        return Ok(());
    };
    let trust = Trust::here(root)?
        .ok_or_else(|| trust::wrong("This environment trusts no key. Nothing was signed."))?;
    let holder = Key::read(root, key)?;
    let message = trust.contracts(&digest);
    let signature = trust.sign(Role::Approver, &holder, &message)?;
    let statement = shape_id(&message);
    // What this key signed last lies beside it, where no author can write.
    let kept = trust.memory(key, "project");
    match expect {
        Some(expect) if expect == statement => {}
        Some(_) => {
            return Err(trust::moved(
                "This is not what you reviewed. Nothing was signed. Review it again.",
            ));
        }
        None => {
            let last = fs::read_to_string(&kept).ok().and_then(|text| Approval::read(&text));
            let own = |last: &Approval| Ok::<_, Diagnostic>(last.holding(&trust)?.contains(&trust.approver(&holder.name)));
            let last = match last {
                Some(last) => own(&last)?.then_some(last),
                None => None,
            };
            say(match last {
                Some(_) => "Review · every form but those of outside services · changes since your last approval",
                None => "Review · every form but those of outside services · your first approval, so all of it",
            });
            let mut lines = new.changes(&last.unwrap_or_default());
            if lines.is_empty() {
                lines.push("  none".into());
            }
            lines.extend(today(root, &forms));
            let count = lines.len() + 1;
            lines.into_iter().for_each(say);
            say(format!(
                "The review has {count} lines above this one. If you see fewer, your view is cut: write it to a file and read all of it."
            ));
            say(COVERS);
            show::whole(shown![
                "Nothing is signed. To approve exactly this, add --expect ",
                Name(&statement)
            ]);
            return Ok(());
        }
    }
    new.signatures.insert(holder.name.clone(), signature);
    fs::write(&kept, new.text())?;
    held.put(FILE, new.text())?;
    say(format!("Signed {FILE} · {}", trust.approver(&holder.name)));
    Ok(())
}
