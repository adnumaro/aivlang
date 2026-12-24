//! A program whose correction the Kit knows for certain is accepted. The correction is
//! applied in memory and the project is checked again, so whatever runs is the corrected
//! text and `aivk build` leaves exactly that text in the files. A refusal says that its
//! correction is certain with `Diagnostic::known`. Every other refusal stays.
use super::{Checked, broken_promise, changes, clauses, mechanical, moved, rows, settle, shared};
use crate::{
    Diagnostic, contract,
    operation::Sources,
    position,
    repair::{self, Edit},
};
use aiv_core::build::Target;
use aiv_transition::{
    show::{self, Name},
    shown,
};
use std::{ops::Range, path::Path};

// shortcut: one check of the project for each correction. A project that needs more gets
// the first refusal. Correct several in one check if a real project gets there.
const ROUNDS: usize = 256;

/// What the Kit corrected in the sources of a project.
#[derive(Clone, Default)]
pub struct Corrections {
    /// The sources as they are in the files.
    written: Sources,
    /// The sources that the Kit checked.
    pub(super) text: Sources,
    /// In the order in which they were applied.
    edits: Vec<Edit>,
}

/// The check of a project by these rules. A refusal shows every other fault too.
pub(super) fn check(
    config: &str,
    sources: &mut Sources,
    target: Target,
    rules: fn(&str, &mut Sources, Target) -> Result<Checked, Diagnostic>,
) -> Result<Checked, Diagnostic> {
    accept(config, sources, |next| rules(config, next, target))
        .map_err(|(done, error)| done.on_disk(settle(config, &done, target, error)))
}

/// Check, correct and check again. A failure comes with the text that it belongs to.
fn accept(
    config: &str,
    sources: &mut Sources,
    rules: impl Fn(&mut Sources) -> Result<Checked, Diagnostic>,
) -> Result<Checked, (Corrections, Diagnostic)> {
    let written = Corrections {
        written: sources.clone(),
        text: sources.clone(),
        edits: Vec::new(),
    };
    let mut done = written.clone();
    let mut first = None;
    let mut last = None;
    for _ in 0..=ROUNDS {
        let mut next = done.text.clone();
        let checked = rules(&mut next);
        let error = match checked {
            // The author expects another result than the corrected program has.
            Ok(app) if done.any() && !broken_promise(&done.written, &app).is_empty() => break,
            Ok(app) => {
                *sources = next;
                return Ok(Checked {
                    corrections: done,
                    ..app
                });
            }
            Err(error) => error,
        };
        let edits = mechanical(&error)
            .filter(|_| error.is_known() && !clauses(config, &error.module) && done.fits(&error));
        let Some(edits) = edits.map(<[Edit]>::to_vec) else {
            // A library that the Kit installed has no file, and its text shows the place.
            next.retain(|name, _| !done.written.contains_key(name));
            sources.extend(next);
            return Err((done, error));
        };
        let place = |at| {
            (
                error.code.clone(),
                error.module.clone(),
                at,
                error.message.clone(),
            )
        };
        // The same refusal at the same place. The correction did not help.
        if last == Some(place(error.offset as usize)) {
            break;
        }
        let own = edits.iter().filter(|edit| edit.module == error.module);
        last = Some(place(own.fold(error.offset as usize, moved)));
        for edit in edits {
            done.apply(edit);
        }
        first.get_or_insert(error);
    }
    Err((written, first.expect("a correction that did not help")))
}

impl Corrections {
    pub(super) fn any(&self) -> bool {
        !self.edits.is_empty()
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
                    let end = edit.start + edit.from.len();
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
    /// approved as it is stays as it is.
    pub(crate) fn write(&self, root: &Path) -> Result<(), Diagnostic> {
        if !self.any() {
            return Ok(());
        }
        let _lock = repair::lock(root)?;
        let approved = contract::approved_files(root)?;
        for (module, text) in &self.text {
            let written = &self.written[module];
            let file = super::file(module);
            let digest = crate::runtime::shape_id(written);
            if text == written || approved.contains(&(file.clone(), digest)) {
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
            show::whole(shown!["Corrected ", Name(&file), " · ", count, " ", lines]);
        }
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
        let checked = accept(CONFIG, &mut sources, |next| match rules(&next["main"]) {
            Some(error) => Err(error),
            None => check_once(CONFIG, next, Target::Erlang),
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

    #[test]
    fn a_place_goes_back_to_the_word_that_it_names() {
        let edit = Edit {
            module: "main".into(),
            start: 4,
            from: "print(label(order))".into(),
            to: "order |> label print".into(),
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
}
