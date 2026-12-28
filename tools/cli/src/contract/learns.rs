//! Who learns a field that the form of access keeps from them. The program tells them, so no author
//! fills this form: the Kit writes it from what the comparison of two stores has seen. Then a change
//! of the program that tells somebody more goes the way of every change of who reads what. It needs
//! a signature or `aivk grants`.
use super::{FORM, Sheet, approve::Approval, file, form::{self, BIT, LEARNS, lower::Forms}, hold, own};
use crate::Diagnostic;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

/// Under each kind of record the field with what hands it on, as notes.act.Change, and there
/// everybody who learns it, with whether that is the value and more than one yes or no.
pub type Learned = BTreeMap<String, BTreeMap<String, BTreeMap<String, bool>>>;

const CHANGED: &str = "contracts/learns/ has changed, because the program tells somebody something else than it said. Whoever signs the contracts or runs aivk grants decides about it.";

fn sheet(ways: &BTreeMap<String, BTreeMap<String, bool>>) -> Result<Sheet, Diagnostic> {
    let mut sheet = Sheet::new(&LEARNS);
    for (way, all) in ways {
        let one = |(who, whole): (&String, &bool)| {
            // The name of a site can come from data. Then no contract can have it.
            let who = if LEARNS.judge(way, who).is_ok() { who } else { "another site" };
            format!("{who}{}", if *whole { "" } else { BIT })
        };
        let all: Vec<_> = all.iter().map(one).collect::<BTreeSet<_>>().into_iter().collect();
        let why = |why: form::Problem| Diagnostic::project("N105", format!("{} · {} The Kit is at fault. Report it.", why.field, why.why));
        sheet.set(way, &all.join(", ")).map_err(why)?;
    }
    Ok(sheet)
}

/// Write these forms and take out what is no longer so. If one is another now, the answer says so,
/// and then each line that came or went, as a review shows it.
pub fn learns(root: &Path, learned: &Learned) -> Result<Vec<String>, Diagnostic> {
    let held = hold(root)?;
    let before = Forms::read(root)?;
    let mut now = before.clone();
    // Every one first, so that a fault leaves all of them as they are.
    let sheets = learned.iter().map(|(name, ways)| Ok((name, sheet(ways)?)));
    let sheets: Vec<_> = sheets.collect::<Result<_, Diagnostic>>()?;
    let old = form::store::names(root, &LEARNS)?.into_iter().map(|(name, _)| name);
    for name in old.filter(|name| !learned.contains_key(name)) {
        fs::remove_file(own(root, &LEARNS.place(&name, FORM))?)?;
        now = now.with(&format!("learns/{name}"), None);
    }
    for (name, sheet) in sheets {
        let whole = format!("learns/{name}");
        if before.iter().all(|(own, old)| own != whole || *old != sheet) {
            held.put(&LEARNS.place(name, FORM), file::write(name, &sheet))?;
            now = now.with(&whole, Some(sheet));
        }
    }
    // What an erasure leaves is the same before and after.
    let of = |forms: &Forms| Approval::of(forms, Vec::new());
    let rows = of(&now)?.changes(&of(&before)?);
    let said = (!rows.is_empty()).then(|| CHANGED.to_owned());
    Ok(said.into_iter().chain(rows).collect())
}
