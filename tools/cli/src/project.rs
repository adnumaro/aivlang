use crate::equations::{
    annotations::{self, Needless},
    html,
    names::{Bare, Index},
};
use crate::{
    Diagnostic, EXT, Effects, MANIFEST, Policy, backend, base, effects, gleam, once, resources,
    runtime,
};
use crate::{
    holes::Hole,
    repair::{Edit, Evidence, Known, Reading},
};
use aiv_core::{
    ast::{TypedModule, UntypedModule},
    build::Target,
};
use aiv_transition::{Manifest, Schema, manifest, reserved_module, show::Message, valid_name};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[path = "corrected.rs"]
mod corrected;
#[path = "privacy.rs"]
mod privacy;
#[path = "told.rs"]
mod told;
#[path = "tried.rs"]
mod tried;
pub(crate) use corrected::{Corrections, Held};

#[derive(PartialEq, Eq)]
pub enum Entry {
    Console,
    Worker,
    Transaction,
    Private,
    /// The pages of a contract and no `main`.
    Pages,
}

/// What a project holds beside aiv.toml and src/. A verdict covers all of it.
#[derive(Clone, Default, PartialEq)]
pub struct Beside {
    pub infra: crate::infra::Inputs,
    pub samples: crate::samples::Inputs,
    /// contracts/ with the aiv.toml that it was read with. They say what the
    /// program may send. Without them it may send nothing.
    pub contracts: crate::contract::Contracts,
    /// What `static/` holds. Without an answer nobody asks whether a file is there.
    pub statics: Option<crate::pages::Files>,
}

impl Beside {
    pub fn read(root: &Path) -> Result<Self, Diagnostic> {
        Ok(Self {
            infra: crate::infra::inputs(root)?,
            samples: crate::samples::inputs(root)?,
            contracts: read(root)?,
            statics: Some(crate::pages::Files::read(root)?),
        })
    }
}

pub struct Checked {
    /// The compiled infra/ plans.
    pub bundle: crate::infra::Bundle,
    /// What the program may send, and on whose word.
    pub contracts: crate::contract::Verdict,
    /// What the recorded provider replies showed.
    pub replies: crate::samples::Replies,
    pub external: Vec<serde_json::Value>,
    /// An Aiv program. The other kind is stock Gleam under an Aiv policy.
    pub canonical: bool,
    /// What the Kit corrected before this check passed. Every place in `modules` belongs
    /// to the corrected text.
    pub(crate) corrections: Corrections,
    /// The annotations that the equations do without.
    pub(crate) needless: Vec<Needless>,
    /// The private functions whose header names other effects than they have, with the edit.
    pub(crate) headers: Vec<(String, Edit)>,
    /// The rows for the elements of a page that have several parts of their own, and the place
    /// of each one that stays where it is.
    pub(crate) named: Vec<Edit>,
    pub(crate) nested: Vec<(String, usize)>,
    /// The effects that private functions have and do not name.
    pub(crate) unnamed: effects::Unnamed,
    /// Where an equation still lacks an expression.
    pub holes: Vec<Hole>,
    /// The names that a source writes without their module.
    pub bare: Bare,
    pub entry: String,
    pub mode: Entry,
    pub vote_shape: Option<String>,
    pub gate: Option<crate::access::Gate>,
    pub web: Option<crate::web::Service>,
    /// Each kind of record of a service with roles. In a service whose people are in the
    /// database `gate` and `web` have nothing, and `rows` has what the kinds have together.
    pub(crate) kinds: Vec<crate::kinds::Kind>,
    pub(crate) rows: Option<crate::kinds::Rows>,
    pub(crate) pages: Option<crate::pages::Site>,
    pub(crate) acts: Option<crate::acts::Acts>,
    /// What is wrong on the pages, if this program goes out and the Kit has looked.
    #[cfg(feature = "server")]
    pub(crate) findings: Option<serde_json::Value>,
    /// The files that a page can name, and each address of the source that names one, with
    /// the file and the place in it.
    pub(crate) statics: Option<crate::pages::Files>,
    pub(crate) addresses: BTreeMap<String, (String, String)>,
    pub storage: Option<crate::database::Storage>,
    pub outbound: crate::outbound::Destinations,
    pub dispatch: Option<aiv_transition::Delivery>,
    /// What aiv.toml says about the look of a site.
    pub design: aiv_transition::DesignLimits,
    pub manifest_hash: String,
    /// A digest of each file that this program was built from, as it was read.
    pub files: BTreeMap<String, String>,
    pub modules: BTreeMap<String, TypedModule>,
    pub effects: Effects,
    pub reachable: Effects,
    pub builtins: BTreeMap<String, TypedModule>,
    pub policies: BTreeMap<String, Policy>,
    pub transitions: BTreeMap<String, Schema>,
    pub intent: BTreeMap<String, aiv_transition::Intent>,
}

impl Checked {
    /// Whether a module belongs into what a build gives. Nobody can reach the equations of one
    /// that exports nothing and is not the entry, such as the cases of a page.
    pub(crate) fn ships(&self, name: &str) -> bool {
        let types = self.modules[name].definitions.functions.is_empty();
        let used = |policy: &Policy| !policy.exports.is_empty();
        types || name == self.entry || self.policies.get(name).is_none_or(used)
    }
}

pub(crate) fn declares_machine(policies: &BTreeMap<String, Policy>) -> bool {
    policies
        .values()
        .any(|p| p.imports.contains("aiv/machine") || p.grants.contains("Machine"))
}

impl Checked {
    pub fn shards(&self) -> &[String] {
        self.web.as_ref().map_or(&[], |web| &web.shards)
    }

    /// Whether people reach records of the program with a role.
    pub(crate) fn guarded(&self) -> bool {
        !self.kinds.is_empty()
    }

    /// Whether the program answers requests for its records.
    pub(crate) fn service(&self) -> bool {
        self.web.is_some() || self.rows.is_some()
    }

    pub fn movable(&self) -> bool {
        self.web.as_ref().is_some_and(|web| web.rebalance)
    }

    #[cfg(feature = "server")]
    pub fn projected(&self) -> bool {
        self.gate.as_ref().is_some_and(|g| !g.exposed.is_empty())
    }
}

pub enum Profile<'a> {
    Aiv(
        crate::inputs::Contracts,
        Option<&'a aiv_transition::Access>,
        Option<&'a aiv_transition::Web>,
        &'a BTreeMap<String, aiv_transition::KindForms>,
        &'a crate::outbound::Destinations,
        Option<&'a aiv_transition::Delivery>,
        Option<&'a aiv_transition::Pages>,
        Option<&'a aiv_transition::Acts>,
    ),
    Gleam(Effects),
}

pub const FLOW: &str = aiv_standard::FLOW;
pub const DICT: &str = aiv_collections::DICT;
pub(crate) const DICT_MODULE: &str = "aiv/dict";

/// Every module of Aiv that an application can import by a fixed name, with its source.
pub(crate) fn library() -> impl Iterator<Item = (&'static str, &'static str)> {
    let words = |name| runtime::WORDS.iter().find(move |(word, _)| *word == name);
    runtime::BUILTINS
        .iter()
        .map(move |builtin| *words(builtin.0).unwrap_or(builtin))
        .chain([("aiv/dict", DICT), ("aiv/flow", FLOW), (base::MODULE, base::SOURCE)])
}

/// What stands before a command that changes what a module may do.
pub(crate) const ALLOW: &str = "If the contract should allow it: ";

/// How a module gets its imports. Every text of the Kit that says it takes it from here.
pub(crate) fn approve(module: &str, paths: &[&str]) -> String {
    let entries: Vec<_> = paths
        .iter()
        .map(|path| format!(" imports+={path}"))
        .collect();
    format!("aivk form modules/{module}{}", entries.concat())
}

pub(crate) fn unimported(module: &str, path: &str) -> String {
    format!("{module} does not import {path}.")
}

/// Whether `from` imports `to`, itself or through other modules.
pub(crate) fn reaches(policies: &BTreeMap<String, Policy>, from: &str, to: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut pending = vec![from];
    while let Some(path) = pending.pop() {
        if path == to {
            return true;
        }
        if seen.insert(path)
            && let Some(policy) = policies.get(path)
        {
            pending.extend(policy.imports.iter().map(String::as_str));
        }
    }
    false
}

/// Go on after a file that is refused, and say the first one at the end.
fn scan(
    base: &Path,
    path: &Path,
    sources: &mut BTreeMap<String, String>,
    extension: &str,
) -> Result<(), Diagnostic> {
    let mut refused = Ok(());
    for child in fs::read_dir(path)
        .map_err(|e| Diagnostic::project("A004", format!("{} · {e}", path.display())))?
    {
        let child = child?;
        let kind = child.file_type()?;
        let file = child.path();
        if kind.is_dir() {
            refused = refused.and(scan(base, &file, sources, extension));
            continue;
        }
        if file.file_name().is_some_and(|s| s == ".DS_Store") && kind.is_file() {
            continue;
        }
        if !kind.is_file() || !file.extension().is_some_and(|ext| ext == extension) {
            refused = refused.and(Err(Diagnostic::project(
                "A004",
                format!(
                    "Only .{extension} source files are allowed in src/. Symbolic links are forbidden · {}",
                    file.display()
                ),
            )));
            continue;
        }
        let name = file.strip_prefix(base).unwrap().with_extension("");
        let name = name
            .to_str()
            .unwrap_or("")
            .replace(std::path::MAIN_SEPARATOR, "/");
        // Gleam compiles its own copy of a library.
        let copy = extension == gleam::EXT && gleam::supported(&name);
        if !valid_name(&name) || reserved_module(&name) && !copy {
            refused = refused.and(Err(Diagnostic::project(
                "A004",
                format!("Invalid or reserved module name · {}", file.display()),
            )));
            continue;
        }
        if extension == EXT {
            base::taken(&name)?;
        }
        sources.insert(name, fs::read_to_string(&file)?);
    }
    refused
}

pub fn load(root: &Path) -> Result<BTreeMap<String, String>, Diagnostic> {
    load_sources(root, EXT)
}

/// The sources that are there, also if `load` refuses another file beside them.
pub(crate) fn readable(root: &Path) -> BTreeMap<String, String> {
    let (path, mut sources) = (root.join("src"), BTreeMap::new());
    let _ = scan(&path, &path, &mut sources, EXT);
    sources
}

pub fn load_sources(root: &Path, extension: &str) -> Result<BTreeMap<String, String>, Diagnostic> {
    let path = root.join("src");
    if !path.is_dir() || path.is_symlink() {
        return Err(Diagnostic::project(
            "A004",
            format!(
                "Source directory {} is missing or is a symbolic link.",
                path.display()
            ),
        ));
    }
    let mut sources = BTreeMap::new();
    scan(&path, &path, &mut sources, extension)?;
    Ok(sources)
}

fn order(
    parsed: &BTreeMap<String, UntypedModule>,
    target: Target,
) -> Result<Vec<String>, Diagnostic> {
    fn visit(
        name: &str,
        parsed: &BTreeMap<String, UntypedModule>,
        target: Target,
        stack: &mut Vec<String>,
        seen: &mut BTreeSet<String>,
        out: &mut Vec<String>,
    ) -> Result<(), Diagnostic> {
        if seen.contains(name) {
            return Ok(());
        }
        stack.push(name.to_owned());
        for (dep, span) in parsed[name].dependencies(target) {
            let dep = dep.as_str();
            if let Some(start) = stack.iter().position(|m| m == dep) {
                let cycle = stack[start..].join(" → ");
                return Err(Diagnostic::at(
                    "A007",
                    name,
                    span.start,
                    format!("Circular dependency · {cycle} → {dep}"),
                ));
            }
            if !parsed.contains_key(dep) {
                return Err(Diagnostic::at(
                    "A005",
                    name,
                    span.start,
                    format!("Module {dep} does not exist."),
                ));
            }
            visit(dep, parsed, target, stack, seen, out)?;
        }
        stack.pop();
        seen.insert(name.to_owned());
        out.push(name.to_owned());
        Ok(())
    }
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    for name in parsed.keys() {
        visit(name, parsed, target, &mut vec![], &mut seen, &mut out)?;
    }
    Ok(out)
}

pub fn check(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<Checked, Diagnostic> {
    let beside = Beside::read(root)?;
    let config = beside.contracts.config(true)?;
    check_config(&config, sources, &beside)
}

/// Only read-only reports may reuse evaluated styles. A build or a service
/// always evaluates the project's dress before writing anything.
pub(crate) fn check_report(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<Checked, Diagnostic> {
    let beside = Beside::read(root)?;
    let app = compiled(&beside.contracts.config(true)?, sources)?;
    complete(app, &beside, true)?.finished(sources)
}

/// For an operator who looks at or stops what is already deployed, or reviews
/// new samples. A failing sample, or a reply that contradicts a contract, must
/// not take that away. The program may send nothing. Never call the project
/// fine after this.
pub fn check_without_samples(
    root: &Path,
    sources: &mut BTreeMap<String, String>,
) -> Result<Checked, Diagnostic> {
    let files = files(sources);
    let contracts = read(root)?;
    let mut app =
        check_target(&contracts.config(false)?, sources, Target::Erlang)?.finished(sources)?;
    let infra = crate::infra::inputs(root)?;
    app.files = files;
    app.files.extend(crate::infra::files(&infra));
    app.bundle = crate::infra::compile(&infra, &app, &contracts)?;
    Ok(app)
}

/// Before the compiler lowers anything, so the digests are of the files.
pub fn files(sources: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let digest = |(name, text): (&String, &String)| (file(name), runtime::shape_id(text));
    sources.iter().map(digest).collect()
}

/// The file of a module.
pub fn file(name: &str) -> String {
    format!("src/{name}.{EXT}")
}

/// Every command reads the manifest here, so each sees the same contracts.
pub fn config(root: &Path) -> Result<String, Diagnostic> {
    read(root)?.config(true)
}

pub(crate) fn read(root: &Path) -> Result<crate::contract::Contracts, Diagnostic> {
    let file = root.join(MANIFEST);
    if file.is_symlink() || !file.is_file() {
        return Err(Diagnostic::project(
            "A000",
            "Expected a regular aiv.toml file.",
        ));
    }
    let config = fs::read_to_string(&file)
        .map_err(|e| Diagnostic::project("A000", format!("{} · {e}", file.display())))?;
    crate::contract::Contracts::read(root, config)
}

/// A transition has a complete contract even before its first implementation.
pub fn contract(config: &str, operation: &str) -> Result<Option<Schema>, Diagnostic> {
    Ok(manifest(config)?.transitions.remove(operation))
}

/// The declared destinations of a manifest that parses, whatever src/ holds.
pub(crate) fn destinations(config: &str) -> Option<crate::outbound::Destinations> {
    Some(manifest(config).ok()?.outbound)
}

/// What a contract lists, for a message.
pub(crate) fn allowed(names: &BTreeSet<String>) -> String {
    match names.is_empty() {
        true => "nothing".into(),
        false => names
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// The field that a new form of this module needs, with the functions that other modules
/// call, as exports=total.
fn used(module: &str, entry: &str, sources: &BTreeMap<String, String>) -> String {
    let own = &sources[module];
    let start = format!("{}.", module.rsplit('/').next().unwrap_or(module));
    let mut names: BTreeSet<_> = (module == entry).then_some("main").into_iter().collect();
    for (_, text) in sources.iter().filter(|(other, _)| *other != module) {
        for (at, _) in text.match_indices(&start) {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let rest = &text[at + start.len()..];
            let name = &rest[..rest.find(|c| !word(c)).unwrap_or(rest.len())];
            let defined = own.lines().any(|line| {
                let line = line.strip_prefix("pub fn ").unwrap_or(line);
                line.strip_prefix(name)
                    .is_some_and(|rest| !rest.starts_with(word))
            });
            if name.starts_with(|c: char| c.is_ascii_lowercase())
                && defined
                && !text[..at].ends_with(word)
            {
                names.insert(name);
            }
        }
    }
    match names.is_empty() {
        true => "none".into(),
        false => names.into_iter().collect::<Vec<_>>().join(","),
    }
}

/// The one definition of a checked project. A new check goes in `complete`, and
/// then every command has it. `beside` is a parameter so that no caller can
/// leave a part out unnoticed.
pub fn check_config(
    config: &str,
    sources: &mut BTreeMap<String, String>,
    beside: &Beside,
) -> Result<Checked, Diagnostic> {
    check_open(config, sources, beside)?.finished(sources)
}

/// A project that can still have holes. Only a command that helps to fill them may use
/// it. Nothing else can build, run or deliver an unfinished program.
pub fn check_open(
    config: &str,
    sources: &mut BTreeMap<String, String>,
    beside: &Beside,
) -> Result<Checked, Diagnostic> {
    whole(compiled(config, sources)?, beside)
}

fn compiled(config: &str, sources: &mut BTreeMap<String, String>) -> Result<Checked, Diagnostic> {
    let files = files(sources);
    let mut app = check_target(config, sources, Target::Erlang)?;
    app.files = files;
    Ok(app)
}

pub(crate) fn whole(app: Checked, beside: &Beside) -> Result<Checked, Diagnostic> {
    complete(app, beside, false)
}

fn complete(mut app: Checked, beside: &Beside, reuse_styles: bool) -> Result<Checked, Diagnostic> {
    app.files.extend(crate::infra::files(&beside.infra));
    app.bundle = crate::infra::compile(&beside.infra, &app, &beside.contracts)?;
    app.replies = crate::samples::check(&beside.samples, &app.outbound)?;
    app.contracts = beside.contracts.verdict(&app)?;
    // A hole can stand where the text of an address or of a class goes.
    if let Some(mut files) = beside.statics.as_ref().filter(|_| app.holes.is_empty()).cloned() {
        crate::pages::prepare_styles(&mut app, &mut files, reuse_styles)?;
        app.addresses = crate::pages::addresses(&app, &files)?;
        crate::pages::drawings(&app, &mut files)?;
        crate::pages::classes(&app, &files)?;
        crate::pages::shapes(&app)?;
        app.statics = Some(files);
    }
    Ok(app)
}

// Check the declared boundary before resolving any external dependency.
fn validate_client(spec: &Manifest) -> Result<(), Diagnostic> {
    if spec.pages.is_some() || spec.acts.is_some() {
        return Err(Diagnostic::project(
            "J001",
            "The pages of contracts/pages/ and their forms are HTML that a server or a file gives, and the Kit writes them only from a program on OTP. Build them without --target, and keep the JavaScript client in a separate project.",
        ));
    }
    if spec.access.is_some()
        || spec.web.is_some()
        || spec.postgres.is_some()
        || spec.encryption.is_some()
        || spec.external.is_some()
        || !spec.transitions.is_empty()
    {
        return Err(Diagnostic::project(
            "J001",
            "JavaScript requires a standalone client. Keep services, transitions and external adapters in a separate project.",
        ));
    }
    for (name, policy) in &spec.modules {
        if !policy.grants.is_empty() || policy.imports.iter().any(|i| i.starts_with("aiv/")) {
            return Err(Diagnostic::project(
                "J001",
                format!(
                    "Client module {name} must use only pure project modules without grants or aiv/ imports."
                ),
            ));
        }
    }
    Ok(())
}

/// Planning and emission use the same checked boundary, even in a console Kit.
pub(crate) fn check_client(
    root: &Path,
    sources: &mut BTreeMap<String, String>,
) -> Result<Checked, Diagnostic> {
    let beside = Beside::read(root)?;
    if !beside.infra.is_empty() {
        return Err(Diagnostic::project(
            "J001",
            "Keep infrastructure plans out of the JavaScript client.",
        ));
    }
    let app = check_target(&config(root)?, sources, Target::JavaScript)?.finished(sources)?;
    let app = whole(app, &beside)?;
    if app.mode != Entry::Console
        || !app.builtins.is_empty()
        || app.effects.values().any(|row| !row.is_empty())
    {
        return Err(Diagnostic::project(
            "J001",
            "Write main without parameters and keep every client function pure.",
        ));
    }
    Ok(app)
}

fn check_target(
    config: &str,
    sources: &mut BTreeMap<String, String>,
    target: Target,
) -> Result<Checked, Diagnostic> {
    corrected::check(config, sources, target, check_rules)
}

/// The check of a text without its needless annotations. The correction of P010 asks for
/// that text next, so the same check is not made twice.
struct Cut {
    config: String,
    target: Target,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
    app: Checked,
}

thread_local! {
    static CUT: RefCell<Option<Cut>> = const { RefCell::new(None) };
}

/// A kept check serves the corrections of one command and no later one.
fn forget_cut() {
    drop(CUT.with(|cut| cut.borrow_mut().take()));
}

/// Refuse the annotations that the project does without under every rule, and find the
/// private headers that name other effects than their functions have. This is the last rule,
/// so an unfinished or refused program never hears of them.
fn check_rules(
    config: &str,
    sources: &mut BTreeMap<String, String>,
    target: Target,
) -> Result<Checked, Diagnostic> {
    let written = sources.clone();
    let cut = CUT.with(|cut| cut.borrow_mut().take());
    let same = |cut: &Cut| cut.config == config && cut.target == target && cut.before == written;
    let mut app = match cut.filter(same) {
        Some(cut) => {
            *sources = cut.after;
            cut.app
        }
        None => check_once(config, sources, target).map_err(|error| importable(error, config))?,
    };
    let needless = std::mem::take(&mut app.needless);
    if !app.holes.is_empty() {
        return Ok(app);
    }
    let checks = |cuts: &[Needless]| {
        let mut next = written.clone();
        // The last one first, so that the others keep their place.
        for Needless { cut, .. } in cuts.iter().rev() {
            if let Some(source) = next.get_mut(&cut.module) {
                cut.apply(source);
            }
        }
        let before = next.clone();
        let app = check_once(config, &mut next, target);
        let passes = app.is_ok();
        // After a text that fails, the last one that passed is still the one to correct to.
        if let Ok(app) = app {
            let (config, after) = (config.into(), next);
            let cut = Cut {
                config,
                target,
                before,
                after,
                app,
            };
            CUT.with(|kept| *kept.borrow_mut() = Some(cut));
        }
        passes
    };
    let needless = annotations::removable(needless, checks);
    Held::all(|held| {
        for own in needless.chunk_by(|a, b| a.cut.module == b.cut.module) {
            let source = written.get(&own[0].cut.module);
            let refused = source.and_then(|source| annotations::refuse(source, own));
            refused.into_iter().for_each(|error| held.hold(error));
        }
        for (name, ast) in &app.modules {
            // The Kit writes the headers of a generated module.
            let source = written.get(name).filter(|_| !app.policies[name].generated);
            let own = source.map(|source| annotations::headers(name, source, ast, &app.effects));
            app.headers.extend(own.into_iter().flatten());
            if let Some(source) = source.filter(|_| app.builtins.contains_key(html::MODULE)) {
                let effectful = |own: &str| match effects::primitive(own) {
                    Some(effects::Primitive::Pure) => false,
                    Some(effects::Primitive::Effect(_)) => true,
                    None => app.effects.get(own).is_none_or(|all| !all.is_empty()),
                };
                let (rows, kept) = html::named::rows(name, source, ast, &effectful);
                app.named.extend(rows);
                app.nested.extend(kept.into_iter().map(|at| (name.clone(), at)));
            }
        }
        Ok(app)
    })
}

/// What the Kit corrects in a project that can still have another fault.
pub(crate) fn corrections(config: &str, sources: &BTreeMap<String, String>) -> Corrections {
    corrected::of(config, sources)
}

/// A program whose text the Kit wrote or changed. It keeps the annotations that it does
/// without, because the places in it have to stay where they are.
pub(crate) fn check_given(
    config: &str,
    sources: &mut BTreeMap<String, String>,
    beside: &Beside,
) -> Result<Checked, Diagnostic> {
    let files = files(sources);
    let mut app = corrected::check(config, sources, Target::Erlang, check_once)?;
    app.files = files;
    whole(app, beside)?.finished(sources)
}

/// Generated headers name every type. Remove the ones that the body already gives.
pub(crate) fn drop_needless(config: &str, sources: &mut BTreeMap<String, String>) {
    if let Ok(app) = check_config(config, &mut sources.clone(), &Default::default()) {
        app.corrections.apply_to(sources);
    }
}

/// The one rewrite of a refusal that leaves nothing to decide.
pub(crate) fn mechanical(error: &Diagnostic) -> Option<&[Edit]> {
    match error.cause.as_ref()?.evidence.as_ref()? {
        Evidence::Edits { options, .. } => match options.as_slice() {
            [(name, edits)] if name.is_empty() => Some(edits),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the message already holds the line to write.
pub(crate) fn finished(error: &Diagnostic) -> bool {
    let evidence = error
        .cause
        .as_ref()
        .and_then(|cause| cause.evidence.as_ref());
    matches!(evidence, Some(Evidence::Edits { contract, .. }) if contract.get("line").is_some())
}

/// A fault that no rewrite settles, and its place in the finished source.
struct Fault {
    module: String,
    at: usize,
    code: String,
    message: Message,
    /// Its row has several readings, so nothing else writes that row either.
    open: bool,
}

fn readings(error: &Diagnostic) -> Option<&[Reading]> {
    match error.cause.as_ref()?.evidence.as_ref()? {
        Evidence::Readings(readings) => Some(readings),
        _ => None,
    }
}

/// Finish the message of a row with several readings. A row that the Kit prints is a row
/// that it accepts, so place each one into the program first.
fn shown(
    config: &str,
    done: &Corrections,
    sources: &BTreeMap<String, String>,
    target: Target,
    mut error: Diagnostic,
) -> Diagnostic {
    let Some(readings) = readings(&error) else {
        return error;
    };
    let place = |edits: &Vec<Edit>| {
        placed(config, done, sources, target, &error.module, edits, false)
    };
    let worst = |placed: &Placed| (placed.here.is_some(), placed.faults.len(), placed.converted);
    let best = |reading: &Reading| {
        if let Some(row) = reading.row.clone() {
            return Some(Placed { row, here: None, faults: Vec::new(), converted: 0 });
        }
        let mut all: Vec<_> = reading.edits.iter().filter_map(place).collect();
        // The first one is the plainest, so it wins if another is as good.
        let least = all.iter().map(worst).min()?;
        let at = all.iter().position(|placed| worst(placed) == least)?;
        Some(all.swap_remove(at))
    };
    let placed: Vec<_> = readings.iter().map(best).collect();
    let lines = readings
        .iter()
        .zip(&placed)
        .enumerate()
        .map(|(i, (reading, own))| {
            let says = |what: &str| Message::from(format!("  {}, {what}", reading.says));
            let line = own.as_ref().and_then(|own| {
                let row = Message::row(&own.row)?;
                // A fault that every reading leaves has another cause.
                let others = || placed.iter().enumerate().filter(|(k, _)| *k != i);
                let common = |fault: &(String, Message)| {
                    let has = |other: &Option<Placed>| {
                        let other = other.as_ref();
                        other.is_some_and(|other| other.faults.iter().any(|(_, m)| *m == fault.1))
                    };
                    others().next().is_some() && others().all(|(_, other)| has(other))
                };
                let apart = || own.faults.iter().find(|fault| !common(fault));
                let why = match (&own.here, apart()) {
                    (Some(why), _) => why.clone(),
                    (None, Some((place, why))) => {
                        Message::from(format!("{place} then fails: ")).more(why.clone())
                    }
                    (None, None) => return Some(says("write ").more(row)),
                };
                Some(says("").more(row).more(" is not enough. ").more(why))
            });
            let line = line.unwrap_or_else(|| says(&reading.otherwise));
            match &reading.note {
                Some(note) => line.and(format!("  {note}")),
                None => line,
            }
        });
    error.message = lines.fold(error.message.clone(), Message::and);
    error
}

/// Places times rows of the module. Beyond it the Kit does not check the project once for each
/// place, which only an equation needs whose types come from a form.
const TRIED: usize = 4_000;

/// An equation whose brackets do not close, with the one place for its closers. The Kit tries
/// all of them: only one that gives a program without a fault is what the author wrote.
fn decided(config: &str, done: &Corrections, target: Target, mut error: Diagnostic) -> Diagnostic {
    let evidence = error.cause.as_mut().map(|cause| &mut cause.evidence);
    let Some(evidence @ Some(Evidence::Places(_))) = evidence else {
        return error;
    };
    let Some(Evidence::Places(mut places)) = evidence.take() else {
        unreachable!("the places of closers");
    };
    let several = places.len() > 1;
    if several && let Some(right) = tried::together(config, done, target, &error.module, &places) {
        places = right;
    } else if several && places.len() * done.text[&error.module].lines().count() > TRIED {
        return error;
    }
    let sure = match places.as_slice() {
        // The row can have another fault. Then the correction is not enough.
        [_] => Known::Likely,
        [first, ..] if first.row.is_some() => Known::Yes,
        _ => {
            let place = |reading: &Reading| {
                let edits = reading.edits.first()?;
                placed(config, done, &done.text, target, &error.module, edits, true)
            };
            let mut tried: Vec<_> = places.drain(..).map(|own| (place(&own), own)).collect();
            let faults = |own: &Option<Placed>| {
                let own = own.as_ref().filter(|placed| placed.here.is_none());
                own.map(|placed| placed.faults.len())
            };
            let least = tried.iter().filter_map(|(own, _)| faults(own)).min();
            tried.retain(|(own, _)| least.is_some() && faults(own) == least);
            places.extend(tried.into_iter().map(|(_, own)| own));
            Known::Yes
        }
    };
    if places.len() > 1 {
        return error.because(Evidence::Readings(places));
    }
    let Some(edits) = places.pop().and_then(|mut own| own.edits.pop()) else {
        return error;
    };
    let contract = json!({"here":error.message.to_string()});
    error.because(Evidence::Edits {
        contract,
        options: vec![(String::new(), edits)],
        known: sure,
    })
}

/// One reading in its place, after every rewrite that needs no decision.
struct Placed {
    row: String,
    /// Why the Kit refuses this row.
    here: Option<Message>,
    /// The place and the reason of every fault in another row.
    faults: Vec<(String, Message)>,
    /// How many values had to change their type for it. Another way can need none.
    converted: usize,
}

fn placed(
    config: &str,
    done: &Corrections,
    sources: &BTreeMap<String, String>,
    target: Target,
    module: &str,
    edits: &Vec<Edit>,
    // Whether several rows can become one, as for an equation in the layout of another language.
    joins: bool,
) -> Option<Placed> {
    let mut next = sources.clone();
    let mut closed = crate::equations::Closed::default();
    let mut at = edits.first()?.start;
    let mut edits = edits.clone();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.start));
    let row = |text: &str, at: usize| crate::position(text, at).0;
    let written = |text: &str, at: usize| {
        let line = text.lines().nth(row(text, at) - 1);
        line.unwrap_or_default().trim().to_owned()
    };
    let mut here = None;
    let mut faults = Vec::new();
    let mut converted = 0;
    let mut seen = BTreeSet::new();
    for _ in 0..32 {
        for edit in edits.drain(..) {
            let source = next.get_mut(&edit.module)?;
            // One row stays one row. Several are no answer to a question about one.
            let ends = row(source, edit.start + edit.from.len());
            let around = (row(source, edit.start)..=ends).contains(&row(source, at));
            let breaks = |text: &str| text.matches('\n').count();
            if !joins
                && edit.module == module
                && around
                && breaks(&edit.from) != breaks(&edit.to)
            {
                return None;
            }
            edit.apply(source);
            if edit.module == module {
                at = moved(at, &edit);
            }
        }
        let error = match check_rules(config, &mut next.clone(), target) {
            Ok(_) => break,
            Err(mut error) => match error.hidden.take() {
                Some(hidden) => *hidden,
                None if error.code == "P011" => break,
                None => error,
            },
        };
        // One correction can undo another one. Then none of them makes the row right.
        let text = next.get(&error.module).map_or("", String::as_str);
        let again = !seen.insert((error.module.clone(), runtime::shape_id(text)));
        if let Some(more) = mechanical(&error).filter(|_| !again) {
            edits = more.to_vec();
            converted += if error.code == "T001" { more.len() } else { 0 };
            continue;
        }
        let Some(source) = next.get_mut(&error.module) else {
            break;
        };
        let place = error.offset as usize;
        let own = error.module == module;
        if closed.causes(&error.module, source, &error) {
            break;
        }
        // The core says what is wrong under a title.
        let mut lines = error.message.lines().filter(|line| !line.is_empty());
        let first = lines.next().unwrap_or_default();
        let why = Message::from(match first.ends_with('.') {
            true => first.to_owned(),
            false => format!("{first}: {}", lines.next().unwrap_or_default()),
        });
        if own && row(source, place) == row(source, at) {
            here = Some(why);
            break;
        }
        let file = match own {
            true => "Row".to_owned(),
            false => format!("src/{}.{EXT}", error.module),
        };
        let place_of = done.row(&error.module, source, row(source, place));
        faults.push((format!("{file} {place_of}"), why));
        // Another equation is at fault. Put a hole in its place and look again.
        let mut text = source.clone();
        if !closed.close(&mut text, place) || own && written(&text, at) != written(source, at) {
            break;
        }
        *source = text;
    }
    Some(Placed {
        row: written(&next[module], at),
        here,
        faults,
        converted,
    })
}

/// How many bytes two texts share at their start, and then at their end.
fn shared(from: &str, to: &str) -> (usize, usize) {
    let same = |(a, b): &(u8, u8)| a == b;
    let head = from.bytes().zip(to.bytes()).take_while(same).count();
    let ends = from.bytes().rev().zip(to.bytes().rev());
    let most = from.len().min(to.len()) - head;
    (head, ends.take_while(same).count().min(most))
}

/// Where a place is after an edit of the same module.
fn moved(at: usize, edit: &Edit) -> usize {
    let (head, tail) = shared(&edit.from, &edit.to);
    let end = edit.start + edit.from.len();
    // An edit can hold a whole equation and change one row of it. Text that stays
    // keeps its place, and text that goes is where the change starts.
    if at <= edit.start + head {
        at
    } else if at + tail >= end {
        at + edit.to.len() - edit.from.len()
    } else {
        edit.start + head
    }
}

/// The clauses of a transition are no equations. Nothing here can close or respell them.
fn clauses(config: &str, module: &str) -> bool {
    manifest(config).is_ok_and(|manifest| {
        let mut operations = manifest.transitions.into_keys();
        operations.any(|op| op.split_once('.').is_some_and(|(name, _)| name == module))
    })
}

/// Several rules can apply to one line, one rule to many, and an equation that is wrong
/// says nothing about the next one. Apply every rewrite that needs no decision and put a
/// hole in place of every other fault, so that one refusal shows all of them. It says nothing
/// about what the Kit corrects itself, before this refusal or behind it.
fn settle(config: &str, done: &Corrections, target: Target, mut first: Diagnostic) -> Diagnostic {
    let written = done.text.clone();
    let module = first.module.clone();
    if let Some(holes) = crate::holes::reported(&first) {
        let placed = crate::holes::report(holes, &written, done);
        (first.message, first.details) = (placed.message, placed.details);
    }
    first = shown(config, done, &written, target, first);
    let (Some(before), false) = (written.get(&module), clauses(config, &module)) else {
        return first;
    };
    let certain = mechanical(&first).is_some();
    let plus = mechanical(&first).is_some_and(|all| all.iter().any(|edit| edit.from == "+"));
    let mut after = written.clone();
    // The same text with a hole for each equation at fault. Every place stays the same.
    let mut open = written.clone();
    let mut closed = crate::equations::Closed::default();
    let mut faults: Vec<Fault> = Vec::new();
    let mut at = first.offset as usize;
    let mut promised = Vec::new();
    let mut edits = mechanical(&first).map(<[Edit]>::to_vec);
    // The rewrite can be in another row than its fault, such as the header of the equation
    // or a row that it adds.
    let own = edits.iter().flatten().filter(|edit| edit.module == module);
    let start = |edit: &Edit| {
        let new = &edit.to.as_bytes()[shared(&edit.from, &edit.to).0..];
        edit.start + edit.to.len() - new.trim_ascii_start().len()
    };
    let mut written_at = own.map(start).min();
    let mut rewrite = None;
    // Where the rewrites are that the refusal has to name.
    let mut named: Vec<(String, std::ops::Range<usize>)> = Vec::new();
    let (mut silent, mut hidden) = (false, false);
    if !certain
        && !open
            .get_mut(&module)
            .is_some_and(|source| closed.close(source, at))
    {
        return first;
    }
    // shortcut: 64 checks. A project that needs more gets the rest in the next refusal.
    for _ in 0..64 {
        for edit in edits.take().into_iter().flatten() {
            for sources in [&mut after, &mut open] {
                let Some(source) = sources.get_mut(&edit.module) else {
                    return first;
                };
                edit.apply(source);
            }
            if edit.module == module {
                at = moved(at, &edit);
                rewrite = rewrite.map(|row| moved(row, &edit));
            }
            for fault in faults
                .iter_mut()
                .filter(|fault| fault.module == edit.module)
            {
                fault.at = moved(fault.at, &edit);
            }
            for (_, at) in named
                .iter_mut()
                .filter(|(module, _)| *module == edit.module)
            {
                *at = moved(at.start, &edit)..moved(at.end, &edit);
            }
            if !silent {
                let (head, tail) = shared(&edit.from, &edit.to);
                let end = edit.start + edit.to.len() - tail;
                named.push((edit.module, edit.start + head..end));
            }
        }
        // It is a place in the finished text, so its own edits do not move it.
        rewrite = rewrite.or(written_at.take());
        let mut error = match check_rules(config, &mut open.clone(), target) {
            Ok(app) => {
                if closed.is_empty() {
                    promised = broken_promise(&written, &app);
                }
                break;
            }
            Err(mut error) => match error.hidden.take() {
                Some(hidden) => *hidden,
                None if error.code == "P011" => break,
                None => error,
            },
        };
        // + joins text only if both sides are Strings. What an Int beside it means is a fault.
        let joins = |edit: &Edit| {
            named.iter().any(|(module, at)| {
                after[module][at.clone()] == *"<>"
                    && corrected::meets(&after, (module, at.start), (&edit.module, edit.start))
            })
        };
        edits = mechanical(&error).map(<[Edit]>::to_vec);
        let text = plus && error.code == "T001" && error.message.contains("String");
        if text && edits.iter().flatten().any(joins) {
            edits = None;
            error.message = error.message.more(crate::equations::explain::TEMPLATE);
        }
        if edits.is_some() {
            silent = !first.is_known() && error.how_known() == Known::Yes;
            hidden |= silent;
            continue;
        }
        let error = shown(config, done, &open, target, error);
        let asks = readings(&error).is_some();
        let place = error.offset as usize;
        // What a hole leaves open can break a rule about the whole program.
        let own = error.code.starts_with("P0")
            || matches!(
                error.code.as_str(),
                "T001" | "T006" | "T008" | "T009" | "E201" | "E203" | "A002"
            );
        let Some(source) = open
            .get_mut(&error.module)
            .filter(|_| own || closed.is_empty())
        else {
            break;
        };
        let caused = closed.causes(&error.module, source, &error);
        let goes_on = own && closed.close(source, place);
        if !caused {
            faults.push(Fault {
                module: error.module,
                at: place,
                code: error.code,
                message: error.message,
                open: asks,
            });
        }
        if !goes_on || faults.len() == 12 {
            break;
        }
    }
    faults.sort_by_key(|fault| (fault.module != module, fault.module.clone(), fault.at));
    let source = &after[&module];
    let row = crate::position(source, at).0;
    let row_of = |fault: &Fault| crate::position(&after[&fault.module], fault.at).0;
    // A row with another fault that no rewrite settles. The Kit refuses it, so do not suggest it.
    let same = |fault: &&Fault| {
        // One rewrite can write this row and the row of the fault.
        let row_at = |at: usize| crate::position(source, at).0;
        let both = |at: &std::ops::Range<usize>| {
            at.contains(&fault.at) && (row_at(at.start)..=row_at(at.end)).contains(&row)
        };
        let mut own = named.iter().filter(|(own, _)| *own == module);
        fault.module == module && (row_of(fault) == row || own.any(|(_, at)| both(at)))
    };
    if certain && let Some(i) = faults.iter().position(|fault| same(&fault)) {
        let fault = faults.remove(i);
        first.cause = None;
        // The row needs both repairs. The second one can hold the rows to choose from.
        first.message = match fault.open {
            true => first.message.and(fault.message),
            false => {
                // It can be a second mistake or come from the first one.
                let next = format!("With that corrected, this row still has {}:", fault.code);
                first.message.and(next).and("  ").nest(&fault.message)
            }
        };
        return with_faults(first, done, &after, &faults);
    }
    // A type that this row asks for can also fail where another row uses its equation.
    let follows = |fault: &Fault| {
        let other = (fault.module.as_str(), fault.at);
        fault.code == "T001" && corrected::meets(&after, (&module, at), other)
    };
    if certain && first.code == "T001" && faults.iter().any(follows) {
        let edits = mechanical(&first).unwrap_or_default();
        // What fails is the text that the Kit tried, and its author never sees that one.
        if edits.iter().any(|edit| edit.to.contains(":d")) {
            faults.retain(|fault| !follows(fault));
            first.message = first.message.more(crate::equations::explain::TEMPLATE);
        }
        first.cause = None;
        return with_faults(first, done, &after, &faults);
    }
    let faulty: Vec<_> = faults
        .iter()
        .map(|fault| (fault.module.clone(), row_of(fault)))
        .collect();
    let mut start = 1isize;
    let ranges = changes(before, source).into_iter().map(|(rows, text)| {
        let first = start + rows.start as isize;
        start += text.len() as isize - rows.len() as isize;
        first as usize..first as usize + text.len()
    });
    let ranges: Vec<_> = ranges.collect();
    let changed = |row: usize| ranges.iter().any(|rows| rows.contains(&row));
    let rewrite = rewrite.map(|at| crate::position(source, at).0);
    // The correction of another fault never stands beside this reason.
    let row = match rewrite.filter(|own| changed(*own) && !changed(row)) {
        Some(own) => own,
        None => row,
    };
    let line = source.lines().nth(row - 1).unwrap_or_default().trim();
    // Each row as it is, or nothing if one of them cannot be shown so.
    let mut others = Some(Message::from("Also replace"));
    let mut more = false;
    let mut finished = Message::row(line).map(|line| Message::from(" Write ").more(line));
    let rows_of = |first: Message, text: &[&str]| {
        let mut rows = text.iter().map(|row| Message::row(row));
        rows.try_fold(first, |all, row| Some(all.and(row?)))
    };
    let asks = |path: &str, row: usize| {
        let row_at = |at: usize| crate::position(&after[path], at).0;
        let mut own = named.iter().filter(|(module, _)| module == path);
        own.any(|(_, at)| (row_at(at.start)..=row_at(at.end.max(at.start + 1) - 1)).contains(&row))
    };
    let own = std::iter::once((&module, before));
    for (path, old) in own.chain(written.iter().filter(|(path, _)| **path != module)) {
        // How far a row of the finished file is from its old place.
        let mut moved = 0isize;
        for (rows, text) in changes(old, &after[path]) {
            let start = (rows.start as isize + moved) as usize + 1;
            moved += text.len() as isize - rows.len() as isize;
            let holds = |n: usize| (start..start + text.len()).contains(&n);
            if faulty.iter().any(|(p, n)| p == path && holds(*n)) {
                continue;
            }
            // The Kit corrects this row itself, so its author has nothing to do.
            if hidden && !asks(path, start) && !(start..start + text.len()).any(|n| asks(path, n)) {
                continue;
            }
            let place = |row: usize| done.row(path, old, row);
            let span = match rows.len() {
                0 => format!("after {}", place(rows.start)),
                1 => format!("{}", place(rows.start + 1)),
                _ => format!("{}-{}", place(rows.start + 1), place(rows.end)),
            };
            // The first line of the message holds this row. Print several as they stand.
            if certain && *path == module && holds(row) {
                if text.len() > 1 {
                    let block = rows_of(" Write".into(), &text);
                    finished = block.map(|block| block.and(format!("instead of {span}")));
                } else if rows.len() > 1 {
                    finished = finished.map(|line| line.more(format!(" instead of rows {span}")));
                }
                continue;
            }
            let file = match *path == module {
                true => String::new(),
                false => format!("src/{path}.{EXT} "),
            };
            more = true;
            others = others.and_then(|others| match text.as_slice() {
                [] => Some(others.and(format!("  {file}{span}: (remove)"))),
                [only] => {
                    let place = Message::from(format!("  {file}{span}: "));
                    Some(others.and(place.more(Message::row(only)?)))
                }
                several => rows_of(others.and(format!("  {file}{span}:")), several),
            });
        }
    }
    let Some((finished, others)) = finished.zip(others) else {
        first.message = first.message.and(
            "The row that replaces this one holds a character that cannot be shown. aivk repair PROJECT writes it.",
        );
        let options = vec![(String::new(), rows(&module, before, source))];
        let contract = json!({"here":"aivk repair writes the rows."});
        return first.because(Evidence::Edits {
            contract,
            options,
            known: Known::No,
        });
    };
    // A line has no spaces before it, so it says nothing about a row that only moves.
    let old = crate::position(before, first.offset as usize).0;
    let moves = before
        .lines()
        .nth(old - 1)
        .is_some_and(|old| old.trim() == line);
    let alone = before.lines().count() == source.lines().count();
    // The header says another type than the body gives, and only the author knows which is right.
    if certain && changed(row) && !(moves && alone) && promised.is_empty() {
        first.message = first.message.more(finished);
    }
    if more {
        first.message = first.message.and(others);
    }
    for line in promised {
        first.message = first.message.and(line);
    }
    first = with_faults(first, done, &after, &faults);
    if !certain {
        return first;
    }
    let asked: Vec<_> = faults.iter().filter(|fault| fault.open).collect();
    let mut rows = rows(&module, before, source);
    if hidden && before.lines().count() == source.lines().count() {
        rows.retain(|edit| asks(&module, crate::position(before, edit.start).0));
    }
    if !asked.is_empty() {
        // An edit of a row that has several readings would take their evidence away.
        let asks = |edit: &Edit| {
            let row = crate::position(before, edit.start).0;
            let own = |fault: &&&Fault| fault.module == module && row_of(fault) == row;
            asked.iter().any(|fault| own(&fault))
        };
        if before.lines().count() != source.lines().count() {
            return first;
        }
        rows.retain(|edit| !asks(edit));
    }
    let contract = match moves && alone {
        true => json!({"here":"aivk repair writes the row."}),
        false => json!({"line":line}),
    };
    first.because(Evidence::Edits {
        contract,
        options: vec![(String::new(), rows)],
        known: Known::No,
    })
}

/// Name every other fault with its line in the source that the author has.
fn with_faults(
    mut first: Diagnostic,
    done: &Corrections,
    after: &BTreeMap<String, String>,
    faults: &[Fault],
) -> Diagnostic {
    let mut groups: Vec<(&Fault, Vec<String>)> = Vec::new();
    for fault in faults {
        let new = &after[&fault.module];
        let own = done.row(&fault.module, new, crate::position(new, fault.at).0);
        let file = match fault.module == first.module {
            true => String::new(),
            false => format!(" of src/{}.{EXT}", fault.module),
        };
        let place = format!("line {own}{file}");
        // Several equations can have the same fault.
        let same = |group: &&mut (&Fault, Vec<String>)| {
            (&group.0.code, &group.0.message) == (&fault.code, &fault.message)
        };
        match groups.iter_mut().find(same) {
            Some((_, places)) => places.push(place),
            None => groups.push((fault, vec![place])),
        }
    }
    let said = first.message.clone();
    for (fault, places) in groups {
        let place = format!("Also {} on {}: ", fault.code, places.join(", "));
        let place = Message::from(place);
        first.message = first.message.and(match fault.message == said {
            true => place.more("the same."),
            false => place.nest(&fault.message),
        });
    }
    first
}

/// A header can write the type of its result, which Aiv infers. If the two differ,
/// the author expects something else than what the finished rows do.
fn broken_promise(written: &BTreeMap<String, String>, app: &Checked) -> Vec<Message> {
    let mut out = Vec::new();
    for (module, ast) in &app.modules {
        let Some(source) = written.get(module) else {
            continue;
        };
        for (name, expected) in crate::equations::types::results(module, source) {
            let functions = ast.definitions.functions.iter();
            let mut own = functions.filter(|f| f.name.as_ref().is_some_and(|(_, n)| *n == name));
            let Some(fun) = own.next() else { continue };
            let mut printer = aiv_core::type_::printer::Printer::new(&ast.names);
            let given = html::plain(&fun.return_type);
            let given = printer.print_type(&given).to_string();
            // The author can write a module before the type.
            let plain = |text: &str| -> String {
                let text: String = text.split_whitespace().collect();
                let words = text.split_inclusive(['(', ')', ',', '>']);
                words
                    .map(|word| word.rsplit('.').next().unwrap_or(word))
                    .collect()
            };
            let variable = expected.trim().bytes().all(|b| b.is_ascii_lowercase());
            if !variable && plain(&given) != plain(&expected) {
                let line = format!("{name} gives {given}, and its header says {expected}.");
                out.push(line.into());
            }
        }
    }
    out
}

/// Each group of rows that changes, counted from zero, and what replaces it.
fn changes<'a>(before: &'a str, after: &'a str) -> Vec<(std::ops::Range<usize>, Vec<&'a str>)> {
    if before == after {
        return Vec::new();
    }
    let old: Vec<_> = before.lines().collect();
    let new: Vec<_> = after.lines().collect();
    let mut same = Same::default();
    same.between((0, &old), (0, &new), true);
    let mut found: Vec<(std::ops::Range<usize>, Vec<&str>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (row, other) in same.rows.into_iter().chain([(old.len(), new.len())]) {
        let (rows, text) = (i..row, &new[j..other]);
        match rows.len() == text.len() {
            // As many rows as before replace each other one by one.
            true => found.extend(
                rows.zip(text)
                    .map(|(row, text)| (row..row + 1, vec![*text])),
            ),
            false => found.push((rows, text.to_vec())),
        }
        (i, j) = (row + 1, other + 1);
    }
    found
}

/// The rows that two texts share, in order.
#[derive(Default)]
struct Same {
    rows: Vec<(usize, usize)>,
    /// How many pairs of rows a table compared.
    #[cfg(test)]
    pairs: usize,
}

impl Same {
    // A table compares each row of one part with each row of the other. A larger part is cut
    // at the rows that it has once, so the work grows with the rows and not with their square.
    const TABLE: usize = 250_000;

    /// `cut` tells whether a part that is too large can still be cut.
    fn between(&mut self, old: (usize, &[&str]), new: (usize, &[&str]), cut: bool) {
        let ((i, old), (j, new)) = (old, new);
        let same = |(a, b): &(&&str, &&str)| a == b;
        let head = old.iter().zip(new).take_while(same).count();
        let (old, new) = (&old[head..], &new[head..]);
        let tail = old.iter().rev().zip(new.iter().rev());
        let tail = tail.take_while(same).count();
        let (rest, more) = (&old[..old.len() - tail], &new[..new.len() - tail]);
        self.rows.extend((0..head).map(|n| (i + n, j + n)));
        let (i, j) = (i + head, j + head);
        if rest.len() * more.len() <= Self::TABLE {
            self.table((i, rest), (j, more));
        } else if cut {
            let (mut a, mut b) = (0, 0);
            for (row, other) in once(rest, more) {
                self.between((i + a, &rest[a..row]), (j + b, &more[b..other]), false);
                self.rows.push((i + row, j + other));
                (a, b) = (row + 1, other + 1);
            }
            self.between((i + a, &rest[a..]), (j + b, &more[b..]), false);
        }
        let ends = (0..tail).map(|n| (i + rest.len() + n, j + more.len() + n));
        self.rows.extend(ends);
    }

    /// The longest common part tells which rows stay.
    fn table(&mut self, (start, old): (usize, &[&str]), (other, new): (usize, &[&str])) {
        #[cfg(test)]
        {
            self.pairs += old.len() * new.len();
        }
        if old.is_empty() || new.is_empty() {
            return;
        }
        let mut common = vec![vec![0usize; new.len() + 1]; old.len() + 1];
        for i in (0..old.len()).rev() {
            for j in (0..new.len()).rev() {
                common[i][j] = match old[i] == new[j] {
                    true => common[i + 1][j + 1] + 1,
                    false => common[i + 1][j].max(common[i][j + 1]),
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < old.len() && j < new.len() {
            if old[i] == new[j] {
                self.rows.push((start + i, other + j));
                (i, j) = (i + 1, j + 1);
            } else if common[i + 1][j] >= common[i][j] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
}

/// The rows that each text has exactly once, as many as keep their order in both.
fn once(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let places = |rows: &[&str]| {
        let mut found = std::collections::HashMap::new();
        for (at, row) in rows.iter().enumerate() {
            let place = found.entry(row.to_string());
            place.and_modify(|place| *place = None).or_insert(Some(at));
        }
        found
    };
    let (own, others) = (places(old), places(new));
    let both = old.iter().enumerate().filter_map(|(at, row)| {
        own.get(*row).copied().flatten()?;
        Some((at, others.get(*row).copied().flatten()?))
    });
    let both: Vec<_> = both.collect();
    // The last row of the shortest way of each length, and what stands before each row.
    let mut ways: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(both.len());
    for (n, (_, other)) in both.iter().enumerate() {
        let length = ways.partition_point(|way| both[*way].1 < *other);
        before.push(length.checked_sub(1).map(|length| ways[length]));
        match ways.get_mut(length) {
            Some(way) => *way = n,
            None => ways.push(n),
        }
    }
    let way = std::iter::successors(ways.last().copied(), |n| before[*n]);
    let mut kept: Vec<_> = way.map(|n| both[n]).collect();
    kept.reverse();
    kept
}

/// The rows that differ, from the last one. If a rewrite joined rows, the edit covers
/// everything between the first and the last difference.
fn rows(module: &str, before: &str, after: &str) -> Vec<Edit> {
    let old: Vec<_> = before.split_inclusive('\n').collect();
    let new: Vec<_> = after.split_inclusive('\n').collect();
    let edit = |start, from: String, to: String| Edit {
        module: module.into(),
        start,
        from,
        to,
        why: None,
    };
    if old.len() != new.len() {
        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let rest = (&old[same..], &new[same..]);
        let tail = rest.0.iter().rev().zip(rest.1.iter().rev());
        let tail = tail.take_while(|(a, b)| a == b).count();
        let start = old[..same].concat().len();
        let from = old[same..old.len() - tail].concat();
        return vec![edit(start, from, new[same..new.len() - tail].concat())];
    }
    let mut start = 0;
    let mut edits = Vec::new();
    for (old, new) in old.into_iter().zip(new) {
        if old != new {
            edits.push(edit(start, old.into(), new.into()));
        }
        start += old.len();
    }
    edits.reverse();
    edits
}

/// A module that exists needs an entry in a form, and the refusal names it.
fn importable(error: Diagnostic, config: &str) -> Diagnostic {
    let Some(name) = crate::repair::unknown_module(&error).map(str::to_owned) else {
        return error;
    };
    let Ok(Manifest {
        modules, outbound, ..
    }) = manifest(config)
    else {
        return error;
    };
    let module = error.module.clone();
    let Some(policy) = modules.get(&module) else {
        return error;
    };
    if outbound.contains_key(&name) {
        return error.importing(&["modules", &module, "grants", &format!("Http<{name}>")]);
    }
    // A source in Aiv has its answer. See equations::explain.
    if !error.message.starts_with("Unknown module") {
        return error;
    }
    let kit = library().map(|(path, _)| path);
    let own = modules.keys().map(String::as_str);
    let named = |path: &&str| {
        path.rsplit('/').next() == Some(&name)
            && !path.contains("internal")
            && *path != module
            && !policy.imports.contains(*path)
    };
    let found: Vec<_> = kit.chain(own).filter(named).collect();
    match found[..] {
        [path] => error.importing(&["modules", &module, "imports", path]),
        _ => error,
    }
}

fn check_once(
    config: &str,
    sources: &mut BTreeMap<String, String>,
    target: Target,
) -> Result<Checked, Diagnostic> {
    let spec = manifest(config)?;
    if target.is_javascript() {
        validate_client(&spec)?;
    }
    let Manifest {
        external,
        outbound,
        dispatch,
        access,
        web,
        kinds,
        pages,
        acts,
        people,
        entry,
        mut modules,
        transitions,
        intent,
        inputs,
        design,
        postgres,
        encryption,
    } = spec;
    // Bind all modules (including helpers) before lowering equations. The
    // byte-exact manifest and sorted source map make a rule change a new
    // explicit deployment decision, independently of storage compatibility.
    let rule = web.as_ref().filter(|w| !w.records.is_empty()).map(|web| {
        let bound = match pages {
            Some(_) => serde_json::to_string(&deciding(&entry, &modules, web, config, sources)),
            None => serde_json::to_string(&("aiv/records/v1", config, &*sources)),
        };
        runtime::shape_id(&bound.unwrap())
    });
    let bind = |app: &mut Checked, web: Option<aiv_transition::Web>| -> Result<(), Diagnostic> {
        let paged = pages.is_some();
        app.gate = access
            .as_ref()
            .map(|a| crate::access::check(app, a.clone(), web.as_ref(), paged))
            .transpose()?;
        if let Some(delivery) = &app.dispatch {
            crate::delivery::check(app, delivery)?;
        }
        crate::outbound::validate(
            &app.outbound,
            &app.mode,
            encryption.as_ref(),
            app.dispatch.is_some(),
        )?;
        let distributed = web.as_ref().is_some_and(|web| !web.shards.is_empty());
        let backups = postgres.as_ref().and_then(|own| own.backup_days);
        app.storage = crate::database::storage(&app.mode, encryption, postgres, distributed)?;
        if let Some(web) = web {
            if app.dispatch.is_some() {
                crate::delivery::served(&web)?;
            }
            app.web = Some(crate::web::check(app, web, rule)?);
        }
        match kinds.is_empty() {
            true => app.kinds.extend(crate::kinds::of_file(app)),
            false => {
                let paged = pages.is_some();
                let days = people.clone().unwrap_or_default().erase_days;
                (app.kinds, app.rows) = crate::kinds::check(app, &kinds, paged, (days, backups)).map(|(all, rows)| (all, Some(rows)))?;
            }
        }
        app.manifest_hash = runtime::shape_id(config);
        app.design = design.clone();
        app.external = crate::external::validate(
            app,
            external.as_ref().map_or("strict", |e| e.policy.as_str()),
        )?;
        Ok(())
    };
    // The type and its contract, and then the links that the source could mean only so.
    let paged = |app: &mut Checked, sources: &BTreeMap<String, String>| {
        if app.holes.is_empty() {
            let asked = acts.as_ref().map(|spec| {
                let page = pages.as_ref().map(|site| site.module.as_str());
                crate::acts::check(app, spec, page)
            });
            app.acts = asked.transpose()?;
            let site = pages.as_ref().map(|spec| crate::pages::check(app, spec));
            app.pages = site.transpose()?;
            crate::pages::asks(app)?;
            crate::pages::meant(app, app.pages.as_ref(), sources)?;
            crate::acts::forms(app)?;
        }
        Ok::<_, Diagnostic>(())
    };
    let profile = Profile::Aiv(
        crate::inputs::parse(inputs, &modules, sources)?,
        access.as_ref(),
        web.as_ref(),
        &kinds,
        &outbound,
        dispatch.as_ref(),
        pages.as_ref(),
        acts.as_ref(),
    );
    if transitions.is_empty() {
        let mut app = check_modules_inner(entry, modules, sources, profile, false, target)?;
        bind(&mut app, web)?;
        paged(&mut app, sources)?;
        app.intent = intent;
        crate::describe::validate(&app)?;
        return Ok(app);
    }
    // Keep diagnostic excerpts, focus and fill in the original coordinate space.
    // The full generated function passes the ordinary type and effect checks.
    let mut generated = sources.clone();
    for (operation, schema) in &transitions {
        let (module, name) = operation.split_once('.').expect("validated operation");
        let body = generated.get_mut(module).ok_or_else(|| {
            Diagnostic::project("A005", format!("Missing transition module {module}."))
                .declared(&["transitions", operation], source_of(module))
        })?;
        *body = schema.compile(module, name, body)?;
        if let Some(policy) = modules.get_mut(module) {
            policy.generated = true;
        }
    }
    let mut app = check_modules(entry, modules, &mut generated, profile)?;
    bind(&mut app, web)?;
    paged(&mut app, &generated)?;
    app.transitions = transitions;
    Ok(app)
}

/// What a rule can depend on in a program with pages: the forms and the sources without the ones
/// that only the pages use. A page and its look decide nothing, so nobody has to activate new ones.
fn deciding(
    entry: &str,
    modules: &BTreeMap<String, Policy>,
    web: &aiv_transition::Web,
    config: &str,
    sources: &BTreeMap<String, String>,
) -> (&'static str, String, BTreeMap<String, String>) {
    let families = web.records.values().flat_map(|family| {
        let named = [Some(&family.create), family.capacity.as_ref(), family.units.as_ref()];
        named.into_iter().flatten().chain(family.update.values())
    });
    let operations = web.post.values().chain(families);
    let mut open: Vec<&str> = operations.filter_map(|name| Some(name.split_once('.')?.0)).collect();
    open.push(entry);
    let mut kept = BTreeSet::new();
    while let Some(module) = open.pop() {
        if kept.insert(module)
            && let Some(policy) = modules.get(module)
        {
            open.extend(policy.imports.iter().map(String::as_str));
        }
    }
    let mut forms: toml::Table = config.parse().expect("forms that were read before");
    forms.remove("pages");
    forms.remove("design");
    if let Some(toml::Value::Table(own)) = forms.get_mut("modules") {
        own.retain(|name, _| kept.contains(name));
    }
    let own = sources.iter().filter(|(name, _)| kept.contains(name.as_str()));
    let own = own.map(|(name, text)| (name.clone(), text.clone())).collect();
    ("aiv/records/v1 with pages", forms.to_string(), own)
}

/// The store of a kind of record needs the types of its fields. A module that has them, or that
/// one of those needs, gets the type of a key from the module that has nothing else.
fn key_modules(records: &[resources::Record], parsed: &mut BTreeMap<String, UntypedModule>) {
    use aiv_core::ast::Definition;
    let stores: BTreeSet<_> = records.iter().map(|record| format!("{}{}", resources::PREFIX, record.name)).collect();
    let mut open: Vec<_> = stores.iter().cloned().collect();
    let mut below = BTreeSet::new();
    while let Some(name) = open.pop() {
        let Some(ast) = parsed.get(&name) else { continue };
        let needs = ast.dependencies(Target::Erlang).into_iter().map(|(name, _)| name.to_string());
        for need in needs.filter(|need| !need.starts_with("aiv/")) {
            if below.insert(need.clone()) {
                open.push(need);
            }
        }
    }
    for name in below {
        let Some(ast) = parsed.get_mut(&name) else { continue };
        for item in &mut ast.definitions {
            if let Definition::Import(import) = &mut item.definition
                && stores.contains(import.module.as_str())
                && let Some(kind) = import.module.strip_prefix(resources::PREFIX)
            {
                import.module = format!("{}{kind}", resources::KEYS).into();
            }
        }
    }
}

fn source_of(module: &str) -> serde_json::Value {
    json!({"file":format!("src/{module}.{EXT}")})
}

pub fn check_modules(
    entry: String,
    policies: BTreeMap<String, Policy>,
    sources: &mut BTreeMap<String, String>,
    profile: Profile<'_>,
) -> Result<Checked, Diagnostic> {
    check_modules_inner(entry, policies, sources, profile, false, Target::Erlang)
}

pub(crate) fn check_modules_inner(
    entry: String,
    policies: BTreeMap<String, Policy>,
    sources: &mut BTreeMap<String, String>,
    profile: Profile<'_>,
    compiler_runtime: bool,
    target: Target,
) -> Result<Checked, Diagnostic> {
    let mut holes = Vec::new();
    match infer_modules(
        entry,
        policies,
        sources,
        profile,
        compiler_runtime,
        target,
        &mut holes,
    ) {
        // The role of a program depends on types that a hole leaves open.
        Err(error) if !holes.is_empty() && mechanical(&error).is_none() => {
            let mut report = crate::holes::report(&holes, sources, &Default::default());
            report.hidden = Some(Box::new(error));
            Err(report)
        }
        Ok(app) => Ok(Checked { holes, ..app }),
        error => error,
    }
}

fn infer_modules(
    entry: String,
    mut policies: BTreeMap<String, Policy>,
    sources: &mut BTreeMap<String, String>,
    profile: Profile<'_>,
    compiler_runtime: bool,
    target: Target,
    holes: &mut Vec<Hole>,
) -> Result<Checked, Diagnostic> {
    let mut contracts = Effects::new();
    let is_gleam = matches!(profile, Profile::Gleam(_));
    let private = policies
        .values()
        .any(|p| p.imports.contains(privacy::MODULE));
    if private && is_gleam {
        return Err(Diagnostic::project(
            "P410",
            "The protected reply entry requires the Aiv host.",
        ));
    }
    let needs_machine = declares_machine(&policies);
    if !cfg!(feature = "native") && needs_machine {
        return Err(Diagnostic::project(
            "N001",
            "Machine requires a Kit built with the native feature.",
        ));
    }
    let has_adapters = policies
        .values()
        .any(|p| p.imports.iter().any(|i| i.starts_with("aiv/external/")));
    if needs_machine && has_adapters {
        return Err(Diagnostic::project(
            "N001",
            "Machine programs cannot import BEAM adapters.",
        ));
    }
    if is_gleam && has_adapters {
        return Err(Diagnostic::project(
            "X105",
            "External adapters require an Aiv program.",
        ));
    }
    let access = match profile {
        Profile::Aiv(_, access, ..) => access,
        Profile::Gleam(_) => None,
    };
    let no_kinds = BTreeMap::new();
    let mut kinds = &no_kinds;
    let mut web = None;
    let mut inputs = crate::inputs::Contracts::new();
    let none = crate::outbound::Destinations::new();
    let mut destinations = &none;
    let mut dispatch = None;
    let (mut paged, mut asked) = (None, None);
    match profile {
        Profile::Gleam(sidecar) => contracts = sidecar,
        Profile::Aiv(contracts, _, config, own, approved, queued, pages, acts) => {
            (paged, asked, kinds) = (pages, acts, own);
            inputs = contracts;
            web = config;
            destinations = approved;
            dispatch = queued;
        }
    }
    let guarded = access.is_some() || !kinds.is_empty();
    let records = resources::records(access, web, kinds);
    if let Some(name) = policies.keys().find(|name| name.starts_with("aiv/")) {
        return Err(Diagnostic::project(
            "A005",
            format!("Missing or reserved module · {name}"),
        ));
    }
    if !is_gleam {
        policies.keys().try_for_each(|name| base::taken(name))?;
    }
    let clients = crate::outbound::install(&mut policies, destinations)?;
    let mut stores = resources::expand(&mut policies)?;
    let mut names = Index::default();
    if !is_gleam {
        base::bring(&mut policies, sources);
        names = Index::build(sources, &policies, destinations, &records)?;
        let own = kinds.values().filter_map(|kind| kind.web.as_ref());
        let routes = web.iter().flat_map(|web| web.routes()).chain(own.flat_map(|web| web.routes()));
        for (module, function, selection) in routes {
            if let Some(source) = sources.get(module) {
                names.view(module, source, function, selection, inputs.get(module))?;
            }
        }
    }
    let mut parsed = BTreeMap::new();
    Held::all(|held| {
        for (name, src) in sources.iter() {
            let policy = policies.get(name).ok_or_else(|| {
                Diagnostic::at(
                    "A001",
                    name,
                    0,
                    format!("The module {name} has no form, so it may do nothing."),
                )
                .unapproved(&["modules", name, &used(name, &entry, sources)])
            })?;
            let read = |source: &str| {
                crate::equations::parse(name, source, policy, inputs.get(name), &names)
            };
            let laid_out = |error| crate::equations::laid_out(error, src, |next| read(next).err());
            let ast = if is_gleam {
                gleam::parse(name, src)?
            } else if policy.generated {
                let pure = policy
                    .exports
                    .iter()
                    .map(|op| (format!("{name}.{op}"), BTreeSet::new()));
                contracts.extend(pure);
                backend::parse_aiv(name, src)?
            } else {
                match held.pass(read(src).map_err(laid_out))? {
                    Some(Some((ast, rows))) => {
                        contracts.extend(rows);
                        ast
                    }
                    Some(None) => {
                        let types = crate::equations::canonical::declared_types;
                        let Some(ast) = held.pass(types(name, src, &names, policy))? else {
                            continue;
                        };
                        ast
                    }
                    None => continue,
                }
            };
            for (dep, span) in ast.dependencies(target) {
                let own = [crate::loops::MODULE, crate::equations::forms::MODULE];
                if !own.contains(&dep.as_str()) && !policy.imports.contains(dep.as_str()) {
                    return Err(Diagnostic::at(
                        "A002",
                        name,
                        span.start,
                        format!(
                            "{name} uses {dep} and its contract does not import it. It imports {}.",
                            allowed(&policy.imports)
                        ),
                    )
                    .unapproved(&["modules", name, "imports", dep.as_str()]));
                }
            }
            parsed.insert(name.clone(), ast);
        }
        Ok(())
    })?;
    let fields = !is_gleam && policies.values().any(|p| p.imports.contains(base::MODULE));
    if fields {
        parsed.insert(base::MODULE.to_owned(), base::parse()?);
        sources.insert(base::MODULE.to_owned(), base::SOURCE.to_owned());
    }
    for (name, src) in [
        (crate::loops::MODULE, crate::loops::SOURCE),
        (crate::equations::forms::MODULE, crate::equations::forms::SOURCE),
    ] {
        let uses = |ast: &aiv_core::ast::UntypedModule| {
            let mut all = ast.dependencies(target).into_iter();
            all.any(|(dep, _)| dep == name)
        };
        if parsed.values().any(uses) {
            parsed.insert(name.to_owned(), backend::parse(name, src)?);
            sources.insert(name.to_owned(), src.to_owned());
        }
    }
    let uses_flow = policies.values().any(|p| p.imports.contains("aiv/flow"));
    if uses_flow {
        let name = "aiv/flow";
        let src = FLOW;
        parsed.insert(name.to_string(), backend::parse(name, src)?);
        sources.insert(name.to_string(), src.to_string());
    }
    if uses_flow || policies.values().any(|p| p.imports.contains("aiv/dict")) {
        let name = "aiv/dict";
        let src = DICT;
        parsed.insert(name.to_string(), backend::parse(name, src)?);
        sources.insert(name.to_string(), src.to_string());
    }
    let uses_protocol = policies
        .values()
        .any(|p| p.imports.contains(crate::protocol::MODULE));
    // The unexported primitive namespace is reserved for embedded Aiv source.
    // Application code can only use the explicitly effect-checked module.
    #[cfg(feature = "native")]
    if compiler_runtime {
        let name = "aiv/internal/machine";
        let src = include_str!("../../../runtime/native/machine.gleam");
        parsed.insert(name.into(), backend::parse(name, src)?);
        sources.insert(name.into(), src.into());
    }
    let machine = compiler_runtime || policies.values().any(|p| p.imports.contains("aiv/machine"));
    for (name, src) in runtime::BUILTINS {
        if !(policies.values().any(|p| p.imports.contains(*name))
            || machine && *name == "aiv/json"
            || uses_protocol && *name == "aiv/tx"
            || fields && *name == "aiv/html"
            // On takes a set of colors, even in a module that only imports the styles.
            || *name == "aiv/colors" && policies.values().any(|p| p.imports.contains("aiv/style"))
            // The field of a date has its type.
            || *name == "aiv/day" && (fields || policies.values().any(|p| p.imports.contains("aiv/html"))))
        {
            continue;
        }
        let words = runtime::WORDS.iter().find(|(word, _)| word == name);
        let src = match words {
            Some((_, words)) if !is_gleam => words,
            _ => src,
        };
        sources.insert(name.to_string(), src.to_string());
        parsed.insert(
            name.to_string(),
            crate::backend::parse(name, src)?,
        );
    }
    for resource in &stores {
        let name = format!("{}{resource}", resources::PREFIX);
        let source = names.store(resource);
        parsed.insert(name.clone(), backend::parse(&name, &source)?);
        sources.insert(name, source);
    }
    // Only whoever imports a store can name the key of its records.
    let named = |path: &str| path.strip_prefix(resources::KEYS).is_some_and(|kind| stores.iter().any(|store| store == kind));
    for (name, source) in names.keys().filter(|(path, _)| named(path)) {
        parsed.insert(name.clone(), backend::parse(name, source)?);
        sources.insert(name.clone(), source.clone());
    }
    for client in &clients {
        let name = format!("{}{client}", crate::outbound::PREFIX);
        let source = crate::outbound::source(client, &destinations[client]);
        parsed.insert(name.clone(), backend::parse(&name, &source)?);
        sources.insert(name, source);
    }
    if !policies.contains_key(&entry) {
        let form = if kinds.is_empty() { access.is_some() } else { true };
        let why = match valid_name(&entry) {
            true if form => format!(
                "The form contracts/access/{entry}.aivf has its rule in main of src/{entry}.{EXT}, which does not exist or has no form."
            ),
            true => format!(
                "The program starts in {entry}, and src/{entry}.{EXT} does not exist or has no form."
            ),
            false => format!("The entry {entry:?} in {MANIFEST} is no name of a module."),
        };
        return Err(Diagnostic::project("A005", why).declared(
            &["entry"],
            json!({"modules":policies.keys().collect::<Vec<_>>()}),
        ));
    }
    for resource in once::install(&mut policies, &mut contracts, &mut stores)? {
        let name = format!("{}{resource}", once::PREFIX);
        let source = once::source(&resource);
        parsed.insert(name.clone(), backend::parse(&name, &source)?);
        sources.insert(name, source);
    }
    for (name, policy) in &policies {
        if !parsed.contains_key(name) {
            return Err(Diagnostic::project(
                "A005",
                format!(
                    "contracts/modules/{name}.aivf is about src/{name}.{EXT}, which does not exist. Write that file or remove the form."
                ),
            )
            .declared(&["modules", name], source_of(name)));
        }
        for dep in &policy.imports {
            if !parsed.contains_key(dep) {
                return Err(Diagnostic::project(
                    "A005",
                    match dep.strip_prefix("aiv/") {
                        // Nobody outside the Kit can add one of its modules.
                        Some(_) if !is_gleam => {
                            let library: BTreeSet<_> = library().map(|(name, _)| name).collect();
                            let library = Vec::from_iter(library).join(", ");
                            let text = match dep.as_str() {
                                "aiv/int" | "aiv/string" => {
                                    " A template writes an Int, as in f\"$n:d\"."
                                }
                                _ => "",
                            };
                            format!(
                                "The Kit has no module {dep}.{text} It has {library}, and {}NAME or {}NAME for a store that you name.",
                                resources::PREFIX,
                                once::PREFIX
                            )
                        }
                        _ => format!("The contract of {name} imports {dep}, and the project has no module {dep}."),
                    },
                )
                .declared(
                    &["modules", name, "imports", dep],
                    json!({"modules":policies.keys().filter(|m| *m != name).collect::<Vec<_>>()}),
                ));
            }
        }
        for operation in policy.calls.iter().flatten() {
            let valid = operation.split_once('.').is_some_and(|(target, function)| {
                policy.imports.contains(target)
                    && policies
                        .get(target)
                        .is_some_and(|p| p.exports.contains(function))
            });
            if !valid {
                return Err(Diagnostic::project(
                    "A010",
                    format!(
                        "The contract of {name} lets it call {operation}, which no module in its imports exports."
                    ),
                )
                .declared(
                    &["modules", name, "calls", operation],
                    json!({"operation":"an export of a module listed in imports"}),
                ));
            }
        }
    }

    if let Some(config) = web.filter(|w| !w.reads.is_empty()) {
        crate::web::project(&entry, &mut parsed, &config.routes())?;
    }
    for (name, kind) in kinds {
        if let Some(config) = kind.web.as_ref().filter(|web| !web.reads.is_empty()) {
            crate::web::project(name, &mut parsed, &config.routes())?;
        }
    }
    key_modules(&records, &mut parsed);
    let order = order(&parsed, target)?;
    let bare = names.bare(&parsed, &policies);
    let vote = !is_gleam
        && !private
        && contracts
            .get(&format!("{entry}.main"))
            .is_some_and(BTreeSet::is_empty);
    // The host gives the key and the stored value their types.
    let pure = |name: &str| contracts.get(&format!("{name}.main")).is_some_and(BTreeSet::is_empty);
    // Each kind of record has a rule of its own.
    let others: BTreeSet<_> = kinds.keys().map(String::as_str).filter(|name| **name != *entry && pure(name)).collect();
    let rules = || std::iter::once(entry.as_str()).filter(|_| vote).chain(others.iter().copied());
    let mut given = Vec::new();
    for name in rules() {
        if let (Some(ast), Some(source)) = (parsed.get(name), sources.get(name)) {
            given.extend(annotations::needless(name, source, ast, &crate::inputs::given(ast, source)));
        }
    }
    for (function, takes) in crate::pages::given(paged, asked) {
        let home = paged.map_or("", |spec| spec.module.as_str());
        let (module, name) = function.split_once('.').expect("a judged name");
        if policies.get(module).is_some_and(|own| own.imports.contains(home))
            && let Some(ast) = parsed.get_mut(module)
            && let Some(place) = crate::inputs::bind_page(ast, name, takes, home)
            && let Some(source) = sources.get(module)
        {
            given.extend(annotations::needless(module, source, ast, &[place]));
        }
    }
    let mixed = if vote {
        parsed.get_mut(&entry).and_then(crate::inputs::bind_vote)
    } else {
        None
    };
    for name in others.iter().copied() {
        parsed.get_mut(name).and_then(crate::inputs::bind_vote);
    }
    let explain_vote = |mut error: Diagnostic| {
        if let Some(span) = mixed
            && (error.code == "D004" || (error.module == entry && span.contains(error.offset)))
        {
            if error.module.is_empty() {
                error.module = entry.clone();
                error.offset = span.start;
            }
            error.message = std::mem::take(&mut error.message).and(
                "To derive the key and previous value types, annotate only the second parameter of main.",
            );
        }
        error
    };
    let narrow = policies.values().any(|p| p.imports.contains("aiv/machine"));
    // The loader reserves aiv/ for the compiler, including generated stores.
    let (inferred, mut needless) = backend::infer(
        &order,
        parsed,
        sources,
        target,
        (!is_gleam).then_some(&bare),
        &crate::pages::conversions(&policies, paged, asked),
    )
    .map_err(
        |error| match (policies.get(&error.module), sources.get(&error.module)) {
            (Some(_), Some(source)) if !is_gleam => {
                // Every place that the types show at once. A call can come before the equation
                // that needs the correction.
                let others = error.cause.as_ref().map(|cause| &cause.others);
                let all = std::iter::once(&error).chain(others.into_iter().flatten());
                let unsure = crate::equations::explain::unsure(source, all.clone());
                let explain = |mut error: Diagnostic| {
                    if unsure.contains(&error.offset) {
                        error.message = crate::equations::explain::NUMBERS.into();
                        return error;
                    }
                    let explained =
                        crate::equations::explain::explain(error, source, &names, &policies, narrow);
                    let page = policies.get(&explained.module);
                    let page = page.is_some_and(|own| own.imports.contains("aiv/html"));
                    html::told(explained, page)
                };
                let known = Held::all(|held| {
                    let known = all.map(|error| explain(error.copy()));
                    let known = known.filter(Diagnostic::is_known);
                    known.for_each(|error| held.hold(error));
                    Ok(())
                });
                known.err().unwrap_or_else(|| {
                    let mut first = error;
                    let others = first.cause.as_mut().map(|cause| std::mem::take(&mut cause.others));
                    let mut first = explain(first);
                    // `aivk repair` prints these too, so they need the same words.
                    if let Some(cause) = first.cause.as_mut() {
                        cause.others = others.into_iter().flatten().map(explain).collect();
                    }
                    first
                })
            }
            _ => error,
        },
    )
    .map_err(explain_vote)?;
    let known: BTreeSet<_> = needless.iter().map(|n| (n.cut.module.clone(), n.cut.start)).collect();
    let ruled: BTreeSet<_> = rules().map(str::to_owned).collect();
    let known = |n: &Needless| ruled.contains(&n.cut.module) && known.contains(&(n.cut.module.clone(), n.cut.start));
    needless.extend(given.into_iter().filter(|n| !known(n)));
    // The author did not write the annotations of a generated body.
    needless.retain(|n| !policies.get(&n.cut.module).is_some_and(|p| p.generated));
    // The loops are written into the modules that use them, and no program has their module.
    let (mut builtins, mut modules): (BTreeMap<_, _>, BTreeMap<_, _>) = inferred
        .into_iter()
        .filter(|(name, _)| ![crate::loops::MODULE, crate::equations::forms::MODULE].contains(&name.as_str()))
        .partition(|(name, _)| name.starts_with("aiv/"));
    crate::inputs::verify(&inputs, &modules)?;
    if !is_gleam {
        let written = modules
            .iter()
            .filter(|(name, _)| !policies[*name].generated);
        Held::all(|held| {
            for (name, ast) in written {
                held.pass(html::alone::check(name, &sources[name], ast))?;
                held.pass(crate::equations::canonical::typed(
                    name,
                    &sources[name],
                    ast,
                ))?;
                held.pass(html::blank(name, ast))?;
            }
            Ok(())
        })?;
        if builtins.contains_key(html::MODULE) {
            let base = builtins.get_mut(base::MODULE).into_iter();
            modules.values_mut().chain(base).for_each(html::alone::settle);
        }
    }
    let (effects, reachable, unnamed) = effects::analyze(&modules, &policies, &contracts, &stores)?;
    if !is_gleam {
        effects::uses(&modules, sources, &effects)?;
        for (name, ast) in &modules {
            crate::equations::endless::check(name, &sources[name], ast, &effects)?;
        }
        crate::equations::endless::circles(&modules, &effects)?;
        *holes = crate::holes::find(&modules);
    }
    if !clients.is_empty() {
        crate::outcome::check(&modules, &bare)?;
        crate::forms::check(&modules, &builtins, destinations, &bare)?;
    }
    let main = modules[&entry]
        .definitions
        .functions
        .iter()
        .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == "main") && f.publicity.is_public());
    let json = |t: &aiv_core::type_::Type| {
        t.named_type_name()
            .is_some_and(|(m, n)| m == "aiv/json" && n == "Value")
    };
    let pure = effects
        .get(&format!("{entry}.main"))
        .is_some_and(BTreeSet::is_empty);
    let mut vote_shape = None;
    let mode = match main {
        _ if private => {
            privacy::check(&entry, main, &modules, &effects, &contracts)?;
            Entry::Private
        }
        Some(f) if f.arguments.is_empty() => Entry::Console,
        None if paged.is_some() => Entry::Pages,
        Some(f) if guarded && pure && f.arguments.len() == 1 && f.return_type.is_bool() => {
            vote_shape = Some(crate::typed_vote::predicate(f, &modules)?);
            Entry::Transaction
        }
        Some(f)
            if pure
                && f.arguments.len() == 3
                && f.return_type
                    .named_type_name()
                    .is_some_and(|(m, n)| m == "aiv/tx" && n == "Decision") =>
        {
            vote_shape = Some(crate::typed_vote::schema(f, &modules).map_err(explain_vote)?);
            Entry::Transaction
        }
        Some(f)
            if pure
                && f.arguments.len() == 1
                && json(&f.arguments[0].type_)
                && json(&f.return_type) =>
        {
            Entry::Worker
        }
        Some(f)
            if pure
                && f.arguments.len() == 2
                && f.arguments.iter().all(|arg| json(&arg.type_))
                && f.return_type
                    .named_type_name()
                    .is_some_and(|(m, n)| m == "aiv/tx" && n == "Decision") =>
        {
            Entry::Transaction
        }
        _ => {
            let error = Diagnostic::at(
                "A009",
                &entry,
                0,
                "main fits no host. Its header is main, main request Value, main request Value previous Value or main key next Item prior, where Item is a type of the project. The last two return a Decision.",
            );
            return Err(if policies[&entry].exports.contains("main") {
                error
            } else {
                error.unapproved(&["modules", &entry, "exports", "main"])
            });
        }
    };
    // Reject even unused declarations before prepare can select any service components.
    if !compiler_runtime
        && (is_gleam || mode != Entry::Console || guarded || web.is_some())
        && needs_machine
    {
        return Err(Diagnostic::project(
            "N001",
            "Machine imports and grants require a standalone console program.",
        ));
    }
    if builtins.contains_key(crate::protocol::MODULE) {
        crate::protocol::verify(&entry, &modules, &effects)?;
    }
    Ok(Checked {
        corrections: Default::default(),
        needless,
        headers: vec![],
        named: vec![],
        nested: vec![],
        unnamed,
        holes: vec![],
        bundle: Default::default(),
        replies: Default::default(),
        external: Vec::new(),
        canonical: !is_gleam,
        bare,
        entry,
        mode,
        vote_shape,
        gate: None,
        web: None,
        kinds: Vec::new(),
        rows: None,
        pages: None,
        acts: None,
        statics: None,
        #[cfg(feature = "server")]
        findings: None,
        addresses: BTreeMap::new(),
        storage: None,
        outbound: destinations.clone(),
        dispatch: dispatch.cloned(),
        contracts: Default::default(),
        design: Default::default(),
        manifest_hash: String::new(),
        files: BTreeMap::new(),
        modules,
        effects,
        reachable,
        builtins,
        policies,
        transitions: BTreeMap::new(),
        intent: BTreeMap::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Same, changes};

    fn module(rows: usize) -> Vec<String> {
        (0..rows).map(|n| format!("v{n} n = n + {n}")).collect()
    }

    #[test]
    fn changes_name_the_rows_that_differ() {
        let before = "a\nb\nc\nd\n";
        assert!(changes(before, before).is_empty());
        assert_eq!(
            changes(before, "a\nx\nc\ny\n"),
            [(1..2, vec!["x"]), (3..4, vec!["y"])]
        );
        assert_eq!(changes(before, "a\nd\n"), [(1..3, vec![])]);
        assert_eq!(
            changes(before, "a\nb\nx\ny\nc\nd\n"),
            [(2..2, vec!["x", "y"])]
        );
        assert_eq!(changes("", "a\n"), [(0..0, vec!["a"])]);
    }

    /// The first and the last row change, so nothing at the ends is the same.
    #[test]
    fn the_work_for_changes_grows_with_the_rows() {
        for rows in [2_000, 20_000] {
            let old = module(rows);
            let mut new = old.clone();
            new[0] = "first".into();
            new[rows / 2] = "middle\nmore".into();
            new[rows - 1] = "last".into();
            let (before, after) = (old.join("\n"), new.join("\n"));
            let (from, to): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
            let mut same = Same::default();
            same.between((0, &from), (0, &to), true);
            assert!(same.pairs <= 1_000 * rows, "{} for {rows}", same.pairs);
            let found = changes(&before, &after);
            let half = rows / 2;
            let wanted = [
                (0..1, vec!["first"]),
                (half..half + 1, vec!["middle", "more"]),
                (rows - 1..rows, vec!["last"]),
            ];
            assert_eq!(found, wanted);
        }
    }
}
