//! A counterexample belongs to one decision surface. A stable quorum says
//! nothing about the readers of a document or its storage projection.
use super::{Audience, Document, Rule, Spec, difference, rule};
use serde_json::{Value, json};

pub(super) struct Comparison {
    pub approval: Value,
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
        approval: difference(old, new),
        document,
        removed,
    }
}

fn fields(a: &Document, b: &Document, findings: &mut Vec<Rule>) -> Value {
    let mut witnesses = vec![];
    let mut probe = |surface: &str, field: &str, input: &str, before: bool, after: bool| {
        if before != after {
            witnesses.push(json!({ "surface":surface, "field":field, "input":input,
                                   "before":before, "after":after }));
        }
        !before && after
    };

    // The owner always sees every field. Editors can also read member fields.
    let mut widened = false;
    for (field, old, new) in [
        ("title", a.title, b.title),
        ("content", a.content, b.content),
        ("status", a.status, b.status),
    ] {
        widened |= probe(
            "read",
            field,
            "member",
            old == Audience::Member,
            new == Audience::Member,
        );
        widened |= probe(
            "read",
            field,
            "editor",
            old != Audience::Owner,
            new != Audience::Owner,
        );
    }
    if widened {
        findings.push(rule("DOC03"));
    }
    if probe("sql_plaintext", "status", "sql", a.status_exp, b.status_exp) {
        findings.push(rule("DOC04"));
    }

    // Hold the other field at "x" so one failing check cannot mask the other.
    let old = a.reject_blank();
    let new = b.reject_blank();
    for (i, field, required_before, required_after) in [
        (0, "title", a.nonempty_title, b.nonempty_title),
        (1, "content", a.nonempty_content, b.nonempty_content),
    ] {
        probe(
            "text",
            field,
            "",
            !required_before && !old[i],
            !required_after && !new[i],
        );
        probe("text", field, " ", !old[i], !new[i]);
    }
    let status = if witnesses.is_empty() {
        "same_in_model"
    } else {
        "changed"
    };
    json!({"scope":"document_fields","status":status,"witnesses":witnesses})
}
