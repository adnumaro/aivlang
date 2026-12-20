//! JSONL observation profile v1 for the guarded document host.
//! The observer supplies the verdict and the exact projection. This module
//! compares evidence. It does not evaluate the application's access rules.
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    ReceiptConflict,
    Invalid,
    Unsupported,
    Inconclusive,
    Mismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum History {
    Unchanged,
    Appended { revision: i64 },
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    Commit,
    Replay,
    Denied,
    Value,
    Absent,
    Applied { member: bool },
}

pub struct Case {
    pub id: String,
    pub steps: Vec<Step>,
}

pub struct Step {
    pub actor: String,
    pub request: Value,
    pub expected: Expect,
    of: Option<usize>,
    fields: Option<Vec<String>>,
}

// serde_json::Value alone would silently keep the last of two equal keys.
// Check every map, including nested documents and escaped spellings.
struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Json;
        impl<'de> Visitor<'de> for Json {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON without duplicate keys")
            }
            fn visit_bool<E>(self, x: bool) -> Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_unit<E>(self) -> Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
            fn visit_f64<E>(self, x: f64) -> Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_i64<E>(self, x: i64) -> Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_u64<E>(self, x: u64) -> Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_str<E>(self, x: &str) -> Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Unique, A::Error> {
                let mut out = Vec::new();
                while let Some(Unique(x)) = a.next_element()? {
                    out.push(x);
                }
                Ok(Unique(Value::Array(out)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Unique, A::Error> {
                let mut out = Map::new();
                while let Some((key, Unique(x))) = m.next_entry::<String, Unique>()? {
                    if out.insert(key, x).is_some() {
                        return Err(serde::de::Error::custom("duplicate key"));
                    }
                }
                Ok(Unique(Value::Object(out)))
            }
        }
        d.deserialize_any(Json)
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice::<Unique>(bytes)
        .map(|v| v.0)
        .map_err(|_| Error::Invalid)
}

fn exact(value: &Value, keys: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|o| o.len() == keys.len() && keys.iter().all(|k| o.contains_key(*k)))
}

fn label(v: &Value) -> Result<&str, Error> {
    v.as_str()
        .filter(|s| {
            (1..=128).contains(&s.len())
                && s.as_bytes()[0].is_ascii_alphanumeric()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
        .ok_or(Error::Invalid)
}

fn identifier(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        (1..=128).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
    })
}

pub fn parse(input: &[u8]) -> Result<Vec<Case>, Error> {
    let text = std::str::from_utf8(input).map_err(|_| Error::Invalid)?;
    let mut ids = BTreeSet::new();
    let mut cases = Vec::new();
    for line in text.lines() {
        let row = decode(line.as_bytes())?;
        let id = label(&row["case"])?;
        let raw = row["steps"].as_array().ok_or(Error::Invalid)?;
        if !exact(&row, &["case", "why", "steps"])
            || !ids.insert(id.to_owned())
            || row["why"].as_str().is_none_or(|s| s.trim().is_empty())
            || raw.is_empty()
        {
            return Err(Error::Invalid);
        }
        let mut steps = Vec::new();
        for item in raw {
            steps.push(step(item, &steps)?);
        }
        cases.push(Case {
            id: id.into(),
            steps,
        });
    }
    if cases.is_empty() {
        return Err(Error::Invalid);
    }
    Ok(cases)
}

const DOCUMENT: [&str; 3] = ["status", "title", "content"];

fn step(raw: &Value, prior: &[Step]) -> Result<Step, Error> {
    use Expect::*;
    let action = raw["do"].as_str().ok_or(Error::Invalid)?;
    if matches!(action, "grant" | "revoke") {
        if !exact(raw, &["do", "as", "key", "role", "expect"])
            || raw["expect"] != "applied"
            || !identifier(&raw["key"])
        {
            return Err(Error::Invalid);
        }
        let actor = label(&raw["as"])?;
        let role = label(&raw["role"])?;
        if actor != "reader"
            || role != "member"
            || !matches!(raw["key"].as_str(), Some("a" | "b" | "c"))
        {
            return Err(Error::Unsupported);
        }
        // Every fixture starts with reader as a member of each record.
        // Reject no-ops before any external actions, independently per key.
        let previous = prior
            .iter()
            .rev()
            .find_map(|s| match s.expected {
                Applied { member } if s.request["key"] == raw["key"] => Some(member),
                _ => None,
            })
            .unwrap_or(true);
        let member = action == "grant";
        if member == previous {
            return Err(Error::Invalid);
        }
        return Ok(Step {
            actor: actor.to_owned(),
            request: json!({"key":raw["key"]}),
            expected: Applied { member },
            of: None,
            fields: None,
        });
    }
    if !matches!(action, "read" | "write" | "publish") {
        return Err(Error::Unsupported);
    }
    let expected = match raw["expect"].as_str().ok_or(Error::Invalid)? {
        "commit" => Commit,
        "replay" => Replay,
        "value" => Value,
        "absent" => Absent,
        "denied" => Denied,
        _ => return Err(Error::Unsupported),
    };
    let actor = label(&raw["as"])?.to_owned();
    if !identifier(&raw["key"]) {
        return Err(Error::Invalid);
    }
    let mut keys = vec!["do", "as", "key", "expect"];
    let mut request = json!({"key":raw["key"]});
    if action == "read" {
        if matches!(expected, Commit | Replay) {
            return Err(Error::Invalid);
        }
    } else {
        keys.extend(["id", "version"]);
        let version = raw["version"].as_i64().ok_or(Error::Invalid)?;
        if matches!(expected, Value | Absent)
            || !identifier(&raw["id"])
            || !(0..i64::MAX).contains(&version)
        {
            return Err(Error::Invalid);
        }
        request["id"] = raw["id"].clone();
        request["version"] = version.into();
        if action == "write" {
            keys.push("value");
            let doc = &raw["value"];
            if !exact(doc, &DOCUMENT)
                || !doc["title"].is_string()
                || !doc["content"].is_string()
                || !matches!(doc["status"].as_str(), Some("Draft" | "Published"))
            {
                return Err(Error::Invalid);
            }
            request["value"] = doc.clone();
        } else {
            // A publication carries no replacement document on the wire.
            if version == 0 {
                return Err(Error::Invalid);
            }
            request["publish"] = true.into();
        }
        if expected == Commit
            && prior
                .iter()
                .any(|s| s.expected == Commit && s.request["id"] == raw["id"])
        {
            return Err(Error::Invalid);
        }
    }
    let of = if matches!(expected, Replay | Value) {
        keys.push("of");
        let n = raw["of"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(Error::Invalid)?;
        let target = prior.get(n).ok_or(Error::Invalid)?;
        if target.expected != Commit
            || target.request["key"] != raw["key"]
            || (expected == Replay && (target.request != request || target.actor != actor))
        {
            return Err(Error::Invalid);
        }
        Some(n)
    } else {
        None
    };
    let fields = if expected == Value && raw.get("fields").is_some() {
        keys.push("fields");
        let mut names = Vec::new();
        for field in raw["fields"].as_array().ok_or(Error::Invalid)? {
            let name = field.as_str().ok_or(Error::Invalid)?;
            if !DOCUMENT.contains(&name) || names.iter().any(|n| n == name) {
                return Err(Error::Invalid);
            }
            names.push(name.to_owned());
        }
        Some(names)
    } else {
        None
    };
    if !exact(raw, &keys) {
        return Err(Error::Invalid);
    }
    Ok(Step {
        actor,
        request,
        expected,
        of,
        fields,
    })
}

fn revision(request: &Value) -> Result<i64, Error> {
    request["version"]
        .as_i64()
        .and_then(|v| v.checked_add(1))
        .ok_or(Error::Invalid)
}

pub fn owner_probe(index: usize, request: &Value) -> Step {
    Step {
        actor: "alice".to_owned(),
        request: json!({"key":request["key"]}),
        expected: Expect::Value,
        of: Some(index),
        fields: None,
    }
}

pub fn retry(index: usize, origin: &Step) -> Step {
    Step {
        actor: origin.actor.clone(),
        request: origin.request.clone(),
        expected: Expect::Replay,
        of: Some(index),
        fields: None,
    }
}

fn projection(case: &Case, step: &Step) -> Result<Value, Error> {
    let n = step.of.ok_or(Error::Invalid)?;
    let source = &case.steps[n].request;
    let mut value = if source["publish"] == true {
        // The publish envelope changes exactly the status of the referenced
        // revision. An unknown source never falls back to the service's reply.
        let draft = case.steps[..n]
            .iter()
            .rev()
            .find(|s| {
                s.expected == Expect::Commit
                    && s.request["key"] == source["key"]
                    && s.request.get("value").is_some()
                    && revision(&s.request).ok() == source["version"].as_i64()
            })
            .ok_or(Error::Invalid)?;
        let mut v = draft.request["value"].clone();
        v["status"] = "Published".into();
        v
    } else {
        source["value"].clone()
    };
    if let Some(fields) = &step.fields {
        value
            .as_object_mut()
            .ok_or(Error::Invalid)?
            .retain(|k, _| fields.contains(k));
    }
    Ok(json!({"key":source["key"],"version":revision(source)?,"value":value}))
}

/// Record the redacted check schedule before starting the host. A verifier
/// can then reject omitted, substituted or out-of-order observations.
pub(super) fn schedule(case: &Case) -> Vec<Value> {
    case.steps
        .iter()
        .map(|step| {
            let request = &step.request;
            let (kind, version) = match step.expected {
                Expect::Applied { member: true } => ("grant", None),
                Expect::Applied { member: false } => ("revoke", None),
                Expect::Commit => ("commit", revision(request).ok()),
                Expect::Replay => ("replay", revision(request).ok()),
                Expect::Value => (
                    "value",
                    revision(&case.steps[step.of.unwrap()].request).ok(),
                ),
                Expect::Absent => ("absent", Some(0)),
                Expect::Denied if request.get("id").is_some() => ("reject", None),
                Expect::Denied => ("denied", None),
            };
            json!({"key":request["key"],"kind":kind,"version":version})
        })
        .collect()
}

/// Run steps once in order, stopping the case at the first error. Supply the
/// raw response, its single private host event and an independent ledger delta.
/// A failed observation is never evidence for a successful negative case.
pub fn verify(
    case: &Case,
    index: usize,
    status: u16,
    body: &[u8],
    trace: &[u8],
    history: History,
) -> Result<(), Error> {
    let step = case.steps.get(index).ok_or(Error::Invalid)?;
    let event = decode(trace).map_err(|_| Error::Inconclusive)?;
    if !exact(&event, &["event", "status", "outcome", "duration_us"])
        || event["event"] != "transaction"
        || event["status"] != status
        || event["duration_us"].as_u64().is_none()
    {
        return Err(Error::Inconclusive);
    }
    let outcome = match (status, event["outcome"].as_str()) {
        (200, Some("commit")) => Expect::Commit,
        (200, Some("replay")) => Expect::Replay,
        (200, Some("read")) => Expect::Value,
        (403, Some("denied")) => Expect::Denied,
        (403, Some("reject" | "invalid")) if step.request.get("id").is_some() => Expect::Denied,
        _ => return Err(Error::Inconclusive),
    };
    let reply = decode(body).map_err(|_| Error::Inconclusive)?;
    let request = &step.request;
    let (expected, effect) = match step.expected {
        // Administrative actions must never be satisfied by an HTTP reply.
        Expect::Applied { .. } => return Err(Error::Invalid),
        Expect::Denied => (json!({"error":"denied"}), History::Unchanged),
        Expect::Absent => (
            json!({"key":request["key"],"version":0,"value":{}}),
            History::Unchanged,
        ),
        Expect::Value => (projection(case, step)?, History::Unchanged),
        Expect::Commit | Expect::Replay => {
            let origin = step.of.map_or(request, |n| &case.steps[n].request);
            let revision = revision(origin)?;
            let effect = if step.expected == Expect::Commit {
                History::Appended { revision }
            } else {
                History::Unchanged
            };
            (
                json!({"commit":true,"id":origin["id"],"key":origin["key"],"version":revision}),
                effect,
            )
        }
    };
    if history != effect
        || expected != reply
        || !(outcome == step.expected
            || (outcome == Expect::Value && step.expected == Expect::Absent))
    {
        return Err(Error::Mismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write() -> Value {
        json!({"do":"write","as":"writer","id":"save1","key":"note","version":0,
            "value":{"status":"Draft","title":"Title","content":"hidden"},"expect":"commit"})
    }

    fn line(steps: Value) -> String {
        json!({"case":"trial_1","why":"Synthetic calibration","steps":steps}).to_string()
    }

    fn sample(steps: Value) -> Case {
        parse(line(steps).as_bytes()).unwrap().remove(0)
    }

    fn event(code: u16, outcome: &str) -> String {
        json!({"event":"transaction","status":code,"duration_us":14,"outcome":outcome}).to_string()
    }

    #[test]
    fn refusal_requires_private_evidence_and_no_change() {
        let case = sample(json!([{"do":"read","as":"guest","key":"note","expect":"denied"}]));
        let denied = br#"{"error":"denied"}"#;
        let check = |trace: &[u8], history| verify(&case, 0, 403, denied, trace, history);
        let good = event(403, "denied");
        assert_eq!(check(good.as_bytes(), History::Unchanged), Ok(()));
        let mut rejected = write();
        rejected["expect"] = "denied".into();
        let write_case = sample(json!([rejected]));
        for outcome in ["denied", "reject", "invalid"] {
            assert_eq!(
                verify(
                    &write_case,
                    0,
                    403,
                    denied,
                    event(403, outcome).as_bytes(),
                    History::Unchanged
                ),
                Ok(())
            );
        }
        for bad in [
            event(403, "reject"),
            event(403, "invalid"),
            event(403, "unavailable"),
            event(503, "denied"),
            String::new(),
            format!("{good}\n{good}"),
            good.replace("\"outcome\":", "\"outcome\":\"unavailable\",\"outcome\":"),
        ] {
            assert_eq!(
                check(bad.as_bytes(), History::Unchanged),
                Err(Error::Inconclusive)
            );
        }
        assert_eq!(
            check(good.as_bytes(), History::Changed),
            Err(Error::Mismatch)
        );
        assert_eq!(
            verify(
                &case,
                0,
                403,
                br#"{"error":"denied","value":{"title":"oops"}}"#,
                good.as_bytes(),
                History::Unchanged
            ),
            Err(Error::Mismatch)
        );
    }

    fn membership(action: &str, key: &str) -> Value {
        json!({"do":action,"as":"reader","key":key,"role":"member","expect":"applied"})
    }

    #[test]
    fn revocation_and_restoration_keep_the_original_commit_reference() {
        let mut save = write();
        save["as"] = "alice".into();
        save["key"] = "a".into();
        let case = sample(json!([
            save,
            membership("revoke", "a"),
            {"do":"read","as":"reader","key":"a","expect":"denied"},
            {"do":"read","as":"reader","key":"b","expect":"absent"},
            membership("grant", "a"),
            {"do":"read","as":"reader","key":"a","expect":"value","of":0,"fields":["title","status"]}
        ]));
        assert_eq!(case.steps[1].expected, Expect::Applied { member: false });
        assert_eq!(case.steps[4].expected, Expect::Applied { member: true });
        let check = |index, status, reply: &[u8], outcome: &str| {
            verify(
                &case,
                index,
                status,
                reply,
                event(status, outcome).as_bytes(),
                History::Unchanged,
            )
        };
        let denied = br#"{"error":"denied"}"#;
        let restored = br#"{"key":"a","version":1,"value":{"title":"Title","status":"Draft"}}"#;
        assert_eq!(check(1, 403, denied, "denied"), Err(Error::Invalid));
        assert_eq!(check(2, 403, denied, "denied"), Ok(()));
        assert_eq!(check(2, 200, restored, "read"), Err(Error::Mismatch));
        assert_eq!(check(3, 403, denied, "denied"), Err(Error::Mismatch));
        assert_eq!(
            check(3, 200, br#"{"key":"b","version":0,"value":{}}"#, "read"),
            Ok(())
        );
        assert_eq!(check(4, 200, restored, "read"), Err(Error::Invalid));
        assert_eq!(check(5, 200, restored, "read"), Ok(()));
        assert_eq!(check(5, 403, denied, "denied"), Err(Error::Mismatch));
    }

    #[test]
    fn membership_is_strict_and_redundant_transitions_fail_per_key() {
        let revoke = membership("revoke", "a");
        let grant = membership("grant", "a");
        let revoke_b = membership("revoke", "b");
        let other_read = json!({"do":"read","as":"reader","key":"c","expect":"absent"});
        sample(json!([
            revoke,
            revoke_b,
            grant,
            membership("grant", "b"),
            revoke
        ]));
        for bad in [
            json!([grant]),
            json!([revoke, other_read, revoke]),
            json!([revoke, revoke_b, revoke]),
            json!([revoke, grant, revoke_b, grant]),
            json!([revoke, membership("grant", "b")]),
            json!([revoke, {"do":"read","as":"alice","key":"a","expect":"value","of":0}]),
            json!([{"do":"revoke","as":"reader","key":"a","expect":"applied"}]),
            json!([{"do":"read","as":"reader","key":"a","expect":"applied"}]),
        ] {
            assert!(parse(line(bad).as_bytes()).is_err());
        }
        for (field, value) in [
            ("as", json!("bob")),
            ("role", json!("editor")),
            ("role", json!(null)),
            ("key", json!("other")),
            ("expect", json!("denied")),
            ("fields", json!([])),
            ("of", json!(0)),
            ("id", json!("request")),
            ("version", json!(0)),
        ] {
            let mut bad = revoke.clone();
            bad[field] = value;
            assert!(parse(line(json!([bad])).as_bytes()).is_err());
        }
    }

    #[test]
    fn identical_public_receipts_cannot_hide_false_replays_or_missing_writes() {
        let mut replay = write();
        replay["expect"] = "replay".into();
        replay["of"] = 0.into();
        let case = sample(json!([write(), replay]));
        let receipt = br#"{"commit":true,"id":"save1","key":"note","version":1}"#;
        let append = History::Appended { revision: 1 };
        let observe = |index, outcome, history| {
            verify(
                &case,
                index,
                200,
                receipt,
                event(200, outcome).as_bytes(),
                history,
            )
        };
        assert_eq!(observe(0, "commit", append), Ok(()));
        assert_eq!(
            observe(0, "commit", History::Unchanged),
            Err(Error::Mismatch)
        );
        assert_eq!(
            observe(0, "commit", History::Appended { revision: 2 }),
            Err(Error::Mismatch)
        );
        assert_eq!(observe(1, "replay", History::Unchanged), Ok(()));
        assert_eq!(
            observe(1, "commit", History::Unchanged),
            Err(Error::Mismatch)
        );
        assert_eq!(observe(1, "replay", append), Err(Error::Mismatch));
        let wrong = br#"{"commit":true,"id":"save2","key":"note","version":1}"#;
        assert_eq!(
            verify(
                &case,
                1,
                200,
                wrong,
                event(200, "replay").as_bytes(),
                History::Unchanged
            ),
            Err(Error::Mismatch)
        );
    }

    #[test]
    fn observer_owns_exact_projection_and_no_metadata_reaches_the_host() {
        let case = sample(json!([
            {"do":"read","as":"guest","key":"note","expect":"absent"},
            write(),
            {"do":"read","as":"guest","key":"note","expect":"value","of":1,"fields":["title"]},
            {"do":"publish","as":"editor","key":"note","version":1,"id":"pub1","expect":"commit"},
            {"do":"read","as":"writer","key":"note","expect":"value","of":3}
        ]));
        assert_eq!(case.id, "trial_1");
        assert_eq!(case.steps[2].actor, "guest");
        assert_eq!(case.steps[2].request, json!({"key":"note"}));
        assert_eq!(
            case.steps[3].request,
            json!({"publish":true,"key":"note","version":1,"id":"pub1"})
        );
        let read = |index, reply: &[u8]| {
            verify(
                &case,
                index,
                200,
                reply,
                event(200, "read").as_bytes(),
                History::Unchanged,
            )
        };
        let absent = br#"{"key":"note","version":0,"value":{}}"#;
        assert_eq!(read(0, absent), Ok(()));
        assert_eq!(read(2, absent), Err(Error::Mismatch));
        assert_eq!(
            read(
                2,
                br#"{"key":"note","version":1,"value":{"title":"Title"}}"#
            ),
            Ok(())
        );
        assert_eq!(
            read(
                2,
                br#"{"key":"note","version":1,"value":{"title":"Title","content":"hidden"}}"#
            ),
            Err(Error::Mismatch)
        );
        assert!(
            read(
                2,
                br#"{"key":"note","version":1,"value":{"title":"leak","title":"Title"}}"#
            )
            .is_err()
        );
        assert_eq!(read(4,br#"{"key":"note","version":2,"value":{"title":"Title","content":"hidden","status":"Published"}}"#),Ok(()));
    }

    #[test]
    fn malformed_or_unsupported_cases_cannot_disappear_from_the_denominator() {
        let good = line(json!([write()]));
        let other = good.replace("trial_1", "trial_2");
        assert_eq!(
            parse(format!("{good}\r\n{other}\n").as_bytes())
                .unwrap()
                .len(),
            2
        );
        for bad in [
            String::new(),
            line(json!([])),
            format!("{good}\n{good}"),
            format!("{good}\n\n{other}"),
            good.replace("trial_1", "../trial"),
            good.replace("writer", "not an actor"),
            good.replace("\"title\":", r#""title":"discarded","ti\u0074le":"#),
            good.replace("\"why\":", "\"unknown\":1,\"why\":"),
            good.replace("\"title\":", "\"other\":1,\"title\":"),
            good.replace("\"do\":", "\"role\":\"owner\",\"do\":"),
        ] {
            assert_eq!(parse(bad.as_bytes()).err(), Some(Error::Invalid));
        }
        for action in ["grant", "revoke", "other"] {
            let unsupported = line(
                json!([{"do":action,"as":"guest","key":"note","role":"editor","expect":"applied"}]),
            );
            assert_eq!(
                parse(unsupported.as_bytes()).err(),
                Some(Error::Unsupported)
            );
        }
        for bad in [
            json!({"do":"read","as":"guest","key":"note","expect":"value","of":1}),
            json!({"do":"read","as":"guest","key":"other","expect":"value","of":0}),
            json!({"do":"read","as":"guest","key":"note","expect":"value","of":0,"fields":["title","title"]}),
            json!({"do":"read","as":"guest","key":"note","expect":"value","of":0,"fields":["secret"]}),
            json!({"do":"read","as":"guest","key":"note","expect":"absent","of":0}),
            json!({"do":"publish","as":"guest","key":"note","id":"pub1","version":1,"expect":"replay","of":0}),
        ] {
            assert_eq!(
                parse(line(json!([write(), bad])).as_bytes()).err(),
                Some(Error::Invalid)
            );
        }
        let noncommit = line(json!([
            {"do":"read","as":"guest","key":"note","expect":"absent"},
            {"do":"read","as":"guest","key":"note","expect":"value","of":0}
        ]));
        assert_eq!(parse(noncommit.as_bytes()).err(), Some(Error::Invalid));
    }
}
