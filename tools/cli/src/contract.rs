//! Contract files, in contracts/. The extension says which grammar and which
//! judge apply. A .form holds values for a definition that the Kit owns. A
//! .shape declares data that only the provider can name, and the recorded
//! samples judge it. Neither accepts what the other holds. Together they lower
//! to the manifest's outbound table, which keeps one checker and one host plan.
//! A .seal is the Kit's record of the authority that an operator approved.
mod evidence;
mod form;
mod seal;
mod shape;

use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_transition::{Call, Destination, input_type, request_header};
use seal::{Row, Seal};
use shape::{Decl, Place};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

const DIR: &str = "contracts";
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

/// Say where: in the text for a reader, and as data for the first problem.
fn report(problems: &[(String, Problem)]) -> Diagnostic {
    let issues: Vec<_> = problems
        .iter()
        .map(|(file, p)| {
            let line = match p.line {
                0 => String::new(),
                line => format!(" · line {line}"),
            };
            format!("{file}{line} · {} · {}", p.field, p.why.trim())
        })
        .collect();
    let (file, first) = &problems[0];
    let mut found = Diagnostic::project(first.code, issues.join("\n"));
    let line = Some(first.line).filter(|line| *line > 0);
    found.details = Some(Box::new(
        serde_json::json!({"file":file,"line":line,"field":first.field}),
    ));
    if issues.len() > 1 {
        found.issues = Some(issues.into());
    }
    found
}

fn located(file: &str, problem: Problem) -> Diagnostic {
    report(&[(file.into(), problem)])
}

fn place(name: &str, extension: &str) -> String {
    format!("{DIR}/{name}.{extension}")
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

fn load(root: &Path) -> Result<BTreeMap<String, Parts>, Diagnostic> {
    let dir = root.join(DIR);
    let mut contracts = BTreeMap::<String, Parts>::new();
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
        return Err(Diagnostic::project(
            "U000",
            "Expected a regular contracts/ directory.",
        ));
    }
    if !dir.try_exists()? {
        return Ok(contracts);
    }
    let mut files: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    files.sort_by_key(|entry| entry.file_name());
    for entry in files {
        let file = entry.file_name().to_string_lossy().to_string();
        let regular = entry.file_type()?.is_file();
        if file == ".DS_Store" && regular {
            continue;
        }
        let at = format!("{DIR}/{file}");
        let mut words = file.split('.');
        let parts = [words.next(), words.next(), words.next(), words.next()];
        let (name, call, extension) = match parts {
            [Some(name), Some(extension), None, _] => (name, None, extension),
            [Some(name), Some(call), Some(extension), None] => (name, Some(call), extension),
            _ => ("", None, ""),
        };
        let known = extension == FORM || matches!(extension, SHAPE | SEAL) && call.is_none();
        if !regular || !known || !identifier(name) || !call.is_none_or(identifier) {
            return Err(Diagnostic::project(
                "U000",
                format!(
                    "{at} · {DIR}/ holds regular files named DESTINATION.{FORM}, DESTINATION.CALL.{FORM}, DESTINATION.{SHAPE} and DESTINATION.{SEAL}. Nothing else."
                ),
            ));
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|e| Diagnostic::project("U000", format!("{at} · {e}")))?;
        let parts = contracts.entry(name.into()).or_default();
        if extension == SHAPE {
            parts.shape = Some(text);
            continue;
        }
        if extension == SEAL {
            parts.seal = Some(text);
            continue;
        }
        let kind = if call.is_some() { "call" } else { "outbound" };
        let mut header = text.lines().next().unwrap_or("").split(' ');
        if (header.next(), header.next()) != (Some("form"), Some(kind)) {
            return Err(Diagnostic::project(
                "U000",
                format!(
                    "{at} · line 1 · Start this file with its kind: form {kind}. The Kit writes it: aivk contract {kind} NAME."
                ),
            ));
        }
        match call {
            Some(call) => {
                parts.calls.insert(call.into(), text);
            }
            None => parts.outbound = Some(text),
        }
    }
    Ok(contracts)
}

/// A destination as an outbound table declares it, the provider's data with its
/// lines, and each value that grants authority.
struct Lowered {
    destination: Destination,
    decls: Vec<Decl>,
    authority: Vec<Row>,
}

/// Lower the files of one destination.
fn lower(name: &str, parts: &Parts) -> Result<Lowered, Diagnostic> {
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
    let slots = form::read(outbound, "outbound", form::OUTBOUND).map_err(in_form)?;
    let (mut d, error) = destination(&slots).map_err(in_form)?;
    let mut forms = BTreeMap::new();
    for (call, text) in &parts.calls {
        let at = place(&format!("{name}.{call}"), FORM);
        let slots = form::read(text, "call", form::CALL).map_err(|p| located(&at, p))?;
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
    let decls = shape::parse(text).map_err(in_shape)?;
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
        d.types.insert(decl.name.clone(), decl.rows());
    }
    let record = |name: &str| find(name).as_ref().is_some_and(replies) && !find(name).unwrap().set;
    let undeclared = format!(
        "This record is not declared. Declare in {data} what the provider sends, and name that record here."
    );
    if d.error.as_deref().is_some_and(|name| !record(name)) {
        return Err(in_form(error.wrong(undeclared)));
    }
    for (call, (at, slots)) in &forms {
        if !record(&d.calls[call].reply) {
            return Err(located(at, slots[3].wrong(undeclared)));
        }
    }

    // The manifest's advice is written for TOML. Say it in the contract's terms.
    let Some((key, _)) = d.fault() else {
        let mut authority = granted("", &file, &slots);
        for (call, (at, slots)) in &forms {
            authority.extend(granted(&format!("{call}."), at, slots));
        }
        authority.extend(sent(&data, &decls, &d));
        return Ok(Lowered {
            destination: d,
            decls,
            authority,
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
            let plain = under(decls, &item.base);
            rows.push(row(name, item.travels(plain), item.line));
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
        keep: keep.items()?.into_iter().map(Into::into).collect(),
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
        reply: reply.word()?,
        accept: accept.numbers()?,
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
                    "{} is {} too. The program passes inputs by position, so a swap of the two would compile. Declare newtype {own} {1} and write {} {own} here.",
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
pub fn compose(root: &Path, mut config: String) -> Result<String, Diagnostic> {
    let contracts = load(root)?;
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
    let mut destinations = BTreeMap::new();
    for (name, parts) in &contracts {
        if declared
            .as_ref()
            .and_then(|table| table.get("outbound")?.get(name))
            .is_some()
        {
            return Err(Diagnostic::project(
                "U000",
                format!(
                    "{} · {MANIFEST} also declares [outbound.{name}]. Keep one of them.",
                    place(name, FORM)
                ),
            ));
        }
        destinations.insert(name, lower(name, parts)?.destination);
    }
    if !destinations.is_empty() {
        let tables = toml::to_string(&BTreeMap::from([("outbound", destinations)]))
            .map_err(|e| Diagnostic::project("U000", format!("{DIR}/ · {e}")))?;
        config.push('\n');
        config.push_str(&tables);
    }
    Ok(config)
}

/// What the judges found, when they refuse nothing.
#[derive(Default)]
pub struct Verdict {
    /// Declarations that no sample reaches, by shape file: claims that nobody
    /// has checked.
    pub unproven: BTreeMap<String, Vec<String>>,
    /// Recordings that are newer than the seal, by sample file.
    pub unsealed: BTreeMap<String, Vec<String>>,
    /// The digest of the approved authority of each destination.
    pub authority: BTreeMap<String, String>,
}

/// Judge every shape by the recorded samples, and then all authority by the
/// seal. A program that can send comes this way before it is built or run.
pub fn judge(root: &Path) -> Result<Verdict, Diagnostic> {
    let contracts = load(root)?;
    let mut verdict = Verdict::default();
    if contracts.is_empty() {
        return Ok(verdict);
    }
    for (file, names) in evidence::judge(root, &contracts)? {
        verdict.unproven.insert(file, names);
    }
    for (name, parts) in &contracts {
        let file = place(name, SEAL);
        let rows = authority(root, name, parts)?;
        let Some(text) = &parts.seal else {
            return Err(Diagnostic::project(
                "U006",
                format!(
                    "{file} · This file is missing, so nobody has approved what {name} may do. An operator reads the contracts and runs aivk contract seal {name}."
                ),
            ));
        };
        let seal = Seal::read(name, text).ok_or_else(|| {
            Diagnostic::project(
                "U006",
                format!("{file} · Only the Kit writes this file, and it was edited. Restore it, or an operator runs aivk contract seal {name} again."),
            )
        })?;
        let differences = seal.differences(&file, &rows);
        if !differences.is_empty() {
            return Err(report(&differences));
        }
        let recorded = format!("samples/{name}.toml");
        let (lost, new) = seal.evidence(&seal::samples(root, name)?);
        if !lost.is_empty() {
            let why = "This recording was sealed, and it is gone or changed. Restore it. A shape is only as good as its samples.";
            let lost: Vec<_> = lost
                .iter()
                .map(|sample| (recorded.clone(), problem("U007", 0, sample, why)))
                .collect();
            return Err(report(&lost));
        }
        if !new.is_empty() {
            verdict.unsealed.insert(recorded, new);
        }
        verdict.authority.insert(name.clone(), seal.digest);
    }
    Ok(verdict)
}

/// Every value that decides what a destination lets out: its contracts, and
/// who may use it.
fn authority(root: &Path, name: &str, parts: &Parts) -> Result<Vec<Row>, Diagnostic> {
    let mut rows = lower(name, parts)?.authority;
    let manifest: toml::Table = fs::read_to_string(root.join(MANIFEST))?
        .parse()
        .map_err(|_| Diagnostic::project("A001", format!("{MANIFEST} · Invalid TOML.")))?;
    rows.extend(seal::users(name, &manifest));
    Ok(rows)
}

/// Write down the authority that the contracts of a destination state now, and
/// show what that changes.
fn seal(root: &Path, name: &str) -> Result<(), Diagnostic> {
    let contracts = load(root)?;
    let Some(parts) = contracts.get(name) else {
        return Err(Diagnostic::project(
            "U000",
            "No contract of that name. Name one destination, as aivk contract seal gateway.",
        ));
    };
    let rows = authority(root, name, parts)?;
    let new = Seal::new(name, &rows, seal::samples(root, name)?);
    let old = parts.seal.as_ref().and_then(|text| Seal::read(name, text));
    let file = place(name, SEAL);
    let changes = new.changes(&old.unwrap_or_default());
    fs::write(root.join(&file), new.text())?;
    let digest = &new.digest;
    if changes.is_empty() {
        println!("Unchanged {file} · authority {digest}");
    } else {
        print!("Sealed {file} · authority {digest}\n{changes}");
    }
    Ok(())
}

/// Write a file that belongs to the Kit: a new form, or the seal of a filled
/// destination. Every field of the definition appears in a form. The Kit cannot
/// know a shape, so a new destination gets an empty one to declare.
pub fn create(root: &Path, kind: &str, name: &str) -> Result<(), Diagnostic> {
    if kind == SEAL {
        return seal(root, name);
    }
    let refuse = |why: &str| Err(Diagnostic::project("U000", why));
    let (destination, call) = match name.split_once('.') {
        Some((destination, call)) => (destination, Some(call)),
        None => (name, None),
    };
    let Some(form) = form::blank(kind, call.map(input_type).as_deref()) else {
        return refuse("Unknown kind of form. This Kit defines outbound and call.");
    };
    if !identifier(destination)
        || !call.is_none_or(identifier)
        || (kind == "call") != call.is_some()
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
    fs::create_dir_all(root.join(DIR))?;
    let write = |file: &str, text: &str| {
        fs::File::create_new(root.join(file))
            .and_then(|mut out| out.write_all(text.as_bytes()))
            .map_err(|e| Diagnostic::project("IO02", format!("Could not create {file} · {e}")))
    };
    let file = place(name, FORM);
    write(&file, &form)?;
    match call {
        Some(call) => println!(
            "Created {file} · Replace each ? and declare record {} in {shape}.",
            input_type(call)
        ),
        None => {
            if !root.join(&shape).exists() {
                write(&shape, "?\n")?;
            }
            println!(
                "Created {file} and {shape} · Add each call with aivk contract call {name}.CALL, replace each ? and run aivk contract seal {name}."
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYMENTS: &str = include_str!("../../../examples/payments/aiv.toml");
    const OUTBOUND: &str = include_str!("../../../examples/gateway/contracts/gateway.form");
    const CHARGE: &str = include_str!("../../../examples/gateway/contracts/gateway.charge.form");
    const SEARCH: &str = include_str!("../../../examples/gateway/contracts/gateway.search.form");
    const DATA: &str = include_str!("../../../examples/gateway/contracts/gateway.shape");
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
        lower("gateway", &parts).map(|lowered| lowered.destination)
    }

    #[track_caller]
    fn refused(file: &str, from: &str, to: &str, code: &str, line: usize, field: &str) -> String {
        let found = lowered(file, from, to).err().expect("a refusal");
        assert_eq!(found.code, code, "{}", found.message);
        assert_eq!(
            **found.details.as_ref().expect("a place"),
            serde_json::json!({"file":format!("{DIR}/{file}"),"line":line,"field":field}),
            "{}",
            found.message
        );
        found.message
    }

    /// The same destination and host plan. Only the program sees the new types.
    #[test]
    fn contracts_lower_to_the_destination_of_the_manifest() {
        let manifest = aiv_transition::manifest(PAYMENTS).unwrap();
        let old = &manifest.outbound["gateway"];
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
        let why = refused(form, "host:", "hostname:", "U002", 4, "hostname");
        assert!(why.contains("The field on this line is host"), "{why}");
        let why = refused(
            form,
            "port:",
            "retries: 0..5 = 3\nport:",
            "U002",
            5,
            "retries",
        );
        assert!(why.contains("Remove this line"), "{why}");
        let line = "max_bytes: 1..1048576 = 16384\n";
        let why = refused(form, line, "", "U002", 7, "max_bytes");
        assert!(
            why.contains("Insert this line: max_bytes: 1..1048576 = VALUE"),
            "{why}"
        );
        refused(
            form,
            "error: Record | none = ApiError\n",
            "",
            "U002",
            15,
            "error",
        );
        let port = "port: 1..65535 = 8443\n";
        let timeout = "timeout_ms: 1..60000 = 3000\n";
        let (order, moved) = (format!("{port}{timeout}"), format!("{timeout}{port}"));
        refused(form, &order, &moved, "U002", 5, "timeout_ms");
        refused(
            form,
            "body:",
            "port: 1..65535 = 1\nbody:",
            "U002",
            10,
            "port",
        );
        // What a field accepts is the definition's text too.
        refused(form, "1..60000", "1..90000", "U002", 6, "timeout_ms");
        refused(form, "= 3000", "= ?", "U001", 6, "timeout_ms");
        // A call is a form under the same rule.
        refused(call, "method:", "verb:", "U002", 4, "verb");
        refused(
            call,
            "accept: 200..299, .. = 200\n",
            "",
            "U002",
            10,
            "accept",
        );
        refused(
            call,
            "reply: Record = Charge",
            "reply: Record = ?",
            "U001",
            9,
            "reply",
        );
        // A form declares nothing, neither data nor a place for it.
        for declaration in [
            "record Charge\n",
            "set Status\n",
            "type Charge { Charge }\n",
        ] {
            let word = declaration.split(' ').next().unwrap();
            let text = format!("{declaration}reply:");
            let why = refused(call, "reply:", &text, "U002", 9, word);
            assert!(why.contains("never a declaration"), "{why}");
        }
        refused(call, "reply:", "  reply:", "U002", 9, "reply");
    }

    #[test]
    fn a_refused_value_names_its_field_and_line_and_never_the_value() {
        let (form, charge, search) = ("gateway.form", "gateway.charge.form", "gateway.search.form");
        for (file, from, to, line, field) in [
            (form, "= localhost", "= https://pay.example.test", 4, "host"),
            (form, "= 8443", "= 0", 5, "port"),
            (form, "= 3000", "= 60001", 6, "timeout_ms"),
            (form, "= 3000", "= none", 6, "timeout_ms"),
            (form, "= 16384", "= 16 384", 7, "max_bytes"),
            (
                form,
                "= GATEWAY_KEY",
                "= synthetic credential",
                8,
                "secret_env",
            ),
            (form, "= GATEWAY_KEY", "= AIV_DATABASE_URL", 8, "secret_env"),
            (form, "= GATEWAY_KEY", "= PATH", 8, "secret_env"),
            (form, "= true", "= yes", 9, "test_loopback"),
            (form, "= form", "= multipart", 10, "body"),
            (form, "\"2026-11-01\"", "2026-11-01", 11, "fixed"),
            (form, "= gateway-version", "= authorization", 11, "fixed"),
            (form, "= request-id", "= set-cookie", 14, "keep"),
            // A reference names a declared record, and an input is not a reply.
            (form, "= ApiError", "= Status", 15, "error"),
            (form, "= ApiError", "= SyntheticKey", 15, "error"),
            (charge, "= Charge\n", "= ChargeInput\n", 9, "reply"),
            (charge, "= ChargeInput", "= SearchInput", 8, "inputs"),
            (charge, "= POST", "= CONNECT", 4, "method"),
            (charge, "= /v1/charges", "= v1/charges", 5, "path"),
            (charge, "= 400, 402", "= 400, 400", 11, "refuse"),
            (charge, "= 400, 402", "= 302", 11, "refuse"),
            (search, "={delivery}", "=all", 5, "path"),
            (search, "={delivery}", "={delivery}&page={page}", 5, "path"),
        ] {
            let why = refused(file, from, to, "U003", line, field);
            let pasted = ["synthetic", "https", "AIV_DATABASE_URL", "SyntheticKey"];
            assert!(!pasted.iter().any(|value| why.contains(value)), "{why}");
        }
    }

    #[test]
    fn a_shape_holds_data_and_nothing_else() {
        let file = "gateway.shape";
        for (from, to, line, field) in [
            // Values, settings, policy, defaults and code have no place here.
            ("set Status", "host: localhost\nset Status", 4, "host"),
            ("set Status", "form outbound\nset Status", 4, "form"),
            ("set Status", "entity Status", 4, "entity"),
            ("set Status", "// texts\nset Status", 4, "this line"),
            ("  id String\n", "  id String PII\n", 9, "Charge.id"),
            ("  id String\n", "  id String = \"x\"\n", 9, "Charge.id"),
            ("  id String\n", "  id String(64)\n", 9, "Charge.id"),
            ("  id String\n", "  id Float\n", 9, "Charge.id"),
            ("  id String\n", "  id: String\n", 9, "Charge.id"),
            ("  id String\n", "    id String\n", 9, "id"),
            ("  id String\n", "  type String\n", 9, "Charge.type"),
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
            ("record Page", "record Charge", 16, "Charge"),
            ("charges List(Charge)", "charges List(Page)", 16, "Page"),
            // Only an input travels in a header or the path, and in one place.
            ("  id String\n", "  id String path\n", 9, "Charge.id"),
            (
                "header idempotency-key",
                "header authorization",
                24,
                "ChargeInput.key",
            ),
            (
                "header idempotency-key",
                "header gateway-version",
                24,
                "ChargeInput.key",
            ),
            (
                "at metadata.delivery",
                "at metadata",
                28,
                "ChargeInput.delivery",
            ),
            (
                "  amount Int\n  currency String\n  order Order at metadata.order\n  delivery",
                "  amount Int header x-amount\n  delivery",
                25,
                "ChargeInput.amount",
            ),
            (
                "delivery Ticket path",
                "delivery String",
                31,
                "SearchInput.delivery",
            ),
            (
                "delivery Ticket path",
                "delivery Result(String, Nil) path",
                31,
                "SearchInput.delivery",
            ),
            (
                "delivery Ticket path",
                "delivery Ticket path\n  page unread",
                32,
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
            ("  id String\n", "  id Order\n", 9, "Charge.id"),
            (
                "order Order at",
                "order List(Order) at",
                27,
                "ChargeInput.order",
            ),
            (
                "newtype Ticket String",
                "newtype Ticket Int",
                24,
                "ChargeInput.key",
            ),
            // An unread key says something that no field already says.
            (
                "object, metadata.delivery unread",
                "object, metadata unread",
                14,
                "Charge",
            ),
            (
                "object, metadata.delivery unread",
                "object, object unread",
                14,
                "Charge",
            ),
        ] {
            refused(file, from, to, "U004", line, field);
        }
        refused(file, "  succeeded\n", "  ?\n", "U001", 5, "shape");
        // Two inputs of one plain type could change places unseen.
        let why = refused(
            file,
            "order Order at",
            "order String at",
            "U008",
            27,
            "ChargeInput.order",
        );
        assert!(why.contains("Declare newtype Order String"), "{why}");
        // The shape marks an input path and the call's own path does not use it.
        let found = lowered(file, "header idempotency-key", "path")
            .err()
            .unwrap();
        let start = "contracts/gateway.charge.form · line 5 · path · ChargeInput.key";
        assert!(found.message.starts_with(start), "{}", found.message);
    }
}
