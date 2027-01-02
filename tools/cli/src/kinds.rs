//! The kinds of record of a service. Each one has a form with its readers, a rule in the module
//! with its name, and perhaps an address with operations. A service whose people stand in a file
//! of the operator has one kind and keeps its own checks (access.rs, web.rs). Here is what a
//! service has whose people and records are rows of the database.
// A Kit without a server checks these forms and serves none of them.
#![cfg_attr(not(feature = "server"), allow(dead_code))]
use crate::{
    Diagnostic,
    about::{self, Whose},
    operation::InterfaceType as Ty,
    project::{Checked, Entry},
    resources::{self, READERS, reader},
    runtime, typed_vote,
    web::{exported, fields},
};
use aiv_core::type_::PRELUDE_MODULE_NAME;
use aiv_transition::{KindForms, Served, form::{self, text_of}};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "server")]
use std::fmt::Write;

/// How many records can lie around one, each within the next.
const DEEPEST: usize = 4;
/// What an operation may ask the host for, with the type of each. A role has its own check.
const CONTEXT: [(&str, &str); 5] = [
    ("actor", "String"),
    ("author", "String"),
    ("key", "String"),
    ("now", "Int"),
    ("created", "Int"),
];
const CREATE: &str = "create";

/// One kind of record, as its forms and its type say it.
#[derive(Clone)]
pub(crate) struct Kind {
    pub(crate) name: String,
    pub(crate) ty: Ty,
    pub(crate) fields: BTreeMap<String, Ty>,
    /// The module with its rule, and whether the rule sees the new value alone.
    rule: String,
    unary: bool,
    /// The type, as the host reads and writes a value.
    schema: String,
    /// The lowest role that reads each field.
    pub(crate) roles: BTreeMap<String, String>,
    /// Who learns a field that these roles keep from them, under the field and what hands it on.
    pub(crate) learns: BTreeMap<String, String>,
    /// The fields that a page gets, each with whether every reader has it.
    pub(crate) shown: Vec<(String, bool)>,
    /// The field with the key of the record in which it lies, and the kind of that one.
    pub(crate) within: Option<(String, String)>,
    /// The field with a name that no other record in the same one has.
    pub(crate) named: Option<String>,
    /// The lowest role that changes one.
    pub(crate) write: String,
    share: Option<String>,
    when: BTreeMap<String, String>,
    /// State field, current state, optional time field and final state.
    pub(crate) deadline: Option<[String; 4]>,
    /// Whose the record is, and whose each field, as the form says it and what that means here.
    said: (String, BTreeMap<String, String>),
    whom: Whose,
    whose: BTreeMap<String, Whose>,
    pub(crate) served: Option<Served>,
    pub(crate) operations: BTreeMap<String, Operation>,
    /// The functions of its store that give a list.
    pub(crate) lists: Vec<&'static str>,
}

/// An operation that builds a new record or changes one.
#[derive(Clone)]
pub(crate) struct Operation {
    /// The function of the program, as order.place.
    pub(crate) function: String,
    pub(crate) input: Option<Ty>,
    /// The parameters in their order.
    given: Vec<Given>,
    pub(crate) context: Vec<String>,
    /// Whether it never refuses and gives the record alone.
    sure: bool,
}

#[derive(Clone)]
enum Given {
    /// The type as the host fills it.
    Context(String),
    Input(String),
    Old,
    /// The record that a field of something before it names.
    One { kind: String, from: From, field: String },
    /// Every record of a kind that the parameters before it name.
    All(String),
}

/// Where the field with a key stands.
#[derive(Clone, Copy)]
enum From {
    Input,
    Old,
    /// The parameter that the host has loaded at this place.
    Given(usize),
}

/// What the kinds of a service have together.
pub(crate) struct Rows {
    /// Of every form that says who may do what. An operator activates it.
    pub(crate) digest: String,
    /// What an approver signs for kinds with a deadline, including their helpers.
    pub(crate) deadline_rules: Option<String>,
    /// What an erasure takes and leaves, in words that an operator signs.
    pub(crate) leaves: Vec<String>,
    /// For how many days it can be undone, and how many the last backup lives, if somebody has said it.
    pub(crate) days: (u32, Option<u16>),
    pub(crate) report: Value,
    pub(crate) spec: Value,
    #[cfg(feature = "server")]
    dispatch: String,
}

fn refuse(kind: &str, folder: &str, why: impl Into<String>) -> Diagnostic {
    let why = why.into();
    Diagnostic::project("H014", format!("contracts/{folder}/{kind}.aivf · {why}"))
}

/// The kind whose key this type is.
pub(crate) fn key_of(ty: &Ty) -> Option<&str> {
    match ty {
        Ty::Named(_, module, name, _) if name == "Key" => module.strip_prefix(resources::KEYS),
        _ => None,
    }
}

fn plain(ty: &Ty, wanted: &str) -> bool {
    matches!(ty, Ty::Named(_, module, name, args)
        if module == PRELUDE_MODULE_NAME && name == wanted && args.is_empty())
}

/// The kinds whose keys a type can hold, at any depth.
fn holds(app: &Checked, ty: &Ty, found: &mut BTreeSet<String>) {
    if let Some(kind) = key_of(ty) {
        found.insert(kind.to_owned());
    } else if let Ty::Named(_, module, _, args) = ty {
        if module == PRELUDE_MODULE_NAME {
            args.iter().for_each(|ty| holds(app, ty, found));
        } else if app.modules.contains_key(module) && !states(app, ty).is_some_and(|all| !all.is_empty()) {
            fields(app, ty).values().for_each(|ty| holds(app, ty, found));
        }
    }
}

/// The constructors of a type that has several without fields.
fn states(app: &Checked, ty: &Ty) -> Option<Vec<String>> {
    let Ty::Named(_, module, name, _) = ty else { return None };
    let mut types = app.modules.get(module)?.definitions.custom_types.iter();
    let own = types.find(|own| own.name == name.as_str())?;
    let bare = own.constructors.iter().all(|one| one.arguments.is_empty());
    bare.then(|| own.constructors.iter().map(|one| one.name.to_string()).collect())
}

fn module_of(ty: &Ty) -> &str {
    match ty {
        Ty::Named(_, module, ..) => module,
        _ => "",
    }
}

fn name_of(ty: &Ty) -> &str {
    match ty {
        Ty::Named(_, _, name, _) => name,
        _ => "",
    }
}

fn listed<'a>(names: impl Iterator<Item = &'a String>) -> String {
    names.map(String::as_str).collect::<Vec<_>>().join(", ")
}

/// The one kind of a service whose people stand in a file.
pub(crate) fn of_file(app: &Checked) -> Option<Kind> {
    let gate = app.gate.as_ref()?;
    let rule = exported(app, &app.entry, "main")?;
    let ty = Ty::of(&rule.arguments[usize::from(!gate.unary)].type_, &mut BTreeMap::new());
    let report = gate.report();
    let roles = report["read"].as_object()?.iter();
    let web = app.web.as_ref();
    Some(Kind {
        name: resources::named(&gate.policy).to_owned(),
        fields: fields(app, &ty),
        ty,
        rule: app.entry.clone(),
        unary: gate.unary,
        schema: app.vote_shape.clone()?,
        roles: roles.map(|(field, role)| (field.clone(), role.as_str().unwrap_or("owner").to_owned())).collect(),
        learns: gate.policy.learns.clone(),
        shown: gate.shown.clone(),
        within: None,
        named: None,
        write: "owner".into(),
        share: None,
        when: BTreeMap::new(),
        deadline: None,
        said: Default::default(),
        whom: Whose::Nobody,
        whose: BTreeMap::new(),
        served: None,
        operations: BTreeMap::new(),
        lists: web.filter(|web| !web.report["collection"].is_null()).map(|_| "list").into_iter().collect(),
    })
}

/// Whether the rule in the entry of the program sees the new value alone.
#[cfg(feature = "server")]
pub(crate) fn unary(app: &Checked) -> bool {
    app.kinds.iter().any(|kind| kind.rule == app.entry && kind.unary)
}

/// Every kind of a service whose people are in the database, a record before what lies in it,
/// or the first thing that keeps the forms and the types apart.
pub(crate) fn check(
    app: &Checked,
    forms: &BTreeMap<String, KindForms>,
    paged: bool,
    days: (u32, Option<u16>),
) -> Result<(Vec<Kind>, Rows), Diagnostic> {
    if app.mode != Entry::Transaction || !paged && app.effects.values().any(|row| !row.is_empty()) {
        return Err(Diagnostic::project(
            "P420",
            "Access requires a typed transaction and pure application modules.",
        ));
    }
    let stores = resources::records(None, None, forms);
    let mut kinds = Vec::new();
    for (store, (name, form)) in stores.iter().zip(forms) {
        kinds.push(kind(app, forms, name, form, store)?);
    }
    let known: BTreeMap<_, _> = kinds.iter().map(|kind: &Kind| (kind.name.clone(), kind.clone())).collect();
    for kind in &mut kinds {
        let mut held = BTreeSet::new();
        holds(app, &kind.ty, &mut held);
        if let Some(other) = held.iter().find(|other| !known.contains_key(*other)) {
            return Err(refuse(&kind.name, "access", format!(
                "{} holds a {other}.Key, and no form says who reads a {other}. Fill it with aivk form access/{other}.",
                name_of(&kind.ty)
            )));
        }
        let Some(web) = kind.served.clone() else { continue };
        let named = web.create.iter().map(|function| (CREATE, function));
        let named = named.chain(web.update.iter().map(|(name, function)| (name.as_str(), function)));
        let mut all = BTreeMap::new();
        for (name, function) in named {
            all.insert(name.to_owned(), operation(app, &known, kind, name, function)?);
        }
        kind.operations = all;
    }
    let mut kinds = placed(kinds)?;
    let leaves = holders(&mut kinds)?;
    let rows = rows(app, &kinds, leaves, days)?;
    Ok((kinds, rows))
}

/// Find out whose every field is, and refuse what no erasure could do.
fn holders(kinds: &mut [Kind]) -> Result<Vec<String>, Diagnostic> {
    let nullable = |ty: &Ty| matches!(ty, Ty::Named(_, module, name, _) if module == PRELUDE_MODULE_NAME && name == "Result");
    let field = |ty: &Ty| match ty {
        Ty::Named(.., args) if nullable(ty) => about::Field { key: args.first().and_then(key_of).map(str::to_owned), empty: true },
        ty => about::Field { key: key_of(ty).map(str::to_owned), empty: false },
    };
    let kin = |kind: &Kind| about::Kin {
        fields: kind.fields.iter().map(|(name, ty)| (name.clone(), field(ty))).collect(),
        within: kind.within.as_ref().map(|(field, _)| field.clone()),
        owned: kind.within.is_none() || kind.owned().is_some(),
        whom: Some(kind.said.0.clone()),
        about: kind.said.1.clone(),
    };
    let all: about::All = kinds.iter().map(|kind| (kind.name.clone(), kin(kind))).collect();
    let leaves = about::list(&all).map_err(about::refuse)?;
    for kind in kinds {
        let own = &all[&kind.name];
        let whose = |answer: &str| about::whose(&all, &kind.name, answer).expect("listed above");
        kind.whom = whose(&kind.said.0);
        kind.whose = kind.fields.keys().map(|field| (field.clone(), whose(own.answer(field).unwrap_or_default()))).collect();
        let named: Vec<_> = kind.whose.values().filter_map(|whose| match whose { Whose::Named(field, _) => Some(field), _ => None }).collect();
        for field in own.about.keys() {
            let line = format!("{field}.about");
            let Some(ty) = kind.fields.get(field) else {
                let why = format!("The record has no field {field}. It has {}.", listed(kind.fields.keys()));
                return Err(about::refuse((kind.name.clone(), line, why)));
            };
            if own.within.as_ref() == Some(field) || named.contains(&field) {
                let why = format!("{field} says where the record lies or whom other fields are about, so it stays as long as they do. Give it the answer of about.whom, which is {}.", kind.said.0);
                return Err(about::refuse((kind.name.clone(), line, why)));
            }
            if kind.whose[field] != kind.whom && kind.whose[field] != Whose::Nobody && !nullable(ty) {
                let now = loose(ty).replace("own ", "");
                return Err(Diagnostic::project("U045", format!(
                    "contracts/access/{}.aivf · {line} · {field} can go while the record stays, and its type has no room for that. In src/{}.{} write {field} Result({now}, Nil), with Ok(..) around each value.",
                    kind.name, module_of(&kind.ty), crate::EXT
                )));
            }
        }
    }
    Ok(leaves)
}

/// The type of a kind beside its forms.
fn kind(
    app: &Checked,
    forms: &BTreeMap<String, KindForms>,
    name: &str,
    form: &KindForms,
    store: &resources::Record,
) -> Result<Kind, Diagnostic> {
    let wrong = |why: String| refuse(name, "access", why);
    let rule = name;
    let main = exported(app, rule, "main").ok_or_else(|| {
        wrong(format!(
            "Every kind of record has a rule, and src/{rule}.{} exports no main. Write main next {} = ... there, which says whether a new value is right.",
            crate::EXT, pascal(name)
        ))
    })?;
    let (schema, unary) = match main.arguments.len() {
        1 if main.return_type.is_bool() => (typed_vote::predicate(main, &app.modules)?, true),
        3 => (typed_vote::schema(main, &app.modules)?, false),
        _ => {
            return Err(wrong(format!(
                "{rule}.main is the rule of this kind, so its header is main next {0} = ... with a Bool, or main key next {0} prior = ... with a Decision.",
                pascal(name)
            )));
        }
    };
    if app.effects.get(&format!("{rule}.main")).is_none_or(|row| !row.is_empty()) {
        return Err(wrong(format!("{rule}.main is a rule, so it has no effects.")));
    }
    let ty = Ty::of(&main.arguments[usize::from(!unary)].type_, &mut BTreeMap::new());
    // A page has to recover one spelling from each value, as a client does.
    typed_vote::web_record(&ty, &app.modules)?;
    let record = name_of(&ty);
    if text_of(record) != name {
        return Err(wrong(format!(
            "{record} is the record of {rule}.main, so its form is access/{}. Give this one that name.",
            text_of(record)
        )));
    }
    let fields = fields(app, &ty);
    let missing = |field: &str| {
        wrong(format!("The record {record} has no field {field}. It has {}.", listed(fields.keys())))
    };
    let mut named = form.access.read.keys().chain(&form.within).chain(&form.named).chain(form.when.keys());
    if let Some(field) = named.find(|field| !fields.contains_key(*field)) {
        return Err(missing(field));
    }
    let roles: BTreeMap<_, _> = fields
        .keys()
        .map(|field| (field.clone(), form.access.read.get(field).cloned().unwrap_or("owner".into())))
        .collect();
    if let Some(role) = roles.values().find(|role| !READERS.contains(&role.as_str())) {
        return Err(wrong(format!("{role} is no reader. Use owner, editor, member or public.")));
    }
    let deadline = form.deadline.as_deref().map(|value| {
        let bad = |why: &str| wrong(format!("deadline.at · {why}"));
        let [field, from, ends, to] = form::deadline(value)
            .ok_or_else(|| bad("Write a state, a time field and a next state, as state.Held,ends,Available."))?;
        let names = fields.get(field).and_then(|ty| states(app, ty)).unwrap_or_default();
        if from == to || !names.iter().any(|s| s == from) || !names.iter().any(|s| s == to) {
            return Err(bad(&format!("Name two different states of {field} whose constructors have no fields.")));
        }
        let time = matches!(fields.get(ends), Some(Ty::Named(_, module, name, args))
            if module == PRELUDE_MODULE_NAME && name == "Result"
                && matches!(&args[..], [ok, error] if plain(ok, "Int") && plain(error, "Nil")));
        if !time {
            return Err(bad(&format!("Give {ends} the type Result(Int, Nil).")));
        }
        if roles[field] != roles[ends] {
            return Err(bad(&format!("Give {field} and {ends} the same readers.")));
        }
        if form.when.contains_key(field) || form.when.contains_key(ends) {
            return Err(bad("Neither the state nor its time can decide public.when."));
        }
        if form.whom != "nobody" || form.about.values().any(|who| who != "nobody") {
            return Err(bad("The record and every field must have about.whom=nobody."));
        }
        if form.access.share.is_some() || form.web.as_ref().is_some_and(|web| web.owned.is_some()) {
            return Err(bad("Use neither share.by nor owned on this kind. Share the record around it."));
        }
        Ok([field, from, ends, to].map(str::to_owned))
    }).transpose()?;
    let within = form.within.as_ref().map(|field| {
        let kind = key_of(&fields[field]).filter(|kind| forms.contains_key(*kind));
        let others: Vec<_> = forms.keys().filter(|own| *own != name).map(String::as_str).collect();
        let kind = kind.ok_or_else(|| resources::apart(name, record, field, &others))?;
        Ok::<_, Diagnostic>((field.clone(), kind.to_owned()))
    });
    let within = within.transpose()?;
    for (field, state) in &form.when {
        let fits = match plain(&fields[field], "Bool") {
            true => matches!(state.as_str(), "true" | "false"),
            false => states(app, &fields[field]).is_some_and(|all| all.contains(state)),
        };
        if !fits {
            return Err(wrong(format!(
                "public.when · {field} never says {state}. {}",
                match states(app, &fields[field]) {
                    Some(all) => format!("It says {}.", listed(all.iter())),
                    None => "Name a field with a few states or a Bool.".into(),
                }
            )));
        }
    }
    if !form.when.is_empty() && !store.open() {
        return Err(wrong(
            "public.when says which records everybody may see, and nobody but the people with a role reads a field. Give a field the reader public, or write public.when=none.".into(),
        ));
    }
    if let Some(field) = form.named.as_ref().filter(|field| !plain(&fields[*field], "String")) {
        return Err(wrong(format!("name.field · {field} is no String, and a name is a text for people.")));
    }
    // Whoever finds a record by its name knows the name.
    let most = roles.values().max_by_key(|role| reader(role)).filter(|_| form.named.is_some());
    if let (Some(field), Some(most)) = (&form.named, most)
        && reader(&roles[field]) < reader(most)
    {
        return Err(wrong(format!(
            "name.field · Whoever finds a {record} by its name knows the name. {} reads a part of a {record}, and {field} is for a smaller circle. Give {field}={most}.",
            if most == "public" { "Everybody".into() } else { format!("Each {most}") }
        )));
    }
    let served = form.web.clone();
    let owned = served.as_ref().is_some_and(|web| web.owned.is_some());
    if within.is_some() && !owned {
        // Whoever owns the record above is an editor here.
        let alone: Vec<_> = roles.iter().filter(|(_, role)| *role == "owner").map(|(field, _)| field).collect();
        if form.write == "owner" {
            return Err(wrong(format!(
                "write.by · A {record} belongs to no person, because people create it in the record above and are editors here, so nobody could write one. Give it write.by=editor. If each person has some of their own, give owned in contracts/web/."
            )));
        }
        if form.access.share.as_deref() == Some("owner") {
            return Err(wrong(format!(
                "share.by · Nobody owns a {record}, so nobody could share one. Write editor, or none if the people of the record above are enough."
            )));
        }
        if !alone.is_empty() {
            return Err(wrong(format!(
                "A {record} belongs to no person, so nobody could ever read {}. Whoever owns the record above is an editor here. Give {}, or owned in contracts/web/ if each person has some of their own.",
                listed(alone.iter().copied()),
                alone.iter().map(|field| format!("{field}=editor")).collect::<Vec<_>>().join(" ")
            )));
        }
    }
    if within.is_none() && served.is_none() {
        return Err(wrong(format!(
            "A {record} lies in no other record, so an operator starts one and its owner stores the first value at its address in JSON. It has none. Give it one with aivk form web/{name}s record={name}."
        )));
    }
    if let Some(web) = &served {
        address(app, name, web, &fields, &roles, within.is_some())?;
    }
    Ok(Kind {
        name: name.to_owned(),
        shown: store.shown(fields.keys()),
        ty,
        fields,
        rule: rule.to_owned(),
        unary,
        schema,
        roles,
        learns: form.access.learns.clone(),
        within,
        named: form.named.clone(),
        write: form.write.clone(),
        share: form.access.share.clone(),
        when: form.when.clone(),
        deadline,
        said: (form.whom.clone(), form.about.clone()),
        whom: Whose::Nobody,
        whose: BTreeMap::new(),
        lists: store.lists(),
        served,
        operations: BTreeMap::new(),
    })
}

fn pascal(name: &str) -> String {
    name.split('_').map(|part| part[..1].to_ascii_uppercase() + &part[1..]).collect()
}

/// The form with the address of a kind.
fn address(
    app: &Checked,
    name: &str,
    web: &Served,
    fields: &BTreeMap<String, Ty>,
    roles: &BTreeMap<String, String>,
    within: bool,
) -> Result<(), Diagnostic> {
    let own = web.form.strip_prefix("web/").unwrap_or(&web.form);
    let wrong = |why: String| refuse(own, "web", why);
    if !web.base.strip_prefix('/').is_some_and(crate::web::segment) {
        return Err(wrong("The name of this form is an address, so it has up to 64 lowercase letters, digits and _.".into()));
    }
    if web.owned.is_none() && web.create.is_some() && !within {
        return Err(wrong(format!(
            "create · Nobody may create a {name}: it lies in no other record, and each person has none of their own. Give owned and list=true, or within.field in access/{name}. Without them an operator makes the first one with aivk people own."
        )));
    }
    if web.update.len() > 32 || web.post.len() > 32 {
        return Err(wrong("A kind of record has at most 32 operations and 32 queries.".into()));
    }
    let most = roles.values().map(|role| reader(role)).max().unwrap_or(0).min(2);
    let seen = |field: &String| roles.get(field).is_some_and(|role| reader(role) >= most);
    for (query, operation) in &web.post {
        let clash = web.update.contains_key(query) || matches!(query.as_str(), "people" | "publish");
        if !crate::web::segment(query) || clash {
            return Err(refuse(query, "queries", "Give it another name of up to 64 lowercase letters, digits and _. An operation has this one, or the service."));
        }
        crate::web::question(app, query, operation, web.reads.get(query), &|field, ty| {
            seen(field) && fields.get(field) == Some(ty)
        })?;
    }
    Ok(())
}

/// The parameters of an operation and what the host gives for each of them.
fn operation(
    app: &Checked,
    kinds: &BTreeMap<String, Kind>,
    own: &Kind,
    name: &str,
    function: &str,
) -> Result<Operation, Diagnostic> {
    let web = own.served.as_ref().map_or("", |web| web.form.trim_start_matches("web/"));
    let field = if name == CREATE { "create".to_owned() } else { format!("update · {name}") };
    let wrong = |why: String| refuse(web, "web", format!("{field} · {why}"));
    let record = name_of(&own.ty);
    let (module, short) = function.split_once('.').expect("a judged name");
    let fun = exported(app, module, short).ok_or_else(|| {
        wrong(format!("{module} exports no {short}."))
            .unapproved(&["modules", module, "exports", short])
    })?;
    if app.effects.get(function).is_none_or(|row| !row.is_empty()) {
        return Err(wrong(format!("{function} decides about a record, so it has no effects.")));
    }
    let gives = Ty::of(&fun.return_type, &mut BTreeMap::new());
    // One that never refuses gives the record alone, or says nothing about the reason.
    let reason = |error: &Ty| plain(error, "Nil") || plain(error, "String") || !matches!(error, Ty::Named(..));
    let sure = gives == own.ty;
    let fits = matches!(&gives, Ty::Named(_, module, name, args)
        if module == PRELUDE_MODULE_NAME && name == "Result"
            && matches!(&args[..], [ok, error] if *ok == own.ty && reason(error)));
    if !fits && !sure {
        return Err(wrong(format!(
            "{function} gives a {record}, or a Result({record}, Nil) if it can refuse, or a Result({record}, String) with the reason."
        )));
    }
    let changes = name != CREATE;
    let mut given = Vec::new();
    // The keys that the parameters so far can hold, and where a field with one stands.
    let mut keys = BTreeSet::new();
    let mut places: Vec<(From, BTreeMap<String, Ty>)> = Vec::new();
    let (mut context, mut old) = (Vec::new(), false);
    let mut input: Option<(Ty, String)> = None;
    let all: Vec<_> = fun.arguments.iter().map(|arg| Ty::of(&arg.type_, &mut BTreeMap::new())).collect();
    let is_context = |ty: &Ty| is_context(app, ty);
    let kind_of = |ty: &Ty| kinds.values().find(|kind| kind.ty == *ty);
    // The input is there before the host loads anything, wherever it stands.
    for ty in all.iter().filter(|ty| kind_of(ty).is_none() && module_of(ty) != crate::project::DICT_MODULE) {
        if is_context(ty) {
            continue;
        }
        if let Some((first, _)) = &input {
            return Err(wrong(format!(
                "{function} takes two inputs, {} and {}. A person sends one, so put their fields together.",
                name_of(first), name_of(ty)
            )));
        }
        let shape = typed_vote::web_record(ty, &app.modules).map_err(|_| {
            wrong(format!(
                "{function} takes a {}. It can take what a person sends, which is a record of the program, a context with the fields role, actor, author, key, now or created, a record of the service, and a Dict(product.Key, Product) of them.",
                name_of(ty)
            ))
        })?;
        let fields = fields(app, ty);
        if let Some(taken) = fields.keys().find(|name| *name == "role" || CONTEXT.iter().any(|(own, _)| own == name)) {
            return Err(wrong(format!(
                "{} is what a person sends, and only the host says {taken}. Take that field out, or give {function} a second record with it alone.",
                name_of(ty)
            )));
        }
        holds(app, ty, &mut keys);
        places.push((From::Input, fields));
        input = Some((ty.clone(), shape));
    }
    for (arg, ty) in fun.arguments.iter().zip(&all) {
        let parameter = arg.get_variable_name().map(|name| name.to_string()).unwrap_or_default();
        if let Ty::Named(_, module, _, args) = ty
            && module == crate::project::DICT_MODULE
        {
            let kind = match &args[..] {
                [key, value] => key_of(key).and_then(|key| kinds.get(key)).filter(|kind| kind.ty == *value),
                _ => None,
            };
            let kind = kind.ok_or_else(|| {
                wrong(format!("{function} takes a Dict. The host gives one with the records that the parameters before it name, as products Dict(product.Key, Product)."))
            })?;
            if !keys.contains(&kind.name) {
                return Err(wrong(format!(
                    "Nothing before {parameter} in {function} names a {}, so the host has none to give.",
                    kind.name
                )));
            }
            holds(app, &kind.ty, &mut keys);
            given.push(Given::All(kind.name.clone()));
        } else if changes && !old && *ty == own.ty {
            old = true;
            holds(app, ty, &mut keys);
            places.push((From::Old, own.fields.clone()));
            given.push(Given::Old);
        } else if let Some(kind) = kind_of(ty) {
            let has = |(_, fields): &&(From, BTreeMap<String, Ty>)| {
                fields.get(&parameter).and_then(key_of) == Some(kind.name.as_str())
            };
            let Some((from, _)) = places.iter().find(has) else {
                return Err(wrong(format!(
                    "{function} takes {parameter} {}, and nothing before it has a field {parameter} {}.Key. The host gives the record whose key stands in the field with the name of the parameter.",
                    name_of(ty), kind.name
                )));
            };
            let place = Given::One { kind: kind.name.clone(), from: *from, field: parameter };
            holds(app, ty, &mut keys);
            places.push((From::Given(given.len()), kind.fields.clone()));
            given.push(place);
        } else if is_context(ty) {
            context = role(app, ty).map_err(&wrong)?;
            given.push(Given::Context(typed_vote::web_record(ty, &app.modules)?));
        } else if let Some((_, shape)) = &input {
            given.push(Given::Input(shape.clone()));
        }
    }
    if changes && !old {
        return Err(wrong(format!(
            "{function} changes the record {record}, so it takes the one that is there, as {short} old {record} = Ok({record}(..old, ...))."
        )));
    }
    // Without the field nobody knows in which record the new one would lie before it is made.
    let says = |field: &str, above: &str| {
        let fields = input.as_ref().map(|(ty, _)| fields(app, ty));
        fields.is_some_and(|fields| fields.get(field).and_then(key_of) == Some(above))
    };
    if name == CREATE
        && own.served.as_ref().is_some_and(|web| web.owned.is_none())
        && let Some((field, above)) = &own.within
        && !says(field, above)
    {
        return Err(wrong(format!(
            "Only an editor of the {above} creates a {record}, so the input of {function} says in which one. Give it the field {field} {above}.Key."
        )));
    }
    Ok(Operation { function: function.to_owned(), input: input.map(|(ty, _)| ty), given, context, sure })
}

/// Whether the host alone says every field of this record: who acts, on what and when.
pub(crate) fn is_context(app: &Checked, ty: &Ty) -> bool {
    app.modules.contains_key(module_of(ty)) && states(app, ty).is_none() && {
        let fields = fields(app, ty);
        fields.keys().all(|name| name == "role" || CONTEXT.iter().any(|(own, _)| own == name))
    }
}

/// The key and the record of a Dict that an operation takes.
pub(crate) fn in_dict(ty: &Ty) -> Option<(&Ty, &Ty)> {
    match ty {
        Ty::Named(_, module, _, args) if module == crate::project::DICT_MODULE => match &args[..] {
            [key, value] => Some((key, value)),
            _ => None,
        },
        _ => None,
    }
}

/// The fields of a context with their types, which the host knows.
fn role(app: &Checked, ty: &Ty) -> Result<Vec<String>, String> {
    let own = fields(app, ty);
    for (name, ty) in &own {
        if name == "role" {
            let all = states(app, ty).unwrap_or_default();
            let has = |role: &str| all.iter().any(|own| own == role);
            if !has("Owner") || !has("Editor") || all.iter().any(|own| !["Owner", "Editor", "Member"].contains(&own.as_str())) {
                return Err("role · Its type is Role = Owner | Editor in a module with types.".into());
            }
        } else if let Some((_, wanted)) = CONTEXT.iter().find(|(own, _)| own == name)
            && !plain(ty, wanted)
        {
            return Err(format!("The host says {name} as a {wanted}."));
        }
    }
    Ok(own.into_keys().collect())
}

/// A record before what lies in it. Refuse a circle, and more levels than a request looks at.
fn placed(mut open: Vec<Kind>) -> Result<Vec<Kind>, Diagnostic> {
    let above = |all: &[Kind], name: &str| {
        let own = all.iter().find(|kind| kind.name == name)?;
        own.within.as_ref().map(|(_, above)| above.clone())
    };
    let depth = |all: &[Kind], name: &str| {
        let mut line = vec![name.to_owned()];
        while let Some(next) = above(all, line.last().expect("the record itself")) {
            if line.contains(&next) || line.len() > DEEPEST {
                line.push(next);
                return Err(line);
            }
            line.push(next);
        }
        Ok(line.len())
    };
    let all = open.clone();
    for kind in &all {
        if let Err(line) = depth(&all, &kind.name) {
            return Err(refuse(&kind.name, "access", format!(
                "within.field · {}. A record lies in at most {DEEPEST} others, and never in itself.",
                line.join(" lies in ")
            )));
        }
    }
    open.sort_by_key(|kind| depth(&all, &kind.name).unwrap_or(0));
    Ok(open)
}

impl Kind {
    /// The rule of this kind, as product.main.
    pub(crate) fn main(&self) -> String {
        format!("{}.main", self.rule)
    }

    /// The type, as the host reads and writes a value.
    #[cfg(feature = "server")]
    pub(crate) fn shape(&self) -> &str {
        &self.schema
    }

    pub(crate) fn can_read(&self, role: &str, field: &str) -> bool {
        self.roles.get(field).is_some_and(|own| reader(own) >= reader(role))
    }

    /// Whether somebody who has not signed in reads a part of a record.
    pub(crate) fn open(&self) -> bool {
        self.shown.iter().any(|(field, _)| self.can_read("public", field))
    }

    /// The fields that a page gets, each with who reads it.
    pub(crate) fn readers(&self) -> BTreeMap<&str, &str> {
        let own = |(field, _): &'_ (String, bool)| self.roles.get_key_value(field);
        let named = self.shown.iter().filter_map(own);
        named.map(|(field, role)| (field.as_str(), role.as_str())).collect()
    }

    /// Whether a whole record goes with somebody whom these fields are about.
    #[cfg(feature = "server")]
    pub(crate) fn goes(&self, fields: &[&str]) -> bool {
        self.whom != Whose::Nobody && fields.iter().any(|field| self.whose.get(*field) == Some(&self.whom))
    }

    /// Whether each person creates records of their own.
    pub(crate) fn owned(&self) -> Option<u32> {
        self.served.as_ref()?.owned
    }

    /// The lowest role that lets somebody else in.
    pub(crate) fn share(&self) -> Option<&str> {
        self.share.as_deref()
    }

    /// Whether somebody may create one: each person their own, or whoever writes in the record
    /// above.
    pub(crate) fn grows(&self) -> bool {
        self.served.as_ref().is_some_and(|web| web.owned.is_some() || self.within.is_some())
    }

    /// Each operation that gets every record of a kind, with that kind, with the ones whose
    /// values can name so many, which are its own and those of the records that it gets before,
    /// and with the number of records that it gets one by one.
    pub(crate) fn loads(&self) -> Vec<(&str, Vec<&str>, &str, usize)> {
        let mut all = Vec::new();
        for (name, operation) in &self.operations {
            let single = operation.given.iter().filter(|given| matches!(given, Given::One { .. })).count();
            let mut before: Vec<_> = (name != CREATE).then_some(self.name.as_str()).into_iter().collect();
            for given in &operation.given {
                match given {
                    Given::One { kind, .. } => before.push(kind),
                    Given::All(kind) => {
                        all.push((name.as_str(), before.clone(), kind.as_str(), single));
                        before.push(kind);
                    }
                    _ => {}
                }
            }
        }
        all
    }

    /// The fields that a change can give another value. The record above stays, and so does the one
    /// that says whom all of this is about.
    pub(crate) fn changing(&self) -> BTreeMap<String, Ty> {
        let above = self.within.as_ref().map(|(field, _)| field.as_str());
        let whom = match &self.whom { Whose::Named(field, _) => Some(field.as_str()), _ => None };
        let own = self.fields.iter().filter(|(field, _)| above != Some(field.as_str()) && whom != Some(field.as_str()));
        own.map(|(field, ty)| (field.clone(), ty.clone())).collect()
    }

    /// Whether operations are the only way to change one.
    pub(crate) fn operated(&self) -> bool {
        self.operations.keys().any(|name| name != CREATE)
    }

    /// The type without what a stored record can do without: the order of the fields, the module
    /// of each type, another state of a set and a field that can be missing.
    fn baseline(&self) -> String {
        let mut own = BTreeMap::new();
        for (field, ty) in &self.fields {
            if !matches!(ty, Ty::Named(_, module, name, _) if module == PRELUDE_MODULE_NAME && name == "Result") {
                own.insert(field, ty);
            }
        }
        String::new() + &own.into_iter().map(|(field, ty)| format!("{field} {}\n", loose(ty))).collect::<String>()
    }

    /// The name of this kind in the database, which no other type of it has. Its keyed digest is
    /// in every key, so a changed type is another kind, and the others stay as they are.
    pub(crate) fn tag(&self) -> String {
        format!("{} {}", self.name, &runtime::shape_id(&self.baseline())[..32])
    }

    /// A line for each field with whose it is. The database remembers them, because what it has lies
    /// under the keys of these people.
    #[cfg(feature = "server")]
    pub(crate) fn answers(&self) -> Vec<String> {
        self.whose.iter().map(|(field, whose)| format!("{field} {}", whose.word())).collect()
    }

    /// Its report for `aivk inspect`.
    fn report(&self) -> Value {
        let mut own = json!({
            "kind":self.name, "read":self.roles, "write":self.write, "open":self.open(),
            "rule":format!("{}.main", self.rule), "about":{"whom":self.said.0, "fields":self.said.1},
        });
        if !self.learns.is_empty() {
            own["learns"] = json!(self.learns);
        }
        if let Some((field, above)) = &self.within {
            own["within"] = json!({"field":field,"kind":above});
        }
        if let Some(field) = &self.named {
            own["named"] = json!(field);
        }
        if let Some(role) = &self.share {
            own["share"] = json!(role);
        }
        if !self.when.is_empty() {
            own["public_when"] = json!(self.when);
        }
        if let Some([field, from, ends, to]) = &self.deadline {
            own["deadline"] = json!({"field":field, "from":from, "ends":ends, "to":to});
        }
        if let Some(web) = &self.served {
            own["address"] = json!(web.base);
            own["list"] = json!(web.list);
            if web.list {
                own["first"] = json!(if web.newest { "newest" } else { "oldest" });
            }
            if let Some(most) = web.owned {
                own["owned"] = json!(most);
            }
            if !web.post.is_empty() {
                own["queries"] = json!(web.post);
            }
        }
        if !self.operations.is_empty() {
            let one = |(name, own): (&String, &Operation)| {
                let given = own.given.iter().filter_map(|given| match given {
                    Given::One { kind, field, .. } => Some(json!({"kind":kind,"named_by":field})),
                    Given::All(kind) => Some(json!({"kind":kind,"named_by":"what stands before it"})),
                    _ => None,
                });
                let given: Vec<_> = given.collect();
                (name.clone(), json!({"operation":own.function,"context":own.context,"given":given}))
            };
            own["operations"] = Value::Object(self.operations.iter().map(one).collect());
        }
        own
    }
}

/// A type as a stored value shows it.
fn loose(ty: &Ty) -> String {
    let Ty::Named(_, module, name, args) = ty else { return "?".into() };
    let args: Vec<_> = args.iter().map(loose).collect();
    let own = match key_of(ty) {
        Some(kind) => format!("{kind}.Key"),
        None if module == PRELUDE_MODULE_NAME => name.clone(),
        None => format!("own {name}"),
    };
    if args.is_empty() { own } else { format!("{own}({})", args.join(" ")) }
}

/// Everything that a stored value of this type can have, a line for each field and state.
/// `aivk grants` compares it with the one of the version before.
fn spelled(app: &Checked, path: &str, ty: &Ty, lines: &mut BTreeSet<String>) {
    if let Some(kind) = key_of(ty) {
        lines.insert(format!("{path} {kind}.Key"));
    } else if let Some(all) = states(app, ty) {
        lines.extend(all.iter().map(|state| format!("{path} is {state}")));
    } else if let Ty::Named(_, module, name, args) = ty {
        if module == PRELUDE_MODULE_NAME {
            let inner = format!("{path} {name}");
            match args.first() {
                Some(item) => {
                    lines.insert(inner.clone());
                    spelled(app, &inner, item, lines);
                }
                None => drop(lines.insert(inner)),
            }
        } else {
            for (field, ty) in fields(app, ty) {
                let own = if path.is_empty() { field } else { format!("{path}.{field}") };
                spelled(app, &own, &ty, lines);
            }
        }
    }
}

/// What the kinds have together, for the operator, a client and the host.
fn rows(app: &Checked, kinds: &[Kind], leaves: Vec<String>, days: (u32, Option<u16>)) -> Result<Rows, Diagnostic> {
    let mut bases = BTreeSet::new();
    for web in kinds.iter().filter_map(|kind| kind.served.as_ref()) {
        bases.insert(web.base.clone());
    }
    let reports: Vec<_> = kinds.iter().map(Kind::report).collect();
    let types: Vec<_> = kinds.iter().map(|kind| (&kind.name, &kind.schema)).collect();
    let signed: Vec<_> = kinds.iter().map(|kind| (&kind.name, &kind.served)).collect();
    let digest = runtime::shape_id(&json!(["aiv/kinds v1", reports, types, signed]).to_string());
    let report = json!({
        "policy":digest, "identity":"database", "transport":"loopback", "authentication":"bearer",
        "request_ids":"per_person_and_record", "delivery":"filtered", "kinds":reports
    });
    Ok(Rows {
        digest,
        deadline_rules: None,
        leaves,
        days,
        report,
        spec: crate::web::openapi::kinds(app, kinds),
        #[cfg(feature = "server")]
        dispatch: dispatch(app, kinds)?,
    })
}

/// The rule and operations of each timed kind, including all their imports. Use the
/// digests of the files as read, before lowering or repairs. A page alone is no rule.
pub(crate) fn deadline_rules(config: &str, files: &BTreeMap<String, String>) -> Result<String, Diagnostic> {
    let spec = aiv_transition::manifest(config)?;
    let mut pending = Vec::new();
    for (name, kind) in spec.kinds.iter().filter(|(_, kind)| kind.deadline.is_some()) {
        pending.push(name.as_str());
        if let Some(web) = &kind.web {
            let operations = web.create.iter().chain(web.update.values()).chain(web.post.values());
            pending.extend(operations.filter_map(|operation| Some(operation.split_once('.')?.0)));
        }
    }
    let mut modules = BTreeMap::new();
    while let Some(name) = pending.pop() {
        if !modules.contains_key(name)
            && let Some(policy) = spec.modules.get(name)
        {
            let file = crate::project::file(name);
            let source = files.get(&file).ok_or_else(|| Diagnostic::project(
                "A005", format!("Cannot approve the deadline rule without {file}.")
            ))?;
            modules.insert(name, (policy, source));
            pending.extend(policy.imports.iter().map(String::as_str));
        }
    }
    let kept = |operation: &str| operation.split_once('.').is_some_and(|(module, _)| modules.contains_key(module));
    let inputs: BTreeMap<_, _> = spec.inputs.iter().filter(|(name, _)| kept(name)).collect();
    let generated: BTreeMap<_, _> = spec.transitions.iter().filter(|(name, _)| kept(name)).collect();
    Ok(runtime::shape_id(&json!(["aiv/deadline rules v1", modules, inputs, generated]).to_string()))
}

/// Keep the grant identity separate from the type and storage identities.
pub(crate) fn bind_deadlines(app: &mut Checked, config: &str) -> Result<(), Diagnostic> {
    if let Some(rows) = &mut app.rows
        && app.kinds.iter().any(|kind| kind.deadline.is_some())
    {
        let rules = deadline_rules(config, &app.files)?;
        rows.digest = runtime::shape_id(&json!(["aiv/kinds deadlines v1", rows.digest, rules]).to_string());
        rows.report["policy"] = json!(rows.digest);
        rows.report["deadline_rules_sha256"] = json!(rules);
        rows.deadline_rules = Some(rules);
    }
    Ok(())
}

/// The functions of the program for the host, and what it has to know about each kind.
#[cfg(feature = "server")]
fn dispatch(app: &Checked, kinds: &[Kind]) -> Result<String, Diagnostic> {
    let word = |text: &str| format!("<<\"{text}\">>");
    let called = |function: &str| {
        let (module, name) = function.split_once('.').expect("a judged name");
        let name = aiv_core::erlang::escape_erlang_existing_name(name);
        format!("'{}':'{name}'", crate::backend::beam_name(module))
    };
    let holder = |whose: &Whose| match whose {
        Whose::Nobody => "nobody".into(),
        Whose::Owner => "owner".into(),
        Whose::Itself => "itself".into(),
        Whose::Above(up, _) => format!("{{above,{up}}}"),
        Whose::Named(field, kind) => format!("{{named,{},{}}}", word(field), word(kind)),
    };
    let names: Vec<_> = kinds.iter().map(|kind| word(&kind.name)).collect();
    let mut out = format!(
        "web_collection_default() -> {}.\nweb_collection_max() -> {}.\nkinds() -> [{}].\n",
        crate::web::COLLECTION_DEFAULT,
        crate::web::COLLECTION_MAX,
        names.join(",")
    );
    for kind in kinds {
        let pairs = |all: Vec<String>| format!("#{{{}}}", all.join(","));
        let roles = kind.roles.iter().map(|(field, role)| format!("{} => {role}", word(field)));
        let shown = kind.shown.iter().map(|(field, plain)| format!("{} => {plain}", word(field)));
        let when = kind.when.iter().map(|(field, state)| {
            let state = match state.as_str() {
                "true" | "false" => state.clone(),
                state => word(state),
            };
            format!("{} => {state}", word(field))
        });
        let most = kind.roles.values().map(|role| reader(role)).max().unwrap_or(0);
        let web = kind.served.as_ref();
        let named = |value: Option<&str>| value.map_or("none".into(), word);
        let deadline = kind.deadline.as_ref().map_or_else(|| "none".into(), |fields| {
            format!("{{{}}}", fields.each_ref().map(|field| word(field)).join(","))
        });
        let mut lines = BTreeSet::new();
        spelled(app, "", &kind.ty, &mut lines);
        let lines: Vec<_> = lines.into_iter().collect();
        writeln!(
            out,
            "kind({}) -> #{{name => {0}, tag => {}, within => {}, least => {}, share => {}, owned => {}, list => {}, newest => {}, base => {}, key => {}, created => {}, operated => {}, reads => {}, says => {}, deadline => {deadline}, roles => {}, shown => {}, whom => {}, about => {}, stands => {}, answers => {}, type => {}, shape => {}}};",
            word(&kind.name),
            word(&kind.tag()),
            kind.within.as_ref().map_or("none".into(), |(field, above)| format!("{{{},{}}}", word(field), word(above))),
            if kind.write == "editor" { 2 } else { 3 },
            kind.share.as_deref().unwrap_or("none"),
            kind.owned().unwrap_or(0),
            web.is_some_and(|web| web.list),
            web.is_some_and(|web| web.newest),
            named(web.map(|web| web.base.as_str())),
            named(kind.named.as_deref()),
            kind.operations.contains_key(CREATE),
            kind.operated(),
            READERS[most],
            pairs(when.collect()),
            pairs(roles.collect()),
            pairs(shown.collect()),
            holder(&kind.whom),
            pairs(kind.whose.iter().map(|(field, whose)| format!("{} => {}", word(field), holder(whose))).collect()),
            kind.whose.values().any(|whose| *whose == Whose::Itself),
            word(&kind.answers().join("\\n")),
            word(&lines.join("\\n")),
            kind.schema,
        )
        .unwrap();
    }
    out += "kind(_) -> error(no_kind).\n";
    for kind in kinds {
        let own = word(&kind.name);
        let rule = called(&format!("{}.main", kind.rule));
        match kind.unary {
            true => writeln!(out, "kind_vote({own}, _, Next, _) -> case {rule}(Next) of true -> commit; false -> {{reject,<<\"invalid\">>}} end;"),
            false => writeln!(out, "kind_vote({own}, Key, Next, Prior) -> {rule}(Key, Next, Prior);"),
        }
        .unwrap();
    }
    out += "kind_vote(_, _, _, _) -> error(no_kind).\n";
    let mut runs = String::new();
    for kind in kinds {
        for (name, own) in &kind.operations {
            let input = own.given.iter().find_map(|given| match given {
                Given::Input(shape) => Some(shape.as_str()),
                _ => None,
            });
            // The host loads in this order, and the numbers of the places count what it loads.
            let mut loaded = Vec::new();
            let mut places = BTreeMap::new();
            let (mut loads, mut args) = (Vec::new(), Vec::new());
            for (at, given) in own.given.iter().enumerate() {
                args.push(match given {
                    Given::Context(shape) => format!("web_project({shape}, Ctx)"),
                    Given::Input(shape) => format!("decode_record({shape}, Input)"),
                    Given::Old => "Old".into(),
                    Given::One { .. } | Given::All(_) => {
                        loaded.push(format!("L{at}"));
                        places.insert(at, loaded.len());
                        format!("L{at}")
                    }
                });
                match given {
                    Given::One { kind, from, field } => {
                        let from = match from {
                            From::Input => "input".to_owned(),
                            From::Old => "old".to_owned(),
                            From::Given(at) => places[at].to_string(),
                        };
                        loads.push(format!("{{one,{},{from},{}}}", word(kind), word(field)));
                    }
                    Given::All(kind) => loads.push(format!("{{all,{}}}", word(kind))),
                    _ => {}
                }
            }
            let asks: Vec<_> = own.context.iter().map(|field| word(field)).collect();
            writeln!(
                out,
                "kind_ask({}, {}) -> {{{}, [{}], [{}]}};",
                word(&kind.name), word(name), input.unwrap_or("none"), loads.join(","), asks.join(",")
            )
            .unwrap();
            writeln!(
                runs,
                "kind_run({}, {}, {}, {}, {}, [{}]) -> {}({};",
                word(&kind.name), word(name),
                if args.iter().any(|arg| arg.ends_with("Ctx)")) { "Ctx" } else { "_" },
                if args.iter().any(|arg| arg.ends_with("Input)")) { "Input" } else { "_" },
                if args.iter().any(|arg| arg == "Old") { "Old" } else { "_" },
                loaded.join(","),
                match own.sure {
                    true => format!("{{ok, {}", called(&own.function)),
                    false => called(&own.function),
                },
                args.join(", ") + if own.sure { ")}" } else { ")" }
            )
            .unwrap();
        }
    }
    out += "kind_ask(_, _) -> none.\n";
    out += &runs;
    out += "kind_run(_, _, _, _, _, _) -> error(no_operation).\n";
    // The queries of every kind, as a service with one kind has them.
    let (mut fields, mut calls) = (String::new(), String::new());
    for kind in kinds {
        let own = word(&kind.name);
        for (name, function) in kind.served.iter().flat_map(|web| &web.post) {
            let reads = kind.served.as_ref().and_then(|web| web.reads.get(name));
            let (call, selected) = crate::web::question(app, name, function, reads, &|_, _| true)?;
            writeln!(fields, "kind_query({own}, {}) -> [{selected}];", word(name)).unwrap();
            writeln!(calls, "kind_answer({own}, {}, Value, Request) ->\n{call};", word(name)).unwrap();
        }
    }
    writeln!(out, "{fields}kind_query(_, _) -> none.\n{calls}kind_answer(_, _, _, _) -> throw(bad_record).").unwrap();
    Ok(out)
}

#[cfg(feature = "server")]
impl Rows {
    pub(crate) fn host(&self) -> String {
        [
            format!("gate_digest() -> <<\"{}\">>.", self.digest),
            self.dispatch.clone(),
            aiv_http::WEB_CODEC.into(),
            aiv_http::WEB_ANSWER.into(),
            aiv_http::KINDS.into(),
        ]
        .join("\n")
    }
}
