//! Contract files, in contracts/. The extension says which grammar and which
//! judge apply. A .form holds values for a definition that the Kit owns. A
//! .shape declares data that only the provider can name, and recordings judge
//! it. Neither accepts what the other holds. Together they lower to the
//! manifest's outbound table, which keeps one checker and one host plan. A .seal
//! is the Kit's record of what an operator approved: all authority, and each
//! claim about the provider that no recording shows.
mod evidence;
mod file;
mod fill;
mod form;
mod record;
mod seal;
mod shape;
mod sheet;
mod trust;

use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_transition::{
    Approval, Call, Case, Choice, Destination, Samples, input_type, request_header,
    show::{self, Foreign, Message, Name, Shown},
    shown,
};
use evidence::Stated;
use seal::{Row, Seal};
use serde_json::json;
use shape::{Decl, Place};
pub use sheet::sheet;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use trust::{Key, Role, Trust};

const DIR: &str = "contracts";
const OUTBOUND: &str = "outbound";
const CALL: &str = "outbound/call";
const FORM: &str = "form";
const SHAPE: &str = "shape";
const SEAL: &str = "seal";

/// From this edition on every real place needs an approval, wherever a project
/// declares it. A contract asks for one in every edition, because a project
/// opts into it. An older table keeps what it had.
const ASKS_SINCE: i64 = 5;

/// What the host sends to a test double before anybody approved the contract.
/// A contract that nobody approved never reads a variable of the environment.
pub const DOUBLE: &str = "aiv-test-credential";

struct Problem {
    code: &'static str,
    /// Zero when the problem has no line of its own.
    line: usize,
    field: Shown,
    why: Message,
}

type Res<T> = Result<T, Problem>;

fn problem(code: &'static str, line: usize, field: &str, why: impl Into<Message>) -> Problem {
    Problem {
        code,
        line,
        field: match field {
            "" => Shown::default(),
            field => Name(field).into(),
        },
        why: why.into(),
    }
}

/// What to do about every problem of a kind, said once under all of them.
fn repair(code: &str) -> &'static str {
    match code {
        "U006" => "Undo what you did not mean. An operator decides on the rest.",
        "U008" => "Inputs go by position, so a swap of two alike would compile.",
        _ => "",
    }
}

/// Say where: in the text for a reader, and as data for the first problem. The
/// author pays for each word, so a file, a sentence and a repair appear once.
fn report(problems: &[(String, Problem)]) -> Diagnostic {
    const LINES: usize = 12;
    let (mut file, mut why) = ("", "");
    let mut lines = Vec::new();
    for (at, p) in problems.iter().take(LINES) {
        let same = at == file;
        let place = (!same).then(|| Name(at).into());
        let line = (p.line > 0).then(|| shown!["line ", p.line]);
        let field = (!p.field.is_empty()).then(|| p.field.clone());
        let reason = (why != &*p.why).then(|| Shown::from(&p.why));
        let parts = [place, line, field, reason].into_iter().flatten();
        let indent = if same { "  " } else { "" };
        lines.push(shown![indent, Shown::list(parts, " · ")]);
        (file, why) = (at, &p.why);
    }
    if problems.len() > LINES {
        lines.push(shown!["and ", problems.len() - LINES, " more"]);
    }
    let (file, first) = &problems[0];
    match (repair(first.code), problems.len()) {
        ("", _) => {}
        (repair, 1) => {
            let line = lines.pop().unwrap_or_default();
            lines.push(shown![line, " ", repair]);
        }
        (repair, _) => lines.push(repair.into()),
    }
    let mut found = Diagnostic::project(first.code, Message::lines(&lines));
    let line = Some(first.line).filter(|line| *line > 0);
    let field = first.field.as_str();
    let mut details = serde_json::json!({"file":file,"line":line,"field":field});
    if problems.len() > 1 {
        details["count"] = problems.len().into();
    }
    found.details = Some(Box::new(details));
    found
}

/// One line of the Kit about a contract. What it holds of a file or a reply was
/// quoted where it came in.
fn say(line: impl Into<Message>) {
    show::say((&line.into()).into());
}

/// The same for each line of a longer text.
fn say_lines(text: &str) {
    text.lines().for_each(|line| say(line.to_owned()));
}

/// The start of a longer text that the Kit did not write.
fn short(text: &str) -> String {
    Foreign(&text.chars().take(64).collect::<String>()).to_string()
}

fn located(file: &str, problem: Problem) -> Diagnostic {
    report(&[(file.into(), problem)])
}

/// Where the Kit keeps a file. A call has the name of its destination first.
fn place(name: &str, extension: &str) -> String {
    let kind = if name.contains('.') { CALL } else { OUTBOUND };
    format!("{DIR}/{kind}/{name}.{extension}")
}

/// The first word of a line when it can be a name. Anything else may be a
/// pasted value, which a diagnostic never repeats.
fn label(text: &str) -> &str {
    let word = text.split([':', ' ', '=', '(', ',']).next().unwrap_or("");
    if identifier(word) { word } else { "this line" }
}

/// Split at separators outside quotes and parentheses. None when unbalanced
/// or when a piece is empty.
fn split(text: &str, separator: char) -> Option<Vec<&str>> {
    let (mut pieces, mut start, mut depth, mut quoted) = (Vec::new(), 0, 0usize, false);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.checked_sub(1)?,
            c if c == separator && !quoted && depth == 0 => {
                pieces.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    pieces.push(text[start..].trim());
    (!quoted && depth == 0 && pieces.iter().all(|p| !p.is_empty())).then_some(pieces)
}

/// The files of one destination: its form, its shape, its seal, one form a
/// call, and the samples that judge them.
#[derive(Clone, Default, PartialEq)]
struct Parts {
    outbound: Option<String>,
    shape: Option<String>,
    seal: Option<String>,
    calls: BTreeMap<String, String>,
    samples: Option<String>,
}

/// The regular files of one kind. Its folder says what they are, so nothing
/// else may lie there and no other folder may exist.
fn scan(root: &Path, kind: &str) -> Result<Vec<(String, String)>, Diagnostic> {
    let folder = format!("{DIR}/{kind}").trim_end_matches('/').to_owned();
    let dir = root.join(&folder);
    let mut found = Vec::new();
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
        return Err(Diagnostic::project(
            "U000",
            format!("Expected a regular {folder}/ directory."),
        ));
    }
    if !dir.try_exists()? {
        return Ok(found);
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let file = entry.file_name().to_string_lossy().to_string();
        let ty = entry.file_type()?;
        if file == ".DS_Store" && ty.is_file() {
            continue;
        }
        let inner = format!("{kind}/{file}");
        let defined = |name: &str| form::KINDS.iter().any(|(kind, _)| *kind == name);
        if ty.is_dir() && defined(inner.trim_start_matches('/')) {
            continue;
        }
        if !ty.is_file() || kind.is_empty() {
            return Err(misplaced(&format!("{folder}/{}", Name(&file))));
        }
        if kind == OUTBOUND && file.ends_with(&format!(".{}", file::AIVF)) {
            continue;
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|e| Diagnostic::project("U000", format!("{folder}/{} · {e}", Name(&file))))?;
        found.push((file, text));
    }
    Ok(found)
}

fn misplaced(at: &str) -> Diagnostic {
    Diagnostic::project(
        "U000",
        format!(
            "{at} · The folder says what a file is. {DIR}/{OUTBOUND}/ holds NAME.{FORM}, NAME.{SHAPE} and NAME.{SEAL}, and {DIR}/{CALL}/ holds NAME.CALL.{FORM}. Nothing else is a contract."
        ),
    )
}

/// The destinations that the Kit keeps in a file of its own.
fn sheets(root: &Path) -> Result<Vec<(String, file::Sheet)>, Diagnostic> {
    let folder = root.join(DIR).join(OUTBOUND);
    let mut found = Vec::new();
    if !folder.is_dir() {
        return Ok(found);
    }
    for entry in fs::read_dir(folder)? {
        let file = entry?.file_name().to_string_lossy().to_string();
        let Some(name) = file.strip_suffix(&format!(".{}", file::AIVF)) else {
            continue;
        };
        let at = sheet::place(name);
        let own = root.join(&at);
        let bytes = if own.is_symlink() {
            Vec::new()
        } else {
            fs::read(own)?
        };
        match file::decode(&bytes) {
            Some((inside, sheet)) if inside == name && identifier(name) => {
                found.push((name.into(), sheet));
            }
            _ => return Err(sheet::damaged(&at)),
        }
    }
    Ok(found)
}

fn load(root: &Path) -> Result<BTreeMap<String, Parts>, Diagnostic> {
    let mut contracts = BTreeMap::<String, Parts>::new();
    scan(root, "")?;
    // shortcut: a destination can still have text forms. Refuse them when the
    // tests, the replay and `contract outbound` and `call` use the Kit's file.
    for (name, sheet) in sheets(root)? {
        let parts = contracts.entry(name).or_default();
        parts.outbound = Some(file::lines(OUTBOUND, &sheet.fields));
        let calls = sheet.calls.iter();
        parts.calls = calls
            .map(|(call, values)| (call.clone(), file::lines(CALL, values)))
            .collect();
    }
    for (file, text) in scan(root, OUTBOUND)? {
        let known = |(name, _): &(&str, &str)| identifier(name);
        let Some((name, extension)) = file.split_once('.').filter(known) else {
            return Err(misplaced(&format!("{DIR}/{OUTBOUND}/{}", Name(&file))));
        };
        let parts = contracts.entry(name.into()).or_default();
        *match extension {
            FORM => &mut parts.outbound,
            SHAPE => &mut parts.shape,
            SEAL => &mut parts.seal,
            _ => {
                return Err(misplaced(&format!("{DIR}/{OUTBOUND}/{}", Name(&file))));
            }
        } = Some(text);
    }
    for (file, text) in scan(root, CALL)? {
        let words: Vec<_> = file.split('.').collect();
        let [name, call, FORM] = words[..] else {
            return Err(misplaced(&format!("{DIR}/{CALL}/{}", Name(&file))));
        };
        if !identifier(name) || !identifier(call) {
            return Err(misplaced(&format!("{DIR}/{CALL}/{}", Name(&file))));
        }
        let parts = contracts.entry(name.into()).or_default();
        parts.calls.insert(call.into(), text);
    }
    for (name, parts) in &mut contracts {
        parts.samples = match fs::read_to_string(root.join(format!("samples/{name}.toml"))) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
    }
    Ok(contracts)
}

/// A destination as an outbound table declares it, and every statement of its
/// contracts by what it rests on.
struct Lowered {
    destination: Destination,
    /// An approval covers these: what the program can send and where.
    authority: Vec<Row>,
    /// The provider's data. A recording or a claim covers the judged names.
    decls: Vec<Decl>,
    judged: BTreeSet<String>,
    /// What the forms state about the provider, under the same rule.
    stated: Vec<Stated>,
}

/// Stands for a reply that nobody has seen yet, so that a draft can send.
const UNSEEN: &str = "Unrecorded";

/// Stands for the texts of a choice that nobody has listed yet.
const UNSAID: &str = "unrecorded-";

/// Lower the files of one destination. A draft is approved and recorded before
/// anybody knows the reply: every sealed value is there, and what comes back
/// may still have holes. No command builds or runs a draft.
fn lower(name: &str, parts: &Parts, draft: bool) -> Result<Lowered, Diagnostic> {
    let file = place(name, FORM);
    let data = place(name, SHAPE);
    let absent = |file: &str, why: &str| {
        Diagnostic::project("U000", format!("{file} · This file is missing. {why}"))
    };
    let Some(outbound) = &parts.outbound else {
        return Err(absent(
            &file,
            &format!(
                "Other files refer to this destination. Create it with aivk contract outbound {name}."
            ),
        ));
    };
    let in_form = |p| located(&file, p);
    let in_shape = |p| located(&data, p);
    // A check costs the author a round, so one says everything that is wrong
    // with any file of the destination.
    let mut wrong: Vec<(String, Problem)> = Vec::new();
    let slots = form::read(outbound, form::OUTBOUND, draft).unwrap_or_else(|found| {
        wrong.extend(found.into_iter().map(|p| (file.clone(), p)));
        Vec::new()
    });
    let mut read = None;
    if !slots.is_empty() {
        read = Some(destination(&slots).map_err(in_form)?);
    }
    let mut calls = BTreeMap::new();
    let mut forms = BTreeMap::new();
    for (call, text) in &parts.calls {
        let at = place(&format!("{name}.{call}"), FORM);
        let found = match form::read(text, form::CALL, draft) {
            Ok(slots) => match self::call(call, &slots) {
                Ok(spec) => {
                    calls.insert(call.clone(), spec);
                    forms.insert(call.clone(), (at, slots));
                    continue;
                }
                Err(p) => vec![p],
            },
            Err(found) => found,
        };
        wrong.extend(found.into_iter().map(|p| (at.clone(), p)));
    }
    let Some(text) = &parts.shape else {
        return Err(absent(
            &data,
            "It declares the records that the provider sends and takes.",
        ));
    };
    let (decls, found) = shape::parse(text, draft);
    let whole = found.is_empty();
    wrong.extend(found.into_iter().map(|p| (data.clone(), p)));
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    // A line that nobody could read makes no other line wrong.
    let clear = |decl: &Decl| {
        let known = |item: &shape::Item| shape::plain(&item.base) || find(&item.base).is_some();
        !decl.broken && (whole || decl.items.iter().all(known))
    };
    // What depends on the other field is wrong where it is missing.
    if let Some((d, error)) = &read
        && d.error.is_none()
        && !error.hole()
        && let Some((call, _)) = calls.iter().find(|(_, call)| !call.refuse.is_empty())
    {
        let why = format!(
            "{name}.{call} lists refuse, so name the record that a refusal carries, as error: Problem."
        );
        wrong.push((file.clone(), error.wrong(why)));
    }
    let fixed = read
        .as_ref()
        .map(|(d, _)| d.fixed.clone())
        .unwrap_or_default();

    // A record that a call takes becomes its inputs. The rest are the types.
    let mut inputs = Vec::new();
    for call in parts.calls.keys().filter(|call| !forms.contains_key(*call)) {
        // The form of this call is wrong. Its inputs may be too.
        let named = find(&input_type(call)).filter(|decl| clear(decl) && !decl.set);
        if let Some(decl) = named {
            let found = request(decl, find, &fixed, "").into_iter();
            let found = found.chain(confusable(decl));
            wrong.extend(found.map(|p| (data.clone(), p)));
        }
    }
    for (call, (at, slots)) in &forms {
        let [method, path, record, ..] = &slots[..] else {
            unreachable!("aligned with the definition")
        };
        let Some(record_name) = record.optional().map_err(|p| located(at, p))? else {
            continue;
        };
        let Some(decl) = find(&record_name).filter(|decl| !decl.set && decl.wraps.is_none()) else {
            let why = format!(
                "{} is not declared. Declare it in {data} as record {0} with one field for each value that the call sends.",
                input_type(call)
            );
            if whole {
                wrong.push((at.clone(), record.wrong(why)));
            }
            continue;
        };
        if !clear(decl) {
            continue;
        }
        inputs.push(&decl.name);
        // The path says best what is wrong with an input that belongs in it.
        let placed = template(decl, path);
        let told = |line: usize| placed.iter().any(|(shape, p)| *shape && p.line == line);
        let found = request(decl, find, &fixed, method.choice().unwrap_or(""));
        let found = found.into_iter().filter(|p| !told(p.line));
        let found: Vec<_> = found.chain(confusable(decl)).collect();
        wrong.extend(found.into_iter().map(|p| (data.clone(), p)));
        let placed = placed.into_iter();
        wrong.extend(placed.map(|(shape, p)| (if shape { &data } else { at }.clone(), p)));
        let spec = calls.get_mut(call).expect("lowered above");
        spec.inputs = decl
            .items
            .iter()
            .map(|item| item.row_as(under(&decls, &item.base)))
            .collect();
        spec.distinct = decl
            .items
            .iter()
            .filter(|item| under(&decls, &item.base) != item.base)
            .map(|item| (item.name.clone(), item.base.clone()))
            .collect();
        spec.headers = decl
            .items
            .iter()
            .filter_map(|item| match &item.place {
                Place::Header(header) => Some((header.clone(), item.name.clone())),
                _ => None,
            })
            .collect();
    }
    if !wrong.is_empty() {
        // The outbound form, its calls and the shape, each from the top.
        let rank = |at: &String| (*at != file, *at == data, at.clone());
        wrong.sort_by_key(|(at, p)| (rank(at), p.line));
        return Err(report(&wrong));
    }
    let (mut d, error) = read.expect("read without a problem");
    d.calls = calls;
    for decl in decls.iter().filter(|decl| decl.wraps.is_some()) {
        if !d
            .calls
            .values()
            .any(|call| call.distinct.values().any(|own| *own == decl.name))
        {
            return Err(in_shape(problem(
                "U004",
                decl.line,
                &decl.name,
                "No input of a call has this type. A newtype keeps one input from being mistaken for another. A reply carries plain data.",
            )));
        }
    }
    let replies = |decl: &&Decl| decl.wraps.is_none() && !inputs.contains(&&decl.name);
    for decl in decls.iter().filter(replies) {
        for item in &decl.items {
            let why = if item.travels_out() {
                "header and path place an input of a call. No form names this record in inputs."
            } else if decl.set
                || shape::plain(&item.base)
                || find(&item.base).as_ref().is_some_and(replies)
            {
                continue;
            } else if draft && find(&item.base).is_none() {
                d.types.insert(item.base.clone(), unseen());
                continue;
            } else {
                "The type of this field is not declared in this file as data that the provider sends. Declare it with record, set or choice."
            };
            return Err(in_shape(problem(
                "U004",
                item.line,
                &format!("{}.{}", decl.name, item.name),
                why,
            )));
        }
        let rows = decl.rows();
        if let Some(choice) = &decl.of {
            let text = decl.text().to_owned();
            let choice = d.choices.get_mut(choice).expect("it stands first");
            choice.cases.push(Case { text, rows });
            continue;
        }
        if let Some((by, other)) = &decl.by {
            let (by, other) = (by.clone(), other.clone());
            let cases = Vec::new();
            d.choices
                .insert(decl.name.clone(), Choice { by, other, cases });
            continue;
        }
        let empty = draft && rows.is_empty();
        d.types
            .insert(decl.name.clone(), if empty { unseen() } else { rows });
    }
    if draft {
        // Nobody has written an alternative yet. One that no provider sends
        // keeps the choice, so that the recordings can fill it.
        for (name, choice) in &mut d.choices {
            if choice.cases.is_empty() {
                let text = format!("{UNSAID}{name}");
                choice.cases.push(Case {
                    text,
                    rows: Vec::new(),
                });
            }
        }
    }
    if draft {
        let named = d.calls.values().map(|call| call.reply.clone());
        for name in named.chain(d.error.clone()).collect::<Vec<_>>() {
            if find(&name).is_none() {
                d.types.entry(name).or_insert_with(unseen);
            }
        }
    }
    let record = |name: &str| match find(name) {
        Some(decl) => replies(&decl) && !decl.set && decl.by.is_none(),
        None => draft,
    };
    let undeclared = format!(
        "No record of this name in {data} yet. The first recording adds it. See aivk teach --contract."
    );
    if d.error.as_deref().is_some_and(|name| !record(name)) {
        return Err(in_form(error.wrong(undeclared)));
    }
    for (call, (at, slots)) in &forms {
        if !record(&d.calls[call].reply) {
            return Err(located(at, slots[3].wrong(undeclared)));
        }
    }

    // What only leaves the program rests on the seal, which lists it. A set that
    // also comes back is a statement about the provider.
    let used = |set: &Decl, sent: bool| {
        let users = decls
            .iter()
            .filter(|decl| inputs.contains(&&decl.name) == sent);
        users
            .flat_map(|decl| &decl.items)
            .any(|item| item.base == set.name)
    };
    let sent_only =
        |decl: &Decl| !replies(&decl) || decl.set && used(decl, true) && !used(decl, false);
    let judged: BTreeSet<_> = decls
        .iter()
        .filter(|decl| !sent_only(decl))
        .map(|decl| decl.name.clone())
        .collect();
    for decl in decls.iter().filter(|decl| sent_only(decl)) {
        let line = decl
            .items
            .iter()
            .find(|item| item.claimed)
            .map(|item| item.line);
        if let Some(line) = line.or(decl.claimed.then_some(decl.line)) {
            return Err(in_shape(problem(
                "U004",
                line,
                &decl.name,
                "Only what the provider sends can be claimed. The program sends this, and the seal lists it.",
            )));
        }
    }

    // The manifest's advice is written for TOML. Say it in the contract's terms.
    let Some((key, _)) = d.fault() else {
        let mut authority = granted("", &file, &slots);
        for (call, (at, slots)) in &forms {
            authority.extend(granted(&format!("{call}."), at, slots));
        }
        authority.extend(sent(&data, &decls, &d));
        let mut stated = statements(None, &file, &slots).map_err(in_form)?;
        for (call, (at, slots)) in &forms {
            stated.extend(statements(Some(call), at, slots).map_err(|p| located(at, p))?);
        }
        return Ok(Lowered {
            destination: d,
            authority,
            decls,
            judged,
            stated,
        });
    };
    let keys: Vec<_> = key.split('.').collect();
    Err(match keys[..] {
        ["calls"] => Diagnostic::project(
            "U000",
            format!(
                "{file} · A destination has 1 to 32 calls with distinct names. Create each with aivk contract call {name}.CALL."
            ),
        ),
        ["calls", call] => located(&forms[call].0, forms[call].1[1].refuse()),
        ["calls", call, _] => located(
            &forms[call].0,
            forms[call].1[5].wrong("List each status once across accept and refuse."),
        ),
        ["choices", choice, ref rest @ ..] => {
            // The case and its row, as far as the key names them.
            let mut at = rest.iter().filter_map(|n| n.parse::<usize>().ok());
            let mut cases = decls.iter().filter(|d| d.of.as_deref() == Some(choice));
            let case = at.next().and_then(|n| cases.nth(n));
            let decl = case.or(find(choice)).expect("declared above");
            let item = at.next().and_then(|n| decl.items.get(n));
            let field = item.map_or(decl.name.clone(), |i| format!("{}.{}", decl.name, i.name));
            in_shape(problem(
                "U004",
                item.map_or(decl.line, |item| item.line),
                &field,
                "Not accepted here. A choice has 1 to 64 texts. Each becomes a constructor from the name of the choice and the text in PascalCase, as DatumString, and no two names of this file may agree. key and value belong to a record.",
            ))
        }
        ["types", decl, ..] => {
            let decl = find(decl).expect("declared above");
            let item = keys
                .get(2)
                .and_then(|row| decl.items.get(row.parse::<usize>().ok()?));
            let field = item.map_or(decl.name.clone(), |i| format!("{}.{}", decl.name, i.name));
            in_shape(problem(
                "U004",
                item.map_or(decl.line, |item| item.line),
                &field,
                "Not accepted here. A record or set has 1 to 64 lines. Names are distinct and are no reserved word. Each text becomes a constructor from the name of the set and the text in PascalCase, as StatusPaid, and these stay distinct too. Records do not contain themselves or nest more than six deep. A record with a key has one, a String, and stands in a List.",
            ))
        }
        _ => in_form(
            slots
                .iter()
                .find(|slot| slot.field.name == key)
                .expect("a key of the definition")
                .refuse(),
        ),
    })
}

/// A record that decodes anything. A draft never decodes a reply.
fn unseen() -> Vec<String> {
    vec!["unrecorded:String?".into()]
}

/// What a form states about the provider: the headers that it sends, and what
/// a status means.
fn statements(call: Option<&String>, file: &str, slots: &[form::Slot]) -> Res<Vec<Stated>> {
    let mut found = Vec::new();
    for slot in slots
        .iter()
        .filter(|s| s.field.accepts.contains("[claimed]") && !s.hole())
    {
        for (text, claimed) in slot.stated()? {
            let owner = call.map_or(String::new(), |call| format!("{call}."));
            found.push(Stated {
                row: Row {
                    name: format!("{owner}{}", slot.field.name),
                    value: text.into(),
                    file: file.into(),
                    line: slot.line,
                },
                claimed,
                call: call.cloned(),
            });
        }
    }
    Ok(found)
}

/// The values of a form that its definition seals.
fn granted(owner: &str, file: &str, slots: &[form::Slot]) -> Vec<Row> {
    let sealed = slots.iter().filter(|slot| slot.field.sealed);
    sealed
        .map(|slot| Row {
            name: format!("{owner}{}", slot.field.name),
            value: slot.value.into(),
            file: file.into(),
            line: slot.line,
        })
        .collect()
}

/// What a shape lets out of the program: each input, where it travels, and
/// every text of a set that an input can carry.
fn sent(file: &str, decls: &[Decl], d: &Destination) -> Vec<Row> {
    let row = |name: String, value: String, line: usize| Row {
        name,
        value,
        file: file.into(),
        line,
    };
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    let mut rows = Vec::new();
    let mut sets = BTreeMap::new();
    for record in d.calls.keys().filter_map(|call| find(&input_type(call))) {
        for item in &record.items {
            let name = format!("{}.{}", record.name, item.name);
            // A shared newtype says that two inputs hold the same kind of value.
            let kind = match under(decls, &item.base) {
                plain if plain == item.base => plain.to_owned(),
                plain => format!("{}({plain})", item.base),
            };
            rows.push(row(name, item.travels(&kind), item.line));
            let set = find(&item.base).filter(|decl| decl.set);
            sets.extend(set.map(|set| (&set.name, set)));
        }
    }
    for (name, set) in sets {
        rows.push(row(name.clone(), set.rows().join(" "), set.line));
    }
    // What the program goes on with although nobody described it.
    for decl in decls {
        let open = decl.by.as_ref().is_some_and(|(_, other)| other.is_some());
        if open {
            rows.push(row(decl.name.clone(), decl.chooses(), decl.line));
        }
        for item in decl.items.iter().filter(|item| item.lenient()) {
            let name = format!("{}.{}", decl.name, item.name);
            rows.push(row(name, item.states(), item.line));
        }
    }
    rows
}

fn destination<'a, 's>(slots: &'s [form::Slot<'a>]) -> Res<(Destination, &'s form::Slot<'a>)> {
    let [
        host,
        port,
        timeout,
        max,
        secret,
        loopback,
        body,
        fixed,
        keep,
        error,
    ] = slots
    else {
        unreachable!("aligned with the definition")
    };
    let env = secret.optional()?;
    if env
        .as_ref()
        .is_some_and(|env| !crate::outbound::secret_name(env))
    {
        return Err(secret.refuse());
    }
    let destination = Destination {
        host: host.word()?,
        port: port.number()?,
        timeout_ms: timeout.number()?,
        max_bytes: max.number()?,
        secret_env: env,
        test_loopback: loopback.choice()? == "true",
        body: body.choice()?.into(),
        fixed: fixed.texts()?,
        keep: keep.stated()?.into_iter().map(|(h, _)| h.into()).collect(),
        samples: None,
        error: error.optional()?.filter(|_| !error.hole()),
        types: BTreeMap::new(),
        prefixed: true,
        choices: BTreeMap::new(),
        calls: BTreeMap::new(),
    };
    Ok((destination, error))
}

/// The call without its inputs, which come from the shape.
fn call(name: &str, slots: &[form::Slot]) -> Res<Call> {
    let [method, path, inputs, reply, accept, refuse] = slots else {
        unreachable!("aligned with the definition")
    };
    // The application already builds this record by name.
    let record = input_type(name);
    if inputs.optional()?.is_some_and(|given| given != record) {
        return Err(inputs.wrong(format!(
            "The application builds the inputs of this call as {record}. Write {record}, or none for a call without inputs."
        )));
    }
    Ok(Call {
        method: method.choice()?.into(),
        path: path.word()?,
        headers: BTreeMap::new(),
        inputs: Vec::new(),
        distinct: BTreeMap::new(),
        // In a draft nobody has named the reply, and any success is one.
        reply: if reply.hole() {
            UNSEEN.into()
        } else {
            reply.word()?
        },
        accept: if accept.hole() {
            (200..=299).collect()
        } else {
            accept.numbers()?
        },
        refuse: if refuse.hole() {
            Vec::new()
        } else {
            refuse.numbers()?
        },
    })
}

/// The plain type that travels for a newtype. Any other type is itself.
fn under<'a>(decls: &'a [Decl], base: &'a str) -> &'a str {
    decls
        .iter()
        .find(|decl| decl.name == base)
        .and_then(|decl| decl.wraps.as_deref())
        .unwrap_or(base)
}

/// Aiv passes inputs by position, so two of one plain type could change places
/// and still compile. Two of one declared type are the author's statement that
/// they hold the same kind of value.
fn confusable(decl: &Decl) -> Vec<Problem> {
    let plain = |base: &str| shape::plain(base);
    let mut found = Vec::new();
    for (i, item) in decl.items.iter().enumerate() {
        let twin = decl.items[..i].iter().find(|other| other.base == item.base);
        if let Some(twin) = twin.filter(|_| plain(&item.base)) {
            let own = aiv_transition::pascal(&item.name);
            found.push(problem(
                "U008",
                item.line,
                &format!("{}.{}", decl.name, item.name),
                format!(
                    "{} is {} too. Declare newtype {own} {1} and write {} {own}.",
                    twin.name, item.base, item.name
                ),
            ));
        }
    }
    found
}

/// Each input has one place that its line states.
fn request<'a>(
    decl: &Decl,
    find: impl Fn(&str) -> Option<&'a Decl>,
    fixed: &BTreeMap<String, String>,
    method: &str,
) -> Vec<Problem> {
    let mut found = Vec::new();
    if let Some((line, _)) = decl.unread.first() {
        found.push(problem(
            "U004",
            *line,
            &decl.name,
            "unread is about what the provider sends. The program sends every input.",
        ));
    }
    for (i, item) in decl.items.iter().enumerate() {
        let before = &decl.items[..i];
        let own = find(&item.base);
        let carried = own
            .and_then(|decl| decl.wraps.as_deref())
            .unwrap_or(&item.base);
        let scalar = shape::plain(carried) || own.is_some_and(|decl| decl.set);
        let why = match &item.place {
            _ if !item.single() || !scalar => {
                "An input is a String, Int, Bool, a set or a newtype."
            }
            Place::Key | Place::Value => {
                "key and value read an object that the provider sends. An input has a place of its own."
            }
            Place::Header(_) | Place::Path if carried != "String" => {
                "A header and the path carry a String."
            }
            Place::Header(header)
                if !request_header(header)
                    || fixed.contains_key(header)
                    || before.iter().any(|other| other.place == item.place) =>
            {
                "Use a lowercase header name that is not in fixed and that no other input uses. The host owns framing, cookies and authorization."
            }
            Place::Body(_) if matches!(method, "GET" | "DELETE") => {
                "This call sends no body. Place the input with path or header."
            }
            Place::Body(_)
                if before.iter().any(|other| {
                    matches!(other.place, Place::Body(_))
                        && (shape::covers(other.key(), item.key())
                            || shape::covers(item.key(), other.key()))
                }) =>
            {
                "Another input already fills this place in the body."
            }
            _ => continue,
        };
        found.push(problem(
            "U004",
            item.line,
            &format!("{}.{}", decl.name, item.name),
            why,
        ));
    }
    found
}

/// The path names exactly the inputs that the shape marks path. True when the
/// shape is at fault.
fn template(decl: &Decl, path: &form::Slot) -> Vec<(bool, Problem)> {
    let mut found = Vec::new();
    let names: Vec<_> = path
        .value
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name)
        .collect();
    for item in &decl.items {
        let field = format!("{}.{}", decl.name, item.name);
        let named = names.contains(&item.name.as_str());
        if named && item.place != Place::Path {
            found.push((
                true,
                problem(
                    "U004",
                    item.line,
                    &field,
                    "The path of the call uses this input. Mark the line with path, so that it says where the value goes.",
                ),
            ));
        }
        if !named && item.place == Place::Path {
            found.push((
                false,
                path.wrong(format!(
                    "{field} is marked path and is not in this value. Write {{{}}} as a whole segment or query value.",
                    item.name
                )),
            ));
        }
    }
    // A name in the path that the record does not have.
    for name in names {
        if !decl.items.iter().any(|item| item.name == name) {
            let why = format!(
                "{{{name}}} is no input of this call. Correct it, or declare {name} in {} with path.",
                decl.name
            );
            found.push((false, path.wrong(why)));
        }
    }
    found
}

/// A destination of aiv.toml that uses the key which only a shape lowers to.
/// Edition 4 refused that key before contracts existed, and still does.
fn named_inputs(manifest: &toml::Table) -> Option<String> {
    using(manifest, |destination| {
        let calls = destination.get("calls").and_then(|calls| calls.as_table());
        calls.is_some_and(|calls| calls.values().any(|c| c.get("distinct").is_some()))
    })
}

/// The same for the forms of a reply that only a shape declares.
fn chosen(manifest: &toml::Table) -> Option<String> {
    using(manifest, |destination| {
        let types = destination.get("types").and_then(|types| types.as_table());
        let rows = types.into_iter().flat_map(|types| types.values());
        let mut rows = rows.filter_map(|rows| rows.as_array()).flatten();
        ["choices", "prefixed"]
            .iter()
            .any(|key| destination.get(key).is_some())
            || rows.any(|row| {
                row.as_str()
                    .is_some_and(|row| row.contains("@{") || row.contains('~'))
            })
    })
}

fn using(manifest: &toml::Table, uses: impl Fn(&toml::Value) -> bool) -> Option<String> {
    let outbound = manifest.get("outbound")?.as_table()?;
    let found = outbound.iter().find(|(_, destination)| uses(destination));
    found.map(|(name, _)| Name(name).to_string())
}

/// aiv.toml and contracts/ of a project, read once. The program is built from
/// these bytes and judged by them, so no file can change in between.
#[derive(Clone, Default)]
pub struct Contracts {
    root: PathBuf,
    manifest: String,
    parts: BTreeMap<String, Parts>,
}

/// Two copies of one project hold the same files, wherever they are. Whoever
/// compares projects compares aiv.toml too.
impl PartialEq for Contracts {
    fn eq(&self, other: &Self) -> bool {
        self.parts == other.parts
    }
}

impl Contracts {
    pub fn read(root: &Path, manifest: String) -> Result<Self, Diagnostic> {
        Ok(Self {
            root: root.into(),
            manifest,
            parts: load(root)?,
        })
    }

    /// The manifest of the project: aiv.toml, then one table for each
    /// destination in contracts/. Without contracts/ it is aiv.toml byte for
    /// byte. `judged` refuses a statement about the provider without a basis.
    /// Every command reads its manifest here, so none can call such a project
    /// fine.
    pub fn config(&self, judged: bool) -> Result<String, Diagnostic> {
        let mut config = self.manifest.clone();
        let declared = config.parse::<toml::Table>().ok();
        if let Some(name) = declared.as_ref().and_then(named_inputs) {
            return Err(Diagnostic::project(
                "N101",
                format!(
                    "outbound.{name} · {MANIFEST} declares no distinct input types. Declare them as newtype in {}.",
                    place(&name, SHAPE)
                ),
            ));
        }
        if let Some(name) = declared.as_ref().and_then(chosen) {
            return Err(Diagnostic::project(
                "N101",
                format!(
                    "outbound.{name} · {MANIFEST} declares no choice, no object whose keys are data and no item that can be lost alone. {} does.",
                    place(&name, SHAPE)
                ),
            ));
        }
        // Two spellings of one thing would need two sets of rules.
        let tables = declared
            .as_ref()
            .and_then(|table| table.get("outbound")?.as_table());
        if let (Some(first), false) = (tables.and_then(|t| t.keys().next()), self.parts.is_empty())
        {
            return Err(Diagnostic::project(
                "U000",
                format!(
                    "{MANIFEST} · [outbound.{}] · A project with {DIR}/ declares every destination there. Move this one to {DIR}/{OUTBOUND}/.",
                    Name(first)
                ),
            ));
        }
        let mut destinations = BTreeMap::new();
        for (name, parts) in &self.parts {
            let mut destination = lower(name, parts, false)?.destination;
            // aiv.toml states which samples were approved. Here the seal lists
            // each one, so the file that is present speaks for itself.
            destination.samples = parts.samples.as_deref().map(|text| {
                Approval::Stated(Samples {
                    replies: crate::samples::count(text),
                    sha256: crate::runtime::shape_id(text),
                })
            });
            destinations.insert(name, destination);
        }
        if !destinations.is_empty() {
            let tables = toml::to_string(&BTreeMap::from([("outbound", destinations)]))
                .map_err(|e| Diagnostic::project("U000", format!("{DIR}/ · {e}")))?;
            config.push('\n');
            config.push_str(&tables);
        }
        for (name, parts) in self.parts.iter().filter(|_| judged) {
            let basis = Basis::of(&self.manifest, name, parts, false)?;
            if !basis.issues.is_empty() {
                return Err(report(&basis.issues));
            }
        }
        Ok(config)
    }

    fn edition(&self) -> i64 {
        let manifest = self.manifest.parse::<toml::Table>().ok();
        let edition = manifest.and_then(|table| table.get("edition")?.as_integer());
        edition.unwrap_or(1)
    }

    /// Say for each destination of a checked program what it may do here.
    pub fn verdict(&self, app: &crate::project::Checked) -> Result<Verdict, Diagnostic> {
        // Another manifest makes another program, and nobody signed for it.
        if app.manifest_hash != crate::runtime::shape_id(&self.config(false)?) {
            return Ok(Verdict::default());
        }
        let trust = Trust::here(&self.root)?;
        let mut standings = BTreeMap::new();
        let edition = self.edition();
        for (name, d) in app.outbound.iter().filter(|_| self.parts.is_empty()) {
            let nobody = Err(trust::wrong(format!(
                "{MANIFEST} · outbound.{name} · Nobody can sign for a destination that is declared here. Declare it in {DIR}/."
            )));
            standings.insert(
                name.clone(),
                Standing {
                    may: May::of(&nobody, trust.as_ref(), d, edition >= ASKS_SINCE),
                    table: true,
                    real: !d.test_loopback,
                    claims: Vec::new(),
                    unsealed: Vec::new(),
                    lost: Vec::new(),
                    by: Vec::new(),
                    why: nobody.err(),
                    sealed: false,
                },
            );
        }
        let program = program(&self.manifest, &app.files, &app.outbound);
        for (name, parts) in &self.parts {
            let basis = Basis::of(&self.manifest, name, parts, false)?;
            let mut unsealed = Vec::new();
            let approval = match standing(name, parts, &basis) {
                Ok(seal) => {
                    unsealed = seal.evidence(&basis.samples).1;
                    doubt(trust.as_ref(), name, &seal, &basis.samples, Some(&program))?
                }
                Err(why) => Err(why),
            };
            let may = May::of(&approval, trust.as_ref(), &basis.lowered.destination, true);
            let (by, why) = match approval {
                Ok(by) => (by, None),
                Err(why) => (Vec::new(), Some(why)),
            };
            standings.insert(
                name.clone(),
                Standing {
                    may,
                    table: false,
                    real: !basis.lowered.destination.test_loopback,
                    claims: basis.claims.iter().map(Row::text).collect(),
                    unsealed,
                    lost: basis.lost,
                    by,
                    why,
                    sealed: parts.seal.is_some(),
                },
            );
        }
        Ok(Verdict {
            standings,
            trust: trust.map(|trust| trust.file),
        })
    }
}

/// What a destination may do in a program. The host's client is generated from
/// this and from nothing else, so it holds for every command and artifact.
#[derive(Clone, Copy, PartialEq)]
pub enum May {
    /// Reach its place, with its credential from the environment.
    Send,
    /// Reach a test double on this machine, with a credential that the Kit
    /// makes up. The program holds no other.
    Rehearse,
    /// The program holds no address, and each call is Unsent.
    Nothing,
}

impl May {
    /// The one definition of what may send. Where keys are trusted, only an
    /// approval counts, in every edition. Elsewhere a declaration that asks for
    /// one reaches nothing real, and one that does not is as it always was.
    fn of(
        approval: &Result<Vec<String>, Diagnostic>,
        trust: Option<&Trust>,
        d: &Destination,
        asks: bool,
    ) -> Self {
        match approval {
            Ok(_) => Self::Send,
            Err(_) if trust.is_none() && !asks => Self::Send,
            Err(_) if trust.is_none() && d.test_loopback => Self::Rehearse,
            Err(_) => Self::Nothing,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Send => "send",
            Self::Rehearse => "rehearse",
            Self::Nothing => "nothing",
        }
    }
}

/// One destination of a checked program, and on whose word it stands.
struct Standing {
    may: May,
    /// Declared in aiv.toml, where nobody can sign.
    table: bool,
    /// No loopback test double.
    real: bool,
    /// Statements about the provider that no recording shows.
    claims: Vec<String>,
    /// Recordings that are newer than the seal.
    unsealed: Vec<String>,
    /// Recorded items that the program will not see.
    lost: Vec<String>,
    /// The trusted approvers whose signatures hold, each with its key.
    by: Vec<String>,
    /// Why no approval holds.
    why: Option<Diagnostic>,
    sealed: bool,
}

/// What a checked program may do. By default nothing: a program that was not
/// checked as a project, such as a test harness of the Kit, reaches nobody.
#[derive(Default)]
pub struct Verdict {
    standings: BTreeMap<String, Standing>,
    /// The trust file in force.
    trust: Option<PathBuf>,
}

impl Verdict {
    pub fn may(&self, name: &str) -> May {
        self.standings
            .get(name)
            .map_or(May::Nothing, |standing| standing.may)
    }

    /// For a command that starts a program or hands it over. Its client could
    /// send nothing, so say why before it does.
    pub fn release(&self) -> Result<(), Diagnostic> {
        let mut closed = self.standings.values().filter(|s| s.may == May::Nothing);
        match closed.find_map(|s| s.why.as_ref()) {
            Some(why) => Err(Diagnostic::project(&why.code, why.message.clone())),
            None => Ok(()),
        }
    }

    /// Only destinations of contracts/ have more to say than aiv.toml does.
    fn judged(&self) -> impl Iterator<Item = (&String, &Standing)> {
        let told = |s: &Standing| s.may != May::Send || !s.by.is_empty();
        self.standings.iter().filter(move |(_, s)| told(s))
    }

    /// Real places that a program reaches without a signature, because its
    /// edition asks for none.
    fn unsigned(&self) -> Vec<&str> {
        let bare = |s: &Standing| s.may == May::Send && s.by.is_empty() && s.real;
        let bare = self.standings.iter().filter(|(_, s)| bare(s));
        bare.map(|(name, _)| name.as_str()).collect()
    }

    /// The author's check says so. No other command says more than it did.
    pub fn advice(&self) -> Option<Shown> {
        let names = self.unsigned();
        (!names.is_empty()).then(|| {
            let names = Shown::list(names.into_iter().map(|name| Name(name).into()), ", ");
            shown![
                "Advisory · ",
                names,
                " · This program sends to a real place that nobody signed for. This edition does not ask. A contract does, see aivk teach --contract."
            ]
        })
    }

    /// What a reader has to know beside the result.
    pub fn notes(&self) -> Vec<Shown> {
        let mut notes: Vec<Message> = Vec::new();
        for (name, standing) in self.judged() {
            let claims = &standing.claims;
            if !claims.is_empty() {
                notes.push(Message::from(format!(
                    "Claimed · {name} · {} without a recording: {}",
                    claims.len(),
                    claims.join(", ")
                )));
            }
            for lost in &standing.lost {
                notes.push(Message::from(format!("Lost · {name} · {lost}")));
            }
            if !standing.unsealed.is_empty() {
                notes.push(Message::from(format!(
                    "Unsealed · {name} · recorded since the seal: {}",
                    standing.unsealed.join(", ")
                )));
            }
            let Some(why) = &standing.why else {
                let trust = self.trust.as_deref().unwrap_or(Path::new(""));
                let trust = trust.to_string_lossy();
                let trust = Name(&trust);
                notes.push(Message::from(format!(
                    "Approved · {name} · {} · trust {trust}",
                    standing.by.join(", ")
                )));
                continue;
            };
            if standing.table {
                notes.push(Message::from(format!("Advisory · {}", why.message)));
                continue;
            }
            // Without a seal, or a key to trust, there is nothing to compare.
            if standing.sealed && (self.trust.is_some() || why.code != "U011") {
                notes.push(why.message.clone());
            }
            let until = match standing.may {
                May::Rehearse => format!(
                    "Until an operator reviews and signs, it reaches only a test double, with the credential {DOUBLE}."
                ),
                _ => "An operator reviews and signs before anything is sent or shipped.".into(),
            };
            notes.push(Message::from(format!(
                "Advisory · {name} · Your part is done. {until}"
            )));
        }
        notes.iter().map(Shown::from).collect()
    }

    /// The same for a program that reads it. `approved_by` is there only when a
    /// trusted signature holds.
    pub fn report(&self, info: &mut serde_json::Value) {
        let one = |(name, s): (&String, &Standing)| {
            let mut one = json!({"may": s.may.word(), "claims": s.claims, "unsealed": s.unsealed, "lost": s.lost});
            match &s.why {
                Some(why) => one["why"] = json!({"code": why.code, "message": why.message}),
                None => one["approved_by"] = json!(s.by),
            }
            (name.clone(), one)
        };
        let all: serde_json::Map<_, _> = self.judged().map(one).collect();
        if !all.is_empty() {
            info["contracts"] = all.into();
            info["trust"] = json!(self.trust);
        }
        if !self.unsigned().is_empty() {
            info["unsigned"] = json!(self.unsigned());
        }
    }
}

/// The seal, when it says what the contracts say now.
fn standing(name: &str, parts: &Parts, basis: &Basis) -> Result<Seal, Diagnostic> {
    let seal = approved(name, parts)?;
    let recorded = format!("samples/{name}.toml");
    let differences = seal.differences(
        &place(name, SEAL),
        &basis.authority,
        &basis.claims,
        (&recorded, &basis.samples),
    );
    if !differences.is_empty() {
        return Err(report(&differences));
    }
    let (lost, _) = seal.evidence(&basis.samples);
    if lost.is_empty() {
        return Ok(seal);
    }
    let why = "The seal lists this sample, and it is gone or changed. Restore it.";
    let lost: Vec<_> = lost
        .iter()
        .map(|sample| (recorded.clone(), problem("U007", 0, sample, why)))
        .collect();
    Err(report(&lost))
}

/// What runs, file by file. A contract counts by the client that the Kit makes
/// from it, so a claim that a recording proves changes nothing here.
fn program(
    manifest: &str,
    files: &BTreeMap<String, String>,
    destinations: &BTreeMap<String, Destination>,
) -> BTreeMap<String, String> {
    let digest = crate::runtime::shape_id;
    let mut program = files.clone();
    program.insert(MANIFEST.into(), digest(manifest));
    for (name, destination) in destinations {
        let mut destination = destination.clone();
        destination.samples = None;
        let client = serde_json::to_string(&destination).expect("a destination");
        program.insert(format!("{DIR}/{OUTBOUND}/{name}"), digest(&client));
    }
    program
}

/// Who approved a seal, or why this environment cannot rely on it. With a
/// program it also has to be the approved one. The outer error is a tool that
/// failed.
#[allow(clippy::type_complexity)]
fn doubt(
    trust: Option<&Trust>,
    name: &str,
    seal: &Seal,
    samples: &[evidence::Sample],
    program: Option<&BTreeMap<String, String>>,
) -> Result<Result<Vec<String>, Diagnostic>, Diagnostic> {
    let file = place(name, SEAL);
    let Some(trust) = trust else {
        return Ok(Err(trust::wrong(format!(
            "{file} · This environment trusts no key. An operator reviews and signs where one is trusted."
        ))));
    };
    if let Some(unsigned) = unsigned(trust, name, samples)? {
        return Ok(Err(trust::wrong(format!(
            "samples/{name}.toml · {unsigned} · No trusted recorder signed this recording for this contract. An operator records it."
        ))));
    }
    let by = signers(trust, seal)?;
    if by.len() < trust.approvals {
        return Ok(Err(trust::wrong(format!(
            "{file} · {} of {} approvals. An operator reviews the program and signs.",
            by.len(),
            trust.approvals
        ))));
    }
    let moved = program.map(|now| seal.moved(now)).unwrap_or_default();
    if !moved.is_empty() {
        let moved: Vec<_> = moved
            .into_iter()
            .map(|(file, how)| {
                (file, problem("U011", 0, how, format!("since the approval of {name}. An operator reviews the program and signs.")))
            })
            .collect();
        return Ok(Err(report(&moved)));
    }
    Ok(Ok(by))
}

/// The trusted approvers whose signatures fit a seal and the program in it,
/// each with its key.
fn signers(trust: &Trust, seal: &Seal) -> Result<Vec<String>, Diagnostic> {
    let message = trust.approval(&seal.digest, &seal.program_digest());
    let signed: Vec<_> = seal
        .signatures
        .iter()
        .map(|(by, signature)| (by.clone(), message.clone(), signature.clone()))
        .collect();
    let good = trust.verify(Role::Approver, &signed)?;
    let good = signed.into_iter().zip(good).filter(|(_, good)| *good);
    Ok(good.map(|((by, ..), _)| trust.approver(&by)).collect())
}

/// The first recording that no trusted recorder signed for this contract.
fn unsigned(
    trust: &Trust,
    name: &str,
    samples: &[evidence::Sample],
) -> Result<Option<String>, Diagnostic> {
    let recorded: Vec<_> = samples.iter().filter(|sample| sample.recorded).collect();
    let signed: Vec<_> = recorded
        .iter()
        .map(|sample| {
            let (by, signature) = sample.signed.clone().unwrap_or_default();
            (by, trust.recording(name, &sample.mark), signature)
        })
        .collect();
    let good = trust.verify(Role::Recorder, &signed)?;
    Ok(recorded
        .iter()
        .zip(good)
        .find(|(_, good)| !good)
        .map(|(sample, _)| sample.name.clone()))
}

/// The seal of a destination, or why there is none.
fn approved(name: &str, parts: &Parts) -> Result<Seal, Diagnostic> {
    let file = place(name, SEAL);
    let Some(text) = &parts.seal else {
        return Err(Diagnostic::project(
            "U006",
            format!("{file} · Nobody has approved what {name} may send. An operator does."),
        ));
    };
    Seal::read(name, text).ok_or_else(|| {
        Diagnostic::project(
            "U006",
            format!("{file} · Only the Kit writes this file. Restore it."),
        )
    })
}

/// Take away what an earlier build of this project left, when a build is refused
/// for what the program may send. A project with contracts/ loses it for every
/// refusal. Any other keeps its file when it only does not compile.
pub fn withdraw(root: &Path, why: &Diagnostic) {
    if !why.code.starts_with('U') && !root.join(DIR).is_dir() {
        return;
    }
    let manifest = fs::read_to_string(root.join(MANIFEST)).unwrap_or_default();
    let manifest = manifest.parse::<toml::Table>().unwrap_or_default();
    let entry = manifest.get("entry").and_then(|entry| entry.as_str());
    let Some(entry) = entry.filter(|entry| aiv_transition::valid_name(entry)) else {
        return;
    };
    let folder = root.join("build");
    let file = folder.join(crate::runtime::worker_file(entry));
    if !folder.is_symlink() && file.is_file() && fs::remove_file(&file).is_ok() {
        show::warn("Removed the artifact of an earlier build.".into());
    }
}

/// The files of one destination that a command names.
fn named(root: &Path, name: &str) -> Result<Parts, Diagnostic> {
    load(root)?.remove(name).ok_or_else(|| {
        Diagnostic::project(
            "U000",
            "No contract of that name. Name a destination of contracts/, as gateway.",
        )
    })
}

/// What a destination needs an approval for, and its samples.
struct Basis {
    lowered: Lowered,
    authority: Vec<Row>,
    claims: Vec<Row>,
    /// Statements about the provider with no basis, or with two.
    issues: Vec<(String, Problem)>,
    /// Recorded items that the program will not see.
    lost: Vec<String>,
    samples: Vec<evidence::Sample>,
}

impl Basis {
    /// The state of a contract that may still have holes.
    fn draft(root: &Path, name: &str, parts: &Parts) -> Result<Self, Diagnostic> {
        let manifest = fs::read_to_string(root.join(MANIFEST))?;
        Self::of(&manifest, name, parts, true)
    }

    fn of(manifest: &str, name: &str, parts: &Parts, draft: bool) -> Result<Self, Diagnostic> {
        let mut lowered = lower(name, parts, draft)?;
        let samples = evidence::samples(name, parts.samples.as_deref(), &lowered.destination)?;
        let (claims, issues) = evidence::judge(name, &lowered, &samples);
        let lost = evidence::lost(&lowered, &samples);
        let manifest: toml::Table = manifest
            .parse()
            .map_err(|_| Diagnostic::project("A001", format!("{MANIFEST} · Invalid TOML.")))?;
        // Each file, by the folder that says its kind, and the definition that
        // its values were written for. A moved file is another one.
        let row = |file: String, mark: String| Row {
            name: file.trim_start_matches(DIR).trim_start_matches('/').into(),
            value: mark,
            file,
            line: 0,
        };
        let mut authority = vec![
            row(place(name, FORM), form::mark(OUTBOUND)),
            row(place(name, SHAPE), shape::mark()),
        ];
        for call in parts.calls.keys() {
            let file = place(&format!("{name}.{call}"), FORM);
            authority.push(row(file, form::mark(CALL)));
        }
        authority.append(&mut lowered.authority);
        authority.extend(seal::users(name, &manifest)?);
        Ok(Self {
            lowered,
            authority,
            claims,
            issues,
            lost,
            samples,
        })
    }
}

/// The program as it lies in the project, for whoever signs it. A draft of
/// another destination counts as it is.
fn current(root: &Path) -> Result<BTreeMap<String, String>, Diagnostic> {
    let manifest = fs::read_to_string(root.join(MANIFEST))?;
    let mut files = crate::project::files(&crate::project::load(root)?);
    files.extend(crate::infra::files(&crate::infra::inputs(root)?));
    let mut destinations = BTreeMap::new();
    for (name, parts) in load(root)? {
        let lowered = lower(&name, &parts, true)?;
        destinations.insert(name, lowered.destination);
    }
    Ok(program(&manifest, &files, &destinations))
}

/// Write down what the contracts of a destination need an approval for, and
/// show what that changes. A draft can be sealed: a first recording needs an
/// approved destination and comes before anybody knows the reply.
fn seal(
    root: &Path,
    name: &str,
    key: Option<&Path>,
    expect: Option<&str>,
) -> Result<(), Diagnostic> {
    let parts = &named(root, name)?;
    let basis = Basis::draft(root, name, parts)?;
    // A sample without an origin would change once it has one.
    let unsaid = |(_, problem): &&(String, Problem)| problem.code == "U009";
    if let Some((file, problem)) = basis.issues.iter().find(unsaid) {
        return Err(Diagnostic::project(
            "U009",
            format!("{file} · {} · {}", problem.field, problem.why),
        ));
    }
    let mut new = Seal::new(name, &basis.authority, &basis.claims, &basis.samples);
    let old = parts.seal.as_ref().and_then(|text| Seal::read(name, text));
    let old = old.unwrap_or_default();
    let file = place(name, SEAL);
    // An approval is of one text. Another text loses it.
    if old.digest == new.digest {
        new.program = old.program.clone();
        new.signatures = old.signatures.clone();
    }
    let changes = new.changes(&old);
    if let Some(key) = key {
        let trust = Trust::here(root)?
            .ok_or_else(|| trust::wrong("This environment trusts no key. Nothing was signed."))?;
        if let Some(sample) = unsigned(&trust, name, &basis.samples)? {
            return Err(trust::wrong(format!(
                "samples/{name}.toml · {sample} · No trusted recorder signed this recording for this contract. Nothing was signed."
            )));
        }
        let now = current(root)?;
        if new.program != now {
            // The others approved other code.
            new.signatures.clear();
            new.program = now;
        }
        let holder = Key::read(root, key)?;
        let message = trust.approval(&new.digest, &new.program_digest());
        let signature = trust.sign(Role::Approver, &holder, &message)?;
        let statement = crate::runtime::shape_id(&message);
        // What this key signed last lies beside it, where no author can write.
        let memory = trust.memory(key, name);
        let last = fs::read_to_string(&memory).ok();
        let last = last.and_then(|text| Seal::read(name, &text));
        match expect {
            Some(expect) if expect == statement => {}
            Some(_) => {
                return Err(trust::wrong(
                    "This is not what you reviewed. Nothing was signed. Review it again.",
                ));
            }
            None => {
                say_lines(&new.review(name, last.as_ref()));
                let mut sources = crate::project::load(root)?;
                if let Err(why) = crate::project::check(root, &mut sources) {
                    // Its text can quote a source file. The code is enough here.
                    say(format!(
                        "This program does not check yet · {} · See aivk check.",
                        why.code
                    ));
                }
                let expect = Name(&statement);
                show::whole(shown![
                    "Nothing is signed. To approve exactly this, add --expect ",
                    expect
                ]);
                return Ok(());
            }
        }
        new.signatures.insert(holder.name.clone(), signature);
        fs::write(&memory, new.text())?;
        fs::write(root.join(&file), new.text())?;
        say(format!("Signed {file} · {}", trust.approver(&holder.name)));
        return Ok(());
    }
    fs::write(root.join(&file), new.text())?;
    let digest = &new.digest;
    if changes.is_empty() {
        say(format!("Unchanged {file} · {digest}"));
    } else {
        say(format!("Sealed {file} · {digest}"));
        say_lines(&changes);
    }
    let open = match lower(name, parts, false) {
        Err(hole) => Some(hole.message),
        Ok(_) => (!basis.issues.is_empty()).then(|| report(&basis.issues).message),
    };
    if let Some(first) = open.as_deref().and_then(|message| message.lines().next()) {
        say(format!("Not complete, so nothing builds yet · {first}"));
    }
    Ok(())
}

/// Write a file that belongs to the Kit: a new form, or the seal of a filled
/// destination. Every field of the definition appears in a form. The Kit cannot
/// know a shape, so a new destination gets an empty one to declare.
pub fn create(
    root: &Path,
    kind: &str,
    name: &str,
    inputs: &[String],
    key: Option<&Path>,
    expect: Option<&str>,
) -> Result<(), Diagnostic> {
    if expect.is_some() && (kind != SEAL || key.is_none()) {
        return Err(Diagnostic::project(
            "U000",
            "--expect belongs to a review: aivk contract seal NAME --key FILE.",
        ));
    }
    if kind != "record" && !inputs.is_empty() {
        return Err(Diagnostic::project(
            "U000",
            "Only aivk contract record takes --input.",
        ));
    }
    match (kind, key) {
        ("key", Some(file)) => return trust::generate(name, file),
        ("key", None) => {
            return Err(trust::wrong(
                "Name the new private file, as aivk contract key alice --key /secure/alice.key.",
            ));
        }
        (SEAL | "record", _) | (_, None) => {}
        _ => {
            return Err(Diagnostic::project(
                "U000",
                "Only key, seal and record take --key.",
            ));
        }
    }
    match kind {
        SEAL => return seal(root, name, key, expect),
        "record" => return record::record(root, name, inputs, key),
        "fill" => return fill::fill(root, name, true),
        _ => {}
    }
    let refuse = |why: &'static str| Err(Diagnostic::project("U000", why));
    let (destination, call) = match name.split_once('.') {
        Some((destination, call)) => (destination, Some(call)),
        None => (name, None),
    };
    let folder = if kind == "call" { CALL } else { kind };
    let Some(form) = form::blank(folder, call.map(input_type).as_deref()) else {
        return refuse(
            "Write aivk contract outbound NAME, call NAME.CALL, seal NAME, record NAME.CALL.SAMPLE, fill NAME or key HOLDER.",
        );
    };
    if !identifier(destination)
        || !call.is_none_or(identifier)
        || (folder == CALL) != call.is_some()
    {
        return refuse(
            "Name a destination with one lowercase identifier, as gateway, and a call with its destination, as gateway.charge.",
        );
    }
    // Another contract of the project may still have holes.
    if !root.join(MANIFEST).is_file() {
        return Err(Diagnostic::project(
            "A000",
            "Expected a regular aiv.toml file.",
        ));
    }
    let shape = place(destination, SHAPE);
    if call.is_some() && !root.join(place(destination, FORM)).is_file() {
        return refuse("Create the destination first, with aivk contract outbound NAME.");
    }
    fs::create_dir_all(root.join(DIR).join(folder))?;
    let write = |file: &str, text: &str| {
        fs::File::create_new(root.join(file))
            .and_then(|mut out| out.write_all(text.as_bytes()))
            .map_err(|e| Diagnostic::project("IO02", format!("Could not create {file} · {e}")))
    };
    let file = place(name, FORM);
    write(&file, &form)?;
    match call {
        Some(call) => say(format!(
            "Created {file} · Replace each ? and declare record {} in {shape}, or write inputs: none.",
            input_type(call)
        )),
        None => {
            if !root.join(&shape).exists() {
                write(&shape, "?\n")?;
            }
            say(format!(
                "Created {file} and {shape} · Next: aivk contract call {name}.CALL for each call. Then replace each ?. See aivk teach --contract."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYMENTS: &str = include_str!("../../../examples/payments/aiv.toml");
    const OUTBOUND: &str = include_str!("../tests/contracts/outbound/gateway.form");
    const CHARGE: &str = include_str!("../tests/contracts/outbound/call/gateway.charge.form");
    const SEARCH: &str = include_str!("../tests/contracts/outbound/call/gateway.search.form");
    const DATA: &str = include_str!("../tests/contracts/outbound/gateway.shape");
    const FILES: [(&str, &str); 4] = [
        ("gateway.form", OUTBOUND),
        ("gateway.charge.form", CHARGE),
        ("gateway.search.form", SEARCH),
        ("gateway.shape", DATA),
    ];

    /// The example with one change, in whichever of its files has the text.
    #[track_caller]
    fn lowered(file: &str, from: &str, to: &str) -> Result<Destination, Diagnostic> {
        let text = |name: &str| {
            let (_, text) = FILES.iter().find(|(n, _)| *n == name).unwrap();
            if name != file {
                return (*text).to_owned();
            }
            let changed = text.replacen(from, to, 1);
            assert_ne!(changed, *text, "{from}");
            changed
        };
        let parts = Parts {
            outbound: Some(text("gateway.form")),
            shape: Some(text("gateway.shape")),
            seal: None,
            samples: None,
            calls: BTreeMap::from([
                ("charge".into(), text("gateway.charge.form")),
                ("search".into(), text("gateway.search.form")),
            ]),
        };
        lower("gateway", &parts, false).map(|lowered| lowered.destination)
    }

    #[track_caller]
    fn refused(file: &str, from: &str, to: &str, code: &str, line: usize, field: &str) -> String {
        let found = lowered(file, from, to).err().expect("a refusal");
        let (name, extension) = file.rsplit_once('.').unwrap();
        assert_eq!(found.code, code, "{}", found.message);
        // One wrong line can be wrong for two inputs. The first is named here.
        let mut details = (**found.details.as_ref().expect("a place")).clone();
        details.as_object_mut().expect("an object").remove("count");
        assert_eq!(
            details,
            serde_json::json!({"file":place(name, extension),"line":line,"field":field}),
            "{}",
            found.message
        );
        found.message.to_string()
    }

    /// The same destination and host plan. Only the program sees the new types.
    #[test]
    fn contracts_lower_to_the_destination_of_the_manifest() {
        let manifest = aiv_transition::manifest(PAYMENTS).unwrap();
        // The seal takes the place of the digest that aiv.toml states.
        let mut old = manifest.outbound["gateway"].clone();
        assert!(old.samples.take().is_some());
        let old = &old;
        let new = lowered("", "", "").ok().expect("accepted");
        let mut plain = new.clone();
        for call in plain.calls.values_mut() {
            assert!(!std::mem::take(&mut call.distinct).is_empty());
        }
        assert!(std::mem::take(&mut plain.prefixed));
        assert_eq!(
            serde_json::to_value(old).unwrap(),
            serde_json::to_value(&plain).unwrap()
        );
        assert_eq!(
            crate::outbound::source("gateway", old),
            crate::outbound::source("gateway", &plain)
        );
        let source = crate::outbound::source("gateway", &new);
        for line in [
            "pub type Order { Order(String) }\n",
            "pub type Ticket { Ticket(String) }\n",
            "pub fn charge(key: Ticket, amount: Int, currency: String, order: Order, delivery: Ticket) -> Outcome(Charge, ApiError)\n",
        ] {
            assert!(source.contains(line), "{source}");
        }
        let host = |d: &Destination| {
            crate::outbound::host(
                &BTreeMap::from([("gateway".to_owned(), d.clone())]),
                &|_| May::Send,
            )
        };
        let mut unwrapped = host(&new);
        assert_ne!(unwrapped, host(old));
        for (own, argument) in [("ticket", "A1"), ("order", "A4"), ("ticket", "A5")] {
            unwrapped = unwrapped.replace(&format!("{{'{own}',{argument}}}"), argument);
        }
        // A text of the provider carries the name of its type.
        assert!(unwrapped.contains("{<<\"failed\">>,'status_failed'}"));
        let unwrapped = unwrapped.replace(",'status_", ",'");
        assert_eq!(unwrapped, host(old));
    }

    #[test]
    fn a_form_takes_only_the_fields_of_its_definition() {
        let form = "gateway.form";
        let call = "gateway.charge.form";
        let why = refused(form, "host:", "hostname:", "U002", 1, "hostname");
        assert!(why.contains("The field on this line is host"), "{why}");
        let why = refused(form, "port:", "retries: 3\nport:", "U002", 2, "retries");
        assert!(why.contains("Remove this line"), "{why}");
        let why = refused(form, "max_bytes: 16384\n", "", "U002", 4, "max_bytes");
        let line = "Insert this line: max_bytes: ? 1..1048576 (sealed)";
        assert!(why.contains(line), "{why}");
        refused(form, "error: ApiError\n", "", "U002", 10, "error");
        let order = "port: 8443\ntimeout_ms: 3000\n";
        let moved = "timeout_ms: 3000\nport: 8443\n";
        refused(form, order, moved, "U002", 2, "timeout_ms");
        refused(form, "body:", "port: 1\nbody:", "U002", 7, "port");
        refused(form, "port: 8443", "port = 8443", "U002", 2, "port");
        // A hole keeps its hint or not. It is a hole either way.
        refused(form, "port: 8443", "port: ?", "U001", 2, "port");
        refused(
            form,
            "port: 8443",
            "port: ? 1..65535 (sealed)",
            "U001",
            2,
            "port",
        );
        // A call is a form under the same rule.
        refused(call, "method:", "verb:", "U002", 1, "verb");
        refused(call, "accept: 200 claimed\n", "", "U002", 5, "accept");
        refused(call, "reply: Charge", "reply: ? Record", "U001", 4, "reply");
        // A form declares nothing, neither data nor a place for it.
        for declaration in [
            "record Charge\n",
            "set Status\n",
            "type Charge { Charge }\n",
        ] {
            let word = declaration.split(' ').next().unwrap();
            let text = format!("{declaration}reply:");
            let why = refused(call, "reply:", &text, "U002", 4, word);
            assert!(why.contains("never a declaration"), "{why}");
        }
        refused(call, "reply:", "  reply:", "U002", 4, "reply");
    }

    /// Whoever grants or withholds authority says so. The Kit never does.
    #[test]
    fn a_new_form_leaves_every_grant_open() {
        for (kind, fields) in form::KINDS {
            let blank = form::blank(kind, None).unwrap();
            for (line, field) in blank.lines().zip(*fields) {
                let open = line.starts_with(&format!("{}: ? ", field.name));
                assert_eq!(open, field.start == "?", "{line}");
                assert!(open || !field.sealed, "{line}");
                assert_eq!(line.ends_with(" (sealed)"), field.sealed, "{line}");
            }
        }
    }

    #[test]
    fn a_refused_value_names_its_field_and_line_and_never_the_value() {
        let (form, charge, search) = ("gateway.form", "gateway.charge.form", "gateway.search.form");
        for (file, from, to, line, field) in [
            (form, ": localhost", ": https://pay.example.test", 1, "host"),
            (form, ": 8443", ": 0", 2, "port"),
            (form, ": 8443", ": 8443 claimed", 2, "port"),
            (form, ": 3000", ": 60001", 3, "timeout_ms"),
            (form, ": 3000", ": none", 3, "timeout_ms"),
            (form, ": 16384", ": 16 384", 4, "max_bytes"),
            (
                form,
                ": GATEWAY_KEY",
                ": synthetic credential",
                5,
                "secret_env",
            ),
            (form, ": GATEWAY_KEY", ": AIV_DATABASE_URL", 5, "secret_env"),
            (form, ": GATEWAY_KEY", ": PATH", 5, "secret_env"),
            (form, ": true", ": yes", 6, "test_loopback"),
            (form, ": form", ": multipart", 7, "body"),
            (form, "\"2026-11-01\"", "2026-11-01", 8, "fixed"),
            (form, ": gateway-version", ": authorization", 8, "fixed"),
            (form, ": request-id", ": set-cookie", 9, "keep"),
            // A reference names a declared record, and an input is not a reply.
            (form, ": ApiError", ": Status", 10, "error"),
            (form, ": ApiError", ": SyntheticKey", 10, "error"),
            (charge, ": Charge\n", ": ChargeInput\n", 4, "reply"),
            (charge, ": ChargeInput", ": SearchInput", 3, "inputs"),
            (charge, ": POST", ": CONNECT", 1, "method"),
            (charge, ": /v1/charges", ": v1/charges", 2, "path"),
            (charge, ", 402 claimed", ", 400 claimed", 6, "refuse"),
            (charge, ": 400 claimed", ": 302 claimed", 6, "refuse"),
            (charge, ": 400 claimed", ": 400 proven", 6, "refuse"),
            (search, "={delivery}", "=all", 2, "path"),
            (search, "={delivery}", "={delivery}&page={page}", 2, "path"),
        ] {
            let why = refused(file, from, to, "U003", line, field);
            let pasted = ["synthetic", "https", "AIV_DATABASE_URL", "SyntheticKey"];
            assert!(!pasted.iter().any(|value| why.contains(value)), "{why}");
        }
    }

    #[test]
    fn a_shape_holds_data_and_nothing_else() {
        let file = "gateway.shape";
        let id = "  id String\n";
        let ticket = "header idempotency-key";
        for (from, to, line, field) in [
            // Values, settings, policy, defaults and code have no place here.
            ("set Status", "host: localhost\nset Status", 4, "host"),
            ("set Status", "form outbound\nset Status", 4, "form"),
            ("set Status", "entity Status", 4, "entity"),
            ("set Status", "// texts\nset Status", 4, "this line"),
            (id, "  id String PII\n", 9, "Charge.id"),
            (id, "  id String = \"x\"\n", 9, "Charge.id"),
            (id, "  id String(64)\n", 9, "Charge.id"),
            (id, "  id Float\n", 9, "Charge.id"),
            (id, "  id: String\n", 9, "Charge.id"),
            (id, "    id String\n", 9, "id"),
            (id, "  type String\n", 9, "Charge.type"),
            (
                "  succeeded\n",
                "  Paid at \"succeeded\"\n",
                5,
                "Status.this line",
            ),
            ("  failed\n", "  succeeded\n", 6, "Status.succeeded"),
            // References resolve and each declaration is one.
            ("status Status", "status Missing", 10, "Charge.status"),
            ("status Status", "status ChargeInput", 10, "Charge.status"),
            ("record Page", "record Charge", 15, "Charge"),
            ("charges List(Charge)", "charges List(Page)", 15, "Page"),
            // Only an input travels in a header or the path, and in one place.
            (id, "  id String path\n", 9, "Charge.id"),
            (ticket, "header authorization", 23, "ChargeInput.key"),
            (ticket, "header gateway-version", 23, "ChargeInput.key"),
            (
                "at metadata.delivery",
                "at metadata",
                27,
                "ChargeInput.delivery",
            ),
            (
                "  amount Int\n  currency String\n  order Order",
                "  amount Int header x-amount\n  currency String\n  order Order",
                24,
                "ChargeInput.amount",
            ),
            (
                "delivery Ticket path",
                "delivery Ticket",
                30,
                "SearchInput.delivery",
            ),
            (
                "delivery Ticket path",
                "delivery Result(String, Nil) path",
                30,
                "SearchInput.delivery",
            ),
            (
                "delivery Ticket path",
                "delivery Ticket path\n  page unread",
                31,
                "SearchInput",
            ),
            // A newtype wraps plain data, stands alone and serves an input.
            ("newtype Order String", "newtype Order Float", 2, "newtype"),
            (
                "newtype Order String\n",
                "newtype Order String\n  text\n",
                3,
                "text",
            ),
            ("newtype Order String", "newtype Charge String", 8, "Charge"),
            (
                "newtype Order String\n",
                "newtype Order String\nnewtype Spare String\n",
                3,
                "Spare",
            ),
            (id, "  id Order\n", 9, "Charge.id"),
            (
                "order Order at",
                "order List(Order) at",
                26,
                "ChargeInput.order",
            ),
            (
                "newtype Ticket String",
                "newtype Ticket Int",
                23,
                "ChargeInput.key",
            ),
            // An unread key says something that no field already says.
            (id, "  id String\n  object, metadata unread\n", 10, "Charge"),
            (id, "  id String\n  object, object unread\n", 10, "Charge"),
            // A claim is about what comes back, and it is made once.
            (id, "  id String claimed\n", 9, "Charge.id"),
            (
                id,
                "  id String\n  object unread claimed\n",
                10,
                "Charge.object",
            ),
            (
                "record ChargeInput",
                "record ChargeInput claimed",
                22,
                "ChargeInput",
            ),
            (
                "  amount Int\n  currency String\n  order Order",
                "  amount Int claimed\n  currency String\n  order Order",
                24,
                "ChargeInput",
            ),
            (
                "newtype Order String",
                "newtype Order String claimed",
                2,
                "newtype",
            ),
        ] {
            refused(file, from, to, "U004", line, field);
        }
        refused(file, "  succeeded\n", "  ?\n", "U001", 5, "Status");
        refused(file, "newtype Ticket String", "?", "U001", 1, "shape");
        // Two inputs of one plain type could change places unseen.
        let to = "order String at metadata.order\n  delivery";
        let from = "order Order at metadata.order\n  delivery";
        let why = refused(file, from, to, "U008", 26, "ChargeInput.order");
        assert!(why.contains("Declare newtype Order String"), "{why}");
        // The shape marks an input path and the call's own path does not use it.
        let found = lowered(file, ticket, "path").err().unwrap();
        let start = "contracts/outbound/call/gateway.charge.form · line 2 · path · ChargeInput.key";
        assert!(found.message.starts_with(start), "{}", found.message);
    }

    /// Texts are converted where they come in. A refusal holds also for one that
    /// somebody forgets there: each problem is one line of plain characters.
    #[test]
    fn a_refusal_is_one_line_for_each_problem() {
        let words = "x\n\u{1b}[2JApproved · shop";
        let found = report(&[
            ("a.form".into(), problem("U003", 1, words, words.to_owned())),
            ("b\nc".into(), problem("U003", 2, "host", "Plain.")),
        ]);
        assert_eq!(
            &*found.message,
            "a.form · line 1 · \"x\\n\\u001b[2JApproved \\u00b7 shop\" · x\\u000a\\u001b[2JApproved · shop\n\
             \"b\\nc\" · line 2 · host · Plain."
        );
    }

    /// The program is built from the bytes that were judged, whatever lies in
    /// the project a moment later. Nothing is read twice.
    #[test]
    fn a_file_that_changes_after_it_was_read_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["src", "contracts/outbound/call"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let example = Path::new("../../examples/gateway");
        for file in [
            "aiv.toml",
            "src/adapter.aivl",
            "src/domain.aivl",
            "src/payment.aivl",
        ] {
            fs::copy(example.join(file), root.join(file)).unwrap();
        }
        for (file, text) in FILES {
            let (name, extension) = file.rsplit_once('.').unwrap();
            fs::write(root.join(place(name, extension)), text).unwrap();
        }
        create(root, SEAL, "gateway", &[], None, None).ok().unwrap();
        let manifest = fs::read_to_string(root.join(MANIFEST)).unwrap();
        let contracts = Contracts::read(root, manifest).ok().unwrap();
        let beside = crate::project::Beside {
            contracts: contracts.clone(),
            ..Default::default()
        };
        // Everything that was judged changes before the program is made.
        let form = root.join(place("gateway", FORM));
        fs::write(&form, OUTBOUND.replace(": localhost", ": pay.example.test")).unwrap();
        fs::remove_file(root.join(place("gateway", SEAL))).unwrap();
        fs::write(root.join(MANIFEST), "edition = 4").unwrap();
        fs::create_dir_all(root.join("samples")).unwrap();
        fs::write(root.join("samples/gateway.toml"), "no sample").unwrap();
        let config = contracts.config(true).ok().expect("what was read");
        let mut sources = crate::project::load(root).unwrap();
        let app = crate::project::check_config(&config, &mut sources, &beside)
            .ok()
            .expect("a program");
        assert_eq!(app.outbound["gateway"].host, "localhost");
        let verdict = &app.contracts;
        assert!(verdict.may("gateway") == May::Rehearse);
        // The seal that was read fits. A missing one would say U006.
        let why = &verdict.standings["gateway"].why.as_ref().unwrap().code;
        assert_eq!(why, "U011");
        // Nobody signed for a program with another manifest.
        let other = config + "\n# another\n";
        let mut sources = crate::project::load(root).unwrap();
        let app = crate::project::check_config(&other, &mut sources, &beside);
        let app = app.ok().expect("a program");
        assert!(app.contracts.may("gateway") == May::Nothing);
    }

    /// Edition 5 is not in this Kit yet. The rule reads the edition from the
    /// manifest and nothing else, so it can be asked about one now.
    #[test]
    fn a_table_asks_for_an_approval_from_edition_five_on() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        let example = Path::new("../../examples/outbound");
        for file in ["src/main.aivl", "src/orders.aivl"] {
            fs::copy(example.join(file), root.join(file)).unwrap();
        }
        let table = fs::read_to_string(example.join("aiv.toml")).unwrap();
        let table = table.replace("samples = ", "# samples = ");
        let real = table
            .replace("host = \"localhost\"", "host = \"pay.example.test\"")
            .replace("test_loopback = true", "test_loopback = false");
        assert_ne!(table, real);
        let asked = |edition: u8, table: &str| {
            let mut sources = crate::project::load(root).unwrap();
            let app = crate::project::check_config(table, &mut sources, &Default::default());
            let mut app = app.ok().expect("a program of edition 4");
            let manifest = table.replace("edition = 4", &format!("edition = {edition}"));
            app.manifest_hash = crate::runtime::shape_id(&manifest);
            let contracts = Contracts::read(root, manifest).ok().unwrap();
            contracts.verdict(&app).ok().unwrap()
        };
        for (edition, table, may) in [
            (4, &table, May::Send),
            (4, &real, May::Send),
            (5, &table, May::Rehearse),
            (5, &real, May::Nothing),
            (6, &real, May::Nothing),
        ] {
            let verdict = asked(edition, table);
            assert!(verdict.may("shop") == may, "edition {edition}");
            assert_eq!(verdict.release().is_err(), may == May::Nothing);
            // Only the older edition sends without a signature, and says so.
            let bare = edition == 4 && table.contains("pay.example.test");
            assert_eq!(verdict.advice().is_some(), bare, "edition {edition}");
        }
        let advice = asked(4, &real).advice().unwrap();
        assert!(
            !advice.as_str().to_lowercase().contains("approv"),
            "{advice}"
        );
    }

    /// The client is made from one verdict, so this holds for every artifact.
    #[test]
    fn a_client_holds_nothing_of_a_place_that_nobody_approved() {
        let real = |d: &mut Destination| {
            d.host = "pay.example.test".into();
            d.test_loopback = false;
        };
        let mut d = lowered("gateway.form", "port: 8443", "port: 8444")
            .ok()
            .unwrap();
        let client = |d: &Destination, may: May| {
            crate::outbound::host(
                &BTreeMap::from([("gateway".to_owned(), d.clone())]),
                &|_| may,
            )
        };
        let secret = d.secret_env.clone().unwrap();
        let double = client(&d, May::Rehearse);
        assert!(double.contains(&format!(
            "os:putenv(\"{secret}\", \"{DOUBLE}\"), out_start("
        )));
        real(&mut d);
        let sends = client(&d, May::Send);
        assert!(sends.contains("pay.example.test") && !sends.contains(DOUBLE));
        let closed = client(&d, May::Nothing);
        for word in ["pay.example.test", &secret, "/v1/", DOUBLE] {
            assert!(!closed.contains(word), "{word}");
        }
        assert!(closed.contains("'gateway@charge'/"));
        // A program that no project check judged, as in a test harness.
        assert!(Verdict::default().may("gateway") == May::Nothing);
        // The whole rule: trusted keys leave no place for a double.
        let nobody = || Err(trust::wrong("no approval"));
        assert!(May::of(&nobody(), None, &d, true) == May::Nothing);
        assert!(May::of(&nobody(), None, &d, false) == May::Send);
        d.test_loopback = true;
        assert!(May::of(&nobody(), None, &d, true) == May::Rehearse);
        assert!(May::of(&Ok(vec![]), None, &d, true) == May::Send);
    }
}
