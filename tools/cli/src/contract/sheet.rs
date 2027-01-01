//! What an author sees of a form and how one is filled. The Kit lists the
//! fields in their order, each under its whole name with its value or with what
//! it takes. It tells the details of one when somebody asks. The author gives
//! values, and the Kit checks them and writes the file. There is no line to
//! delete and no place for a field that nobody defined.
//!
//! A fill asks `judge`, which is what a check asks. All of it goes into the form, or
//! nothing does: a command that fails has changed no file. What is still open is no
//! failure.
use super::{
    Contracts, FORM, Fault, Held, KIND, OUTBOUND, Parts, Problem, Sheet, TYPES, complete, evidence,
    evidence::Survey,
    file, files, fill,
    form::{self, ACCESS, Kind, LEARNS, WHOM, argument, lower::Forms},
    hold, judge, place, problem, regular, report, say, say_lines,
    seal::Seal,
    types::{self, Decl, Item},
};
use crate::{Diagnostic, MANIFEST, about, equations::names::Index, outbound};
use aiv_transition::{Call, input_type, show::{self, Message, Name}, shown as said, type_name};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

fn wrong(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U013", why)
}

/// The Kit names the inputs of a call by itself. As long as the types have no such
/// record, that value is nobody's answer: the call can also send nothing.
fn unanswered(name: &str, sheet: &Sheet, faults: &[Fault]) -> BTreeMap<String, String> {
    let open = faults.iter().map(|fault| &fault.problem);
    let open = open.filter(|problem| problem.code == "U014");
    let one = |own: &str| {
        let call = own
            .strip_suffix(".inputs")
            .filter(|call| form::plain(call))?;
        let path = sheet.get(&format!("{call}.path")).unwrap_or("");
        let none = match types::pieces(path).is_empty() {
            true => ", or give none if the call sends nothing",
            false => "",
        };
        let what = format!(" · Declare it in {}{none}.", place(name, TYPES));
        Some((own.to_owned(), what))
    };
    open.filter_map(|p| one(p.field.as_str())).collect()
}

/// One line for each name, in the spelling that fills it, and the recording that
/// shows a place.
fn list(
    sheet: &Sheet,
    only: impl Fn(&str) -> bool,
    showing: &BTreeMap<String, String>,
    waits: &BTreeMap<String, String>,
) {
    for (name, field, value) in sheet.rows() {
        if !only(&name) {
            continue;
        }
        say(match value {
            None => format!("{name}=? {}", field.takes()),
            Some(value) => {
                let place = sheet.places().contains_key(&name);
                let from = showing.get(&name).filter(|_| place);
                let waits = waits.get(&name).map_or("", String::as_str);
                format!("{name}={value}{}{waits}", shown_by(from))
            }
        });
    }
}

pub fn shown_by(sample: Option<&String>) -> String {
    sample.map_or(String::new(), |sample| format!(" · shown by {sample}"))
}

/// One version of a form, wherever it lies, as git hands it over to compare two.
/// It answers for one that this Kit does not write too, since git shows nothing
/// at all when this fails.
pub fn shown(path: &Path) -> Result<(), Diagnostic> {
    let bytes = regular(path, "form").ok().flatten().unwrap_or_default();
    match file::found(&bytes) {
        Some(found) => {
            list(&found.sheet, |_| true, &BTreeMap::new(), &BTreeMap::new());
            lost(&found);
        }
        None => {
            let digest = crate::runtime::shape_id(&format!("{bytes:?}"));
            say(format!("No form that this Kit writes · {}", &digest[..16]));
        }
    }
    Ok(())
}

/// The values for which this Kit has no field.
fn lost(found: &file::Found) {
    for (name, value) in &found.gone {
        let value = value.as_deref().unwrap_or("?");
        show::say(said![Name(name), "=", form::quote(value), " · This Kit does not take it."]);
    }
}

/// Write a form of another Kit with the fields of this one. It keeps each value that
/// has a field, and says which has none.
pub fn update(root: &Path, whole: &str) -> Result<(), Diagnostic> {
    let (kind, name, part) = named(whole)?;
    if part.is_some() {
        return Err(wrong("Name the whole form, as aivk form outbound/gateway --update."));
    }
    let held = hold(root)?;
    let at = kind.place(name, FORM);
    let Some(bytes) = super::open(root, &at)? else {
        return Err(wrong(format!("There is no {at}.")));
    };
    let found = file::found(&bytes);
    let found = found.filter(|own| own.name == name && *own.sheet.kind() == *kind);
    let Some(found) = found else {
        return Err(form::store::damaged(kind, name, "").into());
    };
    held.put(&at, file::write(name, &found.sheet))?;
    lost(&found);
    let sure = answered(&held, root)?;
    let mut sheet = form::store::sheet(root, kind, name)?.unwrap_or(found.sheet);
    let whom = whom(root, whole, &mut sheet);
    let silent = alone(root, whole, &sheet).map_or(0, |all| all.len());
    left(whole, &sheet, silent, &[], true, true);
    sure.into_iter().chain(whom).for_each(say);
    Ok(())
}

/// The project and what is left of the words. `aivk contract` takes a project by its
/// place, so this command does too. A folder with an aiv.toml is a project, also if its
/// name could be one of a field. Another folder in its place is a mistake.
pub fn beside(
    project: Option<&Path>,
    form: Option<&str>,
    words: &[String],
) -> Result<(PathBuf, Vec<String>), Diagnostic> {
    let kind = form.and_then(|name| form::find(name.split('.').next()?));
    let folder = |word: &&String| {
        let field = || kind.is_some_and(|(kind, _)| kind.about(word).is_some());
        let path = Path::new(word);
        !word.contains('=')
            && (path.join(MANIFEST).is_file() || !field() && (word.contains('/') || path.is_dir()))
    };
    let (folders, mut rest): (Vec<_>, Vec<_>) = words.iter().partition(folder);
    let root = match (project, &folders[..]) {
        (None, [one]) => super::manifest(Path::new(one)).map(|_| Path::new(one))?,
        (project, _) => {
            rest = words.iter().collect();
            project.unwrap_or(Path::new("."))
        }
    };
    Ok((root.into(), rest.into_iter().cloned().collect()))
}

/// A form and the part of it that a command names, as outbound/gateway.charge.
fn named(whole: &str) -> Result<(&'static Kind, &str, Option<&str>), Diagnostic> {
    let (own, part) = match whole.split_once('.') {
        Some((own, part)) => (own, Some(part)),
        None => (whole, None),
    };
    if let Some((kind, name)) = form::find(own) {
        let known = |part: &str| (kind.part.named)(part) || type_name(part);
        if part.is_none_or(known) {
            return Ok((kind, name, part));
        }
    }
    let file = whole.strip_prefix("contracts/").unwrap_or(whole);
    let file = file.rsplit_once('.').map_or(file, |(file, _)| file);
    let folders: Vec<_> = form::KINDS.iter().map(|kind| kind.folder).collect();
    let kind = own.split_once('/').and_then(|(folder, _)| form::KINDS.iter().find(|kind| kind.folder == folder));
    let why = match own.split_once('/') {
        _ if form::find(file).is_some() && file != own => format!("This one is {file}."),
        None if form::plain(own) => format!("aivk form {OUTBOUND}/{whole} is one."),
        _ if let Some(kind) = kind => format!("A name in contracts/{}/ {}. For a part of it add a call, as outbound/gateway.charge, or a type, as outbound/gateway.Charge.", kind.folder, kind.naming()),
        _ => format!("The folders are {}.", folders.join(", ")),
    };
    Err(wrong(format!(
        "Name a form by its folder and its name, as outbound/gateway. {why}"
    )))
}

/// Every form of the project, with what is still open, and what else there can be.
pub fn overview(root: &Path) -> Result<(), Diagnostic> {
    let manifest = super::manifest(root)?;
    for (name, parts) in super::load(root, &manifest)? {
        let sheet = parts.sheet.clone().unwrap_or_default();
        let faults = judge(&name, &parts).faults;
        left(&format!("{OUTBOUND}/{name}"), &sheet, 0, &faults, false, true);
    }
    for (whole, sheet) in Forms::read(root)?.iter() {
        let silent = alone(root, whole, sheet).map_or(0, |all| all.len());
        left(whole, sheet, silent, &[], false, true);
    }
    for kind in form::KINDS {
        say(format!(
            "aivk form {}/NAME · {}",
            kind.folder, kind.about
        ));
    }
    Ok(())
}

pub fn sheet(root: &Path, whole: &str, given: &[String], remove: bool) -> Result<(), Diagnostic> {
    let (kind, destination, part) = named(whole)?;
    if *kind != KIND {
        return other(root, kind, whole, given, remove);
    }
    // Whoever only reads waits for nobody. A file changes all at once.
    let writes = remove || given.iter().any(|text| text.contains('='));
    let held = writes.then(|| hold(root)).transpose()?;
    let manifest = super::text(root, MANIFEST)?.unwrap_or_default();
    let mut parts = files(root, destination, &manifest)?;
    if let (Some(held), false) = (&held, remove) {
        if part.is_some() {
            return Err(wrong(format!(
                "A value has its whole name. Write aivk form {OUTBOUND}/{destination} charge.path=.. for one of a call, and Charge.order=.. for one of a type."
            )));
        }
        return give(held, destination, parts, given);
    }
    let sheet = parts.sheet.get_or_insert_default();
    if let Some(held) = held {
        // A field belongs to the definition. A call is the author's.
        let gone = part.filter(|_| given.is_empty());
        if !gone.is_some_and(|call| sheet.remove(call)) {
            return Err(wrong(
                "Name one call to remove, as aivk form outbound/gateway.charge --remove.",
            ));
        }
        held.put(&place(destination, FORM), file::write(destination, sheet))?;
        say(format!("{whole} · removed."));
        return Ok(());
    }
    if given.is_empty() {
        return match part.filter(|part| types::nominal(part)) {
            Some(ty) => typed(root, destination, ty, &parts),
            None => {
                if let Some(call) = part {
                    sheet.add(call);
                }
                fields(destination, part, &parts);
                Ok(())
            }
        };
    }
    if part.is_some() {
        return Err(wrong(format!(
            "Ask by the whole name, as aivk form {OUTBOUND}/{destination} charge.path."
        )));
    }
    let source = parts.types.clone().unwrap_or_default();
    let sheet = parts.sheet.clone().unwrap_or_default();
    let (decls, _) = types::read(destination, &source, &sheet);
    for asked in given {
        let asked = asked.split(" · ").next().unwrap_or(asked);
        details(asked, &sheet, &decls)
            .map_err(|why| report(&[Fault::wrong(&place(destination, FORM), why)]))?;
    }
    Ok(())
}

/// The same for every form that needs no types and no recordings to be judged.
fn other(
    root: &Path,
    kind: &'static Kind,
    whole: &str,
    given: &[String],
    remove: bool,
) -> Result<(), Diagnostic> {
    let (own, part) = whole.split_once('.').map_or((whole, None), |(own, part)| (own, Some(part)));
    let (_, name) = form::find(own).expect("a name that was judged");
    let at = kind.place(name, FORM);
    if *kind == LEARNS && (remove || !given.is_empty()) {
        return Err(wrong(format!("Nobody fills {own}. aivk walk writes it from what the program does, and aivk form {own} shows it.")));
    }
    let writes = remove || given.iter().any(|text| text.contains('='));
    let held = writes.then(|| hold(root)).transpose()?;
    let before = form::store::sheet(root, kind, name)?;
    let mut sheet = before.clone().unwrap_or(Sheet::new(kind));
    let word = kind.part.word;
    if let (Some(held), true) = (&held, remove) {
        if !(given.is_empty() && part.is_some_and(|part| sheet.remove(part))) {
            return Err(wrong(format!(
                "Name one {word} to remove, as aivk form {own}.NAME --remove. To take the whole form out, remove the file {at}."
            )));
        }
        held.put(&at, file::write(name, &sheet))?;
        say(format!("{whole} · removed."));
        return Ok(());
    }
    let fields = (*kind == ACCESS).then(|| recorded(root, name)).flatten();
    // The program says which fields there are, as soon as it declares them.
    let strange = |own: &str| {
        let field = own.strip_suffix(".about").unwrap_or(own);
        let fields = fields.as_ref().filter(|fields| {
            kind.is_place(own) && !matches!(own, WHOM | form::DEADLINE) && !fields.iter().any(|known| known == field)
        })?;
        let why = format!("The record has no such field. It has {}.", fields.join(", "));
        Some(problem("U002", 0, own, why))
    };
    if let Some(held) = &held {
        if part.is_some() {
            return Err(wrong(format!(
                "A value has its whole name. Write aivk form {own} {}=..",
                kind.part.example
            )));
        }
        let mut taken = take(&mut sheet, given, &at);
        // As long as only the owner read it, the answer was sure. Now somebody has to give one.
        if before.as_ref().is_some_and(|before| *kind == ACCESS && about::alone(before) && !about::alone(&sheet))
            && sheet.get(WHOM) == Some("owner")
            && !taken.seen.contains(WHOM)
        {
            sheet.set(WHOM, "none").expect("the word for no answer");
        }
        let fits = (kind.fits)(&sheet).into_iter();
        taken.refused.extend(fits.map(|why| Fault::wrong(&at, why)));
        let named = sheet.places().keys().filter_map(|own| strange(own));
        taken.refused.extend(named.map(|why| Fault::wrong(&at, why)));
        if !taken.refused.is_empty() {
            say(format!(
                "{own} · Nothing was written. Correct what is wrong, and give every value again."
            ));
            return Err(report(&taken.refused));
        }
        if before.as_ref() != Some(&sheet) {
            held.put(&at, file::write(name, &sheet))?;
        }
        let sure = answered(held, root)?;
        let asks = taken.seen.iter().any(|line| line.starts_with("about.") || line.ends_with(".about")) || !sure.is_empty();
        sheet = form::store::sheet(root, kind, name)?.unwrap_or(sheet);
        let whom = whom(root, own, &mut sheet);
        let alone = alone(root, own, &sheet).unwrap_or_default();
        left(own, &sheet, alone.len(), &[], true, true);
        first(kind, own, &sheet);
        if !alone.is_empty() {
            say(format!("Only the owner reads {}.", alone.join(", ")));
        }
        sure.into_iter().for_each(say);
        if asks || sheet.places().get(WHOM) == Some(&None) {
            whom.into_iter().for_each(say);
        }
        if let Some((why, sources)) = foreseen(root, own, &sheet, before) {
            say("Written, and aivk check refuses it:");
            why.report(&sources, false, crate::EXT, false);
        }
        return Ok(());
    }
    if !given.is_empty() {
        for asked in given {
            let asked = asked.split(" · ").next().unwrap_or(asked);
            let told = strange(asked).map_or_else(|| tells(kind, asked, &sheet), Err);
            told.map_err(|why| report(&[Fault::wrong(&at, why)]))?;
            if *kind == ACCESS && asked == WHOM {
                let forms = Forms::read(root)?.with(own, Some(sheet.clone()));
                let all = about::declared(root, &forms);
                all.get(name).map(|_| about::question(&all, name)).into_iter().flatten().for_each(say);
            }
        }
        return Ok(());
    }
    let whom = whom(root, own, &mut sheet);
    if let Some(part) = part {
        sheet.add(part);
    }
    let mine = |name: &str| part.is_none_or(|part| kind.owner(name) == part);
    list(&sheet, mine, &BTreeMap::new(), &BTreeMap::new());
    if *kind == LEARNS {
        say(format!("{own} says who learns a field of {name} that they may not read, and which field keeps a copy after an erasure. aivk walk writes it. If it has no line, that proves nothing."));
    }
    if *kind == ACCESS {
        match fields {
            Some(fields) => {
                for own in alone(root, own, &sheet).unwrap_or_default() {
                    say(format!("{own}=owner"));
                }
                say(format!(
                    "Give each field of the record its lowest reader, as aivk form {own} {}=member. It takes {}. The owner reads everything.",
                    fields.first().map_or("FIELD", String::as_str),
                    ACCESS.places[0].takes()
                ));
            }
            None => say(format!(
                "No module of src/ that holds only types declares the record of {name} yet, so its fields are not here."
            )),
        }
    }
    whom.into_iter().for_each(say);
    let rows = sheet.rows();
    let open = rows.iter().find(|(name, _, value)| value.is_none() && mine(name));
    if let Some((open, ..)) = open {
        say(format!(
            "Fill in one command: aivk form {own} {open}=.. Ask about a field: aivk form {own} {open}."
        ));
    }
    first(kind, own, &sheet);
    Ok(())
}

/// Say in each form of a kind that only its owner reads that it is about them. Every other kind
/// has a question that somebody has to answer. A service whose people stand in a file erases
/// nobody, so there the lines go. The answer is a line for each form that changed.
fn answered(held: &Held, root: &Path) -> Result<Vec<String>, Diagnostic> {
    let forms = Forms::read(root)?;
    let (rows, open) = (forms.rows(), forms.unanswered());
    let mut lines = Vec::new();
    for (whole, sheet) in forms.iter().filter(|(_, sheet)| *sheet.kind() == ACCESS) {
        let (_, name) = form::find(whole).expect("the name of a form");
        let mut own = sheet.clone();
        if rows.is_empty() {
            let about: Vec<_> = sheet.places().keys().filter(|line| line.contains('.')).collect();
            let gone: Vec<_> = about.into_iter().filter_map(|line| own.forget(line)).collect();
            if !gone.is_empty() {
                lines.push(format!("{whole} · {} is gone, because the people of this service stand in a file, and it erases nobody.", gone.join(", ")));
            }
        } else if open.contains(&name) && about::alone(sheet) && rows.iter().any(|(own, _, each)| *own == name && (*each || sheet.get("within.field") == Some("none"))) {
            own.set(WHOM, "owner").expect("one of the words");
            lines.push(format!("{whole} · {WHOM}=owner, because nobody but the owner reads such a record."));
        }
        if own != *sheet {
            held.put(&ACCESS.place(name, FORM), file::write(name, &own))?;
        }
    }
    Ok(lines)
}

/// What an erasure takes and leaves of this kind, or the question with its answers. Then the line
/// is open here, and no file has it. Nothing for another form, for a service whose people stand in
/// a file, and as long as nobody declares the record.
fn whom(root: &Path, whole: &str, sheet: &mut Sheet) -> Vec<String> {
    let Some(name) = whole.strip_prefix(ACCESS.folder).and_then(|name| name.strip_prefix('/')) else { return Vec::new() };
    let Ok(forms) = Forms::read(root).map(|forms| forms.with(whole, Some(sheet.clone()))) else { return Vec::new() };
    let open = sheet.get(WHOM).is_none();
    if !forms.rows().iter().any(|(own, ..)| *own == name) {
        return Vec::new();
    }
    if open {
        sheet.leave(WHOM);
    }
    let all = about::declared(root, &forms);
    match all.contains_key(name) {
        false => Vec::new(),
        true if open => about::question(&all, name),
        // Whatever is wrong with it, a check says.
        true => about::of(&all, name).unwrap_or_default(),
    }
}

/// What a check says about a form that somebody filled, with the sources of the project.
/// It says nothing about what is not there yet: a field without a value, a form or a
/// module that the values name, or a record that nobody declares.
fn foreseen(
    root: &Path,
    whole: &str,
    sheet: &Sheet,
    before: Option<Sheet>,
) -> Option<(Diagnostic, BTreeMap<String, String>)> {
    let sources = crate::project::load(root).ok()?;
    let contracts = Contracts::read(root, super::manifest(root).ok()?).ok()?;
    // Such a program asks hex.pm about its packages, and only a check does that.
    let external = |(_, own): (&str, &Sheet)| own.get("grants").is_some_and(|all| all.contains("External"));
    if sources.is_empty() || contracts.forms.iter().any(external) {
        return None;
    }
    // An example takes the place of a value that nobody gave. What a check says about
    // that value or its field is nobody's mistake.
    let (mut trial, mut open) = (sheet.clone(), BTreeSet::new());
    for (name, field, _) in sheet.rows().into_iter().filter(|(.., value)| value.is_none()) {
        let value = match field.accepts.contains("none") {
            true => "none",
            // The one answer that every kind can have.
            false if name == WHOM => "nobody",
            false => field.example,
        };
        trial.set(&name, value).ok()?;
        open.extend([name, value.to_owned()]);
        open.remove("none");
    }
    let about_open = |text: &str| {
        let word = |c: char| c.is_ascii_alphanumeric() || "_./".contains(c);
        text.split(|c| !word(c)).any(|own| open.contains(own.trim_end_matches('.')))
    };
    let contracts = |sheet: Option<Sheet>| Contracts {
        forms: contracts.forms.clone().with(whole, sheet),
        ..contracts.clone()
    };
    let now = contracts(Some(trial));
    let (_, name) = form::find(whole)?;
    let at = sheet.kind().place(name, FORM);
    if let Err(wrong) = now.forms.tables() {
        let own = wrong.into_iter().filter(|one| {
            // What is missing can still come, also a type or another form.
            one.file == at && !one.open && !["U001", "U014", "U015"].contains(&&*one.problem.code) && !about_open(one.problem.field.as_str())
        });
        let own: Vec<_> = own.map(|one| Fault::wrong(&one.file, one.problem)).collect();
        return (!own.is_empty()).then(|| (report(&own), sources));
    }
    if !settled(sheet, name, &now, &sources) {
        return None;
    }
    let check = |contracts: &Contracts| {
        let mut sources = sources.clone();
        let config = contracts.config(false).ok()?;
        let app = crate::project::check_config(&config, &mut sources, &Default::default());
        Some((app.err(), sources))
    };
    let (Some(why), sources) = check(&now)? else {
        return None;
    };
    let said = format!("{} {}", &*why.message, why.allowing().unwrap_or_default());
    let named = said.split([' ', ',']).filter_map(|word| {
        let word = word.strip_prefix("contracts/").unwrap_or(word);
        let word = word.trim_end_matches('.').trim_end_matches(".aivf");
        form::find(word).map(|(kind, own)| (word, kind, own))
    });
    let named: Vec<_> = named.collect();
    // It asks for a form that somebody has yet to fill.
    let there = |whole: &str, kind: &Kind, own: &str| match *kind == KIND {
        true => now.parts.contains_key(own),
        false => now.forms.iter().any(|(known, _)| known == whole),
    };
    if !named.iter().all(|(whole, kind, own)| there(whole, kind, own)) {
        return None;
    }
    let ours = named.iter().any(|(word, ..)| *word == whole);
    // A project that was fine before has this fill to thank for it.
    let fine = || matches!(check(&contracts(before)), Some((None, _)));
    (!about_open(&said) && (ours || fine())).then_some((why, sources))
}

/// Whether everything is there that the values of a form name.
fn settled(sheet: &Sheet, name: &str, contracts: &Contracts, sources: &BTreeMap<String, String>) -> bool {
    let folder = sheet.kind().folder;
    if ["modules", "transitions"].contains(&folder) && !sources.contains_key(name) {
        return false;
    }
    let module = |own: &str| own.starts_with("aiv/") || sources.contains_key(own);
    let list = |own: &str| contracts.forms.iter().any(|(whole, _)| whole.strip_prefix("collections/") == Some(own));
    sheet.rows().iter().all(|(_, field, value)| {
        let entries = form::split(value.unwrap_or("none"), ',').unwrap_or_default();
        entries.iter().filter(|own| !["none", "any"].contains(own)).all(|own| {
            let own = own.split(' ').next_back().unwrap_or(own);
            let of = own.rsplit_once('.').map(|(of, _)| of);
            match field.name {
                "imports" => module(own),
                "refs" => list(own),
                _ if field.accepts.contains("module.function") => of.is_none_or(module),
                _ if field.accepts.contains("service.call") => of.is_none_or(|of| contracts.parts.contains_key(of)),
                _ => true,
            }
        })
    })
}

/// The fields of a record that its form does not mention, so the owner alone reads them.
/// None for another form, or if nothing declares the record yet.
fn alone(root: &Path, whole: &str, sheet: &Sheet) -> Option<Vec<String>> {
    let name = whole.strip_prefix(ACCESS.folder)?.strip_prefix('/')?;
    let fields = recorded(root, name)?.into_iter();
    Some(fields.filter(|own| !sheet.places().contains_key(own)).collect())
}

/// The fields of the record that a form is about, in their order.
fn recorded(root: &Path, name: &str) -> Option<Vec<String>> {
    Some(about::recorded(root, name)?.into_iter().map(|(field, _)| field).collect())
}

/// How somebody names the first part of a form that needs one.
fn first(kind: &Kind, whole: &str, sheet: &Sheet) {
    let needs = kind.part.fields.iter().any(|field| field.start == "?");
    if needs && sheet.parts().is_empty() {
        let (word, example) = (kind.part.word, kind.part.example);
        say(format!(
            "No {word} yet. Give one a name: aivk form {whole} {example}=.."
        ));
    }
}

/// What one field is about, in the words of the Kit.
fn tells(kind: &Kind, name: &str, sheet: &Sheet) -> Result<(), Problem> {
    let Some(field) = kind.about(name) else {
        return kind.judge(name, "none").map(|_| ());
    };
    tell(name, field, field.example, sheet.get(name));
    Ok(())
}

fn tell(name: &str, field: &form::Field, example: &str, now: Option<&str>) {
    say(format!("{name} · {}", field.takes()));
    say(format!("Details: {}", field.details));
    let rule = field.whole_rule();
    if !rule.is_empty() {
        say(format!("Rule: {rule}"));
    }
    say(format!("Example: {name}={example}"));
    if let Some(now) = now {
        say(format!("Now: {name}={now}"));
    }
    if field.lists() {
        say(format!(
            "One entry: {name}+=ENTRY adds it and {name}-=ENTRY takes it out."
        ));
    }
}

/// The fields of a destination with its calls, or of one call.
fn fields(name: &str, call: Option<&str>, parts: &Parts) {
    let sheet = parts.sheet.clone().unwrap_or_default();
    let judged = judge(name, parts);
    let showing = judged.lowered.as_ref();
    let showing = showing.map(|lowered| evidence::showing(lowered, &judged.samples));
    let own = |name: &str| {
        let owner = name.split_once('.').map_or("", |(owner, _)| owner);
        call.is_none_or(|call| call == owner)
    };
    let waits = unanswered(name, &sheet, &judged.faults);
    list(&sheet, own, &showing.unwrap_or_default(), &waits);
    let rows = sheet.rows();
    let mut open = rows.iter().filter(|(name, _, v)| v.is_none() && own(name));
    if let Some((first, ..)) = open.next() {
        let kinds = match (call, sheet.parts().is_empty()) {
            (None, true) => vec![KIND.fields],
            (None, false) => vec![KIND.fields, KIND.part.fields],
            (Some(_), _) => vec![KIND.part.fields],
        };
        let kinds: Vec<_> = kinds.into_iter().map(Kind::open_names).collect();
        say(format!(
            "Fill in one command: aivk form {OUTBOUND}/{name} {first}=.. Ask about a field: aivk form {OUTBOUND}/{name} {first}. An operator approves all but {}.",
            kinds.join(", ")
        ));
    } else if sheet.parts().is_empty() {
        say(format!(
            "No call yet. Give one a name: aivk form {OUTBOUND}/{name} CALL.method=.."
        ));
    }
}

/// What one field is about, in the words of the Kit. A file has the same words,
/// or it is no form.
fn details(name: &str, sheet: &Sheet, decls: &[Decl]) -> Result<(), Problem> {
    let Some(field) = KIND.about(name) else {
        // The rule about a value names what is wrong with a name too.
        return KIND.judge(name, "none").map(|_| ());
    };
    let (owner, _) = name.split_once('.').unwrap_or(("", ""));
    let mut now = sheet.get(name).map(str::to_owned);
    if types::nominal(owner) {
        let names = types::names(owner, decls);
        let known = names.iter().find(|known| known.name == name);
        if known.is_none() && !names.is_empty() {
            return Err(problem("U002", 0, name, lacks(owner, decls)));
        }
        if known.is_some_and(|known| known.in_path) {
            say(format!("{name} · The path of its call takes this input."));
            return Ok(());
        }
        now = now.or(known.and_then(|known| known.now.clone()));
    }
    let example = match field.name {
        "inputs" => input_type(owner),
        _ => field.example.into(),
    };
    tell(name, field, &example, now.as_deref());
    Ok(())
}

/// A type has no such name. These are the ones that it has.
pub fn lacks(ty: &str, decls: &[Decl]) -> String {
    let names = types::names(ty, decls);
    let own = |name: &types::Named| name.name[ty.len() + 1..].to_owned();
    let mut known: Vec<_> = names.iter().map(own).collect();
    let more = known.len().saturating_sub(16);
    known.truncate(16);
    let more = match more {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!(
        "There is no such name. {ty} has {}{more}.",
        known.join(", ")
    )
}

/// A line of a listing as somebody pastes it: what follows the value is the Kit's.
/// Nothing if the line says that a field has no value.
fn pasted<'a>(text: &'a str, sheet: &Sheet) -> Option<(&'a str, &'a str)> {
    let whole = text.split(" · ").next().unwrap_or(text);
    let Some((own, value)) = whole.split_once('=') else {
        // The path of a call has this input, and the listing says so.
        return Some((whole, "")).filter(|_| whole == text);
    };
    let open = value == "?" || value.starts_with("? ");
    let known = sheet.kind().about(own).is_some() && sheet.get(own).is_none();
    Some((own, value)).filter(|_| !(open && known))
}

/// What became of the values of one command.
struct Taken<'a> {
    refused: Vec<Fault>,
    /// Values that a name says already.
    usual: Vec<String>,
    /// The names that somebody gave.
    seen: BTreeSet<&'a str>,
}

/// Put the values of a command into a sheet, each judged by itself.
fn take<'a>(sheet: &mut Sheet, given: &'a [String], at: &str) -> Taken<'a> {
    let mut refused = Vec::new();
    let mut usual = Vec::new();
    let mut seen = BTreeSet::new();
    for text in given {
        let Some((own, value)) = pasted(text, sheet) else {
            continue;
        };
        // One entry of a list changes without the others: keep+=etag keep-=x-lag.
        let (own, change) = match own.as_bytes().last() {
            Some(sign @ (b'+' | b'-')) => (&own[..own.len() - 1], *sign),
            _ => (own, b'='),
        };
        let new = seen.insert(own);
        let set = match change {
            b'+' => sheet.put(own, value),
            b'-' => sheet.take(own, value),
            _ if new => sheet.set(own, value),
            _ => Err(problem("U013", 0, own, "Given twice.")),
        };
        match set {
            Ok(()) if sheet.get(own).is_none() => usual.push(format!("{own}={value}")),
            Ok(()) => {}
            Err(why) => refused.push(Fault::wrong(at, why)),
        }
    }
    Taken {
        refused,
        usual,
        seen,
    }
}

/// Fill in what somebody gives.
fn give(held: &Held, name: &str, mut parts: Parts, given: &[String]) -> Result<(), Diagnostic> {
    let at = place(name, FORM);
    let before = parts.sheet.take();
    let mut sheet = before.clone().unwrap_or_default();
    let Taken {
        mut refused,
        usual,
        seen,
    } = take(&mut sheet, given, &at);
    parts.sheet = Some(sheet);
    let mut judged = judge(name, &parts);
    let mut sheet = parts.sheet.take().unwrap_or_default();
    // The types say which names there are. A place that lost its name would refuse
    // every fill, and nobody could correct two values at once.
    let gone = judged.faults.iter().map(|fault| &fault.problem);
    let gone = gone.filter(|p| p.code == "U002" && !seen.contains(p.field.as_str()));
    let gone: Vec<_> = gone
        .filter_map(|p| sheet.forget(p.field.as_str()))
        .collect();
    if !gone.is_empty() {
        parts.sheet = Some(sheet.clone());
        judged = judge(name, &parts);
    }
    // A name that was refused is said once.
    let told: BTreeSet<_> = refused.iter().map(|f| f.problem.field.clone()).collect();
    let wrong = judged.faults.iter().filter(|fault| fault.is_wrong());
    let wrong = wrong.filter(|f| f.problem.field.is_empty() || !told.contains(&f.problem.field));
    // A value that stands already is no news, as when somebody pastes a listing.
    let old = before.clone().unwrap_or_default();
    let news = |own: &str| seen.contains(own) && old.get(own) != sheet.get(own);
    let (later, now): (Vec<_>, Vec<_>) =
        wrong.partition(|f| f.is_contradicted() && !news(f.problem.field.as_str()));
    refused.extend(now.into_iter().cloned());
    if !refused.is_empty() {
        say(format!(
            "{OUTBOUND}/{name} · Nothing was written. Correct what is wrong, and give every value again."
        ));
        return Err(report(&refused));
    }
    if before.as_ref() != Some(&sheet) {
        held.put(&at, file::write(name, &sheet))?;
    }
    left(&format!("{OUTBOUND}/{name}"), &sheet, 0, &judged.faults, true, true);
    dropped(&gone);
    for own in usual {
        say(format!(
            "{own} · Its name says this already, so the form does not list it."
        ));
    }
    if sheet.parts().is_empty() {
        say(format!(
            "No call yet. Give one a name: aivk form {OUTBOUND}/{name} CALL.method=.."
        ));
    }
    let offers = fill::offers(&judged);
    if !offers.is_empty() {
        let offers = offers.iter().map(|(name, at)| format!("{name}={at}"));
        let offers: Vec<_> = offers.collect();
        say(format!(
            "A recording shows more. aivk contract fill {name} takes {}.",
            offers.join(", ")
        ));
    }
    contradicted(&later.into_iter().cloned().collect::<Vec<_>>());
    Ok(())
}

/// What is written, and what still keeps it from building.
pub fn contradicted(faults: &[Fault]) {
    let Some(first) = faults.first() else {
        return;
    };
    say_lines(&report(faults).message);
    // The last line, because whoever reads exit 0 reads it as done.
    let at = match first.problem.field.as_str() {
        "" => first.file.as_str(),
        field => field,
    };
    let (count, each) = (faults.len(), if faults.len() == 1 { "it" } else { "each" });
    say(format!(
        "U005 · {count} open, first {at} · Written, but nothing builds until {each} is closed."
    ));
}

/// The places that went with their names. Whoever misspelt a type has them back.
pub fn dropped(gone: &[String]) {
    for own in gone {
        say(format!("{own} · dropped, the types have no such name."));
    }
}

/// How many fields the listing of a form has, and which of them have no value. `tell`
/// says what each of those takes. Without `all` a form where nothing is left is not
/// named. `silent` counts the fields that no value mentions and the listing has.
pub fn left(whole: &str, sheet: &Sheet, silent: usize, faults: &[Fault], tell: bool, all: bool) {
    let name = whole.split_once('/').map_or(whole, |(_, name)| name);
    let waits = unanswered(name, sheet, faults);
    let rows = sheet.rows();
    // The names of a type of a service are listed with the type.
    let typed = |name: &String| *sheet.kind() == KIND && sheet.places().contains_key(name);
    let fields = rows.iter().filter(|(name, _, value)| value.is_none() || !typed(name));
    let (open, filled): (Vec<_>, Vec<_>) =
        fields.partition(|(name, _, value)| value.is_none() || waits.contains_key(name));
    let count = open.len() + filled.len() + silent;
    let left: Vec<_> = open.iter().map(|(name, ..)| name.as_str()).collect();
    if left.is_empty() && !all {
        return;
    }
    say(match left.is_empty() {
        true => format!("{whole} · {count} of {count} filled."),
        false => format!(
            "{whole} · {} of {count} filled · left: {}",
            filled.len() + silent,
            left.join(", ")
        ),
    });
    for (name, field, value) in open.iter().filter(|_| tell) {
        say(match value {
            Some(value) => format!("{name}={value}{}", waits[name]),
            None => format!("{name}=? {}", field.takes()),
        });
    }
}

/// The names of one type: where the provider has each field, and its text for
/// each constructor. The types themselves are in their own file.
fn typed(root: &Path, name: &str, ty: &str, parts: &Parts) -> Result<(), Diagnostic> {
    let data = place(name, TYPES);
    let sheet = parts.sheet.clone().unwrap_or_default();
    let source = parts.types.as_deref().unwrap_or("");
    let (decls, found) = types::read(name, source, &sheet);
    let found: Vec<_> = found.into_iter().filter(Fault::is_wrong).collect();
    if !found.is_empty() && parts.types.is_some() {
        return Err(report(&found));
    }
    let judged = judge(name, parts);
    let seen = judged.lowered.as_ref();
    let seen = seen.map(|lowered| Survey::of(&lowered.destination, &judged.samples));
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
    let showing = judged.lowered.as_ref();
    let showing = showing.map(|lowered| evidence::showing(lowered, &judged.samples));
    let showing = showing.unwrap_or_default();
    for types::Named { name, in_path, now } in &names {
        say(match now {
            _ if *in_path => format!("{name} · in the path of its call"),
            Some(now) => {
                let given = sheet.places().contains_key(name);
                let from = showing.get(name).filter(|_| given);
                format!("{name}={now}{}", shown_by(from))
            }
            None => {
                let field = KIND.about(name).expect("a name of a type");
                format!("{name}=? {}", field.takes())
            }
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
    Ok(())
}

/// A call as a program writes it, with a row for each outcome. It checks as it
/// stands, so an author changes it and does not guess.
pub fn usage(root: &Path, whole: &str) -> Result<(), Diagnostic> {
    let (_, destination, call) = named(whole)?;
    let call = call.unwrap_or("");
    let parts = super::named(root, destination)?;
    let lowered = complete(destination, &parts)?;
    let d = &lowered.destination;
    let Some(spec) = d.calls.get(call) else {
        return Err(wrong("Name one call, as aivk form outbound/gateway.charge --use."));
    };
    // The compiler says which names need their module.
    let own = format!("{}{destination}", outbound::PREFIX);
    let policy = aiv_transition::Policy {
        imports: [own.clone(), outbound::OUTCOME.to_owned()].into(),
        ..Default::default()
    };
    let known = BTreeMap::from([(destination.to_owned(), d.clone())]);
    let policies = BTreeMap::from([("main".to_owned(), policy)]);
    let names = Index::build(&BTreeMap::new(), &policies, &known, &[])?;
    let of = |name: &str| names.spelled(&policies["main"], &own, name);
    let host = |name: &str| names.spelled(&policies["main"], outbound::OUTCOME, name);
    let record = input_type(call);
    let inputs = lowered.decls.iter().find(|decl| decl.name == record);
    let inputs = inputs.map_or(&[][..], |decl| &decl.items);
    let own = |item: &Item| spec.distinct.get(&item.name).map(|own| of(own));
    let given = inputs.iter().map(|item| match own(item) {
        Some(own) => format!("{own}({})", item.name),
        None => item.name.clone(),
    });
    let given: Vec<_> = given.collect();
    let sent = format!("{destination}.{call}({})", given.join(","));
    let sent = crate::equations::chained(&sent).unwrap_or(sent);
    let names: String = inputs
        .iter()
        .map(|item| format!(" {}", item.name))
        .collect();
    // No equation can have a name that every module has, such as find.
    let name = match crate::equations::taken(call) {
        true => format!("{call}_{destination}"),
        false => call.to_owned(),
    };
    // One text of the record, so that the row shows how to read it.
    let text = |ty: &str| {
        let decl = lowered.decls.iter().find(|decl| decl.name == ty)?;
        let text = decl
            .items
            .iter()
            .find(|i| i.single() && i.base == "String")?;
        let rest = if decl.items.len() > 1 { ", .." } else { "" };
        Some((
            text.name.clone(),
            format!("{}({}{rest})", of(ty), text.name),
        ))
    };
    let read = text(&spec.reply);
    let field = read.as_ref().map(|(name, _)| format!("reply.{name}"));
    let reply = format!("reply {}", of(&spec.reply));
    let states = states(call, &reply, &of, spec, &lowered.decls, field.as_deref());
    let asked: Vec<_> = states
        .iter()
        .map(|(name, _)| format!("{name}(reply)"))
        .collect();
    let blank = |text: &str| (String::new(), format!("{text:?}"));
    let (reply, answered) = match (asked.is_empty(), read) {
        (false, _) => ("reply, ".into(), asked.join(" <> \", \" <> ")),
        (true, Some((name, row))) => (format!("reply: {row}, "), name),
        (true, None) => blank("answered"),
    };
    let refusal = d.error.as_deref().and_then(text);
    let refusal = refusal.map(|(name, row)| (format!("refusal: {row}, "), name));
    let (refusal, refused) = refusal.unwrap_or_else(|| blank("refused"));
    for line in [
        format!(
            "The module that calls it needs the grant: aivk form modules/MODULE 'grants+=Http<{destination}>'. That brings {destination} and outbound, without an import. A function that also prints declares !Http<{destination}>,Print. aivk check says if another module shares one of these names."
        ),
        format!("{name}{names}!Http<{destination}> ="),
        format!("  result = {sent}"),
        format!("  {call}_told(result)"),
        String::new(),
        format!("{call}_told result = case result"),
        format!("  {}({reply}..) -> {answered}", host("Answered")),
        format!("  {}({refusal}..) -> {refused}", host("Refused")),
        format!("  {}(_) -> \"not sent\"", host("Unsent")),
        format!("  {}(..) -> \"unknown\"", host("Unknown")),
    ] {
        say(line);
    }
    for line in states.into_iter().flat_map(|(_, lines)| lines) {
        say(line);
    }
    Ok(())
}

/// Every state that one reply always has, with the fields that lead to it. A state
/// in a list, or in a record that may be missing, is not among them.
fn found<'a>(of: &Decl, decls: &'a [Decl], path: &[&'a str]) -> Vec<(Vec<&'a str>, &'a Item)> {
    let mut all = Vec::new();
    let Some(own) = decls.iter().find(|decl| decl.name == of.name) else {
        return all;
    };
    for item in &own.items {
        let Some(decl) = decls.iter().find(|decl| decl.name == item.base) else {
            continue;
        };
        let path = [path, &[item.name.as_str()]].concat();
        if decl.set || decl.by.is_some() {
            if item.single() || item.optional() {
                all.push((path, item));
            }
        } else if item.single() {
            all.extend(found(decl, decls, &path));
        }
    }
    all
}

/// An answer is no success: a charge can arrive with the state Failed. So the
/// example asks for each state that the reply has, also one that may be missing.
/// The name of each function, and its lines.
fn states(
    call: &str,
    reply: &str,
    of: &dyn Fn(&str) -> String,
    spec: &Call,
    decls: &[Decl],
    text: Option<&str>,
) -> Vec<(String, Vec<String>)> {
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    let whole = find(&spec.reply);
    let mut used = BTreeSet::new();
    let all = whole.map_or(Vec::new(), |reply| found(reply, decls, &[]));
    let one = |(path, item): (Vec<&str>, &Item)| {
        let decl = find(&item.base).expect("found above");
        let set = decl.items.iter().map(|item| (item.constructor.clone(), 0));
        let cases = decls.iter().filter(|d| d.of.as_ref() == Some(&decl.name));
        let cases = cases.map(|case| (case.constructor.clone(), case.items.len()));
        // NAME_told is the function above. No field of a reply makes that name.
        let base = format!("{call}_told_{}", path.join("_"));
        let more = (2..).map(|n| format!("{base}_{n}"));
        let mut names = std::iter::once(base.clone()).chain(more);
        let name = names.find(|name| used.insert(name.clone()));
        let name = name.expect("a number that is free");
        let mut lines = vec![
            String::new(),
            format!("{name} {reply} = case reply.{}", path.join(".")),
        ];
        let rest = text.map_or(String::new(), |read| format!(" <> {read}"));
        let mut row = |pattern: String, word: String| {
            let word = if rest.is_empty() { word } else { word + " " };
            lines.push(format!("  {pattern} -> {word:?}{rest}"));
        };
        let other = decl.other.iter().map(|name| (name.clone(), 1));
        for (constructor, fields) in set.chain(cases).chain(other) {
            let fields = match fields {
                0 => String::new(),
                1 => "(_)".into(),
                _ => "(..)".into(),
            };
            let form = format!("{}{fields}", of(&constructor));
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
    all.into_iter().map(one).collect()
}

/// The file has no value that the Kit believes. The seal has, so one line fills the
/// form again. Whether those values are approved is not said here.
pub fn damaged(name: &str, seal: Option<&Seal>) -> Diagnostic {
    let at = place(name, FORM);
    let again = seal.map(|seal| {
        let rows = seal.sheet.rows();
        let given = rows
            .iter()
            .filter_map(|(name, _, value)| Some((name, (*value)?)));
        let given = given.map(|(name, value)| format!(" {}", argument(&format!("{name}={value}"))));
        let given: String = given.collect();
        format!("aivk form {OUTBOUND}/{name}{given}")
    });
    let again = again.unwrap_or(format!("aivk form {OUTBOUND}/{name}"));
    Diagnostic::project("U000", format!(
        "{at} · This is no form that this Kit writes. Take it back from git, or remove it and fill it again with {again}"
    ))
}
