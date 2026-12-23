//! Take from the recordings of a destination what they show. The author names
//! things and decides what to read. Where the provider has a value under another
//! name, the Kit writes the place into the form with the recording that shows it,
//! if there is one such place and no more. A place that somebody gave stays.
use super::{
    Basis, FORM, Lowered, Parts, TYPES, UNSEEN, evidence,
    evidence::Survey,
    file, lower, named, place, report, say, say_lines, short,
    types::{self, Decl},
    write,
};
use crate::Diagnostic;
use aiv_core::{parse::lexer::string_to_keyword, strings::to_snake_case};
use aiv_transition::{pascal, show::Name};
use file::Given;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// What the recordings show about names that nobody has said anything about.
fn shown(lowered: &Lowered, seen: &Survey) -> BTreeMap<String, Given> {
    let mut found = BTreeMap::new();
    let mut take = |name: String, at: &str, from: &str| {
        let (at, from) = (at.to_owned(), Some(from.to_owned()));
        found.insert(name, Given { at, from });
    };
    let decls = lowered.decls.iter();
    for decl in decls.filter(|decl| lowered.judged.contains(&decl.name)) {
        let first = seen.first.get(&decl.name).map_or("", String::as_str);
        if !decl.open.is_empty() {
            // One text in every object, and each is called like a constructor.
            let named = |text: &String| decl.open.iter().any(|c| types::alike(text, c));
            let texts = seen.texts.get(&decl.name).into_iter().flatten();
            let mut by = texts.filter(|(key, texts)| types::body(key) && texts.iter().all(named));
            if let (Some((key, _)), None) = (by.next(), by.next()) {
                take(format!("{}.by", decl.name), key, first);
            }
            continue;
        }
        let missing = |name: &str| !seen.names.contains(&(decl.name.clone(), name.to_owned()));
        for item in decl
            .items
            .iter()
            .filter(|item| !item.given && missing(&item.name))
        {
            if decl.set {
                let known = |text: &str| decl.items.iter().any(|item| item.name == text);
                let own = seen
                    .names
                    .iter()
                    .filter(|(d, text)| *d == decl.name && !known(text));
                let mut alike =
                    own.filter(|(_, t)| types::alike(t, &item.constructor) && types::text(t));
                if let (Some((_, text)), None) = (alike.next(), alike.next()) {
                    take(format!("{}.{}", decl.name, item.constructor), text, first);
                }
            } else if item.place == types::Place::Body(None)
                && let [(path, from)] = &evidence::ends(seen, &decl.name, &item.name)[..]
            {
                take(format!("{}.{}", decl.title(), item.name), path, from);
            }
        }
        // An alternative that did not arrive under the text of its name.
        if let Some(of) = decl.of.as_ref().filter(|_| !decl.given)
            && !seen.decls.contains(&decl.name)
        {
            let texts = seen.unlisted.iter().filter(|((choice, _), _)| choice == of);
            let mut alike = texts.filter(|((_, text), _)| {
                types::alike(text, &decl.constructor) && types::text(text)
            });
            if let (Some(((_, text), from)), None) = (alike.next(), alike.next()) {
                take(decl.title(), text, from);
            }
        }
    }
    found
}

/// What the Kit wrote into a form by itself.
#[derive(Default)]
pub struct Taken {
    pub places: BTreeMap<String, Given>,
    dropped: bool,
}

/// Write into the form what the recordings show, and return it. One place can
/// uncover the next, so it goes on until nothing is new.
pub fn take(root: &Path, name: &str, parts: &mut Parts) -> Result<Taken, Diagnostic> {
    let mut taken = Taken::default();
    let Some(mut sheet) = parts.sheet.clone() else {
        return Ok(taken);
    };
    let before = sheet.clone();
    let mut drop = |sheet: &mut file::Sheet, own: String, why: &str| {
        sheet.places.remove(&own);
        taken.dropped = true;
        say(format!("{own} · dropped, {why}."));
    };
    // What nobody declares any more, where the types can be read.
    let source = parts.types.as_deref().unwrap_or("");
    let (decls, wrong) = types::read(name, source, &sheet, true);
    let lost = sheet.places.keys().filter(|own| !types::knows(own, &decls));
    let lost: Vec<_> = lost.filter(|_| wrong.is_empty()).cloned().collect();
    for own in lost {
        drop(&mut sheet, own, "the types have no such name");
    }
    parts.sheet = Some(sheet.clone());
    if let Ok(lowered) = lower(name, parts, true) {
        let samples = evidence::samples(name, parts.samples.as_deref(), &lowered.destination)?;
        for own in evidence::forged(&lowered, &samples, &sheet.places) {
            drop(&mut sheet, own, "its recording does not show it");
        }
        parts.sheet = Some(sheet.clone());
    }
    // A type is at most six deep.
    for _ in 0..6 {
        let Ok(lowered) = lower(name, parts, true) else {
            break;
        };
        let samples = evidence::samples(name, parts.samples.as_deref(), &lowered.destination)?;
        let mut new = shown(&lowered, &Survey::of(&lowered.destination, &samples));
        for given in new.values_mut() {
            let from = samples
                .iter()
                .find(|s| Some(&s.name) == given.from.as_ref());
            given.from = from.map(|sample| sample.mark.clone());
        }
        if new.is_empty() {
            break;
        }
        sheet.places.extend(new.clone());
        parts.sheet = Some(sheet.clone());
        taken.places.extend(new);
    }
    if sheet != before {
        write(root, &place(name, FORM), file::encode(name, &sheet))?;
    }
    Ok(taken)
}

/// One line for each place, in the spelling that gives it. `marks` has the names
/// of the recordings. Without it nobody knows them, as for a file of git.
pub fn tell(places: &BTreeMap<String, Given>, marks: Option<&BTreeMap<String, String>>) {
    for (name, given) in places {
        say(format!("{name}={}{}", given.at, origin(given, marks)));
    }
}

/// Where the Kit took a place from. An author who gave it says nothing.
pub fn origin(given: &Given, marks: Option<&BTreeMap<String, String>>) -> String {
    let Some(mark) = &given.from else {
        return String::new();
    };
    let short = &mark[..8];
    match marks.map(|marks| marks.get(mark)) {
        Some(Some(name)) => format!(" · from {name}"),
        Some(None) => format!(" · from recording {short}, which is gone"),
        None => format!(" · from recording {short}"),
    }
}

/// The names that the project declares for itself, one at the start of a line.
fn names(root: &Path) -> BTreeSet<String> {
    let sources = crate::project::load(root).unwrap_or_default();
    let lines = sources.values().flat_map(|source| source.lines());
    let name = |line: &str| {
        let end = line.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        line[..end.unwrap_or(line.len())].to_owned()
    };
    lines.map(name).filter(|name| !name.is_empty()).collect()
}

/// A field for each place, called like its last key where that is free. None
/// repeats a declaration of the project, where a pattern could not use it.
fn fields(places: &[(String, String)], own: &BTreeSet<String>) -> Vec<(String, String)> {
    let mut used = own.clone();
    let field = |(path, kind): &(String, String)| {
        let valid = |name: &str| {
            aiv_transition::valid_name(name) && string_to_keyword(name).is_none() && name.len() < 64
        };
        let last = path.rsplit('.').next().unwrap_or("");
        let whole = to_snake_case(&path.replace('.', "_")).to_string();
        let name = [to_snake_case(last).to_string(), whole]
            .into_iter()
            .find(|name| valid(name) && used.insert(name.clone()))?;
        Some((name, kind.clone()))
    };
    places.iter().filter_map(field).collect()
}

/// A name for the objects of a list, which get a type of their own. The next fill
/// says what is in it.
fn inner(of: &str, path: &str, types: &mut BTreeSet<String>) -> String {
    let own = pascal(path.rsplit('.').next().unwrap_or(""));
    let longer = [own.clone(), format!("{of}{own}")].into_iter();
    let longer = longer.chain((2..).map(|n| format!("{of}{own}{n}")));
    let mut free = longer.filter(|name| aiv_transition::type_name(name) || name.len() > 64);
    free.find(|name| types.insert(name.clone()))
        .expect("a number that is free")
}

/// Whether the words for a place are a type that a declaration can hold.
fn typed(kind: &str) -> bool {
    let known = [
        "List", "Result", "Nil", "String", "Int", "Bool", "Record", "",
    ];
    let mut words = kind.split(|c: char| !c.is_ascii_alphanumeric());
    words.all(|word| known.contains(&word))
}

/// The declaration of a type that nobody has written, from what arrived.
pub fn suggest(root: &Path, name: &str, of: &str, seen: &Survey, declared: &mut BTreeSet<String>) {
    declared.insert(of.into());
    let places = seen.types(of).into_iter();
    let (mut good, odd): (Vec<_>, Vec<_>) =
        places.partition(|(path, kind)| types::body(path) && typed(kind));
    let mut keyed = Vec::new();
    for (path, kind) in good.iter_mut().filter(|(_, kind)| kind.contains("Record")) {
        let inner = inner(of, path, declared);
        *kind = kind.replace("Record", &inner);
        if seen.keyed(of).contains(&path.as_str()) {
            keyed.push((path.clone(), inner));
        }
    }
    let fields = fields(&good, &names(root));
    let first = seen.first.get(of).map_or("", String::as_str);
    let of = Name(of);
    if fields.is_empty() {
        say(format!(
            "{of} is not declared, and no field can read what {first} has."
        ));
    } else {
        say(format!(
            "{of} is not declared. Keep what the program reads of {first}, in {}:",
            place(name, TYPES)
        ));
        say(types::declaration(&of.to_string(), &fields));
    }
    let odd = odd.iter().take(8);
    let odd: Vec<_> = odd
        .map(|(path, kind)| format!("{} {kind}", Name(path)))
        .collect();
    if !odd.is_empty() {
        say(format!("No type fits: {}", odd.join(", ")));
    }
    for (path, inner) in keyed {
        say(format!(
            "The keys of {path} look like data. If they are, one field of {inner} gets the place {{key}}, as aivk form {name}.{inner} id={{key}}."
        ));
    }
    let texts = seen.texts.get(of.0).into_iter().flatten();
    let telling = |key: &&String| {
        ["type", "kind"]
            .iter()
            .any(|w| key.to_lowercase().ends_with(w))
    };
    for (key, texts) in texts.filter(|(key, texts)| telling(key) && texts.len() > 1) {
        let texts: Vec<_> = texts.iter().take(8).map(|text| short(text)).collect();
        say(format!(
            "{} can be {}. If each comes with fields of its own, declare a constructor for each.",
            Name(key),
            texts.join(", ")
        ));
    }
}

/// What a type of the author does not read, of all recordings or of one.
pub fn unread(seen: &Survey, decl: &Decl, of: Option<&str>) -> Option<String> {
    let kinds: BTreeMap<_, _> = seen.types(&decl.name).into_iter().collect();
    let new = seen.unread(&decl.name).into_iter();
    let new = new.filter(|(_, from)| of.is_none_or(|of| of == *from));
    let new: Vec<_> = new
        .map(|(path, _)| format!("{} {}", Name(path), kinds[path]))
        .collect();
    (!new.is_empty()).then(|| new.join(", "))
}

/// `new` is the recording that was just made. Then a contradiction is news and no
/// failure, because the recording stays.
pub fn fill(root: &Path, name: &str, new: Option<&str>) -> Result<(), Diagnostic> {
    let mut parts = named(root, name)?;
    let taken = take(root, name, &mut parts)?;
    let basis = Basis::draft(root, name, &parts)?;
    let count = basis.samples.iter().filter(|sample| sample.proves).count();
    let from = match count {
        0 => "no recording".into(),
        1 => "1 recording".into(),
        n => format!("{n} recordings"),
    };
    if !taken.places.is_empty() {
        say(format!("Filled {} from {from}:", place(name, FORM)));
        tell(&taken.places, Some(&evidence::marks(&basis.samples)));
    } else if new.is_none() && !taken.dropped {
        say(format!("Unchanged · {name} has what {from} can show."));
    }
    if let Some(at) = evidence::elsewhere(&basis.samples) {
        say(format!(
            "The recordings are of {at}, and the contract names another host or port. They show nothing here."
        ));
    }
    let seen = Survey::of(&basis.lowered.destination, &basis.samples);
    let known =
        |name: &str| name.contains('.') || basis.lowered.decls.iter().any(|d| d.name == name);
    let mut declared = types::declared(&basis.lowered.decls);
    for of in seen.decls.iter().filter(|of| !known(of)) {
        if of == UNSEEN {
            say(format!(
                "A reply has no name yet. Give one, as aivk form {name}.CALL reply=Charge, and run aivk contract fill {name}."
            ));
        } else {
            suggest(root, name, of, &seen, &mut declared);
        }
    }
    for decl in basis.lowered.decls.iter().filter(|_| new.is_some()) {
        if let Some(list) = unread(&seen, decl, new) {
            say(format!("New and not read by {} · {list}", decl.title()));
        }
    }
    if !basis.issues.is_empty() {
        let report = report(&basis.issues);
        if new.is_none() {
            return Err(report);
        }
        say_lines(&report.message);
        return Ok(());
    }
    for lost in &basis.lost {
        say(format!("Lost · {lost}"));
    }
    if !basis.claims.is_empty() {
        let claims: Vec<_> = basis.claims.iter().map(|row| row.text()).collect();
        say(format!(
            "Claimed, because no recording shows it: {}",
            claims.join(", ")
        ));
    }
    Ok(())
}
