//! Contract files, in contracts/. The extension says which grammar and which
//! judge apply. A .form holds values for a definition that the Kit owns. A
//! .shape declares data that only the provider can name, and recordings judge
//! it. Neither accepts what the other holds. Together they lower to the
//! manifest's outbound table, which keeps one checker and one host plan. A .seal
//! is the Kit's record of what an operator approved: all authority, and each
//! claim about the provider that no recording shows.
mod evidence;
mod fill;
mod form;
mod record;
mod seal;
mod shape;
mod trust;

use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_transition::{Call, Destination, input_type, request_header};
use evidence::Stated;
use seal::{Row, Seal};
use shape::{Decl, Place};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};
use trust::{Key, Role, Trust};

const DIR: &str = "contracts";
const OUTBOUND: &str = "outbound";
const CALL: &str = "outbound/call";
const FORM: &str = "form";
const SHAPE: &str = "shape";
const SEAL: &str = "seal";

struct Problem {
    code: &'static str,
    /// Zero when the problem has no line of its own.
    line: usize,
    field: String,
    why: String,
}

type Res<T> = Result<T, Problem>;

fn problem(code: &'static str, line: usize, field: &str, why: impl Into<String>) -> Problem {
    Problem {
        code,
        line,
        field: field.into(),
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
    let mut text = String::new();
    for (at, p) in problems.iter().take(LINES) {
        if !text.is_empty() {
            text.push('\n');
        }
        text += if at == file { "  " } else { at };
        let line = match p.line {
            0 => String::new(),
            line => format!("line {line}"),
        };
        let same = p.why.trim() == why;
        let parts = [
            line.as_str(),
            &p.field,
            if same { "" } else { p.why.trim() },
        ];
        for (i, part) in parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .enumerate()
        {
            text += if at == file && i == 0 { "" } else { " · " };
            text += part;
        }
        (file, why) = (at, p.why.trim());
    }
    if problems.len() > LINES {
        text += &format!("\nand {} more", problems.len() - LINES);
    }
    let (file, first) = &problems[0];
    let repair = repair(first.code);
    if !repair.is_empty() {
        text += if problems.len() > 1 { "\n" } else { " " };
        text += repair;
    }
    let mut found = Diagnostic::project(first.code, text);
    let line = Some(first.line).filter(|line| *line > 0);
    let mut details = serde_json::json!({"file":file,"line":line,"field":first.field});
    if problems.len() > 1 {
        details["count"] = problems.len().into();
    }
    found.details = Some(Box::new(details));
    found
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

/// The files of one destination: its form, its shape, its seal and one form a
/// call.
#[derive(Default)]
struct Parts {
    outbound: Option<String>,
    shape: Option<String>,
    seal: Option<String>,
    calls: BTreeMap<String, String>,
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
            return Err(misplaced(&format!("{folder}/{file}")));
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|e| Diagnostic::project("U000", format!("{folder}/{file} · {e}")))?;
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

fn load(root: &Path) -> Result<BTreeMap<String, Parts>, Diagnostic> {
    let mut contracts = BTreeMap::<String, Parts>::new();
    scan(root, "")?;
    for (file, text) in scan(root, OUTBOUND)? {
        let known = |(name, _): &(&str, &str)| identifier(name);
        let Some((name, extension)) = file.split_once('.').filter(known) else {
            return Err(misplaced(&format!("{DIR}/{OUTBOUND}/{file}")));
        };
        let parts = contracts.entry(name.into()).or_default();
        *match extension {
            FORM => &mut parts.outbound,
            SHAPE => &mut parts.shape,
            SEAL => &mut parts.seal,
            _ => return Err(misplaced(&format!("{DIR}/{OUTBOUND}/{file}"))),
        } = Some(text);
    }
    for (file, text) in scan(root, CALL)? {
        let words: Vec<_> = file.split('.').collect();
        let [name, call, FORM] = words[..] else {
            return Err(misplaced(&format!("{DIR}/{CALL}/{file}")));
        };
        if !identifier(name) || !identifier(call) {
            return Err(misplaced(&format!("{DIR}/{CALL}/{file}")));
        }
        let parts = contracts.entry(name.into()).or_default();
        parts.calls.insert(call.into(), text);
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
    let slots = form::read(outbound, form::OUTBOUND, draft).map_err(in_form)?;
    let (mut d, error) = destination(&slots).map_err(in_form)?;
    let mut forms = BTreeMap::new();
    for (call, text) in &parts.calls {
        let at = place(&format!("{name}.{call}"), FORM);
        let slots = form::read(text, form::CALL, draft).map_err(|p| located(&at, p))?;
        let spec = self::call(call, &slots).map_err(|p| located(&at, p))?;
        d.calls.insert(call.clone(), spec);
        forms.insert(call.clone(), (at, slots));
    }
    let Some(text) = &parts.shape else {
        return Err(absent(
            &data,
            "It declares the records that the provider sends and takes.",
        ));
    };
    let decls = shape::parse(text, draft).map_err(in_shape)?;
    let find = |name: &str| decls.iter().find(|decl| decl.name == name);

    // A record that a call takes becomes its inputs. The rest are the types.
    let mut inputs = Vec::new();
    for (call, (at, slots)) in &forms {
        let [method, path, record, ..] = &slots[..] else {
            unreachable!("aligned with the definition")
        };
        let Some(record_name) = record.optional().map_err(|p| located(at, p))? else {
            continue;
        };
        let decl = find(&record_name)
            .filter(|decl| !decl.set && decl.wraps.is_none())
            .ok_or_else(|| {
                located(
                    at,
                    record.wrong(format!(
                        "{} is not declared. Declare it in {data} as record {0} with one field for each value that the call sends.",
                        input_type(call)
                    )),
                )
            })?;
        inputs.push(&decl.name);
        request(decl, find, &d, method.choice().unwrap_or("")).map_err(in_shape)?;
        let alike = confusable(decl);
        if !alike.is_empty() {
            let alike: Vec<_> = alike.into_iter().map(|p| (data.clone(), p)).collect();
            return Err(report(&alike));
        }
        template(decl, path).map_err(|(shape, p)| located(if shape { &data } else { at }, p))?;
        let spec = d.calls.get_mut(call).expect("lowered above");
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
            let why = if !matches!(item.place, Place::Body(_)) {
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
                "The type of this field is not declared in this file as data that the provider sends. Declare it with record or set."
            };
            return Err(in_shape(problem(
                "U004",
                item.line,
                &format!("{}.{}", decl.name, item.name),
                why,
            )));
        }
        let rows = decl.rows();
        let empty = draft && rows.is_empty();
        d.types
            .insert(decl.name.clone(), if empty { unseen() } else { rows });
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
        Some(decl) => replies(&decl) && !decl.set,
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
            forms[call].1[5].wrong(
                "The statuses are not accepted. List each once across accept and refuse. A call that lists refuse needs error in the outbound form.",
            ),
        ),
        ["types", decl, ..] => {
            let decl = find(decl).expect("declared above");
            let item = keys.get(2).and_then(|row| decl.items.get(row.parse::<usize>().ok()?));
            let field = item.map_or(decl.name.clone(), |i| format!("{}.{}", decl.name, i.name));
            in_shape(problem(
                "U004",
                item.map_or(decl.line, |item| item.line),
                &field,
                "Not accepted here. A record or set has 1 to 64 lines. Names are distinct and are no reserved word, texts stay distinct in PascalCase, and records do not contain themselves or nest more than six deep.",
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
        error: error.optional()?,
        types: BTreeMap::new(),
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
        refuse: refuse.numbers()?,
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
    d: &Destination,
    method: &str,
) -> Res<()> {
    if let Some((line, _)) = decl.unread.first() {
        return Err(problem(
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
            Place::Header(_) | Place::Path if carried != "String" => {
                "A header and the path carry a String."
            }
            Place::Header(header)
                if !request_header(header)
                    || d.fixed.contains_key(header)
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
        return Err(problem(
            "U004",
            item.line,
            &format!("{}.{}", decl.name, item.name),
            why,
        ));
    }
    Ok(())
}

/// The path names exactly the inputs that the shape marks path. True when the
/// shape is at fault.
fn template(decl: &Decl, path: &form::Slot) -> Result<(), (bool, Problem)> {
    let text = path.word().map_err(|p| (false, p))?;
    let names: Vec<_> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name)
        .collect();
    for item in &decl.items {
        let field = format!("{}.{}", decl.name, item.name);
        let named = names.contains(&item.name.as_str());
        if named && item.place != Place::Path {
            return Err((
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
            return Err((
                false,
                path.wrong(format!(
                    "{field} is marked path and is not in this value. Write {{{}}} as a whole segment or query value.",
                    item.name
                )),
            ));
        }
    }
    Ok(())
}

/// A destination of aiv.toml that uses the key which only a shape lowers to.
/// Edition 4 refused that key before contracts existed, and still does.
fn named_inputs(manifest: &toml::Table) -> Option<String> {
    let outbound = manifest.get("outbound")?.as_table()?;
    let uses = |destination: &toml::Value| {
        let calls = destination.get("calls").and_then(|calls| calls.as_table());
        calls.is_some_and(|calls| calls.values().any(|c| c.get("distinct").is_some()))
    };
    outbound
        .iter()
        .find(|(_, destination)| uses(destination))
        .map(|(name, _)| name.clone())
}

/// The manifest of a project: aiv.toml, then one table for each destination in
/// contracts/. A project without contracts/ keeps its manifest byte for byte.
pub fn compose(root: &Path, config: String) -> Result<String, Diagnostic> {
    join(root, config, &load(root)?)
}

fn join(
    root: &Path,
    mut config: String,
    contracts: &BTreeMap<String, Parts>,
) -> Result<String, Diagnostic> {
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
    // Two spellings of one thing would need two sets of rules.
    let tables = declared
        .as_ref()
        .and_then(|table| table.get("outbound")?.as_table());
    if let (Some(first), false) = (tables.and_then(|t| t.keys().next()), contracts.is_empty()) {
        return Err(Diagnostic::project(
            "U000",
            format!(
                "{MANIFEST} · [outbound.{first}] · A project with {DIR}/ declares every destination there. Move this one to {}.",
                place(first, FORM)
            ),
        ));
    }
    let mut destinations = BTreeMap::new();
    for (name, parts) in contracts {
        let mut destination = lower(name, parts, false)?.destination;
        // aiv.toml states which samples were approved. Here the seal lists each
        // one, so the file that is present speaks for itself.
        destination.samples = match fs::read_to_string(root.join(format!("samples/{name}.toml"))) {
            Ok(text) => Some(crate::runtime::shape_id(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        destinations.insert(name, destination);
    }
    if !destinations.is_empty() {
        let tables = toml::to_string(&BTreeMap::from([("outbound", destinations)]))
            .map_err(|e| Diagnostic::project("U000", format!("{DIR}/ · {e}")))?;
        config.push('\n');
        config.push_str(&tables);
    }
    Ok(config)
}

/// What a command needs from an approval.
#[derive(Clone, Copy, PartialEq)]
pub enum Need {
    /// The author's own check. It never approves anything.
    Advice,
    /// The program runs here. A loopback test double needs no signature.
    RealPlace,
    /// The result leaves the author's hands, or a queue sends for real.
    Always,
}

/// What the judges found, when they refuse nothing. All by destination.
#[derive(Default)]
pub struct Verdict {
    /// Statements about the provider that rest on approval alone.
    pub claims: BTreeMap<String, Vec<String>>,
    /// Recordings that are newer than the seal.
    pub unsealed: BTreeMap<String, Vec<String>>,
    /// The digest of the seal.
    pub approved: BTreeMap<String, String>,
    /// Who approved it, as far as this environment trusts them.
    pub signed: BTreeMap<String, Vec<String>>,
    /// Destinations without an approval that this environment trusts, and what
    /// differs from the last one if there is any.
    pub advisory: BTreeMap<String, Option<String>>,
}

impl Verdict {
    /// What a reader has to know beside the result.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        for (name, claims) in &self.claims {
            notes.push(format!(
                "Claimed · {name} · {} without a recording: {}",
                claims.len(),
                claims.join(", ")
            ));
        }
        for (name, samples) in &self.unsealed {
            notes.push(format!(
                "Unsealed · {name} · recorded since the approval: {}",
                samples.join(", ")
            ));
        }
        for (name, by) in &self.signed {
            notes.push(format!("Signed · {name} · {}", by.join(", ")));
        }
        for (name, why) in &self.advisory {
            notes.extend(why.clone());
            notes.push(format!(
                "Advisory · {name} · Your part is done. An operator reviews and signs before anything is sent or shipped."
            ));
        }
        notes
    }
}

/// Judge what the contracts say about the provider by the recordings, and then
/// the rest by the seal. `app` is the program as it was checked. A command that
/// acts on the verdict also needs signatures from keys that the project cannot
/// reach, over the very text that the program was built from.
pub fn judge(
    root: &Path,
    app: &crate::project::Checked,
    need: Need,
) -> Result<Verdict, Diagnostic> {
    let mut verdict = Verdict::default();
    let contracts = load(root)?;
    let trust = Trust::here(root)?;
    let binds = |d: &Destination| match need {
        Need::Advice => false,
        Need::RealPlace => !d.test_loopback,
        Need::Always => true,
    };
    if contracts.is_empty() {
        // An environment that trusts keys accepts no destination without a seal.
        if trust.is_some() && app.outbound.values().any(binds) {
            return Err(trust::wrong(format!(
                "{MANIFEST} declares a destination that nobody can approve. This environment acts only on contracts with a seal."
            )));
        }
        return Ok(verdict);
    }
    let manifest = fs::read_to_string(root.join(MANIFEST))?;
    // One reading of the project for the program and for its judge.
    if crate::runtime::shape_id(&join(root, manifest.clone(), &contracts)?) != app.manifest_hash {
        return Err(trust::wrong(
            "The project changed while it was being checked. Nothing was done.",
        ));
    }
    let program = program(&manifest, &app.files, &app.outbound);
    for (name, parts) in &contracts {
        let basis = Basis::of(root, &manifest, name, parts, false)?;
        if !basis.issues.is_empty() {
            return Err(report(&basis.issues));
        }
        // Nothing in an author's own work waits for an approval. What sends or
        // ships does, and says the same thing as a refusal.
        let standing = match standing(name, parts, &basis) {
            Ok(seal) => {
                let (_, new) = seal.evidence(&basis.samples);
                if !new.is_empty() {
                    verdict.unsealed.insert(name.clone(), new);
                }
                let by = doubt(trust.as_ref(), name, &seal, &basis.samples, Some(&program))?;
                verdict.approved.insert(name.clone(), seal.digest);
                by
            }
            Err(why) => Err(why),
        };
        match standing {
            Ok(by) => {
                verdict.signed.insert(name.clone(), by);
            }
            Err(why) if binds(&basis.lowered.destination) => return Err(why),
            Err(why) => {
                // Without a seal, or a key to trust, there is nothing to compare.
                let known = parts.seal.is_some() && (trust.is_some() || why.code != "U011");
                verdict
                    .advisory
                    .insert(name.clone(), known.then_some(why.message));
            }
        }
        if !basis.claims.is_empty() {
            let claims = basis.claims.iter().map(Row::text).collect();
            verdict.claims.insert(name.clone(), claims);
        }
    }
    Ok(verdict)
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
    let why = "This sample was approved. It is gone or changed. Restore it.";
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
    if let Some(unsigned) = unsigned(trust, samples)? {
        return Ok(Err(trust::wrong(format!(
            "samples/{name}.toml · {unsigned} · No trusted recorder signed this recording. An operator records it."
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

/// The trusted approvers whose signatures fit a seal and the program in it.
fn signers(trust: &Trust, seal: &Seal) -> Result<Vec<String>, Diagnostic> {
    let message = trust.approval(&seal.digest, &seal.program_digest());
    let signed: Vec<_> = seal
        .signatures
        .iter()
        .map(|(by, signature)| (by.clone(), message.clone(), signature.clone()))
        .collect();
    let good = trust.verify(Role::Approver, &signed)?;
    let good = signed.into_iter().zip(good).filter(|(_, good)| *good);
    Ok(good.map(|((by, ..), _)| by).collect())
}

/// The first recording without the signature of a trusted recorder.
fn unsigned(trust: &Trust, samples: &[evidence::Sample]) -> Result<Option<String>, Diagnostic> {
    let recorded: Vec<_> = samples.iter().filter(|sample| sample.recorded).collect();
    let signed: Vec<_> = recorded
        .iter()
        .map(|sample| {
            let (by, signature) = sample.signed.clone().unwrap_or_default();
            (by, trust::recording(&sample.mark), signature)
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
    samples: Vec<evidence::Sample>,
}

impl Basis {
    /// The state of a contract that may still have holes.
    fn draft(root: &Path, name: &str, parts: &Parts) -> Result<Self, Diagnostic> {
        let manifest = fs::read_to_string(root.join(MANIFEST))?;
        Self::of(root, &manifest, name, parts, true)
    }

    fn of(
        root: &Path,
        manifest: &str,
        name: &str,
        parts: &Parts,
        draft: bool,
    ) -> Result<Self, Diagnostic> {
        let mut lowered = lower(name, parts, draft)?;
        let samples = evidence::samples(root, name, &lowered.destination)?;
        let (claims, issues) = evidence::judge(name, &lowered, &samples);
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
        authority.extend(seal::users(name, &manifest));
        Ok(Self {
            lowered,
            authority,
            claims,
            issues,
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
        if let Some(sample) = unsigned(&trust, &basis.samples)? {
            return Err(trust::wrong(format!(
                "samples/{name}.toml · {sample} · No trusted recorder signed this recording. Nothing was signed."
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
                print!("{}", new.review(name, last.as_ref()));
                let mut sources = crate::project::load(root)?;
                if let Err(why) = crate::project::check(root, &mut sources) {
                    let first = why.message.lines().next().unwrap_or("").to_owned();
                    println!("This program does not check yet · {} · {first}", why.code);
                }
                println!("Nothing is signed. To approve exactly this, add --expect {statement}");
                return Ok(());
            }
        }
        new.signatures.insert(holder.name.clone(), signature);
        fs::write(&memory, new.text())?;
        fs::write(root.join(&file), new.text())?;
        println!("Signed {file} · {}", holder.name);
        return Ok(());
    }
    fs::write(root.join(&file), new.text())?;
    let digest = &new.digest;
    if changes.is_empty() {
        println!("Unchanged {file} · approved {digest}");
    } else {
        print!("Sealed {file} · approved {digest}\n{changes}");
    }
    let open = match lower(name, parts, false) {
        Err(hole) => Some(hole.message),
        Ok(_) => (!basis.issues.is_empty()).then(|| report(&basis.issues).message),
    };
    if let Some(first) = open.as_deref().and_then(|message| message.lines().next()) {
        println!("Not complete, so nothing builds yet · {first}");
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
    let refuse = |why: &str| Err(Diagnostic::project("U000", why));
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
        Some(call) => println!(
            "Created {file} · Replace each ? and declare record {} in {shape}, or write inputs: none.",
            input_type(call)
        ),
        None => {
            if !root.join(&shape).exists() {
                write(&shape, "?\n")?;
            }
            println!(
                "Created {file} and {shape} · Next: aivk contract call {name}.CALL for each call. Then replace each ?. See aivk teach --contract."
            );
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
        assert_eq!(
            **found.details.as_ref().expect("a place"),
            serde_json::json!({"file":place(name, extension),"line":line,"field":field}),
            "{}",
            found.message
        );
        found.message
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
            crate::outbound::host(&BTreeMap::from([("gateway".to_owned(), d.clone())]))
        };
        let mut unwrapped = host(&new);
        assert_ne!(unwrapped, host(old));
        for (own, argument) in [("ticket", "A1"), ("order", "A4"), ("ticket", "A5")] {
            unwrapped = unwrapped.replace(&format!("{{'{own}',{argument}}}"), argument);
        }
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

    /// The judge reads the contracts again. Files that change in between must
    /// not give one program the approval of another.
    #[test]
    fn the_verdict_is_about_the_program_that_was_checked() {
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
        let check = || {
            let mut sources = crate::project::load(root).unwrap();
            crate::project::check(root, &mut sources)
                .ok()
                .expect("a program")
        };
        let app = check();
        let verdict = |app: &crate::project::Checked| {
            let verdict = judge(root, app, Need::Always);
            verdict.err().expect("a refusal without a seal").message
        };
        assert!(verdict(&app).contains("Nobody has approved"));
        let form = root.join(place("gateway", FORM));
        let other = OUTBOUND.replace(": localhost", ": pay.example.test");
        fs::write(&form, &other).unwrap();
        assert!(verdict(&app).contains("changed while it was being checked"));
        assert!(verdict(&check()).contains("Nobody has approved"));
        // The code counts as it was read for the program, whatever lies there now.
        let program = |app: &crate::project::Checked| program("", &app.files, &app.outbound);
        fs::write(&form, OUTBOUND).unwrap();
        fs::write(root.join("src/domain.aivl"), "\n").unwrap();
        assert_eq!(program(&app).len(), 5);
        assert_eq!(program(&app)["src/domain.aivl"], {
            let read = fs::read_to_string(example.join("src/domain.aivl")).unwrap();
            crate::runtime::shape_id(&read)
        });
    }
}
