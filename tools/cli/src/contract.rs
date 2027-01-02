//! Contract files, in contracts/. A .aivf holds values for a definition that the
//! Kit owns, and where the provider has what a type names. A .aivl declares that
//! data as Aiv types, which only the author can name. Recordings judge both.
//! Together they lower to the manifest's outbound table, which keeps one checker
//! and one host plan. A .seal is the Kit's record of what an operator approved:
//! all authority, and each claim about the provider that no recording shows.
mod approve;
mod evidence;
mod fill;
mod judge;
#[cfg(feature = "server")]
mod learns;
mod merge;
mod record;
mod reply;
mod review;
mod seal;
mod sheet;
mod store;
mod trust;
mod types;

use crate::{Diagnostic, MANIFEST};
use aiv_transition::{
    Destination, body_place,
    form::{
        self, DIR, OUTBOUND as KIND, Problem, Res,
        file::{self, Sheet},
        lower::{Forms, Wrong},
        problem, quote, split,
        store::{most, open, own, regular, text},
    },
    input_type,
    show::{self, Message, Name, Shown},
    shown,
};
use evidence::Stated;
use judge::{Fault, How, UNSEEN, field, judge, lower, under};
use review::Said;
use seal::{Row, Seal};
use serde_json::json;
use sha2::{Digest, Sha256};
#[cfg(feature = "server")]
pub use {approve::{between, unseen}, learns::{Learned, learns}};
pub use merge::merge;
pub use sheet::{beside, overview, sheet, shown, update, usage};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use store::Kept;
use trust::{BOTH, Key, Role, Signatures, Trust, half, sig, signatures};
use types::Decl;

const OUTBOUND: &str = "outbound";
const FORM: &str = file::AIVF;
const TYPES: &str = "aivl";
const SEAL: &str = "seal";

/// What the host sends to a test double before anybody approved the contract.
/// A contract that nobody approved never reads a variable that it names.
pub const DOUBLE: &str = "aiv-test-credential";

/// What to do about every problem of a kind, said once under all of them.
fn repair(faults: &[Fault]) -> Option<Shown> {
    let first = &faults[0].problem;
    match first.code.as_str() {
        // A type that nobody declared can stand before the fields that nobody gave.
        "U001" | "U014" => filling(faults),
        "U006" => Some("Undo what you did not mean. An operator decides on the rest.".into()),
        "U008" => Some("Inputs go by position, so a swap of two alike would compile.".into()),
        _ => None,
    }
}

/// The command that gives the open fields of the first form their values.
fn filling(faults: &[Fault]) -> Option<Shown> {
    const NAMED: usize = 4;
    let open = |fault: &&Fault| fault.problem.why.starts_with("Still open. It takes ");
    let file = &faults.iter().find(open)?.file;
    let whole = file.trim_start_matches(DIR).trim_start_matches('/');
    let whole = whole.trim_end_matches(FORM).trim_end_matches('.');
    let own = || faults.iter().filter(|fault| fault.file == *file).filter(open);
    let names = own().take(NAMED).map(|fault| shown![fault.problem.field.clone(), "=.."]);
    let more = if own().count() > NAMED { " .." } else { "" };
    Some(shown!["Fill it with aivk form ", Name(whole), " ", Shown::list(names, " "), more])
}

/// Say where: in the text for a reader, and as data. Each field has a line with a
/// whole sentence. A line with another code begins with it, at the margin. The author
/// pays for each word, so a file and a repair appear once for each code. Everything
/// wrong is there. A list of what is still open can end early, but not before a line
/// about a whole file: the names that a missing file lacks follow from it.
fn report(faults: &[Fault]) -> Diagnostic {
    const LINES: usize = 12;
    let (mut file, mut code) = ("", faults[0].problem.code.as_str());
    let mut lines = Vec::new();
    // Where the lines about the first kind of problem end.
    let mut own = 0;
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
        let other = p.code != code;
        let same = at == file && !other;
        let start = other.then(|| Name(p.code.as_str()).into());
        let place = (!same).then(|| Name(at).into());
        let line = (p.line > 0).then(|| shown!["line ", p.line]);
        let field = (!p.field.is_empty()).then(|| p.field.clone());
        let parts = [start, place, line, field, Some(Shown::from(&p.why))];
        let indent = if same { "  " } else { "" };
        lines.push(shown![indent, Shown::list(parts.into_iter().flatten(), " · ")]);
        (file, code) = (at, &p.code);
        if own + 1 == lines.len() && p.code == first.code {
            own += 1;
        }
    }
    if told.len() < faults.len() {
        lines.push(shown!["and ", faults.len() - told.len(), " more"]);
    }
    match (repair(faults), faults.len()) {
        (None, _) => {}
        (Some(repair), 1) => {
            let line = lines.pop().unwrap_or_default();
            let end = if first.why.ends_with('.') { " " } else { ". " };
            lines.push(shown![line, end, repair]);
        }
        // The command after a missing type is about the lines that follow it.
        (Some(repair), _) if told.len() < faults.len() || first.code == "U014" => lines.push(repair),
        (Some(repair), _) => lines.insert(own, repair),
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

/// A key of a reply. One that a form can name is judged. Any other is a text.
fn key(path: &str) -> String {
    match body_place(path).is_some() {
        true => path.into(),
        false => quote(path).to_string(),
    }
}

/// Where the Kit keeps a file of a destination.
fn place(name: &str, extension: &str) -> String {
    KIND.place(name, extension)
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

    /// Write a seal. A signature is of one text, so another text loses those beside it.
    /// Their files are returned.
    fn seal(&self, file: &str, new: &str) -> Result<Vec<String>, Diagnostic> {
        let mut lost = Vec::new();
        if text(&self.root, file).ok().flatten().as_deref() != Some(new) {
            for name in signatures(&self.root, file)?.keys() {
                let own = sig(file, name);
                fs::remove_file(self.root.join(&own))?;
                lost.push(own);
            }
        }
        self.put(file, new)?;
        Ok(lost)
    }
}

/// The files of one destination: its form with its calls, its types, its seal,
/// and the samples that judge them. The last two have signatures beside them.
#[derive(Clone, Default, PartialEq)]
struct Parts {
    sheet: Option<Sheet>,
    types: Option<String>,
    seal: Option<String>,
    approved: Signatures,
    samples: Option<String>,
    recorded: Signatures,
    beside: Beside,
}

/// What aiv.toml says that a destination has to fit.
#[derive(Clone, Default, PartialEq)]
struct Beside {
    /// Nobody can read it.
    broken: bool,
    /// The variable with the key of the database.
    key_env: Option<String>,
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
        Self {
            broken: false,
            key_env: key.and_then(|key| key.as_str()).map(str::to_owned),
        }
    }
}

/// The files of one destination, as they are now.
fn files(root: &Path, name: &str, manifest: &str) -> Result<Parts, Diagnostic> {
    let at = place(name, FORM);
    let sheet = match open(root, &at)?.map(|bytes| file::found(&bytes)) {
        None => None,
        Some(Some(found)) if found.name == name && *found.sheet.kind() == KIND => {
            Some(form::store::fitting(&KIND, found)?)
        }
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
        approved: signatures(root, &place(name, SEAL))?,
        samples: text(root, &format!("samples/{name}.toml"))?,
        recorded: signatures(root, &format!("samples/{name}.toml"))?,
        beside: Beside::of(manifest),
    })
}

fn load(root: &Path, manifest: &str) -> Result<BTreeMap<String, Parts>, Diagnostic> {
    let names = form::store::names(root, &KIND)?.into_iter().map(|(name, _)| name);
    let names: BTreeSet<_> = names.collect();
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

/// Tables that follow what aiv.toml has.
fn added(tables: Result<String, toml::ser::Error>) -> Result<String, Diagnostic> {
    let tables = tables.map_err(|e| Diagnostic::project("U025", format!("{DIR}/ · {e}")))?;
    Ok(format!("\n{tables}"))
}

/// aiv.toml with the tables of its forms. Those of the services outside need their
/// types and recordings too, and are not among them.
pub fn lowered(manifest: &str, forms: &Forms) -> Result<String, Diagnostic> {
    aiv_transition::configuration(manifest)?;
    let tables = forms.tables().map_err(|wrong| {
        let fault = |wrong: Wrong| match wrong.open {
            true => Fault::open(&wrong.file, wrong.problem),
            false => Fault::wrong(&wrong.file, wrong.problem),
        };
        report(&wrong.into_iter().map(fault).collect::<Vec<_>>())
    })?;
    let table = manifest.parse::<toml::Table>();
    if forms.roles() && table.as_ref().is_ok_and(|table| table.contains_key("entry")) {
        return Err(Diagnostic::project(
            "A000",
            "aiv.toml · Take entry out. A service with a form in contracts/access/ starts in the module with the name of that form, whose main is the rule of the record.",
        ));
    }
    // What is wrong with a text that is no TOML is said about that text.
    match tables.is_empty() || table.is_err() {
        true => Ok(manifest.into()),
        false => Ok(manifest.to_owned() + &added(toml::to_string(&tables))?),
    }
}

/// A form that the Kit fills by itself, for a project that it begins.
pub fn begun(whole: &str, values: &[String]) -> (String, Sheet) {
    let (kind, _) = form::find(whole).expect("a name of the Kit");
    let mut sheet = Sheet::new(kind);
    for value in values {
        let (name, value) = value.split_once('=').expect("a value of the Kit");
        assert!(sheet.set(name, value).is_ok(), "{whole} {name}={value}");
    }
    (whole.to_owned(), sheet)
}

/// Write such forms into a new project, and say which files they are.
pub fn plant(root: &Path, forms: &Forms) -> Result<Vec<PathBuf>, Diagnostic> {
    let held = hold(root)?;
    let mut files = Vec::new();
    for (whole, sheet) in forms.iter() {
        let (_, name) = form::find(whole).expect("a name of the Kit");
        held.put(&written(whole), file::write(name, sheet))?;
        files.push(root.join(written(whole)));
    }
    for (whole, text) in forms.types() {
        let types = format!("{DIR}/{whole}.{TYPES}");
        held.put(&types, text.as_bytes().to_vec())?;
        files.push(root.join(types));
    }
    Ok(files)
}

/// aiv.toml and contracts/ of a project, read once. The program is built from
/// these bytes and judged by them, so no file can change in between.
#[derive(Clone, Default)]
pub struct Contracts {
    root: PathBuf,
    manifest: String,
    forms: Forms,
    parts: BTreeMap<String, Parts>,
}

/// Two copies of one project hold the same files, wherever they are. Whoever
/// compares projects compares aiv.toml too.
impl PartialEq for Contracts {
    fn eq(&self, other: &Self) -> bool {
        self.parts == other.parts && self.forms == other.forms
    }
}

impl Contracts {
    /// The contracts of a project that the Kit begins, where nothing leaves the machine.
    pub fn new(manifest: String, forms: Forms) -> Self {
        Self {
            manifest,
            forms,
            ..Self::default()
        }
    }

    /// Write aiv.toml and contracts/ into a new project, as they were read.
    pub fn write(&self, root: &Path) -> Result<(), Diagnostic> {
        fs::write(root.join(MANIFEST), &self.manifest)?;
        plant(root, &self.forms)?;
        let held = hold(root)?;
        for (name, parts) in &self.parts {
            if let Some(sheet) = &parts.sheet {
                held.put(&place(name, FORM), file::write(name, sheet))?;
            }
            for (end, text) in [(TYPES, &parts.types), (SEAL, &parts.seal)] {
                if let Some(text) = text {
                    held.put(&place(name, end), text.as_bytes().to_vec())?;
                }
            }
            for (file, all) in [
                (place(name, SEAL), &parts.approved),
                (format!("samples/{name}.toml"), &parts.recorded),
            ] {
                for (name, by) in all {
                    held.put(&sig(&file, name), by)?;
                }
            }
        }
        Ok(())
    }

    pub fn read(root: &Path, manifest: String) -> Result<Self, Diagnostic> {
        Ok(Self {
            root: root.into(),
            forms: Forms::read(root)?,
            parts: load(root, &manifest)?,
            manifest,
        })
    }

    /// aiv.toml as it stands.
    pub fn manifest(&self) -> &str {
        &self.manifest
    }

    /// Every value of the forms under the name that a command takes, as
    /// records/tasks.write. Each entry of a list of pairs has a name of its own.
    pub fn settings(&self) -> Vec<(String, serde_json::Value)> {
        let mut all = Vec::new();
        for (whole, sheet) in self.forms.iter() {
            for (name, field, value) in sheet.rows() {
                let entries = || split(value.unwrap_or(""), ',').unwrap_or_default();
                if field.pairs() && value != Some("none") {
                    let pair = |entry: &str| {
                        let (first, rest) = entry.split_once(' ')?;
                        Some((format!("{whole}.{name}.{first}"), rest.into()))
                    };
                    all.extend(entries().into_iter().filter_map(pair));
                } else if field.lists() && value != Some("none") {
                    all.push((format!("{whole}.{name}"), entries().into()));
                } else {
                    all.push((format!("{whole}.{name}"), value.into()));
                }
            }
        }
        all
    }

    /// The forms that let SQL see a column, each file with its digest. A build carries
    /// them, so nobody loads its plans after one of them changed.
    pub fn visible(&self) -> BTreeMap<String, String> {
        let all = self.forms.iter().filter_map(|(whole, sheet)| {
            let name = whole.strip_prefix("visible/")?;
            let digest = Sha256::digest(file::write(name, sheet));
            let digest = digest.iter().map(|b| format!("{b:02x}")).collect();
            Some((format!("{name}.{FORM}"), digest))
        });
        all.collect()
    }

    /// The manifest of the project: aiv.toml, then the tables that the forms in
    /// contracts/ stand for. Without contracts/ it is aiv.toml byte for byte. `judged` refuses a statement about the provider without a basis.
    /// Every command reads its manifest here, so none can call such a project
    /// fine.
    pub fn config(&self, judged: bool) -> Result<String, Diagnostic> {
        let mut config = lowered(&self.manifest, &self.forms)?;
        for (name, parts) in self.parts.iter().filter(|_| judged) {
            Basis::of(self, name, parts)?;
        }
        let mut destinations = BTreeMap::new();
        for (name, parts) in &self.parts {
            let mut destination = complete(name, parts)?.destination;
            // The seal lists each sample. This only says which file was judged here.
            destination.samples = parts.samples.as_deref().map(crate::runtime::shape_id);
            destinations.insert(name, destination);
        }
        if !destinations.is_empty() {
            let tables = BTreeMap::from([("outbound", destinations)]);
            config += &added(toml::to_string(&tables))?;
        }
        Ok(config)
    }

    /// Say for each destination of a checked program what it may do here.
    pub fn verdict(&self, app: &crate::project::Checked) -> Result<Verdict, Diagnostic> {
        // Another manifest makes another program, and nobody signed for it.
        if app.manifest_hash != crate::runtime::shape_id(&self.config(false)?) {
            // A program that has no project of its own is never handed over.
            let whole = !self.root.as_os_str().is_empty();
            let why = "The program was checked with other contracts than those of its project. Run the command again.";
            return Ok(Verdict {
                unapproved: whole.then(|| trust::moved(why)),
                ..Verdict::default()
            });
        }
        let trust = Trust::here(&self.root)?;
        let mut standings = BTreeMap::new();
        let program = program(&self.manifest, &self.forms, &app.files, &app.outbound);
        for (name, parts) in &self.parts {
            let basis = Basis::read(self, name, parts, false)?;
            let mut unsealed = Vec::new();
            let approval = match standing(name, parts, &basis) {
                Ok(seal) => {
                    unsealed = seal.evidence(&basis.samples).1;
                    doubt(trust.as_ref(), name, parts, &seal, &basis.samples, Some(&program))?
                }
                Err(why) => Err(why),
            };
            let may = May::of(&approval, trust.as_ref(), &basis.lowered.destination);
            let (by, why) = match approval {
                Ok(by) => (by, None),
                Err(why) => (Vec::new(), Some(why)),
            };
            standings.insert(
                name.clone(),
                Standing {
                    may,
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
        let leaves = app.rows.as_ref().map_or_else(Vec::new, |rows| rows.leaves.clone());
        let rules = app.rows.as_ref().and_then(|rows| rows.deadline_rules.as_deref());
        let current = approve::Approval::of(&self.forms, leaves)?.with_rules(rules);
        let approval = approve::judge(&self.root, &current, trust.as_ref())?;
        let (approved, unapproved) = match approval {
            Some(Ok(by)) => (by, None),
            Some(Err(why)) => (Vec::new(), Some(why)),
            None => (Vec::new(), None),
        };
        Ok(Verdict {
            standings,
            approved,
            #[cfg(feature = "server")]
            lines: current.lines(),
            unapproved,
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
    /// The one definition of what may send, wherever a project declares the
    /// place. Only an approval reaches a real one. Where no key is trusted, a
    /// test double can be reached without.
    fn of(
        approval: &Result<Vec<String>, Diagnostic>,
        trust: Option<&Trust>,
        d: &Destination,
    ) -> Self {
        match approval {
            Ok(_) => Self::Send,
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
    /// Statements about the provider that no recording shows.
    claims: Vec<String>,
    /// The place of the recordings, if the contract names another one.
    elsewhere: Option<String>,
    /// Recordings that are newer than the seal. Nothing is wrong with them and
    /// nobody has to act, so only the JSON of a check has them.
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
    /// The trusted approvers of every other form.
    pub approved: Vec<String>,
    /// What a review shows of those forms.
    #[cfg(feature = "server")]
    pub lines: Vec<String>,
    /// Why no approval of those forms holds, where this environment asks for one.
    unapproved: Option<Diagnostic>,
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
        match self.closed().find_map(|s| s.why.as_ref()) {
            Some(why) => Err(Diagnostic::project(&why.code, why.message.clone())),
            None => self.granted(),
        }
    }

    /// The same without the services outside.
    pub fn granted(&self) -> Result<(), Diagnostic> {
        match &self.unapproved {
            Some(why) => Err(Diagnostic::project(&why.code, why.message.clone())),
            None => Ok(()),
        }
    }

    fn closed(&self) -> impl Iterator<Item = &Standing> {
        self.standings.values().filter(|s| s.may == May::Nothing)
    }

    /// Whether an operator only has to sign: no contract differs from its seal.
    pub fn signable(&self) -> bool {
        let moved = |why: &Diagnostic| ["U011", "U021", "U023"].contains(&&*why.code);
        self.unapproved.as_ref().is_none_or(moved)
            && self
            .closed()
            .all(|s| !s.sealed || s.why.as_ref().is_some_and(moved))
    }

    /// What a reader has to know beside the result.
    pub fn notes(&self) -> Vec<Shown> {
        let mut notes: Vec<Message> = Vec::new();
        for (name, standing) in &self.standings {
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
        if !self.approved.is_empty() {
            notes.push(Message::from(format!("Approved · the other forms · {}", self.approved.join(", "))));
        }
        notes.extend(self.unapproved.iter().map(|why| why.message.clone()));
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
        let all: serde_json::Map<_, _> = self.standings.iter().map(one).collect();
        if !all.is_empty() {
            info["contracts"] = all.into();
        }
        if let Some(why) = &self.unapproved {
            info["forms"] = json!({"why": {"code": why.code, "message": why.message}});
        } else if !self.approved.is_empty() {
            info["forms"] = json!({"approved_by": self.approved});
        }
        if !self.standings.is_empty() || info.get("forms").is_some() {
            info["trust"] = json!(self.trust);
        }
    }
}

/// Whether this environment lets a project go out, for a command whose program was not
/// read together with its contracts, such as one in Gleam.
pub fn permitted(root: &Path) -> Result<(), Diagnostic> {
    let trust = Trust::here(root)?;
    let forms = Forms::read(root)?;
    let current = approve::Approval::here(root, &forms)?;
    match approve::judge(root, &current, trust.as_ref())? {
        Some(Err(why)) => Err(why),
        _ => Ok(()),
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

/// The file of a form by its whole name.
fn written(whole: &str) -> String {
    format!("{DIR}/{whole}.{FORM}")
}

/// The file of the types beside a form.
fn beside_form(whole: &str) -> String {
    format!("{DIR}/{whole}.{TYPES}")
}

/// What runs, file by file. A contract counts by the client that the Kit makes
/// from it, so a claim that a recording proves changes nothing here.
fn program(
    manifest: &str,
    forms: &Forms,
    files: &BTreeMap<String, String>,
    destinations: &BTreeMap<String, Destination>,
) -> BTreeMap<String, String> {
    let digest = crate::runtime::shape_id;
    let mut program = files.clone();
    program.insert(MANIFEST.into(), digest(manifest));
    // A form is no text, so a reader and the digest have its listing.
    let form = |(name, sheet): (&str, &Sheet)| (written(name), digest(&sheet.listing()));
    program.extend(forms.iter().map(form));
    program.extend(forms.types().map(|(name, text)| (beside_form(name), digest(text))));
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
    parts: &Parts,
    seal: &Seal,
    samples: &[evidence::Sample],
    program: Option<&BTreeMap<String, String>>,
) -> Result<Result<Vec<String>, Diagnostic>, Diagnostic> {
    let file = place(name, SEAL);
    let Some(trust) = trust else {
        return Ok(Err(trust::nobody(format!(
            "{file} · This environment trusts no key. An operator reviews and signs where one is trusted."
        ))));
    };
    if let Some(unsigned) = unsigned(trust, name, samples)? {
        return Ok(Err(trust::unrecorded(format!("{unsigned} An operator records it."))));
    }
    let message = trust.approval(&seal.digest, &seal.program_digest());
    let (by, lacks) = trust.approvers(&file, &message, &parts.approved)?;
    if by.len() < trust.approvals {
        return Ok(Err(trust::nobody(format!(
            "{file} · {} of {} approvals. {lacks}{}",
            by.len(),
            trust.approvals,
            again(name)
        ))));
    }
    let moved = program.map(|now| seal.moved(now)).unwrap_or_default();
    if !moved.is_empty() {
        let moved: Vec<_> = moved
            .into_iter()
            .map(|(file, how)| {
                (file, problem("U021", 0, how, format!("since the approval of {name}. {}", again(name))))
            })
            .collect();
        return Ok(Err(refusal(moved)));
    }
    Ok(Ok(by))
}

/// The first recording that no trusted recorder signed for this contract, and what is
/// wrong with it.
fn unsigned(
    trust: &Trust,
    name: &str,
    samples: &[evidence::Sample],
) -> Result<Option<String>, Diagnostic> {
    let recorded: Vec<_> = samples.iter().filter(|sample| sample.recorded).collect();
    let text = |sample: &&evidence::Sample| trust.recording(name, &sample.mark);
    let texts: Vec<_> = recorded.iter().map(text).collect();
    let signed: Vec<_> = recorded
        .iter()
        .zip(&texts)
        .map(|(sample, text)| match &sample.signed {
            Some((by, signature)) => (by.as_str(), text.as_str(), &signature[..]),
            None => ("", text.as_str(), &[][..]),
        })
        .collect();
    let held = trust.verify(Role::Recorder, &signed)?;
    let bad = recorded.iter().zip(held).find(|(_, held)| *held != BOTH);
    Ok(bad.map(|(sample, held)| {
        let file = format!("samples/{name}.toml");
        let own = sig(&file, &sample.name);
        let more = match (&sample.signed, half(held)) {
            (Some((_, signature)), _) if signature.is_empty() => format!(" There is no {own}."),
            (_, Some(half)) => format!(" In {own}, {half}"),
            _ => String::new(),
        };
        format!(
            "{file} · {} · No trusted recorder signed this recording for this contract.{more}",
            sample.name
        )
    }))
}

/// Who goes on where an approval is missing, and the command.
fn again(name: &str) -> String {
    format!("An operator reviews the program and signs with aivk contract seal {name} --key FILE.")
}

/// The seal of a destination, or why there is none.
fn approved(name: &str, parts: &Parts) -> Result<Seal, Diagnostic> {
    let file = place(name, SEAL);
    let Some(text) = &parts.seal else {
        return Err(trust::nobody(format!(
            "{file} · Nobody has approved what {name} may send. {}",
            again(name)
        )));
    };
    Seal::read(name, text).ok_or_else(|| {
        Diagnostic::project(
            "U000",
            format!(
                "{file} · This is no seal that this Kit writes. Take it back from git, or an operator seals it again."
            ),
        )
    })
}

/// Take away what an earlier build of this project left, when a build is refused
/// for what the program may send. A project with a service outside loses it for
/// every refusal. Any other keeps its file when it only does not compile.
pub fn withdraw(root: &Path, why: &Diagnostic) {
    if !why.code.starts_with('U') && !root.join(DIR).join(OUTBOUND).is_dir() {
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

/// Every file of the program with the digest that a seal in contracts/ covers, and the
/// destination of that seal. A signature is of these texts, so another one needs another
/// approval.
pub fn signed_files(root: &Path) -> Result<BTreeMap<(String, String), String>, Diagnostic> {
    let mut files = BTreeMap::new();
    for (name, parts) in load(root, &manifest(root)?)? {
        let seal = parts.seal.and_then(|text| Seal::read(&name, &text));
        let program = seal.into_iter().flat_map(|seal| seal.program);
        files.extend(program.map(|file| (file, name.clone())));
    }
    Ok(files)
}

/// The files of one destination that a command names.
fn named(root: &Path, name: &str) -> Result<Parts, Diagnostic> {
    load(root, &manifest(root)?)?.remove(name).ok_or_else(|| {
        Diagnostic::project(
            "U013",
            "No contract of that name. Name a destination of contracts/, as gateway.",
        )
    })
}

/// What a destination needs an approval for, and its samples.
struct Basis {
    lowered: Lowered,
    /// What aiv.toml and the queue let call it.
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
        Self::read(&Contracts::read(root, manifest(root)?)?, name, parts, true)
    }

    /// The state of one that can build, by its files and by its recordings.
    fn of(all: &Contracts, name: &str, parts: &Parts) -> Result<Self, Diagnostic> {
        let basis = Self::read(all, name, parts, false)?;
        match basis.faults.is_empty() {
            true => Ok(basis),
            false => Err(report(&basis.faults)),
        }
    }

    fn read(all: &Contracts, name: &str, parts: &Parts, open: bool) -> Result<Self, Diagnostic> {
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
        let project = seal::users(name, &all.forms);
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
    let all = Contracts::read(root, manifest.clone())?;
    for (name, parts) in &all.parts {
        let lowered = draft(name, parts)?;
        destinations.insert(name.clone(), lowered.destination);
    }
    let digests = program(&manifest, &all.forms, &files, &destinations);
    let forms = all.forms.iter();
    let forms = forms.map(|(name, sheet)| (written(name), sheet.listing()));
    let types = all.forms.types();
    let types = types.map(|(name, text)| (beside_form(name), text.to_owned()));
    let own = sources.into_iter();
    let own = own.map(|(name, text)| (crate::project::file(&name), text));
    let infra = infra.into_iter();
    let infra = infra.map(|(name, text)| (format!("infra/{name}"), text));
    let texts = own
        .chain(infra)
        .chain(forms)
        .chain(types)
        .chain([(MANIFEST.into(), manifest)]);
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
    if let Some(old) = old.as_ref().filter(|old| old.digest == new.digest) {
        new.program = old.program.clone();
    }
    let show = |new: &Seal, program: Option<&Program>, old: Option<&Seal>, kept: Option<&Kept>| {
        let now = review::Now {
            name,
            said: &basis.said,
            seal: new,
            destination: &basis.lowered.destination,
            samples: &basis.samples,
            program,
        };
        review::review(&now, old, kept)
    };
    let Some(key) = key else {
        held.seal(&file, &new.text())?;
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
    if let Some(unsigned) = unsigned(&trust, name, &basis.samples)? {
        return Err(trust::unrecorded(format!("{unsigned} Nothing was signed.")));
    }
    let program = current(root)?;
    new.program = program.digests.clone();
    let holder = Key::read(root, key)?;
    let message = trust.approval(&new.digest, &new.program_digest());
    let statement = crate::runtime::shape_id(&message);
    // What this key signed last lies beside it, where no author can write.
    let kept = Kept::at(trust.memory(key, name));
    match expect {
        Some(expect) if expect == statement => {}
        Some(_) => {
            return Err(trust::moved(
                "This is not what you reviewed. Nothing was signed. Review it again.",
            ));
        }
        None => {
            trust.admit(Role::Approver, &holder)?;
            let last = kept.seal().and_then(|(text, by)| Some((Seal::read(name, &text)?, by)));
            let last = match last {
                Some((last, by)) => {
                    let text = trust.approval(&last.digest, &last.program_digest());
                    let own = trust.verify(Role::Approver, &[(&holder.name, &text, &by)])?;
                    (own == [BOTH]).then_some(last)
                }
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
    let old = parts.approved.get(&holder.name).map_or(&[][..], |own| own);
    let signature = trust.sign(Role::Approver, &holder, &message, old)?;
    kept.keep(&new.text(), &signature, &program)?;
    // The others signed the text that lies there. With other code this is another text.
    held.seal(&file, &new.text())?;
    held.put(&sig(&file, &holder.name), signature)?;
    say(format!("Signed {file} · {}", trust.approver(&holder.name)));
    Ok(())
}

/// The closed list of what an approval is about.
const COVERS: &str = "Decide from this text and from the files that it tells you to open. An approval covers this contract with its samples, aiv.toml, every other form in contracts/, src/ and infra/. It does not cover the Kit, OTP, a credential, the database, or how long it holds: an older approval stays valid.";

/// What the Kit writes about a destination that somebody has filled.
pub fn create(
    root: &Path,
    kind: &str,
    name: Option<&str>,
    inputs: &[String],
    key: Option<&Path>,
    expect: Option<&str>,
) -> Result<(), Diagnostic> {
    if expect.is_some() && (kind != SEAL || key.is_none()) {
        return Err(Diagnostic::project(
            "U013",
            "--expect belongs to a review: aivk contract seal NAME --key FILE.",
        ));
    }
    if kind != "record" && !inputs.is_empty() {
        return Err(Diagnostic::project(
            "U013",
            "Only aivk contract record takes --input.",
        ));
    }
    // `aivk contract seal` alone is about every form but those of the services
    // outside. A folder with a project in the place of the name is that project.
    let elsewhere = name.map(Path::new).filter(|path| {
        path.join(MANIFEST).is_file() && !root.join(place(&path.to_string_lossy(), FORM)).is_file()
    });
    if kind == SEAL && (name.is_none() || elsewhere.is_some()) {
        return approve::seal(elsewhere.unwrap_or(root), key, expect);
    }
    let Some(name) = name else {
        return Err(Diagnostic::project("U013", format!("Name what aivk contract {kind} is about. {USES}")));
    };
    match (kind, key) {
        ("key", Some(file)) => return trust::generate(name, file),
        ("key", None) => {
            return Err(Diagnostic::project(
                "U013",
                "Name the new private file, as aivk contract key alice --key /secure/alice.key.",
            ));
        }
        (SEAL | "record", _) | (_, None) => {}
        _ => {
            return Err(Diagnostic::project(
                "U013",
                "Only key, seal and record take --key.",
            ));
        }
    }
    match kind {
        SEAL => return seal(root, name, key, expect),
        "record" => return record::record(root, name, inputs, key),
        "fill" => return fill::fill(root, name, None),
        "show" => return reply::show(root, name),
        _ => {}
    }
    Err(Diagnostic::project("U013", USES))
}

const USES: &str = "Write aivk contract seal NAME for a service outside, seal alone for every other form, record NAME.CALL.SAMPLE, show NAME.CALL.SAMPLE, fill NAME or key HOLDER. aivk form outbound/NAME lists and fills a destination with its calls.";

/// A form of a service with some of its values given, for the tests.
#[cfg(test)]
fn given(values: &[(&str, &str)]) -> Sheet {
    let mut sheet = Sheet::default();
    for (name, value) in values {
        assert!(sheet.set(name, value).is_ok(), "{name}={value}");
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the Kit writes for the form below, without the names that keep two inputs
    /// apart. No person writes it.
    const PAYMENTS: &str = r#"entry = "main"
[modules.main]
exports = ["main"]
[outbound.gateway]
host = "localhost"
port = 8443
timeout_ms = 3000
max_bytes = 16384
secret_env = "GATEWAY_KEY"
test_loopback = true
body = "form"
fixed = { gateway-version = "2026-11-01" }
keep = ["request-id"]
error = "ApiError"
[outbound.gateway.types]
Status = ["succeeded", "failed"]
Charge = ["id:String", "status:Status", "amount:Int", "currency:String", "order:String@metadata.order"]
Page = ["charges:List(Charge)@data"]
ApiError = ["kind:String@error.type", "code:String?@error.code"]
[outbound.gateway.calls.charge]
method = "POST"
path = "/v1/charges"
headers = { idempotency-key = "key" }
inputs = ["key:String", "amount:Int", "currency:String", "order:String@metadata.order", "delivery:String@metadata.delivery"]
reply = "Charge"
refuse = [400, 402]
[outbound.gateway.calls.search]
method = "GET"
path = "/v1/charges?delivery={delivery}"
inputs = ["delivery:String"]
reply = "Page"
"#;
    const FORMS: &[u8] = include_bytes!("../tests/contracts/outbound/gateway.aivf");
    const DATA: &str = include_str!("../tests/contracts/outbound/gateway.aivl");

    fn sheet() -> Sheet {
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
    fn a_form_and_its_types_make_one_destination() {
        let manifest = aiv_transition::manifest(PAYMENTS).unwrap();
        let old = &manifest.outbound["gateway"];
        // The queue takes the number that the form approves.
        let five = lowered(&[("charge.sequence", "5")], "", "");
        let five = five.ok().expect("accepted");
        assert_eq!(
            (five.calls["charge"].sequence, five.calls["search"].sequence),
            (5, 1)
        );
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
        let mut open = Sheet::default();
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
        assert!(why.contains("\nFill it with aivk form outbound/gateway "), "{why}");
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
            ("", name) => name.to_owned(),
            ("call", name) => format!("charge.{name}"),
            (_, "place") => "Charge.order".into(),
            (_, "text") => "Status.Failed".into(),
            (_, name) => format!("Status.{name}"),
        };
        for (kind, fields) in [("", KIND.fields), ("call", KIND.part.fields), ("type", KIND.places)] {
            for field in fields {
                // One call for one decision is the least that there is.
                let least = (field.name, field.start) == ("sequence", "1");
                assert!(
                    !field.sealed || field.start == "?" || least,
                    "{}",
                    field.name
                );
                assert!(field.details.len() > 20, "{}", field.name);
                let name = named(kind, field.name);
                assert_eq!(KIND.about(&name).unwrap().name, field.name);
                let example = KIND.judge(&name, field.example);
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
            ("charge.sequence", "0"),
            ("charge.sequence", "1001"),
            ("charge.sequence", "none"),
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
            // A value that the field takes by itself does not fit something else.
            let code = if KIND.judge(name, value).is_ok() { "U018" } else { "U003" };
            let why = refused(name, value, code, name);
            let pasted = ["synthetic", "https", "AIV_DATABASE_URL"];
            assert!(!pasted.iter().any(|value| why.contains(value)), "{why}");
        }
        // The other half of a pair is named, if somebody gave this one.
        refused("host", "pay.example.test", "U018", "test_loopback");
        refused("error", "none", "U018", "error");
        // Nothing in a form is without a meaning.
        let why = refused("Charge.gone", "a.b", "U002", "Charge.gone");
        assert!(
            why.contains("Charge has id, status, amount")
                && why.contains("aivk contract fill gateway drops it."),
            "{why}"
        );
        // A type that nobody has declared yet is no mistake.
        refused("charge.reply", "Later", "U014", "charge.reply");
        refused("Later.id", "a.b", "U014", "Later.id");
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
                Sheet::default().set(name, "a").err().unwrap().code,
                "U002"
            );
        }
    }

    /// No value has a blank at an end, is empty or a hole, or holds a byte that a
    /// terminal or a header could read as something else. Every field, every place.
    #[test]
    fn every_field_refuses_what_nobody_can_see() {
        let named = |fields: &[form::Field], owner: &str| -> Vec<String> {
            let fields = fields.iter();
            fields.map(|f| format!("{owner}{}", f.name)).collect()
        };
        let types = ["Charge.order", "Status.Failed", "Status.by"].map(str::to_owned);
        let names = [
            named(KIND.fields, ""),
            named(KIND.part.fields, "charge."),
            types.to_vec(),
        ].concat();
        for name in names {
            let good = KIND.about(&name).unwrap().example;
            assert!(KIND.judge(&name, good).is_ok(), "{name}={good}");
            for bad in [
                "".into(),
                "?".into(),
                format!(" {good}"),
                format!("{good} "),
            ] {
                assert!(KIND.judge(&name, &bad).is_err(), "{name}={bad:?}");
            }
            for odd in [
                '\u{e9}', '\u{a0}', '\u{2028}', '\t', '\n', '\0', '\u{1b}', '\u{7f}',
            ] {
                for at in 0..=good.len() {
                    let mut bad = good.to_owned();
                    bad.insert(at, odd);
                    assert!(KIND.judge(&name, &bad).is_err(), "{name}={bad:?}");
                }
            }
        }
    }

    /// The compiler says what it says of a module, and the rest is a limit of the
    /// host, in the words of the book.
    #[test]
    fn types_hold_data_and_nothing_else() {
        let (id, order) = ("id String", "order Order");
        let status = "Status = Succeeded | Failed";
        for (from, to, line, code, field) in [
            // Code, constants, aliases, parameters and secrets have no place here.
            (status, "pub const x = 1", 4, "P007", ""),
            (status, "f = 1", 4, "U004", ""),
            (status, "Status = String", 4, "P003", ""),
            (
                status,
                "pub type Status { Succeeded Failed }",
                4,
                "P007",
                "",
            ),
            (status, "import domain", 4, "P007", ""),
            (status, "Page = Failed", 6, "T001", ""),
            (id, "id String, id Int", 5, "T001", ""),
            (id, "id domain.Id", 5, "T001", ""),
            // References resolve and each declaration is one.
            ("status Status", "status Missing", 5, "T001", "Missing"),
            // The limits of the host.
            (status, "Status(a) = Status(a a)", 4, "U004", "Status"),
            (id, "id Float", 5, "U004", "Charge.id"),
            (id, "id Result(String, Int)", 5, "U004", "Charge.id"),
            (id, "id #(String, Int)", 5, "U004", "Charge.id"),
            (id, "by String", 5, "U004", "Charge"),
            ("Page(charges List(Charge))", "List = A", 6, "U004", "List"),
            (id, "String", 5, "P009", ""),
            (
                "Succeeded | Failed",
                "A(String) | B(String)",
                4,
                "U004",
                "Status",
            ),
            (
                "status Status",
                "status ChargeInput",
                5,
                "U004",
                "Charge.status",
            ),
            (id, "id Order", 5, "U004", "Charge.id"),
            ("List(Charge)", "List(Page)", 6, "U004", "Page"),
            (
                "SearchInput(delivery Ticket)",
                "SearchInput(delivery List(Ticket))",
                10,
                "U004",
                "SearchInput.delivery",
            ),
            ("Order(String)", "Order(Charge)", 2, "U004", "Order"),
            // Two inputs of one plain type could change places unseen.
            (order, "order String", 9, "U008", "ChargeInput.order"),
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
        let spare = format!("{status}\nSpare(String)");
        said(
            lowered(&[], status, &spare),
            "U001",
            &format!("{TYPES}:5"),
            "Spare",
        );
        let why = said(
            lowered(&[], order, "order String"),
            "U008",
            &format!("{TYPES}:9"),
            "ChargeInput.order",
        );
        assert!(why.contains("Order(String)"), "{why}");
        // An input that is no String travels in the body.
        let ticket = lowered(&[], "Ticket(String)", "Ticket(Int)");
        let why = said(ticket, "U018", FORM, "ChargeInput.key");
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
        let status = "Status = Succeeded | Failed";
        let datum = "Status = Paid(at Int) | Gone | Other(String)";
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
            said(read(&[(own, value)]), "U018", FORM, own);
        }
    }

    /// Texts are converted where they come in. A refusal holds also for one that
    /// somebody forgets there: each problem is one line of plain characters. Another code
    /// begins its line, and no text from outside can.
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
             \"b\\nc\" · line 2 · host · Plain.\nU004 · \"b\\nc\" · port · Plain."
        );
    }

    /// The program is built from the bytes that were judged, whatever lies in
    /// the project a moment later. Nothing is read twice.
    #[test]
    fn a_file_that_changes_after_it_was_read_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["src", "contracts/outbound", "contracts/queue"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let example = Path::new("../../examples/gateway");
        fs::create_dir(root.join("contracts/modules")).unwrap();
        for file in [
            "aiv.toml",
            "contracts/modules/adapter.aivf",
            "contracts/modules/domain.aivf",
            "contracts/modules/payment.aivf",
            "contracts/queue/payment.aivf",
            "src/adapter.aivl",
            "src/domain.aivl",
            "src/payment.aivl",
        ] {
            fs::copy(example.join(file), root.join(file)).unwrap();
        }
        let form = root.join(place("gateway", FORM));
        fs::write(&form, FORMS).unwrap();
        fs::write(root.join(place("gateway", TYPES)), DATA).unwrap();
        create(root, SEAL, Some("gateway"), &[], None, None).ok().unwrap();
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
        fs::write(root.join(MANIFEST), "# nothing").unwrap();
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
        // No command hands it over, also where nobody asks for a signature.
        assert_eq!(app.contracts.granted().unwrap_err().code, "U022");
        assert!(app.contracts.release().is_err() && !app.contracts.signable());
    }

    /// A copy without the signatures would be a project that nobody approved.
    #[test]
    fn a_copy_of_the_contracts_has_their_signatures() {
        let (dir, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = dir.path();
        for folder in ["contracts/outbound", "samples"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let signatures = ["contracts/outbound/gateway.alice.sig", "samples/gateway.charge.paid.sig"];
        for file in signatures {
            fs::write(root.join(file), file).unwrap();
        }
        fs::write(root.join(place("gateway", FORM)), FORMS).unwrap();
        fs::write(root.join(place("gateway", TYPES)), DATA).unwrap();
        let read = |root: &Path| Contracts::read(root, "entry = \"main\"\n".into()).ok().unwrap();
        let contracts = read(root);
        let parts = &contracts.parts["gateway"];
        let found = [&parts.approved["alice"], &parts.recorded["charge.paid"]];
        assert_eq!(found, signatures.map(str::as_bytes));
        contracts.write(copy.path()).ok().unwrap();
        assert!(read(copy.path()) == contracts);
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
        assert!(May::of(&nobody(), None, &d) == May::Nothing);
        d.test_loopback = true;
        assert!(May::of(&nobody(), None, &d) == May::Rehearse);
        assert!(May::of(&Ok(vec![]), None, &d) == May::Send);
    }
}
