//! What an author sees of a form and how one is filled. The Kit lists the
//! fields in their order, each with its value or with what it takes. It tells
//! the details of one when somebody asks. The author gives values, and the Kit
//! checks them and writes the file. There is no line to delete and no place for a
//! field that nobody defined.
use super::file::{self, Given, Sheet, Values};
use super::types::{self, About, Decl, Item, Named};
use super::{
    Basis, CALL, FORM, OUTBOUND, Problem, TYPES,
    evidence::{self, Survey},
    fill, form, load, place, problem, report, say,
};
use crate::{Diagnostic, infra::identifier};
use aiv_transition::{
    Call, input_type,
    show::{Message, Name},
};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

fn wrong(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U000", why)
}

/// One line for each field, in the spelling that fills it.
fn list(kind: &str, values: &Values, before: &str, only: impl Fn(usize) -> bool) {
    let fields = form::fields(kind).iter().zip(values).enumerate();
    for (_, (field, value)) in fields.filter(|(i, _)| only(*i)) {
        say(match value {
            Some(value) => format!("{before}{}={value}", field.name),
            None => format!("{before}{}=? {}", field.name, field.takes()),
        });
    }
}

/// The fields that nobody has filled when a form is new.
fn blank(kind: &str, call: Option<&str>) -> Values {
    let known = |field: &form::Field| match (field.name, call) {
        // The program already names the inputs of a call.
        ("inputs", Some(call)) => Some(input_type(call)),
        _ => (field.start != "?").then(|| field.start.into()),
    };
    form::fields(kind).iter().map(known).collect()
}

/// What the file says about one field, or the Kit where there is no file yet.
fn details(name: &str, kind: &str, told: Option<&Value>, asked: &str) -> Result<(), Diagnostic> {
    let Some(field) = form::fields(kind).iter().find(|field| field.name == asked) else {
        return Err(report(&[(place(name, FORM), unknown(kind, asked))]));
    };
    let told = told.and_then(|fields| {
        let mut fields = fields.as_array()?.iter();
        fields.find(|found| found["name"] == asked)
    });
    let text = |key: &str, known: &str| {
        let found = told.and_then(|field| field[key].as_str());
        found.unwrap_or(known).to_owned()
    };
    say(format!("{asked} · {}", text("takes", &field.takes())));
    // The file can hold any words, so each line begins with one of the Kit.
    say(format!("Details: {}", text("details", field.details)));
    say(format!(
        "Example: {asked}={}",
        text("example", field.example)
    ));
    if let Some(value) = told.and_then(|field| field["value"].as_str()) {
        say(format!("Now: {asked}={value}"));
    }
    Ok(())
}

fn unknown(kind: &str, field: &str) -> Problem {
    let names: Vec<_> = form::fields(kind).iter().map(|f| f.name).collect();
    let why = format!(
        "There is no such field. The fields are {}.",
        names.join(", ")
    );
    problem("U002", 0, field, why)
}

pub fn sheet(root: &Path, name: &str, given: &[String], remove: bool) -> Result<(), Diagnostic> {
    // A file by its place, as git hands over an earlier version of one.
    if given.is_empty() && !remove && Path::new(name).is_file() {
        let (_, sheet) = file::decode(&fs::read(name)?).ok_or_else(|| damaged(name))?;
        list(OUTBOUND, &sheet.fields, "", |_| true);
        for (call, values) in &sheet.calls {
            list(CALL, values, &format!("{call}."), |_| true);
        }
        fill::tell(&sheet.places, None);
        return Ok(());
    }
    let (destination, call) = match name.split_once('.') {
        Some((destination, call)) => (destination, Some(call)),
        None => (name, None),
    };
    let ty = call.filter(|name| types::nominal(name));
    if !identifier(destination) || !call.is_none_or(identifier) && ty.is_none() {
        return Err(wrong(
            "Name a destination with one lowercase identifier, as gateway, a call with its destination, as gateway.charge, or a type, as gateway.Charge.",
        ));
    }
    let (at, file) = (
        place(destination, FORM),
        root.join(place(destination, FORM)),
    );
    let (told, mut sheet) = match fs::read(&file) {
        Ok(bytes) => match (file::open(&bytes), file::decode(&bytes)) {
            (told, Some((found, sheet))) if found == destination => (told, sheet),
            _ => return Err(damaged(&at)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let fields = blank(OUTBOUND, None);
            (
                None,
                Sheet {
                    fields,
                    ..Sheet::default()
                },
            )
        }
        Err(e) => return Err(e.into()),
    };
    if let Some(ty) = ty {
        if remove {
            return Err(wrong("Remove a type in its own file."));
        }
        return typed(root, destination, ty, given, sheet);
    }
    if remove {
        // A field belongs to the definition. A call is the author's.
        let gone = call.filter(|_| given.is_empty());
        if gone.and_then(|call| sheet.calls.remove(call)).is_none() {
            return Err(wrong(
                "Name one call to remove, as aivk form gateway.charge --remove.",
            ));
        }
        fs::write(&file, file::encode(destination, &sheet))?;
        say(format!("{name} · removed."));
        return Ok(());
    }
    let kind = if call.is_some() { CALL } else { OUTBOUND };
    let fields = form::fields(kind);
    let values = match call {
        Some(call) => sheet
            .calls
            .get(call)
            .cloned()
            .unwrap_or_else(|| blank(CALL, Some(call))),
        None => sheet.fields.clone(),
    };
    if given.is_empty() {
        list(kind, &values, "", |_| true);
        if call.is_none() {
            fill::tell(&sheet.places, Some(&marks(root, destination)));
        }
        let calls: Vec<_> = sheet
            .calls
            .keys()
            .map(|call| format!("{destination}.{call}"))
            .collect();
        if values.contains(&None) {
            say(format!(
                "Fill in one command: aivk form {name} {}=.. Ask about a field: aivk form {name} {}. An operator approves all but {}.",
                fields[0].name,
                fields[0].name,
                form::open_names(fields)
            ));
        } else if call.is_none() {
            say(match calls.is_empty() {
                true => format!("No call yet. Next: aivk form {name}.CALL"),
                false => format!("Calls: {}", calls.join(", ")),
            });
        }
        return Ok(());
    }
    if given.iter().all(|text| !text.contains('=')) {
        let told = told.as_ref().and_then(|whole| match call {
            Some(call) => {
                let mut calls = whole["calls"].as_array()?.iter();
                Some(&calls.find(|found| found["name"] == call)?["fields"])
            }
            None => Some(&whole["fields"]),
        });
        return given
            .iter()
            .try_for_each(|asked| details(destination, kind, told, asked));
    }

    let mut values = values;
    let mut found: Vec<(String, Problem)> = Vec::new();
    let (mut seen, mut refused) = (Vec::new(), Vec::new());
    for text in given {
        let (field, value) = text.split_once('=').unwrap_or((text, ""));
        let Some(i) = fields.iter().position(|f| f.name == field) else {
            found.push((at.clone(), unknown(kind, field)));
            continue;
        };
        if seen.contains(&i) {
            found.push((at.clone(), problem("U002", 0, field, "Given twice.")));
            continue;
        }
        seen.push(i);
        match form::judge(&fields[i], value) {
            Ok(value) => values[i] = Some(value),
            Err(why) => {
                refused.push(i);
                found.push((at.clone(), why));
            }
        }
    }
    // What is right stays, so the author gives only the rest again.
    let open = fields.iter().zip(&values).filter(|(_, v)| v.is_none());
    let open: Vec<_> = open.map(|(field, _)| field.name).collect();
    match call {
        Some(call) => drop(sheet.calls.insert(call.into(), values.clone())),
        None => sheet.fields = values.clone(),
    }
    fs::create_dir_all(file.parent().expect("a folder of contracts/"))?;
    fs::write(&file, file::encode(destination, &sheet))?;
    let all = values.len();
    say(match open.is_empty() {
        true => format!("{name} · {all} of {all} filled."),
        false => format!(
            "{name} · {} of {all} filled · left: {}",
            all - open.len(),
            open.join(", ")
        ),
    });
    // The reason below says what a refused one takes.
    list(kind, &values, "", |i| {
        values[i].is_none() && !refused.contains(&i)
    });
    taken(root, destination)?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(report(&found))
    }
}

/// A call as a program writes it, with a row for each outcome. It checks as it
/// stands, so an author changes it and does not guess.
pub fn usage(root: &Path, name: &str) -> Result<(), Diagnostic> {
    let (destination, call) = name.split_once('.').unwrap_or((name, ""));
    let parts = super::named(root, destination)?;
    let lowered = super::lower(destination, &parts, false)?;
    let d = &lowered.destination;
    let Some(spec) = d.calls.get(call) else {
        return Err(wrong("Name one call, as aivk form gateway.charge --use."));
    };
    let record = input_type(call);
    let inputs = lowered.decls.iter().find(|decl| decl.name == record);
    let inputs = inputs.map_or(&[][..], |decl| &decl.items);
    let given = inputs
        .iter()
        .map(|item| match spec.distinct.get(&item.name) {
            Some(own) => format!("{destination}.{own}({})", item.name),
            None => item.name.clone(),
        });
    let given: Vec<_> = given.collect();
    let names: String = inputs
        .iter()
        .map(|item| format!(" {}", item.name))
        .collect();
    // One text of the record, so that the row shows how to read it.
    let reads = |ty: &str, name: &str| {
        let decl = lowered.decls.iter().find(|decl| decl.name == ty);
        let mut items = decl.into_iter().flat_map(|decl| &decl.items);
        let text = items.find(|item| item.single() && item.base == "String");
        text.map(|item| (name.to_owned(), format!("{name}.{}", item.name)))
    };
    let blank = |text: &str| ("_".to_owned(), format!("{text:?}"));
    let text = reads(&spec.reply, "reply");
    let states = states(destination, call, spec, &lowered.decls, text.as_ref());
    let (reply, answered) = match &states {
        Some((name, _)) => ("reply".into(), format!("{name}(reply)")),
        None => text.unwrap_or_else(|| blank("answered")),
    };
    let error = d.error.as_deref();
    let problem = error.and_then(|error| reads(error, "problem"));
    let (problem, refused) = problem.unwrap_or_else(|| blank("refused"));
    let error = error.map_or("Nil".into(), |error| format!("{destination}.{error}"));
    for line in [
        format!(
            "In aiv.toml the module that calls it needs grants = [\"Http<{destination}>\"]. That brings {destination} and outbound, without an import. A function that also prints declares !Http<{destination}>,Print."
        ),
        format!("{call}{names}!Http<{destination}> ="),
        format!("  let result = {destination}.{call}({})", given.join(",")),
        format!("  {call}_told(result)"),
        String::new(),
        format!(
            "{call}_told result:outbound.Outcome({destination}.{},{error}) = case result",
            spec.reply
        ),
        format!("  outbound.Answered({reply}, _) -> {answered}"),
        format!("  outbound.Refused(_, {problem}, _) -> {refused}"),
        "  outbound.Unsent(_) -> \"not sent\"".into(),
        "  outbound.Unknown(_, _) -> \"unknown\"".into(),
    ] {
        say(line);
    }
    for line in states.into_iter().flat_map(|(_, lines)| lines) {
        say(line);
    }
    Ok(())
}

/// An answer is no success: a charge can arrive with the state Failed. So the
/// example of a reply that has a state asks for each one. The name of that
/// function, and its lines.
fn states(
    destination: &str,
    call: &str,
    spec: &Call,
    decls: &[Decl],
    text: Option<&(String, String)>,
) -> Option<(String, Vec<String>)> {
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    let state = |item: &&Item| {
        item.single() && find(&item.base).is_some_and(|decl| decl.set || decl.by.is_some())
    };
    let item = find(&spec.reply)?.items.iter().find(state)?;
    let decl = find(&item.base)?;
    let set = decl.items.iter().map(|item| (item.constructor.clone(), 0));
    let cases = decls.iter().filter(|d| d.of.as_ref() == Some(&decl.name));
    let cases = cases.map(|case| (case.constructor.clone(), case.items.len()));
    let other = decl.by.as_ref().and_then(|(_, other)| other.clone());
    let name = format!("{call}_{}", item.name);
    let mut lines = vec![
        String::new(),
        format!(
            "{name} reply:{destination}.{} = case reply.{}",
            spec.reply, item.name
        ),
    ];
    let rest = text.map_or(String::new(), |(_, read)| format!(" <> {read}"));
    for (constructor, fields) in set.chain(cases).chain(other.map(|name| (name, 1))) {
        let fields = match fields {
            0 => String::new(),
            n => format!("({})", vec!["_"; n].join(", ")),
        };
        let word = types::text_of(&constructor);
        let word = if rest.is_empty() { word } else { word + " " };
        lines.push(format!(
            "  {destination}.{constructor}{fields} -> {word:?}{rest}"
        ));
    }
    Some((name, lines))
}

/// What the recordings show now that the form says more.
fn taken(root: &Path, name: &str) -> Result<(), Diagnostic> {
    if let Some(mut parts) = load(root)?.remove(name) {
        let taken = fill::take(root, name, &mut parts)?;
        fill::tell(&taken, Some(&marks(root, name)));
    }
    Ok(())
}

/// The recordings of a destination by their marks. A form that is not filled yet
/// has none that count.
fn marks(root: &Path, name: &str) -> BTreeMap<String, String> {
    let parts = load(root).ok().and_then(|mut all| all.remove(name));
    let basis = parts.and_then(|parts| Basis::draft(root, name, &parts).ok());
    basis.map_or(BTreeMap::new(), |basis| evidence::marks(&basis.samples))
}

/// The names of one type: where the provider has each field, and its text for
/// each constructor. The types themselves are in their own file.
fn typed(
    root: &Path,
    name: &str,
    ty: &str,
    given: &[String],
    mut sheet: Sheet,
) -> Result<(), Diagnostic> {
    let data = place(name, TYPES);
    let mut parts = load(root)?.remove(name).unwrap_or_default();
    let source = parts.types.clone().unwrap_or_default();
    let read = |sheet: &Sheet| {
        let (decls, wrong) = types::read(name, &source, sheet, true);
        let wrong = wrong.into_iter().filter(|wrong| !wrong.form);
        let wrong: Vec<_> = wrong.map(|wrong| (data.clone(), wrong.problem)).collect();
        match wrong.is_empty() {
            true => Ok(decls),
            false => Err(report(&wrong)),
        }
    };
    let decls = read(&sheet)?;
    let seen = Basis::draft(root, name, &parts).ok();
    let seen = seen.map(|b| Survey::of(&b.lowered.destination, &b.samples));
    let Some(decl) = decls.iter().find(|decl| decl.name == ty) else {
        if let Some(seen) = seen.filter(|seen| seen.first.contains_key(ty)) {
            fill::suggest(root, name, ty, &seen, &mut types::declared(&decls));
            return Ok(());
        }
        return Err(wrong(format!("{data} declares no {ty}.")));
    };
    let names = types::names(ty, &decls);
    if names.is_empty() {
        let why = format!("{ty} wraps one value, and the field that has it has the place.");
        return Err(wrong(why));
    }
    if given.is_empty() {
        let recorded = marks(root, name);
        for Named {
            name, about, now, ..
        } in &names
        {
            let given = sheet.places.get(&format!("{ty}.{name}"));
            let from = given.map_or(String::new(), |given| fill::origin(given, Some(&recorded)));
            say(match (about, now) {
                (About::Path, _) => format!("{name} · in the path of its call"),
                (About::Field(field), None) => format!("{name}=? {}", field.takes()),
                (About::Field(_), Some(now)) => format!("{name}={now}{from}"),
            });
        }
        let cases = decls.iter().filter(|d| d.of.as_deref() == Some(ty));
        for decl in cases.chain([decl]) {
            let unread = seen
                .as_ref()
                .and_then(|seen| fill::unread(seen, decl, None));
            if let Some(unread) = unread {
                say(format!("Not read by {} · {unread}", decl.title()));
            }
        }
        return Ok(());
    }
    if given.iter().all(|text| !text.contains('=')) {
        for asked in given {
            let known = names.iter().find(|known| known.name == *asked);
            let known = known.ok_or_else(|| none(name, ty, asked, &names))?;
            match &known.about {
                About::Path => say(format!("{asked} · The path of its call takes this input.")),
                About::Field(field) => {
                    say(format!("{asked} · {}", field.takes()));
                    say(format!("Details: {}", field.details));
                    say(format!("Example: {asked}={}", field.example));
                    if let Some(now) = &known.now {
                        say(format!("Now: {asked}={now}"));
                    }
                }
            }
        }
        return Ok(());
    }
    let mut found: Vec<(String, Problem)> = Vec::new();
    let mut good = Vec::new();
    // The place that chooses comes first: it makes the constructors known.
    let mut given: Vec<_> = given.iter().collect();
    given.sort_by_key(|text| !text.starts_with("by="));
    let mut names = names;
    for text in given {
        let (own, value) = text.split_once('=').unwrap_or((text, ""));
        let Some(known) = names.iter().find(|known| known.name == own) else {
            found.extend(problems(name, ty, own, &names));
            continue;
        };
        let whole = format!("{ty}.{own}");
        let About::Field(field) = &known.about else {
            let why = "The path of its call takes this input, and a value goes to one place.";
            found.push((place(name, FORM), problem("U004", 0, &whole, why)));
            continue;
        };
        match form::judge(field, value) {
            Ok(at) if known.usual.as_ref() == Some(&at) => {
                sheet.places.remove(&whole);
                good.push(format!("{own}={at}"));
            }
            Ok(at) => {
                good.push(format!("{own}={at}"));
                sheet.places.insert(whole, Given { at, from: None });
            }
            Err(why) => {
                let why = problem(why.code, 0, &whole, why.why);
                found.push((place(name, FORM), why));
            }
        }
        if own == "by" {
            names = types::names(ty, &read(&sheet)?);
        }
    }
    // What nobody declares any more goes with the next change.
    let decls = read(&sheet)?;
    let known = |whole: &String| {
        let (ty, own) = whole.split_once('.').unwrap_or((whole, ""));
        types::names(ty, &decls)
            .iter()
            .any(|known| known.name == own)
    };
    sheet.places.retain(|whole, _| known(whole));
    fs::create_dir_all(root.join(place(name, FORM)).parent().expect("a folder"))?;
    fs::write(root.join(place(name, FORM)), file::encode(name, &sheet))?;
    if !good.is_empty() {
        say(format!("{name}.{ty} · accepted: {}", good.join(", ")));
    }
    parts.sheet = Some(sheet);
    let taken = fill::take(root, name, &mut parts)?;
    fill::tell(&taken, Some(&marks(root, name)));
    if found.is_empty() {
        Ok(())
    } else {
        Err(report(&found))
    }
}

fn none(name: &str, ty: &str, own: &str, names: &[Named]) -> Diagnostic {
    report(&problems(name, ty, own, names))
}

fn problems(name: &str, ty: &str, own: &str, names: &[Named]) -> Vec<(String, Problem)> {
    let known: Vec<_> = names.iter().map(|known| known.name.as_str()).collect();
    let why = format!("There is no such name. {ty} has {}.", known.join(", "));
    let own = format!("{ty}.{own}");
    vec![(place(name, FORM), problem("U002", 0, &own, why))]
}

pub fn damaged(at: &str) -> Diagnostic {
    wrong(format!(
        "{} · This is no form of the Kit, or a byte of it changed. Take it back from git, or remove it and fill it with aivk form.",
        Name(at)
    ))
}
