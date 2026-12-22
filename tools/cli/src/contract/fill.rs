//! Bring the contracts of a destination in line with its recordings. The author
//! names things and decides what to read. The Kit writes what it can prove,
//! and it is the only one to write a marker: `unread` for each key that
//! nothing reads, `claimed` for each statement that no recording shows, and
//! `written` for a reply that nobody recorded. A new claim is no approval. The
//! seal does not list it until an operator decides.
use super::{
    Basis, FORM, SHAPE, UNSEEN,
    evidence::{self, Survey, misfits},
    file, named, place, report, say, say_lines,
    shape::Decl,
    sheet, short,
};
use crate::Diagnostic;
use aiv_core::{parse::lexer::string_to_keyword, strings::to_snake_case};
use aiv_transition::show::Name;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const WIDTH: usize = 96;

/// Whether a line of a shape can hold a text of the provider.
fn writable(text: &str) -> bool {
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

/// Whether a line of a shape can name a key. A text that cannot would write
/// lines of its own.
fn holds(key: &str) -> bool {
    Name(key).plain() && !key.contains([' ', ','])
}

/// `a, b unread`, in as many lines as it takes.
fn unread(keys: &[&str], indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for key in keys {
        if !line.is_empty() && line.len() + key.len() > WIDTH {
            lines.push(format!("{indent}{line} unread"));
            line.clear();
        }
        if !line.is_empty() {
            line += ", ";
        }
        line += key;
    }
    lines.push(format!("{indent}{line} unread"));
    lines
}

/// The names that the project declares for itself, one at the start of a line.
fn declared(root: &Path) -> BTreeSet<String> {
    let sources = crate::project::load(root).unwrap_or_default();
    let lines = sources.values().flat_map(|source| source.lines());
    let name = |line: &str| {
        let end = line.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        line[..end.unwrap_or(line.len())].to_owned()
    };
    lines.map(name).filter(|name| !name.is_empty()).collect()
}

/// Lines that read a place, ready for a record. The names are suggestions, and
/// none repeats a declaration of the project, where a pattern could not use it.
fn choices(types: &[(String, String)], taken: &Decl, own: &BTreeSet<String>) -> Vec<String> {
    let mut used = own.clone();
    used.extend(taken.items.iter().map(|item| item.name.clone()));
    let line = |(path, kind): &(String, String)| {
        let parts: Vec<_> = path.split('.').collect();
        let valid = |name: &str| {
            aiv_transition::valid_name(name) && string_to_keyword(name).is_none() && name.len() < 64
        };
        let last = to_snake_case(parts[parts.len() - 1]).to_string();
        let whole = to_snake_case(&parts.join("_")).to_string();
        let name = [last, whole.clone(), format!("{whole}_value")]
            .into_iter()
            .find(|name| valid(name) && used.insert(name.clone()))
            .unwrap_or_else(|| "NAME".into());
        if name == *path {
            format!("  {name} {kind}")
        } else {
            format!("  {name} {kind} at {path}")
        }
    };
    types.iter().map(line).collect()
}

/// `asked` prints every choice that is still open. A recording prints only what
/// it brought.
pub fn fill(root: &Path, name: &str, asked: bool) -> Result<(), Diagnostic> {
    let parts = named(root, name)?;
    let basis = Basis::draft(root, name, &parts)?;
    let count = basis.samples.iter().filter(|sample| sample.proves).count();
    let lowered = &basis.lowered;
    let (d, decls) = (&lowered.destination, &lowered.decls);
    // A mark on a line that a recording contradicts would call it a claim.
    let wrong = misfits(name, lowered, &basis.samples);
    if !wrong.is_empty() {
        if asked {
            return Err(report(&wrong));
        }
        say("Nothing filled, because the shape does not fit this recording.");
        say_lines(&report(&wrong).message);
        return Ok(());
    }
    let seen = Survey::of(d, decls, &basis.samples, false);
    let source = parts.shape.as_deref().unwrap_or("");
    let mut lines: Vec<Vec<String>> = source.lines().map(|line| vec![line.into()]).collect();
    // A key of the provider becomes a line of the shape only if one can hold it.
    let left = |decl: &str| -> Vec<&str> {
        let keys = seen.extra.keys().filter(|(d, key)| d == decl && holds(key));
        keys.map(|(_, key)| key.as_str()).collect()
    };
    let mark = |line: &mut String, claimed: bool| {
        let bare = line.strip_suffix(" claimed").unwrap_or(line);
        *line = format!("{bare}{}", if claimed { " claimed" } else { "" });
    };

    for decl in decls {
        if !lowered.judged.contains(&decl.name) {
            continue;
        }
        // A claim about the whole, or one for each line that nothing shows.
        // Where nobody has chosen what to read there is nothing to claim yet.
        let reached = seen.decls.contains(&decl.name);
        // The claim of a choice covers its alternatives. One without a field is
        // a statement too.
        let covered = decl.of.as_ref().is_some_and(|of| !seen.decls.contains(of));
        let chosen = decl.of.is_some() || decl.by.is_some();
        let said = !decl.items.is_empty() || chosen && !decl.open;
        mark(&mut lines[decl.line - 1][0], !reached && !covered && said);
        for item in &decl.items {
            let shown = seen.names.contains(&(decl.name.clone(), item.name.clone()));
            mark(&mut lines[item.line - 1][0], reached && !shown);
        }
        let old: BTreeSet<_> = decl.unread.iter().map(|(line, _)| *line).collect();
        for line in &old {
            lines[line - 1].clear();
        }
        let keys = left(&decl.name);
        if !keys.is_empty() {
            let at = old.first().unwrap_or(&decl.end);
            let indent = if decl.of.is_some() { "    " } else { "  " };
            lines[at - 1].extend(unread(&keys, indent));
        }
    }
    // Alternatives that arrived and have no line yet.
    let mut strange = Vec::new();
    for decl in decls.iter().filter(|decl| decl.by.is_some()) {
        let texts = seen
            .unlisted
            .keys()
            .filter(|(choice, _)| *choice == decl.name);
        let (new, odd): (Vec<_>, Vec<_>) = texts.map(|(_, text)| text).partition(|t| writable(t));
        strange.extend(odd.into_iter().map(|text| (decl.name.as_str(), text)));
        let own = decls.iter().filter(|d| d.of.as_ref() == Some(&decl.name));
        let end = own.map(|d| d.end).max().unwrap_or(decl.end).max(decl.end);
        if !new.is_empty() {
            for line in &mut lines[decl.line..end] {
                line.retain(|line| line != "  ?");
            }
        }
        for text in new {
            let keys = left(&format!("{}.{text}", decl.name));
            lines[end - 1].push(format!("  {text}"));
            if !keys.is_empty() {
                lines[end - 1].push("    ?".into());
                lines[end - 1].extend(unread(&keys, "    "));
            }
        }
    }
    // Records that a form names and nobody has declared.
    let known = |name: &str| name.contains('.') || decls.iter().any(|decl| decl.name == name);
    let new: Vec<_> = seen.decls.iter().filter(|name| !known(name)).collect();
    let mut shape: Vec<String> = lines.into_iter().flatten().collect();
    if !new.is_empty() {
        shape.retain(|line| line != "?");
    }
    for name in new.iter().filter(|name| **name != UNSEEN) {
        if !shape.is_empty() {
            shape.push(String::new());
        }
        shape.extend([format!("record {name}"), "  ?".into()]);
        let keys = left(name);
        if !keys.is_empty() {
            shape.extend(unread(&keys, "  "));
        }
    }

    // A status or a header is a claim until a recording shows it.
    let mut files = BTreeMap::from([(place(name, SHAPE), shape)]);
    let forms = [(place(name, FORM), parts.outbound.as_ref())];
    let calls = parts.calls.iter();
    let calls = calls.map(|(call, text)| (place(&format!("{name}.{call}"), FORM), Some(text)));
    for (file, text) in forms.into_iter().chain(calls) {
        let text = text.map_or("", String::as_str);
        files.insert(file, text.lines().map(str::to_owned).collect());
    }
    for stated in lowered.stated.iter().filter(|s| s.claimed == seen.shows(s)) {
        let lines = files
            .get_mut(&stated.row.file)
            .expect("a form that was read");
        let line = &mut lines[stated.row.line - 1];
        let (field, items) = line.split_once(": ").expect("a filled line");
        let bare = stated.row.value.clone();
        let claim = format!("{bare} claimed");
        let (from, to) = if stated.claimed {
            (claim, bare)
        } else {
            (bare, claim)
        };
        let items: Vec<_> = items
            .split(", ")
            .map(|item| if item == from { to.as_str() } else { item })
            .collect();
        *line = format!("{field}: {}", items.join(", "));
    }
    let samples = format!("samples/{name}.toml");
    if basis.samples.iter().any(|sample| sample.unsaid) {
        let text = fs::read_to_string(root.join(&samples))?;
        let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
        for sample in basis.samples.iter().filter(|sample| sample.unsaid) {
            let header = format!("[{}]", sample.name);
            let at = lines.iter().position(|line| line.trim() == header);
            let at = at.ok_or_else(|| {
                Diagnostic::project(
                    "U009",
                    format!(
                        "{samples} · {} · Start this reply with its own table, as {header}.",
                        sample.name
                    ),
                )
            })?;
            lines.insert(at + 1, "origin = \"written\"".into());
        }
        files.insert(samples, lines);
    }
    let mut changed = Vec::new();
    // A destination in a file of the Kit has its forms there.
    let own = root.join(sheet::place(name));
    if let Some((_, old)) = fs::read(&own).ok().and_then(|bytes| file::decode(&bytes)) {
        let mut take = |at: String| file::values(&files.remove(&at).unwrap_or_default());
        let calls = parts.calls.keys();
        let now = file::Sheet {
            fields: take(place(name, FORM)),
            calls: calls
                .map(|call| (call.clone(), take(place(&format!("{name}.{call}"), FORM))))
                .collect(),
        };
        if now != old {
            fs::write(&own, file::encode(name, &now))?;
            changed.push(sheet::place(name));
        }
    }
    for (file, lines) in &files {
        let text = lines.join("\n") + "\n";
        if fs::read_to_string(root.join(file)).ok().as_ref() != Some(&text) {
            fs::write(root.join(file), text)?;
            changed.push(file.clone());
        }
    }

    let from = match count {
        0 => "no recording".into(),
        1 => "1 recording".into(),
        n => format!("{n} recordings"),
    };
    if changed.is_empty() {
        say(format!(
            "Unchanged · the contracts of {name} agree with {from}."
        ));
    } else {
        say(format!("Filled {} from {from}.", changed.join(", ")));
    }
    for lost in evidence::lost(lowered, &basis.samples) {
        say(format!("Lost · {lost}"));
    }
    // What a new reader of the files would find.
    if let Some(parts) = super::load(root)?.remove(name)
        && let Ok(now) = Basis::draft(root, name, &parts)
        && !now.claims.is_empty()
    {
        let claims: Vec<_> = now.claims.iter().map(|row| row.text()).collect();
        say(format!(
            "Claimed, because no recording shows it: {}",
            claims.join(", ")
        ));
    }
    for (choice, text) in strange {
        say(format!(
            "A recording has a text that no line can hold, in {0}: {1}. Name a constructor for any other text, as choice {0} by place or Other.",
            Name(choice),
            short(text)
        ));
    }
    let odd = seen.extra.keys().filter(|(_, key)| !holds(key));
    for (decl, key) in odd.take(8) {
        say(format!(
            "A recording has a key that no line can hold, in {}: {}.",
            Name(decl),
            short(key)
        ));
    }
    let own = declared(root);
    let none = Decl::default();
    for name in &seen.decls {
        let types = seen.types(name);
        let decl = decls.iter().find(|decl| decl.name == *name);
        if name == UNSEEN {
            say(
                "A reply has no name yet. Write one in the form of its call, as reply: Charge, and run this again.",
            );
            continue;
        }
        let decl = decl.unwrap_or(&none);
        let open = decl.items.is_empty();
        let known = |path: &str| {
            decl.unread
                .iter()
                .any(|(_, key)| super::shape::covers(key, path))
        };
        let types: Vec<_> = types
            .into_iter()
            .filter(|(path, _)| asked && open || !known(path))
            .filter(|(path, _)| holds(path))
            .collect();
        if types.is_empty() {
            continue;
        }
        // An alternative has a text of the provider in its name.
        let title = Name(name);
        // A line for an alternative stands one step further in.
        let (what, step) = match name.contains('.') {
            true => ("alternative", "  "),
            false => ("record", ""),
        };
        if open {
            say(format!(
                "{what} {title} · Replace ? with the lines that the program needs, then aivk contract fill."
            ));
        } else {
            say(format!("{what} {title} · new and not read:"));
        }
        for line in choices(&types, decl, &own) {
            say(format!("{step}{line}"));
        }
        for path in seen.keyed(name).into_iter().filter(|path| holds(path)) {
            say(format!(
                "The keys of {} look like data. If they are, start the record of that List with a line for them, as id String key.",
                Name(path)
            ));
        }
        let chooser = seen
            .choosers
            .get(name)
            .filter(|by| open && step.is_empty() && holds(by));
        if let Some(by) = chooser {
            let by = Name(by);
            say(format!(
                "{by} seems to say which form {title} has. If it does, write choice {title} by {by} in place of record {title}, without lines, then aivk contract fill."
            ));
        }
    }
    Ok(())
}
