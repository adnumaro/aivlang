//! What people can ask of a program is one type, `Act`. A form or a button of a page is made
//! of one of its values, and a submission is read back into one (packages/core/pages.erl).
//! The contract of its module names the function with the words for what goes wrong before
//! there is an act, and for an answer that never arrives.
use crate::{
    Diagnostic, describe,
    effects::{function_name, is_constructor},
    equations::{forms, html},
    operation::InterfaceType as Ty,
    pages::{self, CARRIED, Kind, Site, binary, declared, function, word},
    project::Checked,
    web::{exported, fields, record_families},
};
use aiv_core::{
    ast::{
        Pattern, Statement, TypedAssignment, TypedExpr, TypedPattern,
        visit::{self, Visit},
    },
    erlang::escape_erlang_existing_name,
    strings::to_snake_case,
    type_::{PRELUDE_MODULE_NAME, Type, ValueConstructorVariant},
};
use aiv_transition::{Acts as Contract, form, show::Message};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub(crate) const ACT: &str = "Act";

/// One constructor of `Act` with its fields.
#[derive(Clone)]
pub(crate) struct Act {
    pub(crate) name: String,
    fields: Vec<(String, Kind)>,
    /// What the service does for it, and nothing if it changes nothing.
    does: Option<String>,
    /// The field with the key of the record that it changes, and the kind of that record.
    changes: Option<(String, String)>,
    /// The operation and its fields, as Erlang for the host.
    #[cfg(feature = "server")]
    host: String,
}

/// The acts of a checked program.
#[derive(Clone)]
pub(crate) struct Acts {
    pub(crate) module: String,
    #[cfg(feature = "server")]
    done: String,
    #[cfg(feature = "server")]
    refused: Option<String>,
    say: String,
    pub(crate) all: Vec<Act>,
}

impl Acts {
    /// The acts that the service does something for.
    #[cfg(feature = "server")]
    pub(crate) fn doing(&self) -> impl Iterator<Item = &str> {
        let own = self.all.iter().filter(|act| act.does.is_some());
        own.map(|act| &*act.name)
    }

    /// The act that a form names so, with what the service does for it.
    #[cfg(feature = "server")]
    fn named(&self, own: &str) -> Option<(&Act, &str)> {
        let mut all = self.all.iter();
        let act = all.find(|act| word(&act.name) == own)?;
        Some((act, act.does.as_deref()?))
    }

    /// Its name in the source.
    #[cfg(feature = "server")]
    pub(crate) fn spelled(&self, own: &str) -> Option<&str> {
        self.named(own).map(|(act, _)| &*act.name)
    }

    /// Whether this act publishes a record.
    #[cfg(feature = "server")]
    pub(crate) fn publishes(&self, name: &str) -> bool {
        let mut all = self.all.iter();
        all.any(|act| act.name == name && act.host.starts_with("{publish,"))
    }

    /// Every value of a field, as a form and as the source write it, if its type has a few
    /// with names.
    #[cfg(feature = "server")]
    pub(crate) fn values(&self, own: &str, field: &str) -> Option<Vec<(String, String)>> {
        let (act, _) = self.named(own)?;
        let mut kind = &act.fields.iter().find(|(name, _)| name == field)?.1;
        while let Kind::Optional(inner) | Kind::List(inner) = kind {
            kind = inner;
        }
        match kind {
            Kind::Set(all) => Some(all.iter().map(|name| (word(name), name.clone())).collect()),
            _ => None,
        }
    }

    /// What somebody could write into a field that has to be filled.
    #[cfg(feature = "server")]
    pub(crate) fn plain(&self, own: &str, field: &str) -> Option<String> {
        let (act, _) = self.named(own)?;
        let mut kind = &act.fields.iter().find(|(name, _)| name == field)?.1;
        while let Kind::Own(_, inner) = kind {
            kind = inner;
        }
        Some(match kind {
            Kind::Text => "Word".into(),
            Kind::Int => "1".into(),
            Kind::Day => "2026-12-31".into(),
            Kind::Bool => "false".into(),
            Kind::Set(all) => word(all.first()?),
            Kind::Own(..) | Kind::Optional(_) | Kind::List(_) => return None,
        })
    }

    /// The constructors of the acts that do something in the service, as Erlang.
    #[cfg(feature = "server")]
    pub(crate) fn tags(&self) -> String {
        let all = self.doing().map(|name| format!("'{}'", to_snake_case(name)));
        all.collect::<Vec<_>>().join(",")
    }

    /// Whether the service does something for this act.
    #[cfg(feature = "server")]
    pub(crate) fn does(&self, name: &str) -> bool {
        self.all.iter().any(|act| act.name == name && act.does.is_some())
    }

    /// The acts for whoever asks what the program has, with the pages that offer each one.
    pub(crate) fn report(&self, site: Option<&Site>) -> serde_json::Value {
        let act = |act: &Act| {
            let fields: Vec<_> = act.fields.iter().map(|(name, _)| name).collect();
            serde_json::json!({"act":act.name,"fields":fields,"does":act.does,"offered":self.offered(act, site)})
        };
        let all: Vec<_> = self.all.iter().map(act).collect();
        serde_json::json!({"type":format!("{}.{ACT}", self.module),"say":self.say,"acts":all})
    }

    pub(crate) fn offered(&self, act: &Act, site: Option<&Site>) -> Vec<String> {
        let pages = site.map_or(&[][..], |site| &site.pages);
        let pages = pages.iter().filter(|page| page.asks.contains(&act.name));
        pages.map(|page| page.name.clone()).collect()
    }
}

fn named(ty: &Type, module: &str, name: &str) -> bool {
    ty.named_type_name()
        .is_some_and(|(own, ty)| own == module && ty == name)
}

/// The contract and the type `Act` together, or everything that keeps them apart. `page` is the
/// module of the type Page, if the program has pages.
pub(crate) fn check(app: &Checked, spec: &Contract, page: Option<&str>) -> Result<Acts, Diagnostic> {
    let file = form::ACTS.place(&spec.module, form::file::AIVF);
    let refuse = |why: String| Diagnostic::project("H006", format!("{file} · {why}"));
    let page = page.ok_or_else(|| {
        refuse("This program has no pages, so nobody can send a form. Name the module with the type Page, as aivk form pages/sitemap view=site.view Home.path=/.".into())
    })?;
    let source = format!("src/{}.{}", spec.module, crate::EXT);
    let Some(module) = app.modules.get(&spec.module) else {
        return Err(refuse(format!(
            "{source} does not exist. The form has the name of the module with the type Act."
        )));
    };
    let Some(own) = declared(module, ACT) else {
        return Err(refuse(format!(
            "{source} has no type Act. Write one with a constructor for each thing that a person can ask, as Act = Rename(key task.Key, title String) | Finish(key task.Key)."
        )));
    };
    let names: Vec<_> = own.constructors.iter().map(|one| one.name.as_str()).collect();
    DONE.check(app, spec, page, &spec.done)?;
    DONE.rows(app, &spec.done, (&spec.module, ACT), &names)?;
    let mut all = Vec::new();
    // Where the refusals name a field, and why it is none if no act that comes there has it.
    let mut fields_of_refusals = BTreeMap::new();
    let offers = operations(app);
    if let Some(name) = spec
        .does
        .keys()
        .find(|name| own.constructors.iter().all(|one| one.name != **name))
    {
        return Err(refuse(format!(
            "{name} is no act of {source}. Take it out with aivk form acts/{}.{name} --remove.",
            spec.module
        )));
    }
    for one in &own.constructors {
        let mut fields = Vec::new();
        let mut types = Vec::new();
        for field in &one.arguments {
            let Some((_, label)) = &field.label else {
                return Err(refuse(format!(
                    "{0} has a field without a name. Give it one in {source}, as {0}(title String).",
                    one.name
                )));
            };
            let Some(kind) = Kind::of(&field.type_, &app.modules) else {
                let mut ty = Default::default();
                field.ast.print(&mut ty);
                return Err(Diagnostic::at(
                    "H007",
                    &spec.module,
                    field.location.start,
                    format!(
                        "A form cannot send the field {label} of {}: no text says a {ty}. {CARRIED} It can also be a Result(T, Nil) or a List(T) with one of these.",
                        one.name
                    ),
                ));
            };
            types.push((
                label.to_string(),
                Ty::of(&field.type_, &mut BTreeMap::new()),
            ));
            fields.push((label.to_string(), kind));
        }
        let name = one.name.to_string();
        let does = spec.does.get(&name).cloned();
        let doing = Doing {
            act: &name,
            types: &types,
            command: format!("aivk form acts/{} {name}.does", spec.module),
            documents: app.gate.as_ref().is_some_and(|gate| gate.documents),
            rows: app.rows.is_some(),
        };
        doing.fits(&offers, does.as_deref()).map_err(&refuse)?;
        answers(app, spec, &doing, &offers, does.is_some(), &mut fields_of_refusals)?;
        let own = offers.iter().find(|own| Some(&own.name) == does.as_ref());
        all.push(Act {
            changes: own.and_then(Operation::changes),
            #[cfg(feature = "server")]
            host: own.map_or(Ok("none,[]".into()), |own| own.host(app, &types))?,
            name,
            fields,
            does,
        });
    }
    if let Some(refused) = &spec.refused {
        REFUSED.check(app, spec, page, refused)?;
    }
    let mut unknown = fields_of_refusals.into_iter();
    if let Some(((module, at), Some(why))) = unknown.find(|(_, why)| why.is_some()) {
        return Err(Diagnostic::at("H012", &module, at, why));
    }
    SAY.check(app, spec, page, &spec.say)?;
    SAY.rows(app, &spec.say, (html::MODULE, "Trouble"), &TROUBLES)?;
    Ok(Acts {
        module: spec.module.clone(),
        #[cfg(feature = "server")]
        done: spec.done.clone(),
        #[cfg(feature = "server")]
        refused: spec.refused.clone(),
        say: spec.say.clone(),
        all,
    })
}

/// What a service does with one of its records, in the words of a contract.
struct Operation {
    /// The type of the record and what happens to it, as task.change.
    name: String,
    /// The record above this one, if it has one, and whether the act names this one.
    keys: Vec<(String, Ty)>,
    fields: Vec<(String, Ty)>,
    /// Whether every field has to be there. A change leaves the others as they are.
    whole: bool,
    work: Work,
}

#[derive(Clone, PartialEq)]
enum Work {
    Change,
    /// With the field that says in which record the new one lies, and the kind of that record.
    Create {
        built: bool,
        within: Option<(String, String)>,
    },
    /// An operation of the program that changes a record.
    Own(String),
    Publish,
    /// An operation of a record inside another one.
    Child(String),
}

impl Operation {
    /// The kind of the record, as `task` in task.change.
    fn record(&self) -> &str {
        self.name.split('.').next().unwrap_or_default()
    }

    /// The field with the key of the record that is there already, and its kind.
    fn changes(&self) -> Option<(String, String)> {
        let own = matches!(self.work, Work::Change | Work::Publish | Work::Own(_));
        own.then(|| ("key".into(), self.record().into()))
    }

    /// Whether no page can show the version of the record that it changes. A view reads the
    /// main record alone.
    fn unread(&self) -> bool {
        matches!(&self.work, Work::Child(name) if name != "create")
    }

    /// What the host has to know (packages/http/acts.hrl).
    #[cfg(feature = "server")]
    fn host(&self, app: &Checked, types: &[(String, Ty)]) -> Result<String, Diagnostic> {
        let at = |name: &str| types.iter().position(|(own, _)| own == name).map_or(0, |at| at + 2);
        let kind = binary(self.record());
        let does = match &self.work {
            Work::Change => format!("{{change,{kind},{}}}", at("key")),
            Work::Publish => format!("{{publish,{kind},{}}}", at("key")),
            Work::Create { built, within } => {
                let above = within.as_ref().filter(|(field, _)| at(field) > 0);
                let above = above.map_or("none".into(), |(field, above)| format!("{{{},{}}}", binary(above), at(field)));
                format!("{{create,{kind},{},{above}}}", if *built { "input" } else { "value" })
            }
            Work::Own(name) => format!("{{operation,{kind},{},{}}}", binary(name), at("key")),
            Work::Child(name) => format!("{{child,{},{}}}", binary(name), at(&self.keys[0].0)),
        };
        let mut fields = Vec::new();
        for (name, ty) in self.fields.iter().filter(|(name, _)| at(name) > 0) {
            let shape = crate::typed_vote::case_value(ty, &app.modules)?;
            fields.push(format!("{{{},{},{shape}}}", binary(name), at(name)));
        }
        Ok(format!("{does},[{}]", fields.join(",")))
    }
}

fn key(record: &str) -> Ty {
    Ty::Named(
        "application".into(),
        format!("{}{record}", pages::KEYS),
        "Key".into(),
        vec![],
    )
}

/// What people can do with each kind of record of a service whose people are in the database.
fn of_kinds(app: &Checked) -> Vec<Operation> {
    let mut all = Vec::new();
    for kind in &app.kinds {
        let one = |name: &str, own: bool, fields, whole, work| Operation {
            name: format!("{}.{name}", kind.name),
            keys: own.then(|| ("key".to_owned(), key(&kind.name))).into_iter().collect(),
            fields,
            whole,
            work,
        };
        let taken = |own: &crate::kinds::Operation| -> Vec<(String, Ty)> {
            own.input.iter().flat_map(|ty| fields(app, ty)).collect()
        };
        if !kind.operated() {
            all.push(one("change", true, kind.changing().into_iter().collect(), false, Work::Change));
        }
        for (name, own) in &kind.operations {
            if name != "create" {
                all.push(one(name, true, taken(own), true, Work::Own(name.clone())));
            }
        }
        if kind.grows() {
            let own = kind.operations.get("create");
            let fields = own.map_or_else(|| kind.fields.clone().into_iter().collect(), taken);
            let work = Work::Create { built: own.is_some(), within: kind.within.clone() };
            all.push(one("create", false, fields, true, work));
        }
    }
    all
}

/// Everything that the service of this program does for its JSON addresses.
fn operations(app: &Checked) -> Vec<Operation> {
    if app.rows.is_some() {
        return of_kinds(app);
    }
    let (Some(gate), Some(_)) = (&app.gate, &app.web) else {
        return Vec::new();
    };
    let ty = |ty: &Type| Ty::of(ty, &mut BTreeMap::new());
    let named = |ty: &Ty| match ty {
        Ty::Named(_, _, name, _) => form::text_of(name),
        _ => String::new(),
    };
    let Some(rule) = exported(app, &app.entry, "main") else {
        return Vec::new();
    };
    let own = ty(&rule.arguments[usize::from(!gate.unary)].type_);
    let record = named(&own);
    let one = |name: &str, own: bool, fields, whole, work| Operation {
        name: format!("{record}.{name}"),
        keys: own
            .then(|| ("key".to_owned(), key(&record)))
            .into_iter()
            .collect(),
        fields,
        whole,
        work,
    };
    // The main record of a service with documents does not change after its creation.
    if gate.documents {
        return Vec::new();
    }
    let mut all = vec![one(
        "change",
        true,
        fields(app, &own).into_iter().collect(),
        false,
        Work::Change,
    )];
    if gate.owned.is_some() {
        all.push(one(
            "create",
            false,
            fields(app, &own).into_iter().collect(),
            true,
            Work::Create { built: false, within: None },
        ));
    }
    if gate.policy.publish.is_some() {
        all.push(one("publish", true, vec![], true, Work::Publish));
    }
    for (_, family) in record_families(app) {
        for (name, own) in family["operations"].as_object().into_iter().flatten() {
            let function = own["operation"].as_str().unwrap_or_default();
            let Some((module, function)) = function.split_once('.') else {
                continue;
            };
            let Some(function) = exported(app, module, function) else {
                continue;
            };
            let Some(item) = function.return_type.result_ok_type() else {
                continue;
            };
            let item = named(&ty(&item));
            let input = function.arguments.last().map(|arg| ty(&arg.type_));
            let parent = [(record.clone(), key(&record))];
            let own = (name != "create").then(|| ("key".to_owned(), key(&item)));
            all.push(Operation {
                name: format!("{item}.{name}"),
                keys: parent.into_iter().chain(own).collect(),
                fields: input
                    .map(|input| fields(app, &input).into_iter().collect())
                    .unwrap_or_default(),
                whole: true,
                work: Work::Child(name.clone()),
            });
        }
    }
    all
}

/// Whether a field of an operation takes this one of an act. A String of an act always has a
/// word in it, so one that may stay empty comes as a Result and means the empty text.
fn takes(own: &(String, Ty), given: &(String, Ty)) -> bool {
    let text = |ty: &Ty| matches!(ty, Ty::Named(_, module, name, _) if module == PRELUDE_MODULE_NAME && name == "String");
    let empty = matches!(&given.1, Ty::Named(_, module, name, args)
        if module == PRELUDE_MODULE_NAME && name == "Result" && args.first().is_some_and(text));
    own == given || own.0 == given.0 && text(&own.1) && empty
}

/// An act beside the operations of the service.
struct Doing<'a> {
    act: &'a str,
    types: &'a [(String, Ty)],
    command: String,
    /// Whether this is a service with documents.
    documents: bool,
    /// Whether the kinds of record of the service are rows of the database.
    rows: bool,
}

impl Doing<'_> {
    fn has(&self, field: &(String, Ty)) -> bool {
        self.types.iter().any(|own| takes(field, own))
    }

    /// What keeps this act from being the operation.
    fn apart(&self, own: &Operation) -> Option<String> {
        let act = self.act;
        if let Some((name, ty)) = own.keys.iter().find(|key| !self.has(key)) {
            let ty = spelled(ty);
            let import = ty.split('.').next().unwrap_or_default();
            return Some(format!(
                "{} needs the field {name} {ty} in {act}, which says the record. Import aiv/store/{import} for its type.",
                own.name
            ));
        }
        let extra = self.types.iter().find(|field| {
            !own.keys.contains(field) && !own.fields.iter().any(|one| takes(one, field))
        });
        if let Some((name, ty)) = extra {
            let same = own.fields.iter().find(|(own, _)| own == name);
            let all: Vec<_> = own
                .fields
                .iter()
                .map(|(name, ty)| format!("{name} {}", spelled(ty)))
                .collect();
            return Some(match same {
                Some((_, wanted)) => format!(
                    "{name} of {act} is of type {}, and {} takes it as {}.",
                    spelled(ty),
                    own.name,
                    spelled(wanted)
                ),
                None if all.is_empty() => format!(
                    "{} takes no other field, and {act} has {name}. It would be lost.",
                    own.name
                ),
                None => format!(
                    "{} has no field {name}, so {name} of {act} would be lost. It has {}.",
                    own.name,
                    all.join(", ")
                ),
            });
        }
        let missing = own.fields.iter().find(|field| !self.has(field));
        match missing {
            Some((name, ty)) if own.whole => Some(format!(
                "{} needs every field, and {act} has no {name}. Add {name} {}.",
                own.name,
                spelled(ty)
            )),
            Some(_) if !own.fields.iter().any(|field| self.has(field)) => Some(format!(
                "{act} changes no field. {} takes at least one of the record.",
                own.name
            )),
            _ => None,
        }
    }

    fn fits(&self, offers: &[Operation], does: Option<&str>) -> Result<(), String> {
        let Some(does) = does else { return Ok(()) };
        let act = self.act;
        let Some(own) = offers.iter().find(|own| own.name == does) else {
            let all = offers.iter().filter(|own| !own.unread());
            let all: Vec<_> = all.map(|own| own.name.as_str()).collect();
            return Err(match all.is_empty() {
                true if self.documents => format!(
                    "{act}.does · A service with documents changes nothing through a page yet, so nothing can do {does}. Its addresses in JSON can."
                ),
                true => format!(
                    "{act}.does · This program has no service, so nothing can do {does}. A service has forms in contracts/access/ and contracts/web/."
                ),
                false => {
                    // People create the record of a service without others, if its form says so.
                    let own = does.strip_suffix("create");
                    let own = own.is_some_and(|own| all.iter().all(|one| one.starts_with(own)));
                    let more = if self.rows && does.ends_with(".create") {
                        " People create a record if its form in contracts/web/ has owned, or if within.field in contracts/access/ says in which other one it lies."
                    } else if own {
                        " Let each person create some with owned in the form of contracts/web, as aivk form web/tasks list=true owned=100."
                    } else {
                        ""
                    };
                    format!(
                        "{act}.does · The service does no {does}. It does {}.{more}",
                        all.join(", ")
                    )
                }
            });
        };
        if own.unread() {
            return Err(format!(
                "{act}.does · A form carries the version of the record that the person saw, and no view can read a {} yet. So only the address of the service in JSON can do {does}. Take {act} out.",
                own.record()
            ));
        }
        self.apart(own)
            .map_or(Ok(()), |why| Err(format!("{act}.does · {why}")))
    }

    /// The operations that this act could be, for whoever left the row out.
    fn proposed(&self, offers: &[Operation]) -> String {
        let fit: Vec<_> = offers
            .iter()
            .filter(|own| !own.unread() && self.apart(own).is_none())
            .map(|own| own.name.as_str())
            .collect();
        match &fit[..] {
            [] if offers.is_empty() => "This program has no service that could do it.".to_owned(),
            [] => {
                let all = offers.iter().filter(|own| !own.unread());
                let all: Vec<_> = all.map(|own| own.name.as_str()).collect();
                format!(
                    "The service does {}, and the fields of {} fit none of them.",
                    all.join(", "),
                    self.act
                )
            }
            [first, ..] => format!(
                "Its fields fit {}: {}={first}.",
                fit.join(" and "),
                self.command
            ),
        }
    }
}

/// A type as an author writes it, with the module of a store in front.
fn spelled(ty: &Ty) -> String {
    let Ty::Named(_, module, name, args) = ty else {
        return "value".into();
    };
    let args: Vec<_> = args.iter().map(spelled).collect();
    let store = module.strip_prefix(pages::STORE).or_else(|| module.strip_prefix(pages::KEYS));
    let own = match store {
        Some(store) => format!("{store}.{name}"),
        None => name.clone(),
    };
    if args.is_empty() {
        own
    } else {
        format!("{own}({})", args.join(", "))
    }
}

/// The two functions with what a person reads after an act. Each gets the act first. What one
/// of them says has to agree with what the contract lets the act do.
fn answers(
    app: &Checked,
    spec: &Contract,
    doing: &Doing,
    offers: &[Operation],
    does: bool,
    fields: &mut BTreeMap<(String, u32), Option<String>>,
) -> Result<(), Diagnostic> {
    let act = doing.act;
    let file = form::ACTS.place(&spec.module, form::file::AIVF);
    for said in pages::said(app, &spec.done, act) {
        let why = match (said.name.as_str(), does) {
            ("done", false) => format!(
                "{} says that {act} changed something, and nothing says what it does. {} If {act} changes nothing, write html.go(...) without words.",
                spec.done,
                doing.proposed(offers)
            ),
            ("go", true) => format!(
                "{act} does something in the service, so say what happened: html.done(..., \"...\") in place of html.go."
            ),
            _ => continue,
        };
        return Err(Diagnostic::at("H012", &said.module, said.at, why));
    }
    let Some(refused) = &spec.refused else {
        return match does {
            true => Err(Diagnostic::project(
                "H006",
                format!(
                    "{file} · refused · The service can refuse {act}, and nothing says what a person reads then. Name a function (act, why, page) -> html.Refusal, as aivk form acts/{} refused=site.refused.",
                    spec.module
                ),
            )),
            false => Ok(()),
        };
    };
    for said in pages::said(app, refused, act) {
        let Some(field) = said.first.filter(|_| said.name == "wrong") else {
            continue;
        };
        // A row for a reason of the rule takes several acts. The words go to the field in the form
        // of the one that has it, and to the start of the form of another one.
        let place = (said.module.clone(), said.at);
        if doing.types.iter().any(|(name, _)| *name == field) {
            fields.insert(place, None);
        } else {
            let all: Vec<_> = doing.types.iter().map(|(name, _)| name.as_str()).collect();
            let why = format!(
                "{act} has no field {field}, so its form has no control for these words. It has {}. For words about the whole form write html.refused(\"...\").",
                all.join(", ")
            );
            fields.entry(place).or_insert(Some(why));
        }
    }
    Ok(())
}

/// A function with what a person reads: what it gets, what it gives and whether it may read.
struct Answer {
    field: &'static str,
    takes: &'static [&'static str],
    gives: &'static str,
    reads: bool,
    /// How an author writes it, after its name.
    shape: &'static str,
    why: &'static str,
}

const DONE: Answer = Answer {
    field: "done",
    takes: &[ACT, "String", pages::PAGE],
    gives: "Done",
    reads: true,
    shape: "act key page = case act with a row for each act",
    why: "says where a person goes after an act, so it takes an Act, the key of the record as a String and the page with the form, gives an html.Done and changes nothing",
};
const REFUSED: Answer = Answer {
    field: "refused",
    takes: &[ACT, "Result", pages::PAGE],
    gives: "Refusal",
    reads: true,
    shape: "act why page = case act",
    why: "has the words for an act that the service refuses, so it takes an Act, the text of the Reject of the rule as a Result(String, Nil) and the page with the form, gives an html.Refusal and changes nothing",
};
const SAY: Answer = Answer {
    field: "say",
    takes: &["Trouble", pages::PAGE],
    gives: "String",
    reads: false,
    shape: "trouble page = case trouble with a row for each of them",
    why: "has the words for what goes wrong in a form, so it takes a Trouble and the page with the form, gives a String and has no effects",
};

impl Answer {
    /// The function that the contract names, or how it has to look. `page` is the module of the
    /// type Page.
    fn check(&self, app: &Checked, spec: &Contract, page: &str, value: &str) -> Result<(), Diagnostic> {
        let (module, name) = value.split_once('.').expect("a judged name");
        let own = exported(app, module, name).ok_or_else(|| {
            let file = form::ACTS.place(&spec.module, form::file::AIVF);
            let why = format!("{file} · {} · {module} exports no {name}.", self.field);
            Diagnostic::project("H006", why).unapproved(&["modules", module, "exports", name])
        })?;
        // A function that does not use a value says nothing about its type.
        let open = |ty: &std::sync::Arc<Type>| matches!(&*aiv_core::type_::collapse_links(ty.clone()), Type::Var { .. });
        let is = |ty: &std::sync::Arc<Type>, wanted: &str| match wanted {
            _ if open(ty) => true,
            "String" => ty.is_string(),
            "Result" => ty.result_types().is_some_and(|(ok, error)| {
                (ok.is_string() || open(&ok)) && (error.is_nil() || open(&error))
            }),
            ACT => named(ty, &spec.module, ACT),
            pages::PAGE => named(ty, page, pages::PAGE),
            name => named(ty, html::MODULE, name),
        };
        let allowed = |effect: &String| self.reads && (effect.starts_with("Read<") || effect == "Clock");
        let fits = own.arguments.len() == self.takes.len()
            && own.arguments.iter().zip(self.takes).all(|(arg, wanted)| is(&arg.type_, wanted))
            && is(&own.return_type, self.gives)
            && app.effects.get(value).is_some_and(|row| row.iter().all(allowed));
        if fits {
            return Ok(());
        }
        let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
        let why = format!("{value} {}, as {name} {}.", self.why, self.shape);
        Err(Diagnostic::at("H006", module, at, why))
    }

    /// Each act has its own words, and so has each fault. A row that takes the others without a
    /// name would also take one that comes later, and nobody would have thought of it.
    fn rows(&self, app: &Checked, value: &str, ty: (&str, &str), all: &[&str]) -> Result<(), Diagnostic> {
        struct Rows<'a> {
            ty: (&'a str, &'a str),
            all: &'a [&'a str],
            looks: bool,
            found: Option<(u32, Vec<&'a str>)>,
        }
        fn takes(pattern: &TypedPattern) -> bool {
            match pattern {
                Pattern::Assign { pattern, .. } => takes(pattern),
                pattern => pattern.always_matches(),
            }
        }
        fn whole(pattern: &TypedPattern) -> Option<&str> {
            match pattern {
                Pattern::Assign { pattern, .. } => whole(pattern),
                Pattern::Constructor { name, arguments, .. } => {
                    arguments.iter().all(|arg| arg.value.always_matches()).then_some(name)
                }
                _ => None,
            }
        }
        impl<'ast> Visit<'ast> for Rows<'_> {
            fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
                if let TypedExpr::Case { subjects, clauses, .. } = expr
                    && let Some(at) = subjects.iter().position(|one| named(&one.type_(), self.ty.0, self.ty.1))
                {
                    self.looks = true;
                    let mut open = self.all.to_vec();
                    for clause in clauses {
                        for row in std::iter::once(&clause.pattern).chain(&clause.alternative_patterns) {
                            if takes(&row[at]) && !open.is_empty() {
                                self.found.get_or_insert((row[at].location().start, open.clone()));
                            }
                            let others = row.iter().enumerate().all(|(own, one)| own == at || takes(one));
                            if let Some(name) = whole(&row[at]).filter(|_| others && clause.guard.is_none()) {
                                open.retain(|one| *one != name);
                            }
                        }
                    }
                }
                visit::visit_typed_expr(self, expr);
            }
        }
        let list = |names: &[&str]| match names {
            [one] => (*one).to_owned(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
            [] => String::new(),
        };
        let mut rows = Rows { ty, all, looks: false, found: None };
        let (mut next, mut seen) = (vec![value.to_owned()], BTreeSet::new());
        while let Some(key) = next.pop() {
            let Some(own) = function(app, &key).filter(|_| seen.insert(key.clone())) else {
                continue;
            };
            rows.visit_typed_function(own);
            if let Some((at, names)) = &rows.found {
                let (module, _) = key.split_once('.').expect("a function of the source");
                let why = format!(
                    "This row also takes {}, so nobody has said what a person reads then. Write a row for each {} in its place.",
                    list(names),
                    if self.field == "say" { "of them" } else { "act" }
                );
                return Err(Diagnostic::at("H012", module, *at, why));
            }
            next.extend(describe::uses(own));
        }
        if rows.looks || all.len() < 2 {
            return Ok(());
        }
        let (module, name) = value.split_once('.').expect("a judged name");
        let own = function(app, value).and_then(|own| own.name.as_ref());
        let why = format!(
            "{value} says the same for {}. Write {name} {}.",
            list(all),
            self.shape
        );
        Err(Diagnostic::at("H012", module, own.map_or(0, |(span, _)| span.start), why))
    }
}

const TROUBLES: [&str; 7] = ["Empty", "NoNumber", "NoDay", "NoChoice", "Stale", "SentBefore", "Unknown"];

/// The functions of the module `aiv@pages` for the acts of a program, and none for one that
/// has no acts.
pub(crate) fn source(acts: Option<&Acts>) -> String {
    let mut out = String::new();
    let all = acts.map_or(&[][..], |acts| &acts.all);
    for act in all {
        let field = |(at, (name, kind)): (usize, &(String, Kind))| {
            format!("{{{},{},{}}}", binary(name), at + 2, kind.term())
        };
        let fields: Vec<_> = act.fields.iter().enumerate().map(field).collect();
        writeln!(
            out,
            "act('{}') -> {{{},[{}]}};",
            to_snake_case(&act.name),
            binary(&word(&act.name)),
            fields.join(",")
        )
        .unwrap();
    }
    out += "act(_) -> error(undeclared).\n";
    for act in all {
        let (name, tag) = (binary(&word(&act.name)), to_snake_case(&act.name));
        writeln!(out, "acts({name}) -> '{tag}';").unwrap();
    }
    out += "acts(_) -> none.\n";
    match acts.and_then(|acts| acts.say.split_once('.')) {
        Some((module, name)) => writeln!(
            out,
            "say(Why, Page) -> '{}':'{}'(Why, Page).",
            crate::backend::beam_name(module),
            escape_erlang_existing_name(name)
        )
        .unwrap(),
        None => out += "say(_, _) -> <<>>.\n",
    }
    out
}

/// The functions of the program that the host of the pages calls for an act.
#[cfg(feature = "server")]
pub(crate) fn host(app: &Checked) -> String {
    let all = app.acts.iter().flat_map(|acts| &acts.all);
    let mut out: String = all
        .map(|act| format!("own_act('{}') -> {{{},{}}};\n", to_snake_case(&act.name), binary(&word(&act.name)), act.host))
        .collect();
    out += "own_act(_) -> error(undeclared).\n";
    let called = |name: &str| {
        let (module, name) = name.split_once('.').expect("a judged name");
        let name = escape_erlang_existing_name(name);
        format!("'{}':'{name}'", crate::backend::beam_name(module))
    };
    let own = app.acts.as_ref();
    out += &match own {
        Some(acts) => format!("own_done(Act, Key, Page) -> {}(Act, Key, Page).\n", called(&acts.done)),
        None => "own_done(_, _, _) -> error(undeclared).\n".into(),
    };
    out += &match own.and_then(|acts| acts.refused.as_ref()) {
        Some(name) => format!("own_refused(Act, Why, Page) -> {}(Act, Why, Page).\n", called(name)),
        None => "own_refused(_, _, _) -> error(undeclared).\n".into(),
    };
    out
}

/// The pages that a person can reach after an act. The words about it stand there once, so
/// nobody else may get such a page.
#[cfg(feature = "server")]
pub(crate) fn goals(app: &Checked) -> BTreeSet<String> {
    struct Pages<'a>(&'a str, BTreeSet<String>);
    impl<'ast> Visit<'ast> for Pages<'_> {
        fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
            if is_constructor(expr)
                && let Some((module, name, ty)) = constructor(expr)
                && module == self.0
                && ty == pages::PAGE
            {
                self.1.insert(name);
            }
            visit::visit_typed_expr(self, expr);
        }
    }
    let (Some(acts), Some(site)) = (&app.acts, &app.pages) else {
        return BTreeSet::new();
    };
    let mut found = Pages(&site.module, BTreeSet::new());
    let (mut next, mut seen) = (vec![acts.done.clone()], BTreeSet::new());
    while let Some(name) = next.pop() {
        if let Some(own) = function(app, &name).filter(|_| seen.insert(name.clone())) {
            found.visit_typed_function(own);
            next.extend(describe::uses(own));
        }
    }
    found.1
}

/// A form of the source: what it asks, its function, and each field with whether somebody
/// still has to give its value.
struct Form<'a> {
    module: &'a str,
    at: u32,
    /// The module and the name of the constructor, and the name of its type.
    asks: (String, String, String),
    function: String,
    fields: Vec<(String, bool)>,
}

/// Every form of a module, and every name of a field that a refusal writes.
struct Found<'a> {
    module: &'a str,
    /// Where the names were given whose value is still missing.
    blank: BTreeSet<u32>,
    forms: Vec<Form<'a>>,
    refused: Vec<(u32, Option<String>)>,
    /// The acts that stand in a button.
    buttons: Vec<(u32, String)>,
    /// Where a case names the act that a page answers.
    answered: BTreeSet<u32>,
    /// The first form of a session.
    session: Option<(u32, &'static str)>,
}

/// The call that this name of the Kit makes, with its arguments.
fn call<'a>(expr: &'a TypedExpr, module: &str, name: &str) -> Option<Vec<&'a TypedExpr>> {
    match expr {
        TypedExpr::Call { fun, arguments, .. } => {
            let own = function_name(fun)?;
            let own = own.strip_prefix(module)?.strip_prefix('.')?;
            (name.is_empty() || own == name)
                .then(|| arguments.iter().map(|arg| &arg.value).collect())
        }
        _ => None,
    }
}

/// The module, the name and the type of the constructor of this value.
fn constructor(expr: &TypedExpr) -> Option<(String, String, String)> {
    let expr = match expr {
        TypedExpr::Call { fun, .. } if is_constructor(fun) => fun,
        expr if is_constructor(expr) => expr,
        _ => return None,
    };
    let ty = expr.type_();
    let ty = ty.return_type().unwrap_or(ty);
    let (module, ty) = ty.named_type_name()?;
    let name = match expr {
        TypedExpr::ModuleSelect { label, .. } => label.to_string(),
        TypedExpr::Var { constructor, .. } => match &constructor.variant {
            ValueConstructorVariant::Record { name, .. } => name.to_string(),
            _ => return None,
        },
        _ => return None,
    };
    Some((module.to_string(), name, ty.to_string()))
}

impl Found<'_> {
    fn missing(&self, value: &TypedExpr) -> bool {
        call(value, forms::MODULE, forms::BLANK).is_some()
            || matches!(value, TypedExpr::Var { constructor, .. }
                if matches!(&constructor.variant, ValueConstructorVariant::LocalVariable { location, .. }
                    if self.blank.contains(&location.start)))
    }

    /// The fields that the function gets, what the form asks, and the name of the function.
    #[allow(clippy::type_complexity)]
    fn form(
        &self,
        asks: &TypedExpr,
        function: &TypedExpr,
    ) -> Option<(Vec<(String, bool)>, (String, String, String), String)> {
        let asks = match (call(asks, pages::MODULE, ""), call(asks, forms::MODULE, forms::LOCAL)) {
            (Some(own), _) => own[0],
            (_, Some(own)) => own[1],
            _ => asks,
        };
        let own = constructor(asks)?;
        let values: Vec<_> = match asks {
            TypedExpr::Call { arguments, .. } => arguments
                .iter()
                .map(|arg| self.missing(&arg.value))
                .collect(),
            _ => vec![],
        };
        let (name, given) = match function {
            TypedExpr::Call { fun, arguments, .. } => {
                let all: Vec<_> = arguments.iter().map(|arg| &arg.value).collect();
                (function_name(fun)?, all)
            }
            function => (function_name(function)?, vec![]),
        };
        let field = |value: &&TypedExpr| match call(value, forms::MODULE, "")?.first() {
            Some(TypedExpr::String { value, .. }) => Some(value.to_string()),
            _ => None,
        };
        let fields = given.iter().map_while(field).zip(values).collect();
        Some((fields, own, name))
    }
}

impl<'ast> Visit<'ast> for Found<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let Some(given) = call(expr, html::MODULE, "form").or_else(|| call(expr, html::MODULE, "local_form"))
            && let [asks, function] = given[..]
            && let Some((fields, asks, function)) = self.form(asks, function)
        {
            self.forms.push(Form {
                module: self.module,
                at: expr.location().start,
                asks,
                function,
                fields,
            });
        }
        if let Some(given) = call(expr, html::MODULE, "after_refused") {
            self.answered.extend(given.get(1).map(|act| act.location().start));
        }
        // What the compiler makes of an act for a button, also for a function around one.
        if let Some(act) = call(expr, pages::MODULE, "asked")
            && named(&expr.type_(), html::MODULE, "Asked")
            && !self.answered.contains(&expr.location().start)
            && let Some((_, name, _)) = constructor(act[0])
        {
            self.buttons.push((expr.location().start, name));
        }
        for name in ["sign_in", "sign_out"] {
            if call(expr, html::MODULE, name).is_some() {
                self.session.get_or_insert((expr.location().start, name));
            }
        }
        if let Some(given) = call(expr, html::MODULE, "wrong")
            && let Some(field) = given.first()
        {
            let name = match field {
                TypedExpr::String { value, .. } => Some(value.to_string()),
                _ => None,
            };
            self.refused.push((field.location().start, name));
        }
        visit::visit_typed_expr(self, expr);
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        if let Pattern::Variable { location, .. } = &assignment.pattern
            && call(&assignment.value, forms::MODULE, forms::BLANK).is_some()
        {
            self.blank.insert(location.start);
        }
        visit::visit_typed_assignment(self, assignment);
    }
}

/// A form that stays in the browser: its place in the source, its name, and its fields as the
/// function `kept` of packages/core/pages.erl has them.
struct Local {
    place: String,
    name: String,
    fields: Vec<(String, Kind)>,
}

/// Every local form of the program. Its value has a type of the program with fields that a control
/// can fill, and it is no act and no page, which would have an address.
fn locals(app: &Checked) -> Result<Vec<Local>, Diagnostic> {
    struct Calls(Vec<(String, TypedExpr)>);
    impl<'ast> Visit<'ast> for Calls {
        fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
            if let Some(given) = call(expr, forms::MODULE, forms::LOCAL)
                && let [TypedExpr::String { value: place, .. }, value] = given[..]
            {
                self.0.push((place.to_string(), value.clone()));
            }
            visit::visit_typed_expr(self, expr);
        }
    }
    let mut all = Vec::new();
    for (name, ast) in &app.modules {
        let mut found = Calls(Vec::new());
        found.visit_typed_module(ast);
        for (place, value) in found.0 {
            let refuse = |why: String| Err(Diagnostic::at("H012", name, value.location().start, why));
            let Some((module, own, ty)) = constructor(&value) else {
                return refuse("html.local_form needs its value written out here, as in html.local_form(Slip(name: _, email: _), filling).".into());
            };
            let asks = app.acts.as_ref().is_some_and(|acts| acts.module == module && ty == ACT);
            if asks || app.pages.as_ref().is_some_and(|site| site.module == module && ty == pages::PAGE) {
                let what = if asks { "an act, and the service answers it" } else { "a page, and it has an address" };
                return refuse(format!("{own} is {what}. A local form stays in the browser. Write html.form for {own}, or give the local form a type of its own, as Slip(name String)."));
            }
            let declared = app.modules.get(&module).and_then(|ast| declared(ast, &ty));
            let one = declared.and_then(|own_type| own_type.constructors.iter().find(|one| one.name == own));
            let Some(one) = one.filter(|one| !one.arguments.is_empty()) else {
                return refuse(format!("{own} has no field, so nobody could fill in this form. Give it one, as in {own}(name String)."));
            };
            let mut fields = Vec::new();
            for field in &one.arguments {
                // The pass that reads the form has refused a field without a name.
                let Some((_, label)) = &field.label else { continue };
                let Some(kind) = Kind::of(&field.type_, &app.modules) else {
                    return refuse(format!("The field {label} of {own} has a type that no control gives. {CARRIED}"));
                };
                fields.push((label.to_string(), kind));
            }
            all.push(Local { place, name: word(&own), fields });
        }
    }
    Ok(all)
}

/// The function `kept` of the module `aiv@pages`.
pub(crate) fn kept(app: &Checked) -> Result<String, Diagnostic> {
    let mut out = String::new();
    for Local { place, name, fields } in locals(app)? {
        let field = |(at, (name, kind)): (usize, &(String, Kind))| {
            format!("{{{},{},{}}}", binary(name), at + 2, kind.term())
        };
        let fields: Vec<_> = fields.iter().enumerate().map(field).collect();
        writeln!(out, "kept({}) -> {{{},[{}]}};", binary(&place), binary(&name), fields.join(",")).unwrap();
    }
    Ok(out + "kept(_) -> error(undeclared).\n")
}

/// Whether a function uses the value that was given to this name.
fn uses(body: &[Statement<std::sync::Arc<Type>, TypedExpr>], at: u32) -> bool {
    struct Uses(u32, bool);
    impl<'ast> Visit<'ast> for Uses {
        fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
            if let TypedExpr::Var { constructor, .. } = expr
                && let ValueConstructorVariant::LocalVariable { location, .. } =
                    &constructor.variant
            {
                self.1 |= location.start == self.0;
            }
            visit::visit_typed_expr(self, expr);
        }
    }
    let mut found = Uses(at, false);
    body.iter()
        .for_each(|statement| found.visit_typed_statement(statement));
    found.1
}

/// Each form with its function. The types say that a control fits its field. Here is what
/// only both sides together show.
pub(crate) fn forms(app: &Checked) -> Result<(), Diagnostic> {
    // An act or a page has rules of its own for its fields, and a local form takes neither.
    locals(app)?;
    for (name, ast) in &app.modules {
        let mut found = Found {
            module: name,
            blank: BTreeSet::new(),
            forms: Vec::new(),
            refused: Vec::new(),
            buttons: Vec::new(),
            answered: BTreeSet::new(),
            session: None,
        };
        found.visit_typed_module(ast);
        if let Some((at, form)) = found.session.filter(|_| app.pages.is_some() && !app.service()) {
            let why = format!(
                "html.{form} is a form for the service that keeps the session, and this program has none, so it would lead nowhere. Take it out. A service has forms in contracts/access/ and contracts/web/."
            );
            return Err(Diagnostic::at("H012", name, at, why));
        }
        for form in &found.forms {
            paired(app, form)?;
        }
        let acts = app.acts.iter().flat_map(|acts| &acts.all);
        let idle: Vec<_> = acts
            .filter(|act| act.does.is_none())
            .map(|act| &act.name)
            .collect();
        if let Some((at, act)) = found.buttons.iter().find(|(_, act)| idle.contains(&act)) {
            let why = format!(
                "{act} changes nothing, and nobody types anything into a button. Write a link to the page that it leads to, as html.a(Home, [...])."
            );
            return Err(Diagnostic::at("H012", name, *at, why));
        }
        for (at, field) in &found.refused {
            refusal(app, name, *at, field.as_deref())?;
        }
    }
    unread(app)?;
    nowhere(app)
}

/// A form of a record carries the version that the person saw. A page whose view reads no
/// record cannot know it. A view that reads another record than the one of its form fails when
/// somebody opens the page, because only the data says which one it is.
fn unread(app: &Checked) -> Result<(), Diagnostic> {
    let (Some(acts), Some(site)) = (&app.acts, &app.pages) else {
        return Ok(());
    };
    let changing = |page: &pages::Page| {
        let mut all = acts.all.iter().filter(|act| page.asks.contains(&act.name));
        all.find_map(|act| Some((act.name.clone(), act.changes.clone()?)))
    };
    let mut without = site.pages.iter().filter(|page| !page.reads());
    let Some((page, (act, (field, kind)))) = without.find_map(|page| Some((page, changing(page)?))) else {
        return Ok(());
    };
    let (module, _) = site.view.split_once('.').expect("a judged name");
    let at = function(app, &site.view).and_then(|own| own.name.as_ref());
    let at = at.map_or(0, |(span, _)| span.start);
    let why = format!(
        "The page {} offers {act}, which changes a {kind}, and {} reads none for it. The form has to know which version the person saw. Read the record with {kind}.get(key) or {kind}.list(after), and take {field} from it, as in {act}({field}: found.key, ...).",
        page.name, site.view
    );
    Err(Diagnostic::at("H012", module, at, why))
}

fn paired(app: &Checked, form: &Form) -> Result<(), Diagnostic> {
    let refuse = |why: String| Err(Diagnostic::at("H012", form.module, form.at, why));
    let (module, asks, ty) = &form.asks;
    let Some(own) = function(app, &form.function) else {
        return refuse(format!(
            "html.form needs an equation of the program that gives its parts. Write one for the fields of {asks} and name it here."
        ));
    };
    let (place, short) = form.function.split_once('.').expect("a judged name");
    let site = app.pages.as_ref();
    let page = site.filter(|site| ty == pages::PAGE && *module == site.module);
    let page = page.and_then(|site| site.pages.iter().find(|page| page.name == *asks));
    // A person who names the record would change one whose version nobody has shown them.
    let act = app.acts.iter().filter(|acts| ty == ACT && *module == acts.module);
    let changes = act.flat_map(|acts| &acts.all).find(|act| act.name == *asks);
    let changes = changes.and_then(|act| act.changes.as_ref());
    for (i, (field, missing)) in form.fields.iter().enumerate() {
        let argument = &own.arguments[i];
        let given = argument.get_variable_name();
        let at = argument.location.start;
        let used = given.is_some() && uses(&own.body, at);
        if let Some((key, kind)) = changes
            && key == field
            && (used || *missing)
        {
            return refuse(format!(
                "{field} says which {kind} {asks} changes, so nobody can fill it in. Give each {kind} a form or a button of its own, as in {asks}({field}: found.key, ...), and write _ for {field} in {short}."
            ));
        }
        if given.is_some() && !used {
            let why = format!(
                "{short} gets {field} and makes no control of it. Write _ in its place if it stays as it is, or a control such as ui.input({field}, \"...\", [])."
            );
            return Err(Diagnostic::at("H012", place, at, why));
        }
        if given.is_none() && *missing {
            return refuse(format!(
                "Nothing gives {field} a value. Write one in {asks}(...), or name {field} in {short} and give it a control."
            ));
        }
        if let Some(page) = page {
            if page.in_path(field) && (given.is_some() || *missing) {
                return refuse(format!(
                    "{field} stands in the path of {asks}, and no browser writes there what somebody typed. Give {field} its value here and write _ for it in {short}. To go to a page that somebody names, ask an act."
                ));
            }
            if given.is_some() && page.kind(field) == Some(&Kind::Optional(Box::new(Kind::Text))) {
                return refuse(format!(
                    "{field} of {asks} is a Result(String, Nil), and an empty search sends an empty text and no missing one. Make {field} a String, which can be empty in the state of a page."
                ));
            }
        }
    }
    Ok(())
}

/// The field that a refusal names. Its words would stand at no control if it were none.
fn refusal(app: &Checked, module: &str, at: u32, field: Option<&str>) -> Result<(), Diagnostic> {
    let all = app.acts.iter().flat_map(|acts| &acts.all);
    let all: BTreeSet<_> = all
        .flat_map(|act| &act.fields)
        .map(|(name, _)| name.as_str())
        .collect();
    let why = match field {
        Some(field) if all.contains(field) => return Ok(()),
        Some(field) => format!(
            "No act has a field {field}. The acts have {}. For words about the whole form write html.refused(\"...\").",
            all.into_iter().collect::<Vec<_>>().join(", ")
        ),
        None => "html.wrong needs the name of a field in quotes, as in html.wrong(\"title\", \"This title is taken.\"). Choose between two with case.".to_owned(),
    };
    Err(Diagnostic::at("H012", module, at, why))
}

/// A form goes back to the address that shows it. These pages stand at the address of another
/// page or of none, so nobody would get what somebody sends from there.
fn nowhere(app: &Checked) -> Result<(), Diagnostic> {
    let Some((site, acts)) = app.pages.as_ref().zip(app.acts.as_ref()) else {
        return Ok(());
    };
    for (start, when) in site.others() {
        let (mut next, mut seen) = (vec![start.to_owned()], BTreeSet::new());
        while let Some(name) = next.pop() {
            let Some(own) = function(app, &name).filter(|_| seen.insert(name.clone())) else {
                continue;
            };
            if let Some(act) = built(&own.body, &acts.module).into_iter().next() {
                let (module, _) = name.split_once('.').expect("a judged name");
                let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
                let why = format!(
                    "{start} is what a person sees {when}, and {name} asks {act} there. A form goes back to the address of its page, so nobody would get it. Take it out, or link to the page that has it."
                );
                return Err(Diagnostic::at("H012", module, at, Message::from(why)));
            }
            next.extend(describe::uses(own));
        }
    }
    Ok(())
}

/// The acts that these statements build. A view builds one only to offer it.
pub(crate) fn built(
    body: &[Statement<std::sync::Arc<Type>, TypedExpr>],
    module: &str,
) -> BTreeSet<String> {
    struct Built<'a>(&'a str, BTreeSet<String>);
    impl<'ast> Visit<'ast> for Built<'_> {
        fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
            self.1.extend(offered(expr, self.0));
            visit::visit_typed_expr(self, expr);
        }
    }
    let mut found = Built(module, BTreeSet::new());
    body.iter()
        .for_each(|statement| found.visit_typed_statement(statement));
    found.1
}

/// The act that this expression builds.
pub(crate) fn offered(expr: &TypedExpr, module: &str) -> Option<String> {
    is_constructor(expr).then_some(())?;
    let (own, name, ty) = constructor(expr)?;
    (own == module && ty == ACT).then_some(name)
}

/// What each page offers, for whoever reads the program: the acts that every page has once,
/// and then those of each page.
pub(crate) fn shown(acts: &Acts, site: &Site) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let every = |act: &&Act| {
        site.pages.len() > 1 && site.pages.iter().all(|page| page.asks.contains(&act.name))
    };
    let shared: BTreeSet<_> = acts
        .all
        .iter()
        .filter(every)
        .map(|act| act.name.clone())
        .collect();
    let own = site.pages.iter().map(|page| {
        let own = page.asks.iter().filter(|act| !shared.contains(*act));
        (page.name.clone(), own.cloned().collect())
    });
    let own = own.collect();
    (shared.into_iter().collect(), own)
}
