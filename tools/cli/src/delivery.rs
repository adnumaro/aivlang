//! Bind a queued call to its checked program. The program is pure. It builds
//! the request from a committed record and reads the outcome that the host saw.
//! The dispatcher runs both operations in a separate process without credentials.
use aiv_transition::{
    form::text_of,
    show::{Message, Name, Shown},
    shown,
};
use crate::{Diagnostic, operation::InterfaceType as Ty, outbound, project::Checked};
#[cfg(feature = "server")]
use aiv_core::ast::TypedModule;
use aiv_core::type_::PRELUDE_MODULE_NAME;
use aiv_transition::{Delivery, Destination, Exchange, Kind, Template, input_type};
use std::collections::{BTreeMap, BTreeSet};

fn invalid(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("N201", message)
}

// Inspect nominal types, never search the spelling of a generated schema.
pub(crate) fn selector(app: &Checked, expression: &str) -> Option<()> {
    let (field, tag) = expression.split_once('=')?;
    let main = app
        .modules
        .get(&app.entry)?
        .definitions
        .functions
        .iter()
        .find(|f| f.name.as_ref().is_some_and(|(_, name)| name == "main"))?;
    let record_index = usize::from(main.arguments.len() != 1);
    let (module, name, _) = main
        .arguments
        .get(record_index)?
        .type_
        .named_type_information()?;
    let record = app
        .modules
        .get(module.as_str())?
        .definitions
        .custom_types
        .iter()
        .find(|t| t.name == name)?;
    let argument = record
        .constructors
        .first()?
        .arguments
        .iter()
        .find(|a| a.label.as_ref().is_some_and(|(_, key)| key == field))?;
    let (module, name, _) = argument.type_.named_type_information()?;
    let enumeration = app
        .modules
        .get(module.as_str())?
        .definitions
        .custom_types
        .iter()
        .find(|t| t.name == name)?;
    (enumeration
        .constructors
        .iter()
        .all(|c| c.arguments.is_empty())
        && enumeration.constructors.iter().any(|c| c.name == tag))
    .then_some(())
}

fn named<'a>(ty: &'a Ty, module: &str, name: &str) -> Option<&'a [Ty]> {
    match ty {
        Ty::Named(_, m, n, args) if m == module && n == name => Some(args),
        _ => None,
    }
}

fn target<'a>(app: &'a Checked, call: &str) -> Option<(&'a Destination, String, String)> {
    let (name, call) = call.split_once('.')?;
    let destination = app.outbound.get(name)?;
    destination.calls.get(call)?;
    Some((
        destination,
        format!("{}{name}", outbound::PREFIX),
        call.into(),
    ))
}

/// One-based place of the input that carries the ticket.
fn position(template: &Template, key: &str) -> Option<usize> {
    template
        .inputs
        .iter()
        .position(|field| field.name == key && field.kind == Kind::String)
        .map(|i| i + 1)
}

/// Everything that the queue runs for one operation: the function and each
/// application function that it reaches. `aivk check` and the program that the
/// dispatcher sends to its child both come from this walk, so they cannot
/// disagree. An operation that reaches an effect has no such set. The error
/// names the way to it.
fn reach(app: &Checked, operation: &str) -> Result<BTreeSet<String>, String> {
    let used = |key: &str| -> Vec<String> {
        let (module, name) = key.rsplit_once('.').expect("qualified function");
        app.modules
            .get(module)
            .and_then(|m| {
                m.definitions
                    .functions
                    .iter()
                    .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
            })
            .map(|f| crate::describe::uses(f).into_iter().collect())
            .unwrap_or_default()
    };
    if let Some(effect) = app.effects[operation].first() {
        let mut way = vec![operation.to_owned()];
        while let Some(next) = used(&way[way.len() - 1]).into_iter().find(|key| {
            !way.contains(key) && app.effects.get(key).is_some_and(|row| row.contains(effect))
        }) {
            way.push(next);
        }
        return Err(format!(
            "{operation} reaches {effect}: {}.",
            way.join(" → ")
        ));
    }
    let mut seen = BTreeSet::new();
    let mut work = vec![operation.to_owned()];
    while let Some(key) = work.pop() {
        // A name outside the application is the Kit's. The packager links those.
        if app.effects.contains_key(&key) && seen.insert(key.clone()) {
            work.extend(used(&key));
        }
    }
    Ok(seen)
}

/// The operations that a pass runs outside the dispatcher.
#[cfg(feature = "server")]
fn operations(app: &Checked, delivery: &Delivery) -> Vec<String> {
    delivery
        .routes()
        .into_iter()
        .flat_map(|(_, send, lookup)| [Some(send), lookup])
        .flatten()
        .flat_map(|exchange| [exchange.request.clone(), exchange.settle.clone()])
        .chain([format!("{}.main", app.entry)])
        .collect()
}

/// The program for the child: the reachable functions and nothing beside them.
/// It does not matter to an author which module a pure function lives in.
#[cfg(feature = "server")]
pub(crate) fn program(app: &Checked, delivery: &Delivery) -> BTreeMap<String, TypedModule> {
    let kept: BTreeSet<_> = operations(app, delivery)
        .iter()
        .flat_map(|key| reach(app, key).expect("checked operation"))
        .collect();
    app.modules
        .iter()
        .filter_map(|(name, module)| {
            let mut module = module.clone();
            module.definitions.functions.retain(|f| {
                f.name
                    .as_ref()
                    .is_some_and(|(_, n)| kept.contains(&format!("{name}.{n}")))
            });
            (!module.definitions.functions.is_empty()).then(|| (name.clone(), module))
        })
        .collect()
}

/// The two operations of an exchange have exactly one valid type each.
fn exchange(app: &Checked, role: &str, exchange: &Exchange, state: &Ty) -> Result<(), Diagnostic> {
    let (destination, module, call) = target(app, &exchange.call).ok_or_else(|| {
        invalid(format!(
            "{role} has to name a call of a form in contracts/outbound, as gateway.charge."
        ))
    })?;
    let spec = &destination.calls[&call];
    // The other fields of a lookup say so in their names.
    let own = |field: &str| match role.strip_suffix(".send") {
        Some(state) => format!("{state}.{field}"),
        None => format!("{role}_{field}"),
    };
    if role.ends_with("lookup") && spec.method != "GET" {
        return Err(invalid(format!(
            "{role} has to name a call with GET. A lookup never changes the provider."
        )));
    }
    let shapes = destination.shapes().expect("validated types");
    let template = spec.template(&shapes).expect("validated template");
    if position(&template, &exchange.key).is_none() {
        return Err(invalid(format!(
            "{} has to name a String input of {}. The host writes the delivery's own key there.",
            own("key"),
            exchange.call
        )));
    }
    let types = |key: &str| {
        let (module, name) = key.split_once('.')?;
        app.policies
            .get(module)
            .filter(|p| p.exports.contains(name))?;
        let fun = crate::describe::find(app, key).ok()?;
        let mut vars = BTreeMap::new();
        let args: Vec<_> = fun
            .arguments
            .iter()
            .map(|a| Ty::of(&a.type_, &mut vars))
            .collect();
        Some((args, Ty::of(&fun.return_type, &mut vars)))
    };
    let input = input_type(&call);
    let request = types(&exchange.request).is_some_and(|(args, result)| {
        matches!(&args[..], [key, record] if named(key, PRELUDE_MODULE_NAME, "String").is_some() && record == state)
            && named(&result, &module, &input).is_some()
    });
    if !request {
        return Err(invalid(format!(
            "{} has to name an exported pure operation (String, T) -> {input}. T is the record of {}.main. The text identifies the delivery.",
            own("request"),
            app.entry
        )));
    }
    let refusal = |ty: &Ty| match &destination.error {
        Some(error) => named(ty, &module, error).is_some(),
        None => named(ty, PRELUDE_MODULE_NAME, "Nil").is_some(),
    };
    let settle = types(&exchange.settle).is_some_and(|(args, result)| {
        result == *state
            && matches!(&args[..], [record, outcome] if record == state
                && matches!(named(outcome, outbound::OUTCOME, "Outcome"), Some([reply, error])
                    if named(reply, &module, &spec.reply).is_some() && refusal(error)))
    });
    if !settle {
        return Err(invalid(format!(
            "{} has to name an exported pure operation (T, outbound.Outcome({}, {})) -> T. T is the record of {}.main.",
            own("settle"),
            spec.reply,
            destination.error.as_deref().unwrap_or("Nil"),
            app.entry
        )));
    }
    for (part, key) in [("request", &exchange.request), ("settle", &exchange.settle)] {
        reach(app, key)
            .map_err(|way| invalid(format!("{} has to be pure. {way}", own(part))))?;
    }
    Ok(())
}

pub(crate) fn check(app: &Checked, delivery: &Delivery) -> Result<(), Diagnostic> {
    fits(app, delivery).map_err(|why| match why.code.as_str() {
        "N201" => {
            let file = format!("contracts/{}.aivf", delivery.form);
            invalid(shown![Name(&file), " · ", Shown::from(&why.message)])
        }
        _ => why,
    })
}

fn fits(app: &Checked, delivery: &Delivery) -> Result<(), Diagnostic> {
    if app.vote_shape.is_none() || !app.canonical {
        return Err(invalid(
            "A queue requires a typed transaction main(String, T, Result(T, Nil)), or main(T) -> Bool with a form in contracts/access/.",
        ));
    }
    if app
        .gate
        .as_ref()
        .is_some_and(|gate| gate.policy.publish.is_some())
    {
        return Err(invalid(
            "A namespace has one queue. Take publish.field out of the form in contracts/access/, or the form of the queue.",
        ));
    }
    if !(1..=2_592_000).contains(&delivery.deadline_seconds) {
        return Err(invalid(
            "deadline_seconds takes 1 to 2592000. A person takes over an unknown delivery after it.",
        ));
    }
    if selector(app, &delivery.on).is_none() {
        return Err(invalid(
            "`on` names a field of the committed record whose type is a set of states, and each state of the form is one of them.",
        ));
    }
    // Without [access] every client of the ledger is trusted and may write any tag.
    let (field, asked) = delivery.selector().expect("checked selector");
    for tag in delivery.also.keys() {
        if tag == asked || selector(app, &format!("{field}={tag}")).is_none() {
            return Err(invalid(format!(
                "{field} has no state {tag}. Each state of the form asks for its own call."
            )));
        }
    }
    for (i, tag) in delivery.people.iter().enumerate() {
        if app.gate.is_none()
            || tag == asked
            || delivery.people[..i].contains(tag)
            || selector(app, &format!("{field}={tag}")).is_none()
        {
            return Err(invalid(format!(
                "people names states of {field} that a person may write in a service with roles, and {tag} is none, or this service has no roles."
            )));
        }
    }
    let main = crate::describe::find(app, &format!("{}.main", app.entry))?;
    // A guarded rule may judge the record alone.
    let record = usize::from(main.arguments.len() != 1);
    let state = Ty::of(&main.arguments[record].type_, &mut BTreeMap::new());
    if let Ty::Named(_, _, record, _) = &state
        && delivery.form != format!("queue/{}", text_of(record))
    {
        return Err(invalid(format!(
            "{record} is the record of {}.main, so its queue is queue/{}. Give this form that name.",
            app.entry,
            text_of(record)
        )));
    }
    for (tag, send, lookup) in delivery.routes() {
        let place = format!("{tag}.");
        exchange(app, &format!("{place}send"), send, &state)?;
        if let Some(lookup) = lookup {
            exchange(app, &format!("{place}lookup"), lookup, &state)?;
        }
    }
    Ok(())
}

/// A conclusion is one new revision of one record. Reject the profiles whose
/// commits also keep rules between records, which the queue does not apply.
pub(crate) fn served(web: &aiv_transition::Web) -> Result<(), Diagnostic> {
    let extra = [
        ("records", !web.records.is_empty()),
        ("collections", !web.collections.is_empty()),
        ("documents", !web.documents.is_empty()),
        ("owned", web.owned.is_some()),
        ("shards", !web.shards.is_empty()),
        ("collaborate", !web.collaborate.is_empty()),
    ];
    match extra.iter().find(|(_, used)| *used) {
        Some((name, _)) => Err(invalid(format!(
            "The queue works with a web service of independent records, and this one has {name}. Take it out. Its commits keep rules between records that the queue does not apply."
        ))),
        None => Ok(()),
    }
}

/// The tags that ask for a call, as Erlang binaries. The first is the one that
/// a person may always write.
#[cfg(feature = "server")]
fn asked(delivery: &Delivery) -> String {
    let tags: Vec<_> = delivery
        .routes()
        .iter()
        .map(|(tag, ..)| format!("<<\"{tag}\">>"))
        .collect();
    format!("[{}]", tags.join(","))
}

/// What the service refuses to take from a person: the field, the tags that
/// ask for a call and the other tags that people may write.
#[cfg(feature = "server")]
pub(crate) fn asks(delivery: &Delivery) -> String {
    let (field, _) = delivery.selector().expect("checked selector");
    let people: Vec<_> = delivery
        .people
        .iter()
        .map(|tag| format!("<<\"{tag}\">>"))
        .collect();
    format!(
        "\n-define(AIV_ASKS,{{<<\"{field}\">>,{},[{}]}}).",
        asked(delivery),
        people.join(",")
    )
}

/// The selector and the calls as the dispatcher reads them: a field with its
/// tags, and the call of each tag in the same order.
#[cfg(feature = "server")]
pub(crate) fn selection(delivery: &Delivery) -> (String, String) {
    let (field, _) = delivery.selector().expect("checked selector");
    let routes = delivery.routes();
    let join = |parts: Vec<&str>| parts.join(",");
    (
        format!("{field}={}", join(routes.iter().map(|r| r.0).collect())),
        join(routes.iter().map(|r| r.1.call.as_str()).collect()),
    )
}

/// Dispatcher code that names the two operations of each exchange.
#[cfg(feature = "server")]
pub(crate) fn host(app: &Checked, delivery: &Delivery) -> String {
    use std::fmt::Write;
    // Only names cross into the dispatcher. It never links or calls the program.
    let operation = |key: &str| {
        let (module, name) = key.split_once('.').expect("checked operation");
        format!("'{}','{name}'", crate::backend::beam_name(module))
    };
    let routes = delivery.routes();
    let roles: Vec<_> = routes
        .iter()
        .flat_map(|(tag, send, lookup)| [(*tag, "send", Some(*send)), (*tag, "lookup", *lookup)])
        .collect();
    let mut bindings = [const { String::new() }; 3];
    for (i, (tag, kind, exchange)) in roles.iter().enumerate() {
        let role = format!("{{<<\"{tag}\">>,{kind}}}");
        let (target, request, settle) = match exchange {
            Some(e) => {
                let (destination, _, call) = target(app, &e.call).expect("checked call");
                let shapes = destination.shapes().expect("validated types");
                let spec = &destination.calls[&call];
                let template = spec.template(&shapes).expect("validated template");
                let place = position(&template, &e.key).expect("checked key");
                let kinds: Vec<_> = template
                    .inputs
                    .iter()
                    .map(|field| outbound::taken(spec, field, &shapes))
                    .collect();
                (
                    format!("{{\"{}\",{place}}}", e.call),
                    format!(
                        "{{{},'{}',[{}]}}",
                        operation(&e.request),
                        aiv_core::strings::to_snake_case(&input_type(&call)),
                        kinds.join(",")
                    ),
                    format!("{{{}}}", operation(&e.settle)),
                )
            }
            None => ("none".into(), "none".into(), "none".into()),
        };
        let end = if i + 1 < roles.len() { ";" } else { "." };
        writeln!(bindings[0], "delivery_target({role}) -> {target}{end}").unwrap();
        writeln!(bindings[1], "delivery_asks({role}) -> {request}{end}").unwrap();
        writeln!(bindings[2], "delivery_settle({role}) -> {settle}{end}").unwrap();
    }
    // The lease outlives the slowest call and one conclusion. That is up to 30
    // seconds of children in a transaction of at most 35, see
    // delivery_transaction.
    let slowest = routes
        .iter()
        .map(|(_, send, _)| target(app, &send.call).expect("checked call").0.timeout_ms)
        .max()
        .expect("one route");
    let lease = slowest.div_ceil(1000) + 40;
    let entry = crate::backend::beam_name(&app.entry);
    let (key, record, arguments) = if app.gate.as_ref().is_some_and(|gate| gate.unary) {
        ("_", "_", "Next")
    } else {
        ("Key", "Record", "Key,Next,{ok,Record}")
    };
    let modules: BTreeSet<_> = operations(app, delivery)
        .iter()
        .map(|key| key.rsplit_once('.').expect("checked operation").0)
        .map(|module| format!("'{}'", crate::backend::beam_name(module)))
        .collect();
    let modules = modules.into_iter().collect::<Vec<_>>().join(",");
    let dispatcher = include_str!("../../../runtime/beam/dispatch.escript");
    let (_, dispatcher) = dispatcher
        .split_once("-define(MAX_FRAME, 1048576).\n")
        .expect("dispatcher header");
    let mut sequences = String::new();
    let calls: BTreeSet<_> = routes.iter().map(|(_, send, _)| &send.call).collect();
    for call in calls {
        let (destination, _, name) = target(app, call).expect("checked call");
        let most = destination.calls[&name].sequence;
        writeln!(sequences, "delivery_sequence(\"{call}\") -> {most};").unwrap();
    }
    let (field, _) = delivery.selector().expect("checked selector");
    let asked = asked(delivery);
    format!(
        "-define(AIV_DELIVERY,true).\n-define(AIV_FIELD,<<\"{field}\">>).\n-define(AIV_ASKED,{asked}).\n{dispatcher}\n{}\n{}\n{}\n{}\n{}{sequences}delivery_sequence(_) -> 0.\ndelivery_policy() -> {{{lease},{}}}.\ndelivery_vote({key},Next,{record}) -> {{{{'{entry}',main}},[{arguments}]}}.\ndelivery_roots() -> [{modules}].\n",
        aiv_server::DISPATCH_POOL,
        aiv_http::WEB_CODEC,
        aiv_server::DELIVERY,
        aiv_server::APPLY,
        bindings.concat(),
        delivery.deadline_seconds
    )
}
