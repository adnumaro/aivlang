//! What `aivk build` says about the sources that it rewrote. An agent reads it and writes the
//! next equation in the right form, so each kind of correction has one line and one example
//! from its own source.
use super::shared;
use crate::repair::Edit;
use aiv_transition::{
    show::{self, Message, Name, Shown},
    shown,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::Arc,
};

/// A file with its text before and after the corrections, in the order in which they came.
pub(super) struct Rewritten<'a> {
    pub file: String,
    pub written: &'a str,
    pub text: &'a str,
    pub edits: Vec<&'a Edit>,
    /// The parts of a page that stay inside another one, by their place in the new text.
    pub nested: Vec<usize>,
}

/// The kinds of correction that a row has had, each with the reason for this row.
type Kinds = BTreeMap<Arc<str>, Arc<str>>;

/// A row of the text at some point between the corrections.
#[derive(Clone)]
struct Row {
    /// With the end of the line.
    size: usize,
    /// The rows of the file that it comes from.
    from: Range<usize>,
    kinds: Kinds,
}

/// Some rows of a file, and the rows that stand in their place now.
struct Place<'a> {
    file: &'a str,
    before: Vec<&'a str>,
    after: Vec<&'a str>,
    kinds: Kinds,
}

impl Place<'_> {
    /// The plainest example has one kind of correction, and is short.
    fn weight(&self) -> (usize, usize) {
        let rows = self.before.iter().chain(&self.after);
        (self.kinds.len(), rows.map(|row| row.len()).sum())
    }

    /// Nothing if a row holds a character that would not print as it is.
    fn shown(&self) -> Option<Vec<Shown>> {
        let rows = |sign: &'static str, rows: &[&str]| {
            let row = move |row: &&str| Some(shown![sign, &Message::row(row)?]);
            rows.iter().map(row).collect::<Option<Vec<_>>>()
        };
        Some([rows("    - ", &self.before)?, rows("    + ", &self.after)?].concat())
    }
}

/// The rows after every correction. Each one knows where it comes from and what changed it.
fn rows(written: &str, edits: &[&Edit]) -> Vec<Row> {
    let row = |(i, line): (usize, &str)| Row {
        size: line.len() + 1,
        from: i..i + 1,
        kinds: Kinds::new(),
    };
    let mut rows: Vec<Row> = written.split('\n').enumerate().map(row).collect();
    for edit in edits {
        let (head, tail) = shared(&edit.from, &edit.to);
        let start = edit.start + head;
        let end = edit.start + edit.from.len() - tail;
        let find = |mut i: usize, mut at: usize, place: usize| {
            while i + 1 < rows.len() && at + rows[i].size <= place {
                at += rows[i].size;
                i += 1;
            }
            (i, at)
        };
        let (i, at) = find(0, 0, start);
        let (j, last) = find(i, at, end);
        let mut kinds = Kinds::new();
        for row in &rows[i..=j] {
            kinds.extend(row.kinds.clone());
        }
        if let Some(why) = &edit.why {
            kinds.entry(why.kind.clone()).or_insert(why.text.clone());
        }
        let to = &edit.to[head..edit.to.len() - tail];
        let mut sizes: Vec<usize> = to.split('\n').map(|line| line.len() + 1).collect();
        // The first row keeps what stands before the text, and the last one what follows it.
        sizes[0] += start - at;
        *sizes.last_mut().expect("one row") += last + rows[j].size - end - 1;
        // Rows that go as a whole leave the next one as it is.
        let gone = i < j && start == at && end == last && (to.is_empty() || to.ends_with('\n'));
        let j = if gone { j - 1 } else { j };
        if gone {
            sizes.pop();
        }
        if sizes.is_empty() {
            sizes.push(0);
        }
        let from = rows[i].from.start..rows[j].from.end;
        let new = sizes.into_iter().map(|size| Row {
            size,
            from: from.clone(),
            kinds: kinds.clone(),
        });
        rows.splice(i..=j, new.collect::<Vec<_>>());
    }
    rows
}

fn places<'a>(file: &'a Rewritten<'_>) -> Vec<Place<'a>> {
    let rows = rows(file.written, &file.edits);
    let before: Vec<_> = file.written.split('\n').collect();
    // A row that is gone has no size.
    let mut text = file.text.split('\n');
    let after = rows
        .iter()
        .map(|row| (row.size > 0).then(|| text.next()).flatten());
    let after: Vec<_> = after.collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        let mut end = at + 1;
        let mut from = rows[at].from.clone();
        while end < rows.len() && rows[end].from.start < from.end {
            from.end = from.end.max(rows[end].from.end);
            end += 1;
        }
        let place = Place {
            file: &file.file,
            before: before[from].to_vec(),
            after: after[at..end].iter().copied().flatten().collect(),
            kinds: rows[at..end]
                .iter()
                .flat_map(|row| row.kinds.clone())
                .collect(),
        };
        if place.before != place.after && !place.kinds.is_empty() {
            found.push(place);
        }
        at = end;
    }
    found
}

pub(super) fn tell(files: &[Rewritten<'_>]) {
    let mut places: Vec<_> = files.iter().flat_map(places).collect();
    // Two places in the Kit can give the same reason.
    let mut same: BTreeMap<Arc<str>, Arc<str>> = BTreeMap::new();
    for place in &mut places {
        let kinds = std::mem::take(&mut place.kinds).into_iter();
        place.kinds = kinds
            .map(|(kind, text)| (same.entry(text.clone()).or_insert(kind).clone(), text))
            .collect();
    }
    let mut kinds: Vec<&Arc<str>> = Vec::new();
    for kind in places.iter().flat_map(|place| place.kinds.keys()) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    // Kinds with the same example stand together over it.
    let mut examples: Vec<(usize, Vec<Shown>)> = Vec::new();
    for kind in kinds {
        let own: Vec<_> = places
            .iter()
            .enumerate()
            .filter(|(_, place)| place.kinds.contains_key(kind))
            .collect();
        let example = own
            .iter()
            .min_by_key(|(i, place)| (place.shown().is_none(), place.weight(), *i));
        let Some((example, place)) = example else {
            continue;
        };
        let count: usize = own.iter().map(|(_, place)| place.before.len()).sum();
        let files: BTreeSet<_> = own.iter().map(|(_, place)| place.file).collect();
        let more = files.len().saturating_sub(FILES);
        let mut names: Vec<_> = files
            .into_iter()
            .take(FILES)
            .map(|file| Name(file).into())
            .collect();
        if more > 0 {
            names.push(shown![more, " more"]);
        }
        let why = Message::from(place.kinds[kind].to_string());
        let lines = if count == 1 {
            " line in "
        } else {
            " lines in "
        };
        let line = shown!["  ", count, lines, Shown::list(names, ", "), " · ", &why];
        match examples.iter_mut().find(|(other, _)| other == example) {
            Some((_, lines)) => lines.push(line),
            None => examples.push((*example, vec![line])),
        }
    }
    for (example, lines) in examples {
        let rows = places[example].shown().unwrap_or_default();
        lines.into_iter().chain(rows).for_each(show::whole);
    }
    for file in files {
        for at in &file.nested {
            let row = crate::position(file.text, *at).0;
            let place = Name(&file.file);
            show::whole(shown![
                "  ",
                place,
                ":",
                row,
                " · This part stays inside the row. Before it, it could change what the program does."
            ]);
        }
    }
    if !files.is_empty() {
        show::whole(
            "The files on disk have the new lines. A copy from before this build is out of date."
                .into(),
        );
    }
}

/// How many files one kind names. The lines above name each of them.
const FILES: usize = 3;
