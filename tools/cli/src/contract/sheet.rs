//! What an author sees of a form and how one is filled. The Kit lists the
//! fields in the order of the definition, each with its value or with what it
//! takes. The author gives values, and the Kit checks them and writes the file.
//! There is no line to delete and no place for a field that nobody defined.
use super::{CALL, FORM, OUTBOUND, Problem, file, form, place, problem, report, say};
use crate::{Diagnostic, infra::identifier};
use aiv_transition::{input_type, show::Name};
use std::{fs, path::Path};

fn wrong(why: impl Into<aiv_transition::show::Message>) -> Diagnostic {
    Diagnostic::project("U000", why)
}

/// One line for each field, in the spelling that fills it.
fn list(fields: &'static [form::Field], values: &[Option<String>]) {
    for (field, value) in fields.iter().zip(values) {
        say(match value {
            Some(value) => format!("{}={value}", field.name),
            None => format!("{}=? {}", field.name, field.takes()),
        });
    }
}

pub fn sheet(root: &Path, name: &str, given: &[String]) -> Result<(), Diagnostic> {
    // A file by its place, as git hands over an earlier version of one.
    if given.is_empty() && Path::new(name).is_file() {
        let (kind, values) = file::decode(&fs::read(name)?).ok_or_else(|| damaged(name))?;
        list(form::fields(kind), &values);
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
    let kind = if call.is_some() { CALL } else { OUTBOUND };
    let (at, fields) = (place(name, FORM), form::fields(kind));
    let file = root.join(&at);
    let mut values: Vec<Option<String>> = match fs::read(&file) {
        Ok(bytes) => match file::decode(&bytes) {
            Some((found, values)) if found == kind => values,
            _ => return Err(damaged(&at)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // The program already names the inputs of a call.
            let known = |field: &form::Field| match (field.name, call) {
                ("inputs", Some(call)) => Some(input_type(call)),
                _ => (field.start != "?").then(|| field.start.into()),
            };
            fields.iter().map(known).collect()
        }
        Err(e) => return Err(e.into()),
    };
    if given.is_empty() {
        list(fields, &values);
        if values.contains(&None) {
            say(format!(
                "Fill in one command: aivk form {name} {}=.. An operator approves all but {}.",
                fields[0].name,
                form::open_names(fields)
            ));
        }
        return Ok(());
    }

    let mut found: Vec<(String, Problem)> = Vec::new();
    let mut seen = Vec::new();
    for text in given {
        let (field, value) = text.split_once('=').unwrap_or((text, ""));
        let Some(i) = fields.iter().position(|f| f.name == field) else {
            let names: Vec<_> = fields.iter().map(|f| f.name).collect();
            let why = format!("This form has no such field. It has {}.", names.join(", "));
            found.push((at.clone(), problem("U002", 0, field, why)));
            continue;
        };
        if seen.contains(&i) {
            found.push((at.clone(), problem("U002", 0, field, "Given twice.")));
            continue;
        }
        seen.push(i);
        match form::judge(&fields[i], value) {
            Ok(value) => values[i] = Some(value),
            Err(why) => found.push((at.clone(), why)),
        }
    }
    // What is right stays, so the author gives only the rest again.
    fs::create_dir_all(file.parent().expect("a folder of contracts/"))?;
    fs::write(&file, file::encode(kind, &values))?;
    let open = fields.iter().zip(&values).filter(|(_, v)| v.is_none());
    let open: Vec<_> = open.map(|(field, _)| field.name).collect();
    let filled = format!(
        "{at} · {} of {} filled",
        fields.len() - open.len(),
        fields.len()
    );
    say(match open.is_empty() {
        true => format!("{filled}."),
        false => format!("{filled} · open: {}", open.join(", ")),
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
