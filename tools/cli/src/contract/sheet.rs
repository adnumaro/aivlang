//! What an author sees of a form and how one is filled. The Kit lists the
//! fields in their order, each under its whole name with its value or with what
//! it takes. It tells the details of one when somebody asks. The author gives
//! values, and the Kit checks them and writes the file. There is no line to
//! delete and no place for a field that nobody defined.
//!
//! A fill asks `judge`, which is what a check asks. It takes a value back that is
//! wrong, or that alone makes something else wrong. It writes every other one,
//! and says what is still wrong.
use super::{
    CALL, FORM, Fault, OUTBOUND, Parts, Problem, TYPES, complete, evidence,
    evidence::Survey,
    file::{self, Sheet},
    files, fill, form, judge,
    judge::Judged,
    place, problem, put, regular, report, say,
    seal::Seal,
    types::{self, Decl, Item},
};
use crate::Diagnostic;
use aiv_transition::{Call, input_type, show::Message, type_name};
use std::{collections::BTreeMap, collections::BTreeSet, path::Path};

fn wrong(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U000", why)
}

/// One line for each name, in the spelling that fills it, and the recording that
/// shows a place.
fn list(sheet: &Sheet, only: impl Fn(&str) -> bool, showing: &BTreeMap<String, String>) {
    for (name, field, value) in sheet.rows() {
        if !only(&name) {
            continue;
        }
        say(match value {
            None => format!("{name}=? {}", field.takes()),
            Some(value) => {
                let place = sheet.places().contains_key(&name);
                let from = showing.get(&name).filter(|_| place);
                format!("{name}={value}{}", shown_by(from))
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
    match file::read(&bytes) {
        Some((_, sheet)) => list(&sheet, |_| true, &BTreeMap::new()),
        None => {
            let digest = crate::runtime::shape_id(&format!("{bytes:?}"));
            say(format!("No form that this Kit writes · {}", &digest[..16]));
        }
    }
    Ok(())
}

pub fn sheet(root: &Path, name: &str, given: &[String], remove: bool) -> Result<(), Diagnostic> {
    let (destination, part) = match name.split_once('.') {
        Some((destination, part)) => (destination, Some(part)),
        None => (name, None),
    };
    let known = |part: &str| form::plain(part) || type_name(part);
    if !form::plain(destination) || !part.is_none_or(known) {
        return Err(wrong(
            "Name a destination with at most 48 lowercase letters, digits and _ and no word of the language, as gateway. For a part of it add a call, as gateway.charge, or a type, as gateway.Charge.",
        ));
    }
    let mut parts = files(root, destination)?;
    let sheet = parts.sheet.get_or_insert_default();
    if remove {
        // A field belongs to the definition. A call is the author's.
        let gone = part.filter(|_| given.is_empty());
        if !gone.is_some_and(|call| sheet.remove(call)) {
            return Err(wrong(
                "Name one call to remove, as aivk form gateway.charge --remove.",
            ));
        }
        put(
            root,
            &place(destination, FORM),
            file::write(destination, sheet),
        )?;
        say(format!("{name} · removed."));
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
            "A value has its whole name. Write aivk form {destination} charge.path=.. for one of a call, and Charge.order=.. for one of a type."
        )));
    }
    if given.iter().all(|text| !text.contains('=')) {
        let source = parts.types.clone().unwrap_or_default();
        let sheet = parts.sheet.clone().unwrap_or_default();
        let (decls, _) = types::read(destination, &source, &sheet);
        for asked in given {
            details(asked, &sheet, &decls)
                .map_err(|why| report(&[Fault::wrong(&place(destination, FORM), why)]))?;
        }
        return Ok(());
    }
    give(root, destination, parts, given)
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
    list(&sheet, own, &showing.unwrap_or_default());
    let rows = sheet.rows();
    let mut open = rows.iter().filter(|(name, _, v)| v.is_none() && own(name));
    if let Some((first, ..)) = open.next() {
        let kinds = match (call, sheet.calls().is_empty()) {
            (None, true) => vec![OUTBOUND],
            (None, false) => vec![OUTBOUND, CALL],
            (Some(_), _) => vec![CALL],
        };
        let kinds: Vec<_> = kinds
            .iter()
            .map(|kind| form::open_names(form::fields(kind)))
            .collect();
        say(format!(
            "Fill in one command: aivk form {name} {first}=.. Ask about a field: aivk form {name} {first}. An operator approves all but {}.",
            kinds.join(", ")
        ));
    } else if sheet.calls().is_empty() {
        say(format!(
            "No call yet. Give one a name: aivk form {name} CALL.method=.."
        ));
    }
}

/// What one field is about, in the words of the Kit. A file has the same words,
/// or it is no form.
fn details(name: &str, sheet: &Sheet, decls: &[Decl]) -> Result<(), Problem> {
    let Some(field) = form::about(name) else {
        // The rule about a value names what is wrong with a name too.
        return form::judge(name, "none").map(|_| ());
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
    say(format!("{name} · {}", field.takes()));
    say(format!("Details: {}", field.details));
    say(format!("Example: {name}={example}"));
    if let Some(now) = now {
        say(format!("Now: {name}={now}"));
    }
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

/// The faults that are more than open, each by the file, the code and the name.
fn wrongs(judged: &Judged) -> Vec<&Fault> {
    judged.faults.iter().filter(|f| f.is_wrong()).collect()
}

fn same(one: &Fault, other: &Fault) -> bool {
    let spot = |fault: &Fault| {
        let problem = &fault.problem;
        (
            fault.file.clone(),
            problem.code.clone(),
            problem.field.clone(),
        )
    };
    spot(one) == spot(other)
}

/// Fill in what somebody gives, and write what stands.
fn give(root: &Path, name: &str, mut parts: Parts, given: &[String]) -> Result<(), Diagnostic> {
    let at = place(name, FORM);
    let before = parts.sheet.clone().unwrap_or_default();
    let mut sheet = before.clone();
    let mut refused = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut not = Vec::new();
    for text in given {
        let (own, value) = text.split_once('=').unwrap_or((text, ""));
        let set = match seen.insert(own) {
            true => sheet.set(own, value),
            false => Err(problem("U002", 0, own, "Given twice.")),
        };
        match set {
            Ok(()) => taken.push(own.into()),
            Err(why) => {
                not.push(why.field.to_string());
                refused.push(Fault::wrong(&at, why));
            }
        }
    }
    parts.sheet = Some(sheet);
    let judged = settle(
        name,
        &mut parts,
        &before,
        &mut taken,
        &mut not,
        &mut refused,
    );
    let sheet = parts.sheet.clone().unwrap_or_default();
    if sheet != before {
        put(root, &at, file::write(name, &sheet))?;
    }

    let still = wrongs(&judged);
    if !refused.is_empty() || !still.is_empty() {
        let list = |names: &[String]| match names {
            [] => "none".into(),
            names => names.join(", "),
        };
        let not = match &not[..] {
            [] => String::new(),
            not => format!(" · not taken: {}", list(not)),
        };
        say(format!("{name} · accepted: {}{not}", list(&taken)));
    }
    let rows = sheet.rows();
    let fields = rows
        .iter()
        .filter(|(name, ..)| !sheet.places().contains_key(name));
    let (open, filled): (Vec<_>, Vec<_>) = fields.partition(|(_, _, value)| value.is_none());
    let all = open.len() + filled.len();
    let left: Vec<_> = open.iter().map(|(name, ..)| name.as_str()).collect();
    say(match left.is_empty() {
        true => format!("{name} · {all} of {all} filled."),
        false => format!(
            "{name} · {} of {all} filled · left: {}",
            filled.len(),
            left.join(", ")
        ),
    });
    // The reason below says what a refused one takes.
    let told: BTreeSet<_> = not.iter().map(String::as_str).collect();
    for (name, field, _) in open
        .iter()
        .filter(|(name, ..)| !told.contains(name.as_str()))
    {
        say(format!("{name}=? {}", field.takes()));
    }
    if sheet.calls().is_empty() {
        say(format!(
            "No call yet. Give one a name: aivk form {name} CALL.method=.."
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
    if !still.is_empty() {
        let names = still
            .iter()
            .map(|fault| match fault.problem.field.as_str() {
                "" => fault.file.clone(),
                field => field.into(),
            });
        let names: Vec<_> = names.collect();
        say(format!("{name} · still wrong: {}", names.join(", ")));
    }
    let still = judged.faults.into_iter().filter(Fault::is_wrong);
    refused.extend(still);
    match refused.is_empty() {
        true => Ok(()),
        false => Err(report(&refused)),
    }
}

/// Take back each value that is wrong where it stands now, and each one that alone
/// makes something else wrong. What was wrong before is no reason to refuse a
/// value, so nobody is locked out of a form.
fn settle(
    name: &str,
    parts: &mut Parts,
    before: &Sheet,
    taken: &mut Vec<String>,
    not: &mut Vec<String>,
    refused: &mut Vec<Fault>,
) -> Judged {
    let at = place(name, FORM);
    let with = |sheet: &Sheet| {
        let sheet = Some(sheet.clone());
        judge(
            name,
            &Parts {
                sheet,
                ..parts.clone()
            },
        )
    };
    let old = with(before);
    let old = wrongs(&old);
    let mut sheet = parts.sheet.clone().unwrap_or_default();
    let judged = loop {
        let judged = with(&sheet);
        let mut again = false;
        for fault in wrongs(&judged) {
            let own = fault.problem.field.as_str();
            let given = taken
                .iter()
                .position(|name| name == own && fault.file == at);
            if let Some(i) = given {
                sheet.restore(own, before);
                not.push(taken.remove(i));
                let Problem { code, why, .. } = &fault.problem;
                refused.push(Fault::wrong(&at, problem(code, 0, own, why.clone())));
                again = true;
            }
        }
        if again {
            continue;
        }
        let new = |judged: &Judged| -> Vec<(String, String, Message)> {
            let own = wrongs(judged).into_iter();
            let own = own.filter(|fault| !old.iter().any(|old| same(old, fault)));
            own.map(|Fault { file, problem, .. }| {
                let line = match problem.line {
                    0 => String::new(),
                    n => format!("{file} line {n} "),
                };
                let spot = format!("{line}{}", problem.field);
                (spot, problem.code.clone(), problem.why.clone())
            })
            .collect()
        };
        let now = new(&judged);
        // A value that was open before breaks no rule there either, which says
        // nothing about this one. And another host has other recordings.
        let had = |own: &&String| before.get(own).is_some() || own.contains(char::is_uppercase);
        let told = |own: &str| own.contains(char::is_uppercase) || own.ends_with("reply");
        let own = taken.iter().enumerate().filter(|(_, own)| had(own));
        let guilty = own.into_iter().find_map(|(i, own)| {
            let shown = now.iter().any(|(_, code, _)| code == "U005");
            if shown && !told(own) && own != "error" {
                return None;
            }
            let mut other = sheet.clone();
            other.restore(own, before);
            let left = new(&with(&other));
            let less = left.len() < now.len() && left.iter().all(|one| now.contains(one));
            let gone = now.iter().find(|one| !left.contains(one));
            gone.filter(|_| less).map(|gone| (i, other, gone.clone()))
        });
        let Some((i, other, (spot, _, why))) = guilty else {
            break judged;
        };
        let own = taken.remove(i);
        let why = format!("With this value {spot} is wrong. {why}");
        refused.push(Fault::wrong(&at, problem("U003", 0, &own, why)));
        not.push(own);
        sheet = other;
    };
    parts.sheet = Some(sheet);
    judged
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
                let field = form::about(name).expect("a name of a type");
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
pub fn usage(root: &Path, name: &str) -> Result<(), Diagnostic> {
    let (destination, call) = name.split_once('.').unwrap_or((name, ""));
    let parts = super::named(root, destination)?;
    let lowered = complete(destination, &parts)?;
    let d = &lowered.destination;
    let Some(spec) = d.calls.get(call) else {
        return Err(wrong("Name one call, as aivk form gateway.charge --use."));
    };
    let record = input_type(call);
    let inputs = lowered.decls.iter().find(|decl| decl.name == record);
    let inputs = inputs.map_or(&[][..], |decl| &decl.items);
    let given = inputs.iter().map(|item| {
        let name = item.name.clone();
        match spec.distinct.get(&item.name) {
            Some(own) => format!("{destination}.{own}({name})"),
            None => name,
        }
    });
    let given: Vec<_> = given.collect();
    let names = inputs.iter().map(|item| format!(" {}", item.name));
    let names: String = names.collect();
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
    destination: &str,
    call: &str,
    spec: &Call,
    decls: &[Decl],
    text: Option<&(String, String)>,
) -> Vec<(String, Vec<String>)> {
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    let reply = find(&spec.reply);
    let mut used = BTreeSet::new();
    let all = reply.map_or(Vec::new(), |reply| found(reply, decls, &[]));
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
            format!(
                "{name} reply:{destination}.{} = case reply.{}",
                spec.reply,
                path.join(".")
            ),
        ];
        let rest = text.map_or(String::new(), |(_, read)| format!(" <> {read}"));
        let mut row = |pattern: String, word: String| {
            let word = if rest.is_empty() { word } else { word + " " };
            lines.push(format!("  {pattern} -> {word:?}{rest}"));
        };
        let other = decl.other.iter().map(|name| (name.clone(), 1));
        for (constructor, fields) in set.chain(cases).chain(other) {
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
        format!("aivk form {name}{given}")
    });
    let again = again.unwrap_or("aivk form".into());
    wrong(format!(
        "{at} · This is no form that this Kit writes. Take it back from git, or remove it and fill it again with {again}"
    ))
}

/// One argument of a shell, for somebody who copies a command.
fn argument(text: &str) -> String {
    let word = |b: u8| b.is_ascii_alphanumeric() || b"_-.,/=:@".contains(&b);
    match text.bytes().all(word) {
        true => text.into(),
        false => format!("'{}'", text.replace('\'', "'\\''")),
    }
}
