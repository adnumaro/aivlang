//! A program whose correction the Kit knows for certain is accepted. The correction is
//! applied in memory and the project is checked again, so whatever runs is the corrected
//! text and `aivk build` leaves exactly that text in the files. A refusal says that its
//! correction is certain with `Diagnostic::known`, or with `Diagnostic::likely` if only the
//! rest of the program shows that the Kit read it well. Every other refusal stays.
use super::{
    Checked, broken_promise, changes, check_rules, clauses, decided, mechanical, moved, rows,
    settle, shared, told,
};
use crate::{
    Diagnostic, contract,
    effects::Unnamed,
    operation::Sources,
    position,
    repair::{self, Edit, Known, Why},
};
use aiv_core::build::Target;
use aiv_transition::{
    show::{self, Name, Shown},
    shown,
};
use std::{ops::Range, path::Path};

// For each module. A round corrects every place that one pass refuses, so this bounds how
// often corrections uncover others and not how many places need one.
const ROUNDS: usize = 64;

/// What the Kit corrected in the sources of a project.
#[derive(Clone, Default)]
pub struct Corrections {
    /// The sources as they are in the files.
    written: Sources,
    /// The sources that the Kit checked.
    pub(crate) text: Sources,
    /// In the order in which they were applied.
    edits: Vec<Edit>,
    /// Each module and private function whose effects the Kit wrote in the header.
    headers: Vec<(String, String)>,
    /// The elements of a page that stay inside another one, because a row of their own could
    /// change what the program does.
    nested: Vec<(String, usize)>,
    /// What the headers did not name before that.
    pub(crate) unnamed: Unnamed,
}

type Likely = (String, usize, Option<String>);

/// The check of a project by these rules. A refusal shows every other fault too.
pub(super) fn check(
    config: &str,
    sources: &mut Sources,
    target: Target,
    rules: fn(&str, &mut Sources, Target) -> Result<Checked, Diagnostic>,
) -> Result<Checked, Diagnostic> {
    accept(config, sources, target, |next| rules(config, next, target))
        .map_err(|(done, error)| done.on_disk(settle(config, &done, target, error)))
}

/// What the Kit corrects in a project, also if a refusal stays.
pub(super) fn of(config: &str, sources: &Sources) -> Corrections {
    let rules = |next: &mut Sources| check_rules(config, next, Target::Erlang);
    match accept(config, &mut sources.clone(), Target::Erlang, rules) {
        Ok(app) => app.corrections,
        Err((done, _)) => done,
    }
}

/// Check, correct and check again. A failure comes with the text that it belongs to.
fn accept(
    config: &str,
    sources: &mut Sources,
    target: Target,
    rules: impl Fn(&mut Sources) -> Result<Checked, Diagnostic>,
) -> Result<Checked, (Corrections, Diagnostic)> {
    let checked = match rounds(config, sources, target, &rules, true) {
        // A likely correction left its row wrong, so its author decides.
        Err(None) => rounds(config, sources, target, &rules, false),
        checked => checked,
    };
    super::forget_cut();
    checked.map_err(|failed| failed.expect("only a likely correction can be in doubt"))
}

/// A program that was right with its corrections, and its sources after them.
type Right = (Corrections, Sources, Checked);

/// Nothing if a likely correction is in doubt. Without `trust` those are refusals.
fn rounds(
    config: &str,
    sources: &mut Sources,
    target: Target,
    rules: impl Fn(&mut Sources) -> Result<Checked, Diagnostic>,
    trust: bool,
) -> Result<Checked, Option<(Corrections, Diagnostic)>> {
    let mut right = None;
    let checked = every_round(config, sources, target, rules, trust, &mut right);
    match (checked, right) {
        // The program was right before its nested parts had rows, so they stay where they were.
        (Err(_), Some((corrections, text, app))) => {
            *sources = text;
            Ok(Checked { corrections, ..app })
        }
        (checked, _) => checked,
    }
}

fn every_round(
    config: &str,
    sources: &mut Sources,
    target: Target,
    rules: impl Fn(&mut Sources) -> Result<Checked, Diagnostic>,
    trust: bool,
    right: &mut Option<Right>,
) -> Result<Checked, Option<(Corrections, Diagnostic)>> {
    let written = Corrections {
        written: sources.clone(),
        text: sources.clone(),
        ..Corrections::default()
    };
    let mut done = written.clone();
    let mut first = None;
    let mut last = None;
    // The place of each likely correction, and what it replaced if it states a type.
    let mut likely: Vec<Likely> = Vec::new();
    for _ in 0..=ROUNDS * done.text.len() {
        let mut next = done.text.clone();
        let error = match rules(&mut next) {
            // The author expects another result than the corrected program has.
            Ok(app) if done.any() && !broken_promise(&done.written, &app).is_empty() => {
                if trust {
                    return Err(None);
                }
                break;
            }
            // Nothing depends on a private header, so the next check has none left.
            Ok(app) if !app.headers.is_empty() => {
                done.unnamed = app.unnamed;
                for (name, edit) in app.headers {
                    done.headers.push((edit.module.clone(), name));
                    done.apply(edit);
                }
                continue;
            }
            // The program is right, and a row for a part of a page does not change what it does.
            Ok(mut app) if !app.named.is_empty() => {
                let named = std::mem::take(&mut app.named);
                let mut kept = done.clone();
                let places = named.iter().map(|edit| (edit.module.clone(), edit.start));
                kept.nested = places.chain(app.nested.clone()).collect();
                *right = Some((kept, next, app));
                named.into_iter().for_each(|edit| done.apply(edit));
                continue;
            }
            Ok(app) => {
                done.nested.clone_from(&app.nested);
                *sources = next;
                return Ok(Checked {
                    corrections: done,
                    ..app
                });
            }
            Err(error) => decided(config, &done, target, error),
        };
        let sure = error.how_known();
        let known = sure == Known::Yes || sure == Known::Likely && trust;
        let edits = mechanical(&error)
            .filter(|_| known && !clauses(config, &error.module) && done.fits(&error));
        let Some(edits) = edits.map(<[Edit]>::to_vec) else {
            if likely.iter().any(|likely| done.doubts(likely, &error)) {
                return Err(None);
            }
            // A library that the Kit installed has no file, and its text shows the place.
            next.retain(|name, _| !done.written.contains_key(name));
            sources.extend(next);
            return Err(Some((done, error.unknown())));
        };
        let place = |at| {
            let (code, module) = (error.code.clone(), error.module.clone());
            (code, module, at, error.message.clone())
        };
        // The same refusal at the same place. The correction did not help.
        if last == Some(place(error.offset as usize)) {
            break;
        }
        let own = edits.iter().filter(|edit| edit.module == error.module);
        last = Some(place(own.fold(error.offset as usize, moved)));
        // + joins text only if both sides are Strings, so no Int becomes text for it.
        let joins = |(module, at, from): &Likely| {
            let joined = from.as_deref() == Some("+") && done.text[module][*at..].starts_with("<>");
            joined
                && edits
                    .iter()
                    .any(|edit| meets(&done.text, (module, *at), (&edit.module, edit.start)))
        };
        let text = error.code == "T001" && error.message.contains("String");
        if text && likely.iter().any(joins) {
            return Err(None);
        }
        for mut edit in edits {
            edit.why.get_or_insert_with(|| Why::of(&error));
            for (_, at, _) in likely.iter_mut().filter(|(own, ..)| *own == edit.module) {
                *at = moved(*at, &edit);
            }
            if sure == Known::Likely {
                let typed = matches!(error.code.as_str(), "T001" | "P004")
                    || matches!(edit.to.as_str(), "<>" | "print");
                let from = typed.then(|| edit.from.clone());
                likely.push((edit.module.clone(), edit.start, from));
            }
            done.apply(edit);
        }
        first.get_or_insert(error);
    }
    let first = first.expect("a correction that did not help");
    Err(Some((written, first)))
}

/// The row of a place in one of these sources.
fn row_at(sources: &Sources, module: &str, at: usize) -> usize {
    let text = sources.get(module);
    text.map_or(0, |text| position(text, at).0)
}

/// Whether the types of two places depend on each other: both are in one row, or the
/// row of the second one names the equation of the first.
pub(super) fn meets(sources: &Sources, one: (&str, usize), other: (&str, usize)) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (first, second) = (
        row_at(sources, one.0, one.1),
        row_at(sources, other.0, other.1),
    );
    let name = sources.get(one.0).and_then(|text| {
        let rows = text.lines().take(first);
        let header = rows.filter(|row| row.starts_with(part)).last()?;
        header.split(|c| !part(c)).next()
    });
    let text = sources.get(other.0);
    let row = text.and_then(|text| text.lines().nth(second.checked_sub(1)?));
    one.0 == other.0 && first == second
        || row.is_some_and(|row| row.split(|c| !part(c)).any(|word| Some(word) == name))
}

/// Refusals with a known correction. A pass goes on after each one, so that one round
/// corrects all of them.
#[derive(Default)]
pub(crate) struct Held(Vec<Diagnostic>);

impl Held {
    /// Read all of something. What was held on the way goes before any other refusal.
    pub(crate) fn all<T>(
        read: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        let mut held = Self::default();
        let read = read(&mut held);
        held.merged().map_or(read, Err)
    }

    pub(crate) fn hold(&mut self, error: Diagnostic) {
        self.0.push(error);
    }

    /// Nothing after a refusal that is held.
    pub(crate) fn pass<T>(&mut self, read: Result<T, Diagnostic>) -> Result<Option<T>, Diagnostic> {
        match read {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.is_known() => {
                self.hold(error);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// One refusal with the corrections of all that are as sure as the surest one.
    fn merged(&mut self) -> Option<Diagnostic> {
        let mut all = std::mem::take(&mut self.0);
        if all.iter().any(|error| error.how_known() == Known::Yes) {
            all.retain(|error| error.how_known() == Known::Yes);
        }
        // An operator decides the types around it, so what they ask for comes after it.
        let operator = |error: &Diagnostic| {
            let sign = |edit: &Edit| edit.from.chars().all(|c| "+-*/<>=".contains(c));
            let mut edits = mechanical(error).into_iter().flatten();
            edits.any(|edit| !edit.from.is_empty() && sign(edit))
        };
        if all.iter().any(operator) {
            all.retain(operator);
        }
        let mut found: Vec<Edit> = Vec::new();
        for error in &all {
            let own = mechanical(error).unwrap_or_default();
            let end = |edit: &Edit| edit.start + edit.from.len();
            let apart = |a: &Edit, b: &Edit| {
                a.module != b.module
                    || a.start != b.start && (end(a) <= b.start || end(b) <= a.start)
            };
            // What is inside another correction comes up again in the next round.
            if !own.iter().all(|a| found.iter().all(|b| apart(a, b))) {
                continue;
            }
            // Several refusals of one module belong to one text, so the last place goes first.
            // The corrections of another module can build on each other and stay as they are.
            let shared = own
                .iter()
                .any(|a| found.iter().any(|b| a.module == b.module));
            let own = own.iter().cloned().map(|mut edit| {
                edit.why.get_or_insert_with(|| Why::of(error));
                edit
            });
            found.extend(own);
            if shared {
                found.sort_by_key(|edit| std::cmp::Reverse(edit.start));
            }
        }
        let first = all.drain(..).next()?;
        Some(first.with_edits(found))
    }
}

impl Corrections {
    pub(super) fn any(&self) -> bool {
        !self.edits.is_empty()
    }

    /// Whether a refusal can come from this likely correction: a row that is wrong after it,
    /// or a type that only the correction asks for.
    fn doubts(&self, (module, at, from): &Likely, error: &Diagnostic) -> bool {
        let other = (error.module.as_str(), error.offset as usize);
        match error.code.as_str() {
            "P001" | "P003" | "P006" | "P007" => {
                module == other.0
                    && row_at(&self.text, module, *at) == row_at(&self.text, other.0, other.1)
            }
            "T001" => from.is_some() && meets(&self.text, (module, *at), other),
            _ => false,
        }
    }

    /// Whether each edit still finds its text, in a module that the author wrote.
    fn fits(&self, error: &Diagnostic) -> bool {
        let edits = mechanical(error).unwrap_or_default();
        let mut next = self.text.clone();
        !edits.is_empty()
            && edits.iter().all(|edit| {
                let Some(source) = next.get_mut(&edit.module) else {
                    return false;
                };
                let end = edit.start + edit.from.len();
                let found = source.get(edit.start..end) == Some(&edit.from);
                if found {
                    edit.apply(source);
                }
                found
            })
    }

    fn apply(&mut self, edit: Edit) {
        if let Some(source) = self.text.get_mut(&edit.module) {
            edit.apply(source);
            self.edits.push(edit);
        }
    }

    /// Every place in a checked program belongs to the corrected text, so put it here.
    pub(crate) fn apply_to(&self, sources: &mut Sources) {
        if self.any() {
            sources.extend(self.text.clone());
        }
    }

    /// A refusal of the corrected text that comes after its check, for the files as they are.
    pub(crate) fn refused(&self, error: Diagnostic, sources: &mut Sources) -> Diagnostic {
        self.undo(sources);
        self.on_disk(error)
    }

    pub(crate) fn undo(&self, sources: &mut Sources) {
        if self.any() {
            sources.extend(self.written.clone());
        }
    }

    /// The same part of a module after each correction, with what one added at its end.
    pub(crate) fn follow(&self, module: &str, part: Range<usize>) -> Range<usize> {
        let own = self.edits.iter().filter(|edit| edit.module == module);
        own.fold(part, |part, edit| {
            let end = match edit.start + edit.from.len() <= part.end {
                true => part.end + edit.to.len() - edit.from.len(),
                false => moved(part.end, edit),
            };
            moved(part.start, edit)..end
        })
    }

    /// The place in the file of a place in the corrected text.
    pub(crate) fn place(&self, module: &str, at: usize) -> usize {
        let own = self.edits.iter().rev().filter(|edit| edit.module == module);
        own.fold(at, back)
    }

    /// The row and the column in the file.
    pub(crate) fn position(&self, sources: &Sources, module: &str, at: usize) -> (usize, usize) {
        match self.written.get(module).filter(|_| self.any()) {
            Some(source) => position(source, self.place(module, at)),
            None => position(sources.get(module).map_or("", String::as_str), at),
        }
    }

    /// The row in the file of a row in `text`, which came from the corrected one.
    pub(crate) fn row(&self, module: &str, text: &str, row: usize) -> usize {
        self.written
            .get(module)
            .map_or(row, |written| old_row(written, text, row))
    }

    /// A refusal of the corrected program, with every place where the author has it.
    pub(crate) fn on_disk(&self, mut error: Diagnostic) -> Diagnostic {
        if !self.any() {
            return error;
        }
        error.offset = self.place(&error.module, error.offset as usize) as u32;
        if let Some(hidden) = error.hidden.take() {
            error.hidden = Some(Box::new(self.on_disk(*hidden)));
        }
        if let Some(cause) = &mut error.cause {
            let others = std::mem::take(&mut cause.others).into_iter();
            cause.others = others.map(|other| self.on_disk(other)).collect();
            if let Some(evidence) = &mut cause.evidence {
                evidence.relocate(self, &error.module);
            }
        }
        error
    }

    /// The same edits for the text in the files. An edit that meets a correction takes the
    /// corrected row with it.
    pub(crate) fn edits(&self, edits: &mut Vec<Edit>) {
        let touched = |edit: &Edit| {
            let (start, end) = (edit.start, edit.start + edit.from.len());
            let at = self.place(&edit.module, start);
            let source = self.written.get(&edit.module)?;
            let same = source.get(at..at + edit.from.len()) == Some(&edit.from)
                && self.place(&edit.module, end) == at + edit.from.len();
            same.then_some(at)
        };
        let places: Option<Vec<_>> = edits.iter().map(touched).collect();
        if let Some(places) = places {
            for (edit, at) in edits.iter_mut().zip(places) {
                edit.start = at;
            }
            edits.sort_by_key(|edit| std::cmp::Reverse(edit.start));
            return;
        }
        let mut next = self.text.clone();
        let mut found = Vec::new();
        for edit in edits.iter() {
            if let Some(source) = next.get_mut(&edit.module) {
                edit.apply(source);
            }
        }
        for (module, text) in &next {
            let Some(written) = self.written.get(module).filter(|written| *written != text) else {
                continue;
            };
            let row = |at: usize| position(written, at).0;
            let own = edits.iter().filter(|edit| edit.module == *module);
            let wanted: Vec<_> = own
                .map(|edit| {
                    let end = edit.start + edit.from.trim_end_matches('\n').len();
                    row(self.place(module, edit.start))..=row(self.place(module, end))
                })
                .collect();
            let alone = written.lines().count() == text.lines().count();
            let mut all = rows(module, written, text);
            all.retain(|edit| !alone || wanted.iter().any(|rows| rows.contains(&row(edit.start))));
            found.extend(all);
        }
        *edits = found;
    }

    /// Leave the corrected text in the files, and say so for each one. A file that somebody
    /// signed stays as it is.
    pub(crate) fn write(&self, root: &Path) -> Result<(), Diagnostic> {
        if !self.any() {
            return Ok(());
        }
        let _lock = repair::lock(root)?;
        let signed = contract::signed_files(root)?;
        let mut corrected = Vec::new();
        for (module, text) in &self.text {
            let written = &self.written[module];
            let file = super::file(module);
            if text == written {
                continue;
            }
            let digest = crate::runtime::shape_id(written);
            if let Some(seal) = signed.get(&(file.clone(), digest)) {
                show::whole(shown!["Kept ", Name(&file), " as signed · ", Name(seal)]);
                continue;
            }
            repair::replace(root, &file, text, || {
                match std::fs::read_to_string(root.join(&file))? == *written {
                    true => Ok(()),
                    false => Err(Diagnostic::project(
                        "F001",
                        format!(
                            "{file} changed during this build and was left as it is. Build again."
                        ),
                    )),
                }
            })?;
            let rows = changes(written, text).into_iter();
            let count: usize = rows.map(|(rows, text)| rows.len().max(text.len())).sum();
            let lines = if count == 1 { "line" } else { "lines" };
            let mut line = vec![shown!["Corrected ", Name(&file), " · ", count, " ", lines]];
            // The last one comes first.
            let own = self.headers.iter().rev().filter(|(own, _)| own == module);
            let own: Vec<_> = own.map(|(_, name)| Name(name).into()).collect();
            if !own.is_empty() {
                let word = if own.len() == 1 { "header" } else { "headers" };
                line.push(shown![" · ", word, " of ", Shown::list(own, ", ")]);
            }
            show::whole(Shown::join(line));
            corrected.push(told::Rewritten {
                file,
                written,
                text,
                edits: self
                    .edits
                    .iter()
                    .filter(|edit| edit.module == *module)
                    .collect(),
                nested: self
                    .nested
                    .iter()
                    .filter(|(own, _)| own == module)
                    .map(|(_, at)| *at)
                    .collect(),
            });
        }
        told::tell(&corrected);
        Ok(())
    }
}

/// A row of the text after an edit, in the text before it.
fn old_row(old: &str, new: &str, row: usize) -> usize {
    if old == new {
        return row;
    }
    // Rows above can have come or gone. A row that changed starts where its group did.
    let mut moved = 0isize;
    let mut own = row as isize;
    for (rows, text) in changes(old, new) {
        let start = rows.start as isize + moved + 1;
        if start > row as isize {
            break;
        }
        let grown = text.len() as isize - rows.len() as isize;
        own = match row as isize >= start + text.len() as isize {
            true => row as isize - moved - grown,
            false => rows.start as isize + 1,
        };
        moved += grown;
    }
    own as usize
}

/// Where a place was before an edit. A correction can move a word, so look for the same one.
fn back(at: usize, edit: &Edit) -> usize {
    let (head, tail) = shared(&edit.from, &edit.to);
    let undo = Edit {
        from: edit.to.clone(),
        to: edit.from.clone(),
        ..edit.clone()
    };
    let inside = edit.start + head..edit.start + edit.to.len() - tail;
    let word = || {
        let (from, to) = (words(&edit.from), words(&edit.to));
        let i = to.iter().position(|(start, _)| edit.start + start == at)?;
        // Moving an inner call ahead of its parent can reorder two different
        // functions of one module. Follow the qualified name when unambiguous.
        if to.get(i + 1).is_some_and(|(_, word)| *word == ".") && i + 2 < to.len() {
            let qualified = |all: &[(usize, &str)]| {
                let mut hits = all.windows(3).filter(|parts| {
                    parts[0].1 == to[i].1 && parts[1].1 == "." && parts[2].1 == to[i + 2].1
                });
                let start = hits.next()?[0].0;
                hits.next().is_none().then_some(start)
            };
            if qualified(&to).is_some() && let Some(old) = qualified(&from) {
                return Some(edit.start + old);
            }
        }
        let same = |all: &[(usize, &str)]| -> Vec<usize> {
            let same = all.iter().filter(|(_, word)| *word == to[i].1);
            same.map(|(start, _)| *start).collect()
        };
        let (old, new) = (same(&from), same(&to));
        let which = new.iter().position(|start| *start == to[i].0)?;
        (old.len() == new.len()).then(|| edit.start + old[which])
    };
    inside
        .contains(&at)
        .then(word)
        .flatten()
        .unwrap_or_else(|| moved(at, &undo))
}

/// Each name, number and sign with its place.
fn words(text: &str) -> Vec<(usize, &str)> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut found: Vec<(usize, &str)> = Vec::new();
    let mut end = 0;
    for (at, c) in text.char_indices() {
        if at < end || c.is_whitespace() {
            continue;
        }
        let rest = &text[at..];
        let long = rest.find(|c| !part(c)).unwrap_or(rest.len());
        end = at + long.max(c.len_utf8());
        found.push((at, &text[at..end]));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{super::check_once, *};

    const CONFIG: &str = "entry = 'main'\n[modules.main]\nexports = ['main']\n";

    fn refused(from: &str, to: &str) -> Diagnostic {
        let change = vec![(0..from.len(), to.to_owned())];
        crate::equations::words::respelled("P007", "main", from, 0, "Refused.", change).known()
    }

    fn attempt(rules: impl Fn(&str) -> Option<Diagnostic>) -> Result<String, (String, String)> {
        let mut sources = Sources::from([("main".into(), "main = 1\n".into())]);
        let checked = accept(CONFIG, &mut sources, Target::Erlang, |next| {
            match rules(&next["main"]) {
                Some(error) => Err(error),
                None => check_once(CONFIG, next, Target::Erlang),
            }
        });
        match checked {
            Ok(_) => Ok(sources["main"].clone()),
            Err((done, error)) => Err((done.text["main"].clone(), error.message.to_string())),
        }
    }

    #[test]
    fn a_correction_that_does_not_help_leaves_the_first_refusal() {
        let first = || Err(("main = 1\n".to_owned(), "Refused.".to_owned()));
        // The refusal comes back at the same place, or the rounds never end.
        assert_eq!(attempt(|text| Some(refused(text, text))), first());
        assert_eq!(
            attempt(|text| Some(refused(text, &format!("{text}\n")))),
            first()
        );
        let round = |text: &str| {
            let mut error = refused(
                text,
                if text == "main = 1\n" {
                    "main = 2\n"
                } else {
                    "main = 1\n"
                },
            );
            error.message = if text == "main = 1\n" {
                "Refused.".into()
            } else {
                "Other.".into()
            };
            Some(error)
        };
        assert_eq!(attempt(round), first());
        // The text of the edit is not there.
        assert_eq!(attempt(|_| Some(refused("other", ""))), first());
        // One that helps is applied.
        let helps = |text: &str| (text == "main = 1\n").then(|| refused(text, "main = 2\n"));
        assert_eq!(attempt(helps), Ok("main = 2\n".into()));
    }

    /// Every folder below this one that holds a project.
    fn projects(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
        if folder.join(crate::MANIFEST).is_file() && folder.join("src").is_dir() {
            found.push(folder.into());
        }
        for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
            let name = entry.file_name();
            let own = ["target", "build", "node_modules", "bin"]
                .iter()
                .all(|n| name != *n);
            let hidden = name.to_string_lossy().starts_with('.');
            if own && !hidden && entry.file_type().unwrap().is_dir() {
                projects(&entry.path(), found);
            }
        }
    }

    #[test]
    fn a_build_rewrites_no_source_of_this_repository() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut all = Vec::new();
        for folder in ["examples", "bench", "tools", "packages", "docs"] {
            projects(&root.join(folder), &mut all);
        }
        let mut checked = 0;
        for project in all {
            let read = || -> Result<Checked, Diagnostic> {
                super::super::check(&project, &mut super::super::load(&project)?)
            };
            // Some record a program that the Kit refuses, and some need another Kit.
            let Ok(app) = read() else { continue };
            // This one records the message for five rows of other languages.
            let wrong = project.ends_with("bench/escapes/syntax/paired");
            assert_eq!(app.corrections.any(), wrong, "{}", project.display());
            checked += 1;
        }
        assert!(checked > 70, "{checked}");
    }

    #[test]
    fn a_place_goes_back_to_the_word_that_it_names() {
        let edit = Edit {
            module: "main".into(),
            start: 4,
            from: "print(label(order))".into(),
            to: "order |> label print".into(),
            why: None,
        };
        let from = "x = print(label(order)) + y";
        let to = "x = order |> label print + y";
        for word in ["x", "print", "label", "order", "+", "y"] {
            let at = back(to.find(word).unwrap(), &edit);
            assert_eq!(at, from.find(word).unwrap(), "{word}");
        }
        // A sign that only the correction has stands where the change starts.
        assert_eq!(back(to.find("|>").unwrap(), &edit), 4);
    }

    #[test]
    fn a_moved_call_keeps_the_place_of_its_own_qualified_name() {
        let edit = Edit {
            module: "main".into(),
            start: 0,
            from: "html.div(html.p(html.strong(words)))".into(),
            to: "words |> html.strong html.p html.div".into(),
            why: None,
        };
        for call in ["html.div", "html.p", "html.strong"] {
            assert_eq!(back(edit.to.find(call).unwrap(), &edit), edit.from.find(call).unwrap());
        }
    }
}
