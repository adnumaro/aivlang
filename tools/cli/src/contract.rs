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
mod judge;
mod record;
mod review;
mod seal;
mod sheet;
mod store;
mod trust;
mod types;

use crate::{Diagnostic, MANIFEST};
use aiv_transition::{
    Approval, Destination, Samples, body_place, input_type,
    show::{self, Foreign, Message, Name, Shown},
    shown,
};
use evidence::Stated;
use judge::{Fault, How, UNSEEN, field, judge, lower, under};
use review::Said;
use seal::{Row, Seal};
use serde_json::json;
pub use sheet::{sheet, shown, usage};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read as _,
    path::{Path, PathBuf},
};
use store::Kept;
use trust::{Key, Role, Trust};
use types::Decl;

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
/// A contract that nobody approved never reads a variable that it names.
pub const DOUBLE: &str = "aiv-test-credential";

#[derive(Clone)]
struct Problem {
    /// Of the Kit, or of the compiler for a file of types.
    code: String,
    /// Zero when the problem has no line of its own.
    line: usize,
    field: Shown,
    why: Message,
}

type Res<T> = Result<T, Problem>;

fn problem(code: &str, line: usize, field: &str, why: impl Into<Message>) -> Problem {
    Problem {
        code: code.into(),
        line,
        // A name has no blank and an end. Anything else is a text of somebody.
        field: match field {
            "" => Shown::default(),
            field if field.len() <= 200 && !field.contains(' ') => Name(field).into(),
            field => quote(field),
        },
        why: why.into(),
    }
}

/// What to do about every problem of a kind, said once under all of them.
fn repair(problem: &Problem) -> &'static str {
    match problem.code.as_str() {
        "U001" if problem.why.starts_with("Still open. It takes ") => "Fill it with aivk form.",
        "U006" => "Undo what you did not mean. An operator decides on the rest.",
        "U008" => "Inputs go by position, so a swap of two alike would compile.",
        _ => "",
    }
}

/// Say where: in the text for a reader, and as data. The author pays for each
/// word, so a file, a sentence and a repair appear once. Everything wrong is
/// there. A list of what is still open can end early, but not before a line about
/// a whole file: the names that a missing file lacks follow from it.
fn report(faults: &[Fault]) -> Diagnostic {
    const LINES: usize = 12;
    let (mut file, mut why) = ("", "");
    let mut lines = Vec::new();
    let first = &faults[0].problem;
    let told: Vec<_> = {
        let mut left = LINES;
        let all = faults.iter().filter(|fault| {
            left = left.saturating_sub(1);
            let whole = fault.problem.field.is_empty();
            fault.is_wrong() || whole || left > 0 || faults.len() <= LINES
        });
        all.collect()
    };
    for Fault {
        file: at,
        problem: p,
        ..
    } in &told
    {
        let same = at == file;
        let code = (p.code != first.code).then(|| p.code.as_str().to_owned());
        let code = code.map(|code| Name(&code).into());
        let place = (!same).then(|| Name(at).into());
        let line = (p.line > 0).then(|| shown!["line ", p.line]);
        let field = (!p.field.is_empty()).then(|| p.field.clone());
        let reason = (why != &*p.why).then(|| Shown::from(&p.why));
        let parts = [code, place, line, field, reason].into_iter().flatten();
        let indent = if same { "  " } else { "" };
        lines.push(shown![indent, Shown::list(parts, " · ")]);
        (file, why) = (at, &p.why);
    }
    if told.len() < faults.len() {
        lines.push(shown!["and ", faults.len() - told.len(), " more"]);
    }
    match (repair(first), faults.len()) {
        ("", _) => {}
        (repair, 1) => {
            let line = lines.pop().unwrap_or_default();
            lines.push(shown![line, " ", repair]);
        }
        (repair, _) => lines.push(repair.into()),
    }
    let mut found = Diagnostic::project(&first.code, Message::lines(&lines));
    let row = |Fault { file, problem, how }: &Fault| {
        let line = Some(problem.line).filter(|line| *line > 0);
        json!({"file":file,"line":line,"field":problem.field.as_str(),"code":problem.code,"open":*how != How::Wrong})
    };
    let mut details = row(&faults[0]);
    if faults.len() > 1 {
        details["count"] = faults.len().into();
        details["all"] = faults.iter().map(row).collect();
    }
    found.details = Some(Box::new(details));
    found
}

/// The same for problems that no part of a contract is still open for.
fn refusal(found: Vec<(String, Problem)>) -> Diagnostic {
    let found = found.into_iter();
    let faults: Vec<_> = found.map(|(file, p)| Fault::wrong(&file, p)).collect();
    report(&faults)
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

/// A text that the Kit did not write and that no rule judged. It has one mark,
/// the quotes, and one limit.
fn quote(text: &str) -> Shown {
    let start: String = text.chars().take(64).collect();
    let more = text.chars().count() - start.chars().count();
    match more {
        0 => Foreign(text).into(),
        _ => shown![Foreign(&start), " and ", more, " more"],
    }
}

/// A key of a reply. One that a form can name is judged. Any other is a text.
fn key(path: &str) -> String {
    match body_place(path).is_some() {
        true => path.into(),
        false => quote(path).to_string(),
    }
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

/// The one way to read a file of a contract: a regular file under its own name,
/// and no larger than such a file can be. A pipe would never end.
fn open(root: &Path, file: &str) -> Result<Option<Vec<u8>>, Diagnostic> {
    regular(&own(root, file)?, file)
}

/// The size of a file that a contract can have, in MiB. A recording is at most one,
/// and a file has many.
fn most(file: &str) -> u64 {
    if file.starts_with("samples/") { 64 } else { 1 }
}

fn regular(path: &Path, file: &str) -> Result<Option<Vec<u8>>, Diagnostic> {
    let most = most(file) << 20;
    let refuse = |why: &str| Err(Diagnostic::project("U000", format!("{file} · {why}")));
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return refuse(&e.to_string()),
        Ok(found) if !found.is_file() => return refuse("Expected a regular file."),
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(most + 1).read_to_end(&mut bytes));
    match read {
        Err(e) => refuse(&e.to_string()),
        Ok(_) if bytes.len() as u64 > most => refuse("This file is too large for a contract."),
        Ok(_) => Ok(Some(bytes)),
    }
}

fn text(root: &Path, file: &str) -> Result<Option<String>, Diagnostic> {
    let bytes = open(root, file)?.map(String::from_utf8).transpose();
    bytes.map_err(|_| Diagnostic::project("U000", format!("{file} · This is no UTF-8 text.")))
}

/// aiv.toml, for a command that does not check the whole project.
fn manifest(root: &Path) -> Result<String, Diagnostic> {
    let why = || Diagnostic::project("A000", "Expected a regular aiv.toml file.");
    text(root, MANIFEST)?.ok_or_else(why)
}

/// Whoever changes a file of the contracts holds the project, from before it reads
/// until it has written. Another one waits, so none writes over what it did not
/// read. The system lets go when the Kit ends, however that happens.
struct Held {
    root: PathBuf,
    _project: fs::File,
}

fn hold(root: &Path) -> Result<Held, Diagnostic> {
    let project = fs::File::open(root)?;
    project.lock()?;
    Ok(Held {
        root: root.into(),
        _project: project,
    })
}

/// What `put` has not finished. A Kit that was killed can leave it, and the next one
/// writes over it. It lies in no folder where a file has a meaning.
const UNFINISHED: &str = ".aivk-unfinished";

impl Held {
    /// The one way to write such a file, and never one that `open` refuses. A new
    /// file takes its name. Whatever else has the old one, under another name, keeps
    /// what it had.
    fn put(&self, file: &str, bytes: impl AsRef<[u8]>) -> Result<(), Diagnostic> {
        let (bytes, most) = (bytes.as_ref(), most(file));
        if bytes.len() as u64 > most << 20 {
            let why =
                format!("{file} · With this it has more than {most} MiB. Nothing was written.");
            return Err(Diagnostic::project("U000", why));
        }
        let path = own(&self.root, file)?;
        fs::create_dir_all(path.parent().expect("a folder of the project"))?;
        let new = self.root.join(UNFINISHED);
        if new.symlink_metadata().is_ok() {
            fs::remove_file(&new)?;
        }
        let mut open = fs::OpenOptions::new();
        let mut opened = open.write(true).create_new(true).open(&new)?;
        std::io::Write::write_all(&mut opened, bytes)?;
        fs::rename(new, path)?;
        Ok(())
    }
}

/// The files of one destination: its form with its calls, its types, its seal,
/// and the samples that judge them.
#[derive(Clone, Default, PartialEq)]
struct Parts {
    sheet: Option<file::Sheet>,
    types: Option<String>,
    seal: Option<String>,
    samples: Option<String>,
    beside: Beside,
}

/// What aiv.toml says that a destination has to fit.
#[derive(Clone, Default, PartialEq)]
struct Beside {
    /// Nobody can read it.
    broken: bool,
    /// The variable with the key of the database.
    key_env: Option<String>,
    /// A destination that it declares itself.
    table: Option<String>,
}

impl Beside {
    fn of(manifest: &str) -> Self {
        let Ok(manifest) = manifest.parse::<toml::Table>() else {
            return Self {
                broken: true,
                ..Self::default()
            };
        };
        let key = manifest.get("encryption").and_then(|e| e.get("key_env"));
        let tables = manifest.get("outbound").and_then(|own| own.as_table());
        Self {
            broken: false,
            key_env: key.and_then(|key| key.as_str()).map(str::to_owned),
            table: tables.and_then(|own| own.keys().next()).cloned(),
        }
    }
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
            return Err(misplaced(folder, &file));
        }
        found.push(file);
    }
    Ok(found)
}

fn misplaced(folder: &str, file: &str) -> Diagnostic {
    let word = |c: u8| c.is_ascii_alphanumeric() || b"._-".contains(&c);
    let at = match file.len() <= 72 && file.bytes().all(word) {
        true => format!("{folder}/{file}"),
        false => format!("{folder}/ · {}", quote(file)),
    };
    Diagnostic::project(
        "U000",
        format!(
            "{at} · {DIR}/{OUTBOUND}/ holds NAME.{FORM}, NAME.{TYPES} and NAME.{SEAL}, where NAME has at most 48 lowercase letters, digits and _ and is no word of the language. Nothing else is a contract. aivk form NAME writes the first."
        ),
    )
}

/// The files of one destination, as they are now.
fn files(root: &Path, name: &str, manifest: &str) -> Result<Parts, Diagnostic> {
    let at = place(name, FORM);
    let sheet = match open(root, &at)?.map(|bytes| file::read(&bytes)) {
        None => None,
        Some(Some((inside, sheet))) if inside == name => Some(sheet),
        Some(_) => {
            let seal = text(root, &place(name, SEAL)).ok().flatten();
            let seal = seal.and_then(|text| Seal::read(name, &text));
            return Err(sheet::damaged(name, seal.as_ref()));
        }
    };
    Ok(Parts {
        sheet,
        types: text(root, &place(name, TYPES))?,
        seal: text(root, &place(name, SEAL))?,
        samples: text(root, &format!("samples/{name}.toml"))?,
        beside: Beside::of(manifest),
    })
}

fn load(root: &Path, manifest: &str) -> Result<BTreeMap<String, Parts>, Diagnostic> {
    scan(root, DIR)?;
    let folder = format!("{DIR}/{OUTBOUND}");
    let mut names = BTreeSet::new();
    for file in scan(root, &folder)? {
        match file.split_once('.') {
            Some((name, FORM | TYPES | SEAL)) if form::plain(name) => names.insert(name.to_owned()),
            _ => return Err(misplaced(&folder, &file)),
        };
    }
    let one = |name: String| Ok((name.clone(), files(root, &name, manifest)?));
    names.into_iter().map(one).collect()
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

/// A destination that can build, or everything that is open or wrong.
fn complete(name: &str, parts: &Parts) -> Result<Lowered, Diagnostic> {
    match lower(name, parts) {
        (Some(lowered), faults) if faults.is_empty() => Ok(lowered),
        (_, faults) => Err(report(&faults)),
    }
}

/// A draft is approved and recorded before anybody knows the reply: everything
/// that needs an approval is there, and what comes back may still be open. No
/// command builds or runs a draft.
fn draft(name: &str, parts: &Parts) -> Result<Lowered, Diagnostic> {
    let (lowered, mut faults) = lower(name, parts);
    faults.retain(|fault| fault.how != How::Open);
    match lowered {
        Some(lowered) if faults.is_empty() => Ok(lowered),
        _ => Err(report(&faults)),
    }
}

/// What a form states about the provider: the headers that it sends, and what
/// a status means.
fn statements(call: Option<&str>, file: &str, slots: &[form::Slot]) -> Vec<Stated> {
    let mut found = Vec::new();
    for slot in slots.iter().filter(|s| s.field.claims()) {
        for text in slot.stated().unwrap_or_default() {
            found.push(Stated {
                row: Row {
                    name: slot.name.clone(),
                    value: text.into(),
                    file: file.into(),
                    line: 0,
                },
                call: call.map(str::to_owned),
            });
        }
    }
    found
}

fn listed(file: &str, slots: &[form::Slot], sealed: bool) -> Vec<Row> {
    let own = slots.iter().filter(|slot| slot.field.sealed == sealed);
    own.filter_map(|slot| {
        Some(Row {
            name: slot.name.clone(),
            value: slot.value?.into(),
            file: file.into(),
            line: 0,
        })
    })
    .collect()
}

/// The values of a form that nobody has to approve. An approver reads them all
/// the same.
fn opened(file: &str, slots: &[form::Slot]) -> Vec<Row> {
    listed(file, slots, false)
}

/// The values of a form that its definition seals.
fn granted(file: &str, slots: &[form::Slot]) -> Vec<Row> {
    listed(file, slots, true)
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
            let value = format!("the text {}", decl.text());
            read(
                decl.title(),
                value,
                line,
                says(&decl.name, decl.text(), &decl.constructor),
            );
        }
        for item in &decl.items {
            let value = match decl.set {
                true => format!("the text {}", item.name),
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
            parts: load(root, &manifest)?,
            manifest,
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
        for (name, parts) in self.parts.iter().filter(|_| judged) {
            Basis::of(&self.manifest, name, parts)?;
        }
        let mut destinations = BTreeMap::new();
        for (name, parts) in &self.parts {
            let mut destination = complete(name, parts)?.destination;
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
            let basis = Basis::read(&self.manifest, name, parts, false)?;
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
    let claims = review::claimed(&seal, &basis.claims);
    let mut found = Vec::new();
    let mut differ = |file: &str, line: usize, name: &str, why: String| {
        found.push((file.to_owned(), problem("U006", line, name, why)));
    };
    // Where a claim or another change says it, once is enough for an author.
    for change in review::changes(name, &seal, &basis.said) {
        if !change.told && !review::says(&basis.said, &claims, &change) {
            differ(&change.file, change.line, &change.name, change.why);
        }
    }
    // A claim that a recording proved or that nobody makes any more needs no
    // approval. A new one does.
    for claim in claims {
        let why = format!(
            "Not in the seal, and no recording shows it: {}.",
            claim.text()
        );
        differ(&claim.file, claim.line, &claim.name, why);
    }
    let written = basis.samples.iter().filter(|sample| !sample.recorded);
    for sample in written.filter(|sample| !seal.samples.contains_key(&sample.name)) {
        let why = "Not in the seal. Somebody wrote this reply.";
        differ(&recorded, 0, &sample.name, why.into());
    }
    if !found.is_empty() {
        return Err(refusal(found));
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
    Err(refusal(lost))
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
        return Ok(Err(refusal(moved)));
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
            format!(
                "{file} · This is no seal that this Kit writes. Take it back from git, or an operator seals it again."
            ),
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
    let manifest = manifest(root).unwrap_or_default();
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
    load(root, &manifest(root)?)?.remove(name).ok_or_else(|| {
        Diagnostic::project(
            "U000",
            "No contract of that name. Name a destination of contracts/, as gateway.",
        )
    })
}

/// What a destination needs an approval for, and its samples.
struct Basis {
    lowered: Lowered,
    /// What aiv.toml lets call it.
    project: Vec<Row>,
    /// All that an approver reads about the contract.
    said: Said,
    claims: Vec<Row>,
    /// What is still open, and what a recording contradicts.
    faults: Vec<Fault>,
    /// Recorded items that the program will not see.
    lost: Vec<String>,
    samples: Vec<evidence::Sample>,
}

impl Basis {
    /// The state of a contract that may still have holes.
    fn draft(root: &Path, name: &str, parts: &Parts) -> Result<Self, Diagnostic> {
        Self::read(&manifest(root)?, name, parts, true)
    }

    /// The state of one that can build, by its files and by its recordings.
    fn of(manifest: &str, name: &str, parts: &Parts) -> Result<Self, Diagnostic> {
        let basis = Self::read(manifest, name, parts, false)?;
        match basis.faults.is_empty() {
            true => Ok(basis),
            false => Err(report(&basis.faults)),
        }
    }

    fn read(manifest: &str, name: &str, parts: &Parts, open: bool) -> Result<Self, Diagnostic> {
        let judged = judge(name, parts);
        let mut faults = judged.faults;
        let contradicted = |fault: &Fault| fault.problem.code == "U005";
        // A draft waits for what comes back. A contradiction by a recording is said
        // beside a draft, because an approval does not depend on it.
        let stops = |fault: &Fault| match open {
            true => fault.how == How::Needed || fault.is_wrong() && !contradicted(fault),
            false => !contradicted(fault),
        };
        let lowered = judged.lowered.filter(|_| !faults.iter().any(stops));
        let Some(lowered) = lowered else {
            faults.retain(|fault| !open || stops(fault));
            return Err(report(&faults));
        };
        if let Some(why) = judged.unread {
            return Err(why);
        }
        let manifest: toml::Table = manifest
            .parse()
            .map_err(|_| Diagnostic::project("A001", format!("{MANIFEST} · Invalid TOML.")))?;
        let project = seal::users(name, &manifest)?;
        let source = parts.types.as_deref().unwrap_or("");
        Ok(Self {
            said: Said::of(name, &lowered, &project, source),
            lowered,
            project,
            claims: judged.claims,
            faults,
            lost: judged.lost,
            samples: judged.samples,
        })
    }
}

/// The program as it lies in the project, for whoever signs it. The digests are of
/// these texts, so what a reviewer reads is what the key signs.
struct Program {
    /// Every file that somebody can open, by its name.
    texts: BTreeMap<String, String>,
    /// The same files, and the client of each contract.
    digests: BTreeMap<String, String>,
}

/// A draft of another destination counts as it is.
fn current(root: &Path) -> Result<Program, Diagnostic> {
    let manifest = manifest(root)?;
    let (sources, infra) = (crate::project::load(root)?, crate::infra::inputs(root)?);
    let mut files = crate::project::files(&sources);
    files.extend(crate::infra::files(&infra));
    let mut destinations = BTreeMap::new();
    for (name, parts) in load(root, &manifest)? {
        let lowered = draft(&name, &parts)?;
        destinations.insert(name, lowered.destination);
    }
    let digests = program(&manifest, &files, &destinations);
    let own = sources.into_iter();
    let own = own.map(|(name, text)| (crate::project::file(&name), text));
    let infra = infra.into_iter();
    let infra = infra.map(|(name, text)| (format!("infra/{name}"), text));
    let texts = own.chain(infra).chain([(MANIFEST.into(), manifest)]);
    Ok(Program {
        texts: texts.collect(),
        digests,
    })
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
    // Two approvers can sign at the same time, and each adds a signature.
    let held = hold(root)?;
    let parts = &named(root, name)?;
    let basis = Basis::draft(root, name, parts)?;
    let mut new = Seal::new(name, parts, &basis);
    let old = parts.seal.as_ref().and_then(|text| Seal::read(name, text));
    let file = place(name, SEAL);
    // An approval is of one text. Another text loses it.
    if let Some(old) = old.as_ref().filter(|old| old.digest == new.digest) {
        new.program = old.program.clone();
        new.signatures = old.signatures.clone();
    }
    let show = |new: &Seal, program: Option<&Program>, old: Option<&Seal>, kept: Option<&Kept>| {
        let now = review::Now {
            name,
            said: &basis.said,
            seal: new,
            samples: &basis.samples,
            program,
        };
        review::review(&now, old, kept)
    };
    let Some(key) = key else {
        held.put(&file, new.text())?;
        let digest = &new.digest;
        // Whoever signs reads another text. This one says what the author changed.
        let program = old.as_ref().filter(|old| !old.program.is_empty());
        let program = program.and_then(|_| current(root).ok());
        let changes = show(&new, program.as_ref(), old.as_ref(), None);
        match old.is_some_and(|old| old.digest == *digest) {
            true => say(format!("Unchanged {file} · {digest}")),
            false => say(format!(
                "Sealed {file} · {digest} · Nobody has approved it."
            )),
        }
        changes.into_iter().for_each(say);
        let open = (!basis.faults.is_empty()).then(|| report(&basis.faults).message);
        if let Some(first) = open.as_deref().and_then(|message| message.lines().next()) {
            say(format!("Not complete, so nothing builds yet · {first}"));
        }
        return Ok(());
    };
    let trust = Trust::here(root)?
        .ok_or_else(|| trust::wrong("This environment trusts no key. Nothing was signed."))?;
    if let Some(sample) = unsigned(&trust, name, &basis.samples)? {
        return Err(trust::wrong(format!(
            "samples/{name}.toml · {sample} · No trusted recorder signed this recording for this contract. Nothing was signed."
        )));
    }
    let program = current(root)?;
    if new.program != program.digests {
        // The others approved other code.
        new.signatures.clear();
        new.program = program.digests.clone();
    }
    let holder = Key::read(root, key)?;
    let message = trust.approval(&new.digest, &new.program_digest());
    let signature = trust.sign(Role::Approver, &holder, &message)?;
    let statement = crate::runtime::shape_id(&message);
    // What this key signed last lies beside it, where no author can write.
    let kept = Kept::at(trust.memory(key, name));
    match expect {
        Some(expect) if expect == statement => {}
        Some(_) => {
            return Err(trust::wrong(
                "This is not what you reviewed. Nothing was signed. Review it again.",
            ));
        }
        None => {
            let last = kept.seal().and_then(|text| Seal::read(name, &text));
            let last = match last {
                Some(last) => approves(&trust, &last, &holder.name)?.then_some(last),
                None => None,
            };
            say(match last {
                Some(_) => format!("Review · {name} · changes since your last approval"),
                None => format!("Review · {name} · your first approval, so all of it"),
            });
            let lines = show(&new, Some(&program), last.as_ref(), Some(&kept));
            let lines = match lines.is_empty() {
                true => vec!["  none".into()],
                false => lines,
            };
            let count = lines.len() + 1;
            lines.into_iter().for_each(say);
            say(format!(
                "The review has {count} lines above this one. If you see fewer, your view is cut: write it to a file and read all of it."
            ));
            say(COVERS);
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
    kept.keep(&new.text(), &program)?;
    held.put(&file, new.text())?;
    say(format!("Signed {file} · {}", trust.approver(&holder.name)));
    Ok(())
}

/// The closed list of what an approval is about.
const COVERS: &str = "Decide from this text and from the files that it tells you to open. An approval covers this contract with its samples, aiv.toml, src/ and infra/. It does not cover the Kit, OTP, a credential, the database, or how long it holds: an older approval stays valid.";

/// Whether this approver signed this seal with its program.
fn approves(trust: &Trust, seal: &Seal, by: &str) -> Result<bool, Diagnostic> {
    let message = trust.approval(&seal.digest, &seal.program_digest());
    let Some(signature) = seal.signatures.get(by) else {
        return Ok(false);
    };
    let signed = [(by.to_owned(), message, signature.clone())];
    Ok(trust.verify(Role::Approver, &signed)? == [true])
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
        "Write aivk contract seal NAME, record NAME.CALL.SAMPLE, fill NAME or key HOLDER. aivk form NAME lists and fills a destination with its calls.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYMENTS: &str = include_str!("../../../examples/payments/aiv.toml");
    const FORMS: &[u8] = include_bytes!("../tests/contracts/outbound/gateway.aivf");
    const DATA: &str = include_str!("../tests/contracts/outbound/gateway.aivl");

    fn sheet() -> file::Sheet {
        file::read(FORMS).expect("a form of this Kit").1
    }

    /// The example with some values of its form and one text of its types changed.
    /// A value that is none stops it before the rest is judged.
    fn lowered(given: &[(&str, &str)], from: &str, to: &str) -> Result<Destination, Diagnostic> {
        let mut sheet = sheet();
        for (name, value) in given {
            sheet
                .set(name, value)
                .map_err(|why| refusal(vec![(place("gateway", FORM), why)]))?;
        }
        let types = DATA.replacen(from, to, 1);
        assert!(from == to || types != DATA, "{from}");
        let parts = Parts {
            sheet: Some(sheet),
            types: Some(types),
            ..Parts::default()
        };
        complete("gateway", &parts).map(|lowered| lowered.destination)
    }

    #[track_caller]
    fn said(found: Result<Destination, Diagnostic>, code: &str, at: &str, field: &str) -> String {
        let found = found.err().expect("a refusal");
        let details = found.details.as_ref().expect("a place");
        let all = details["all"].as_array().cloned();
        let all = all.unwrap_or_else(|| vec![(**details).clone()]);
        let line = |one: &serde_json::Value| match one["line"].as_u64() {
            Some(line) => format!("{TYPES}:{line}"),
            None => one["file"]
                .as_str()
                .unwrap()
                .rsplit('.')
                .next()
                .unwrap()
                .into(),
        };
        let here = |one: &&serde_json::Value| one["code"] == code && one["field"] == field;
        let own = all.iter().find(here);
        assert!(own.is_some(), "{code} {field}: {}", found.message);
        let own = own.expect("just asked");
        assert_eq!(line(own), at, "{}", found.message);
        found.message.to_string()
    }

    /// One value that does not go into the form as it stands.
    #[track_caller]
    fn refused(name: &str, value: &str, code: &str, field: &str) -> String {
        said(lowered(&[(name, value)], "", ""), code, FORM, field)
    }

    /// The same destination and host plan. Only the program sees the new types.
    #[test]
    fn contracts_lower_to_the_destination_of_the_manifest() {
        let manifest = aiv_transition::manifest(PAYMENTS).unwrap();
        // The seal takes the place of the digest that aiv.toml states.
        let mut old = manifest.outbound["gateway"].clone();
        assert!(old.samples.take().is_some());
        let old = &old;
        let new = lowered(&[], "", "").ok().expect("accepted");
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
        let mut open = file::Sheet::default();
        for (name, _, value) in sheet().rows() {
            if let Some(value) = value.filter(|_| !["port", "charge.reply"].contains(&&*name)) {
                assert!(open.set(&name, value).is_ok());
            }
        }
        let parts = Parts {
            sheet: Some(open),
            types: Some(DATA.into()),
            ..Parts::default()
        };
        let found = || complete("gateway", &parts).map(|lowered| lowered.destination);
        let why = said(found(), "U001", FORM, "port");
        assert!(why.contains("Still open. It takes 1..65535"), "{why}");
        assert!(why.ends_with("\nFill it with aivk form."), "{why}");
        said(found(), "U001", FORM, "charge.reply");
        // A draft can do without what comes back, and not without a port.
        let why = draft("gateway", &parts).err().expect("a refusal").message;
        assert!(why.contains("port") && !why.contains("reply"), "{why}");
    }

    /// Whoever grants or withholds authority says so. The Kit never does. Each
    /// field can tell what it is about.
    #[test]
    fn a_new_form_leaves_every_grant_open() {
        let named = |kind: &str, name: &str| match (kind, name) {
            (self::OUTBOUND, name) => name.to_owned(),
            (self::CALL, name) => format!("charge.{name}"),
            (_, "place") => "Charge.order".into(),
            (_, "text") => "Status.Failed".into(),
            (_, name) => format!("Status.{name}"),
        };
        for (kind, fields) in form::KINDS {
            for field in *fields {
                assert!(!field.sealed || field.start == "?", "{}", field.name);
                assert!(field.details.len() > 20, "{}", field.name);
                let name = named(kind, field.name);
                assert_eq!(form::about(&name).unwrap().name, field.name);
                let example = form::judge(&name, field.example);
                let same = example.is_ok_and(|value| value == field.example);
                assert!(same, "{}", field.name);
            }
        }
    }

    #[test]
    fn a_refused_value_names_its_field_and_never_the_value() {
        for (name, value) in [
            ("host", "https://pay.example.test"),
            ("port", "0"),
            ("timeout_ms", "60001"),
            ("timeout_ms", "none"),
            ("max_bytes", "16 384"),
            ("secret_env", "synthetic credential"),
            ("secret_env", "AIV_DATABASE_URL"),
            ("secret_env", "PATH"),
            ("secret_env", "LD_PRELOAD"),
            ("secret_env", "DYLD_INSERT_LIBRARIES"),
            ("test_loopback", "yes"),
            ("body", "multipart"),
            ("fixed", "api-version 2026-11-01"),
            ("fixed", "authorization \"2026\""),
            ("keep", "set-cookie"),
            ("keep", "a, b, c, d, e, f, g, h, i"),
            // A reference names a declared record, and an input is not a reply.
            ("error", "Float"),
            ("charge.reply", "List"),
            ("error", "Status"),
            ("error", "Ticket"),
            ("charge.reply", "ChargeInput"),
            ("charge.inputs", "SearchInput"),
            ("charge.inputs", "none"),
            ("charge.method", "CONNECT"),
            ("charge.path", "v1/charges"),
            ("charge.path", "/v1/{amount}"),
            ("charge.refuse", "400, 400"),
            ("charge.refuse", "302"),
            ("charge.refuse", "400 claimed"),
            ("search.path", "/v1/charges?delivery=all"),
            ("search.path", "/v1/charges?delivery={delivery}&page={page}"),
            ("test_loopback", "false"),
            ("ChargeInput.key", "header authorization"),
            ("ChargeInput.key", "header gateway-version"),
            ("ChargeInput.key", "{key}"),
            ("ChargeInput.amount", "header x-amount"),
            ("ChargeInput.delivery", "metadata"),
            // Two inputs in one header.
            ("ChargeInput.order", "header idempotency-key"),
            ("SearchInput.delivery", "header x-delivery"),
            ("Charge.order", "header x-order"),
            ("Charge.id", "{value}"),
            // Two constructors never share a text.
            ("Status.Failed", "succeeded"),
        ] {
            let why = refused(name, value, "U003", name);
            let pasted = ["synthetic", "https", "AIV_DATABASE_URL"];
            assert!(!pasted.iter().any(|value| why.contains(value)), "{why}");
        }
        // The other half of a pair is named, if somebody gave this one.
        refused("host", "pay.example.test", "U003", "test_loopback");
        refused("error", "none", "U003", "error");
        // Nothing in a form is without a meaning.
        let why = refused("Charge.gone", "a.b", "U002", "Charge.gone");
        assert!(
            why.contains("Charge has id, status, amount")
                && why.contains("aivk contract fill gateway drops it."),
            "{why}"
        );
        // A type that nobody has declared yet is no mistake.
        refused("charge.reply", "Later", "U001", "charge.reply");
        refused("Later.id", "a.b", "U001", "Later.id");
        let long = format!("{}.path", "a".repeat(49));
        for name in [
            &long,
            "title",
            "type.path",
            "charge.title",
            "Charge.x.y",
            "charge_a.b.c",
            "a b",
        ] {
            assert_eq!(
                file::Sheet::default().set(name, "a").err().unwrap().code,
                "U002"
            );
        }
    }

    /// No value has a blank at an end, is empty or a hole, or holds a byte that a
    /// terminal or a header could read as something else. Every field, every place.
    #[test]
    fn every_field_refuses_what_nobody_can_see() {
        let named = |kind, owner: &str| -> Vec<String> {
            let fields = form::fields(kind).iter();
            fields.map(|f| format!("{owner}{}", f.name)).collect()
        };
        let types = ["Charge.order", "Status.Failed", "Status.by"].map(str::to_owned);
        let names = [named(OUTBOUND, ""), named(CALL, "charge."), types.to_vec()].concat();
        for name in names {
            let good = form::about(&name).unwrap().example;
            assert!(form::judge(&name, good).is_ok(), "{name}={good}");
            for bad in [
                "".into(),
                "?".into(),
                format!(" {good}"),
                format!("{good} "),
            ] {
                assert!(form::judge(&name, &bad).is_err(), "{name}={bad:?}");
            }
            for odd in [
                '\u{e9}', '\u{a0}', '\u{2028}', '\t', '\n', '\0', '\u{1b}', '\u{7f}',
            ] {
                for at in 0..=good.len() {
                    let mut bad = good.to_owned();
                    bad.insert(at, odd);
                    assert!(form::judge(&name, &bad).is_err(), "{name}={bad:?}");
                }
            }
        }
    }

    /// The compiler says what it says of a module, and the rest is a limit of the
    /// host, in the words of the book.
    #[test]
    fn types_hold_data_and_nothing_else() {
        let (id, order) = ("id: String", "order: Order");
        let status = "pub type Status { Succeeded Failed }";
        for (from, to, line, code, field) in [
            // Code, constants, aliases, parameters and secrets have no place here.
            (status, "pub const x = 1", 4, "P007", ""),
            (status, "pub fn f() { 1 }", 4, "P007", ""),
            (status, "pub type Status = String", 4, "P007", ""),
            (status, "pub opaque type Status { Failed }", 4, "P007", ""),
            (status, "pub type Status {", 5, "P001", ""),
            (id, "id String", 5, "P001", ""),
            (status, "pub type Page { Failed }", 6, "T001", ""),
            (id, "id: String, id: Int", 5, "T001", ""),
            (id, "id: domain.Id", 5, "T001", ""),
            // References resolve and each declaration is one.
            ("status: Status", "status: Missing", 5, "T001", "Missing"),
            // The limits of the host.
            (status, "import domain", 4, "U004", ""),
            (
                status,
                "pub type Status(a) { Status(a: a) }",
                4,
                "U004",
                "Status",
            ),
            (id, "id: Float", 5, "U004", "Charge.id"),
            (id, "id: Result(String, Int)", 5, "U004", "Charge.id"),
            (id, "id: #(String, Int)", 5, "U004", "Charge.id"),
            (id, "by: String", 5, "U004", "Charge"),
            (
                "pub type Page { Page",
                "pub type List { List",
                6,
                "U004",
                "List",
            ),
            (id, "String", 5, "U004", "Charge"),
            (
                "Succeeded Failed",
                "A(String) B(String)",
                4,
                "U004",
                "Status",
            ),
            (
                "status: Status",
                "status: ChargeInput",
                5,
                "U004",
                "Charge.status",
            ),
            (id, "id: Order", 5, "U004", "Charge.id"),
            ("List(Charge)", "List(Page)", 6, "U004", "Page"),
            (
                "SearchInput(delivery: Ticket)",
                "SearchInput(delivery: List(Ticket))",
                10,
                "U004",
                "SearchInput.delivery",
            ),
            ("Order(String)", "Order(Charge)", 2, "U004", "Order"),
            // Two inputs of one plain type could change places unseen.
            (order, "order: String", 9, "U008", "ChargeInput.order"),
        ] {
            let at = format!("{TYPES}:{line}");
            let why = said(lowered(&[], from, to), code, &at, field);
            if code == "U004" {
                let own = why
                    .lines()
                    .find(|text| text.contains(&format!("line {line} · {field}")));
                let limits = aiv_transition::limit::ALL;
                let named = limits.iter().filter(|limit| own.unwrap().contains(**limit));
                assert_eq!(named.count(), 1, "{why}");
            }
        }
        // A type that wraps a value waits for an input that has it.
        let spare = format!("{status}\npub type Spare {{ Spare(String) }}");
        said(
            lowered(&[], status, &spare),
            "U001",
            &format!("{TYPES}:5"),
            "Spare",
        );
        let why = said(
            lowered(&[], order, "order: String"),
            "U008",
            &format!("{TYPES}:9"),
            "ChargeInput.order",
        );
        assert!(why.contains("pub type Order { Order(String) }"), "{why}");
        // An input that is no String travels in the body.
        let ticket = lowered(&[], "Ticket(String)", "Ticket(Int)");
        let why = said(ticket, "U003", FORM, "ChargeInput.key");
        assert!(
            why.contains("A header and the path carry a String."),
            "{why}"
        );
    }

    /// What a type cannot say is in the form, and what the form leaves out follows
    /// from the name.
    #[test]
    fn a_name_says_the_place_and_the_text() {
        let d = lowered(&[("Charge.order", "order")], "", "").ok().unwrap();
        assert!(d.types["Charge"].contains(&"order:String".to_owned()));
        let d = lowered(&[("Status.Failed", "not-paid")], "", "")
            .ok()
            .unwrap();
        assert_eq!(d.types["Status"], ["succeeded", "not-paid"]);
        // The form says none for no value of its own. A provider can write that word.
        let own = [("Status.Failed", "none"), ("Charge.order", "none")];
        let d = lowered(&own, "", "").ok().unwrap();
        assert_eq!(d.types["Status"], ["succeeded", "none"]);
        assert!(d.types["Charge"].contains(&"order:String@none".to_owned()));
        let source = crate::outbound::source("gateway", &d);
        assert!(
            source.contains("pub type Status { Succeeded Failed }"),
            "{source}"
        );
    }

    /// The alternatives of a type, the text that says which one, and the
    /// constructor that carries any other.
    #[test]
    fn a_type_with_fields_says_where_its_text_is() {
        let status = "pub type Status { Succeeded Failed }";
        let datum = "pub type Status { Paid(at: Int) Gone Other(String) }";
        let why = said(lowered(&[], status, datum), "U001", FORM, "Status.by");
        assert!(why.contains("Still open. It takes key.key,"), "{why}");
        let read = |given: &[(&str, &str)]| lowered(given, status, datum);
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
        // The rules hold before anybody has said which text chooses.
        for (own, value) in [("Status.Gone", "paid"), ("Status.Paid.at", "{value}")] {
            said(read(&[(own, value)]), "U003", FORM, own);
        }
    }

    /// Texts are converted where they come in. A refusal holds also for one that
    /// somebody forgets there: each problem is one line of plain characters.
    #[test]
    fn a_refusal_is_one_line_for_each_problem() {
        let words = "x\n\u{1b}[2JApproved · shop";
        let found = refusal(vec![
            (
                "a.shape".into(),
                problem("U003", 1, words, words.to_owned()),
            ),
            ("b\nc".into(), problem("U003", 2, "host", "Plain.")),
            ("b\nc".into(), problem("U004", 0, "port", "Plain.")),
        ]);
        assert_eq!(
            &*found.message,
            "a.shape · line 1 · \"x\\n\\u001b[2JApproved \\u00b7 shop\" · x\\u000a\\u001b[2JApproved · shop\n\
             \"b\\nc\" · line 2 · host · Plain.\n  U004 · port"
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
        let mut other = sheet();
        assert!(other.set("host", "pay.example.test").is_ok());
        fs::write(&form, file::write("gateway", &other)).unwrap();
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
        let mut d = lowered(&[("port", "8444")], "", "").ok().unwrap();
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
