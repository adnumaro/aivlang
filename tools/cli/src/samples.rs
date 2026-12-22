//! Compare an outbound contract with recorded provider replies before anything
//! is deployed. The operator keeps them in samples/DESTINATION.toml and states
//! the outcome that the product expects for each. The verdict comes from the
//! generated host module, the same source that the Kit packages. This file
//! reads the samples and reports. It never decodes a reply itself.
use crate::{Diagnostic, contract::{May, show::line}, outbound, project::Checked, runtime};
use aiv_transition::{Kind, Shape};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const DIR: &str = "samples";
const RUNNER: &str = include_str!("../../../runtime/beam/samples.escript");
const SOCKET: &str = include_str!("../../../runtime/beam/samples_socket.erl");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    expect: String,
    status: u16,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    body: String,
    request: Option<Request>,
    /// Where the reply came from. `contract` reads it for contract files.
    #[serde(default, rename = "origin")]
    _origin: Option<String>,
}

/// What the provider's documentation shows for the given inputs.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    inputs: BTreeMap<String, Value>,
    method: Option<String>,
    path: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    body: Option<String>,
}

/// The host lowercases header names. Refuse whatever would leave the sample as
/// other bytes than it shows, and never quote a value.
fn headers(found: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, &'static str> {
    let mut lower = BTreeMap::new();
    for (name, value) in found {
        let name = name.to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
        ) {
            return Err("Never record a credential or a cookie. Remove that header.");
        }
        if name.is_empty()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
            || value.chars().any(char::is_control)
        {
            return Err("Write each header as one name and one line of text.");
        }
        if lower.insert(name, value.clone()).is_some() {
            return Err("State each header once. Names differ only in case.");
        }
    }
    Ok(lower)
}

/// How many samples landed on their expected outcome, and the declared calls
/// that have none. The manifest states the digest of each sample file, so a
/// sample cannot be edited or removed without a change that the operator
/// approves. Without samples no BEAM is started.
pub fn check(root: &Path, app: &Checked) -> Result<(usize, BTreeSet<String>), Diagnostic> {
    let mut bare: BTreeSet<_> = app
        .outbound
        .iter()
        .flat_map(|(name, to)| to.calls.keys().map(move |call| format!("{name}.{call}")))
        .collect();
    let dir = root.join(DIR);
    let invalid =
        |at: &str, message: &str| Diagnostic::project("N104", format!("{} · {message}", line(at)));
    for (name, destination) in &app.outbound {
        if destination.samples.is_some() && !dir.join(format!("{name}.toml")).is_file() {
            return Err(invalid(
                &format!("{DIR}/{name}.toml"),
                &format!(
                    "[outbound.{name}] states recorded replies and this file is missing. Restore it."
                ),
            ));
        }
    }
    if !dir.exists() {
        return Ok((0, bare));
    }
    if !dir.is_dir() {
        return Err(invalid(
            DIR,
            "Keep recorded replies in a directory, as samples/name.toml.",
        ));
    }
    let mut files: Vec<_> = fs::read_dir(&dir)?.collect::<Result<_, _>>()?;
    files.sort_by_key(|entry| entry.file_name());
    let mut expected = Vec::new();
    let mut requests = Vec::new();
    for entry in files {
        let name = entry.file_name();
        if name == ".DS_Store" {
            continue;
        }
        let file = format!("{DIR}/{}", name.to_string_lossy());
        let name = name.to_str().and_then(|name| name.strip_suffix(".toml"));
        // An unmatched file would never be compared. Refuse it instead.
        let Some((name, destination)) = name.and_then(|n| Some((n, app.outbound.get(n)?))) else {
            return Err(invalid(
                &file,
                "Name each file after a destination declared in [outbound.name], as samples/name.toml.",
            ));
        };
        let text = fs::read_to_string(entry.path())?;
        let digest = runtime::shape_id(&text);
        if destination.samples.as_ref() != Some(&digest) {
            return Err(invalid(
                &file,
                &format!(
                    "[outbound.{name}] does not state this file. Undo an edit that only makes a check pass. For a new recording, an operator approves samples = \"{digest}\"."
                ),
            ));
        }
        // A serde message can quote a value. Report only where it is.
        let calls: BTreeMap<String, BTreeMap<String, Sample>> =
            toml::from_str(&text).map_err(|error| {
                let line = error
                    .span()
                    .map_or(1, |span| crate::position(&text, span.start).0);
                invalid(
                    &file,
                    &format!(
                        "Write each sample as [call.name] with expect, status, headers, body and an optional [call.name.request] with inputs, method, path, headers and body. See line {line}."
                    ),
                )
            })?;
        if calls.is_empty() {
            return Err(invalid(&file, "Record at least one reply."));
        }
        let shapes = destination.shapes().expect("validated types");
        for (call, samples) in calls {
            let at = format!("{file} · {call}");
            let Some(spec) = destination.calls.get(&call) else {
                return Err(invalid(
                    &at,
                    &format!("Name a call declared in [outbound.{name}.calls]."),
                ));
            };
            if samples.is_empty() {
                return Err(invalid(
                    &at,
                    "Record at least one reply or remove the table.",
                ));
            }
            bare.remove(&format!("{name}.{call}"));
            for (sample, found) in samples {
                let at = format!("{file} · {call}.{sample}");
                if !matches!(found.expect.as_str(), "Answered" | "Refused" | "Unknown")
                    || !(100..=599).contains(&found.status)
                {
                    return Err(invalid(
                        &at,
                        "Set expect to Answered, Refused or Unknown and status from 100 to 599.",
                    ));
                }
                let lines = |found| headers(found).map_err(|message| invalid(&at, message));
                let reply = lines(&found.headers)?;
                // The body is text, so it cannot be what such a provider sent.
                if reply
                    .get("content-encoding")
                    .is_some_and(|coding| !coding.eq_ignore_ascii_case("identity"))
                {
                    return Err(invalid(
                        &at,
                        "The host reads no compressed reply. Record what the provider sends without Accept-Encoding.",
                    ));
                }
                let mut request = Value::Null;
                if let Some(stated) = &found.request {
                    if stated.method.is_none()
                        && stated.path.is_none()
                        && stated.headers.is_empty()
                        && stated.body.is_none()
                    {
                        return Err(invalid(
                            &at,
                            "A request with inputs alone compares nothing. State its method, path, headers or body.",
                        ));
                    }
                    let template = spec.template(&shapes).expect("validated template");
                    let fits = |field: &aiv_transition::Field| match (
                        &field.kind,
                        stated.inputs.get(&field.name),
                    ) {
                        (Kind::String, Some(Value::String(_)))
                        | (Kind::Bool, Some(Value::Bool(_))) => true,
                        (Kind::Int, Some(value)) => value.is_i64(),
                        (Kind::Named(set), Some(Value::String(text))) => {
                            matches!(&shapes[set], Shape::Set(texts) if texts.iter().any(|t| t.text == *text))
                        }
                        _ => false,
                    };
                    if stated.inputs.len() != template.inputs.len()
                        || !template.inputs.iter().all(fits)
                    {
                        return Err(invalid(
                            &at,
                            &format!(
                                "Give request.inputs exactly these values: {}. Write a closed set as its text.",
                                outbound::typed(&template.inputs)
                            ),
                        ));
                    }
                    let inputs: Vec<_> = template
                        .inputs
                        .iter()
                        .map(|field| &stated.inputs[&field.name])
                        .collect();
                    request = json!({"inputs": inputs, "method": stated.method, "path": stated.path,
                        "headers": lines(&stated.headers)?, "body": stated.body});
                }
                requests.push(
                    json!({"call": format!("{name}.{call}"), "status": found.status,
                    "headers": reply, "body": found.body,
                    "request": request}),
                );
                expected.push((at, found.expect));
            }
        }
    }
    if requests.is_empty() {
        return Ok((0, bare));
    }
    let temp = tempfile::tempdir()?;
    let write = |name: &str, bytes: &[u8]| fs::write(temp.path().join(name), bytes);
    write(
        &format!("{}.erl", outbound::HOST),
        outbound::host(&app.outbound, &|_| May::Send).as_bytes(),
    )?;
    write("samples.escript", RUNNER.as_bytes())?;
    write("ssl.erl", SOCKET.as_bytes())?;
    write("request.json", &serde_json::to_vec(&requests).unwrap())?;
    runtime::tool(app, "escript", temp.path(), &["samples.escript".into()])?;
    let results = serde_json::from_slice(&fs::read(temp.path().join("results.json"))?)
        .ok()
        .filter(|results: &Vec<Value>| results.len() == expected.len())
        .ok_or_else(|| Diagnostic::project("B002", "samples.escript left no complete result."))?;
    let mut issues = Vec::new();
    for ((at, expect), result) in expected.iter().zip(&results) {
        let outcome = result["outcome"].as_str().unwrap_or_default();
        // The cause in brackets belongs to the report. Only the outcome is expected.
        if outcome.split('(').next() != Some(expect) {
            issues.push(line(&format!(
                "{at} · expected {expect}, the host decodes {outcome}. {}",
                result["why"].as_str().unwrap_or_default()
            )));
        }
        if let Some(difference) = result["request"].as_str() {
            issues.push(line(&format!("{at} · request · {difference}")));
        }
    }
    if issues.is_empty() {
        return Ok((expected.len(), bare));
    }
    let mut diagnostic = Diagnostic::project("N104", issues.join("\n"));
    diagnostic.issues = Some(issues.into());
    Err(diagnostic)
}
