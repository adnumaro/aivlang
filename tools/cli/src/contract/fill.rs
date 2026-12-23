//! Take from the recordings of a destination what they show. The author names
//! things and decides what to read. Where the provider has a value under another
//! name, the Kit writes the place into the form if there is one such place and no
//! more. A place that somebody gave stays. Only `aivk contract fill` and a new
//! recording do this. `aivk form` writes what somebody gives and nothing else.
use super::{
    FORM, Fault, Parts, TYPES, UNSEEN, evidence,
    evidence::Survey,
    file, hold, judge,
    judge::Judged,
    key, named, place, quote, report, say, say_lines, sheet,
    types::{self, Decl},
};
use crate::Diagnostic;
use aiv_core::{parse::lexer::string_to_keyword, strings::to_snake_case};
use aiv_transition::{body_place, pascal, text_name};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// What the recordings show about names that nobody has said anything about: the
/// name in the form and its value.
pub fn offers(judged: &Judged) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let Some(lowered) = &judged.lowered else {
        return found;
    };
    let seen = &Survey::of(&lowered.destination, &judged.samples);
    let mut take = |name: String, at: &str| {
        found.insert(name, at.to_owned());
    };
    let decls = lowered.decls.iter();
    for decl in decls.filter(|decl| lowered.judged.contains(&decl.name)) {
        if decl.open() {
            // One text in every object, and each is called like a constructor.
            let named = |text: &String| decl.cases.iter().any(|c| types::alike(text, c));
            let texts = seen.texts.get(&decl.name).into_iter().flatten();
            let mut by =
                texts.filter(|(key, texts)| body_place(key).is_some() && texts.iter().all(named));
            if let (Some((key, _)), None) = (by.next(), by.next()) {
                take(format!("{}.by", decl.name), key);
            }
            continue;
        }
        let missing = |name: &str| !seen.names.contains(&(decl.name.clone(), name.to_owned()));
        let items = decl.items.iter();
        for item in items.filter(|item| !item.given && missing(&item.name)) {
            if decl.set {
                let known = |text: &str| decl.items.iter().any(|item| item.name == text);
                let own = seen
                    .names
                    .iter()
                    .filter(|(d, text)| *d == decl.name && !known(text));
                let mut alike =
                    own.filter(|(_, t)| types::alike(t, &item.constructor) && text_name(t));
                if let (Some((_, text)), None) = (alike.next(), alike.next()) {
                    take(format!("{}.{}", decl.name, item.constructor), text);
                }
            } else if item.place == types::Place::Body(None)
                && let [(path, _)] = &evidence::ends(seen, &decl.name, &item.name)[..]
            {
                take(format!("{}.{}", decl.title(), item.name), path);
            }
        }
        // An alternative that did not arrive under the text of its name.
        if let Some(of) = decl.of.as_ref().filter(|_| !decl.given)
            && !seen.decls.contains(&decl.name)
        {
            let texts = seen.unlisted.iter().filter(|((choice, _), _)| choice == of);
            let mut alike = texts
                .filter(|((_, text), _)| types::alike(text, &decl.constructor) && text_name(text));
            if let (Some(((_, text), _)), None) = (alike.next(), alike.next()) {
                take(decl.title(), text);
            }
        }
    }
    found
}

/// The places whose field or type nobody declares any more.
fn lost(name: &str, parts: &Parts) -> Vec<String> {
    let (Some(sheet), Some(source)) = (&parts.sheet, &parts.types) else {
        return Vec::new();
    };
    let (decls, found) = types::read(name, source, sheet);
    if found.iter().any(Fault::is_wrong) {
        return Vec::new();
    }
    // Somebody can give the places of a type before its declaration.
    let bases = decls.iter().flat_map(|decl| &decl.items);
    let mut wanted: BTreeSet<_> = bases.map(|item| item.base.as_str()).collect();
    let replies = sheet.calls().iter();
    wanted.extend(replies.filter_map(|call| sheet.get(&format!("{call}.reply"))));
    wanted.extend(sheet.get("error"));
    let gone = |own: &&String| {
        let ty = own.split('.').next().unwrap_or("");
        match decls.iter().any(|decl| decl.name == ty) {
            true => types::names(ty, &decls).iter().all(|n| n.name != **own),
            false => !wanted.contains(ty),
        }
    };
    sheet.places().keys().filter(gone).cloned().collect()
}

/// What the Kit puts into a form by itself.
#[derive(Default)]
struct Taken {
    places: BTreeMap<String, String>,
    dropped: Vec<String>,
}

/// Put into the sheet what the recordings show. One place can uncover the next, so
/// it goes on until nothing is new.
fn take(name: &str, parts: &mut Parts) -> Taken {
    let mut taken = Taken::default();
    let Some(mut sheet) = parts.sheet.clone() else {
        return taken;
    };
    for own in lost(name, parts) {
        sheet.forget(&own);
        taken.dropped.push(own);
    }
    parts.sheet = Some(sheet.clone());
    // A type is at most six deep.
    for _ in 0..6 {
        let mut new = offers(&judge(name, parts));
        new.retain(|own, at| sheet.set(own, at).is_ok());
        if new.is_empty() {
            break;
        }
        parts.sheet = Some(sheet.clone());
        taken.places.extend(new);
    }
    taken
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
            aiv_transition::service_name(name) && string_to_keyword(name).is_none() && name != "by"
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
        places.partition(|(path, kind)| body_place(path).is_some() && typed(kind));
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
    if fields.is_empty() {
        say(format!(
            "{of} is not declared, and no field can read what {first} has."
        ));
    } else {
        say(format!(
            "{of} is not declared. Keep what the program reads of {first}, in {}:",
            place(name, TYPES)
        ));
        say(types::declaration(of, &fields));
    }
    let odd = odd.iter().take(8);
    let odd: Vec<_> = odd
        .map(|(path, kind)| format!("{} {kind}", key(path)))
        .collect();
    if !odd.is_empty() {
        say(format!("No type fits: {}", odd.join(", ")));
    }
    for (path, inner) in keyed {
        say(format!(
            "The keys of {path} look like data. If they are, one field of {inner} gets the place {{key}}, as aivk form {name} {inner}.id={{key}}."
        ));
    }
    let texts = seen.texts.get(of).into_iter().flatten();
    let telling = |key: &&String| {
        ["type", "kind"]
            .iter()
            .any(|w| key.to_lowercase().ends_with(w))
    };
    for (key, texts) in texts.filter(|(key, texts)| telling(key) && texts.len() > 1) {
        let texts: Vec<_> = texts
            .iter()
            .take(8)
            .map(|text| quote(text).to_string())
            .collect();
        say(format!(
            "{} can be {}. If each comes with fields of its own, declare a constructor for each.",
            self::key(key),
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
        .map(|(path, _)| format!("{} {}", key(path), kinds[path]))
        .collect();
    (!new.is_empty()).then(|| new.join(", "))
}

/// `new` is the recording that was just made. Then a contradiction is news and no
/// failure, because the recording stays.
pub fn fill(root: &Path, name: &str, new: Option<&str>) -> Result<(), Diagnostic> {
    let held = hold(root)?;
    let mut parts = named(root, name)?;
    let before = parts.sheet.clone();
    let taken = take(name, &mut parts);
    let judged = judge(name, &parts);
    if let Some(why) = judged.unread {
        return Err(why);
    }
    // What is left beside a destination is what a recording contradicts.
    let wrong = judged.faults.iter().filter(|f| f.is_wrong()).cloned();
    let wrong: Vec<_> = wrong.collect();
    let (Some(lowered), Some(sheet)) = (judged.lowered, &parts.sheet) else {
        let report = report(if wrong.is_empty() {
            &judged.faults
        } else {
            &wrong
        });
        // The recording that was just made stays, whatever the contract says.
        if new.is_none() {
            return Err(report);
        }
        say_lines(&report.message);
        return Ok(());
    };
    let writes = parts.sheet != before;
    if !writes && !wrong.is_empty() && new.is_none() {
        return Err(report(&wrong));
    }
    if writes {
        held.put(&place(name, FORM), file::write(name, sheet))?;
        for own in &taken.dropped {
            say(format!("{own} · dropped, the types have no such name."));
        }
    }
    let samples = judged.samples;
    let count = samples.iter().filter(|sample| sample.proves).count();
    let from = match count {
        0 => "no recording".into(),
        1 => "1 recording".into(),
        n => format!("{n} recordings"),
    };
    if writes && !taken.places.is_empty() {
        say(format!("Filled {} from {from}:", place(name, FORM)));
        let showing = evidence::showing(&lowered, &samples);
        for (own, at) in &taken.places {
            say(format!("{own}={at}{}", sheet::shown_by(showing.get(own))));
        }
    } else if new.is_none() && !writes {
        say(format!("Unchanged · {name} has what {from} can show."));
    }
    if let Some(at) = evidence::elsewhere(&samples) {
        say(format!(
            "The recordings are of {at}, and the contract names another host or port. They show nothing here."
        ));
    }
    let seen = Survey::of(&lowered.destination, &samples);
    let known = |name: &str| name.contains('.') || lowered.decls.iter().any(|d| d.name == name);
    let mut declared = types::declared(&lowered.decls);
    for of in seen.decls.iter().filter(|of| !known(of)) {
        if of == UNSEEN {
            say(format!(
                "A reply has no name yet. Give one, as aivk form {name} CALL.reply=Charge, and run aivk contract fill {name}."
            ));
        } else {
            suggest(root, name, of, &seen, &mut declared);
        }
    }
    for decl in lowered.decls.iter().filter(|_| new.is_some()) {
        if let Some(list) = unread(&seen, decl, new) {
            say(format!("New and not read by {} · {list}", decl.title()));
        }
    }
    if !wrong.is_empty() {
        sheet::contradicted(&wrong);
        return Ok(());
    }
    for lost in &judged.lost {
        say(format!("Lost · {lost}"));
    }
    if !judged.claims.is_empty() {
        let claims: Vec<_> = judged.claims.iter().map(|row| row.text()).collect();
        say(format!(
            "Claimed, because no recording shows it: {}",
            claims.join(", ")
        ));
    }
    if sheet.rows().iter().any(|(_, _, value)| value.is_none()) {
        sheet::left(name, sheet, false);
    }
    Ok(())
}
