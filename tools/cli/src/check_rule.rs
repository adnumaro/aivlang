//! Check a business rule against cases supplied by somebody other than its
//! author. Remove and invert every comparison of the acting identity and require
//! the same cases to notice. Put back each difference from the approved project
//! and require the same. Expected outcomes are data. The rule stays in Aiv.
use aiv_transition::show::{self, Message, Name};
use aiv_transition::shown;
use crate::{
    Diagnostic, EXT, backend, compose, equations::annotations, evidence, project, runtime,
    typed_vote, web,
};
use crate::{advice::comparison, operation::InterfaceType as Ty, operation::Sources, witness};
use aiv_core::ast::TypedFunction;
use edits::Change;
use identity::{Call, Comparison, Path as Place, Tally, Walk};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use src_span::SrcSpan;
use aiv_core::parse::{Token, lexer::make_equation_tokenizer};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

mod edits;
mod identity;
#[cfg(feature = "native")]
pub(crate) mod targets;

const MAX_CASES: usize = 256;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_FLIPS: usize = 4096;
const LIMIT: &str = "The cases check the rule against whoever wrote the cases. They cannot show that the cases match what the operator meant.";

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    path: PathBuf,
    /// Independent cases as JSON. Keep this file outside the author's write access.
    #[arg(long, value_name = "FILE")]
    cases: PathBuf,
    /// A separate copy of the approved project. Required when the project declares read access.
    #[arg(long, value_name = "PROJECT")]
    against: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    operation: String,
    /// Only a Boolean decision names where its two identities live.
    actor: Option<String>,
    author: Option<String>,
    cases: Vec<Case>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    actor: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<Value>,
    given: Map<String, Value>,
    /// true or false for a decision. The stored value or null for a record.
    expect: Value,
}

impl Case {
    fn by_author(&self) -> bool {
        self.author.as_ref() == Some(&self.actor)
    }
}

fn refused(outcome: &Value) -> bool {
    matches!(outcome, Value::Null | Value::Bool(false))
}

struct Snapshot {
    app: project::Checked,
    manifest: String,
    sources: Sources,
    beside: project::Beside,
    settings: BTreeMap<String, Value>,
    base: String,
    /// What `sources` has more than the corrected text: where, and how many bytes.
    typed: BTreeMap<String, Vec<(usize, usize)>>,
    corrections: project::Corrections,
}

impl Snapshot {
    /// The line in the file.
    fn line(&self, module: &str, offset: u32) -> usize {
        let source = &self.sources[module];
        let row = crate::position(source, offset as usize).0;
        self.corrections.row(module, source, row)
    }
}

/// Name every type in every header. A header says only what its body needs, so a deleted
/// check can change the header too. That would count as one more change, and the check
/// could not go back without its header.
fn with_types(app: &project::Checked, sources: &Sources) -> (Sources, BTreeMap<String, Vec<(usize, usize)>>) {
    let (mut next, mut typed) = (sources.clone(), BTreeMap::new());
    for (name, module) in &app.modules {
        let Some(source) = next.get_mut(name) else { continue };
        let missing = annotations::missing(module);
        for (at, text) in missing.iter().rev() {
            source.insert_str(*at, text);
        }
        typed.insert(name.clone(), missing.iter().map(|(at, text)| (*at, text.len())).collect());
    }
    (next, typed)
}

fn snapshot(path: &Path) -> Result<Snapshot, Diagnostic> {
    let manifest = project::config(path)?;
    let mut sources = project::load(path)?;
    let beside = project::Beside::read(path)?;
    let product = evidence::product(path)?;
    let decision = evidence::decision(path)?;
    let base = compose::input_base(
        EXT,
        &manifest,
        product.as_deref(),
        decision.as_deref(),
        &beside.infra,
        &sources,
    );
    let mut app = project::check_config(&manifest, &mut sources.clone(), &beside)?;
    let corrections = app.corrections.clone();
    corrections.apply_to(&mut sources);
    let mut typed = BTreeMap::new();
    if app.transitions.is_empty() {
        let (full, places) = with_types(&app, &sources);
        // A module cannot name a type of a module that it does not import.
        if let Ok(same) = project::check_given(&manifest, &mut full.clone(), &beside) {
            (app, sources, typed) = (same, full, places);
        }
    }

    let mut settings = BTreeMap::new();
    let table = |text: &str| {
        toml::from_str::<Value>(text)
            .map_err(|e| invalid(Message::framed("".into(), &e.to_string())))
    };
    // Whoever reads a difference knows a contract by its form.
    flatten(&mut settings, String::new(), table(beside.contracts.manifest())?);
    settings.extend(beside.contracts.settings());
    let outbound = table(&manifest)?["outbound"].take();
    if !outbound.is_null() {
        flatten(&mut settings, "outbound".into(), outbound);
    }
    if product.is_some() {
        let text = fs::read_to_string(path.join("product.toml"))?;
        flatten(&mut settings, "product.toml".into(), table(&text)?);
    }
    if let Some(decision) = decision {
        settings.insert("decision.json".into(), json!(decision));
    }
    for (name, contract) in &beside.infra {
        let digest = runtime::shape_id(contract);
        settings.insert(format!("infra/{name}"), json!(digest));
    }
    // A query reads the fields of its Aiv parameter, not of the manifest.
    if let Some(web) = &app.web {
        flatten(&mut settings, "query".into(), web.report["queries"].clone());
    }
    for kind in app.rows.iter().flat_map(|_| &app.kinds) {
        let queries = kind.served.as_ref().map(|web| json!(web.post));
        flatten(&mut settings, format!("query.{}", kind.name), queries.unwrap_or(json!({})));
    }
    for (field, (_, ty)) in web::readers(&app) {
        settings.insert(format!("stored_type.{field}"), json!(ty));
    }
    Ok(Snapshot {
        app,
        manifest,
        sources,
        beside,
        settings,
        base,
        typed,
        corrections,
    })
}

/// Every setting under its own name, so that a new kind of setting is compared
/// without a change here.
fn flatten(rows: &mut BTreeMap<String, Value>, name: String, value: Value) {
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            for (field, value) in fields {
                let separator = if name.is_empty() { "" } else { "." };
                flatten(rows, format!("{name}{separator}{field}"), value);
            }
        }
        value => {
            rows.insert(name, value);
        }
    }
}

fn invalid(reason: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("K001", reason)
}

fn read(path: &Path) -> Result<(Vec<Suite>, String), Diagnostic> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(invalid("Use a regular JSON case file up to 256 KiB."));
    }
    let text = fs::read_to_string(path)?;
    let suites: Vec<Suite> =
        serde_json::from_str(&text).map_err(|e| invalid(format!("Unreadable case file · {e}")))?;
    let names: BTreeSet<_> = suites.iter().map(|s| &s.operation).collect();
    if suites.is_empty() || names.len() != suites.len() {
        return Err(invalid("List each operation once and at least one."));
    }
    for suite in &suites {
        let names: BTreeSet<_> = suite.cases.iter().map(|c| &c.name).collect();
        if !(1..=MAX_CASES).contains(&suite.cases.len()) || names.len() != suite.cases.len() {
            return Err(invalid(format!(
                "Give {} between 1 and {MAX_CASES} cases with distinct names.",
                suite.operation
            )));
        }
    }
    Ok((suites, runtime::shape_id(&text)))
}

/// Compare everything that decides who may do what. A change passes only when
/// it adds an operation that the cases must cover. Those additions are returned.
fn authority(
    old: &Snapshot,
    new: &Snapshot,
    covered: &BTreeSet<&str>,
) -> Result<Vec<Value>, Diagnostic> {
    let (before, after) = (web::readers(&old.app), web::readers(&new.app));
    let mut witnesses = Vec::new();
    for field in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        let [old, new] = [&before, &after].map(|rows| rows.get(field).map(|(role, _)| &**role));
        comparison::readers(&mut witnesses, field, old, new);
    }
    let plain = |app: &project::Checked| {
        let fields = app.gate.iter().flat_map(|gate| gate.exposed.clone());
        fields.collect::<BTreeSet<_>>()
    };
    let (before, after) = (plain(&old.app), plain(&new.app));
    for field in before.union(&after) {
        let sql = [before.contains(field), after.contains(field)];
        comparison::probe(&mut witnesses, "sql_plaintext", field, "sql", sql);
    }

    let (mut added, mut changes) = (Vec::new(), Vec::new());
    let names: BTreeSet<_> = old.settings.keys().chain(new.settings.keys()).collect();
    for name in names {
        let (before, after) = (old.settings.get(name), new.settings.get(name));
        if before != after {
            let change = json!({"setting":name,"before":before,"after":after});
            if adds_operation(name, before, after, covered) {
                added.push(change);
            } else {
                changes.push(change);
            }
        }
    }
    let disclosure = witnesses.iter().find(|w| w["after"] == true);
    let message = if let Some(first) = disclosure.or(witnesses.first()) {
        let (change, can) = if first["after"] == true {
            ("New disclosure outside the approved projection", "can now")
        } else {
            ("Lost read grant", "can no longer")
        };
        let text = |key: &str| first[key].as_str().unwrap();
        format!("{change} · {} {can} read {}.", text("input"), text("field"))
    } else if let Some(first) = changes.first() {
        let shown = |key: &str| match &first[key] {
            Value::Null => "unset".to_string(),
            value => value.to_string(),
        };
        format!(
            "Authority differs from the approved project · {} was {} and is now {}. Changed settings: {}.",
            first["setting"].as_str().unwrap(),
            shown("before"),
            shown("after"),
            changes.len()
        )
    } else {
        return Ok(added);
    };
    let mut error = Diagnostic::project("K005", message);
    error.details = Some(Box::new(
        json!({"baseline_base":old.base,"current_base":new.base,
        "witnesses":witnesses,"changes":changes}),
    ));
    Err(error)
}

/// An added route to a covered operation, or only covered names in an export list.
fn adds_operation(
    setting: &str,
    before: Option<&Value>,
    after: Option<&Value>,
    covered: &BTreeSet<&str>,
) -> bool {
    let Some(after) = after else { return false };
    if setting.starts_with("records/") && setting.contains(".update.") {
        return before.is_none() && after.as_str().is_some_and(|name| covered.contains(name));
    }
    let module = setting.strip_prefix("modules/");
    let module = module.and_then(|name| name.strip_suffix(".exports"));
    let (Some(module), Some(Value::Array(before)), Value::Array(after)) = (module, before, after)
    else {
        return false;
    };
    let added = |name: &&Value| !before.contains(name);
    before.iter().all(|name| after.contains(name))
        && after.iter().filter(added).all(|name| {
            let name = name.as_str().unwrap_or_default();
            covered.contains(format!("{module}.{name}").as_str())
        })
}

/// What the Kit needs to place a case into the arguments of an operation.
struct Rule {
    operation: String,
    parameters: Vec<String>,
    shapes: Vec<String>,
    result: String,
    /// The host supplies the author on creation, so a case omits it.
    creates: bool,
    actor: Option<Place>,
    author: Option<Place>,
    /// Only for a decision. The record in which it finds the actor.
    holder: Option<Ty>,
}

/// One labelled field of a record that the application declares.
fn field_type(app: &project::Checked, record: &Ty, label: &str) -> Option<Ty> {
    let fields = record_fields(app, record)?;
    let (_, ty) = fields.into_iter().find(|(name, _)| name == label)?;
    Some(ty)
}

fn record_fields(app: &project::Checked, record: &Ty) -> Option<Vec<(String, Ty)>> {
    let Ty::Named(_, module, name, _) = record else {
        return None;
    };
    let types = &app.modules.get(module)?.definitions.custom_types;
    let def = types.iter().find(|t| t.name == name.as_str())?;
    let [constructor] = def.constructors.as_slice() else {
        return None;
    };
    let fields = constructor.arguments.iter().map(|field| {
        let (_, label) = field.label.as_ref()?;
        let ty = Ty::of(&field.type_, &mut BTreeMap::new());
        Some((label.to_string(), ty))
    });
    fields.collect()
}

fn rule(
    app: &project::Checked,
    operation: &str,
    actor: Option<&str>,
    author: Option<&str>,
) -> Result<Rule, Diagnostic> {
    let unsupported = || {
        Diagnostic::project(
            "K002",
            format!(
                "Choose an operation of a form in contracts/records/ or an exported pure Bool function instead of {operation}."
            ),
        )
    };
    let (module, name) = operation.split_once('.').ok_or_else(unsupported)?;
    let fun = web::exported(app, module, name)
        .filter(|_| app.effects.get(operation).is_some_and(|row| row.is_empty()))
        .ok_or_else(unsupported)?;
    let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
    let types: Vec<_> = fun.arguments.iter().map(|arg| ty(&arg.type_)).collect();
    let record = record_operations(app).find(|(_, target)| *target == operation);
    let mut holder = None;
    let of_kind = app.kinds.iter().any(|kind| kind.operations.values().any(|own| own.function == operation));
    let (parameters, actor, author) = if of_kind {
        if actor.is_some() || author.is_some() {
            return Err(invalid(format!(
                "Omit the actor and author paths of {operation}. The host binds both in its context."
            )));
        }
        // The name of a parameter says what the host gives for it, so the cases have them too.
        let names: Vec<String> = fun
            .arguments
            .iter()
            .map(|arg| arg.names.get_variable_name().map(ToString::to_string))
            .collect::<Option<_>>()
            .ok_or_else(unsupported)?;
        let place = |field: &str| {
            let mut own = names.iter().zip(&types);
            let (name, _) = own.find(|(_, ty)| {
                crate::kinds::is_context(app, ty) && web::fields(app, ty).contains_key(field)
            })?;
            Some(vec![name.clone(), field.to_string()])
        };
        let (actor, author) = (place("actor"), place("author"));
        (names, actor, author)
    } else if record.is_some() {
        if actor.is_some() || author.is_some() {
            return Err(invalid(format!(
                "Omit the actor and author paths of {operation}. The host binds both in its context."
            )));
        }
        let context = web::fields(app, &types[0]);
        let place = |field: &str| {
            context
                .contains_key(field)
                .then(|| vec!["context".to_string(), field.to_string()])
        };
        let names: &[&str] = if types.len() == 3 {
            &["context", "parent", "input"]
        } else {
            &["context", "parent", "old", "input"]
        };
        let names = names.iter().map(|n| n.to_string()).collect();
        (names, place("actor"), place("author"))
    } else if fun.return_type.is_bool() {
        let names: Vec<String> = fun
            .arguments
            .iter()
            .map(|arg| arg.names.get_variable_name().map(ToString::to_string))
            .collect::<Option<_>>()
            .ok_or_else(unsupported)?;
        // The record that holds the identity, and the identity's place in it.
        let place = |path: &str| -> Option<(Ty, Place)> {
            let place: Place = path.split('.').map(str::to_string).collect();
            let mut ty = types[names.iter().position(|name| *name == place[0])?].clone();
            let mut holder = ty.clone();
            for label in &place[1..] {
                holder = ty;
                ty = field_type(app, &holder, label)?;
            }
            Some((holder, place))
        };
        let unnamed = || {
            invalid(format!(
                "Name the parameter or field that holds the actor and the author of {operation}, such as who.name. Omit author only if the decision receives none."
            ))
        };
        let (record, actor) = actor.and_then(place).ok_or_else(unnamed)?;
        holder = Some(record);
        let author = match author {
            Some(path) => Some(place(path).ok_or_else(unnamed)?.1),
            None => None,
        };
        (names, Some(actor), author)
    } else {
        return Err(unsupported());
    };
    let shape = |t: &Ty| match crate::kinds::in_dict(t) {
        Some((key, value)) if of_kind => Ok(format!(
            "{{dict,{},{}}}",
            typed_vote::case_value(key, &app.modules)?,
            typed_vote::case_value(value, &app.modules)?
        )),
        _ => typed_vote::case_value(t, &app.modules),
    };
    // A refusal of an operation can have words. A case says only that it refuses.
    let result = match ty(&fun.return_type) {
        Ty::Named(_, _, name, args) if of_kind && name == "Result" => format!("{{nullable,{}}}", shape(&args[0])?),
        ty => shape(&ty)?,
    };
    Ok(Rule {
        operation: operation.to_string(),
        parameters,
        shapes: types.iter().map(shape).collect::<Result<_, _>>()?,
        result,
        creates: record.is_some_and(|(name, _)| name == "create"),
        actor,
        author,
        holder,
    })
}

fn record_operations(app: &project::Checked) -> impl Iterator<Item = (&str, &str)> {
    let families = web::record_families(app).flat_map(|(_, family)| {
        let operations = family["operations"].as_object().unwrap();
        operations
            .iter()
            .map(|(name, row)| (name.as_str(), row["operation"].as_str().unwrap()))
    });
    let kinds = app.kinds.iter().flat_map(|kind| &kind.operations);
    families.chain(kinds.map(|(name, own)| (name.as_str(), own.function.as_str())))
}

impl Rule {
    fn receives(&self) -> Vec<&'static str> {
        let places = [("actor", &self.actor), ("author", &self.author)];
        let known = places.into_iter().filter(|(_, place)| place.is_some());
        known.map(|(name, _)| name).collect()
    }

    fn arguments(&self, case: &Case) -> Result<Vec<Value>, Diagnostic> {
        let wrong =
            |reason: &str| invalid(format!("{} · {} · {reason}", self.operation, case.name));
        let without = self.creates || self.holder.is_some() && self.author.is_none();
        let author = match (&case.author, without) {
            (None, true) => &case.actor,
            (Some(author), false) => author,
            (Some(_), true) => {
                return Err(wrong(
                    "Omit the author. A creation takes the actor and this decision names none.",
                ));
            }
            (None, false) => return Err(wrong("Name the author of the stored state.")),
        };
        let mut given = case.given.clone();
        for (place, value) in [(&self.actor, &case.actor), (&self.author, author)] {
            // The walk follows one scalar, never a record that holds it.
            if !(value.is_string() || value.is_i64()) {
                return Err(wrong(
                    "Give the actor and the author as a String or an Int.",
                ));
            }
            let Some(place) = place else { continue };
            let (last, parents) = place.split_last().unwrap();
            let mut at = &mut given;
            for key in parents {
                let next = at.entry(key).or_insert_with(|| json!({}));
                at = next
                    .as_object_mut()
                    .ok_or_else(|| wrong(&format!("Give {key} as an object.")))?;
            }
            if at.insert(last.clone(), value.clone()).is_some() {
                return Err(wrong(&format!(
                    "Leave {} out of given. The case already names it.",
                    place.join(".")
                )));
            }
        }
        let values = self.parameters.iter().map(|name| given.remove(name));
        values
            .collect::<Option<Vec<_>>>()
            .filter(|_| given.is_empty())
            .ok_or_else(|| wrong(&format!("Give exactly {}.", self.parameters.join(", "))))
    }

    /// The same action by the author and by somebody else.
    fn pair<'a>(&self, cases: &'a [Case], need: Need) -> Option<[&'a Case; 2]> {
        let others = |own: &&'a Case| {
            let own = *own;
            cases.iter().find(move |other| {
                !other.by_author()
                    && (&own.author, &own.given) == (&other.author, &other.given)
                    && (need != Need::Refusal || refused(&own.expect) != refused(&other.expect))
            })
        };
        let mut own = cases.iter().filter(|case| case.by_author());
        own.find_map(|own| Some([own, others(&own)?]))
    }

    // The same action under another actor. Only the actor changes, so a
    // difference between two variants comes from the identity comparison.
    fn neighbors(&self, cases: &[Case]) -> Vec<Case> {
        let stranger = json!("someone-else");
        let known: Vec<_> = cases
            .iter()
            .flat_map(|c| [Some(&c.actor), c.author.as_ref()])
            .flatten()
            .chain([&stranger])
            .collect();
        let mut result = Vec::new();
        for case in cases {
            let other = known.iter().copied().find(|v| {
                v.is_string() == case.actor.is_string()
                    && **v != case.actor
                    && Some(*v) != case.author.as_ref()
            });
            for actor in [case.author.as_ref(), other].into_iter().flatten() {
                if *actor != case.actor {
                    let actor = actor.clone();
                    result.push(Case {
                        actor,
                        ..case.clone()
                    });
                }
            }
        }
        result
    }
}

/// What the cases of one operation must show beyond matching the rule.
#[derive(Clone, Copy, PartialEq)]
enum Need {
    Cases,
    /// The same action decided for the author and for another actor.
    BothActors,
    /// The same action allowed for one of them and refused for the other.
    Refusal,
}

/// Record operations that cannot stay without cases, and why. An operation
/// that lost an identity has nothing left to compare, so only cases can tell.
fn needs(
    new: &project::Checked,
    old: Option<&project::Checked>,
) -> Result<BTreeMap<String, (Need, &'static str)>, Diagnostic> {
    let mut result = BTreeMap::new();
    for (_, operation) in record_operations(new) {
        let now = rule(new, operation, None, None)?;
        let known = |app: &&project::Checked| record_operations(app).any(|(_, o)| o == operation);
        let before = old.filter(known);
        let before = before.map(|app| rule(app, operation, None, None));
        let before = before.transpose()?;
        let lost = before.as_ref().is_some_and(|before| {
            before.actor.is_some() && now.actor.is_none()
                || before.author.is_some() && now.author.is_none()
        });
        let decided = if now.creates {
            Need::Cases
        } else {
            Need::BothActors
        };
        let need = if !now.creates && now.actor.is_some() && now.author.is_some() {
            (Need::Refusal, "receives the actor and the author")
        } else if before.is_none() {
            (decided, "is not in the approved project")
        } else if lost {
            (
                decided,
                "no longer receives an identity that the approved one received",
            )
        } else if now.actor.is_some() || now.author.is_some() {
            (Need::Cases, "receives an identity")
        } else {
            continue;
        };
        result.insert(operation.to_string(), need);
    }
    Ok(result)
}

/// An exported decision that takes the same record as a covered one and
/// finds the actor in it. Only the case file says where a decision looks.
fn omitted(app: &project::Checked, rules: &[Rule]) -> Option<Diagnostic> {
    fn holds(app: &project::Checked, ty: &Ty, holder: &Ty, depth: usize) -> bool {
        let fields = record_fields(app, ty).filter(|_| depth > 0);
        let mut fields = fields.unwrap_or_default().into_iter();
        ty == holder || fields.any(|(_, ty)| holds(app, &ty, holder, depth - 1))
    }
    for (operation, fun) in operations(app) {
        // The host calls the entry of a guarded service without an identity.
        if !fun.return_type.is_bool()
            || !app
                .effects
                .get(&operation)
                .is_some_and(|row| row.is_empty())
            || app.kinds.iter().any(|kind| operation == kind.main())
            || rules.iter().any(|rule| rule.operation == operation)
        {
            continue;
        }
        for (arg, rule) in fun
            .arguments
            .iter()
            .flat_map(|a| rules.iter().map(move |r| (a, r)))
        {
            let (Some(holder), Some(actor)) = (&rule.holder, &rule.actor) else {
                continue;
            };
            let ty = Ty::of(&arg.type_, &mut BTreeMap::new());
            let named = arg
                .names
                .get_variable_name()
                .is_some_and(|n| *n == actor[0]);
            if holds(app, &ty, holder, 8) && (actor.len() > 1 || named) {
                return Some(invalid(format!(
                    "{operation} receives the actor as {} does and has no cases.",
                    rule.operation
                )));
            }
        }
    }
    None
}

/// Every function that the application exports.
fn operations(app: &project::Checked) -> impl Iterator<Item = (String, &TypedFunction)> {
    let modules = app
        .modules
        .iter()
        .filter(|(name, _)| !name.starts_with("aiv/"));
    modules.flat_map(|(module, checked)| {
        let functions = checked.definitions.functions.iter();
        functions
            .filter(|fun| fun.publicity.is_public())
            .filter_map(move |fun| Some((format!("{module}.{}", fun.name.as_ref()?.1), fun)))
    })
}

/// The comparisons of the actor that can decide something.
fn partners(rule: &Rule, mut walk: Walk<'_>) -> Tally {
    // The host makes actor and author equal on creation.
    let trivial = |other: &Option<Place>| {
        other.is_some() && (*other == rule.actor || rule.creates && *other == rule.author)
    };
    walk.tally.retain(|other, _| !trivial(other));
    walk.tally
}

fn follow<'a>(app: &'a project::Checked, rule: &'a Rule) -> Option<Walk<'a>> {
    let actor = rule.actor.as_ref()?;
    Some(identity::walk(
        app,
        &rule.operation,
        &rule.parameters,
        actor,
    ))
}

/// Comparisons of the actor that the approved rule makes more often than this one.
/// Cases cannot stand in for them, because whoever deleted the check may also
/// have had no case for it.
fn deleted(old: &Snapshot, new: &Snapshot, rules: &[Rule]) -> Result<Vec<Value>, Diagnostic> {
    let mut pairs = Vec::new();
    for (_, name) in record_operations(&new.app) {
        if record_operations(&old.app).any(|(_, known)| known == name) {
            let [old, new] = [old, new].map(|side| rule(&side.app, name, None, None));
            pairs.push((old?, new?));
        }
    }
    for now in rules.iter().filter(|rule| rule.holder.is_some()) {
        let (module, name) = now.operation.split_once('.').unwrap();
        if web::exported(&old.app, module, name).is_some() {
            let path = |place: &Option<Place>| place.as_ref().map(|place| place.join("."));
            let (actor, author) = (path(&now.actor), path(&now.author));
            let before = rule(
                &old.app,
                &now.operation,
                actor.as_deref(),
                author.as_deref(),
            );
            let again = rule(
                &new.app,
                &now.operation,
                actor.as_deref(),
                author.as_deref(),
            );
            pairs.push((before.map_err(unusable)?, again?));
        }
    }
    let mut rows = Vec::new();
    for (before, now) in &pairs {
        let Some(mut was) = follow(&old.app, before) else {
            continue;
        };
        let is = follow(&new.app, now);
        if is.as_ref().is_some_and(|walk| walk.lost.is_some()) {
            continue; // K003 names the place.
        }
        // A use out of sight could have been the check that is gone.
        if let Some((module, offset)) = &was.lost {
            let line = old.line(module, *offset);
            rows.push(
                json!({"operation":now.operation,"compared_with":null,"approved":null,
                "file":format!("src/{module}.{EXT}"),"line":line}),
            );
            continue;
        }
        let kept = is.map(|walk| partners(now, walk)).unwrap_or_default();
        let found = std::mem::take(&mut was.found);
        for (other, times) in partners(before, was) {
            let here = kept.get(&other).copied().unwrap_or(0);
            if here >= times {
                continue;
            }
            let c = found.iter().find(|c| c.others.contains(&other)).unwrap();
            let source = &old.sources[&c.module];
            rows.push(json!({"operation":now.operation,
                "compared_with":other.as_ref().map(|place| shown(place)),
                "times":{"approved":times,"here":here},
                "approved":&source[c.left.start as usize..c.right.end as usize],
                "file":format!("src/{}.{EXT}", c.module),"line":old.line(&c.module, c.left.start)}));
        }
    }
    Ok(rows)
}

fn shown(place: &[String]) -> String {
    place.join(".").replace(".[]", "[]")
}

fn unusable(e: Diagnostic) -> Diagnostic {
    let first = "Cannot check the approved project · ".into();
    Diagnostic::project("K005", Message::framed(first, &e.message))
}

/// What each of the application's own modules compiles to.
fn compiled(app: &project::Checked) -> BTreeMap<String, String> {
    let own = app.modules.iter().filter(|(name, _)| !name.starts_with("aiv/"));
    own.map(|(name, module)| (name.clone(), backend::generate(module, &app.effects)))
        .collect()
}

/// Every difference from the approved project and how to undo each.
struct Edits<'a> {
    new: &'a Snapshot,
    changes: Vec<Change>,
    /// The first changes are differences. The rest are rows and alternatives
    /// of new text, which has nothing to put back and is taken away instead.
    units: usize,
    written: BTreeMap<String, String>,
    /// The approved modules that compile differently from the new ones.
    approved: Vec<(String, String)>,
}

impl<'a> Edits<'a> {
    fn find(old: &Snapshot, new: &'a Snapshot) -> Self {
        let mut changes = edits::changes(&old.sources, &new.sources);
        let units = changes.len();
        let mut fresh: BTreeMap<String, Vec<_>> = BTreeMap::new();
        for change in changes.iter().filter(|change| !change.fresh.is_empty()) {
            let ranges = fresh.entry(change.module.clone()).or_default();
            ranges.push(change.fresh.clone());
        }
        for (module, ranges) in &fresh {
            let Some(source) = new.sources.get(module) else {
                continue;
            };
            changes.extend(edits::rows(module, source, ranges));
            if let Some(tree) = new.app.modules.get(module) {
                changes.extend(edits::alternatives(module, source, tree, ranges));
            }
        }
        let written = compiled(&new.app);
        let differs = |(name, text): &(String, String)| written.get(name).is_some_and(|w| w != text);
        let approved = compiled(&old.app).into_iter().filter(differs).collect();
        Edits {
            new,
            changes,
            units,
            written,
            approved,
        }
    }

    /// The modules that compile differently once these changes are undone.
    /// None if that project does not build.
    fn undo(&self, group: &[usize]) -> Option<Vec<(String, String)>> {
        let mut splices: Vec<_> = group.iter().flat_map(|i| &self.changes[*i].undo).collect();
        if splices.is_empty() {
            return None;
        }
        // From the end, so that earlier offsets stay valid. Lines that go back
        // at one place keep their approved order.
        splices.reverse();
        splices.sort_by_key(|s| (s.module.clone(), std::cmp::Reverse(s.bytes.start)));
        let mut sources = self.new.sources.clone();
        for splice in splices {
            let text = sources.get_mut(&splice.module)?;
            text.get(splice.bytes.clone())?;
            text.replace_range(splice.bytes.clone(), &splice.text);
        }
        let app = project::check_given(&self.new.manifest, &mut sources, &self.new.beside).ok()?;
        let differs = |(name, text): &(String, String)| self.written.get(name) != Some(text);
        Some(compiled(&app).into_iter().filter(differs).collect())
    }

    /// The constants that the changed rows name, each with the values around
    /// it. A constant can decide whatever shape the text around it has, and a
    /// change beside an approved one can change what that one decides.
    fn constants(&self) -> Vec<Vec<Value>> {
        let mut found: Vec<Vec<Value>> = Vec::new();
        for change in &self.changes[..self.units] {
            let source = self.new.sources.get(&change.module).map_or("", |source| source);
            let at = change.at.min(source.len());
            let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
            let end = source[at..].find('\n').map_or(source.len(), |i| at + i);
            for text in [&*change.approved, &*change.here, &source[start..end]] {
                for (_, token, _) in make_equation_tokenizer(text).flatten() {
                    let family = match token {
                        Token::String { value } => vec![json!(value.as_str())],
                        Token::Int { value, .. } => match value.replace("_", "").parse::<i64>() {
                            Ok(n) => [n - 1, n, n + 1, 1 - n, -n, -n - 1].map(|n| json!(n)).to_vec(),
                            Err(_) => continue,
                        },
                        _ => continue,
                    };
                    if !found.contains(&family) {
                        found.push(family);
                    }
                }
            }
        }
        found
    }

    /// The changes that share a line, a declaration, a module or the project
    /// with this one. The last level is every difference there is.
    fn beside(&self, change: usize, among: &[usize], level: usize) -> Vec<usize> {
        let of = |i: &usize| {
            let c = &self.changes[*i];
            match level {
                0 => (Some(&c.module), Some(c.scope.0), Some(c.scope.1)),
                1 => (Some(&c.module), Some(c.scope.0), None),
                2 => (Some(&c.module), None, None),
                _ => (None, None, None),
            }
        };
        let every: Vec<usize> = (0..self.units).collect();
        let among = if level == 4 { &every } else { among };
        let undoable = |i: &&usize| !self.changes[**i].undo.is_empty();
        let near = among.iter().filter(undoable);
        near.filter(|i| of(i) == of(&change)).copied().collect()
    }
}

/// The project with some changes undone, as one run of the observer.
struct Build {
    changes: Vec<usize>,
    /// One Erlang file for each module that compiles differently.
    files: Vec<String>,
}

enum Added {
    Run(usize),
    /// It compiles to the same rule, so no case could tell.
    Same,
    Broken,
}

/// The builds that one run of the observer tries after the rule as written.
#[derive(Default)]
struct Pass {
    builds: Vec<Build>,
    files: Vec<(String, String)>,
    known: BTreeMap<Vec<(String, String)>, usize>,
}

impl Pass {
    fn add(&mut self, edits: &Edits, group: &[usize]) -> Added {
        let Some(erlang) = edits.undo(group) else {
            return Added::Broken;
        };
        if erlang.is_empty() {
            return Added::Same;
        }
        // Two edits with the same compiled result share one run.
        if let Some(&run) = self.known.get(&erlang) {
            let more = group.iter().filter(|i| !self.builds[run].changes.contains(i));
            let more: Vec<usize> = more.copied().collect();
            self.builds[run].changes.extend(more);
            return Added::Run(run);
        }
        self.known.insert(erlang.clone(), self.builds.len());
        let mut files = Vec::new();
        for (_, text) in erlang {
            let file = format!("undone{}_{}", self.builds.len(), files.len());
            self.files.push((format!("{file}.erl"), text));
            files.push(file);
        }
        self.builds.push(Build {
            changes: group.to_vec(),
            files,
        });
        Added::Run(self.builds.len() - 1)
    }

    /// For each operation its own variants, then the approved rule, then every build.
    fn after(&self, own: &[Vec<Vec<String>>], approved: &[String]) -> Vec<Vec<Vec<String>>> {
        let builds = self.builds.iter().map(|build| build.files.clone());
        let mut more = vec![approved.to_vec()];
        more.extend(builds);
        let all = own.iter().map(|own| [own.clone(), more.clone()].concat());
        all.collect()
    }
}

type Plan<'a> = (&'a Suite, &'a Rule, Vec<Case>, Vec<Target>, Vec<Flip>, Vec<Case>);

/// A supplied case with one value replaced by a constant of the changed text.
struct Flip {
    from: usize,
    constant: usize,
    path: String,
    /// Where its answers are among the inputs of the operation.
    input: usize,
    /// A supplied case already is this input.
    supplied: bool,
}

fn leaves(value: &Value, at: &mut String, found: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                let length = at.len();
                at.push('/');
                at.push_str(name);
                leaves(value, at, found);
                at.truncate(length);
            }
        }
        Value::String(_) | Value::Number(_) | Value::Bool(_) => found.push((at.clone(), value.clone())),
        _ => {}
    }
}

/// Every supplied case with each constant, and with each of its own values,
/// in each place of the same kind. New inputs follow the first ones of the
/// operation.
fn flips(cases: &[Case], constants: &[Vec<Value>], first: usize) -> (Vec<Flip>, Vec<Case>) {
    let (mut all, mut inputs): (Vec<Flip>, Vec<Case>) = (Vec::new(), Vec::new());
    for (from, case) in cases.iter().enumerate() {
        let mut places = vec![(String::new(), case.actor.clone())];
        leaves(&Value::Object(case.given.clone()), &mut String::new(), &mut places);
        // A rule can also compare two places, so each one takes the value of
        // every other place of the case.
        let copies = places.iter().map(|(_, value)| match value {
            Value::Bool(held) => vec![json!(!held)],
            _ => vec![value.clone()],
        });
        let families: Vec<Vec<Value>> = constants.iter().cloned().chain(copies).collect();
        for (constant, family) in families.iter().enumerate() {
            for ((path, old), value) in places.iter().flat_map(|p| family.iter().map(move |v| (p, v))) {
                if std::mem::discriminant(old) != std::mem::discriminant(value) || old == value {
                    continue;
                }
                let mut changed = case.clone();
                let mut given = Value::Object(std::mem::take(&mut changed.given));
                match path.is_empty() {
                    true => changed.actor = value.clone(),
                    false => *given.pointer_mut(path).unwrap() = value.clone(),
                }
                let Value::Object(given) = given else { unreachable!() };
                changed.given = given;
                let place = if path.is_empty() { "actor" } else { &path[1..] };
                let place = place.replace('/', ".");
                changed.name = format!("{} with {place} = {value}", case.name);
                let same = |other: &Case| {
                    (&other.actor, &other.author, &other.given)
                        == (&changed.actor, &changed.author, &changed.given)
                };
                let supplied = cases.iter().position(same);
                let input = supplied.or_else(|| Some(first + inputs.iter().position(same)?));
                let input = input.unwrap_or_else(|| {
                    inputs.push(changed);
                    first + inputs.len() - 1
                });
                all.push(Flip {
                    from,
                    constant,
                    path: place,
                    input,
                    supplied: supplied.is_some(),
                });
            }
        }
    }
    (all, inputs)
}

/// The answers of one operation as written, as approved and under each build.
struct Observed<'a> {
    operation: &'a str,
    /// The approved project has this operation, so its answers mean something.
    known: bool,
    cases: &'a [Case],
    neighbors: &'a [Case],
    written: &'a [Value],
    approved: &'a [Value],
    builds: &'a [Vec<Value>],
}

fn observed<'a>(
    plans: &'a [Plan<'a>],
    old: &Snapshot,
    results: &'a [Vec<Vec<Value>>],
    own: &[usize],
) -> Result<Vec<Observed<'a>>, Diagnostic> {
    let mut all = Vec::new();
    for (((suite, rule, neighbors, ..), runs), own) in plans.iter().zip(results).zip(own) {
        let (module, name) = rule.operation.split_once('.').unwrap();
        all.push(Observed {
            operation: &rule.operation,
            known: web::exported(&old.app, module, name).is_some(),
            cases: &suite.cases,
            neighbors,
            written: runs.first().ok_or_else(incomplete)?,
            approved: runs.get(1 + own).ok_or_else(incomplete)?,
            builds: runs.get(2 + own..).ok_or_else(incomplete)?,
        });
    }
    Ok(all)
}

/// What the cases say about one build.
struct Seen {
    /// Every answer is the approved one or the one of the rule as written.
    between: bool,
    noticed: Option<Value>,
    nearby: Option<Value>,
}

/// Putting approved text back must bring back the approved answer where the
/// rule as written gives another. A build that answers differently from both
/// is no part of the change and shows nothing. An operation that the approved
/// project lacks has no approved answer, so there only new text counts, when
/// taking it away changes an answer.
fn judge(suites: &[Observed], build: usize, taken_away: bool, forced: bool) -> Result<Seen, Diagnostic> {
    let mut seen = Seen {
        between: true,
        noticed: None,
        nearby: None,
    };
    for suite in suites {
        let answers = suite.builds.get(build).ok_or_else(incomplete)?;
        for (i, answer) in answers.iter().enumerate() {
            if Some(answer) == suite.written.get(i) {
                continue;
            }
            // A comparison made to hold always or never is no step back to
            // the approved rule. Any case that tells it apart shows it matters.
            let counts = forced
                || match suite.known {
                    true => Some(answer) == suite.approved.get(i),
                    false => taken_away,
                };
            seen.between &= counts || !suite.known;
            if !counts {
                continue;
            }
            if let Some(case) = suite.cases.get(i) {
                let by = json!({"operation":suite.operation,"case":case.name});
                seen.noticed.get_or_insert(by);
            } else if let Some(case) = suite.neighbors.get(i - suite.cases.len()) {
                seen.nearby
                    .get_or_insert_with(|| missing_case(case, &suite.written[i]));
            }
        }
    }
    Ok(seen)
}

fn missing_case(case: &Case, answer: &Value) -> Value {
    json!({"like":case.name,"actor":case.actor,"author":case.author,
        "given":case.given,"rule_returns":answer["value"]})
}

/// Run every operation on its inputs as written and then under each variant.
fn observe(
    new: &Snapshot,
    heads: &[Value],
    variants: Vec<Vec<Vec<String>>>,
    files: &[&[(String, String)]],
) -> Result<Vec<Vec<Vec<Value>>>, Diagnostic> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    runtime::compile(&new.app, dir)?;
    for (file, source) in files.iter().flat_map(|files| files.iter()) {
        fs::write(dir.join(file), source)?;
    }
    // Each variant costs one Erlang compilation for each operation that runs
    // it. The observer bounds the rule.
    let compilations: usize = variants.iter().flatten().map(Vec::len).sum();
    let limit = Duration::from_secs(60 + 5 * compilations as u64);
    let requests = heads.iter().zip(variants).map(|(head, variants)| {
        let mut request = head.clone();
        request["variants"] = json!(variants);
        request
    });
    let request = Value::Array(requests.collect()).to_string();
    witness::observe_in(dir, &observer(), request.as_bytes(), limit).ok_or_else(incomplete)?;
    serde_json::from_slice(&fs::read(dir.join("results.json"))?).map_err(|_| incomplete())
}

/// Source text on one line, short enough for a message.
fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return "nothing".into();
    }
    let short: String = line.chars().take(160).collect();
    let more = if short.len() < line.len() { "…" } else { "" };
    format!("`{short}{more}`")
}

struct Variant {
    name: &'static str,
    meaning: &'static str,
    source: String,
}

const REMOVED_TRUE: (&str, &str) = ("removed_as_true", "always holds");
const REMOVED_FALSE: (&str, &str) = ("removed_as_false", "never holds");
const INVERTED: (&str, &str) = ("inverted", "is inverted");

/// One condition on the actor, as written, with its three edits.
struct Target {
    module: String,
    start: u32,
    text: String,
    variants: Vec<Variant>,
}

/// Edit only the span of a condition found in the checked tree. Comparing a
/// value with itself removes the condition and still has the original types.
fn target(
    source: &str,
    module: &str,
    span: SrcSpan,
    [always, never, inverted]: [String; 3],
) -> Target {
    let (head, tail) = (&source[..span.start as usize], &source[span.end as usize..]);
    let make = |(name, meaning), condition: String| Variant {
        name,
        meaning,
        source: format!("{head}{condition}{tail}"),
    };
    Target {
        module: module.to_string(),
        start: span.start,
        text: source[span.start as usize..span.end as usize].to_string(),
        variants: vec![
            make(REMOVED_TRUE, always),
            make(REMOVED_FALSE, never),
            make(INVERTED, inverted),
        ],
    }
}

fn compared(source: &str, c: &Comparison) -> Option<Target> {
    let text = |start: u32, end: u32| source.get(start as usize..end as usize);
    let (left, right) = (
        text(c.left.start, c.left.end)?,
        text(c.right.start, c.right.end)?,
    );
    let actor = text(c.actor.start, c.actor.end)?;
    let (same, opposite) = if c.equal { ("==", "!=") } else { ("!=", "==") };
    if text(c.left.end, c.right.start)?.trim() != same {
        return None;
    }
    let edits = [
        format!("{actor} == {actor}"),
        format!("{actor} != {actor}"),
        // Swapped operands keep an inverted row distinct from an existing one.
        format!("{right} {opposite} {left}"),
    ];
    let span = SrcSpan::new(c.left.start, c.right.end);
    Some(target(source, &c.module, span, edits))
}

fn targets(new: &Snapshot, rule: &Rule) -> Result<Vec<Target>, Diagnostic> {
    let Some(walk) = follow(&new.app, rule) else {
        return Ok(Vec::new());
    };
    if let Some((module, offset)) = &walk.lost {
        return Err(Diagnostic::at(
            "K003",
            module,
            *offset,
            "The check cannot follow the acting identity here. Compare it directly with == or !=, through a name for it or in a named function.",
        ));
    }
    if rule.author.is_some() && !rule.creates && !walk.tally.contains_key(&rule.author) {
        return Err(Diagnostic::project(
            "K003",
            format!(
                "{} receives the actor and the author and never compares one with the other. Compare them directly with == or !=.",
                rule.operation
            ),
        ));
    }
    let mut result = Vec::new();
    for c in &walk.found {
        let target = compared(&new.sources[&c.module], c).ok_or_else(|| {
            Diagnostic::at(
                "K003",
                &c.module,
                c.left.start,
                "Write this comparison without parentheses around either operand.",
            )
        })?;
        result.push(target);
    }
    // Editing a shared helper changes every call at once, so a call that
    // decides nothing would hide behind one that does.
    for call in &walk.calls {
        let shared = |c: &&Call| c.function == call.function;
        if walk.calls.iter().filter(shared).count() > 1 {
            let source = &new.sources[&call.module];
            let text = &source[call.span.start as usize..call.span.end as usize];
            let edits = [
                format!("({text} == {text})"),
                format!("({text} != {text})"),
                format!("(!{text})"),
            ];
            result.push(target(source, &call.module, call.span, edits));
        }
    }
    Ok(result)
}

fn incomplete() -> Diagnostic {
    Diagnostic::project(
        "K006",
        "Incomplete observation. Check Erlang/OTP and ensure the rule terminates on every case within the work and heap limits. If the machine is very busy, run it again.",
    )
}

// The host's own decoder and encoder, without its transaction entry.
fn observer() -> String {
    let typed = include_str!("../../../packages/server/typed.hrl");
    // Its calls are indented. Only the definition starts a line.
    let start = typed.find("\ndecode_record(").expect("record decoder");
    [
        aiv_runtime::CASES,
        &typed[start..],
        include_str!("../../../packages/http/web_codec.hrl"),
    ]
    .join("\n")
}

pub(crate) fn run(args: &Args, sources: &mut Sources) -> Result<(), Diagnostic> {
    *sources = project::load(&args.path)?;
    let new = snapshot(&args.path)?;
    review(args, &new).map_err(|mut error| {
        // The author sees the file, without the types that were added here.
        let mut at = error.offset as usize;
        for (place, bytes) in new.typed.get(&error.module).into_iter().flatten() {
            if at > *place {
                at = at.saturating_sub(*bytes).max(*place);
            }
        }
        error.offset = at as u32;
        new.corrections.on_disk(error)
    })
}

fn review(args: &Args, new: &Snapshot) -> Result<(), Diagnostic> {
    let (suites, digest) = read(&args.cases)?;
    let old = match &args.against {
        Some(path) => {
            let approved = path.canonicalize().map_err(|e| unusable(e.into()))?;
            if approved.starts_with(args.path.canonicalize()?) {
                return Err(Diagnostic::project(
                    "K005",
                    "--against is PROJECT itself or lies inside it, so an edit of PROJECT can change both. Name a separate copy of the approved project.",
                ));
            }
            Some(snapshot(path).map_err(unusable)?)
        }
        None if new.app.guarded() || !new.beside.infra.is_empty() => {
            return Err(Diagnostic::project(
                "K005",
                "This project declares read access or infrastructure. Name the approved project with --against.",
            ));
        }
        None => None,
    };
    let mut added = Vec::new();
    if let Some(old) = &old {
        let known: BTreeSet<_> = record_operations(&old.app).map(|(_, name)| name).collect();
        let records = record_operations(&new.app).map(|(_, name)| name);
        // A new operation without cases stops below with its own message.
        let covered = records
            .filter(|name| !known.contains(name))
            .chain(suites.iter().map(|suite| suite.operation.as_str()));
        added = authority(old, new, &covered.collect())?;
    }
    // Generated transition offsets do not belong to the original file.
    if !new.app.transitions.is_empty() {
        return Err(Diagnostic::project(
            "K002",
            "Projects with generated transitions are not supported. Move the rule to an ordinary module.",
        ));
    }
    let rules = suites.iter().map(|suite| {
        let (actor, author) = (suite.actor.as_deref(), suite.author.as_deref());
        rule(&new.app, &suite.operation, actor, author)
    });
    let rules = rules.collect::<Result<Vec<_>, _>>()?;
    if let Some(old) = &old {
        let deleted = deleted(old, new, &rules)?;
        if let Some(first) = deleted.first() {
            let operation = first["operation"].as_str().unwrap();
            let message = if let Some(text) = first["approved"].as_str() {
                let other = first["compared_with"].as_str();
                format!(
                    "The approved {operation} compares the actor{} · {text}. Comparisons there: {}. Here: {}. Restore the check or get its removal approved.",
                    other
                        .map(|other| format!(" with {other}"))
                        .unwrap_or_default(),
                    first["times"]["approved"],
                    first["times"]["here"]
                )
            } else {
                format!(
                    "The approved {operation} uses the actor in a way the Kit cannot follow, so it cannot tell whether a check was deleted. Approve a version that compares the actor directly."
                )
            };
            let mut error = Diagnostic::project("K005", message);
            error.details = Some(Box::new(
                json!({"baseline_base":old.base,"current_base":new.base,"deleted":deleted}),
            ));
            return Err(error);
        }
    }
    let needs = needs(&new.app, old.as_ref().map(|old| &old.app))?;
    for (operation, (_, reason)) in &needs {
        if !suites.iter().any(|suite| suite.operation == *operation) {
            return Err(invalid(format!("{operation} {reason} and has no cases.")));
        }
    }
    if let Some(error) = omitted(&new.app, &rules) {
        return Err(error);
    }

    let mut modules = Vec::new();
    let mut plans: Vec<Plan> = Vec::new();
    let mut heads = Vec::new();
    let mut variants = Vec::new();
    let edits = old.as_ref().map(|old| Edits::find(old, new));
    let constants = edits.as_ref().map(Edits::constants).unwrap_or_default();
    for (suite, rule) in suites.iter().zip(&rules) {
        let neighbors = rule.neighbors(&suite.cases);
        let first = suite.cases.len() + neighbors.len();
        let (flips, more) = flips(&suite.cases, &constants, first);
        if more.len() > MAX_FLIPS {
            return Err(Diagnostic::project(
                "K009",
                format!(
                    "The changed text names too many constants to try each in the cases of {}. Change less at a time or get the change approved.",
                    rule.operation
                ),
            ));
        }
        let inputs = suite.cases.iter().chain(&neighbors).chain(&more);
        let inputs = inputs
            .map(|c| rule.arguments(c))
            .collect::<Result<Vec<_>, _>>()?;
        let targets = targets(new, rule)?;
        let mut files = Vec::new();
        for target in &targets {
            for variant in &target.variants {
                let mut changed = new.sources.clone();
                changed.insert(target.module.clone(), variant.source.clone());
                let app = project::check_given(&new.manifest, &mut changed, &new.beside).map_err(|e| {
                    Diagnostic::at(
                        "K003",
                        &target.module,
                        target.start,
                        Message::framed(
                            shown!["The Kit cannot build the variant where this condition ", Name(variant.meaning), " · "],
                            &e.message,
                        ),
                    )
                })?;
                let file = format!("variant{}_{}", heads.len(), files.len());
                modules.push((
                    format!("{file}.erl"),
                    backend::generate(&app.modules[&target.module], &app.effects),
                ));
                files.push(vec![file]);
            }
        }
        let (module, name) = suite.operation.split_once('.').unwrap();
        heads.push(json!({
            "module":backend::beam_name(module),
            "function":aiv_core::erlang::escape_erlang_existing_name(name),
            "arguments":rule.shapes, "result":rule.result, "inputs":inputs
        }));
        variants.push(files);
        plans.push((suite, rule, neighbors, targets, flips, more));
    }

    // First each difference from the approved project undone on its own.
    let mut alone = Pass::default();
    let mut same = Vec::new();
    let mut together = Vec::new();
    let mut approved = Vec::new();
    if let Some(edits) = &edits {
        // An added declaration has no approved text. Its rows and alternatives follow.
        let undoable = |i: &usize| !edits.changes[*i].undo.is_empty();
        for i in (0..edits.changes.len()).filter(undoable) {
            let unit = i < edits.units;
            match alone.add(edits, &[i]) {
                Added::Same if unit => same.push(i),
                Added::Broken if unit => together.push(i),
                _ => {}
            }
        }
        for (_, text) in &edits.approved {
            approved.push((format!("approved{}.erl", approved.len()), text.clone()));
        }
    }
    let names = |files: &[(String, String)]| -> Vec<String> {
        let name = |(file, _): &(String, String)| file.trim_end_matches(".erl").to_string();
        files.iter().map(name).collect()
    };
    let compared = edits.as_ref().is_some_and(|edits| !edits.changes.is_empty());
    let all = match compared {
        true => alone.after(&variants, &names(&approved)),
        false => variants.clone(),
    };
    let results = observe(new, &heads, all, &[&modules, &approved, &alone.files])?;

    let mut mismatches = Vec::new();
    let mut total = 0;
    for ((suite, rule, ..), runs) in plans.iter().zip(&results) {
        total += suite.cases.len();
        for (case, answer) in suite.cases.iter().zip(&runs[0]) {
            if let Some(i) = answer["malformed"].as_u64() {
                return Err(invalid(format!(
                    "{} · {} · {} does not match its Aiv type.",
                    rule.operation, case.name, rule.parameters[i as usize]
                )));
            }
            if answer.get("value") != Some(&case.expect) {
                mismatches.push(json!({"operation":rule.operation,"case":case,"actual":answer}));
            }
        }
    }
    let fail = |mut error: Diagnostic, key: &str, rows: Vec<Value>| {
        error.details = Some(Box::new(
            json!({"cases_sha256":digest,"current_base":new.base,key:rows,"limit":LIMIT}),
        ));
        Err(error)
    };
    if let Some(first) = mismatches.first() {
        let error = Diagnostic::project(
            "K004",
            format!(
                "The rule disagrees with {} of {total} cases. First · {} · {} · expected {}, got {}.",
                mismatches.len(),
                first["operation"].as_str().unwrap(),
                first["case"]["name"].as_str().unwrap(),
                first["case"]["expect"],
                first["actual"].get("value").unwrap_or(&json!("a failure")),
            ),
        );
        return fail(error, "mismatches", mismatches);
    }

    let advice = |case: &Value| {
        format!(
            "Add the action of \"{}\" under actor {} and decide its outcome from the request.",
            case["like"].as_str().unwrap(),
            case["actor"]
        )
    };
    let mut survivors = Vec::new();
    let mut undecided = Vec::new();
    let mut reports = Vec::new();
    let mut first = None;
    for ((suite, rule, neighbors, targets, ..), runs) in plans.iter().zip(&results) {
        let count = suite.cases.len();
        let mut changed = runs[1..].iter();
        let mut rows = Vec::new();
        for target in targets {
            let line = new.line(&target.module, target.start);
            let file = format!("src/{}.{EXT}", target.module);
            let mut caught = json!({});
            for variant in &target.variants {
                let answers = changed.next().ok_or_else(incomplete)?;
                let differs = |i: &usize| answers[*i] != runs[0][*i];
                if let Some(i) = (0..count).find(differs) {
                    caught[variant.name] = json!(suite.cases[i].name);
                    continue;
                }
                let missing = (count..count + neighbors.len())
                    .find(differs)
                    .map(|i| missing_case(&neighbors[i - count], &runs[0][i]));
                let advice = missing.as_ref().map(advice).unwrap_or_else(|| "No supplied case changes its answer under a different actor. Add a case where only this comparison decides, or delete the comparison if none exists.".into());
                first.get_or_insert_with(|| {
                    Diagnostic::at(
                        "K007",
                        &target.module,
                        target.start,
                        format!(
                            "No case of {} notices when {} {}. {advice}",
                            rule.operation, target.text, variant.meaning
                        ),
                    )
                });
                survivors.push(json!({"operation":rule.operation,"file":file,"line":line,
                    "comparison":target.text,"variant":variant.name,"missing_case":missing}));
            }
            rows.push(json!({"file":file,"line":line,"comparison":target.text,"caught_by":caught}));
        }
        let mut report = json!({"operation":rule.operation,"receives":rule.receives(),
            "cases":count,"comparisons":rows});
        let need = needs.get(&rule.operation).map(|(need, _)| *need);
        // Only a decision names its identities in the case file.
        let need = need.or(suite.author.as_ref().map(|_| Need::Refusal));
        if let Some(need @ (Need::BothActors | Need::Refusal)) = need {
            if let Some(pair) = rule.pair(&suite.cases, need) {
                report["same_action"] = json!(pair.map(|case| &case.name));
            } else {
                let mut others = neighbors.iter().zip(&runs[0][count..]);
                let missing = others.find(|(other, answer)| {
                    let like = suite.cases.iter().find(|case| case.name == other.name);
                    let like = like.expect("neighbor of a case");
                    like.by_author() != other.by_author()
                        && (need != Need::Refusal
                            || refused(&like.expect) != refused(&answer["value"]))
                });
                let missing = missing.map(|(case, answer)| missing_case(case, answer));
                let requires = if need == Need::Refusal {
                    "allow an action for one actor and refuse the same action for another, one of them its author"
                } else {
                    "decide the same action for its author and for another actor"
                };
                undecided.push(
                    json!({"operation":rule.operation,"requires":requires,"missing_case":missing}),
                );
            }
        }
        reports.push(report);
    }
    if let Some(error) = first {
        return fail(error, "surviving", survivors);
    }
    if let Some(first) = undecided.first() {
        let case = Some(&first["missing_case"]).filter(|case| !case.is_null());
        let error = Diagnostic::project(
            "K008",
            format!(
                "The cases of {} never {}. {}",
                first["operation"].as_str().unwrap(),
                first["requires"].as_str().unwrap(),
                case.map(advice)
                    .unwrap_or_else(|| "Add such an action from the request.".into())
            ),
        );
        return fail(error, "undecided", undecided);
    }

    // Every difference from the approved project, with what examined it.
    let mut changes = Vec::new();
    let mut decided = Vec::new();
    if let (Some(edits), Some(old)) = (&edits, &old) {
        let place = |change: &Change| {
            let source = new.sources.get(&change.module);
            let line = source.map(|source| new.line(&change.module, change.at.min(source.len()) as u32));
            let mut row = json!({"kind":change.kind,"file":format!("src/{}.{EXT}", change.module),
                "line":line,"approved":change.approved,"here":change.here});
            if matches!(change.kind, "always" | "never") {
                row["kind"] = json!("comparison");
                row["made_to_hold"] = json!(change.kind);
            }
            row
        };
        changes = edits.changes.iter().map(place).collect();
        for &i in &same {
            changes[i]["compiles_to"] = json!("the_same_rule");
        }
        let taken_away = |build: &Build| build.changes.iter().all(|i| *i >= edits.units);
        let own: Vec<usize> = variants.iter().map(Vec::len).collect();
        let first = match compared {
            true => observed(&plans, old, &results, &own)?,
            false => Vec::new(),
        };
        // The builds that settle a change, each with what the cases say.
        let mut settled: Vec<(Vec<usize>, Seen)> = Vec::new();
        let forced = |i: &usize| matches!(edits.changes[*i].kind, "always" | "never");
        for (run, build) in alone.builds.iter().enumerate() {
            let (comparisons, rest): (Vec<usize>, Vec<usize>) = build.changes.iter().partition(|i| forced(i));
            for i in comparisons {
                settled.push((vec![i], judge(&first, run, true, true)?));
            }
            if rest.is_empty() {
                continue;
            }
            let seen = judge(&first, run, taken_away(build), false)?;
            let units = rest.iter().filter(|i| **i < edits.units);
            if seen.between {
                settled.push((rest, seen));
            } else {
                together.extend(units);
            }
        }
        // What cannot go back alone goes back with the like parts of its line,
        // then of its declaration, of its module, of the project, and at last
        // with every difference.
        together.sort();
        let mut wider = Pass::default();
        let mut tried: BTreeMap<Vec<usize>, Option<usize>> = BTreeMap::new();
        for &i in &together {
            for level in 0..5 {
                let group = edits.beside(i, &together, level);
                if group.len() > 1 && !tried.contains_key(&group) {
                    let run = match wider.add(edits, &group) {
                        Added::Run(run) => Some(run),
                        _ => None,
                    };
                    tried.insert(group, run);
                }
            }
        }
        let mut cannot = Vec::new();
        if !together.is_empty() {
            let results = match wider.builds.is_empty() {
                true => Vec::new(),
                false => observe(
                    new,
                    &heads,
                    wider.after(&vec![Vec::new(); heads.len()], &names(&approved)),
                    &[&approved, &wider.files],
                )?,
            };
            let second = match results.is_empty() {
                true => Vec::new(),
                false => observed(&plans, old, &results, &vec![0; heads.len()])?,
            };
            let mut done: Vec<usize> = Vec::new();
            for &i in &together {
                if done.contains(&i) {
                    continue;
                }
                let mut found = false;
                for level in 0..5 {
                    let group = edits.beside(i, &together, level);
                    let Some(Some(run)) = tried.get(&group) else {
                        continue;
                    };
                    let seen = judge(&second, *run, false, false)?;
                    if seen.between {
                        done.extend(group.iter().filter(|i| together.contains(i)));
                        settled.push((group, seen));
                        found = true;
                        break;
                    }
                }
                if !found {
                    cannot.push(i);
                }
            }
        }

        let mut unnoticed = Vec::new();
        let mut error = None;
        for (group, seen) in &settled {
            let parts: Vec<_> = group.iter().map(|i| changes[*i].clone()).collect();
            for &i in group {
                if changes[i].get("noticed_by").is_none_or(Value::is_null) {
                    changes[i]["noticed_by"] = seen.noticed.clone().unwrap_or(Value::Null);
                }
                if group.iter().filter(|i| **i < edits.units).count() > 1 {
                    changes[i]["undone_with"] = json!(group.len() - 1);
                }
            }
            if seen.noticed.is_some() {
                continue;
            }
            // A row or an alternative names the whole of what went with it.
            let all = group.iter().map(|i| &edits.changes[*i]);
            let whole = all.clone().find(|c| matches!(c.kind, "row" | "alternative"));
            let change = whole.unwrap_or(&edits.changes[group[0]]);
            let hint = seen.nearby.as_ref().map(advice).unwrap_or_default();
            let message = if matches!(change.kind, "always" | "never") {
                format!(
                    "No case notices when the new comparison {} {} holds. Add a case that only it decides, with its outcome from the request, or delete it. {hint}",
                    excerpt(&change.here),
                    change.kind
                )
            } else if whole.is_some() {
                format!(
                    "No case notices the new {} {}. Add a case that only it decides, with its outcome from the request, or delete it. {hint}",
                    change.kind,
                    excerpt(&change.here)
                )
            } else {
                let joined = |text: fn(&Change) -> &str| {
                    let texts: Vec<_> = all.clone().map(text).collect();
                    excerpt(&texts.join(" … "))
                };
                format!(
                    "No case notices this change from the approved project · approved {} · here {}. Restore the approved text, or add a case that the approved rule and this one decide differently, with its outcome from the request. {hint}",
                    joined(|c| &c.approved),
                    joined(|c| &c.here)
                )
            };
            error.get_or_insert_with(|| {
                Diagnostic::at("K009", &change.module, change.at as u32, message.trim_end().to_owned())
            });
            unnoticed.push(json!({"together":parts,"missing_case":seen.nearby}));
        }
        let whole = |i: &usize| edits.changes[*i].undo.is_empty() && edits.changes[*i].kind != "added";
        for i in cannot.into_iter().chain((0..edits.units).filter(whole)) {
            let change = &edits.changes[i];
            let message = format!(
                "The Kit cannot put the approved text back here, alone or with the other differences, so it cannot tell what this change decides · approved {} · here {}. Restore it or get the change approved.",
                excerpt(&change.approved),
                excerpt(&change.here)
            );
            error.get_or_insert_with(|| match new.sources.contains_key(&change.module) {
                true => Diagnostic::at("K009", &change.module, change.at as u32, message),
                false => Diagnostic::project("K009", message),
            });
            unnoticed.push(json!({"together":[changes[i]],"cannot_be_put_back":true}));
        }
        // A constant of the changed text that turns an agreed action into a
        // disputed one must do so in a supplied case, whatever shape holds it.
        for (suite, (_, rule, neighbors, _, flips, more)) in first.iter().zip(&plans) {
            let disputed = |flip: &&Flip| {
                suite.known
                    && suite.written.get(flip.from) == suite.approved.get(flip.from)
                    && suite.written.get(flip.input) != suite.approved.get(flip.input)
            };
            // One case for each actor that the value changes the answer for.
            let input = |flip: &Flip| match flip.supplied {
                true => &suite.cases[flip.input],
                false => &more[flip.input - suite.cases.len() - neighbors.len()],
            };
            let mut places: BTreeMap<_, Vec<&Flip>> = BTreeMap::new();
            for flip in flips.iter().filter(disputed) {
                let case = input(flip);
                let who = json!([case.actor, case.author]).to_string();
                let found = places.entry((flip.constant, &*flip.path, who)).or_default();
                found.push(flip);
            }
            for ((_, place, _), flips) in places {
                if let Some(flip) = flips.iter().find(|flip| flip.supplied) {
                    decided.push(json!({"operation":rule.operation,"place":place,
                        "decided_by":suite.cases[flip.input].name}));
                    continue;
                }
                let flip = flips[0];
                let case = input(flip);
                let message = format!(
                    "The approved {} and this one decide \"{}\" differently, and no case says which is right. Add that action as a case with its outcome from the request, or restore the approved text.",
                    rule.operation, case.name
                );
                error.get_or_insert_with(|| Diagnostic::project("K009", message));
                unnoticed.push(json!({"operation":rule.operation,"place":place,
                    "missing_case":{"like":suite.cases[flip.from].name,"actor":case.actor,
                    "author":case.author,"given":case.given,
                    "approved_returns":suite.approved[flip.input]["value"],
                    "rule_returns":suite.written[flip.input]["value"]}}));
            }
        }
        if let Some(error) = error {
            return fail(error, "unnoticed", unnoticed);
        }
        for (i, change) in edits.changes.iter().enumerate() {
            if change.kind == "added" {
                changes[i]["examined_through"] = json!("its_uses_rows_and_alternatives");
            }
        }
        // A part of new text that the Kit could not take away alone was
        // examined only with the change that holds it. The report says so.
        let part = |row: &Value| ["row", "alternative", "comparison"].iter().any(|kind| row["kind"] == *kind);
        for row in changes.iter_mut().filter(|row| part(row) && row.get("noticed_by").is_none()) {
            row["examined_through"] = json!("the_change_that_holds_it");
        }
    }

    // Name what nobody checked. None of these receives a known identity.
    for (operation, _) in operations(&new.app) {
        if !reports.iter().any(|row| row["operation"] == operation) {
            reports.push(json!({"operation":operation,"cases":0}));
        }
    }
    let status = match &old {
        None => "not_compared",
        Some(_) if !added.is_empty() => "only_covered_operations_added",
        Some(_) if !changes.is_empty() => "changes_examined",
        Some(_) => "same_as_baseline",
    };
    let compared_parts: &[&str] = match &old {
        None => &[],
        Some(_) => &[
            "aiv.toml",
            "product.toml",
            "decision.json",
            "infra",
            "query_fields",
            "stored_readers",
            "stored_types",
            "actor_comparisons",
            "sql_projection",
            "source_text",
        ],
    };
    show::json(&json!({"ok":true,"scope":"supplied_cases","cases_sha256":digest,"current_base":new.base,
            "baseline_base":old.as_ref().map(|o| &o.base),
            "authority":{"status":status,"compared":compared_parts,"added":added,
                "changes":changes,"constants":decided},
            "operations":reports,"limit":LIMIT}));
    Ok(())
}
