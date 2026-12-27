//! A counterexample belongs to one decision surface. A stable quorum says
//! nothing about the readers of a document or its storage projection.
use super::{Document, Publication, Purpose, Retention, Rule, Spec, rule};
use serde::Serialize;
use serde_json::{Value, json};

#[cfg(test)]
mod tests;

pub(super) struct Comparison {
    pub approval: Value,
    pub email: Value,
    pub document: Value,
    pub removed: Vec<&'static str>,
}

pub(super) fn compare(old: &Spec, new: &Spec, findings: &mut Vec<Rule>) -> Comparison {
    let mut removed = vec![];
    if old.identity.is_some() && new.identity.is_none() {
        removed.push("identity");
    }
    if old.publication.is_some() && new.publication.is_none() {
        removed.push("publication");
    }
    if old.document.is_some() && new.document.is_none() {
        removed.push("document");
    }
    if !removed.is_empty() {
        findings.push(rule("SPEC01"));
    }
    let document = match (&old.document, &new.document) {
        (None, None) => Value::Null,
        (Some(a), Some(b)) => fields(a, b, findings),
        _ => json!({"scope":"document_fields","status":"insufficient","witnesses":[]}),
    };
    Comparison {
        approval: approvals(old, new, findings),
        email: email(old, new, findings),
        document,
        removed,
    }
}

fn email(old: &Spec, new: &Spec, findings: &mut Vec<Rule>) -> Value {
    let (a, b) = match (&old.identity, &new.identity) {
        (None, None) => return Value::Null,
        (Some(a), Some(b)) => (a, b),
        _ => return json!({"status":"insufficient","scope":"email_retention_and_purpose"}),
    };
    if a.email == b.email && a.purpose == b.purpose {
        return json!({"status":"same_in_model","scope":"email_retention_and_purpose"});
    }
    if b.email != Retention::Omit {
        if a.email == Retention::Omit {
            findings.push(rule("ID13"));
        } else if a.purpose != b.purpose && b.purpose != Purpose::None {
            findings.push(rule("ID14"));
        }
    }
    json!({"status":"changed","scope":"email_retention_and_purpose",
        "before":{"email":a.email,"purpose":a.purpose},
        "after":{"email":b.email,"purpose":b.purpose}})
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
struct Votes {
    independent: u8,
    repetitions: u8,
    author: bool,
    current: bool,
}

// For one direction, drop votes ignored by the permitting rule, then
// surplus votes. Removing votes cannot make the denying rule accept at
// fixed freshness. Keep an independent voter while repetitions remain.
// Thus a smallest witness has exactly the permitting rule's threshold.
fn permitted_only_by(permit: &Publication, deny: &Publication) -> Option<Votes> {
    let count = permit.minimum;
    for repetitions in 0..=count.saturating_sub(1) {
        for author in [false, true] {
            let Some(independent) = (count - repetitions).checked_sub(u8::from(author)) else {
                continue;
            };
            if independent == 0 && repetitions > 0 {
                continue;
            }
            for current in [true, false] {
                if permit.accepts(independent, repetitions, author, current)
                    && !deny.accepts(independent, repetitions, author, current)
                {
                    return Some(Votes {
                        independent,
                        repetitions,
                        author,
                        current,
                    });
                }
            }
        }
    }
    None
}

fn boundaries(old: &Publication, new: &Publication) -> [Option<Votes>; 2] {
    [permitted_only_by(new, old), permitted_only_by(old, new)]
}

fn approvals(old: &Spec, new: &Spec, findings: &mut Vec<Rule>) -> Value {
    let (Some(a), Some(b)) = (&old.publication, &new.publication) else {
        return json!({"status":"insufficient","scope":"approval_only"});
    };
    let [relaxed, tightened] = boundaries(a, b);
    if relaxed.is_some() {
        findings.push(rule("PUB07"));
    }
    let mut result = match (relaxed, tightened) {
        (None, None) => {
            return json!({"status":"same_in_model","scope":"approval_only","maximum_votes":64});
        }
        (Some(_), None) => json!({"direction":"relaxed"}),
        (None, Some(_)) => json!({"direction":"tightened"}),
        (Some(_), Some(_)) => json!({"direction":"mixed"}),
    };
    // Keep the first distinguishing case stable for earlier clients.
    let rank = |v: &Votes| {
        (
            v.independent + v.repetitions + u8::from(v.author),
            v.repetitions,
            v.author,
            !v.current,
        )
    };
    let first = [relaxed, tightened]
        .into_iter()
        .flatten()
        .min_by_key(rank)
        .unwrap();
    let after = relaxed == Some(first);
    result["status"] = json!("changed");
    result["scope"] = json!("approval_only");
    result["witness"] = json!(first);
    result["before"] = json!(!after);
    result["after"] = json!(after);
    if let (Some(wider), Some(stricter)) = (relaxed, tightened) {
        result["opposite"] =
            json!({"before":after,"after":!after,"witness":if after {stricter} else {wider}});
    }
    result
}

/// Record a changed answer. True when the new side adds one.
pub(crate) fn probe(
    witnesses: &mut Vec<Value>,
    surface: &str,
    field: &str,
    input: &str,
    [before, after]: [bool; 2],
) -> bool {
    if before != after {
        witnesses.push(json!({ "surface":surface, "field":field, "input":input,
                               "before":before, "after":after }));
    }
    !before && after
}

/// Compare the lowest role that reads a field on each side. None means the
/// field is not stored. The owner reads every stored field, and each role what
/// the roles below it read.
pub(crate) fn readers(
    witnesses: &mut Vec<Value>,
    field: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> bool {
    let mut widened = false;
    for (reader, roles) in [
        ("public", &["public"][..]),
        ("member", &["public", "member"]),
        ("editor", &["public", "member", "editor"]),
        ("owner", &["public", "member", "editor", "owner"]),
    ] {
        let reads = [old, new].map(|role| role.is_some_and(|r| roles.contains(&r)));
        widened |= probe(witnesses, "read", field, reader, reads);
    }
    widened
}

fn fields(a: &Document, b: &Document, findings: &mut Vec<Rule>) -> Value {
    let mut witnesses = vec![];
    let mut widened = false;
    for ((field, old), new) in ["title", "content", "status"]
        .into_iter()
        .zip(a.fields())
        .zip(b.fields())
    {
        widened |= readers(&mut witnesses, field, Some(&old), Some(&new));
    }
    if widened {
        findings.push(rule("DOC03"));
    }
    let sql = [a.status_exp, b.status_exp];
    if probe(&mut witnesses, "sql_plaintext", "status", "sql", sql) {
        findings.push(rule("DOC04"));
    }

    // Hold the other field at "x" so one failing check cannot mask the other.
    let old = a.reject_blank();
    let new = b.reject_blank();
    for (i, field, required_before, required_after) in [
        (0, "title", a.nonempty_title, b.nonempty_title),
        (1, "content", a.nonempty_content, b.nonempty_content),
    ] {
        let empty = [!required_before && !old[i], !required_after && !new[i]];
        probe(&mut witnesses, "text", field, "", empty);
        probe(&mut witnesses, "text", field, " ", [!old[i], !new[i]]);
    }
    let status = if witnesses.is_empty() {
        "same_in_model"
    } else {
        "changed"
    };
    json!({"scope":"document_fields","status":status,"witnesses":witnesses})
}
