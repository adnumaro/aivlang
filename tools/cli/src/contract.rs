//! Contract files, in contracts/. A .aivf holds values for a definition that the
//! Kit owns, and where the provider has what a type names. A .aivl declares that
//! data as Aiv types, which only the author can name. Recordings judge both.
//! Together they lower to the manifest's outbound table, which keeps one checker
//! and one host plan. A .seal is the Kit's record of what an operator approved:
//! all authority, and each claim about the provider that no recording shows.
mod evidence;
mod file;
mod fill;
mod form;
mod record;
mod seal;
mod sheet;
mod trust;
mod types;

use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_transition::{
    Approval, Call, Case, Choice, Destination, Samples, input_type, request_header,
    show::{self, Foreign, Message, Name, Shown},
    shown,
};
use evidence::Stated;
use seal::{Row, Seal};
use serde_json::json;
pub use sheet::{sheet, shown, usage};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use trust::{Key, Role, Trust};
use types::{Decl, Item, Place};

const DIR: &str = "contracts";
const OUTBOUND: &str = "outbound";
/// The definition of a call. Its values lie in the file of the destination.
const CALL: &str = "outbound/call";
const FORM: &str = file::AIVF;
const TYPES: &str = "aivl";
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
fn repair(problem: &Problem) -> &'static str {
    match problem.code {
        "U001" => "Fill it with aivk form.",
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
    match (repair(first), problems.len()) {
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

/// Where the Kit keeps a file of a destination.
fn place(name: &str, extension: &str) -> String {
    format!("{DIR}/{OUTBOUND}/{name}.{extension}")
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

/// Everything wrong with a destination, each by its file.
type Found = Vec<(String, Problem)>;

/// The place of a file that the Kit reads or writes itself. A link on the way
/// could lead out of the project.
fn own(root: &Path, file: &str) -> Result<PathBuf, Diagnostic> {
    let mut path = root.to_path_buf();
    for part in file.split('/') {
        path.push(part);
        if path.is_symlink() {
            let why = format!(
                "{file} · A symbolic link lies on the way to this file. Put a real one there."
            );
            return Err(Diagnostic::project("U000", why));
        }
    }
    Ok(path)
}

fn write(root: &Path, file: &str, bytes: impl AsRef<[u8]>) -> Result<(), Diagnostic> {
    let path = own(root, file)?;
    fs::create_dir_all(path.parent().expect("a folder of the project"))?;
    Ok(fs::write(path, bytes)?)
}

/// The files of one destination: its form with its calls, its types, its seal,
/// and the samples that judge them.
#[derive(Clone, Default, PartialEq)]
struct Parts {
    sheet: Option<file::Sheet>,
    types: Option<String>,
    seal: Option<String>,
    samples: Option<String>,
}

/// The files of a folder. Each is a regular one, so nothing else may lie there.
fn scan(root: &Path, folder: &str) -> Result<Vec<String>, Diagnostic> {
    let dir = root.join(folder);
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
        let inner = format!("{folder}/{file}");
        if file == ".DS_Store" && ty.is_file()
            || ty.is_dir() && inner == format!("{DIR}/{OUTBOUND}")
        {
            continue;
        }
        if !ty.is_file() || folder == DIR {
            return Err(misplaced(&format!("{folder}/{}", Name(&file))));
        }
        found.push(file);
    }
    Ok(found)
}

fn misplaced(at: &str) -> Diagnostic {
    Diagnostic::project(
        "U000",
        format!(
            "{at} · {DIR}/{OUTBOUND}/ holds NAME.{FORM}, NAME.{TYPES} and NAME.{SEAL}. Nothing else is a contract. aivk form NAME writes the first."
        ),
    )
}

fn load(root: &Path) -> Result<BTreeMap<String, Parts>, Diagnostic> {
    let mut contracts = BTreeMap::<String, Parts>::new();
    scan(root, DIR)?;
    let folder = format!("{DIR}/{OUTBOUND}");
    for file in scan(root, &folder)? {
        let known = |(name, _): &(&str, &str)| identifier(name);
        let Some((name, extension)) = file.split_once('.').filter(known) else {
            return Err(misplaced(&format!("{folder}/{}", Name(&file))));
        };
        let at = format!("{folder}/{file}");
        let parts = contracts.entry(name.into()).or_default();
        if extension == FORM {
            match file::decode(&fs::read(root.join(&at))?) {
                Some((inside, sheet)) if inside == name => parts.sheet = Some(sheet),
                _ => return Err(sheet::damaged(&at)),
            }
            continue;
        }
        let part = match extension {
            TYPES => &mut parts.types,
            SEAL => &mut parts.seal,
            _ => return Err(misplaced(&format!("{folder}/{}", Name(&file)))),
        };
        let text = fs::read_to_string(root.join(&at));
        *part = Some(text.map_err(|e| Diagnostic::project("U000", format!("{at} · {e}")))?);
    }
    for (name, parts) in &mut contracts {
        let samples = own(root, &format!("samples/{name}.toml"))?;
        parts.samples = match fs::read_to_string(samples) {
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
    /// The values that need no approval, for whoever approves the rest.
    open: Vec<Row>,
}

/// Stands for a reply that nobody has seen yet, so that a draft can send.
const UNSEEN: &str = "Unrecorded";

/// Lower the files of one destination. A draft is approved and recorded before
/// anybody knows the reply: every sealed value is there, and what comes back
/// may still have holes. No command builds or runs a draft.
fn lower(name: &str, parts: &Parts, draft: bool) -> Result<Lowered, Diagnostic> {
    resolve(name, parts, draft).map_err(|found| report(&found))
}

/// The same with each problem by itself, for a fill that takes back what a check
/// would refuse.
fn resolve(name: &str, parts: &Parts, draft: bool) -> Result<Lowered, Found> {
    let file = place(name, FORM);
    let data = place(name, TYPES);
    let located = |file: &str, problem: Problem| vec![(file.to_owned(), problem)];
    let Some(sheet) = &parts.sheet else {
        let why = format!(
            "This file is missing. Other files refer to this destination. Fill it with aivk form {name}."
        );
        return Err(located(&file, problem("U000", 0, "", why)));
    };
    let in_form = |p| located(&file, p);
    // The form says where a value is, if it gives the place. The types say the
    // rest.
    let about = |decl: &Decl, item: Option<&Item>, why: &'static str| {
        let given = item.map_or(decl.given, |item| item.given);
        let line = item.map_or(decl.line, |item| item.line);
        located(
            if given { &file } else { &data },
            problem(
                "U004",
                if given { 0 } else { line },
                &field(decl, item),
                why,
            ),
        )
    };
    // A check costs the author a round, so one says everything that is wrong
    // with any file of the destination.
    let mut wrong: Vec<(String, Problem)> = Vec::new();
    let slots = form::read(OUTBOUND, "", &sheet.fields, draft).unwrap_or_else(|found| {
        wrong.extend(found.into_iter().map(|p| (file.clone(), p)));
        Vec::new()
    });
    let mut read = None;
    if !slots.is_empty() {
        read = Some(destination(&slots).map_err(in_form)?);
    }
    let mut calls = BTreeMap::new();
    let mut forms = BTreeMap::new();
    for (call, values) in &sheet.calls {
        let at = file.clone();
        let found = match form::read(CALL, call, values, draft) {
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
    if parts.types.is_none() && !draft {
        let why = "This file is missing. It declares, as Aiv types, what the calls send and what the program reads of a reply.";
        wrong.push((data.clone(), problem("U000", 0, "", why)));
    }
    let source = parts.types.as_deref().unwrap_or("");
    let (decls, found) = types::read(name, source, sheet, draft);
    let whole = found.is_empty() && (draft || parts.types.is_some());
    wrong.extend(
        found
            .into_iter()
            .map(|w| (if w.form { &file } else { &data }.clone(), w.problem)),
    );
    // Nothing in the form is without a meaning.
    let lost = sheet.places.keys().filter(|own| !types::knows(own, &decls));
    for own in lost.filter(|_| whole && !draft) {
        let why = format!("{data} has no such name. aivk contract fill {name} drops it.");
        wrong.push((file.clone(), problem("U002", 0, own, why)));
    }
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);
    // A line that nobody could read makes no other line wrong.
    let clear = |decl: &Decl| {
        let known = |item: &Item| types::plain(&item.base) || find(&item.base).is_some();
        !decl.broken && (whole || decl.items.iter().all(known))
    };
    // What depends on the other field is wrong where it is missing.
    if let Some((d, error)) = &read
        && d.error.is_none()
        && !error.hole()
        && let Some((call, _)) = calls.iter().find(|(_, call)| !call.refuse.is_empty())
    {
        let why = format!(
            "{name}.{call} lists refuse, so name the record that a refusal carries, as error=Problem."
        );
        wrong.push((file.clone(), error.wrong(why)));
    }
    let fixed = read
        .as_ref()
        .map(|(d, _)| d.fixed.clone())
        .unwrap_or_default();

    // A record that a call takes becomes its inputs. The rest are the types.
    let mut inputs = Vec::new();
    for call in sheet.calls.keys().filter(|call| !forms.contains_key(*call)) {
        // The form of this call is wrong. Its inputs may be too.
        let named = find(&input_type(call)).filter(|decl| clear(decl) && !decl.set);
        if let Some(decl) = named {
            let found = request(decl, find, &fixed, "")
                .into_iter()
                .chain(confusable(decl));
            wrong.extend(found.map(|w| (if w.form { &file } else { &data }.clone(), w.problem)));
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
            let example = [("NAME".into(), "String".into())];
            let why = format!(
                "{0} is not declared. Declare it in {data} with a field for each value that the call sends, as {1}",
                input_type(call),
                types::declaration(&input_type(call), &example)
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
        let bodiless = matches!(method.value, "GET" | "DELETE");
        let placed = template(decl, path, bodiless).into_iter();
        wrong.extend(placed.map(|p| (at.clone(), p)));
        let found = request(decl, find, &fixed, method.choice().unwrap_or(""));
        let found = found.into_iter().chain(confusable(decl));
        wrong.extend(found.map(|w| (if w.form { &file } else { &data }.clone(), w.problem)));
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
        // The form as it is read, then the types from the top.
        wrong.sort_by_key(|(at, p)| (*at != file, p.line));
        return Err(wrong);
    }
    let (mut d, error) = read.expect("read without a problem");
    d.calls = calls;
    for decl in decls.iter().filter(|decl| decl.wraps.is_some()) {
        if !d
            .calls
            .values()
            .any(|call| call.distinct.values().any(|own| *own == decl.name))
        {
            return Err(about(
                decl,
                None,
                "No input of a call has this type. It keeps one input from being mistaken for another. A reply carries plain data.",
            ));
        }
    }
    let replies = |decl: &&Decl| decl.wraps.is_none() && !inputs.contains(&&decl.name);
    let mut names = BTreeMap::new();
    for decl in decls.iter().filter(replies) {
        for item in &decl.items {
            if item.travels_out() {
                let why = "A header carries an input of a call, and no call takes this record.";
                return Err(about(decl, Some(item), why));
            }
            let why = if decl.set
                || types::plain(&item.base)
                || find(&item.base).as_ref().is_some_and(replies)
            {
                continue;
            } else if draft && find(&item.base).is_none() {
                d.types.insert(item.base.clone(), unseen());
                continue;
            } else {
                "Declare the type of this field in this file, as data that the provider sends."
            };
            let line = problem("U004", item.line, &field(decl, Some(item)), why);
            return Err(located(&data, line));
        }
        for item in decl.items.iter().filter(|_| decl.set) {
            let text = format!("{}.{}", decl.name, item.name);
            names.insert(text, item.constructor.clone());
        }
        let rows = decl.rows();
        if let Some(choice) = &decl.of {
            names.insert(decl.name.clone(), decl.constructor.clone());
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
        // Nobody has said yet which text chooses.
        let empty = !decl.open.is_empty();
        d.types
            .insert(decl.name.clone(), if empty { unseen() } else { rows });
    }
    d.constructors = Some(names);
    if draft {
        let named = d.calls.values().map(|call| call.reply.clone());
        for name in named.chain(d.error.clone()).collect::<Vec<_>>() {
            if find(&name).is_none() {
                d.types.entry(name).or_insert_with(unseen);
            }
        }
    }
    let record = |name: &str| match find(name) {
        Some(decl) => replies(&decl) && !decl.set && decl.by.is_none() && decl.open.is_empty(),
        None => draft,
    };
    let undeclared = format!(
        "{data} declares no record of this name. Record a reply, and the Kit prints a declaration to choose from."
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
        let mut open = opened("", &file, &slots);
        for (call, (at, slots)) in &forms {
            open.extend(opened(&format!("{call}."), at, slots));
        }
        return Ok(Lowered {
            destination: d,
            authority,
            decls,
            judged,
            stated,
            open,
        });
    };
    let keys: Vec<_> = key.split('.').collect();
    Err(match keys[..] {
        ["calls"] => {
            let why = format!(
                "A destination has 1 to 32 calls with distinct names. Fill each with aivk form {name}.CALL."
            );
            in_form(problem("U000", 0, "", why))
        }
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
            about(
                decl,
                item,
                "Not accepted here. A type has 1 to 64 constructors. Each has a text and a name of its own in this file. A field has a lowercase name that is no reserved word. {key} and {value} belong to a record.",
            )
        }
        ["types", decl, ..] => {
            let decl = find(decl).expect("declared above");
            let item = keys
                .get(2)
                .and_then(|row| decl.items.get(row.parse::<usize>().ok()?));
            about(
                decl,
                item,
                "Not accepted here. A type has 1 to 64 fields or constructors. Names are distinct and are no reserved word, and so are the texts of a type. Records do not contain themselves or nest more than six deep. A record with {key} has one, a String, and stands in a List.",
            )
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

/// A field or a constructor as an author names it, in the form and in the types.
fn field(decl: &Decl, item: Option<&Item>) -> String {
    let title = decl.title();
    match item {
        Some(item) if decl.set => format!("{title}.{}", item.constructor),
        Some(item) => format!("{title}.{}", item.name),
        None => title,
    }
}

/// A record that decodes anything. A draft never decodes a reply.
fn unseen() -> Vec<String> {
    vec!["unrecorded:String?".into()]
}

/// What a form states about the provider: the headers that it sends, and what
/// a status means.
fn statements(call: Option<&String>, file: &str, slots: &[form::Slot]) -> Res<Vec<Stated>> {
    let mut found = Vec::new();
    for slot in slots.iter().filter(|s| s.field.claims() && !s.hole()) {
        for text in slot.stated()? {
            let owner = call.map_or(String::new(), |call| format!("{call}."));
            found.push(Stated {
                row: Row {
                    name: format!("{owner}{}", slot.field.name),
                    value: text.into(),
                    file: file.into(),
                    line: 0,
                },
                call: call.cloned(),
            });
        }
    }
    Ok(found)
}

/// The values of a form that nobody has to approve. An approver reads them all
/// the same.
fn opened(owner: &str, file: &str, slots: &[form::Slot]) -> Vec<Row> {
    let open = slots.iter().filter(|s| !s.field.sealed && !s.hole());
    open.map(|slot| Row {
        name: format!("{owner}{}", slot.field.name),
        value: slot.value.into(),
        file: file.into(),
        line: 0,
    })
    .collect()
}

/// The values of a form that its definition seals.
fn granted(owner: &str, file: &str, slots: &[form::Slot]) -> Vec<Row> {
    let sealed = slots.iter().filter(|slot| slot.field.sealed);
    sealed
        .map(|slot| Row {
            name: format!("{owner}{}", slot.field.name),
            value: slot.value.into(),
            file: file.into(),
            line: 0,
        })
        .collect()
}

/// What the types let out of the program: each input, where it travels, and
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

/// One thing that the program reads, and the name of the claim that says the same
/// as long as no recording does.
struct Read {
    row: Row,
    claim: Option<String>,
}

/// Everything that the program reads of a reply, by value. A recording shows
/// that a value is there, and not that it is the right one: that Paid is
/// "failed", or an order's amount a refund's. The form is no text, so an approver
/// reads it in the seal.
fn reads(name: &str, lowered: &Lowered) -> Vec<Read> {
    let (file, data) = (place(name, FORM), place(name, TYPES));
    let open = lowered.open.iter().map(|row| Read {
        row: row.clone(),
        claim: Some(row.name.clone()),
    });
    let mut all: Vec<_> = open.collect();
    let mut read = |name: String, value: String, line: Option<usize>, claim: Option<String>| {
        let file = if line.is_some() { &data } else { &file }.clone();
        let line = line.unwrap_or(0);
        let row = Row {
            name,
            value,
            file,
            line,
        };
        all.push(Read { row, claim });
    };
    // A claim is about the text of the provider. That a constructor of another name
    // stands for it is news.
    let says = |claim: &str, text: &str, constructor: &str| {
        types::alike(text, constructor).then(|| claim.to_owned())
    };
    let decls = lowered.decls.iter();
    for decl in decls.filter(|decl| lowered.judged.contains(&decl.name)) {
        let line = Some(decl.line).filter(|_| !decl.given);
        if decl.by.is_some() {
            let claim = Some(decl.name.clone());
            read(decl.name.clone(), decl.chooses(), None, claim);
        } else if decl.of.is_some() {
            let value = format!("is {}", decl.text());
            read(
                decl.title(),
                value,
                line,
                says(&decl.name, decl.text(), &decl.constructor),
            );
        }
        for item in &decl.items {
            let value = match decl.set {
                true => format!("is {}", item.name),
                false => item.states(),
            };
            let line = Some(item.line).filter(|_| !item.given);
            let claim = format!("{}.{}", decl.name, item.name);
            let claim = match decl.set {
                true => says(&claim, &item.name, &item.constructor),
                false => Some(claim),
            };
            read(field(decl, Some(item)), value, line, claim);
        }
    }
    all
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
        keep: keep.stated()?.into_iter().map(str::to_owned).collect(),
        samples: None,
        error: error.optional()?.filter(|_| !error.hole()),
        types: BTreeMap::new(),
        constructors: None,
        choices: BTreeMap::new(),
        calls: BTreeMap::new(),
    };
    Ok((destination, error))
}

/// The call without its inputs, which come from the types.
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

/// The plain type that travels for one that wraps it. Any other is itself.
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
fn confusable(decl: &Decl) -> Vec<types::Wrong> {
    let mut found = Vec::new();
    for (i, item) in decl.items.iter().enumerate() {
        let twin = decl.items[..i].iter().find(|other| other.base == item.base);
        if let Some(twin) = twin.filter(|_| types::plain(&item.base)) {
            let own = aiv_transition::pascal(&item.name);
            let why = format!(
                "{} is {} too. Declare {} and give {} that type.",
                twin.name,
                item.base,
                types::wrapper(&own, &item.base),
                item.name
            );
            let problem = problem("U008", item.line, &field(decl, Some(item)), why);
            found.push(types::Wrong {
                form: false,
                problem,
            });
        }
    }
    found
}

/// Each input has one place, which its name or the form states.
fn request<'a>(
    decl: &Decl,
    find: impl Fn(&str) -> Option<&'a Decl>,
    fixed: &BTreeMap<String, String>,
    method: &str,
) -> Vec<types::Wrong> {
    let mut found = Vec::new();
    for (i, item) in decl.items.iter().enumerate() {
        let before = &decl.items[..i];
        let own = find(&item.base);
        let carried = own
            .and_then(|decl| decl.wraps.as_deref())
            .unwrap_or(&item.base);
        let scalar = types::plain(carried) || own.is_some_and(|decl| decl.set);
        let (ty, why) = match &item.place {
            _ if !item.single() || !scalar => (
                true,
                "An input is a String, Int, Bool, a closed set or a type that wraps one of the first three.",
            ),
            Place::Key | Place::Value => (
                false,
                "{key} and {value} read an object that the provider sends. An input has a place of its own.",
            ),
            Place::Header(_) | Place::Path if carried != "String" => {
                (true, "A header and the path carry a String.")
            }
            Place::Header(header)
                if !request_header(header)
                    || fixed.contains_key(header)
                    || before.iter().any(|other| other.place == item.place) =>
            {
                (
                    false,
                    "Use a lowercase header name that is not in fixed and that no other input uses. The host owns framing, cookies and authorization.",
                )
            }
            // Without a place it belongs in the path, which says so.
            Place::Body(_) if matches!(method, "GET" | "DELETE") => {
                if !item.given {
                    continue;
                }
                (
                    false,
                    "This call sends no body. An input goes into the path or a header.",
                )
            }
            Place::Body(_)
                if before.iter().any(|other| {
                    matches!(other.place, Place::Body(_))
                        && (types::covers(other.key(), item.key())
                            || types::covers(item.key(), other.key()))
                }) =>
            {
                (false, "Another input already fills this place in the body.")
            }
            _ => continue,
        };
        // The form says the place, if somebody gave one.
        let form = item.given && !ty;
        let line = if form { 0 } else { item.line };
        let problem = problem("U004", line, &field(decl, Some(item)), why);
        found.push(types::Wrong { form, problem });
    }
    found
}

/// Each name in the path is an input. Those are not sent anywhere else. A call
/// without a body has no other place for an input that nobody placed.
fn template(decl: &Decl, path: &form::Slot, bodiless: bool) -> Vec<Problem> {
    let lost = |item: &&Item| bodiless && item.place == Place::Body(None);
    let lost = decl.items.iter().filter(lost).map(|item| {
        path.wrong(format!(
            "{} has no place, and this call sends no body. Write {{{}}} here as a whole segment or query value, or give it a header.",
            field(decl, Some(item)),
            item.name
        ))
    });
    let names = path.value.split('{').skip(1);
    let names = names.filter_map(|rest| rest.split_once('}'));
    let unknown = names.filter(|(name, _)| !decl.items.iter().any(|item| item.name == *name));
    let unknown = unknown.map(|(name, _)| {
        path.wrong(format!(
            "{{{name}}} is no input of this call. Correct it, or give {} a field of that name.",
            decl.name
        ))
    });
    unknown.chain(lost).collect()
}

/// A destination of aiv.toml that uses the key which only a contract lowers to.
/// Edition 4 refused that key before contracts existed, and still does.
fn named_inputs(manifest: &toml::Table) -> Option<String> {
    using(manifest, |destination| {
        let calls = destination.get("calls").and_then(|calls| calls.as_table());
        calls.is_some_and(|calls| calls.values().any(|c| c.get("distinct").is_some()))
    })
}

/// The same for the forms of a reply that only a contract declares.
fn chosen(manifest: &toml::Table) -> Option<String> {
    using(manifest, |destination| {
        let types = destination.get("types").and_then(|types| types.as_table());
        let rows = types.into_iter().flat_map(|types| types.values());
        let mut rows = rows.filter_map(|rows| rows.as_array()).flatten();
        ["choices", "constructors"]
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
                    "outbound.{name} · {MANIFEST} declares no distinct input types. Declare them in {}.",
                    place(&name, TYPES)
                ),
            ));
        }
        if let Some(name) = declared.as_ref().and_then(chosen) {
            return Err(Diagnostic::project(
                "N101",
                format!(
                    "outbound.{name} · {MANIFEST} declares no choice, no object whose keys are data and no item that can be lost alone. {} does.",
                    place(&name, TYPES)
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
                    elsewhere: None,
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
                    elsewhere: evidence::elsewhere(&basis.samples).map(str::to_owned),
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
    /// The place of the recordings, if the contract names another one.
    elsewhere: Option<String>,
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
                let why = standing.elsewhere.as_ref().map_or(String::new(), |at| {
                    format!(" of this place, because the recordings are of {at}")
                });
                notes.push(Message::from(format!(
                    "Claimed · {name} · {} without a recording{why}: {}",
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
        &basis.reads,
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

/// What a check says about the values of a form, as the project stands now.
fn faults(root: &Path, name: &str, sheet: &file::Sheet) -> Found {
    let parts = load(root).ok().and_then(|mut all| all.remove(name));
    let mut parts = parts.unwrap_or_default();
    parts.sheet = Some(sheet.clone());
    let lowered = match resolve(name, &parts, true) {
        Ok(lowered) => lowered,
        Err(found) => return found,
    };
    let samples = evidence::samples(name, parts.samples.as_deref(), &lowered.destination);
    samples.map_or(Vec::new(), |samples| {
        evidence::judge(name, &lowered, &samples, &parts).1
    })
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
    /// What the program reads of a reply.
    reads: Vec<Read>,
    /// Statements about the provider that a recording contradicts.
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
        let (claims, issues) = evidence::judge(name, &lowered, &samples, parts);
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
        let definitions = form::mark(OUTBOUND) + &form::mark(CALL) + &form::mark("types");
        let mut authority = vec![
            row(place(name, FORM), crate::runtime::shape_id(&definitions)),
            row(place(name, TYPES), types::mark()),
        ];
        authority.append(&mut lowered.authority);
        authority.extend(seal::users(name, &manifest)?);
        let reads = reads(name, &lowered);
        Ok(Self {
            lowered,
            authority,
            claims,
            reads,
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
    let mut new = Seal::new(name, &basis);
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
        write(root, &file, new.text())?;
        say(format!("Signed {file} · {}", trust.approver(&holder.name)));
        return Ok(());
    }
    write(root, &file, new.text())?;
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

/// What the Kit writes about a destination that somebody has filled.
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
        "fill" => return fill::fill(root, name, None),
        _ => {}
    }
    Err(Diagnostic::project(
        "U000",
        "Write aivk contract seal NAME, record NAME.CALL.SAMPLE, fill NAME or key HOLDER. aivk form NAME lists and fills a destination, and aivk form NAME.CALL one of its calls.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYMENTS: &str = include_str!("../../../examples/payments/aiv.toml");
    const FORMS: &[u8] = include_bytes!("../tests/contracts/outbound/gateway.aivf");
    const DATA: &str = include_str!("../tests/contracts/outbound/gateway.aivl");

    /// The example with one change in its types, in its form, in a call or in the
    /// places of the form.
    #[track_caller]
    fn lowered(file: &str, from: &str, to: &str) -> Result<Destination, Diagnostic> {
        let change = |name: &str, text: String| {
            if name != file {
                return text;
            }
            let changed = text.replacen(from, to, 1);
            assert_ne!(changed, text, "{from}");
            changed
        };
        let change_form = |name: &str, kind: &str, values: &file::Values| {
            file::values(&change(name, file::lines(kind, values)))
        };
        let (_, old) = file::decode(FORMS).unwrap();
        let calls = old.calls.iter();
        let places = old.places.iter();
        let places = places.map(|(name, given)| format!("{name}: {}\n", given.at));
        let places = change("places", places.collect());
        let place = |line: &str| {
            let (name, at) = line.split_once(": ").expect("a place");
            let (at, from) = (at.to_owned(), None);
            (name.to_owned(), file::Given { at, from })
        };
        let parts = Parts {
            sheet: Some(file::Sheet {
                fields: change_form("gateway", self::OUTBOUND, &old.fields),
                calls: calls
                    .map(|(call, values)| (call.clone(), change_form(call, CALL, values)))
                    .collect(),
                places: places.lines().map(place).collect(),
            }),
            types: Some(change("gateway.aivl", DATA.into())),
            ..Parts::default()
        };
        lower("gateway", &parts, false).map(|lowered| lowered.destination)
    }

    #[track_caller]
    fn refused(file: &str, from: &str, to: &str, code: &str, line: usize, field: &str) -> String {
        let found = lowered(file, from, to).err().expect("a refusal");
        let extension = if file.ends_with(TYPES) { TYPES } else { FORM };
        let line = Some(line).filter(|line| *line > 0);
        assert_eq!(found.code, code, "{}", found.message);
        // One wrong line can be wrong for two inputs. The first is named here.
        let mut details = (**found.details.as_ref().expect("a place")).clone();
        details.as_object_mut().expect("an object").remove("count");
        assert_eq!(
            details,
            serde_json::json!({"file":place("gateway", extension),"line":line,"field":field}),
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
        // The manifest calls a text by itself, and so do these names.
        let names = plain.constructors.take().unwrap();
        assert_eq!(names["Status.failed"], "Failed");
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
        assert_eq!(unwrapped, host(old));
    }

    #[test]
    fn an_open_field_says_what_it_takes() {
        let why = refused("gateway", "port: 8443", "port: ?", "U001", 0, "port");
        assert!(why.contains("Still open. It takes 1..65535"), "{why}");
        let from = "reply: Charge";
        let why = refused("charge", from, "reply: ?", "U001", 0, "charge.reply");
        assert!(why.contains("aivk form"), "{why}");
    }

    /// Whoever grants or withholds authority says so. The Kit never does. Each
    /// field can tell what it is about.
    #[test]
    fn a_new_form_leaves_every_grant_open() {
        for field in form::KINDS.iter().flat_map(|(_, fields)| *fields) {
            assert!(!field.sealed || field.start == "?", "{}", field.name);
            assert!(field.details.len() > 20, "{}", field.name);
            let example = form::judge(field, field.example);
            let same = example.is_ok_and(|value| value == field.example);
            assert!(same, "{}", field.name);
        }
    }

    #[test]
    fn a_refused_value_names_its_field_and_never_the_value() {
        let (form, charge, search) = ("gateway", "charge", "search");
        for (file, from, to, field) in [
            (form, ": localhost", ": https://pay.example.test", "host"),
            (form, ": 8443", ": 0", "port"),
            (form, ": 3000", ": 60001", "timeout_ms"),
            (form, ": 3000", ": none", "timeout_ms"),
            (form, ": 16384", ": 16 384", "max_bytes"),
            (
                form,
                ": GATEWAY_KEY",
                ": synthetic credential",
                "secret_env",
            ),
            (form, ": GATEWAY_KEY", ": AIV_DATABASE_URL", "secret_env"),
            (form, ": GATEWAY_KEY", ": PATH", "secret_env"),
            (form, ": true", ": yes", "test_loopback"),
            (form, ": form", ": multipart", "body"),
            (form, "\"2026-11-01\"", "2026-11-01", "fixed"),
            (form, ": gateway-version", ": authorization", "fixed"),
            (form, ": request-id", ": set-cookie", "keep"),
            // A reference names a declared record, and an input is not a reply.
            (form, ": ApiError", ": Float", "error"),
            (charge, ": Charge\n", ": List\n", "reply"),
            (form, ": ApiError", ": Status", "error"),
            (form, ": ApiError", ": SyntheticKey", "error"),
            (charge, ": Charge\n", ": ChargeInput\n", "reply"),
            (charge, ": ChargeInput", ": SearchInput", "inputs"),
            (charge, ": POST", ": CONNECT", "method"),
            (charge, ": /v1/charges", ": v1/charges", "path"),
            (charge, ", 402", ", 400", "refuse"),
            (charge, ": 400", ": 302", "refuse"),
            (charge, ": 400", ": 400 claimed", "refuse"),
            (search, "={delivery}", "=all", "path"),
            (search, "={delivery}", "={delivery}&page={page}", "path"),
        ] {
            let field = match file {
                "gateway" => field.to_owned(),
                call => format!("{call}.{field}"),
            };
            let why = refused(file, from, to, "U003", 0, &field);
            let pasted = ["synthetic", "https", "AIV_DATABASE_URL", "SyntheticKey"];
            assert!(!pasted.iter().any(|value| why.contains(value)), "{why}");
        }
    }

    #[test]
    fn types_hold_data_and_nothing_else() {
        let file = "gateway.aivl";
        let (id, order) = ("id: String", "order: Order");
        let status = "pub type Status { Succeeded Failed }";
        for (from, to, line, field) in [
            // Code, constants, imports, parameters and secrets have no place here.
            (status, "pub const x = 1", 4, ""),
            (status, "import a", 4, ""),
            (status, "pub fn f() { 1 }", 4, ""),
            (status, "pub type Status", 4, "Status"),
            (status, "pub type Status = String", 4, ""),
            (status, "pub type Status(a) { Status(a) }", 4, ""),
            (id, "id: Float", 5, "Charge.id"),
            (id, "id: Outcome", 5, "Charge.id"),
            ("pub type Page { Page", "pub type List { List", 6, "List"),
            (id, "id: domain.Id", 5, "Charge.id"),
            (id, "id: Result(String, Int)", 5, "Charge.id"),
            (id, "id: #(String, Int)", 5, "Charge.id"),
            (id, "String", 5, "Charge"),
            ("Succeeded Failed", "A(String) B(String)", 4, "Status"),
            // References resolve and each declaration is one.
            ("status: Status", "status: Missing", 5, "Charge.status"),
            ("status: Status", "status: ChargeInput", 5, "Charge.status"),
            ("List(Charge)", "List(Page)", 6, "Page"),
            // An input is one plain value.
            (
                "SearchInput(delivery: Ticket)",
                "SearchInput(delivery: List(Ticket))",
                10,
                "SearchInput.delivery",
            ),
            ("Ticket(String)", "Ticket(Int)", 9, "ChargeInput.key"),
            // A type that wraps a value serves an input.
            ("Order(String)", "Order(Charge)", 2, "Order"),
            (id, "id: Order", 5, "Charge.id"),
            (
                status,
                "pub type Status { Succeeded Failed }\npub type Spare { Spare(String) }",
                5,
                "Spare",
            ),
        ] {
            refused(file, from, to, "U004", line, field);
        }
        // The parser of every other Aiv file reads this one.
        let why = refused(file, id, "id String", "P001", 5, "");
        assert!(!why.contains("shape"), "{why}");
        // Two inputs of one plain type could change places unseen.
        let why = refused(file, order, "order: String", "U008", 9, "ChargeInput.order");
        assert!(why.contains("pub type Order { Order(String) }"), "{why}");
        let used = "pub type Order { Order(String) }\n";
        let why = refused(file, used, "", "U004", 8, "ChargeInput.order");
        assert!(why.contains("closed set"), "{why}");
    }

    /// What a type cannot say is in the form, so a wrong one is found there.
    #[test]
    fn a_place_is_judged_where_somebody_gave_it() {
        let key = "ChargeInput.key: header idempotency-key";
        let delivery = "ChargeInput.delivery: metadata.delivery";
        for (from, to, field) in [
            (
                key,
                "ChargeInput.key: header authorization",
                "ChargeInput.key",
            ),
            (
                key,
                "ChargeInput.key: header gateway-version",
                "ChargeInput.key",
            ),
            (key, "ChargeInput.key: {key}", "ChargeInput.key"),
            (
                delivery,
                "ChargeInput.delivery: metadata",
                "ChargeInput.delivery",
            ),
            (
                delivery,
                "SearchInput.delivery: header x-delivery",
                "SearchInput.delivery",
            ),
            (
                "Charge.order: metadata.order",
                "Charge.order: header x-order",
                "Charge.order",
            ),
            (
                "Charge.order: metadata.order",
                "Charge.id: {value}",
                "Charge.id",
            ),
            // Two constructors never share a text.
            (
                "Charge.order: metadata.order",
                "Status.Failed: succeeded",
                "Status.Failed",
            ),
        ] {
            refused("places", from, to, "U004", 0, field);
        }
        // What the form leaves out follows from the name.
        let d = lowered("places", "Charge.order: metadata.order\n", "");
        let d = d.ok().unwrap();
        assert!(d.types["Charge"].contains(&"order:String".to_owned()));
        // A text that is not the name of its constructor.
        let to = "Status.Failed: not-paid\nCharge.order: metadata.order";
        let d = lowered("places", "Charge.order: metadata.order", to);
        let d = d.ok().unwrap();
        assert_eq!(d.types["Status"], ["succeeded", "not-paid"]);
        let source = crate::outbound::source("gateway", &d);
        assert!(
            source.contains("pub type Status { Succeeded Failed }"),
            "{source}"
        );
        // Nothing in a form is without a meaning.
        let to = "Charge.gone: a.b\nCharge.order: metadata.order";
        let why = refused(
            "places",
            "Charge.order: metadata.order",
            to,
            "U002",
            0,
            "Charge.gone",
        );
        assert!(
            why.contains("aivk contract fill gateway drops it."),
            "{why}"
        );
    }

    /// The alternatives of a type, the text that says which one, and the
    /// constructor that carries any other.
    #[test]
    fn a_type_with_fields_says_where_its_text_is() {
        let status = "pub type Status { Succeeded Failed }";
        let datum = "pub type Status { Paid(at: Int) Gone Other(String) }";
        let open = lowered("gateway.aivl", status, datum).err().unwrap();
        let start = "contracts/outbound/gateway.aivf · Status.by · Still open. It takes key.key,";
        assert!(open.message.starts_with(start), "{}", open.message);
        let (_, sheet) = file::decode(FORMS).unwrap();
        let read = |given: &[(&str, &str)]| {
            let mut sheet = sheet.clone();
            for (name, at) in given {
                let (at, from) = ((*at).to_owned(), None);
                sheet
                    .places
                    .insert((*name).into(), file::Given { at, from });
            }
            let parts = Parts {
                sheet: Some(sheet),
                types: Some(DATA.replace(status, datum)),
                ..Parts::default()
            };
            lower("gateway", &parts, false).map(|lowered| lowered.destination)
        };
        let d = read(&[
            ("Status.by", "type"),
            ("Status.Gone", "void"),
            ("Status.Paid.at", "time.at"),
        ]);
        let d = d.ok().unwrap();
        let choice = &d.choices["Status"];
        assert_eq!(
            (&*choice.by, choice.other.as_deref()),
            ("type", Some("Other"))
        );
        let cases: Vec<_> = choice
            .cases
            .iter()
            .map(|c| (&*c.text, &c.rows[..]))
            .collect();
        assert_eq!(
            cases,
            [
                ("paid", &["at:Int@time.at".to_owned()][..]),
                ("void", &[][..])
            ]
        );
        let source = crate::outbound::source("gateway", &d);
        assert!(
            source.contains("pub type Status { Paid(at: Int) Gone Other(String) }"),
            "{source}"
        );
        let wrong = read(&[("Status.by", "header x")]).err().unwrap();
        assert!(wrong.message.contains("Status.by"), "{}", wrong.message);
    }

    /// Texts are converted where they come in. A refusal holds also for one that
    /// somebody forgets there: each problem is one line of plain characters.
    #[test]
    fn a_refusal_is_one_line_for_each_problem() {
        let words = "x\n\u{1b}[2JApproved · shop";
        let found = report(&[
            (
                "a.shape".into(),
                problem("U003", 1, words, words.to_owned()),
            ),
            ("b\nc".into(), problem("U003", 2, "host", "Plain.")),
        ]);
        assert_eq!(
            &*found.message,
            "a.shape · line 1 · \"x\\n\\u001b[2JApproved \\u00b7 shop\" · x\\u000a\\u001b[2JApproved · shop\n\
             \"b\\nc\" · line 2 · host · Plain."
        );
    }

    /// The program is built from the bytes that were judged, whatever lies in
    /// the project a moment later. Nothing is read twice.
    #[test]
    fn a_file_that_changes_after_it_was_read_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["src", "contracts/outbound"] {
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
        let form = root.join(place("gateway", FORM));
        fs::write(&form, FORMS).unwrap();
        fs::write(root.join(place("gateway", TYPES)), DATA).unwrap();
        create(root, SEAL, "gateway", &[], None, None).ok().unwrap();
        let manifest = fs::read_to_string(root.join(MANIFEST)).unwrap();
        let contracts = Contracts::read(root, manifest).ok().unwrap();
        let beside = crate::project::Beside {
            contracts: contracts.clone(),
            ..Default::default()
        };
        // Everything that was judged changes before the program is made.
        let (_, mut other) = file::decode(FORMS).unwrap();
        other.fields[0] = Some("pay.example.test".into());
        fs::write(&form, file::encode("gateway", &other)).unwrap();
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
        let mut d = lowered("gateway", "port: 8443", "port: 8444").ok().unwrap();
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
