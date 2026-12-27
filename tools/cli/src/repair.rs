//! Preview prechecked repairs for a failing project and apply exactly one.
//! Edits come from checker evidence, never from message text. The Kit applies
//! each one in memory and checks the project again before giving it an identifier.
//! A repair spells a name in one source file. The manifest
//! belongs to the operator, so a missing approval is named and never written.
//! Comparisons, connectives, negations and literals stay with the author.
use crate::{
    Diagnostic, EXT, MANIFEST, compose,
    holes::Hole,
    operation::Sources,
    project::{self, Corrections},
    runtime, samples, teach,
};
use aiv_core::{
    parse::{Token, lexer::make_equation_tokenizer},
    type_::{
        error::{Error, UnknownTypeHint},
        printer::{Names, Printer},
    },
};
use aiv_transition::{form, show};
use serde_json::{Value, json};
use src_span::SrcSpan;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
    sync::Arc,
    thread,
    time::Duration,
};
use toml::de::{DeTable, DeValue};

// shortcut: names are tried one by one. Batch them if a check stops taking milliseconds.
const MAX_OPTIONS: usize = 128;
const MAX_NAMES: usize = 8;
const LOCK_SECONDS: u64 = 5;
const STAGED: &str = "aivk-repair.tmp";

/// One replacement in a module. No edit can name the manifest.
#[derive(Clone, Debug)]
pub struct Edit {
    pub module: String,
    pub start: usize,
    pub from: String,
    pub to: String,
    /// What the build says about it, if the Kit knows.
    pub why: Option<Why>,
}

/// The reason of a correction. Two of one kind can name different values in their text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Why {
    pub kind: Arc<str>,
    pub text: Arc<str>,
}

impl Why {
    /// The place in the Kit that writes a correction is its kind.
    #[track_caller]
    pub(crate) fn new(text: &str) -> Self {
        let kind = std::panic::Location::caller().to_string();
        Self { kind: kind.into(), text: text.into() }
    }

    /// A reason that several places in the Kit share.
    pub(crate) fn fixed(text: &'static str) -> Self {
        Self { kind: text.into(), text: text.into() }
    }

    /// What a refusal says, for a correction without a reason of its own.
    pub(crate) fn of(error: &Diagnostic) -> Self {
        let text = error.message.lines().next().unwrap_or_default();
        Self { kind: error.code.as_str().into(), text: text.into() }
    }
}

impl Edit {
    pub fn file(&self) -> String {
        format!("src/{}.{EXT}", self.module)
    }

    pub fn json(&self) -> Value {
        json!({"file":self.file(), "start":self.start, "from":self.from, "to":self.to})
    }

    pub fn apply(&self, text: &mut String) {
        text.replace_range(self.start..self.start + self.from.len(), &self.to);
    }
}

/// `aivk check` reports one message. Keep the evidence behind it and its other type errors.
#[derive(Debug)]
pub struct Cause {
    pub evidence: Option<Evidence>,
    /// The expression whose type does not fit. The report can start before it.
    pub span: Option<SrcSpan>,
    pub others: Vec<Diagnostic>,
}

/// What the checker knew at a failing location.
#[derive(Debug)]
pub enum Evidence {
    Contract(Value),
    /// One manifest entry. Without a contract it is missing and needs approval.
    Manifest {
        path: Vec<String>,
        contract: Option<Value>,
    },
    Unknown(Unknown),
    /// A refused spelling. Each option rewrites every use of its kind in the module.
    Edits {
        contract: Value,
        options: Vec<(String, Vec<Edit>)>,
        known: Known,
    },
    Holes(Vec<Hole>),
    /// A row that can mean several programs. Only its author knows which one, so no repair
    /// writes any of them.
    Readings(Vec<Reading>),
    /// Every place where a missing closer can stand, or where one too many can go. The project
    /// check tries them, see `project::decided`. If one alone is right it is the correction.
    Places(Vec<Reading>),
}

/// How sure the Kit is that the only option is what the author meant. It accepts a program
/// with a correction that it knows, see `corrected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// Its author decides.
    No,
    /// Only a row that is right afterwards shows that the Kit read it well.
    Likely,
    /// It is the only correction, and it does not choose what the program does.
    Yes,
}

/// One program that a refused row can mean. The project check places it and prints its row
/// only if the Kit accepts it there.
#[derive(Clone, Debug)]
pub struct Reading {
    /// What its author wants, as in `For the value of n`.
    pub says: String,
    /// The ways to write it. The first edit of each one is in the refused row.
    pub edits: Vec<Vec<Edit>>,
    /// What else the author has to change, as `aivk check` says it.
    pub note: Option<String>,
    /// What to do if no row says it.
    pub otherwise: String,
    /// The row, if the project check has already accepted it.
    pub row: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Unknown {
    name: String,
    span: SrcSpan,
    kind: Kind,
    options: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Value,
    Type,
    /// A record field or an argument label. No module can provide it.
    Field,
    /// The name qualifies another one, as in `name.field`.
    Qualifier,
}

impl Evidence {
    /// Give every place of the corrected text the one that it has in the files.
    pub(crate) fn relocate(&mut self, corrections: &Corrections, module: &str) {
        match self {
            Self::Unknown(unknown) => {
                let start = corrections.place(module, unknown.span.start as usize) as u32;
                let end = start + (unknown.span.end - unknown.span.start);
                unknown.span = SrcSpan::new(start, end);
            }
            Self::Edits { options, .. } => {
                options
                    .iter_mut()
                    .for_each(|(_, edits)| corrections.edits(edits));
            }
            Self::Readings(readings) | Self::Places(readings) => {
                let edits = readings.iter_mut().flat_map(|reading| &mut reading.edits);
                edits.for_each(|edits| corrections.edits(edits));
            }
            Self::Contract(_) | Self::Manifest { .. } | Self::Holes(_) => {}
        }
    }
}

fn owned(path: &[&str]) -> Vec<String> {
    path.iter().map(ToString::to_string).collect()
}

impl Diagnostic {
    pub(crate) fn because(mut self, evidence: Evidence) -> Self {
        self.cause = Some(Box::new(Cause {
            evidence: Some(evidence),
            span: None,
            others: Vec::new(),
        }));
        self
    }

    /// The check goes on with this correction instead of refusing the program.
    pub(crate) fn known(self) -> Self {
        self.sure(Known::Yes)
    }

    /// The same, unless the corrected row is wrong too.
    pub(crate) fn likely(self) -> Self {
        self.sure(Known::Likely)
    }

    fn sure(mut self, sure: Known) -> Self {
        let evidence = self
            .cause
            .as_mut()
            .and_then(|cause| cause.evidence.as_mut());
        if let Some(Evidence::Edits { known, .. }) = evidence {
            *known = sure;
        }
        self
    }

    /// The Kit made up this name, and its author can want another one. So no message prints
    /// the row, and only `aivk repair` writes it.
    pub(crate) fn proposes(mut self, name: &str) -> Self {
        let evidence = self
            .cause
            .as_mut()
            .and_then(|cause| cause.evidence.as_mut());
        if let Some(Evidence::Edits { options, .. }) = evidence {
            options.iter_mut().for_each(|(own, _)| *own = name.into());
        }
        self
    }

    /// Without its other errors, for whoever only asks what the Kit would say.
    pub(crate) fn copy(&self) -> Self {
        let copy = Self::at(&self.code, &self.module, self.offset, self.message.clone());
        let mut copy = match known(self) {
            Some(Evidence::Contract(contract)) => copy.expects(contract.clone()),
            Some(Evidence::Unknown(unknown)) => copy.because(Evidence::Unknown(unknown.clone())),
            _ => copy,
        };
        if let (Some(cause), Some(own)) = (&mut copy.cause, &self.cause) {
            cause.span = own.span;
        }
        copy
    }

    /// Its author decides after all.
    pub(crate) fn unknown(self) -> Self {
        self.sure(Known::No)
    }

    /// The same refusal with the corrections of others like it.
    pub(crate) fn with_edits(mut self, edits: Vec<Edit>) -> Self {
        let evidence = self
            .cause
            .as_mut()
            .and_then(|cause| cause.evidence.as_mut());
        if let Some(Evidence::Edits { options, .. }) = evidence {
            *options = vec![(String::new(), edits)];
        }
        self
    }

    /// The build gives this reason for the correction, and the refusal keeps its own text.
    pub(crate) fn reasoned(mut self, why: &Why) -> Self {
        let cause = self.cause.as_mut();
        let evidence = cause.and_then(|cause| cause.evidence.as_mut());
        if let Some(Evidence::Edits { options, .. }) = evidence {
            let edits = options.iter_mut().flat_map(|(_, edits)| edits);
            edits.for_each(|edit| edit.why = Some(why.clone()));
        }
        self
    }

    pub(crate) fn how_known(&self) -> Known {
        match known(self) {
            Some(Evidence::Edits { known, .. }) => *known,
            _ => Known::No,
        }
    }

    pub(crate) fn is_known(&self) -> bool {
        self.how_known() != Known::No
    }

    pub fn expects(self, contract: Value) -> Self {
        self.because(Evidence::Contract(contract))
    }

    /// The commands that would let the program do what the Kit refuses here, with the
    /// real names. None if no form decides about it.
    pub fn allowing(&self) -> Option<String> {
        match known(self)? {
            Evidence::Manifest { path, contract: None } => command(path),
            _ => None,
        }
    }

    /// The checker needs this entry of a form. It is part of what somebody approves.
    pub fn unapproved(self, path: &[&str]) -> Self {
        self.because(Evidence::Manifest {
            path: owned(path),
            contract: None,
        })
    }

    /// The name exists behind this entry of a form. Its other type errors stay.
    pub fn importing(mut self, path: &[&str]) -> Self {
        let Some(cause) = &mut self.cause else {
            return self.unapproved(path);
        };
        cause.evidence = Some(Evidence::Manifest {
            path: owned(path),
            contract: None,
        });
        self
    }

    /// The manifest entry at `path` breaks this contract.
    pub fn declared(self, path: &[&str], contract: Value) -> Self {
        self.because(Evidence::Manifest {
            path: owned(path),
            contract: Some(contract),
        })
    }
}

/// The command that puts an entry into the form of a module. A path says the module, the
/// field and the entry, or the module alone if it has no form.
fn command(path: &[String]) -> Option<String> {
    let path: Vec<_> = path.iter().map(String::as_str).collect();
    match path[..] {
        ["modules", module, field, value] => {
            let given = form::argument(&format!("{field}+={value}"));
            Some(format!("aivk form modules/{module} {given}"))
        }
        ["modules", module, exports] => {
            Some(format!("aivk form modules/{module} exports={exports}"))
        }
        _ => None,
    }
}

/// `bare` lists the names that a source writes without their module.
pub fn evidence(
    error: &Error,
    names: &Names,
    bare: Option<&BTreeMap<String, String>>,
) -> Option<Evidence> {
    let bare = || bare.into_iter().flat_map(BTreeMap::keys).cloned();
    let unknown = |name: &str, span: &SrcSpan, kind, options| {
        Evidence::Unknown(Unknown {
            name: name.into(),
            span: *span,
            kind,
            options,
        })
    };
    let list = |names: &[_]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let print = |type_| Printer::new(names).print_type(type_);
    Some(match error {
        Error::CouldNotUnify {
            expected, given, ..
        } => {
            // One printer keeps the names of type variables apart.
            let mut printer = Printer::new(names);
            Evidence::Contract(json!({
                "type":printer.print_type(expected), "given":printer.print_type(given)
            }))
        }
        Error::InvalidTemplateSlot { decimal, given, .. } => {
            let wanted = if *decimal { "Int" } else { "String" };
            Evidence::Contract(json!({"type":wanted, "given":print(given)}))
        }
        Error::NotFn { type_, .. } => {
            Evidence::Contract(json!({"type":"a function", "given":print(type_)}))
        }
        Error::NotATuple { given, .. } => {
            Evidence::Contract(json!({"type":"a tuple", "given":print(given)}))
        }
        Error::OutOfBoundsTupleIndex { index, size, .. } => {
            Evidence::Contract(json!({"tuple_size":size, "given":index}))
        }
        Error::IncorrectArity {
            expected, given, ..
        }
        | Error::IncorrectTypeArity {
            expected, given, ..
        } => Evidence::Contract(json!({"arguments":expected, "given":given})),
        Error::IncorrectNumClausePatterns {
            expected, given, ..
        } => Evidence::Contract(json!({"patterns":expected, "given":given})),
        Error::ArgumentNameAlreadyUsed { name, .. }
        | Error::DuplicateVarInPattern { name, .. }
        | Error::DuplicateName { name, .. }
        | Error::DuplicateTypeName { name, .. }
        | Error::DuplicateArgument { label: name, .. }
        | Error::DuplicateField { label: name, .. } => Evidence::Contract(json!({"unique":name})),
        Error::InexhaustiveCaseExpression { missing, .. }
        | Error::InexhaustiveLetAssignment { missing, .. } => {
            Evidence::Contract(json!({"missing":list(missing)}))
        }
        Error::UnknownVariable {
            location,
            name,
            variables,
            ..
        } => unknown(
            name,
            location,
            Kind::Value,
            list(variables).into_iter().chain(bare()).collect(),
        ),
        Error::UnknownModule { location, name, .. } => {
            unknown(name, location, Kind::Qualifier, Vec::new())
        }
        Error::UnknownModuleValue {
            location,
            name,
            value_constructors,
            ..
        } => unknown(name, location, Kind::Value, list(value_constructors)),
        Error::UnknownModuleType {
            location,
            name,
            type_constructors,
            ..
        } => unknown(name, location, Kind::Type, list(type_constructors)),
        Error::PrivateValueUse {
            name, module_name, ..
        } if !module_name.starts_with("aiv/") => Evidence::Manifest {
            path: owned(&["modules", module_name, "exports", name]),
            contract: None,
        },
        Error::UnknownType {
            location,
            name,
            hint: UnknownTypeHint::AlternativeTypes(options),
            ..
        } => unknown(
            name,
            location,
            Kind::Type,
            list(options).into_iter().chain(bare()).collect(),
        ),
        Error::UnknownRecordField {
            location,
            label,
            fields,
            ..
        } => unknown(label, location, Kind::Field, list(fields)),
        Error::UnknownLabels {
            unknown: labels,
            valid,
            supplied,
        } if labels.len() == 1 => {
            let free: Vec<_> = valid
                .iter()
                .filter(|label| !supplied.contains(label))
                .cloned()
                .collect();
            unknown(&labels[0].0, &labels[0].1, Kind::Field, list(&free))
        }
        _ => return None,
    })
}

/// The module that a program uses and its contract does not import.
pub fn unknown_module(d: &Diagnostic) -> Option<&str> {
    match known(d)? {
        Evidence::Unknown(unknown) if unknown.kind == Kind::Qualifier => Some(&unknown.name),
        _ => None,
    }
}

/// The value that a program uses and nothing declares.
pub fn unknown_value(d: &Diagnostic) -> Option<&str> {
    match known(d)? {
        Evidence::Unknown(unknown) if unknown.kind == Kind::Value => Some(&unknown.name),
        _ => None,
    }
}

fn known(d: &Diagnostic) -> Option<&Evidence> {
    d.cause.as_ref()?.evidence.as_ref()
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// One slip while writing one word: a letter missing or extra inside it, or two
/// neighbours swapped. Everything else can be another name. `min` and `max` differ
/// by letters, `valid` and `invalid` by the start, `user` and `users` by the end
/// and `v1` and `v2` by a digit.
fn slip(name: &str, option: &str) -> bool {
    let words = |text: &str| -> Vec<Vec<char>> {
        text.split('_').map(|word| word.chars().collect()).collect()
    };
    let (from, to) = (words(name), words(option));
    let mut changed = from.iter().zip(&to).filter(|(a, b)| a != b);
    let (Some((a, b)), None) = (changed.next(), changed.next()) else {
        return false;
    };
    let same = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let (short_end, long_end) = (&short[same..], &long[same..]);
    let letters = |chars: &[char]| chars.iter().all(|c| c.is_alphabetic());
    from.len() == to.len()
        && same > 0
        && a.len() > 2
        && match long.len() - short.len() {
            0 => {
                long_end.len() > 1
                    && letters(&long_end[..2])
                    && long_end[0] == short_end[1]
                    && long_end[1] == short_end[0]
                    && long_end[2..] == short_end[2..]
            }
            1 => !short_end.is_empty() && letters(&long_end[..1]) && long_end[1..] == *short_end,
            _ => false,
        }
}

/// Letters outside the common start and end. Orders candidates, never accepts one.
fn apart(name: &str, option: &str) -> usize {
    let (a, b) = (name.as_bytes(), option.as_bytes());
    let short = a.len().min(b.len());
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let end = a.iter().rev().zip(b.iter().rev());
    let end = end.take_while(|(a, b)| a == b).count().min(short - start);
    a.len() + b.len() - 2 * (start + end)
}

#[derive(Clone)]
struct Project {
    config: String,
    sources: Sources,
    /// Read names here. A file can hold a sign that only the Kit's correction makes readable.
    done: Corrections,
    beside: project::Beside,
    base: String,
}

impl Project {
    fn load(root: &Path) -> Result<Self, Diagnostic> {
        let (config, sources, beside, base) = compose::read(root, false)?;
        Ok(Self {
            done: project::corrections(&config, &sources),
            config,
            sources,
            beside,
            base,
        })
    }

    /// Every failure `aivk check` can see. It stops at the first failing module.
    /// No edit of a source changes what the recorded replies show, so that
    /// refusal is listed beside any other and not held against a repair.
    fn failures(&self) -> Vec<Diagnostic> {
        let checked = project::check_config(&self.config, &mut self.sources.clone(), &self.beside);
        let Err(mut first) = checked else {
            return Vec::new();
        };
        let mut rest = first
            .cause
            .as_mut()
            .map_or_else(Vec::new, |cause| std::mem::take(&mut cause.others));
        rest.insert(0, first);
        if !rest.iter().any(|d| d.code == "N104")
            && let Some(declared) = project::destinations(&self.config)
            && let Err(refusal) = samples::check(&self.beside.samples, &declared)
        {
            rest.push(refusal);
        }
        rest
    }

    fn edited(&self, edits: &[Edit]) -> Self {
        let mut next = self.clone();
        for edit in edits {
            edit.apply(
                next.sources
                    .get_mut(&edit.module)
                    .expect("diagnosed module"),
            );
        }
        next
    }

    /// The same project if the operator approved one more entry. Never written.
    fn approving(&self, path: &[String]) -> Option<Self> {
        let [modules, module, list, value] = path else {
            return None;
        };
        let mut config: toml::Table = self.config.parse().ok()?;
        config
            .get_mut(modules)?
            .get_mut(module)?
            .as_table_mut()?
            .entry(list)
            .or_insert_with(|| toml::Value::Array(Vec::new()))
            .as_array_mut()?
            .push(value.as_str().into());
        Some(Self {
            config: config.to_string(),
            ..self.clone()
        })
    }

    /// File, line and column. A project failure points at its manifest entry, when known.
    fn locate(&self, d: &Diagnostic) -> Option<(String, usize, usize)> {
        let (file, text, at) = match (self.sources.get(&d.module), known(d)) {
            (Some(source), _) => (
                format!("src/{}.{}", d.module, crate::EXT),
                source,
                d.offset as usize,
            ),
            // A form has no lines. The file is what a reader needs.
            (None, Some(Evidence::Manifest { path, .. })) if path[0] == "modules" => {
                return Some((format!("contracts/modules/{}.aivf", path[1]), 0, 0));
            }
            (None, Some(Evidence::Manifest { path, .. })) => {
                (MANIFEST.into(), &self.config, entry(&self.config, path)?)
            }
            _ if d.code == "A000" => (MANIFEST.into(), &self.config, d.offset as usize),
            _ => return None,
        };
        let (line, column) = crate::position(text, at);
        Some((file, line, column))
    }

    fn place(&self, d: &Diagnostic) -> String {
        match self.locate(d) {
            Some((file, 0, _)) => format!("{} {file}", d.code),
            Some((file, line, column)) => format!("{} {file}:{line}:{column}", d.code),
            None => d.code.clone(),
        }
    }

    fn modules(&self) -> BTreeMap<String, crate::Policy> {
        aiv_transition::manifest(&self.config).map_or_else(|_| BTreeMap::new(), |m| m.modules)
    }

    /// Imports that `module` lacks, as manifest entries.
    fn imports(&self, module: &str, accept: impl Fn(&str) -> bool) -> Vec<Vec<String>> {
        let modules = self.modules();
        let Some(policy) = modules.get(module) else {
            return Vec::new();
        };
        let kit = project::library().map(|(name, _)| name);
        kit.chain(modules.keys().map(String::as_str))
            .filter(|path| *path != module && !policy.imports.contains(*path) && accept(path))
            .map(|path| owned(&["modules", module, "imports", path]))
            .collect()
    }

    /// A place that already uses this word, outside the failures that do not know it.
    fn used(&self, name: &str, before: &[Diagnostic]) -> Option<String> {
        let modules = self.modules();
        let listed = modules.iter().find_map(|(module, policy)| {
            if word(last(module)) == word(name) {
                return Some(format!("the form modules/{module}"));
            }
            let exported = policy.exports.iter().any(|e| word(e) == word(name));
            exported.then(|| format!("exports of the form modules/{module}"))
        });
        if listed.is_some() {
            return listed;
        }
        self.done.text.iter().find_map(|(module, source)| {
            let place = |at: u32| self.done.place(module, at as usize) as u32;
            let unknown = |at: u32| {
                before.iter().any(|d| {
                    let spans = |u: &Unknown| {
                        u.name == name && (u.span.start..u.span.end).contains(&place(at))
                    };
                    d.module == *module
                        && matches!(known(d), Some(Evidence::Unknown(u)) if spans(u))
                })
            };
            let at = mentions(source, name).find(|at| !unknown(*at))?;
            let (line, column) = self.done.position(&self.sources, module, at as usize);
            Some(format!("src/{module}.{}:{line}:{column}", crate::EXT))
        })
    }

    /// Lowercase names in one module, enough to cover every local binding, and its imports.
    fn names(&self, module: &str) -> BTreeSet<String> {
        let tokens = self.done.text.get(module).into_iter().flat_map(|source| {
            let tokens = make_equation_tokenizer(source).map_while(Result::ok);
            tokens.filter_map(|(_, token, _)| match token {
                Token::Name { name } => Some(name.to_string()),
                _ => None,
            })
        });
        let modules = self.modules();
        let imports = modules.get(module).into_iter().flat_map(|p| &p.imports);
        tokens
            .chain(imports.map(|path| last(path).to_owned()))
            .collect()
    }
}

/// `IsSent` and `is_sent` are one word.
fn word(name: &str) -> String {
    name.replace('_', "").to_lowercase()
}

/// Offsets of a word in code, in any case. Text and comments do not count.
fn mentions<'a>(source: &'a str, name: &'a str) -> impl Iterator<Item = u32> + 'a {
    // The lexer stays at a sign that it cannot read.
    let tokens = make_equation_tokenizer(source).map_while(Result::ok);
    tokens.filter_map(move |token| match token {
        (at, Token::Name { name: found } | Token::UpName { name: found }, _)
            if word(&found) == word(name) =>
        {
            Some(at)
        }
        _ => None,
    })
}

/// Offset of the deepest part of a manifest path that exists.
fn entry(config: &str, path: &[String]) -> Option<usize> {
    let root = DeValue::Table(DeTable::parse(config).ok()?.into_inner());
    let (mut value, mut at) = (&root, None);
    for part in path {
        let (start, next) = match value {
            DeValue::Table(table) => match table.iter().find(|(key, _)| key.get_ref() == part) {
                Some((key, next)) => (key.span().start, next),
                None => break,
            },
            DeValue::Array(items) => {
                match items.iter().find(|i| i.get_ref().as_str() == Some(part)) {
                    Some(item) => (item.span().start, item),
                    None => break,
                }
            }
            _ => break,
        };
        at = Some(start);
        value = next.get_ref();
    }
    at
}

/// The outcome of one edit that resolved its own diagnostic.
struct Trial {
    edits: Vec<Edit>,
    /// New failures in the edited module or in the project itself.
    exposed: Vec<Diagnostic>,
    /// No new type error anywhere, including modules hidden by the first failure.
    typed: bool,
    remaining: Vec<String>,
    /// Part of `remaining`: hidden by this diagnostic until now, or caused by the edit.
    new: Vec<String>,
}

fn attempt(
    project: &Project,
    before: &[Diagnostic],
    own: usize,
    edits: Vec<Edit>,
) -> Option<Trial> {
    let next = project.edited(&edits);
    let moved = |d: &Diagnostic| {
        let mut at = d.offset as usize;
        for edit in &edits {
            if edit.module == d.module && edit.start < at {
                at = (at + edit.to.len()).saturating_sub(edit.from.len());
            }
        }
        (d.code.clone(), d.module.clone(), at)
    };
    let key = |d: &Diagnostic| (d.code.clone(), d.module.clone(), d.offset as usize);
    let after = next.failures();
    let resolved = moved(&before[own]);
    if after.iter().any(|d| key(d) == resolved) {
        return None;
    }
    let known: BTreeSet<_> = before.iter().map(moved).collect();
    let remaining = after.iter().map(|d| next.place(d)).collect();
    let fresh: Vec<_> = after
        .into_iter()
        .filter(|d| !known.contains(&key(d)))
        .collect();
    let new = fresh.iter().map(|d| next.place(d)).collect();
    let typed = fresh.iter().all(|d| d.code != "T001");
    let exposed = fresh
        .into_iter()
        .filter(|d| [before[own].module.as_str(), ""].contains(&d.module.as_str()))
        .collect();
    Some(Trial {
        edits,
        exposed,
        typed,
        remaining,
        new,
    })
}

enum Action {
    Repair { class: &'static str, trial: Trial },
    Decide(String),
}

fn first(d: &Diagnostic) -> String {
    format!(
        "{} · {}",
        d.code,
        d.message.lines().next().unwrap_or_default()
    )
}

fn exposes(edit: &str, d: &Diagnostic) -> Action {
    Action::Decide(format!("{edit} would then fail with {}", first(d)))
}

/// Name the entry that the contract would need, with its command, and what would still
/// fail with it. Several entries are alternatives. Only the author knows which one is
/// meant.
fn approval(project: &Project, before: &[Diagnostic], paths: &[Vec<String>]) -> (Value, Action) {
    let commands: Vec<_> = paths.iter().filter_map(|path| command(path)).collect();
    let mut reason = format!(
        "The contract does not allow this. Use what it allows, or change it with {}.",
        commands.join(" or ")
    );
    if paths.len() > 1 {
        return (json!({"commands":commands}), Action::Decide(reason));
    }
    let next = project.approving(&paths[0]).map(|next| next.failures());
    if let Some(d) = next.iter().flatten().find(|d| {
        before
            .iter()
            .all(|old| (&old.code, &old.message) != (&d.code, &d.message))
    }) {
        reason += &format!(
            " With only that entry, it would then fail with {}",
            first(d)
        );
    }
    (json!({"commands":commands}), Action::Decide(reason))
}

fn rule(d: &Diagnostic) -> Value {
    let card = teach::repair(&d.code).unwrap_or_default();
    let mut contract = json!({"rule":card.split_once('\n').map_or("", |(_, rule)| rule.trim())});
    // A rule covers its whole code. A syntax message names the form expected at this location.
    if d.code.starts_with("P0") {
        contract["here"] = json!(d.message.lines().find(|line| *line != "Syntax error"));
    }
    contract
}

/// Decide the contract and the next action for one reported failure.
fn plan(project: &Project, before: &[Diagnostic], own: usize) -> (Value, Action) {
    let d = &before[own];
    match known(d) {
        Some(Evidence::Contract(contract)) => (contract.clone(), decide()),
        Some(Evidence::Manifest {
            path,
            contract: None,
        }) => approval(project, before, std::slice::from_ref(path)),
        Some(Evidence::Manifest {
            contract: Some(contract),
            ..
        }) => (contract.clone(), operator()),
        None if d.code == "A000" => (rule(d), operator()),
        Some(Evidence::Unknown(unknown)) => spell(project, before, own, unknown),
        Some(Evidence::Edits {
            contract, options, ..
        }) => {
            (contract.clone(), respell(project, before, own, options))
        }
        Some(Evidence::Readings(_) | Evidence::Places(_)) => (
            rule(d),
            Action::Decide(
                "This row has several readings, and only its author knows which one is meant. Write the row of that one.".into(),
            ),
        ),
        // The syntax pass reports a missing import before there are types.
        None if d.code == "A002" => {
            // An import the project rejects as a whole hides this failure without resolving it.
            let resolves = |path: &Vec<String>| {
                project.approving(path).is_some_and(|next| {
                    let same = |e: &Diagnostic| (&e.code, e.offset) == (&d.code, d.offset);
                    !next
                        .failures()
                        .iter()
                        .any(|e| e.module.is_empty() || same(e))
                })
            };
            let mut paths = project.imports(&d.module, |_| true);
            paths.retain(resolves);
            match paths.as_slice() {
                [] => (rule(d), decide()),
                paths => approval(project, before, paths),
            }
        }
        None if d.code == "N104" => (
            rule(d),
            Action::Decide(
                "No edit of a source changes this. Correct the declaration, or ask the operator who recorded the reply.".into(),
            ),
        ),
        Some(Evidence::Holes(_)) | None => (rule(d), decide()),
    }
}

/// Rewrite a refused spelling. Between several modules only the types can choose.
fn respell(
    project: &Project,
    before: &[Diagnostic],
    own: usize,
    options: &[(String, Vec<Edit>)],
) -> Action {
    let choice = options.len() > 1;
    let mut fit: Vec<_> = options
        .iter()
        .filter_map(|(owner, edits)| {
            let trial = attempt(project, before, own, edits.clone())?;
            (!choice || trial.exposed.is_empty()).then_some((owner, trial))
        })
        .collect();
    if fit.iter().filter(|(_, trial)| trial.typed).count() == 1 {
        fit.retain(|(_, trial)| trial.typed);
    }
    match fit.len() {
        1 => {
            let (_, trial) = fit.remove(0);
            match worse(project, &before[own], &trial) {
                Some(next) => exposes("This rewrite", next),
                None => Action::Repair {
                    class: "spelling",
                    trial,
                },
            }
        }
        0 => decide(),
        _ => {
            let owners: Vec<_> = fit.iter().map(|(owner, _)| owner.as_str()).collect();
            Action::Decide(format!(
                "The types accept {}. Write the module that you mean.",
                owners.join(" and ")
            ))
        }
    }
}

/// The fault that a rewrite adds. P010 is the last rule, so nothing can hide behind it.
/// Behind another refusal there can be a fault, but not a spelling in the row just written.
fn worse<'a>(project: &Project, d: &Diagnostic, trial: &'a Trial) -> Option<&'a Diagnostic> {
    let next = project.edited(&trial.edits);
    let row = |module: &str, at: usize| crate::position(&next.sources[module], at).0;
    let written: BTreeSet<_> = trial
        .edits
        .iter()
        .filter(|edit| next.sources.contains_key(&edit.module))
        .map(|edit| (edit.module.as_str(), row(&edit.module, edit.start)))
        .collect();
    trial.exposed.iter().find(|new| match d.code.as_str() {
        "P010" => new.code != "P010",
        _ => {
            next.sources.contains_key(&new.module)
                && matches!(new.code.as_str(), "P001" | "P003")
                && written.contains(&(&new.module, row(&new.module, new.offset as usize)))
        }
    })
}

fn operator() -> Action {
    Action::Decide(format!(
        "Fit the sources to the contract, or correct {MANIFEST} or the form in contracts/ that the message is about."
    ))
}

fn decide() -> Action {
    Action::Decide(
        "No mechanical repair. Edit the source against this contract and preview again.".into(),
    )
}

/// A trial that leaves no type error and no wrong field in the edited module.
fn fits(trial: &Trial, module: &str) -> bool {
    let wrong = |e: &Diagnostic| matches!(&*e.code, "T001" | "P009") && e.module == module;
    !trial.exposed.iter().any(wrong)
}

/// Modules that provide exactly this name, and the approvals each one still needs.
fn homes(
    project: &Project,
    before: &[Diagnostic],
    own: usize,
    name: &str,
    start: usize,
) -> Option<(Value, Action)> {
    let d = &before[own];
    let source = &project.sources[&d.module];
    // `name` or `module.name`. Another module replaces the qualifier too.
    let from = source[..start].strip_suffix('.').map_or(start, |head| {
        head.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_')
            .len()
    });
    let modules = project.modules();
    let imports = &modules.get(&d.module)?.imports;
    // A type or constructor stands without its module, so only the approval is missing.
    let bare = name.starts_with(|c: char| c.is_ascii_uppercase());
    let kit = project::library();
    let kit = kit.filter(|(_, source)| source.contains(&format!("fn {name}(")));
    let own_modules =
        project.done.text.iter().filter(|(module, source)| {
            **module != d.module && mentions(source, name).next().is_some()
        });
    let paths: BTreeSet<&str> = imports
        .iter()
        .map(String::as_str)
        .chain(kit.map(|(path, _)| path))
        .chain(own_modules.map(|(module, _)| module.as_str()))
        .collect();
    let mut found = Vec::new();
    for path in paths {
        let mut needs = Vec::new();
        if !imports.contains(path) {
            needs.push(owned(&["modules", &d.module, "imports", path]));
        }
        // Exports list functions. A public type needs no entry.
        let function = name.starts_with(|c: char| c.is_lowercase());
        if function && modules.get(path).is_some_and(|p| !p.exports.contains(name)) {
            needs.push(owned(&["modules", path, "exports", name]));
        }
        let open = needs
            .iter()
            .try_fold(project.clone(), |next, need| next.approving(need));
        let to = if bare {
            name.to_owned()
        } else {
            format!("{}.{name}", last(path))
        };
        let edit = Edit {
            module: d.module.clone(),
            start: from,
            from: source[from..start + name.len()].into(),
            to: to.clone(),
            why: None,
        };
        let trial = open.and_then(|open| attempt(&open, before, own, vec![edit]));
        let whole = |trial: &Trial| trial.exposed.iter().all(|e| !e.module.is_empty());
        if trial.is_some_and(|trial| fits(&trial, &d.module) && whole(&trial)) {
            found.push((needs, to));
        }
    }
    found.sort_by_key(|(needs, _)| needs.len());
    let (first, _) = found.first()?;
    let names: Vec<_> = found.iter().map(|(_, to)| to.as_str()).collect();
    let mut reason = if bare {
        format!("No authorised module declares {name}. Define it, or use the one that exists.")
    } else {
        format!(
            "{name} exists as {}. Write the qualified name, or define {name} here if you mean another one.",
            names.join(" and ")
        )
    };
    for (needs, to) in found.iter().filter(|(needs, _)| !needs.is_empty()) {
        let needs: Vec<_> = needs.iter().filter_map(|path| command(path)).collect();
        reason += &format!(" {to} needs {}.", needs.join(" and "));
    }
    let mut contract = json!({"names":names});
    if !first.is_empty() {
        let commands: Vec<_> = first.iter().filter_map(|path| command(path)).collect();
        contract["commands"] = json!(commands);
    }
    Some((contract, Action::Decide(reason)))
}

/// Replace an unknown name only when the types leave one choice and it is one slip away.
/// A name that exists somewhere else is not a slip.
fn spell(
    project: &Project,
    before: &[Diagnostic],
    own: usize,
    unknown: &Unknown,
) -> (Value, Action) {
    let d = &before[own];
    let (name, span) = (unknown.name.as_str(), unknown.span);
    if unknown.kind == Kind::Qualifier {
        let missing = project.imports(&d.module, |path| last(path) == name);
        if !missing.is_empty() {
            return approval(project, before, &missing);
        }
    }
    // The span can also cover an access dot or the value of a labelled argument.
    let start = project
        .sources
        .get(&d.module)
        .and_then(|source| source.get(span.start as usize..span.end as usize))
        .and_then(|text| match () {
            _ if text.ends_with(name) => Some(span.end as usize - name.len()),
            _ if text.starts_with(name) => Some(span.start as usize),
            _ => None,
        });
    let Some(start) = start else {
        return (rule(d), decide());
    };
    if matches!(unknown.kind, Kind::Value | Kind::Type)
        && let Some(found) = homes(project, before, own, name, start)
    {
        return found;
    }
    let mut options: BTreeSet<_> = unknown.options.iter().cloned().collect();
    if unknown.kind == Kind::Qualifier {
        options.extend(project.names(&d.module));
    }
    // A lowercase name in a pattern would bind instead of matching a constructor.
    let upper = |text: &str| text.starts_with(|c: char| c.is_uppercase());
    options.retain(|option| option != name && upper(option) == upper(name));
    let mut options: Vec<_> = options.into_iter().collect();
    options.sort_by_key(|option| apart(name, option));
    let scope = options.len();
    options.truncate(MAX_OPTIONS);
    let mut typed: Vec<_> = options
        .into_iter()
        .filter_map(|option| {
            let edit = Edit {
                module: d.module.clone(),
                start,
                from: name.into(),
                to: option.clone(),
                why: None,
            };
            let trial = attempt(project, before, own, vec![edit])?;
            fits(&trial, &d.module).then_some((option, trial))
        })
        .collect();
    // A dependent module can settle what this module leaves open.
    if typed.len() > 1 && typed.iter().filter(|(_, trial)| trial.typed).count() == 1 {
        typed.retain(|(_, trial)| trial.typed);
    }
    typed.sort_by_key(|(option, _)| !slip(name, option));
    let names: Vec<_> = typed.iter().take(MAX_NAMES).map(|(name, _)| name).collect();
    // An annotation states a type, so nothing rejects a wrong one. Only the spelling can choose.
    let types = unknown.kind == Kind::Type;
    let mut contract = json!({if types { "known_types" } else { "names" }:names});
    if types {
        typed.retain(|(option, _)| slip(name, option));
    }
    if let Some(place) = project.used(name, before) {
        return (
            contract,
            Action::Decide(format!(
                "{name} is already used at {place}, so it is not a misspelling. Bring that one into scope, or check its qualifier and arguments, before defining another."
            )),
        );
    }
    // Two failures in one module can loosen each other's types.
    let provisional = before.len() > 1 && !types && !typed.is_empty();
    let count = typed.len();
    let action = match typed.into_iter().next() {
        None if types => Action::Decide(format!(
            "No known type is one slip away from {name}. Define {name} or choose a known type."
        )),
        None => Action::Decide(format!(
            "No known name fits here. Define {name} or change the expression."
        )),
        Some(_) if count > 1 => Action::Decide(format!(
            "{count} names fit here. Nothing in the project chooses between them."
        )),
        Some((option, _)) if matches!(option.as_str(), "True" | "False") => {
            Action::Decide("A Boolean literal is a product decision.".into())
        }
        Some((option, _)) if !slip(name, &option) => Action::Decide(format!(
            "Only {option} fits here, but {name} can be a different name. Define {name} or confirm the intent."
        )),
        Some((option, _)) if scope > MAX_OPTIONS && !types => Action::Decide(format!(
            "{option} fits here, but only the closest {MAX_OPTIONS} of {scope} names were tried. Another one can fit."
        )),
        Some((option, trial)) => match trial.exposed.first() {
            Some(next) => exposes(&option, next),
            None => Action::Repair {
                class: "name",
                trial,
            },
        },
    };
    match action {
        Action::Decide(reason) if provisional => {
            contract["provisional"] = json!(true);
            let reason = format!(
                "{reason} Another failure in this module can hide the type needed here, so these names are provisional. Repair that one first and preview again."
            );
            (contract, Action::Decide(reason))
        }
        action => (contract, action),
    }
}

type Repairs = BTreeMap<String, Vec<Edit>>;

fn preview(project: &Project) -> (Vec<Value>, Repairs) {
    let before = project.failures();
    let mut repairs = Repairs::new();
    let report = (0..before.len())
        .map(|own| {
            let d = &before[own];
            let (contract, action) = plan(project, &before, own);
            let action = match action {
                Action::Decide(reason) => json!({"action":"decide", "reason":reason}),
                Action::Repair { class, trial } => {
                    let edits: Vec<_> = trial.edits.iter().map(Edit::json).collect();
                    let id = runtime::shape_id(&format!("{}{}", project.base, json!(edits)))[..12]
                        .to_owned();
                    repairs.insert(id.clone(), trial.edits);
                    let mut action = json!({"action":"repair", "id":id, "class":class,
                        "edits":edits, "remaining":trial.remaining});
                    if !trial.new.is_empty() {
                        action["new"] = json!(trial.new);
                    }
                    action
                }
            };
            let at = project.locate(d);
            json!({"code":d.code, "file":at.as_ref().map(|at| &at.0),
                "line":at.as_ref().map(|at| at.1).filter(|n| *n > 0),
                "column":at.as_ref().map(|at| at.2).filter(|n| *n > 0),
                "message":d.message, "expected":contract, "actions":[action]})
        })
        .collect();
    (report, repairs)
}

fn stale() -> Diagnostic {
    Diagnostic::project(
        "F001",
        "The source, contract or Kit changed after the preview. Nothing was written. Preview again.",
    )
}

/// Repairs of one project take turns. The lock leaves no file and ends with this handle.
pub(crate) fn lock(root: &Path) -> Result<fs::File, Diagnostic> {
    let directory = fs::File::open(root)?;
    for _ in 0..LOCK_SECONDS * 10 {
        match directory.try_lock() {
            Ok(()) => return Ok(directory),
            Err(fs::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(100)),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    Err(Diagnostic::project(
        "F003",
        format!(
            "Another process has held the lock on the project directory for {LOCK_SECONDS} seconds, usually another repair or build. Nothing was written. Wait for it to end and try again."
        ),
    ))
}

/// Write one repair. `staged` runs between the complete new file and the last drift check.
fn apply(root: &Path, base: &str, id: &str, staged: impl FnOnce()) -> Result<(), Diagnostic> {
    let _lock = lock(root)?;
    let project = Project::load(root)?;
    if base != project.base {
        return Err(stale());
    }
    let edits = preview(&project).1.remove(id).ok_or_else(|| {
        Diagnostic::project(
            "F002",
            "Unknown repair for this preview. Nothing was written. Use an id printed with this base.",
        )
    })?;
    let next = project.edited(&edits);
    replace(
        root,
        &edits[0].file(),
        &next.sources[&edits[0].module],
        || {
            staged();
            match Project::load(root)?.base == base {
                true => Ok(()),
                false => Err(stale()),
            }
        },
    )
}

/// Write the complete new file beside the project's own and move it into place if `ready`
/// finds nothing against it. The caller holds the lock.
pub(crate) fn replace(
    root: &Path,
    file: &str,
    text: &str,
    ready: impl FnOnce() -> Result<(), Diagnostic>,
) -> Result<(), Diagnostic> {
    let path = root.join(file);
    // Every Kit project ignores `build`. An interrupted repair leaves this one file there,
    // and the lock makes it safe to remove.
    let build = root.join("build");
    if build.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "build/ cannot be a symbolic link.",
        ));
    }
    fs::create_dir_all(&build)?;
    if let Err(e) = fs::remove_file(build.join(STAGED))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e.into());
    }
    let mut file = tempfile::Builder::new()
        .prefix(STAGED)
        .rand_bytes(0)
        .tempfile_in(&build)?;
    file.write_all(text.as_bytes())?;
    file.as_file()
        .set_permissions(fs::metadata(&path)?.permissions())?;
    file.as_file().sync_all()?;
    // shortcut: an editor ignores the lock, so a save between this check and the rename
    // is lost. Swap the files and compare if a platform call for it becomes worthwhile.
    ready()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Print the current failures and return whether the project checks. With a base and an
/// identifier, first write that one repair.
pub fn run(root: &Path, selected: Option<(&str, &str)>) -> Result<bool, Diagnostic> {
    if let Some((base, id)) = selected {
        apply(root, base, id, || ())?;
    }
    let project = Project::load(root)?;
    let (diagnostics, _) = preview(&project);
    let ok = diagnostics.is_empty();
    let mut report = json!({"ok":ok, "base":project.base, "offsets":"utf8_bytes",
        "diagnostics":diagnostics});
    if !ok {
        report["scope"] =
            json!("Only the first failing module is listed. Fixing it can reveal more.");
    }
    if let Some((_, id)) = selected {
        report["applied"] = json!(id);
    }
    show::json(&report);
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rewrite_that_breaks_the_project_is_not_offered() {
        let source = "main = 1\nname o Order = o.id\n";
        let project = Project {
            config: "entry = 'main'\n[modules.main]\nexports = ['main']\n".into(),
            sources: [(
                "main".into(),
                // Two types have the field, so nothing but the annotation says which one.
                format!("{source}Order(id String, total Int)\nBill(id String, due Int)\n"),
            )]
            .into(),
            done: Default::default(),
            beside: Default::default(),
            base: String::new(),
        };
        assert!(project.failures().is_empty());
        // As if a rule had called this annotation needless.
        let at = source.find(" Order").unwrap();
        let cut = Edit {
            module: "main".into(),
            start: at,
            from: " Order".into(),
            to: String::new(),
            why: None,
        };
        let wrong = Diagnostic::at("P010", "main", at as u32 + 1, "The type of o is inferred.");
        let edits = [(String::new(), vec![cut])];
        match respell(&project, &[wrong], 0, &edits) {
            Action::Decide(reason) => assert!(reason.contains("T001"), "{reason}"),
            Action::Repair { .. } => panic!("a repair that breaks the project"),
        }
    }

    #[test]
    fn a_slip_changes_one_word_and_never_its_edges_or_a_digit() {
        for (name, option) in [
            ("aproved", "approved"),
            ("approoved", "approved"),
            ("titel", "title"),
            ("Tsk", "Task"),
            ("Strng", "String"),
            ("min_vtoes", "min_votes"),
        ] {
            assert!(slip(name, option), "{name} {option}");
        }
        for (name, option) in [
            // Other words, prefixes that negate, plurals, tenses and numbered names.
            ("min_votes", "max_votes"),
            ("minimum", "maximum"),
            ("is_owner", "is_other"),
            ("valid", "invalid"),
            ("typical", "atypical"),
            ("sent", "send"),
            ("users", "user"),
            ("close", "closed"),
            ("step_1", "step_2"),
            ("v12", "v21"),
            ("v1x", "v12x"),
            ("is", "its"),
            ("on", "one"),
            // Two slips, a different word count and no slip at all.
            ("aproevd", "approved"),
            ("minvotes", "min_votes"),
            ("mni_vtoes", "min_votes"),
            ("count", "count"),
        ] {
            assert!(!slip(name, option), "{name} {option}");
        }
        assert_eq!(word("IsSent"), word("is_sent"));
        // The known limit. Both are words, and no spelling rule can tell them apart.
        assert!(slip("untied", "united"));
    }

    /// A failing project with one repair: the root, its base and the identifier.
    fn offered() -> (tempfile::TempDir, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join(MANIFEST), "entry = \"main\"\n").unwrap();
        let main = crate::contract::begun("modules/main", &["exports=main".into()]);
        crate::contract::plant(root, &[main].into()).ok().unwrap();
        fs::write(
            root.join("src/main.aivl"),
            "main = dobule(2)\ndouble n = n * 2\n",
        )
        .unwrap();
        let project = Project::load(root).unwrap();
        let (_, repairs) = preview(&project);
        let id = repairs.keys().next().unwrap().clone();
        (dir, project.base, id)
    }

    #[test]
    fn an_edit_during_the_write_survives_and_stops_the_repair() {
        for file in ["src/main.aivl", MANIFEST] {
            let (dir, base, id) = offered();
            let path = dir.path().join(file);
            let edited = fs::read_to_string(&path).unwrap() + "\n";
            let error = apply(dir.path(), &base, &id, || {
                fs::write(&path, &edited).unwrap()
            });
            assert_eq!(error.unwrap_err().code, "F001");
            assert_eq!(fs::read_to_string(path).unwrap(), edited);
            // The complete new file was discarded too.
            assert_eq!(fs::read_dir(dir.path().join("build")).unwrap().count(), 0);
        }
    }

    #[test]
    fn the_original_stays_in_place_until_the_new_file_is_complete() {
        let (dir, base, id) = offered();
        let source = dir.path().join("src/main.aivl");
        let before = fs::read_to_string(&source).unwrap();
        let after = before.replace("dobule", "double");
        // A killed repair left its file behind. The next one takes its place.
        fs::create_dir(dir.path().join("build")).unwrap();
        fs::write(dir.path().join("build").join(STAGED), "partial").unwrap();
        apply(dir.path(), &base, &id, || {
            assert_eq!(fs::read_to_string(&source).unwrap(), before);
            let ready = fs::read_to_string(dir.path().join("build").join(STAGED)).unwrap();
            assert_eq!(ready, after);
        })
        .unwrap();
        assert_eq!(fs::read_to_string(source).unwrap(), after);
        assert_eq!(fs::read_dir(dir.path().join("build")).unwrap().count(), 0);
    }
}
