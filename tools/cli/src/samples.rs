//! Compare an outbound contract with recorded provider replies before anything
//! is deployed. The operator keeps them in samples/DESTINATION.toml and states
//! the outcome that the product expects for each. The verdict comes from the
//! generated host module, the same source that the Kit packages. This file
//! reads the samples and reports. It never decodes a reply itself.
use crate::{Diagnostic, outbound, project::Checked, runtime};
use aiv_transition::{Kind, Shape};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const DIR: &str = "samples";
const RUNNER: &str = include_str!("../../../runtime/beam/samples.escript");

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

/// The host lowercases header names. A sample never holds a credential.
fn headers(found: &BTreeMap<String, String>) -> Option<BTreeMap<String, String>> {
    found
        .iter()
        .map(|(name, value)| {
            let name = name.to_ascii_lowercase();
            (!matches!(
                name.as_str(),
                "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
            ))
            .then_some((name, value.clone()))
        })
        .collect()
}

/// Number of samples that landed on their expected outcome. Zero without a
/// samples directory, and then no BEAM is started.
pub fn check(root: &Path, app: &Checked) -> Result<usize, Diagnostic> {
    let dir = root.join(DIR);
    if !dir.is_dir() {
        return Ok(0);
    }
    let invalid =
        |at: &str, message: &str| Diagnostic::project("N104", format!("{at} · {message}"));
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
        let shapes = destination.shapes().expect("validated types");
        for (call, samples) in calls {
            for (sample, found) in samples {
                let at = format!("{file} · {call}.{sample}");
                let Some(spec) = destination.calls.get(&call) else {
                    return Err(invalid(
                        &at,
                        &format!("Name a call declared in [outbound.{name}.calls]."),
                    ));
                };
                if !matches!(found.expect.as_str(), "Answered" | "Refused" | "Unknown")
                    || !(100..=599).contains(&found.status)
                {
                    return Err(invalid(
                        &at,
                        "Set expect to Answered, Refused or Unknown and status from 100 to 599.",
                    ));
                }
                let secret = || {
                    invalid(
                        &at,
                        "Never record a credential or a cookie. Remove that header.",
                    )
                };
                let mut request = Value::Null;
                if let Some(stated) = &found.request {
                    let template = spec.template(&shapes).expect("validated template");
                    let fits = |field: &aiv_transition::Field| match (
                        &field.kind,
                        stated.inputs.get(&field.name),
                    ) {
                        (Kind::String, Some(Value::String(_)))
                        | (Kind::Bool, Some(Value::Bool(_))) => true,
                        (Kind::Int, Some(value)) => value.is_i64(),
                        (Kind::Named(set), Some(Value::String(text))) => {
                            matches!(&shapes[set], Shape::Set(values) if values.contains(text))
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
                        "headers": headers(&stated.headers).ok_or_else(secret)?, "body": stated.body});
                }
                requests.push(
                    json!({"call": format!("{name}.{call}"), "status": found.status,
                    "headers": headers(&found.headers).ok_or_else(secret)?, "body": found.body,
                    "request": request}),
                );
                expected.push((at, found.expect));
            }
        }
    }
    if requests.is_empty() {
        return Ok(0);
    }
    let temp = tempfile::tempdir()?;
    let write = |name: &str, bytes: &[u8]| fs::write(temp.path().join(name), bytes);
    write(
        &format!("{}.erl", outbound::HOST),
        outbound::host(&app.outbound).as_bytes(),
    )?;
    write("samples.escript", RUNNER.as_bytes())?;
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
            issues.push(format!(
                "{at} · expected {expect}, the host decodes {outcome}. {}",
                result["why"].as_str().unwrap_or_default()
            ));
        }
        if let Some(difference) = result["request"].as_str() {
            issues.push(format!("{at} · request · {difference}"));
        }
    }
    if issues.is_empty() {
        return Ok(expected.len());
    }
    let mut diagnostic = Diagnostic::project("N104", issues.join("\n"));
    diagnostic.issues = Some(issues.into());
    Err(diagnostic)
}
