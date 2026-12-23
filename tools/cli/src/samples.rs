//! Compare an outbound contract with recorded provider replies before anything
//! is deployed. The operator keeps them in samples/DESTINATION.toml and states
//! the outcome that the product expects for each. The verdict comes from the
//! generated host module, the same source that the Kit packages. This file
//! reads the samples and reports. It never decodes a reply itself.
use crate::{
    Diagnostic,
    contract::May,
    outbound::{self, Destinations},
    project::Checked,
    runtime,
};
use aiv_core::strings::to_snake_case;
use aiv_transition::{
    Approval, Kind, Shape,
    show::{self, Foreign, Listing, Message, Name, Shown},
    shown,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::Path,
    sync::{Arc, Mutex},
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

/// Text of each file in samples/ by name.
pub type Inputs = BTreeMap<String, String>;

pub fn inputs(root: &Path) -> Result<Inputs, Diagnostic> {
    let dir = root.join(DIR);
    let mut files = Inputs::new();
    match fs::metadata(&dir) {
        Ok(found) if found.is_dir() => {}
        Ok(_) => {
            return Err(invalid(
                DIR,
                "Keep recorded replies in a directory, as samples/name.toml.",
            ));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(files),
        Err(_) => return Err(invalid(DIR, "The Kit cannot read this directory.")),
    }
    let unreadable = |_| invalid(DIR, "The Kit cannot read this directory.");
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .and_then(Iterator::collect::<Result<_, _>>)
        .map_err(unreadable)?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".DS_Store" {
            continue;
        }
        if entry.path().is_dir() {
            return Err(invalid(file(&name), NAMED));
        }
        // A pipe or a device never ends.
        match fs::metadata(entry.path()) {
            Ok(found) if !found.is_file() => {
                return Err(invalid(file(&name), "Expected a regular file."));
            }
            Ok(found) if found.len() > MOST => return Err(invalid(file(&name), LARGE)),
            Ok(_) => {}
            Err(_) => return Err(invalid(file(&name), "Expected a regular file.")),
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|_| invalid(file(&name), "The Kit cannot read this file as UTF-8 text."))?;
        files.insert(name, text);
    }
    Ok(files)
}

/// The replies of one destination. Ten of the largest `max_bytes`, 1 MiB, fit if
/// every byte of them is escaped, since `\u0001` takes six. Of plain ones 63 fit.
const MOST: u64 = 64 << 20;
const LARGE: &str = "This file has more than 64 MiB. Record fewer or smaller replies.";

const NAMED: &str =
    "Name each file after a destination declared in [outbound.name], as samples/name.toml.";

/// How many replies a file records. The comparison reports a file that does not
/// parse.
pub fn count(text: &str) -> usize {
    let calls: Option<BTreeMap<String, BTreeMap<String, toml::Value>>> = toml::from_str(text).ok();
    calls.map_or(0, |calls| calls.values().map(BTreeMap::len).sum())
}

/// `samples/shop.toml`, or a quoted name that says no more than it has to.
fn file(name: &str) -> Shown {
    let word = |c: u8| c.is_ascii_alphanumeric() || b"._-".contains(&c);
    if name.len() <= 72 && name.bytes().all(word) {
        shown![DIR, "/", Name(name)]
    } else {
        let start: String = name.chars().take(32).collect();
        shown![
            DIR,
            "/",
            Foreign(&start),
            if start == name { "" } else { "…" }
        ]
    }
}

/// A name that needs no quotes in TOML. Nothing else is printed as a name.
fn bare(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn invalid(at: impl Into<Shown>, message: impl Into<Shown>) -> Diagnostic {
    Diagnostic::project("N104", shown![at.into(), " · ", message.into()])
}

/// What the recorded replies showed about the declaration.
#[derive(Default)]
pub struct Replies {
    /// The outcome of each sample with its cause.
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

/// What an operator reads: every value of every reply, also of one that fails.
/// The line for the manifest follows only if none does, and nothing else
/// prints it. A refusal that did would hand the author the way past itself.
pub fn review(root: &Path, app: &Checked) -> Result<(), Diagnostic> {
    let files = inputs(root)?;
    let (replies, issues) = compare(&files, &app.outbound, false)?;
    let mut list = Listing::default();
    for (name, destination) in &app.outbound {
        let Some(content) = files.get(&format!("{name}.toml")) else {
            continue;
        };
        let count = replies.of(name).count();
        list.line(shown![
            DIR,
            "/",
            Name(name),
            ".toml · recorded replies: ",
            count
        ]);
        list.append(&replies.shown[name]);
        let silent = replies
            .silent
            .iter()
            .filter_map(|answer| answer.strip_prefix(name.as_str()));
        for answer in silent.filter_map(|answer| answer.strip_prefix('.')) {
            list.line(shown!["  ", Name(answer), " · no recorded reply"]);
        }
        if !issues.is_empty() {
            continue;
        }
        if destination.constructors.is_some() {
            // A contract file declares it, and nobody states anything by hand.
            list.line(shown![
                "An operator approves these replies with aivk contract seal ",
                Name(name),
                " --key FILE."
            ]);
            continue;
        }
        let digest = runtime::shape_id(content);
        list.line(match &destination.samples {
            Some(Approval::Stated(old)) if old.replies == count && old.sha256 == digest => {
                list.line("aiv.toml states this file.".into());
                continue;
            }
            Some(Approval::Stated(old)) => {
                shown![
                    "aiv.toml states another file, recorded replies: ",
                    old.replies
                ]
            }
            Some(Approval::Earlier(old)) if *old == digest => {
                "aiv.toml states this file in the form of an earlier Kit.".into()
            }
            Some(Approval::Earlier(_)) => {
                "aiv.toml states another file in the form of an earlier Kit.".into()
            }
            None => "aiv.toml states no replies.".into(),
        });
        list.line("An operator who has read every value above states this file in".into());
        list.line(shown!["[outbound.", Name(name), "]:"]);
        list.whole(shown![
            "samples = { replies = ",
            count,
            ", sha256 = \"",
            Name(&digest),
            "\" }"
        ]);
    }
    if list.is_empty() {
        return Err(invalid(
            DIR,
            "Record at least one reply in samples/name.toml.",
        ));
    }
    show::list(&list);
    refuse(issues)
}

fn refuse(issues: Vec<Shown>) -> Result<(), Diagnostic> {
    if issues.is_empty() {
        return Ok(());
    }
    let mut diagnostic = Diagnostic::project("N104", Message::lines(&issues));
    diagnostic.issues = Some(issues.into_iter().map(Message::from).collect());
    Err(diagnostic)
}

/// Every part of one sample that can change a verdict. Two samples that differ
/// in one of them never give the same lines.
fn show(
    list: &mut Listing,
    name: &str,
    found: &Sample,
    headers: &BTreeMap<String, String>,
    result: &Value,
    rows: impl Iterator<Item = Result<Value, Diagnostic>>,
) -> Result<(), Diagnostic> {
    let outcome = result["outcome"].as_str().unwrap_or_default();
    let mut title = vec![shown!["  ", Name(name), " · ", Name(outcome)]];
    if !outcome.starts_with(&found.expect) {
        title.push(shown![" · expected ", Name(&found.expect)]);
    }
    if outcome.starts_with("Unknown") {
        // The cause belongs to what is approved.
        title.push(shown![" · ", Shown::parts(&result["why"])]);
    }
    list.line(Shown::join(title));
    list.line(shown!["    HTTP ", found.status]);
    for (name, value) in headers {
        list.line(shown!["    header ", Name(name), " = ", Foreign(value)]);
    }
    // A reply can have 500,000 values, so each is gone before the next.
    for field in rows {
        let field = field?;
        let place = match field["path"].as_array() {
            Some(steps) if steps.is_empty() => "JSON body".into(),
            Some(steps) => Shown::place(steps),
            None => "text body".into(),
        };
        let value = match (field["text"].as_str(), field["number"].as_str()) {
            (Some(text), _) => Foreign(text).into(),
            (_, Some(digits)) => Shown::number(digits),
            _ => Name(field["word"].as_str().unwrap_or_default()).into(),
        };
        let mark = match field["mark"].as_str() {
            Some("unread") => " · not read",
            Some("absent") => " · read as absent",
            _ => "",
        };
        list.line(shown!["    ", place, " = ", value, mark]);
    }
    let Some(request) = &found.request else {
        return Ok(());
    };
    for (name, input) in &request.inputs {
        let value = input
            .as_str()
            .map_or_else(|| Shown::json(input), |text| Foreign(text).into());
        list.line(shown!["    request input ", Name(name), " = ", value]);
    }
    // Both sides of a difference, because the refusal names only the part.
    let sent = |name: &Value, stated: &str| match name.as_str() {
        Some(sent) if sent != stated && !result["request"].is_null() => {
            shown![" · the host sends ", Foreign(sent)]
        }
        None if !result["request"].is_null() => " · the host sends nothing there".into(),
        _ => "".into(),
    };
    for (name, value) in &request.headers {
        let sent = sent(
            &result["built"]["headers"][name.to_ascii_lowercase()],
            value,
        );
        list.line(shown![
            "    request header ",
            Name(name),
            " = ",
            Foreign(value),
            sent
        ]);
    }
    for (name, part) in [
        ("method", &request.method),
        ("path", &request.path),
        ("body", &request.body),
    ] {
        if let Some(part) = part {
            let sent = sent(&result["built"][name], part);
            list.line(shown!["    request ", name, " = ", Foreign(part), sent]);
        }
    }
    Ok(())
}

/// Compare every sample with the declaration. The manifest states each sample
/// file, so a sample cannot be edited or removed without a change that the
/// operator approves. Without samples no BEAM is started.
///
/// It takes no checked project, because it says nothing about the sources and
/// they say nothing about it.
pub fn check(files: &Inputs, declared: &Destinations) -> Result<Replies, Diagnostic> {
    let (replies, issues) = compare(files, declared, true)?;
    refuse(issues)?;
    Ok(replies)
}

/// The replies and what is wrong with them.
fn compare(
    files: &Inputs,
    declared: &Destinations,
    approved: bool,
) -> Result<(Replies, Vec<Shown>), Diagnostic> {
    let mut silent: BTreeSet<_> = declared
        .iter()
        .flat_map(|(name, to)| to.calls.iter().map(move |(call, spec)| (name, call, spec)))
        .flat_map(|(name, call, spec)| {
            let statuses = spec.accept.iter().chain(&spec.refuse);
            statuses.map(move |status| format!("{name}.{call} {status}"))
        })
        .collect();
    for (name, destination) in declared {
        let wanted = format!("{name}.toml");
        if destination.samples.is_some() && !files.contains_key(&wanted) {
            return Err(invalid(
                file(&wanted),
                shown![
                    "[outbound.",
                    Name(name),
                    "] states recorded replies and this file is missing. Restore it."
                ],
            ));
        }
    }
    let mut expected = Vec::new();
    let mut requests = Vec::new();
    for (name, text) in files {
        let file = file(name);
        let name = name.strip_suffix(".toml");
        // An unmatched file would never be compared. Refuse it instead.
        let Some((name, destination)) = name.and_then(|n| Some((n, declared.get(n)?))) else {
            return Err(invalid(file, NAMED));
        };
        let refused =
            |why: &'static str| invalid(file.clone(), shown!["[outbound.", Name(name), "] ", why]);
        let unstated = || {
            refused(
                "does not state this file. Restore the approved one. An operator reviews a new recording with aivk inspect --samples.",
            )
        };
        let digest = runtime::shape_id(text);
        let stated = match &destination.samples {
            Some(Approval::Stated(stated)) => Some(stated),
            Some(Approval::Earlier(old)) if approved => {
                return Err(refused(if *old == digest {
                    "states this file in the form of an earlier Kit, which held only a digest. The form now also holds the number of replies. An operator reviews the file and gets the new line with aivk inspect --samples."
                } else {
                    "states another file, in the form of an earlier Kit, which held only a digest. Restore the approved file. An operator reviews a new recording with aivk inspect --samples."
                }));
            }
            _ => None,
        };
        if approved && stated.is_none_or(|stated| stated.sha256 != digest) {
            return Err(unstated());
        }
        // A serde message can quote a value. Report only where it is.
        let calls: BTreeMap<String, BTreeMap<String, Sample>> =
            toml::from_str(text).map_err(|error| {
                let line = error
                    .span()
                    .map_or(1, |span| crate::position(text, span.start).0);
                invalid(
                    file.clone(),
                    shown![
                        "Write each sample as [call.name] with expect, status, headers, body and an optional [call.name.request] with inputs, method, path, headers and body. See line ",
                        line,
                        "."
                    ],
                )
            })?;
        if calls.is_empty() {
            return Err(invalid(file, "Record at least one reply."));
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
                file,
                "Name each call and each sample with up to 64 letters, digits, _ or -.",
            ));
        }
        for (call, samples) in calls {
            let at = shown![file.clone(), " · ", Name(&call)];
            let Some(spec) = destination.calls.get(&call) else {
                return Err(invalid(
                    at,
                    shown!["Name a call declared in [outbound.", Name(name), ".calls]."],
                ));
            };
            if samples.is_empty() {
                return Err(invalid(
                    at,
                    "Record at least one reply or remove the table.",
                ));
            }
            for (sample, found) in samples {
                let at = shown![at.clone(), ".", Name(&sample)];
                if !matches!(found.expect.as_str(), "Answered" | "Refused" | "Unknown")
                    || !(100..=599).contains(&found.status)
                {
                    return Err(invalid(
                        at.clone(),
                        "Set expect to Answered, Refused or Unknown and status from 100 to 599.",
                    ));
                }
                let lines = |found| headers(found).map_err(|message| invalid(at.clone(), message));
                let reply = lines(&found.headers)?;
                // The body is text, so it cannot be what such a provider sent.
                if reply
                    .get("content-encoding")
                    .is_some_and(|coding| !coding.eq_ignore_ascii_case("identity"))
                {
                    return Err(invalid(
                        at.clone(),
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
                            at.clone(),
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
                            at.clone(),
                            shown![
                                "Give request.inputs exactly these values: ",
                                Name(&outbound::typed(&template.inputs)),
                                ". Write a closed set as its text."
                            ],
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
        let replies = Replies {
            silent,
            ..Default::default()
        };
        return Ok((replies, Vec::new()));
    }
    // A line for each reply, then one about all of them or only the reason to stop.
    let mut asked = json!({"list": !approved}).to_string();
    for request in requests {
        asked = asked + "\n" + &request.to_string();
    }
    let observed = observe(declared, asked)?;
    let incomplete = || Diagnostic::project("B002", "samples.escript left no complete result.");
    let read = |text| serde_json::from_str::<Value>(text).map_err(|_| incomplete());
    let (results, end) = observed.rsplit_once('\n').unwrap_or(("", &observed));
    let end = read(end)?;
    if let Some(stopped) = end.get("stopped") {
        let own = stopped.as_u64().and_then(|i| expected.get(i as usize));
        let at = own.map_or(DIR.into(), |(at, ..)| at.clone());
        return Err(invalid(
            at,
            match end["why"].as_str() {
                Some("time") => {
                    "The comparison of these replies takes more than two minutes. Record fewer or smaller ones."
                }
                Some("listing") => {
                    "With this reply the list of values takes more than 128 MB. Record fewer or smaller ones."
                }
                _ => {
                    "Reading this takes more than 256 MB of memory. Record fewer or smaller replies."
                }
            },
        ));
    }
    let unseen = end["unseen"].as_array().ok_or_else(incomplete)?;
    let mut lines = results.lines();
    let mut issues = Vec::new();
    let mut landed = BTreeMap::new();
    let mut shown = BTreeMap::<String, Listing>::new();
    for (at, name, sample, found, reply) in &expected {
        let result = &read(lines.next().ok_or_else(incomplete)?)?;
        let rows = result["rows"].as_u64().ok_or_else(incomplete)?;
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
            lines.by_ref().take(rows as usize).map(read),
        )?;
        // The cause in brackets belongs to the report. Only the outcome is expected.
        if outcome.split('(').next() != Some(expect.as_str()) {
            issues.push(shown![
                at.clone(),
                " · expected ",
                Name(expect),
                ", the host decodes ",
                Name(outcome),
                ". ",
                Shown::parts(&result["why"])
            ]);
        }
        landed.insert(at.to_string(), outcome.into());
        if !result["request"].is_null() {
            let difference = Shown::parts(&result["request"]);
            issues.push(shown![at.clone(), " · request · ", difference]);
        }
    }
    if lines.next().is_some() {
        return Err(incomplete());
    }
    // A required field that no reply has fails above. These would pass, and the
    // program would read them as absent.
    for claim in unseen {
        let text = |name: &str| claim[name].as_str().unwrap_or_default();
        let (destination, tag) = (text("destination"), text("type"));
        // In a contract such a field is marked as a claim, and an approver
        // decides on it.
        if declared[destination].constructors.is_some() {
            continue;
        }
        let mut types = declared[destination].types.keys();
        let name = types.find(|name| to_snake_case(name) == tag);
        issues.push(shown![
            file(&format!("{destination}.toml")),
            " · ",
            Name(name.map_or(tag, |name| name)),
            " · ",
            Shown::parts(&claim["why"])
        ]);
    }
    let replies = Replies {
        landed,
        silent,
        shown,
    };
    Ok((replies, issues))
}

/// Run the samples through the generated host module. A command can check
/// many candidates of one project, and none of them changes the samples or the
/// declaration, so the last answer is kept.
fn observe(declared: &Destinations, requests: String) -> Result<Arc<String>, Diagnostic> {
    static LAST: Mutex<Option<(String, String, Arc<String>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let host = outbound::host(declared, &|_| May::Send);
    if let Some((module, asked, answer)) = &*last
        && (module, asked) == (&host, &requests)
    {
        return Ok(answer.clone());
    }
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let temp = builder.tempdir()?;
    for (name, text) in [
        (&*format!("{}.erl", outbound::HOST), &*host),
        ("samples.escript", RUNNER),
        ("ssl.erl", SOCKET),
        ("request.json", &requests),
    ] {
        fs::write(temp.path().join(name), text)?;
    }
    runtime::beam("escript", true, temp.path(), &["samples.escript".into()])?;
    let read = |name| fs::read_to_string(temp.path().join(name));
    let answer = Arc::new(read("stopped.json").or_else(|_| read("results.json"))?);
    *last = Some((host, requests, answer.clone()));
    Ok(answer)
}
