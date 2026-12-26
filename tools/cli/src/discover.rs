//! Resolve small, read-only call inventories in the target operation's scope.
mod typed;

use crate::equations::html;
use crate::{
    Diagnostic, context, describe,
    operation::InterfaceType as Ty,
    project::{self, Checked},
};
use aiv_core::{
    ast::{TypedFunction, TypedModule},
    parse::lexer::string_to_keyword,
    type_::{self, printer::Printer},
};
use aiv_transition::{
    show::{self, Message, Name},
    shown,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(clap::Args)]
pub(crate) struct Query {
    /// Accept this parameter, field or type in any argument position.
    #[arg(long)]
    from: Option<String>,
    /// Match all arguments in order. Separate selectors by commas or use ().
    #[arg(long, conflicts_with = "from")]
    args: Option<String>,
    /// Require this return type (or the type of this parameter or field).
    #[arg(long)]
    to: Option<String>,
    /// Match a function or inspect a named constructor with ordered fields.
    #[arg(long)]
    name: Option<String>,
    /// List all authorized direct calls instead of matching the caller's parameters.
    #[arg(long, conflicts_with_all = ["from", "to", "args", "name"])]
    all: bool,
}

fn invalid(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("D003", message)
}

struct Scope<'a> {
    app: &'a Checked,
    caller: &'a str,
    params: BTreeMap<String, Ty>,
    qualifiers: BTreeMap<String, String>,
    spellings: BTreeMap<String, String>,
}

// An unused grant can point back into the current module. Importing it
// would create a cycle even though the checked project is acyclic.
fn dependents<'a>(app: &'a Checked, caller: &'a str) -> BTreeSet<&'a str> {
    let mut edges = BTreeMap::<&str, Vec<&str>>::new();
    for (name, ast) in &app.modules {
        for import in &ast.definitions.imports {
            edges.entry(&import.module).or_default().push(name);
        }
    }
    let mut seen = BTreeSet::new();
    let mut pending = vec![caller];
    while let Some(path) = pending.pop() {
        if seen.insert(path)
            && let Some(users) = edges.get(path)
        {
            pending.extend(users.iter().copied());
        }
    }
    seen
}

impl<'a> Scope<'a> {
    fn new(app: &'a Checked, caller: &'a str, fun: &TypedFunction, equation: bool) -> Self {
        let mut ids = BTreeMap::new();
        let params: BTreeMap<_, _> = fun
            .arguments
            .iter()
            .filter_map(|arg| {
                let name = arg.get_variable_name()?;
                Some((name.to_string(), Ty::of(&arg.type_, &mut ids)))
            })
            .collect();
        let mut qualifiers = BTreeMap::new();
        let mut spellings = BTreeMap::new();
        if equation {
            let blocked = dependents(app, caller);
            let mut seen = BTreeSet::new();
            for path in &app.policies[caller].imports {
                let name = path.rsplit('/').next().unwrap();
                // Count even a blocked alternative. Equation imports must be unique.
                if !seen.insert(name) {
                    qualifiers.remove(name);
                } else if !blocked.contains(path.as_str())
                    && path
                        .split('/')
                        .all(|part| string_to_keyword(part).is_none())
                {
                    qualifiers.insert(name.to_string(), path.clone());
                }
            }
        } else {
            for import in &app.modules[caller].definitions.imports {
                if let Some(alias) = import.used_name() {
                    qualifiers.insert(alias.to_string(), import.module.to_string());
                }
                for entry in &import.unqualified_values {
                    let alias = entry.used_name();
                    if !params.contains_key(alias.as_str()) {
                        spellings.insert(
                            format!("{}.{}", import.module, entry.name),
                            alias.to_string(),
                        );
                    }
                }
            }
        }
        Self {
            app,
            caller,
            params,
            qualifiers,
            spellings,
        }
    }

    fn module(&self, path: &str) -> Option<&TypedModule> {
        self.app
            .modules
            .get(path)
            .or_else(|| self.app.builtins.get(path))
    }

    // Only named constructor queries expose the field order. Plain function
    // searches and their token budgets stay independent of the domain size.
    fn constructor(&self, name: &str, filter: &typed::Filter) -> Option<(String, String)> {
        let bare = self.app.bare.get(self.caller);
        let (path, member) = if let Some((alias, item)) = name.split_once('.') {
            (self.qualifiers.get(alias)?.as_str(), item)
        } else if let Some(path) = bare.and_then(|bare| bare.get(name)) {
            (path.as_str(), name)
        } else if let Some((original, _)) = self
            .spellings
            .iter()
            .find(|(_, alias)| alias.as_str() == name)
        {
            original.split_once('.')?
        } else {
            (self.caller, name)
        };
        let ast = self.module(path)?;
        let variant = ast
            .definitions
            .custom_types
            .iter()
            .filter(|t| path == self.caller || (t.publicity.is_public() && !t.opaque))
            .flat_map(|t| &t.constructors)
            .find(|c| c.name == member)?;
        let ty = &ast.type_info.values.get(member)?.type_;
        let mut printer = Printer::new(&self.app.modules[self.caller].names);
        let mut signature = name.to_string();
        if let Some((args, result)) = ty.fn_types() {
            if !filter.matches(ty) {
                return None;
            }
            let fields = variant
                .arguments
                .iter()
                .zip(&args)
                .map(|(f, ty)| {
                    let ty = printer.print_type(&html::plain(ty));
                    match &f.label {
                        // Gleam writes the type after a colon. Aiv names two or more fields.
                        Some((_, label)) if !self.app.canonical => format!("{label}:{ty}"),
                        Some((_, label)) if args.len() > 1 => {
                            format!("{label} {ty}")
                        }
                        _ => ty.to_string(),
                    }
                })
                .collect::<Vec<_>>();
            signature.push_str(&format!(
                "({})->{}",
                fields.join(","),
                printer.print_type(&result)
            ));
        } else {
            if !filter.matches(&type_::fn_(vec![], ty.clone())) {
                return None;
            }
            signature.push_str(&format!("->{}", printer.print_type(ty)));
        }
        let signature = signature.replace(", ", ",").replace(" -> ", "->");
        Some((signature, format!("{path}.{member}")))
    }

    fn spelling(&self, key: &str, path: &str, member: &str) -> Option<String> {
        if self.caller == path {
            return (!self.params.contains_key(member)).then(|| member.to_string());
        }
        if let Some(alias) = self.spellings.get(key) {
            return Some(alias.clone());
        }
        let (prefix, _) = self.qualifiers.iter().find(|(_, value)| *value == path)?;
        Some(format!("{prefix}.{member}"))
    }
}

pub(crate) fn show(
    app: &Checked,
    sources: &BTreeMap<String, String>,
    operation: &str,
    query: &Query,
    machine: bool,
) -> Result<(), Diagnostic> {
    let mut constructor = false;
    if let Some(name) = query.name.as_deref() {
        let plain = |s: &str| !s.contains('/') && aiv_transition::valid_name(s);
        let member = match name.split_once('.') {
            Some((q, m)) if plain(q) => m,
            Some(_) => return Err(invalid("Expected a callable name or qualifier.name.")),
            None => name,
        };
        constructor = member.starts_with(|c: char| c.is_ascii_uppercase())
            && member.bytes().all(|b| b.is_ascii_alphanumeric());
        if !constructor && !plain(member) {
            return Err(invalid("Expected a callable name or qualifier.name."));
        }
    }
    let fun = describe::find(app, operation)?;
    let (caller, _) = operation.split_once('.').expect("resolved operation");
    let words = [&query.name, &query.from, &query.args, &query.to];
    if let Some(name) = words
        .into_iter()
        .flatten()
        .find_map(|text| crate::equations::names::redundant(&app.bare, caller, text))
    {
        return Err(invalid(format!(
            "Write {name} without its module, as this project does."
        )));
    }
    if app.transitions.contains_key(operation) {
        return Err(invalid("Closed transitions use their own instruction set."));
    }
    if let Some(name) = query.name.as_deref().filter(|_| constructor)
        && app.canonical
        && !name.contains('.')
        && !app.bare[caller].contains_key(name)
    {
        let declares = |path: &&String| {
            let ast = app.modules.get(*path).or_else(|| app.builtins.get(*path));
            ast.is_some_and(|ast| {
                let types = ast.definitions.custom_types.iter();
                types
                    .filter(|t| t.publicity.is_public() && !t.opaque)
                    .any(|t| t.constructors.iter().any(|c| c.name == name))
            })
        };
        let owners: Vec<_> = app.policies[caller]
            .imports
            .iter()
            .filter(declares)
            .collect();
        if owners.len() > 1 {
            let words = owners.iter().map(|path| {
                crate::equations::names::written(&Default::default(), caller, path, name)
            });
            return Err(invalid(format!(
                "Several authorised modules declare {name}. Ask for {}.",
                words.collect::<Vec<_>>().join(" or ")
            )));
        }
    }
    let equation = fun
        .body_start
        .is_some_and(|at| sources[caller].as_bytes().get(at as usize) == Some(&b'='));
    let scope = Scope::new(app, caller, fun, equation);
    let filter = typed::Filter::new(&scope, query)?;
    let interface = context::interface(app, caller, false)?;
    let written = |spelling: &str, ty: &type_::Type, effects: &BTreeSet<String>| {
        let mut printer = Printer::new(&app.modules[caller].names);
        let signature = context::Signature {
            signature: printer.print_type(&html::plain(ty)).to_string(),
            effects: effects.clone(),
            places: Default::default(),
        };
        signature.line(spelling, app.canonical)
    };
    let mut matches = BTreeMap::new();
    let mut parts = Vec::new();
    for (key, info) in interface.local.into_iter().chain(interface.available) {
        if key == operation || !info.effects.is_subset(&app.effects[operation]) {
            continue;
        }
        let (path, member) = key.split_once('.').expect("qualified function");
        if path == crate::protocol::MODULE {
            let vote = matches!(
                member,
                "begin" | "borrow" | "read" | "inspect" | "commit" | "cancel"
            );
            if !app.effects[operation].is_empty()
                || vote
                    && (app.mode != crate::project::Entry::Transaction
                        || caller != app.entry
                        || !operation.ends_with(".main"))
            {
                continue;
            }
        }
        let Some(mut spelling) = scope.spelling(&key, path, member) else {
            continue;
        };
        // print and trace need no module unless this caller hides the word.
        let word = crate::effects::public_name(&key);
        let own = format!("{caller}.{word}");
        if !word.contains('.')
            && !scope.params.contains_key(word)
            && !app.effects.contains_key(&own)
        {
            spelling = word.into();
        }
        if let Some(name) = &query.name
            && name != &spelling
            && spelling.rsplit('.').next() != Some(name.as_str())
        {
            continue;
        }
        let ast = scope.module(path).expect("checked dependency");
        let ty = &ast.type_info.values[member].type_;
        let mut emit = |ty: &type_::Type| {
            if filter.matches_call(ty, &key) {
                matches.insert(written(&spelling, ty, &info.effects), key.clone());
                parts.push((key.clone(), spelling.clone(), info.places.clone()));
            }
        };
        // Its generic implementation has a stricter call-site rule (T003).
        if key == "aiv/json.value" {
            let (_, value) = ty.fn_types().expect("checked JSON function");
            for input in [type_::bool(), type_::int(), type_::string(), value.clone()] {
                emit(&type_::fn_(vec![input], value.clone()));
            }
        } else {
            emit(ty);
        }
    }
    if constructor {
        let name = query.name.as_deref().expect("explicit name");
        if let Some((signature, key)) = scope.constructor(name, &filter) {
            matches.insert(signature, key);
        }
    }
    if app.canonical
        && query.name.is_none()
        && let Some(template) = filter.template()
    {
        matches.insert(template, "template".into());
    }
    // Every module has the list forms, so they answer only a question that nothing else does.
    if app.canonical && !constructor && matches.is_empty() {
        let asked = |form: &str| query.name.as_deref().is_none_or(|name| name == form);
        for (form, signature, ty) in crate::loops::signatures(&app.modules[caller].names) {
            if asked(form) && filter.matches_call(&ty, form) {
                matches.insert(signature, form.to_owned());
            }
        }
    }
    // Another module of the project can have the function that this one does not import yet.
    let mut elsewhere = Vec::new();
    if let Some(name) = query.name.as_deref()
        && matches.is_empty()
        && !constructor
    {
        let (qualifier, member) = name.split_once('.').unwrap_or(("", name));
        for (path, policy) in &app.policies {
            let last = path.rsplit('/').next().unwrap_or(path);
            let key = format!("{path}.{member}");
            if path != caller
                && !app.policies[caller].imports.contains(path)
                && (qualifier.is_empty() || qualifier == last)
                && policy.exports.contains(member)
                && let Some(effects) = app.effects.get(&key)
                && effects.is_subset(&app.effects[operation])
                && !project::reaches(&app.policies, path, caller)
                && let Some(ast) = app.modules.get(path)
                && let Some(value) = ast.type_info.values.get(member)
                && filter.matches(&value.type_)
            {
                elsewhere.push((path.as_str(), written(&key, &value.type_, effects)));
            }
        }
    }
    let parts = parts.iter().map(|(key, name, places)| (key.as_str(), name.clone(), places));
    let rules = html::rules(parts, false);
    if machine {
        let functions: Vec<_> = matches
            .iter()
            .map(|(signature, key)| serde_json::json!({"operation":crate::effects::public_name(key),"signature":signature}))
            .collect();
        let mut report = serde_json::json!({"ok":true,"operation":operation,"functions":functions});
        if !rules.is_empty() {
            report["parts"] = serde_json::json!(rules);
        }
        if !elsewhere.is_empty() {
            report["elsewhere"] = elsewhere
                .iter()
                .map(|(path, signature)| serde_json::json!({"module":path,"signature":signature,"message":project::unimported(caller, path),"command":project::approve(caller, &[path])}))
                .collect();
        }
        show::json(&report);
    } else if !elsewhere.is_empty() {
        for (_, signature) in &elsewhere {
            show::say(Name(signature).into());
        }
        let paths: Vec<_> = elsewhere.iter().map(|(path, _)| *path).collect();
        let help = project::unimported(caller, &paths.join(" or "));
        show::say(Name(&help).into());
        for path in paths {
            let command = project::approve(caller, &[path]);
            show::say(shown![project::ALLOW, Name(&command)]);
        }
    } else if matches.is_empty() {
        show::say("none".into());
    } else {
        for (signature, key) in &matches {
            match key.as_str() {
                // Source to copy, with its own quotes.
                "template" => show::page(&format!("{signature}\n")),
                _ => show::say(Name(signature).into()),
            }
        }
        for rule in &rules {
            show::say(Name(rule).into());
        }
    }
    Ok(())
}
