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
    fill, form, load, own, place, problem, report, say, write,
};
use crate::{Diagnostic, infra::identifier};
use aiv_transition::{
    Call, input_type,
    show::{Message, Name},
};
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

/// What one field is about, in the words of the Kit. A file has the same words,
/// or it is no form.
fn details(field: &form::Field, value: Option<&String>) {
    let name = field.name;
    say(format!("{name} · {}", field.takes()));
    say(format!("Details: {}", field.details));
    say(format!("Example: {name}={}", field.example));
    if let Some(value) = value {
        say(format!("Now: {name}={value}"));
    }
}

fn unknown(kind: &str, field: &str) -> Problem {
    let names: Vec<_> = form::fields(kind).iter().map(|f| f.name).collect();
    let why = format!(
        "There is no such field. The fields are {}.",
        names.join(", ")
    );
    problem("U002", 0, field, why)
}

/// The form of a destination, if there is one. Its name is a name and never a
/// path, so a file of the author cannot stand in for it.
fn stored(root: &Path, name: &str) -> Result<Option<Sheet>, Diagnostic> {
    let at = place(name, FORM);
    match fs::read(own(root, &at)?) {
        Ok(bytes) => match file::decode(&bytes) {
            Some((found, sheet)) if found == name => Ok(Some(sheet)),
            _ => Err(damaged(&at)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// One version of a form, wherever it lies, as git hands it over to compare two.
/// It answers for one that this Kit does not write too, since git shows nothing
/// at all when this fails.
pub fn shown(path: &Path) -> Result<(), Diagnostic> {
    let bytes = fs::read(path)?;
    let Some((_, sheet)) = file::decode(&bytes) else {
        let digest = crate::runtime::shape_id(&format!("{bytes:?}"));
        say(format!("No form that this Kit writes · {}", &digest[..16]));
        return Ok(());
    };
    list(OUTBOUND, &sheet.fields, "", |_| true);
    for (call, values) in &sheet.calls {
        list(CALL, values, &format!("{call}."), |_| true);
    }
    fill::tell(&sheet.places, None);
    Ok(())
}

pub fn sheet(root: &Path, name: &str, given: &[String], remove: bool) -> Result<(), Diagnostic> {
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
    let at = place(destination, FORM);
    let known = stored(root, destination)?;
    let before = known.unwrap_or_else(|| Sheet {
        fields: blank(OUTBOUND, None),
        ..Sheet::default()
    });
    let mut sheet = before.clone();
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
        write(root, &at, file::encode(destination, &sheet))?;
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
        for asked in given {
            let Some(i) = fields.iter().position(|field| field.name == asked) else {
                return Err(report(&[(at, unknown(kind, asked))]));
            };
            details(&fields[i], values[i].as_ref());
        }
        return Ok(());
    }

    let mut values = values;
    let mut found: Vec<(String, Problem)> = Vec::new();
    let (mut seen, mut good) = (Vec::new(), Vec::new());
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
            Ok(value) => {
                values[i] = Some(value);
                good.push(whole(call, field));
            }
            Err(why) => found.push((at.clone(), why)),
        }
    }
    match call {
        Some(call) => drop(sheet.calls.insert(call.into(), values)),
        None => sheet.fields = values,
    }
    // What is right stays, so the author gives only the rest again.
    settle(
        root,
        destination,
        &before,
        &mut sheet,
        &mut good,
        &mut found,
    );
    if sheet != before {
        write(root, &at, file::encode(destination, &sheet))?;
    }
    let values = match call {
        Some(call) => sheet.calls.get(call).cloned().unwrap_or_default(),
        None => sheet.fields.clone(),
    };
    let open = fields.iter().zip(&values).filter(|(_, v)| v.is_none());
    let open: Vec<_> = open.map(|(field, _)| field.name).collect();
    if !found.is_empty() {
        say(format!("{name} · accepted: {}", accepted(&good)));
    }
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
        let refused = |p: &Problem| p.field.as_str() == whole(call, fields[i].name);
        values[i].is_none()
            && !found
                .iter()
                .any(|(_, p)| refused(p) || p.field.as_str() == fields[i].name)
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
    let asked: Vec<_> = states
        .iter()
        .map(|(name, _)| format!("{name}(reply)"))
        .collect();
    let (reply, answered) = match asked.is_empty() {
        false => ("reply".into(), asked.join(" <> \", \" <> ")),
        true => text.unwrap_or_else(|| blank("answered")),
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
/// example asks for each state that the reply has, also one that may be missing.
/// The name of each function, and its lines.
fn states(
    destination: &str,
    call: &str,
    spec: &Call,
    decls: &[Decl],
    text: Option<&(String, String)>,
) -> Vec<(String, Vec<String>)> {
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    let state = |item: &&Item| find(&item.base).is_some_and(|decl| decl.set || decl.by.is_some());
    let items = find(&spec.reply).into_iter().flat_map(|decl| &decl.items);
    let items = items
        .filter(|item| item.single() || item.optional())
        .filter(state);
    let one = |item: &Item| {
        let decl = find(&item.base).expect("found above");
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
        let mut row = |pattern: String, word: String| {
            let word = if rest.is_empty() { word } else { word + " " };
            lines.push(format!("  {pattern} -> {word:?}{rest}"));
        };
        for (constructor, fields) in set.chain(cases).chain(other.map(|name| (name, 1))) {
            let fields = match fields {
                0 => String::new(),
                n => format!("({})", vec!["_"; n].join(", ")),
            };
            let form = format!("{destination}.{constructor}{fields}");
            let form = if item.optional() {
                format!("Ok({form})")
            } else {
                form
            };
            row(form, types::text_of(&constructor));
        }
        if item.optional() {
            row("Error(Nil)".into(), format!("no {}", item.name));
        }
        (name, lines)
    };
    items.map(one).collect()
}

/// The name of a field as a check says it: host, or charge.path.
fn whole(call: Option<&str>, field: &str) -> String {
    call.map_or(field.into(), |call| format!("{call}.{field}"))
}

fn accepted(good: &[String]) -> String {
    let last = |name: &String| {
        name.split_once('.')
            .map_or(name.clone(), |(_, own)| own.into())
    };
    let good: Vec<_> = good.iter().map(last).collect();
    match good.is_empty() {
        true => "none".into(),
        false => good.join(", "),
    }
}

/// Take back each value of `good` that a check would refuse where it stands now.
/// A new problem at another field is said too: the value is right, and something
/// else is wrong since then. A type that nobody has declared yet is none.
fn settle(
    root: &Path,
    name: &str,
    before: &Sheet,
    sheet: &mut Sheet,
    good: &mut Vec<String>,
    found: &mut Vec<(String, Problem)>,
) {
    let form = place(name, FORM);
    loop {
        let mut again = false;
        let mut rest = Vec::new();
        for (at, problem) in super::faults(root, name, sheet) {
            let own = problem.field.as_str().to_owned();
            // What nobody has given yet is no mistake: an open field, or no call.
            if at != form || problem.code == "U001" || own.is_empty() {
                continue;
            }
            let Some(i) = good.iter().position(|given| *given == own) else {
                if !own.ends_with(".inputs") {
                    rest.push((at, problem));
                }
                continue;
            };
            good.remove(i);
            restore(before, sheet, &own);
            found.push((at, problem));
            again = true;
        }
        if !again {
            let old = super::faults(root, name, before);
            let old = |p: &Problem| {
                old.iter()
                    .any(|(_, o)| o.field.as_str() == p.field.as_str())
            };
            let told = |p: &Problem| {
                found
                    .iter()
                    .any(|(_, o)| o.field.as_str() == p.field.as_str())
            };
            let new: Vec<_> = rest
                .into_iter()
                .filter(|(_, p)| !old(p) && !told(p))
                .collect();
            found.extend(new);
            return;
        }
    }
}

/// Put one value back as it was before.
fn restore(before: &Sheet, sheet: &mut Sheet, name: &str) {
    let (owner, own) = name.split_once('.').unwrap_or(("", name));
    if types::nominal(owner) {
        match before.places.get(name) {
            Some(old) => drop(sheet.places.insert(name.into(), old.clone())),
            None => drop(sheet.places.remove(name)),
        }
        return;
    }
    let kind = if owner.is_empty() { OUTBOUND } else { CALL };
    let i = form::fields(kind)
        .iter()
        .position(|field| field.name == own);
    let i = i.expect("a field that was given");
    if owner.is_empty() {
        sheet.fields[i] = before.fields[i].clone();
    } else if let Some(values) = sheet.calls.get_mut(owner) {
        let old = before.calls.get(owner).cloned();
        values[i] = old.unwrap_or_else(|| blank(CALL, Some(owner)))[i].clone();
    }
}

/// What the recordings show now that the form says more.
fn taken(root: &Path, name: &str) -> Result<(), Diagnostic> {
    if let Some(mut parts) = load(root)?.remove(name) {
        let taken = fill::take(root, name, &mut parts)?;
        fill::tell(&taken.places, Some(&marks(root, name)));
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
    let before = sheet.clone();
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
                good.push(whole);
            }
            Ok(at) => {
                sheet.places.insert(whole.clone(), Given { at, from: None });
                good.push(whole);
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
    settle(root, name, &before, &mut sheet, &mut good, &mut found);
    if sheet != before {
        write(root, &place(name, FORM), file::encode(name, &sheet))?;
    }
    say(format!("{name}.{ty} · accepted: {}", accepted(&good)));
    parts.sheet = Some(sheet);
    let taken = fill::take(root, name, &mut parts)?;
    fill::tell(&taken.places, Some(&marks(root, name)));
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
        "{} · This is no form that this Kit writes. Take it back from git, or remove it and fill it again with aivk form.",
        Name(at)
    ))
}
