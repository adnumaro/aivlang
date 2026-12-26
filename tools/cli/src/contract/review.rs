//! The one place that says what differs between a seal and a project. Whoever signs
//! reads it once and decides, so every change stands here by its old and its new
//! value, or as a file to open. `aivk check` says the same words to the author.
//!
//! A digest shows nothing, so none is printed here. The rows are worked out from
//! the seal as they are from the project. What the Kit did not write and nobody
//! judged, such as a line of a program or a reply, is quoted and never cut.
use super::{
    DIR, FORM, Lowered, OUTBOUND, Program, Read, TYPES, evidence::Sample, place, reads, reply::Replies,
    seal::Row, seal::Seal, seal::listed, store::Kept, types, types::Written,
};
use crate::MANIFEST;
use aiv_transition::{
    Destination, input_type,
    show::{Foreign, Message, Name, Shown},
    shown,
};
use std::collections::BTreeSet;

/// Everything that a contract states, each thing with the place that states it.
pub struct Said {
    sends: Vec<Row>,
    reads: Vec<Read>,
    types: Vec<Written>,
    /// The file of the types.
    file: String,
}

impl Said {
    pub fn of(name: &str, lowered: &Lowered, project: &[Row], source: &str) -> Self {
        Self {
            sends: [&lowered.authority[..], project].concat(),
            reads: reads(name, lowered),
            types: types::written(name, source),
            file: place(name, TYPES),
        }
    }

    /// The same from a seal, which was read by this Kit's rules.
    fn sealed(name: &str, seal: &Seal) -> Self {
        let lowered = seal.lowered(name).expect("judged when it was read");
        let project = seal.project.iter().map(|(name, value)| Row {
            name: name.clone(),
            value: value.clone(),
            file: MANIFEST.into(),
            line: 0,
        });
        let project: Vec<_> = project.collect();
        let source = seal.source().unwrap_or_default();
        Self::of(name, &lowered, &project, &source)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Sends,
    Reads,
    Types,
}

/// Every part, and what a reader has to know about its lines.
const PARTS: [(Part, &str); 3] = [
    (Part::Sends, "What may leave the program, and where to:"),
    (Part::Reads, "What the program reads of a reply:"),
    (Part::Types, "Types. A call takes its inputs by position:"),
];

/// One thing that is not as the seal has it.
pub struct Change {
    part: Part,
    pub name: String,
    /// Where the project states it now, or the seal if nothing does.
    pub file: String,
    pub line: usize,
    pub why: String,
    /// Another change says it already, for whoever knows what they edited.
    pub told: bool,
    /// Constructors whose fields stand in another order.
    moved: Vec<String>,
}

impl Change {
    /// It changes what leaves the program. The order of inputs does too.
    pub fn sends(&self, d: &Destination) -> bool {
        let mut calls = d.calls.keys();
        self.part == Part::Sends || calls.any(|call| input_type(call) == self.name)
    }
}

fn was(old: Option<&str>, now: Option<&str>) -> Option<String> {
    match (old, now) {
        (Some(old), Some(now)) if old == now => None,
        (Some(old), Some(now)) => Some(format!("Sealed as {old}, now {now}.")),
        (None, Some(now)) => Some(format!("Not in the seal: {now}.")),
        (Some(old), None) => Some(format!("Sealed as {old} and gone.")),
        (None, None) => None,
    }
}

/// Everything that a project states in another way than its seal.
pub fn changes(name: &str, seal: &Seal, now: &Said) -> Vec<Change> {
    let old = Said::sealed(name, seal);
    let at = place(name, super::SEAL);
    let mut found = Vec::new();
    let mut compare = |part: Part, old: Vec<&Row>, now: Vec<&Row>| {
        let mut say = |row: &Row, (file, line): (&str, usize), why: Option<String>| {
            found.extend(why.map(|why| Change {
                part,
                name: row.name.clone(),
                file: file.into(),
                line,
                why,
                told: false,
                moved: Vec::new(),
            }));
        };
        let find = |all: &[&Row], name: &str| {
            let row = all.iter().find(|row| row.name == name);
            row.map(|row| row.value.clone())
        };
        for row in &now {
            let before = find(&old, &row.name);
            let why = was(before.as_deref(), Some(&row.value));
            say(row, (&row.file, row.line), why);
        }
        for row in old.iter().filter(|row| find(&now, &row.name).is_none()) {
            say(
                row,
                (&at, seal.line(&row.name)),
                was(Some(&row.value), None),
            );
        }
    };
    let rows = |reads: &'_ [Read]| -> Vec<Row> { reads.iter().map(|r| r.row.clone()).collect() };
    let (before, after) = (rows(&old.reads), rows(&now.reads));
    compare(
        Part::Sends,
        old.sends.iter().collect(),
        now.sends.iter().collect(),
    );
    compare(Part::Reads, before.iter().collect(), after.iter().collect());
    let names = old.types.iter().chain(&now.types).map(|ty| &ty.name);
    for ty in names.collect::<BTreeSet<_>>() {
        let find = |all: &'_ [Written]| all.iter().position(|other| other.name == *ty);
        let old = find(&old.types).map(|i| &old.types[i]);
        let now_ty = find(&now.types).map(|i| &now.types[i]);
        let text = |of: Option<&Written>| of.map(|ty| ty.text.clone());
        let Some(mut why) = was(text(old).as_deref(), text(now_ty).as_deref()) else {
            continue;
        };
        // An author knows of a field that they put between two others.
        let mut turned = false;
        let mut moved = Vec::new();
        // Every other value names its fields, so their order says nothing.
        let sent = seal
            .sheet
            .parts()
            .iter()
            .any(|call| input_type(call) == *ty);
        for (title, before) in old.iter().filter(|_| sent).flat_map(|ty| &ty.fields) {
            let after = now_ty.iter().flat_map(|ty| &ty.fields);
            let after = after.into_iter().find(|(other, _)| other == title);
            if let Some((_, after)) = after.filter(|(_, after)| after != before) {
                let both = |own: &[String], other: &[String]| -> Vec<String> {
                    let own = own.iter().filter(|field| other.contains(field));
                    own.cloned().collect()
                };
                turned |= both(before, after) != both(after, before);
                let (before, after) = (before.join(", "), after.join(", "));
                why += &format!(
                    " A call takes them by position: {title} had {before} and has {after}."
                );
                moved.push(title.clone());
            }
        }
        let own = |change: &Change| {
            let rest = change.name.strip_prefix(ty.as_str());
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let (file, line) = match now_ty {
            Some(ty) => (now.file.clone(), ty.line),
            None => (at.clone(), seal.line(ty)),
        };
        found.push(Change {
            part: Part::Types,
            name: ty.clone(),
            file,
            line,
            why,
            told: !turned && found.iter().any(own),
            moved,
        });
    }
    found
}

/// The claims that the seal does not list.
pub fn claimed<'a>(seal: &Seal, claims: &'a [Row]) -> Vec<&'a Row> {
    let new = claims.iter();
    new.filter(|claim| !seal.claims.contains(&claim.text()))
        .collect()
}

/// Whether a claim says of a name what a row about replies says too.
pub fn says(now: &Said, claims: &[&Row], change: &Change) -> bool {
    let read = now.reads.iter().find(|read| read.row.name == change.name);
    let claim = read.and_then(|read| read.claim.as_ref());
    change.part == Part::Reads && claims.iter().any(|c| Some(&c.name) == claim)
}

fn line(text: String) -> Shown {
    Shown::from(&Message::from(text))
}

/// What is in front of the reader.
pub struct Now<'a> {
    pub name: &'a str,
    pub said: &'a Said,
    pub seal: &'a Seal,
    pub destination: &'a Destination,
    pub samples: &'a [Sample],
    /// The files as they are. Whoever seals without a key can lack a whole program.
    pub program: Option<&'a Program>,
}

/// All of it, or what differs from `old`. `kept` has the files as this key signed
/// them last. Without it the reader is no approver, and a file is only `changed`.
pub fn review<'a>(now: &Now<'a>, old: Option<&Seal>, kept: Option<&Kept>) -> Vec<Shown> {
    let mut out = Vec::new();
    let mut part = |title: &'static str, lines: Vec<Shown>| {
        if !lines.is_empty() {
            out.push(title.into());
            out.extend(lines);
        }
    };
    let row = |row: &Row| line(format!("  {}", row.text()));
    let changes = old.map(|old| changes(now.name, old, now.said));
    for (own, title) in PARTS {
        let lines = match &changes {
            Some(changes) => {
                let own = changes.iter().filter(|change| change.part == own);
                own.flat_map(|change| told(now, change, kept.is_some()))
                    .collect()
            }
            None => match own {
                Part::Sends => now.said.sends.iter().map(row).collect(),
                Part::Reads => now.said.reads.iter().map(|read| row(&read.row)).collect(),
                Part::Types => {
                    let text = |ty: &Written| line(format!("  {}", ty.text));
                    now.said.types.iter().map(text).collect()
                }
            },
        };
        part(title, lines);
    }
    let nothing = Seal::default();
    let before = old.unwrap_or(&nothing);
    let list = |own: &[String], other: &[String]| -> Vec<Shown> {
        let own = own.iter().filter(|claim| !other.contains(claim));
        own.map(|claim| line(format!("  {claim}"))).collect()
    };
    part(
        "Claimed by the author. No recording shows these:",
        list(&now.seal.claims, &before.claims),
    );
    part(
        "No longer claimed. A recording shows them now, or nobody says them any more:",
        list(&before.claims, &now.seal.claims),
    );
    let fresh = now.samples.iter().filter(|sample| {
        let sealed = before.samples.get(&sample.name);
        sealed != Some(&listed(sample))
    });
    let (recorded, written): (Vec<_>, Vec<_>) = fresh.partition(|sample| sample.recorded);
    let mut shown = Replies::of(now.name, now.destination);
    let mut replies = |samples: Vec<&'a Sample>| -> Vec<Shown> {
        samples
            .into_iter()
            .flat_map(|sample| match kept.is_some() {
                true => shown.put(sample),
                false => vec![line(format!("  {}", sample.name))],
            })
            .collect()
    };
    part(
        "Recorded replies that are new or changed:",
        replies(recorded),
    );
    part(
        "Replies that somebody wrote. They prove nothing:",
        replies(written),
    );
    let gone = before.samples.keys();
    let gone = gone.filter(|name| !now.samples.iter().any(|sample| sample.name == **name));
    part(
        "Replies that are gone:",
        gone.map(|name| line(format!("  {name}"))).collect(),
    );
    if let Some(program) = now.program {
        let same = changes.as_ref().is_some_and(Vec::is_empty);
        let first = old.is_none_or(|old| old.program.is_empty());
        let title = match first {
            true => "The program. Open each of these files:",
            false => "The program:",
        };
        // Nobody approved a file by a seal without a signature.
        if !(first && kept.is_none()) {
            part(title, files(now.name, program, before, kept, same));
        }
    }
    let rows = now.seal.sheet.rows();
    let open = rows.iter().filter(|(_, _, value)| value.is_none());
    let open: Vec<_> = open.map(|(name, ..)| name.as_str()).collect();
    if !open.is_empty() {
        let names = line(format!("  {}", open.join(", ")));
        part("Still open, so nothing builds yet:", vec![names]);
    }
    out.extend(shown.end());
    out
}

/// One change, and the lines of the program that a new order of fields can turn
/// around without a word of the compiler.
fn told(now: &Now, change: &Change, approver: bool) -> Vec<Shown> {
    let mut out = vec![line(format!("  {} · {}", change.name, change.why))];
    let texts = now.program.map(|program| &program.texts);
    for title in change.moved.iter().filter(|_| approver) {
        let calls = now.seal.sheet.parts().iter();
        let names: Vec<_> = calls
            .filter(|call| input_type(call) == *title)
            .map(|call| format!("{}.{call}", now.name))
            .collect();
        let sources = texts.into_iter().flatten();
        let sources = sources.filter(|(file, _)| file.starts_with("src/"));
        let mut lines: Vec<Shown> = Vec::new();
        for (file, text) in sources {
            let rows = text.split('\n').zip(1..);
            let uses = rows.filter(|(row, _)| names.iter().any(|name| mentions(row, name)));
            lines.extend(uses.map(|(row, n): (&str, usize)| {
                shown!["    ", Name(file), " line ", n, " ", Foreign(row)]
            }));
        }
        let names = names.join(" or ");
        out.push(line(match lines.is_empty() {
            true => format!("    No line of src/ has {names}."),
            false => {
                format!("    These lines have {names}. Each value has to stand in its new place:")
            }
        }));
        out.extend(lines);
    }
    out
}

/// A name in a line of source, and not a part of a longer one.
fn mentions(row: &str, name: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    row.match_indices(name)
        .any(|(at, _)| !row[..at].ends_with(part) && !row[at + name.len()..].starts_with(part))
}

/// The files of the program, by their lines where this key has signed an older one.
fn files(
    name: &str,
    program: &Program,
    before: &Seal,
    kept: Option<&Kept>,
    same: bool,
) -> Vec<Shown> {
    let mut out = Vec::new();
    let mut left = SHOWN;
    for (file, how) in before.moved(&program.digests) {
        let shown = Name(&file);
        let client = file.strip_prefix(&format!("{DIR}/{OUTBOUND}/"));
        // A form is no text that somebody can open.
        let form = file.strip_prefix(&format!("{DIR}/"));
        let form = form.and_then(|own| own.strip_suffix(&format!(".{FORM}")));
        let size = program.texts.get(&file).map_or(0, String::len);
        let old = before.program.get(&file);
        let old = old.and_then(|digest| Some((kept?.text(digest)?, kept?.file(digest))));
        match (client, how) {
            // Everything that makes this client stands above.
            (Some(own), _) if own == name && !same => {}
            (Some(own), _) if own == name => out.push(
                "  This Kit makes another client of the same contract than the Kit that sealed it."
                    .into(),
            ),
            (Some(_), "gone") => out.push(shown!["  ", shown, " · another contract, gone"]),
            (Some(own), _) => out.push(line(format!(
                "  {file} · another contract, {how}. It sends nothing without an approval of its own. Read aivk form {OUTBOUND}/{own}, and open {}.",
                place(own, TYPES)
            ))),
            (None, "gone") => out.push(shown!["  ", shown, " · gone"]),
            (None, _) if kept.is_none() => out.push(line(format!("  {file} · {how}"))),
            (None, _) if form.is_some() && old.is_none() => {
                let form = form.expect("just asked");
                out.push(line(format!("  {file} · aivk form {form} lists it.")));
            }
            (None, _) if before.program.is_empty() => {
                out.push(shown!["  ", shown, " · ", size, " bytes"]);
            }
            (None, "new") => {
                out.push(shown!["  ", shown, " · new, ", size, " bytes. Open it."]);
            }
            (None, _) => match old {
                Some((old, copy)) => {
                    out.extend(difference(&file, &old, &program.texts[&file], &copy, &mut left));
                }
                None => out.push(shown![
                    "  ",
                    shown,
                    " · changed, ",
                    size,
                    " bytes. No copy of the approved one is left. Open it."
                ]),
            },
        }
    }
    out
}

/// So much text of changed files is shown. Whoever reads through a tool sees a long
/// text cut, and somebody can put one long line in front of another. What does not
/// fit is named, with both files.
const SHOWN: usize = 16_000;

/// The lines that differ. A line end and the end of the file count too.
fn difference(file: &str, old: &str, new: &str, copy: &str, left: &mut usize) -> Vec<Shown> {
    let old: Vec<_> = old.split('\n').collect();
    let new: Vec<_> = new.split('\n').collect();
    let changed = compare(&old, &new);
    let count = changed.len();
    let lines = changed.into_iter().map(|(new_line, n)| match new_line {
        false => shown!["    - ", n + 1, " ", Foreign(old[n])],
        true => shown!["    + ", n + 1, " ", Foreign(new[n])],
    });
    let lines: Vec<_> = lines.collect();
    let size: usize = lines.iter().map(|line| line.as_str().len() + 1).sum();
    if size > *left {
        let (file, copy) = (Name(file), Name(copy));
        return vec![shown![
            "  ",
            file,
            " · changed, ",
            count,
            " lines. Compare ",
            file,
            " with ",
            copy,
            ", the text that this key approved."
        ]];
    }
    *left -= size;
    [vec![shown!["  ", Name(file), " · changed"]], lines].concat()
}

/// The lines that only one of two texts has: whether it is the new one, and which.
fn compare(old: &[&str], new: &[&str]) -> Vec<(bool, usize)> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[start..], &new[start..]);
    let ends = a.iter().rev().zip(b.iter().rev());
    let end = ends.take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[..a.len() - end], &b[..b.len() - end]);
    let (n, m) = (a.len(), b.len());
    // shortcut: two texts of thousands of other lines count as other in between.
    // Then the reader gets two files, and no table of a gigabyte.
    let common = n * m <= 4_000_000;
    let mut table = vec![0_u32; if common { (n + 1) * (m + 1) } else { 0 }];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev().filter(|_| common) {
        for j in (0..m).rev() {
            table[at(i, j)] = match a[i] == b[j] {
                true => table[at(i + 1, j + 1)] + 1,
                false => table[at(i + 1, j)].max(table[at(i, j + 1)]),
            };
        }
    }
    let (mut i, mut j, mut found) = (0, 0, Vec::new());
    while i < n || j < m {
        if common && i < n && j < m && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
        } else if i < n && (j == m || !common || table[at(i + 1, j)] >= table[at(i, j + 1)]) {
            found.push((false, start + i));
            i += 1;
        } else {
            found.push((true, start + j));
            j += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::compare;

    /// Whoever takes the old lines out and puts the new ones in has the new text.
    #[test]
    fn a_difference_is_all_of_it_and_no_more() {
        let mut seed = 7_u64;
        let mut next = |n: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for _ in 0..2_000 {
            let mut text = |n: u64| -> Vec<&str> {
                let line = |i: u64| ["a", "b", "c", ""][i as usize];
                (0..next(n)).map(|_| line(next(4))).collect()
            };
            let (old, new) = (text(12), text(12));
            let changed = compare(&old, &new);
            let gone: Vec<_> = changed.iter().filter(|c| !c.0).map(|c| c.1).collect();
            let came: Vec<_> = changed.iter().filter(|c| c.0).map(|c| c.1).collect();
            let left = |text: &[&str], out: &[usize]| -> Vec<String> {
                let own = text.iter().enumerate().filter(|(i, _)| !out.contains(i));
                own.map(|(_, line)| line.to_string()).collect()
            };
            assert_eq!(left(&old, &gone), left(&new, &came), "{old:?} {new:?}");
            assert_eq!(changed.is_empty(), old == new);
        }
        assert_eq!(
            compare(&["a", "b", "c"], &["a", "x", "c"]),
            [(false, 1), (true, 1)]
        );
        // Too many for a table, and still nothing is left out.
        let many = |c: char| -> Vec<String> { (0..2_500).map(|n| format!("{c}{n}")).collect() };
        let (a, b) = (many('a'), many('b'));
        let (a, b): (Vec<_>, Vec<_>) = (
            a.iter().map(|s| &**s).collect(),
            b.iter().map(|s| &**s).collect(),
        );
        assert_eq!(compare(&a, &b).len(), 5_000);
    }
}
