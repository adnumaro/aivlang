//! Generate one typed client per approved destination. The manifest is the only
//! source of a host, method, template or credential name. A module still needs
//! the Http grant, so declaring a destination does not give anyone access.
use crate::{Diagnostic, Policy, project::Entry};
use aiv_core::strings::to_snake_case;
use aiv_transition::{Destination, Encryption, Kind, Payment, Piece, reply_type};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub const PREFIX: &str = "aiv/outbound/";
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
    payment: Option<&Payment>,
) -> Result<(), Diagnostic> {
    if destinations.is_empty() && payment.is_none() {
        return Ok(());
    }
    // Payment operations are the only exported effects beside a pure vote.
    if *mode != Entry::Console && payment.is_none() {
        return Err(Diagnostic::project(
            "N101",
            "Outbound clients run only from a console entry or the operations in [payment]. Keep workers, transactions and protected replies pure.",
        ));
    }
    let webhook = payment.map(|p| ("payment.webhook_env".to_owned(), &p.webhook_env));
    let secrets = destinations.iter().filter_map(|(name, d)| {
        Some((
            format!("outbound.{name}.secret_env"),
            d.secret_env.as_ref()?,
        ))
    });
    for (place, env) in secrets.chain(webhook) {
        if !(1..=63).contains(&env.len())
            || !env.starts_with(|c: char| c.is_ascii_uppercase())
            || !env
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
            // Never send a database URL, storage key or toolchain setting away.
            || env.starts_with("AIV_")
            || env.starts_with("ERL_")
            || aivlang::BEAM_ENV.contains(&env.as_str())
            || matches!(encryption, Some(Encryption::Sealed(seal)) if seal.key_env == *env)
        {
            return Err(Diagnostic::project(
                "N101",
                format!(
                    "Set {place} to a dedicated uppercase environment variable name outside AIV_ and ERL_. Never include a credential in aiv.toml."
                ),
            ));
        }
    }
    Ok(())
}

fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::String => "String",
        Kind::Int => "Int",
        Kind::Bool => "Bool",
    }
}

fn typed(fields: &[(String, Kind)]) -> String {
    fields
        .iter()
        .map(|(name, k)| format!("{name}: {}", kind(*k)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The typed contract that applications import.
pub fn source(name: &str, destination: &Destination) -> String {
    let mut out = String::from(
        "pub type Failure { Denied Unreachable Tls Timeout TooLarge Invalid Status(Int) }\n",
    );
    for (call, spec) in &destination.calls {
        let template = spec.template().expect("validated template");
        let reply = reply_type(call);
        writeln!(
            out,
            "pub type {reply} {{ {reply}({}) }}\n@external(erlang, \"{HOST}\", \"{name}@{call}\")\npub fn {call}({}) -> Result({reply}, Failure)",
            typed(&template.reply),
            typed(&template.inputs),
        )
        .unwrap();
    }
    out
}

/// The matching host module. Every embedded value passed manifest validation,
/// which leaves no quote or backslash to escape.
pub fn host(destinations: &Destinations) -> String {
    let mut exports = Vec::new();
    let mut functions = String::new();
    for (name, destination) in destinations {
        for (call, spec) in &destination.calls {
            let template = spec.template().expect("validated template");
            let arguments = (1..=template.inputs.len())
                .map(|i| format!("A{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let list = |items: Vec<String>| items.join(",");
            let path = template.path.iter().map(|piece| match piece {
                Piece::Text(text) => format!("\"{text}\""),
                Piece::Input(i) => (i + 1).to_string(),
            });
            let headers = template
                .headers
                .iter()
                .map(|(header, i)| format!("{{\"{header}\",{}}}", i + 1));
            let body = template
                .body
                .iter()
                .map(|i| format!("{{<<\"{}\">>,{}}}", template.inputs[*i].0, i + 1));
            let reply = template
                .reply
                .iter()
                .map(|(field, k)| format!("{{<<\"{field}\">>,{}}}", kind(*k).to_lowercase()));
            let secret = destination
                .secret_env
                .as_ref()
                .map_or("none".into(), |env| format!("\"{env}\""));
            exports.push(format!("'{name}@{call}'/{}", template.inputs.len()));
            writeln!(
                functions,
                "'{name}@{call}'({arguments}) -> out_call(#{{host => \"{}\", port => {}, loopback => {}, secret => {secret}, timeout => {}, max => {}, method => \"{}\", path => [{}], headers => [{}], body => [{}], reply => {{{},[{}]}}}}, [{arguments}]).",
                destination.host,
                destination.port,
                destination.test_loopback,
                destination.timeout_ms,
                destination.max_bytes,
                spec.method,
                list(path.collect()),
                list(headers.collect()),
                list(body.collect()),
                to_snake_case(&reply_type(call)),
                list(reply.collect()),
            )
            .unwrap();
        }
    }
    format!(
        "-module({HOST}).\n-export([{}]).\n{}\n{functions}",
        exports.join(","),
        aiv_outbound::CLIENT
    )
}

/// Names of the credentials that the approved program needs at run time.
pub fn secrets(destinations: &Destinations) -> BTreeSet<&str> {
    destinations
        .values()
        .filter_map(|d| d.secret_env.as_deref())
        .collect()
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
