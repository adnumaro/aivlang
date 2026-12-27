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
    done: String,
    #[cfg(feature = "server")]
    refused: Option<String>,
    say: String,
    pub(crate) all: Vec<Act>,
}

impl Acts {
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

/// The contract and the type `Act` together, or everything that keeps them apart.
pub(crate) fn check(app: &Checked, spec: &Contract) -> Result<Acts, Diagnostic> {
    let file = form::ACTS.place(&spec.module, form::file::AIVF);
    let refuse = |why: String| Diagnostic::project("H006", format!("{file} · {why}"));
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
    let mut all = Vec::new();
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
        };
        doing.fits(&offers, does.as_deref()).map_err(&refuse)?;
        answers(app, spec, &doing, &offers, does.is_some())?;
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
    let (module, name) = spec.say.split_once('.').expect("a judged name");
    let say = exported(app, module, name).ok_or_else(|| {
        refuse(format!("say · {module} exports no {name}."))
            .unapproved(&["modules", module, "exports", name])
    })?;
    let pure = app.effects.get(&spec.say).is_some_and(BTreeSet::is_empty);
    let takes = matches!(&say.arguments[..], [only] if named(&only.type_, html::MODULE, "Trouble"));
    if !pure || !takes || !say.return_type.is_string() {
        let at = say.name.as_ref().map_or(0, |(span, _)| span.start);
        let why = format!(
            "{} has the words for what goes wrong in a form, so it takes a Trouble, gives a String and has no effects, as {name} trouble = case trouble with a row for each of them.",
            spec.say
        );
        return Err(Diagnostic::at("H006", module, at, why));
    }
    hidden(app)?;
    Ok(Acts {
        module: spec.module.clone(),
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
    Create,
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
        let own = matches!(self.work, Work::Change | Work::Publish);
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
            Work::Create => "create".into(),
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
        format!("{}{record}", pages::STORE),
        "Key".into(),
        vec![],
    )
}

/// Everything that the service of this program does for its JSON addresses.
fn operations(app: &Checked) -> Vec<Operation> {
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
            Work::Create,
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
                    let more = if own {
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
    let own = match module.strip_prefix(pages::STORE) {
        Some(store) => format!("{store}.{name}"),
        None => name.clone(),
    };
    if args.is_empty() {
        own
    } else {
        format!("{own}({})", args.join(", "))
    }
}

/// The two functions with what a person reads after an act. Each has the act first. What one
/// of them says has to agree with what the contract lets the act do.
fn answers(
    app: &Checked,
    spec: &Contract,
    doing: &Doing,
    offers: &[Operation],
    does: bool,
) -> Result<(), Diagnostic> {
    let act = doing.act;
    let file = form::ACTS.place(&spec.module, form::file::AIVF);
    let shaped = |field: &str, value: &str, gives: &str, takes: usize| {
        let (module, name) = value.split_once('.').expect("a judged name");
        let own = exported(app, module, name).ok_or_else(|| {
            Diagnostic::project(
                "H006",
                format!("{file} · {field} · {module} exports no {name}."),
            )
            .unapproved(&["modules", module, "exports", name])
        })?;
        let first = own.arguments.first().is_some_and(|arg| {
            named(&arg.type_, &spec.module, ACT)
                || matches!(
                    &*aiv_core::type_::collapse_links(arg.type_.clone()),
                    Type::Var { .. }
                )
        });
        let reads = app.effects.get(value).is_some_and(|row| {
            row.iter()
                .all(|effect| effect.starts_with("Read<") || effect == "Clock")
        });
        let whole = own.arguments.len() == takes
            && own.arguments.get(1).is_none_or(|arg| {
                arg.type_.is_string()
                    || matches!(
                        &*aiv_core::type_::collapse_links(arg.type_.clone()),
                        Type::Var { .. }
                    )
            });
        if first && reads && whole && named(&own.return_type, html::MODULE, gives) {
            return Ok(());
        }
        let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
        let why = match takes {
            2 => format!(
                "{value} says where a person goes after an act, so it takes an Act and the key of the record as a String, gives an html.Done and changes nothing, as {name} act key = case act with a row for each act."
            ),
            _ => format!(
                "{value} has the words for an act that the service refuses, so it takes an Act, gives an html.Refusal and changes nothing, as {name} act = case act."
            ),
        };
        Err(Diagnostic::at("H006", module, at, why))
    };
    shaped("done", &spec.done, "Done", 2)?;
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
                    "{file} · refused · The service can refuse {act}, and nothing says what a person reads then. Name a function act -> html.Refusal, as aivk form acts/{} refused=site.refused.",
                    spec.module
                ),
            )),
            false => Ok(()),
        };
    };
    shaped("refused", refused, "Refusal", 1)?;
    for said in pages::said(app, refused, act) {
        let Some(field) = said.first.filter(|_| said.name == "wrong") else {
            continue;
        };
        if !doing.types.iter().any(|(name, _)| *name == field) {
            let all: Vec<_> = doing.types.iter().map(|(name, _)| name.as_str()).collect();
            let why = format!(
                "{act} has no field {field}, so its form has no control for these words. It has {}. For words about the whole form write html.refused(\"...\").",
                all.join(", ")
            );
            return Err(Diagnostic::at("H012", &said.module, said.at, why));
        }
    }
    Ok(())
}

/// A row for every trouble that nobody named also takes the one where nobody knows what
/// happened. Then a person would read the words for something else.
fn hidden(app: &Checked) -> Result<(), Diagnostic> {
    struct Rows(Option<u32>);
    fn takes(pattern: &TypedPattern) -> bool {
        match pattern {
            Pattern::Assign { pattern, .. } => takes(pattern),
            pattern => pattern.always_matches(),
        }
    }
    impl<'ast> Visit<'ast> for Rows {
        fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
            if let TypedExpr::Case {
                subjects, clauses, ..
            } = expr
                && let Some(at) = subjects
                    .iter()
                    .position(|one| named(&one.type_(), html::MODULE, "Trouble"))
            {
                let rows = clauses.iter().flat_map(|clause| {
                    std::iter::once(&clause.pattern).chain(&clause.alternative_patterns)
                });
                let mut rows = rows.map(|row| &row[at]);
                let unknown = |row: &TypedPattern| matches!(row, Pattern::Constructor { name, .. } if name == "Unknown");
                let first = rows.find(|row| unknown(row) || takes(row));
                if let Some(row) = first.filter(|row| !unknown(row)) {
                    self.0.get_or_insert(row.location().start);
                }
            }
            visit::visit_typed_expr(self, expr);
        }
    }
    for (name, module) in &app.modules {
        let mut rows = Rows(None);
        rows.visit_typed_module(module);
        if let Some(at) = rows.0 {
            let why = "This row also matches Unknown. Add the row Unknown before it, and say what a person does when nobody knows whether it was saved.";
            return Err(Diagnostic::at("T005", name, at, why));
        }
    }
    Ok(())
}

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
            "say(Why) -> '{}':'{}'(Why).",
            crate::backend::beam_name(module),
            escape_erlang_existing_name(name)
        )
        .unwrap(),
        None => out += "say(_) -> <<>>.\n",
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
        Some(acts) => format!("own_done(Act, Key) -> {}(Act, Key).\n", called(&acts.done)),
        None => "own_done(_, _) -> error(undeclared).\n".into(),
    };
    out += &match own.and_then(|acts| acts.refused.as_ref()) {
        Some(name) => format!("own_refused(Act) -> {}(Act).\n", called(name)),
        None => "own_refused(_) -> error(undeclared).\n".into(),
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
        let asks = match call(asks, pages::MODULE, "") {
            Some(own) => own[0],
            None => asks,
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
        if let Some(given) = call(expr, html::MODULE, "form")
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
        // What the compiler makes of an act for a button, also for a function around one.
        if let Some(act) = call(expr, pages::MODULE, "asked")
            && named(&expr.type_(), html::MODULE, "Asked")
            && let Some((_, name, _)) = constructor(act[0])
        {
            self.buttons.push((expr.location().start, name));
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
    for (name, ast) in &app.modules {
        let mut found = Found {
            module: name,
            blank: BTreeSet::new(),
            forms: Vec::new(),
            refused: Vec::new(),
            buttons: Vec::new(),
        };
        found.visit_typed_module(ast);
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
                "{short} gets {field} and makes no control of it. Write _ in its place if it stays as it is, or a control such as html.input({field}, \"...\", [])."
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
