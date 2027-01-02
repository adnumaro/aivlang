//! One approval for every form that is not of a service outside: who reads a record,
//! what a program offers, and what a module may do. Each value that somebody has to
//! approve stands in `contracts/project.seal` as text, so a review of the repository
//! shows it. The seal is about the contracts and not about the program, so a change
//! in src/ needs no new signature, unless the program then tells somebody something else
//! (learns.rs). An environment without a trust file asks for none.
use super::{
    hold, say,
    store::{last, remember},
    trust::{self, BOTH, Key, Role, Trust},
};
use crate::{Diagnostic, about, runtime::shape_id};
use aiv_transition::{
    form::{self, ACCESS, LEARNS, OUTBOUND, lower::Forms, store},
    show::{self, Message, Name},
    shown,
};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

pub const FILE: &str = "contracts/project.seal";

/// Which forms there are and what they grant, a line for each value.
#[derive(Default)]
pub(super) struct Approval {
    rows: Vec<String>,
    /// The declarations beside the forms, each with the form in front.
    types: Vec<String>,
    /// What an erasure takes and leaves, field by field. A new field of a record is a new line.
    leaves: Vec<String>,
}

impl Approval {
    /// A line for each form, because a form does something by being there: it opens an
    /// address, or it keeps everybody but the owner out. Then only what differs from the
    /// value that grants nothing. A new field of the Kit starts with that value, so it
    /// takes no approval away. One that says what it grants has its line from the start, if
    /// the program has people. The Kit writes who learns something, and there each line
    /// says all of it.
    pub(super) fn of(forms: &Forms, leaves: Vec<String>) -> Result<Self, Diagnostic> {
        let mut rows = Vec::new();
        for (whole, sheet) in forms.iter() {
            rows.extend((*sheet.kind() != LEARNS).then(|| whole.to_owned()));
            for (name, field, value) in sheet.rows() {
                let value = value.unwrap_or("?");
                if field.sealed && (value != field.start || field.says.is_some() && forms.roles()) {
                    rows.push(format!("{whole} {name}={value}"));
                }
            }
        }
        let types = forms.declared()?.into_iter();
        rows.sort();
        Ok(Self {
            rows,
            types: types.map(|(whole, own)| format!("{whole} {own}")).collect(),
            leaves,
        })
    }

    /// The same for a project as it lies there, which nobody has checked.
    fn here(root: &Path, forms: &Forms) -> Result<Self, Diagnostic> {
        Self::of(forms, about::leaves(root, forms)?)
    }

    fn body(&self) -> String {
        let part = |name: &str, rows: &[String]| {
            let rows: String = rows.iter().map(|row| format!("  {row}\n")).collect();
            format!("\n{name}\n{rows}")
        };
        let leaves = if self.leaves.is_empty() { String::new() } else { part("erasure", &self.leaves) };
        part("approved", &self.rows) + &part("types", &self.types) + &leaves
    }

    fn digest(&self) -> String {
        shape_id(&format!("aiv/project-seal/v1\n{}", self.body()))
    }

    fn text(&self) -> String {
        format!("digest {}\n{}", self.digest(), self.body())
    }

    /// Only a text that this Kit writes for values that a form can have. After an edit by
    /// hand it is none, and no line of it can hold a sentence.
    fn read(text: &str) -> Option<Self> {
        let parts = text.split("\n\n").skip(1).map(|part| {
            let (name, lines) = part.split_once('\n').unwrap_or((part, ""));
            let lines = lines.lines().map(|line| line.strip_prefix("  ").map(str::to_owned));
            Some((name, lines.collect::<Option<Vec<_>>>()?))
        });
        let mut parts = parts.collect::<Option<BTreeMap<_, _>>>()?;
        let (rows, types) = (parts.remove("approved")?, parts.remove("types")?);
        let leaves = parts.remove("erasure").unwrap_or_default();
        let own = Self { rows, types, leaves };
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
        ordered(&self.rows)
            && ordered(&self.types)
            && ordered(&self.leaves)
            && self.leaves.iter().all(|line| about::is_line(line))
            && self.rows.iter().all(row)
            && self.types.iter().all(declared)
    }

    /// The lines that one of the two has and the other has not, with what the Kit says about one.
    pub(super) fn changes(&self, before: &Self) -> Vec<String> {
        let all = |of: &Self| of.rows.iter().chain(&of.types).chain(&of.leaves).cloned().collect::<BTreeSet<_>>();
        let (now, old) = (all(self), all(before));
        let mut lines: Vec<_> = old.difference(&now).map(|row| (row.clone(), '-')).collect();
        lines.extend(now.difference(&old).map(|row| (row.clone(), '+')));
        lines.sort();
        let said = |row: &str| {
            let (whole, value) = row.split_once(' ')?;
            let (name, value) = value.split_once('=')?;
            Some(format!(" ({})", form::find(whole)?.0.about(name)?.says?(value)))
        };
        lines.into_iter().map(|(row, sign)| format!("  {sign} {row}{}", said(&row).unwrap_or_default())).collect()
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
    leaves: &[String],
    trust: Option<&Trust>,
) -> Result<Option<Result<Vec<String>, Diagnostic>>, Diagnostic> {
    let now = Approval::of(forms, leaves.to_vec())?;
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
        if changes.iter().any(|line| line[4..].starts_with("learns/")) {
            lines.push("The Kit writes learns/ from the program. To undo such a line, change what the program tells and run aivk walk.".into());
        }
        lines.push(shown!["Undo what you did not mean. ", sign]);
        return Ok(Some(Err(Diagnostic::project("U006", Message::lines(&lines)))));
    }
    let signatures = trust::signatures(root, FILE)?;
    let (by, lacks) = trust.approvers(FILE, &trust.contracts(&old.digest()), &signatures)?;
    if by.len() < trust.approvals {
        let why = format!(
            "{FILE} · {} of {} approvals of a key that this environment trusts. {lacks}{sign}",
            by.len(),
            trust.approvals
        );
        return Ok(Some(Err(Diagnostic::project("U011", why))));
    }
    Ok(Some(Ok(by)))
}

/// What a review shows of these forms, a text for each line.
#[cfg(feature = "server")]
pub fn lines(forms: &Forms, leaves: &[String]) -> Result<Vec<String>, Diagnostic> {
    let own = Approval::of(forms, leaves.to_vec())?;
    Ok([own.rows, own.types, own.leaves].concat())
}

/// The lines that changed between two of them, as a review says it.
#[cfg(feature = "server")]
pub fn between(before: &[String], now: &[String]) -> Vec<String> {
    let own = |lines: &[String]| Approval { rows: lines.to_vec(), ..Approval::default() };
    own(now).changes(&own(before))
}

/// The fields of each kind of record that everybody reads by these lines. The name of every other value of a
/// form of access has a dot.
#[cfg(feature = "server")]
pub fn public(lines: &[String]) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut all = BTreeMap::<_, BTreeSet<_>>::new();
    for line in lines {
        if let Some((kind, row)) = line.strip_prefix("access/").and_then(|line| line.split_once(' '))
            && let Some(field) = row.strip_suffix("=public").filter(|field| !field.contains('.'))
        {
            all.entry(kind).or_default().insert(field);
        }
    }
    all
}

/// The kinds of record that everybody can list by these lines. They read a part of it, and the form of its
/// address has a list. That form names its kind if there is more than one.
#[cfg(feature = "server")]
pub fn open_lists(lines: &[String]) -> BTreeSet<&str> {
    let open = public(lines);
    let of = |form: &str| {
        let named = lines.iter().find_map(|line| line.strip_prefix(form)?.strip_prefix(" record="));
        let kind = named.or_else(|| open.keys().next().copied())?;
        open.contains_key(kind).then_some(kind)
    };
    lines.iter().filter(|line| line.starts_with("web/")).filter_map(|line| of(line.strip_suffix(" list=true")?)).collect()
}

/// The seal of the forms as they are now, without a signature. None if the one that lies
/// there is of the same forms.
pub fn unsigned(root: &Path) -> Result<Option<String>, Diagnostic> {
    let now = Approval::here(root, &Forms::read(root)?)?;
    let same = sealed(root).ok().flatten().is_some_and(|old| old.digest() == now.digest());
    Ok((!same).then(|| now.text()))
}

/// Whether a form says who reads a field, so that somebody can learn one all the same.
fn guards(forms: &Forms) -> bool {
    forms.iter().any(|(whole, _)| form::find(whole).is_some_and(|(kind, _)| *kind == ACCESS))
}

/// Look at the program before anybody reads its contracts, so that they say who learns what in it.
/// No author has to run the walk for that. The answer is what the review says about it.
fn looked(root: &Path) -> Option<String> {
    let app = crate::project::load(root).and_then(|mut sources| crate::project::check(root, &mut sources));
    #[cfg(feature = "server")]
    let lines = app.map(|app| {
        let (_, lines, findings) = crate::judge::walk::kept(root, app);
        findings.line().into_iter().for_each(show::warn);
        lines
    });
    #[cfg(not(feature = "server"))]
    let lines = app.and_then(|_| Err::<Vec<String>, _>(crate::server_required()));
    // The text of a refusal can quote a source file. The code is enough here.
    let lines = lines.unwrap_or_else(|why| vec![unseen(&format!("it ended with {}. See aivk check", why.code))]);
    // The lines of the form stand among those of the others.
    lines.into_iter().next()
}

/// The one line for whoever sends a program out or signs it, if the Kit could not look at it.
pub fn unseen(why: &str) -> String {
    format!("Nobody has looked at all of what this program tells somebody about a field that they may not read, because {why}. contracts/learns/ stays as it is.")
}

const COVERS: &str = "Decide from this text. An approval covers what these lines grant and nothing of src/, so another program under the same contracts needs no new one. It does not cover the Kit, a credential, the database, or how long it holds: an older approval stays valid.";
const LEARNED: &str = "A line of learns/ says who learns a field that they may not read, or with the words after an erasure which field keeps a copy when the person is erased whom the first one is about. The Kit writes it from what the program does, so a program that tells somebody something else needs a new approval. The Kit does not see everything: if there is no such line, that proves nothing.";

/// Write what the forms grant, or review and sign it with a key.
pub fn seal(root: &Path, key: Option<&Path>, expect: Option<&str>) -> Result<(), Diagnostic> {
    let signer = key.map(|key| {
        let trust = Trust::here(root)?;
        let trust = trust.ok_or_else(|| trust::wrong("This environment trusts no key. Nothing was signed."))?;
        Ok::<_, Diagnostic>((key, Key::read(root, key)?, trust))
    });
    let signer = signer.transpose()?;
    let looked = match (&signer, expect) {
        (Some(_), None) if guards(&Forms::read(root)?) => looked(root),
        _ => None,
    };
    // Two approvers can sign at the same time, and each adds a signature.
    let held = hold(root)?;
    let forms = Forms::read(root)?;
    let new = Approval::here(root, &forms)?;
    let old = sealed(root).ok().flatten();
    let digest = new.digest();
    let Some((key, holder, trust)) = signer else {
        held.seal(FILE, &new.text())?;
        match &old {
            Some(old) if old.digest() == digest => say(format!("Unchanged {FILE} · {digest}")),
            _ => say(format!("Sealed {FILE} · {digest} · Nobody has approved it.")),
        }
        new.changes(&old.unwrap_or_default()).into_iter().for_each(say);
        return Ok(());
    };
    let message = trust.contracts(&digest);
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
            trust.admit(Role::Approver, &holder)?;
            let last = last(&kept).and_then(|(text, by)| Some((Approval::read(&text)?, by)));
            let last = match last {
                Some((last, by)) => {
                    let text = trust.contracts(&last.digest());
                    let own = trust.verify(Role::Approver, &[(&holder.name, &text, &by)])?;
                    (own == [BOTH]).then_some(last)
                }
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
            lines.extend(looked);
            let count = lines.len() + 1;
            lines.into_iter().for_each(say);
            say(format!(
                "The review has {count} lines above this one. If you see fewer, your view is cut: write it to a file and read all of it."
            ));
            say(COVERS);
            if guards(&forms) {
                say(LEARNED);
            }
            show::whole(shown![
                "Nothing is signed. To approve exactly this, add --expect ",
                Name(&statement)
            ]);
            return Ok(());
        }
    }
    let old = trust::signatures(root, FILE)?.remove(&holder.name).unwrap_or_default();
    let signature = trust.sign(Role::Approver, &holder, &message, &old)?;
    remember(&kept, &new.text(), &signature)?;
    held.seal(FILE, &new.text())?;
    held.put(&trust::sig(FILE, &holder.name), signature)?;
    say(format!("Signed {FILE} · {}", trust.approver(&holder.name)));
    Ok(())
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::{open_lists, public};

    /// A field can be called `public` itself, and then another value of the form can name it.
    #[test]
    fn everybody_reads_a_field_only_if_its_own_line_says_so() {
        let lines = ["access/note", "access/post", "access/post name.field=public", "access/post public=member", "access/post title=public", "web/posts list=public"];
        let all = public(&lines.map(str::to_owned)).into_iter().map(|(kind, fields)| (kind.to_owned(), fields.len())).collect::<Vec<_>>();
        assert_eq!(all, [("post".to_owned(), 1)]);
    }

    /// Without a list somebody has to know the key of a record. A service with one kind names it nowhere.
    #[test]
    fn everybody_lists_a_kind_only_if_they_read_a_part_of_it() {
        let all = |lines: &[&str]| open_lists(&lines.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>()).into_iter().map(str::to_owned).collect::<Vec<_>>();
        let one = ["access/task", "access/task title=public", "web/tasks"];
        assert_eq!(all(&one), [""; 0]);
        assert_eq!(all(&[&one[..], &["web/tasks list=true"]].concat()), ["task"]);
        let many = ["access/note text=member", "access/post title=public", "access/shop name=public", "web/note list=true", "web/note record=note", "web/notes list=true", "web/notes record=post", "web/shops record=shop"];
        assert_eq!(all(&many), ["post"]);
    }
}
