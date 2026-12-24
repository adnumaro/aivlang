//! Generate one typed client per approved destination. The manifest is the only
//! source of a host, method, template or credential name. A module still needs
//! the Http grant, so declaring a destination does not give anyone access.
use crate::{
    Diagnostic, Policy,
    contract::{DOUBLE, May},
    project::Entry,
};
use aiv_core::strings::to_snake_case;
use aiv_transition::{Call, Destination, Encryption, Field, Kind, Piece, Shape, input_type};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub const PREFIX: &str = "aiv/outbound/";
pub const OUTCOME: &str = "aiv/outbound";
pub(crate) const HOST: &str = "aiv_outbound";
pub(crate) const CA_FILE: &str = "AIV_OUTBOUND_CA_FILE";

pub type Destinations = BTreeMap<String, Destination>;

/// The destination named by an Http effect.
pub fn scope(effect: &str) -> Option<&str> {
    effect.strip_prefix("Http<")?.strip_suffix('>')
}

/// Accept grants and imports only for declared destinations.
pub fn install(
    policies: &mut BTreeMap<String, Policy>,
    destinations: &Destinations,
) -> Result<BTreeSet<String>, Diagnostic> {
    let mut used = BTreeSet::new();
    for (module, policy) in policies {
        policy.imports.extend(
            policy
                .grants
                .iter()
                .filter_map(|grant| scope(grant))
                .map(|name| format!("{PREFIX}{name}")),
        );
        // Reading an outcome needs its shared type. The type grants nothing.
        if policy.imports.iter().any(|dep| dep.starts_with(PREFIX)) {
            policy.imports.insert(OUTCOME.into());
        }
        for dep in &policy.imports {
            let Some(name) = dep.strip_prefix(PREFIX) else {
                continue;
            };
            if !destinations.contains_key(name) {
                return Err(Diagnostic::project(
                    "N102",
                    format!(
                        "{module} refers to {dep}, which aiv.toml does not declare. An operator must approve the destination in [outbound.name] first."
                    ),
                ));
            }
            used.insert(name.to_owned());
        }
    }
    Ok(used)
}

/// Bind the declaration to the checked entry and to the other secret names.
pub fn validate(
    destinations: &Destinations,
    mode: &Entry,
    encryption: Option<&Encryption>,
    queued: bool,
) -> Result<(), Diagnostic> {
    if destinations.is_empty() {
        return Ok(());
    }
    if *mode != Entry::Console && !queued {
        return Err(Diagnostic::project(
            "N101",
            "Outbound calls run from a console entry or through [dispatch]. Keep workers, transactions and protected replies pure.",
        ));
    }
    for (name, destination) in destinations {
        let Some(env) = &destination.secret_env else {
            continue;
        };
        if !secret_name(env)
            || matches!(encryption, Some(Encryption::Sealed(seal)) if seal.key_env == *env)
        {
            return Err(Diagnostic::project(
                "N101",
                format!(
                    "outbound.{name} · Set secret_env to a dedicated uppercase environment variable name outside AIV_ and ERL_. Never include a credential in aiv.toml."
                ),
            ));
        }
    }
    Ok(())
}

/// A dedicated variable. Never send a database URL, storage key or toolchain
/// setting away.
pub(crate) fn secret_name(env: &str) -> bool {
    (1..=63).contains(&env.len())
        && env.starts_with(|c: char| c.is_ascii_uppercase())
        && env
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        && !env.starts_with("AIV_")
        && !env.starts_with("ERL_")
        && !env.starts_with("LD_")
        && !env.starts_with("DYLD_")
        && !aivlang::BEAM_ENV.contains(&env)
}

type Shapes = BTreeMap<String, Shape>;

pub(crate) fn aiv_type(kind: &Kind) -> String {
    match kind {
        Kind::String => "String".into(),
        Kind::Int => "Int".into(),
        Kind::Bool => "Bool".into(),
        Kind::Named(name) => name.clone(),
        Kind::List(inner) => format!("List({})", aiv_type(inner)),
        Kind::Optional(inner) => format!("Result({}, Nil)", aiv_type(inner)),
    }
}

pub(crate) fn typed(fields: &[Field]) -> String {
    fields
        .iter()
        .map(|field| format!("{}: {}", field.name, aiv_type(&field.kind)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The inputs as the program passes them. A distinct one has its own type.
fn passed(spec: &Call, inputs: &[Field]) -> String {
    let own = |field: &Field| spec.distinct.get(&field.name).cloned();
    inputs
        .iter()
        .map(|field| {
            let ty = own(field).unwrap_or_else(|| aiv_type(&field.kind));
            format!("{}: {ty}", field.name)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Erlang term for one input that the queue checks. It unwraps a distinct one.
#[cfg(feature = "server")]
pub(crate) fn taken(spec: &Call, field: &Field, shapes: &Shapes) -> String {
    let kind = shape(&field.kind, shapes);
    match spec.distinct.get(&field.name) {
        Some(own) => format!("{{own,'{}',{kind}}}", to_snake_case(own)),
        None => kind,
    }
}

/// The typed contract that applications import. A queued call takes its inputs
/// as one record, because the host then sends them for the program.
pub fn source(name: &str, destination: &Destination) -> String {
    let shapes = destination.shapes().expect("validated types");
    let mut out = String::from("import aiv/outbound.{type Outcome}\n");
    for (name, shape) in &shapes {
        let body = match shape {
            Shape::Set(values) => values
                .iter()
                .map(|text| text.name.clone())
                .collect::<Vec<_>>()
                .join(" "),
            Shape::Record(fields) => format!("{name}({})", typed(fields)),
            Shape::Choice { cases, other, .. } => {
                let cases = cases.iter().map(|(text, fields)| match &fields[..] {
                    [] => text.name.clone(),
                    fields => format!("{}({})", text.name, typed(fields)),
                });
                // The text itself, so that the program can say what arrived.
                let other = other.iter().map(|name| format!("{name}(String)"));
                cases.chain(other).collect::<Vec<_>>().join(" ")
            }
        };
        writeln!(out, "pub type {name} {{ {body} }}").unwrap();
    }
    let refusal = destination.error.as_deref().unwrap_or("Nil");
    let mut distinct = BTreeMap::new();
    for spec in destination.calls.values() {
        for field in spec.template(&shapes).expect("validated template").inputs {
            if let Some(own) = spec.distinct.get(&field.name) {
                distinct.insert(own, aiv_type(&field.kind));
            }
        }
    }
    for (own, plain) in distinct {
        writeln!(out, "pub type {own} {{ {own}({plain}) }}").unwrap();
    }
    for (call, spec) in &destination.calls {
        let inputs = passed(
            spec,
            &spec.template(&shapes).expect("validated template").inputs,
        );
        let input = input_type(call);
        writeln!(out, "pub type {input} {{ {input}({inputs}) }}").unwrap();
        writeln!(
            out,
            "@external(erlang, \"{HOST}\", \"{name}@{call}\")\npub fn {call}({inputs}) -> Outcome({}, {refusal})",
            spec.reply
        )
        .unwrap();
    }
    out
}

/// Erlang term for one declared type. References are acyclic and shallow.
pub(crate) fn shape(kind: &Kind, shapes: &Shapes) -> String {
    match kind {
        Kind::String => "string".into(),
        Kind::Int => "int".into(),
        Kind::Bool => "bool".into(),
        Kind::List(_) => {
            let (item, alone) = kind.item().expect("a list");
            // The keys of such an object are data, and the host makes a list of it.
            let tag = if entry(item, shapes) {
                "entries"
            } else {
                "list"
            };
            let item = shape(item, shapes);
            match alone {
                true => format!("{{{tag},{{item,{item}}}}}"),
                false => format!("{{{tag},{item}}}"),
            }
        }
        Kind::Optional(inner) => format!("{{optional,{}}}", shape(inner, shapes)),
        Kind::Named(name) => match &shapes[name] {
            Shape::Set(values) => format!(
                "{{set,[{}]}}",
                values
                    .iter()
                    .map(|t| format!("{{<<\"{}\">>,'{}'}}", t.text, to_snake_case(&t.name)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Shape::Record(fields) => {
                format!(
                    "{{record,'{}',[{}]}}",
                    to_snake_case(name),
                    rows(fields, shapes)
                )
            }
            Shape::Choice { by, cases, other } => {
                let cases: Vec<_> = cases
                    .iter()
                    .map(|(text, fields)| {
                        let (text, tag) = (&text.text, to_snake_case(&text.name));
                        format!("{{<<\"{text}\">>,'{tag}',[{}]}}", rows(fields, shapes))
                    })
                    .collect();
                // A list of at most one. An atom for nobody could be a constructor's.
                let other = other
                    .iter()
                    .map(|name| format!("'{}'", to_snake_case(name)));
                let other: String = other.collect();
                format!("{{choice,{},[{}],[{other}]}}", path(by), cases.join(","))
            }
        },
    }
}

fn entry(kind: &Kind, shapes: &Shapes) -> bool {
    matches!(kind, Kind::Named(name) if shapes[name].is_entry())
}

fn rows(fields: &[Field], shapes: &Shapes) -> String {
    let row = |f: &Field| format!("{{{},{}}}", keys(f), shape(&f.kind, shapes));
    fields.iter().map(row).collect::<Vec<_>>().join(",")
}

fn keys(field: &Field) -> String {
    if field.is_key() {
        return "key".into();
    }
    path(&field.path)
}

fn path(keys: &[String]) -> String {
    let keys: Vec<_> = keys.iter().map(|k| format!("<<\"{k}\">>")).collect();
    format!("[{}]", keys.join(","))
}

fn plan(destination: &Destination, spec: &Call) -> String {
    let shapes = destination.shapes().expect("validated types");
    let template = spec.template(&shapes).expect("validated template");
    let list = |items: Vec<String>| items.join(",");
    let path = template.path.iter().map(|piece| match piece {
        // The other signs of a fixed text can stand in a request as they are.
        Piece::Text(text) => format!("\"{}\"", text.replace('|', "%7C")),
        Piece::Input(i) => (i + 1).to_string(),
    });
    let headers = template
        .headers
        .iter()
        .map(|(header, i)| format!("{{\"{header}\",{}}}", i + 1));
    let body = template.body.iter().map(|i| {
        let field = &template.inputs[*i];
        format!(
            "{{{},{},{}}}",
            keys(field),
            shape(&field.kind, &shapes),
            i + 1
        )
    });
    let fixed = destination
        .fixed
        .iter()
        .map(|(header, value)| format!("\"{header}: {value}\\r\\n\""));
    let record = |name: &String| shape(&Kind::Named(name.clone()), &shapes);
    format!(
        "#{{host => \"{}\", port => {}, loopback => {}, secret => {}, timeout => {}, max => {}, method => \"{}\", path => [{}], fixed => [{}], headers => [{}], body => {{{},[{}]}}, keep => [{}], accept => {:?}, refuse => {:?}, reply => {}, error => {}}}",
        destination.host,
        destination.port,
        destination.test_loopback,
        destination
            .secret_env
            .as_ref()
            .map_or("none".into(), |env| format!("\"{env}\"")),
        destination.timeout_ms,
        destination.max_bytes,
        spec.method,
        list(path.collect()),
        list(fixed.collect()),
        list(headers.collect()),
        destination.body,
        list(body.collect()),
        list(
            destination
                .keep
                .iter()
                .map(|k| format!("<<\"{k}\">>"))
                .collect()
        ),
        spec.accept,
        spec.refuse,
        record(&spec.reply),
        destination.error.as_ref().map_or("none".into(), record),
    )
}

/// The matching host module. Every embedded value passed manifest validation,
/// which leaves no quote or backslash to escape. A call of a destination that
/// may send nothing gets no plan: the module holds no address and no name of a
/// credential for it, and the client answers Unsent.
pub fn host(destinations: &Destinations, may: &dyn Fn(&str) -> May) -> String {
    let mut exports = vec!["start/0".to_owned(), "deliver/3".to_owned()];
    let mut functions = String::new();
    let mut plans = String::new();
    for (name, destination) in destinations {
        let shapes = destination.shapes().expect("validated types");
        for (call, spec) in &destination.calls {
            let count = spec.inputs.len();
            // The function head unwraps a distinct input. The client sees none.
            let heads = spec
                .template(&shapes)
                .expect("validated template")
                .inputs
                .iter()
                .zip(1..)
                .map(|(field, i)| match spec.distinct.get(&field.name) {
                    Some(own) => format!("{{'{}',A{i}}}", to_snake_case(own)),
                    None => format!("A{i}"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let arguments = (1..=count)
                .map(|i| format!("A{i}"))
                .collect::<Vec<_>>()
                .join(",");
            exports.push(format!("'{name}@{call}'/{count}"));
            writeln!(
                functions,
                "'{name}@{call}'({heads}) -> element(1, out_call(\"{name}.{call}\", [{arguments}], direct))."
            )
            .unwrap();
            if may(name) != May::Nothing {
                let plan = plan(destination, spec);
                writeln!(plans, "plan(\"{name}.{call}\") -> {plan};").unwrap();
            }
        }
    }
    let named = |what: May| -> Vec<_> {
        let names = secrets(destinations, |name| may(name) == what);
        names.iter().map(|env| format!("\"{env}\"")).collect()
    };
    // A test double never sees what the environment holds under that name.
    let doubles = named(May::Rehearse);
    let secrets = [named(May::Send), doubles.clone()].concat();
    let doubles: String = doubles
        .iter()
        .map(|env| format!("os:putenv({env}, \"{DOUBLE}\"), "))
        .collect();
    format!(
        "-module({HOST}).\n-export([{}]).\n{}\n%% The host calls this before it loads or calls any application module.\nstart() -> {doubles}out_start([{}], fun plan/1).\n%% The queue supplies Commit. No application value names a call.\ndeliver(Call, Args, Commit) -> out_call(Call, Args, Commit).\n{functions}{plans}plan(_) -> error(undeclared).\n",
        exports.join(","),
        aiv_outbound::CLIENT,
        secrets.join(",")
    )
}

/// The first reason of the check in `aiv_apply`. Each line names a module, the
/// module where the reason lies and the reason.
pub fn refused(found: &str, verdict: &str) -> String {
    let name = |module: &str| {
        module
            .trim_start_matches("aivapp@@")
            .trim_start_matches("aivold@@")
            .replace('@', "/")
    };
    let line = found.lines().next().unwrap_or_default();
    match line.splitn(3, ' ').collect::<Vec<_>>()[..] {
        [root, module, why] => {
            format!("Module {} {verdict}: {} {why}.", name(root), name(module))
        }
        _ => "The compiled program could not be read.".into(),
    }
}

fn secrets(destinations: &Destinations, of: impl Fn(&str) -> bool) -> BTreeSet<&str> {
    destinations
        .iter()
        .filter(|(name, _)| of(name))
        .filter_map(|(_, d)| d.secret_env.as_deref())
        .collect()
}

/// Names of the credentials that a program reads from its environment.
pub fn credentials(app: &crate::project::Checked) -> Vec<&str> {
    let send = |name: &str| app.contracts.may(name) == May::Send;
    secrets(&app.outbound, send).into_iter().collect()
}

/// Stop before starting the host when an approved credential is missing.
pub fn present(names: &[&str]) -> Result<(), Diagnostic> {
    match names
        .iter()
        .find(|env| std::env::var_os(env).is_none_or(|value| value.is_empty()))
    {
        Some(env) => Err(Diagnostic::project(
            "N103",
            format!("Set {env} in the environment of the host. Never pass it as an argument."),
        )),
        None => Ok(()),
    }
}

pub fn report(destinations: &Destinations, info: &mut Value) {
    if !destinations.is_empty() {
        info["outbound"] = json!(destinations);
    }
}
