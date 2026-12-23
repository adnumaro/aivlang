//! What an author sees of a form and how one is filled. The Kit lists the
//! fields in their order, each with its value or with what it takes. It tells
//! the details of one when somebody asks. The author gives values, and the Kit
//! checks them and writes the file. There is no line to delete and no place for a
//! field that nobody defined.
use super::file::{self, Sheet, Values};
use super::{CALL, FORM, OUTBOUND, Problem, SHAPE, form, place, problem, report, say};
use crate::{Diagnostic, infra::identifier};
use aiv_transition::{
    input_type,
    show::{Message, Name},
};
use serde_json::Value;
use std::{fs, path::Path};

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
        return Ok(());
    }
    let (destination, call) = match name.split_once('.') {
        Some((destination, call)) => (destination, Some(call)),
        None => (name, None),
    };
    if !identifier(destination) || !call.is_none_or(identifier) {
        return Err(wrong(
            "Name a destination with one lowercase identifier, as gateway, and a call with its destination, as gateway.charge.",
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
    // The types of a new destination are still to be declared.
    let shape = root.join(place(destination, SHAPE));
    if !shape.exists() {
        fs::write(shape, "?\n")?;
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
        values[i].is_none() && !refused.contains(&i)
    });
    if found.is_empty() {
        Ok(())
    } else {
        Err(report(&found))
    }
}

pub fn damaged(at: &str) -> Diagnostic {
    wrong(format!(
        "{} · This is no form of the Kit, or a byte of it changed. Take it back from git, or remove it and fill it with aivk form.",
        Name(at)
    ))
}
