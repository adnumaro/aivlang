//! Make the evidence that a contract rests on: one live exchange with the
//! provider, through the host's own client, written down as it came. This is
//! the only place that writes a recorded origin.
use super::{
    Basis, DOUBLE, Key, May, Role, Trust, approved, doubt, evidence, fill, hold, named, problem,
    quote, refusal, review, say, text, trust,
};
use crate::{Diagnostic, infra::identifier, outbound, runtime};
use aiv_transition::{Kind, Shape, header_name, show::Message};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const RUNNER: &str = include_str!("../../../../runtime/beam/record.escript");

/// A sample in the order that a reader wants. `samples` reads the same keys.
#[derive(Serialize)]
struct Entry {
    origin: String,
    expect: &'static str,
    status: u64,
    body: String,
    #[serde(skip_serializing_if = "Map::is_empty")]
    headers: Map<String, Value>,
    request: Request,
}

#[derive(Serialize)]
struct Request {
    method: Value,
    path: Value,
    body: Value,
    inputs: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    headers: Map<String, Value>,
}

fn table(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn wrong(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U010", why)
}

/// The request may have left, and the project has no recording of it. The provider may
/// have acted, so nobody repeats it without a look there.
fn left(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U024", why)
}

pub fn record(
    root: &Path,
    target: &str,
    given: &[String],
    key: Option<&Path>,
) -> Result<(), Diagnostic> {
    let words: Vec<_> = target.split('.').collect();
    let [name, call, sample] = words[..] else {
        return Err(wrong(
            "Name the destination, the call and the new sample, as aivk contract record gateway.charge.paid.",
        ));
    };
    if !words.iter().all(|word| identifier(word)) {
        return Err(wrong("Use lowercase identifiers in the name of a sample."));
    }
    let parts = named(root, name)?;
    let basis = Basis::draft(root, name, &parts)?;
    let d = &basis.lowered.destination;
    let trust = Trust::here(root)?;
    // This sends, so the rule for a program holds for it. An approval of the
    // contracts is enough. The code that will use them does not run here.
    let approval = match approved(name, &parts) {
        Ok(seal) => {
            // What the program reads of the reply can still change.
            let changes = review::changes(name, &seal, &basis.said).into_iter();
            let changes = changes.filter(|change| change.sends(d) && !change.told);
            let found: Vec<_> = changes
                .map(|c| (c.file, problem("U006", c.line, &c.name, c.why)))
                .collect();
            if found.is_empty() {
                doubt(trust.as_ref(), name, &parts, &seal, &basis.samples, None)?
            } else {
                Err(refusal(found))
            }
        }
        Err(why) => Err(why),
    };
    let may = May::of(&approval, trust.as_ref(), d);
    if may == May::Nothing {
        approval?;
    }
    // Find a key that does not count before anything is sent. Only a signature shows that
    // nobody damaged it.
    let signer = match (key, &trust) {
        (Some(file), Some(trust)) => {
            let key = Key::read(root, file)?;
            trust.sign(Role::Recorder, &key, "aiv/probe/v1", &[])?;
            Some((trust, key))
        }
        (None, None) => None,
        (Some(_), None) => {
            return Err(trust::wrong(
                "Nothing was sent. This environment trusts no key.",
            ));
        }
        (None, Some(_)) => {
            return Err(trust::wrong(
                "Nothing was sent. Where keys are trusted, a trusted recorder records, with --key.",
            ));
        }
    };
    let Some(spec) = d.calls.get(call) else {
        return Err(wrong(format!("{name} has no call of that name.")));
    };
    let title = format!("{call}.{sample}");
    if basis.samples.iter().any(|sample| sample.name == title) {
        return Err(wrong(format!(
            "samples/{name}.toml already has {title}. Nothing was sent. Choose another name."
        )));
    }

    let shapes = d.shapes().expect("validated types");
    let inputs = spec.template(&shapes).expect("validated template").inputs;
    let mut values = BTreeMap::new();
    for item in given {
        let known = item.split_once('=').and_then(|(input, text)| {
            let field = inputs.iter().find(|field| field.name == input)?;
            let value = match &field.kind {
                Kind::String => json!(text),
                Kind::Int => json!(text.parse::<i64>().ok()?),
                Kind::Bool => json!(text.parse::<bool>().ok()?),
                Kind::Named(set) => match &shapes[set] {
                    Shape::Set(texts) if texts.iter().any(|t| t.text == text) => json!(text),
                    _ => return None,
                },
                _ => return None,
            };
            Some((field.name.clone(), value))
        });
        let fresh = known.is_some_and(|(input, value)| values.insert(input, value).is_none());
        if !fresh {
            break;
        }
    }
    if values.len() != inputs.len() || given.len() != inputs.len() {
        return Err(wrong(format!(
            "Nothing was sent. Give each input once, as --input name=value: {}.",
            outbound::typed(&inputs)
        )));
    }
    let secrets: Vec<_> = d.secret_env.iter().map(String::as_str).collect();
    if may == May::Send {
        outbound::present(&secrets)?;
    }

    let temp = tempfile::tempdir()?;
    let write = |file: &str, bytes: &[u8]| fs::write(temp.path().join(file), bytes);
    let host = outbound::host(&BTreeMap::from([(name.to_owned(), d.clone())]), &|_| may);
    write(&format!("{}.erl", outbound::HOST), host.as_bytes())?;
    write("record.escript", RUNNER.as_bytes())?;
    let ordered: Vec<_> = inputs.iter().map(|field| &values[&field.name]).collect();
    let request = json!({"call": format!("{name}.{call}"), "inputs": ordered});
    write("request.json", request.to_string().as_bytes())?;
    let mut allowed = secrets.clone();
    allowed.push(outbound::CA_FILE);
    // Only this process holds the credential. It loads no application module.
    let mut command = aivlang::beam_command("escript", &allowed);
    if may == May::Rehearse {
        command.envs(secrets.iter().map(|name| (name, DOUBLE)));
    }
    command
        .env_remove("ERL_LIBS")
        .env_remove("ERL_FLAGS")
        .arg("record.escript")
        .current_dir(temp.path());
    let out = runtime::held(&mut command)
        .map_err(|e| Diagnostic::project("B001", format!("Could not run escript. {e}")))?;
    let result: Value = fs::read(temp.path().join("results.json"))
        .ok()
        .filter(|_| out.status.success())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| {
            left("The recorder stopped, and the request may have left. Ask the provider before you repeat it.")
        })?;
    if let Some(cause) = result["unsent"].as_str() {
        return Err(wrong(format!(
            "Nothing was sent · {cause}. Nothing was recorded."
        )));
    }
    if let Some(cause) = result["unknown"].as_str() {
        return Err(left(format!(
            "The request left and no whole reply came back · {cause}. The provider may have acted on it. Ask the provider before you repeat it. Nothing was recorded."
        )));
    }
    if result["reflected"] == true || result["binary"] == true {
        let why = if result["reflected"] == true {
            "contains the credential"
        } else {
            "is not text"
        };
        return Err(left(format!(
            "The request left, and the reply {why}. Nothing was recorded. Ask the provider before you repeat it."
        )));
    }

    let status = result["status"].as_u64().unwrap_or(0);
    let has = |list: &[u16]| list.iter().any(|s| u64::from(*s) == status);
    let mut entry = Entry {
        origin: String::new(),
        expect: match (has(&spec.accept), has(&spec.refuse)) {
            (true, _) => "Answered",
            (_, true) => "Refused",
            // The safe reading of a status that nobody has explained.
            _ => "Unknown",
        },
        status,
        body: result["body"].as_str().unwrap_or("").into(),
        headers: table(&result["headers"]),
        request: Request {
            method: result["request"]["method"].clone(),
            path: result["request"]["path"].clone(),
            body: result["request"]["body"].clone(),
            inputs: values,
            headers: table(&result["request"]["headers"]),
        },
    };
    let file = format!("samples/{name}.toml");
    // Whatever stops here comes after the request, also a full disk.
    let mut keep = || -> Result<(), Diagnostic> {
        let written = |entry: &Entry| {
            toml::to_string_pretty(&BTreeMap::from([(call, BTreeMap::from([(sample, entry)]))]))
                .map_err(|e| wrong(format!("Could not write the recording · {e}")))
        };
        // The mark covers the sample as a reader of the file finds it.
        let read: Value =
            toml::from_str(&written(&entry)?).map_err(|_| wrong("Unreadable recording."))?;
        let at = evidence::here(d);
        let time = result["at"].as_str().unwrap_or("");
        let mark = evidence::mark(&at, time, call, &read[call][sample]);
        entry.origin = format!("recorded {at} {time} {mark}");
        let mut signature = None;
        if let Some((trust, key)) = &signer {
            signature = Some(trust.sign(Role::Recorder, key, &trust.recording(name, &mark), &[])?);
            entry.origin += &format!(" {}", key.name);
        }
        let held = hold(root)?;
        let mut text = text(root, &file)?.unwrap_or_default();
        // Somebody else can have recorded while the provider answered.
        let known: Value = toml::from_str(&text).unwrap_or_default();
        if known[call].get(sample).is_some() {
            return Err(wrong(format!("{file} has got {title} from somebody else")));
        }
        if !text.is_empty() {
            text.push_str(if text.ends_with('\n') { "\n" } else { "\n\n" });
        }
        text += &written(&entry)?;
        if let Some(signature) = signature {
            held.put(&trust::sig(&file, &title), signature)?;
        }
        held.put(&file, text)
    };
    keep().map_err(|why| {
        left(format!(
            "The request left, and nothing was recorded · {}. Ask the provider before you repeat it.",
            why.message.trim_end_matches('.')
        ))
    })?;

    say(format!(
        "Recorded {file} · {title} · status {status} · {} bytes · expect {}",
        entry.body.len(),
        entry.expect
    ));
    let names = result["names"].as_array().into_iter().flatten();
    let others: Vec<_> = names
        .filter_map(Value::as_str)
        .filter(|name| !d.keep.iter().any(|kept| kept == name))
        .map(|name| match header_name(name) {
            true => name.to_owned(),
            false => quote(name).to_string(),
        })
        .collect();
    if !others.is_empty() {
        say(format!(
            "Headers that the contract does not keep: {}",
            others.join(", ")
        ));
    }
    say("The reply is stored as it came. Do not commit personal data.");
    // What a recording shows, the Kit writes.
    fill::fill(root, name, Some(&title))
}
