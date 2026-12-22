//! Compare an outbound contract with recorded provider replies before anything
//! is deployed. The operator keeps them in samples/DESTINATION.toml and states
//! the outcome that the product expects for each. The verdict comes from the
//! generated host module, the same source that the Kit packages. This file
//! reads the samples and reports. It never decodes a reply itself.
use crate::{
    Diagnostic,
    outbound::{self, Destinations},
    project::Checked,
    runtime,
    show::{Foreign, Listing},
};
use aiv_core::strings::to_snake_case;
use aiv_transition::{Approval, Kind, Shape};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::Mutex,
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

/// Text of each file in samples/ by name.
pub type Inputs = BTreeMap<String, String>;

pub fn inputs(root: &Path) -> Result<Inputs, Diagnostic> {
    let dir = root.join(DIR);
    let mut files = Inputs::new();
    if !dir.exists() {
        return Ok(files);
    }
    if !dir.is_dir() {
        return Err(invalid(
            DIR,
            "Keep recorded replies in a directory, as samples/name.toml.",
        ));
    }
    let mut entries: Vec<_> = fs::read_dir(&dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".DS_Store" {
            continue;
        }
        let at = format!("{DIR}/{}", Foreign(&name));
        if entry.path().is_dir() {
            return Err(invalid(&at, NAMED));
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|_| invalid(&at, "The Kit cannot read this file as UTF-8 text."))?;
        files.insert(name, text);
    }
    Ok(files)
}

const NAMED: &str =
    "Name each file after a destination declared in [outbound.name], as samples/name.toml.";

/// A name that needs no quotes in TOML. Nothing else is printed as a name.
fn bare(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn invalid(at: &str, message: &str) -> Diagnostic {
    Diagnostic::project("N104", format!("{at} · {message}"))
}

/// What the recorded replies showed about the declaration.
#[derive(Default)]
pub struct Replies {
    /// The outcome of each sample, which is the expected one, with its cause.
    pub landed: BTreeMap<String, String>,
    /// Each declared answer, as a call and a status, that no sample exercised.
    /// Nothing has shown that its type is true.
    pub silent: BTreeSet<String>,
    /// What an operator reads before approving, by destination.
    shown: BTreeMap<String, Listing>,
}

impl Replies {
    fn of(&self, destination: &str) -> impl Iterator<Item = &String> {
        let file = format!("{DIR}/{destination}.toml · ");
        self.landed.keys().filter(move |at| at.starts_with(&file))
    }

    pub fn report(&self, app: &Checked, info: &mut Value) {
        if !app.outbound.is_empty() {
            // An expected Unknown passes for any cause, so say which one it was.
            let unknown = self.landed.iter().filter(|(_, o)| o.starts_with("Unknown"));
            info["samples"] = json!(self.landed.len());
            info["answers_without_samples"] = json!(self.silent);
            info["unknown_samples"] = json!(unknown.collect::<BTreeMap<_, _>>());
        }
    }
}

/// What an operator approves: every value of every reply, and only then the
/// line for the manifest. This is the only place that prints it. A refusal
/// that did would hand the author the way past itself.
pub fn review(root: &Path, app: &Checked) -> Result<Listing, Diagnostic> {
    let files = inputs(root)?;
    let replies = compare(&files, &app.outbound, false)?;
    let mut list = Listing::default();
    for (name, destination) in &app.outbound {
        let Some(content) = files.get(&format!("{name}.toml")) else {
            continue;
        };
        let count = replies.of(name).count();
        let name = Foreign(name);
        list.line([
            "samples/".into(),
            name.into(),
            ".toml · recorded replies: ".into(),
            count.into(),
        ]);
        list.append(&replies.shown[name.0]);
        let silent = replies
            .silent
            .iter()
            .filter_map(|answer| answer.strip_prefix(name.0));
        for answer in silent.filter_map(|answer| answer.strip_prefix('.')) {
            list.line([
                "  ".into(),
                Foreign(answer).into(),
                " · no recorded reply".into(),
            ]);
        }
        let digest = runtime::shape_id(content);
        match &destination.samples {
            Some(Approval::Stated(old)) if old.replies == count && old.sha256 == digest => {
                list.line(["aiv.toml states this file.".into()]);
                continue;
            }
            Some(Approval::Stated(old)) => {
                let old = old.replies.into();
                list.line([
                    "aiv.toml states another file, recorded replies: ".into(),
                    old,
                ]);
            }
            Some(Approval::Earlier(old)) if *old == digest => {
                list.line(["aiv.toml states this file in the form of an earlier Kit.".into()]);
            }
            Some(Approval::Earlier(_)) => {
                list.line(["aiv.toml states another file in the form of an earlier Kit.".into()]);
            }
            None => list.line(["aiv.toml states no replies.".into()]),
        }
        list.line([
            "An operator who has read every value above states this file in [outbound.".into(),
            name.into(),
            "]:".into(),
        ]);
        list.line([
            "samples = { replies = ".into(),
            count.into(),
            ", sha256 = \"".into(),
            Foreign(&digest).into(),
            "\" }".into(),
        ]);
    }
    if list.is_empty() {
        return Err(invalid(
            DIR,
            "Record at least one reply in samples/name.toml.",
        ));
    }
    Ok(list)
}

/// Every part of one sample that can change a verdict. Two samples that differ
/// in one of them never give the same lines. Values are JSON, so a quote or a
/// line break inside one cannot look like the end of it.
fn show(list: &mut Listing, name: &str, found: &Sample, headers: &Value, result: &Value) {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let (outcome, why) = (text(&result["outcome"]), text(&result["why"]));
    let (name, outcome) = (Foreign(name).into(), Foreign(&outcome).into());
    if found.expect == "Unknown" {
        // The cause belongs to what is approved.
        list.line([
            "  ".into(),
            name,
            " · ".into(),
            outcome,
            " · ".into(),
            Foreign(&why).into(),
        ]);
    } else {
        list.line(["  ".into(), name, " · ".into(), outcome]);
    }
    list.line(["    HTTP ".into(), usize::from(found.status).into()]);
    let mut value = |label: &'static str, name: &str, value: &str, mark: &'static str| {
        list.line([
            label.into(),
            Foreign(name).into(),
            " = ".into(),
            Foreign(value).into(),
            mark.into(),
        ]);
    };
    for (name, line) in headers.as_object().into_iter().flatten() {
        value("    header ", name, &line.to_string(), "");
    }
    for field in result["fields"].as_array().into_iter().flatten() {
        let mark = match field["mark"].as_str() {
            Some("unread") => " · not read",
            Some("absent") => " · read as absent",
            _ => "",
        };
        value("    ", &text(&field["path"]), &text(&field["value"]), mark);
    }
    let Some(request) = &found.request else {
        return;
    };
    for (name, input) in &request.inputs {
        value("    request input ", name, &input.to_string(), "");
    }
    for (name, line) in &request.headers {
        value("    request header ", name, &json!(line).to_string(), "");
    }
    for (name, part) in [
        ("method", &request.method),
        ("path", &request.path),
        ("body", &request.body),
    ] {
        if let Some(part) = part {
            value("    request ", name, &json!(part).to_string(), "");
        }
    }
}

/// Compare every sample with the declaration. The manifest states each sample
/// file, so a sample cannot be edited or removed without a change that the
/// operator approves. Without samples no BEAM is started.
///
/// It takes no checked project, because it says nothing about the sources and
/// they say nothing about it.
pub fn check(files: &Inputs, declared: &Destinations) -> Result<Replies, Diagnostic> {
    compare(files, declared, true)
}

fn compare(files: &Inputs, declared: &Destinations, approved: bool) -> Result<Replies, Diagnostic> {
    let mut silent: BTreeSet<_> = declared
        .iter()
        .flat_map(|(name, to)| to.calls.iter().map(move |(call, spec)| (name, call, spec)))
        .flat_map(|(name, call, spec)| {
            let statuses = spec.accept.iter().chain(&spec.refuse);
            statuses.map(move |status| format!("{name}.{call} {status}"))
        })
        .collect();
    for (name, destination) in declared {
        if destination.samples.is_some() && !files.contains_key(&format!("{name}.toml")) {
            return Err(invalid(
                &format!("{DIR}/{name}.toml"),
                &format!(
                    "[outbound.{name}] states recorded replies and this file is missing. Restore it."
                ),
            ));
        }
    }
    let mut expected = Vec::new();
    let mut requests = Vec::new();
    for (name, text) in files {
        let file = format!("{DIR}/{}", Foreign(name));
        let name = name.strip_suffix(".toml");
        // An unmatched file would never be compared. Refuse it instead.
        let Some((name, destination)) = name.and_then(|n| Some((n, declared.get(n)?))) else {
            return Err(invalid(&file, NAMED));
        };
        let unstated = || {
            invalid(
                &file,
                &format!(
                    "[outbound.{name}] does not state this file. Restore the approved one. An operator reviews a new recording with aivk inspect --samples."
                ),
            )
        };
        let stated = match &destination.samples {
            Some(Approval::Stated(stated)) => Some(stated),
            Some(Approval::Earlier(_)) if approved => {
                return Err(invalid(
                    &file,
                    &format!(
                        "[outbound.{name}] states this file in the form of an earlier Kit, which held only a digest. The form now also holds the number of replies. An operator reviews the file and gets the new line with aivk inspect --samples."
                    ),
                ));
            }
            _ => None,
        };
        if approved && stated.is_none_or(|stated| stated.sha256 != runtime::shape_id(text)) {
            return Err(unstated());
        }
        // A serde message can quote a value. Report only where it is.
        let calls: BTreeMap<String, BTreeMap<String, Sample>> =
            toml::from_str(text).map_err(|error| {
                let line = error
                    .span()
                    .map_or(1, |span| crate::position(text, span.start).0);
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
        let count: usize = calls.values().map(BTreeMap::len).sum();
        if approved && stated.is_none_or(|stated| stated.replies != count) {
            return Err(unstated());
        }
        let shapes = destination.shapes().expect("validated types");
        // A name draws the lines that approve it. Refuse one that could draw more.
        if !calls
            .iter()
            .all(|(call, samples)| bare(call) && samples.keys().all(|name| bare(name)))
        {
            return Err(invalid(
                &file,
                "Name each call and each sample with up to 64 letters, digits, _ or -.",
            ));
        }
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
                let reply = json!(reply);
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
                        "headers": lines(&stated.headers)?, "body": stated.body});
                }
                requests.push(
                    json!({"call": format!("{name}.{call}"), "status": found.status,
                    "headers": &reply, "body": &found.body,
                    "request": request}),
                );
                expected.push((at, name, format!("{call}.{sample}"), found, reply));
            }
        }
    }
    if requests.is_empty() {
        return Ok(Replies {
            silent,
            ..Default::default()
        });
    }
    let observed = observe(declared, &json!(requests))?;
    let results = observed["samples"]
        .as_array()
        .filter(|results| results.len() == expected.len())
        .ok_or_else(|| Diagnostic::project("B002", "samples.escript left no complete result."))?;
    let mut issues = Vec::new();
    let mut landed = BTreeMap::new();
    let mut shown = BTreeMap::<String, Listing>::new();
    for ((at, name, sample, found, reply), result) in expected.iter().zip(results) {
        let expect = &found.expect;
        let outcome = result["outcome"].as_str().unwrap_or_default();
        if outcome == "Answered" || outcome == "Refused" {
            let call = sample.split('.').next().unwrap_or_default();
            silent.remove(&format!("{name}.{call} {}", found.status));
        }
        show(
            shown.entry(name.to_string()).or_default(),
            sample,
            found,
            reply,
            result,
        );
        // The cause in brackets belongs to the report. Only the outcome is expected.
        if outcome.split('(').next() != Some(expect.as_str()) {
            issues.push(format!(
                "{at} · expected {expect}, the host decodes {outcome}. {}",
                result["why"].as_str().unwrap_or_default()
            ));
        }
        landed.insert(at.clone(), outcome.into());
        if let Some(difference) = result["request"].as_str() {
            issues.push(format!("{at} · request · {difference}"));
        }
    }
    // A required field that no reply has fails above. These would pass, and the
    // program would read them as absent.
    for claim in observed["unseen"].as_array().into_iter().flatten() {
        let text = |name: &str| claim[name].as_str().unwrap_or_default();
        let (destination, tag) = (text("destination"), text("type"));
        let mut types = declared[destination].types.keys();
        let name = types.find(|name| to_snake_case(name) == tag);
        issues.push(format!(
            "{DIR}/{destination}.toml · {} · {}",
            name.map_or(tag, |name| name),
            text("why")
        ));
    }
    if issues.is_empty() {
        return Ok(Replies {
            landed,
            silent,
            shown,
        });
    }
    let mut diagnostic = Diagnostic::project("N104", issues.join("\n"));
    diagnostic.issues = Some(issues.into());
    Err(diagnostic)
}

/// Run the samples through the generated host module. A command can check
/// many candidates of one project, and none of them changes the samples or the
/// declaration, so the last answer is kept.
fn observe(declared: &Destinations, requests: &Value) -> Result<Value, Diagnostic> {
    static LAST: Mutex<Option<(String, String, Value)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (host, requests) = (outbound::host(declared), requests.to_string());
    if let Some((module, asked, answer)) = &*last
        && (module, asked) == (&host, &requests)
    {
        return Ok(answer.clone());
    }
    let temp = tempfile::tempdir()?;
    for (name, text) in [
        (&*format!("{}.erl", outbound::HOST), &*host),
        ("samples.escript", RUNNER),
        ("ssl.erl", SOCKET),
        ("request.json", &requests),
    ] {
        fs::write(temp.path().join(name), text)?;
    }
    runtime::beam("escript", true, temp.path(), &["samples.escript".into()])?;
    let answer: Value = serde_json::from_slice(&fs::read(temp.path().join("results.json"))?)
        .map_err(|_| Diagnostic::project("B002", "samples.escript left no complete result."))?;
    *last = Some((host, requests, answer.clone()));
    Ok(answer)
}
