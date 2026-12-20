//! Resolve product rules before emitting source. A default fills only unclaimed
//! rows. Independent obligations may reject a table but never supply decisions.
use crate::Diagnostic;
use aiv_core::parse::lexer::string_to_keyword;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub(super) struct Input {
    pub(super) name: String,
    pub(super) ty: String,
    pub(super) values: Vec<Value>,
}

#[derive(Debug)]
pub(super) struct Plan {
    pub(super) operation: String,
    pub(super) inputs: Vec<Input>,
    pub(super) rows: Vec<Vec<Value>>,
    pub(super) answers: Vec<bool>,
    pub(super) coverage: Coverage,
}

#[derive(Debug, Default)]
pub(super) struct Coverage {
    pub(super) obligations: usize,
    pub(super) covered: usize,
    pub(super) first_gap: Option<Value>,
}

type Rule = BTreeMap<String, Value>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    operation: String,
    inputs: Vec<String>,
    #[serde(default)]
    types: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    allow: Vec<Rule>,
    #[serde(default)]
    deny: Vec<Rule>,
    default: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Invariants {
    #[serde(default)]
    must_allow: Vec<Rule>,
    #[serde(default)]
    must_deny: Vec<Rule>,
}

fn brief(text: &str) -> String {
    text.escape_debug().take(140).collect()
}

fn identifier(name: &str) -> bool {
    crate::infra::identifier(name)
        && string_to_keyword(name).is_none()
        && !matches!(
            name,
            "domain" | "main" | "module_info" | "true" | "false" | "pure" | "query" | "command"
        )
}

fn nominal(name: &str) -> bool {
    name.len() <= 63
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|c| c.is_ascii_alphanumeric())
        && !matches!(
            name,
            "BitArray"
                | "Bool"
                | "Float"
                | "Int"
                | "List"
                | "Nil"
                | "Result"
                | "String"
                | "UtfCodepoint"
                | "True"
                | "False"
                | "Ok"
                | "Error"
        )
}

fn limit() -> Diagnostic {
    Diagnostic::project("G904", "Use at most eight inputs and 256 combinations.")
}

fn inputs(policy: &Policy) -> Result<Vec<Input>, Diagnostic> {
    if !identifier(&policy.operation) {
        return Err(Diagnostic::project(
            "G902",
            "Use an unreserved, unqualified operation name such as visible.",
        ));
    }
    if policy.inputs.len() > 8 {
        return Err(limit());
    }
    // All types and constructors are declared together in the domain module.
    let mut symbols = BTreeSet::new();
    for (ty, variants) in &policy.types {
        if variants.is_empty() || !nominal(ty) || !symbols.insert(ty) {
            return Err(Diagnostic::project(
                "G903",
                format!("Expected a distinct, nonempty enum · {}", brief(ty)),
            ));
        }
        for variant in variants {
            if !nominal(variant) || !symbols.insert(variant) {
                return Err(Diagnostic::project(
                    "G903",
                    format!(
                        "Invalid or repeated constructor in {ty} · {}",
                        brief(variant)
                    ),
                ));
            }
        }
    }
    let mut names = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut result = Vec::new();
    for field in &policy.inputs {
        let invalid = || {
            Diagnostic::project(
                "G902",
                format!("Expected a distinct name:Type input · {}", brief(field)),
            )
        };
        let (name, ty) = field.split_once(':').ok_or_else(invalid)?;
        if !identifier(name) || !names.insert(name) {
            return Err(invalid());
        }
        let values = if ty == "Bool" {
            vec![Value::Bool(false), Value::Bool(true)]
        } else {
            let variants = policy.types.get(ty).ok_or_else(|| {
                Diagnostic::project("G903", format!("Unknown type for {name} · {}", brief(ty)))
            })?;
            used.insert(ty);
            variants.iter().cloned().map(Value::String).collect()
        };
        result.push(Input {
            name: name.into(),
            ty: ty.into(),
            values,
        });
    }
    if let Some(ty) = policy.types.keys().find(|ty| !used.contains(ty.as_str())) {
        return Err(Diagnostic::project("G903", format!("Unused enum · {ty}")));
    }
    Ok(result)
}

// Extend each prefix in declaration order. The empty signature has one tuple.
fn tuples(inputs: &[Input]) -> Result<Vec<Vec<Value>>, Diagnostic> {
    let mut rows = vec![vec![]];
    for input in inputs {
        if input.values.is_empty() || input.values.len() > 256 / rows.len() {
            return Err(limit());
        }
        let mut next = Vec::new();
        for prefix in rows {
            for value in &input.values {
                let mut row = prefix.clone();
                row.push(value.clone());
                next.push(row);
            }
        }
        rows = next;
    }
    Ok(rows)
}

impl Plan {
    // Remember one matching rule number for diagnostics. Same-side overlap
    // cannot override a decision. Validate even completely redundant rules.
    fn coverage(
        &self,
        label: &str,
        rules: &[Rule],
        code: &str,
    ) -> Result<Vec<Option<usize>>, Diagnostic> {
        let mut hits = vec![None; self.rows.len()];
        for (i, rule) in rules.iter().enumerate() {
            let mut tests = Vec::new();
            for (name, value) in rule {
                let invalid = |why: &str| {
                    Diagnostic::project(
                        code,
                        format!("{label} rule {} · {} · {why}", i + 1, brief(name)),
                    )
                };
                let Some(slot) = self.inputs.iter().position(|input| input.name == *name) else {
                    return Err(invalid("Unknown input."));
                };
                let selected = match value {
                    Value::Array(values) => values.as_slice(),
                    other => std::slice::from_ref(other),
                };
                let input = &self.inputs[slot];
                if selected.is_empty() || selected.iter().any(|v| !input.values.contains(v)) {
                    return Err(invalid(&format!(
                        "Expected one or more {} values.",
                        input.ty
                    )));
                }
                tests.push((slot, selected));
            }
            for (row, hit) in self.rows.iter().zip(&mut hits) {
                if tests
                    .iter()
                    .all(|(slot, values)| values.contains(&row[*slot]))
                {
                    hit.get_or_insert(i + 1);
                }
            }
        }
        Ok(hits)
    }

    pub(super) fn named(&self, at: usize) -> Value {
        Value::Object(
            self.inputs
                .iter()
                .zip(&self.rows[at])
                .map(|(input, v)| (input.name.clone(), v.clone()))
                .collect(),
        )
    }

    fn witness(&self, code: &str, at: usize, why: &str, mut details: Value) -> Diagnostic {
        let inputs = self.named(at);
        let mut error = Diagnostic::project(code, format!("{why} · {inputs}"));
        details["inputs"] = inputs;
        error.details = Some(Box::new(details));
        error
    }
}

pub(super) fn resolve(policy: &str, invariants: Option<&str>) -> Result<Plan, Diagnostic> {
    let policy: Policy = toml::from_str(policy).map_err(|e: toml::de::Error| {
        Diagnostic::project(
            "G901",
            format!("Invalid policy TOML · {}", brief(e.message())),
        )
    })?;
    let inputs = inputs(&policy)?;
    let mut plan = Plan {
        operation: policy.operation,
        rows: tuples(&inputs)?,
        inputs,
        answers: Vec::new(),
        coverage: Coverage::default(),
    };
    let allow = plan.coverage("allow", &policy.allow, "G905")?;
    let deny = plan.coverage("deny", &policy.deny, "G905")?;
    for (i, (a, d)) in allow.iter().zip(&deny).enumerate() {
        if let (Some(a), Some(d)) = (a, d) {
            return Err(plan.witness(
                "G906",
                i,
                &format!("Both allow rule {a} and deny rule {d} match"),
                json!({"allow":a,"deny":d}),
            ));
        }
    }
    for (i, (a, d)) in allow.iter().zip(&deny).enumerate() {
        let answer = match (a, d, policy.default) {
            (Some(_), _, _) => true,
            (_, Some(_), _) => false,
            (_, _, Some(default)) => default,
            _ => return Err(plan.witness("G907", i, "Missing decision", json!({}))),
        };
        plan.answers.push(answer);
    }
    if let Some(text) = invariants {
        plan.coverage = check(&plan, text)?;
    }
    Ok(plan)
}

pub(super) fn check(plan: &Plan, invariants: &str) -> Result<Coverage, Diagnostic> {
    let rules: Invariants = toml::from_str(invariants).map_err(|e: toml::de::Error| {
        Diagnostic::project(
            "G908",
            format!("Invalid invariant TOML · {}", brief(e.message())),
        )
    })?;
    let count = rules.must_allow.len() + rules.must_deny.len();
    if count == 0 {
        return Err(Diagnostic::project(
            "G908",
            "Supply at least one must_allow or must_deny rule.",
        ));
    }
    if plan.rows.len() != plan.answers.len() || plan.rows != tuples(&plan.inputs)? {
        return Err(Diagnostic::project(
            "G908",
            "Expected a complete, ordered decision table.",
        ));
    }
    let mut matched = vec![false; plan.rows.len()];
    for (label, rules, expected) in [
        ("must_allow", rules.must_allow, true),
        ("must_deny", rules.must_deny, false),
    ] {
        let hits = plan.coverage(label, &rules, "G908")?;
        for (i, (hit, &actual)) in hits.iter().zip(&plan.answers).enumerate() {
            matched[i] |= hit.is_some();
            if let Some(rule) = hit
                && actual != expected
            {
                return Err(plan.witness(
                    "G908",
                    i,
                    &format!("{label} rule {rule} expected {expected}, got {actual}"),
                    json!({"invariant":label, "rule":rule, "expected":expected, "actual":actual}),
                ));
            }
        }
    }
    Ok(Coverage {
        obligations: count,
        covered: matched.iter().filter(|v| **v).count(),
        first_gap: matched.iter().position(|v| !*v).map(|i| plan.named(i)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCESS: &str = r#"
operation = "visible"
inputs = ["owner:Bool", "role:Role", "paused:Bool"]
allow = [{owner=true,paused=false}, {role=["Member","Editor"],paused=false}]
deny = [{paused=true}]
default = false
[types]
Role = ["Guest", "Member", "Editor"]
"#;

    const FLAG: &str = "operation='visible'\ninputs=['owner:Bool']\n";

    #[test]
    fn declared_order_and_union_of_partial_rules() {
        let checks = "must_deny=[{paused=true}]\nmust_allow=[{owner=true,paused=false}]";
        let plan = resolve(ACCESS, Some(checks)).unwrap();
        assert_eq!(plan.operation, "visible");
        assert_eq!(plan.coverage.obligations, 2);
        assert_eq!(plan.coverage.covered, 9);
        assert_eq!(plan.rows.len(), 12);
        assert_eq!(plan.rows[0], [json!(false), json!("Guest"), json!(false)]);
        assert_eq!(plan.rows[3], [json!(false), json!("Member"), json!(true)]);
        assert_eq!(plan.rows[6], [json!(true), json!("Guest"), json!(false)]);
        assert_eq!(plan.rows[11], [json!(true), json!("Editor"), json!(true)]);
        assert_eq!(
            plan.answers,
            (0..12).map(|i| i > 0 && i % 2 == 0).collect::<Vec<_>>()
        );
    }

    #[test]
    fn opposite_rules_conflict_even_with_a_default_or_an_earlier_hole() {
        for fallback in ["", "default=false", "default=true"] {
            let policy =
                format!("{FLAG}allow=[{{owner=true}}]\ndeny=[{{owner=[true]}}]\n{fallback}");
            let err = resolve(&policy, None).unwrap_err();
            assert_eq!(err.code, "G906");
            assert_eq!(
                *err.details.unwrap(),
                json!({"allow":1,"deny":1,"inputs":{"owner":true}})
            );
        }
    }

    #[test]
    fn obligations_never_fill_holes() {
        let policy = format!("{FLAG}deny=[{{owner=true}}]\n");
        let err = resolve(&policy, Some("must_allow=[{owner=false}]")).unwrap_err();
        assert_eq!(err.code, "G907");
        assert_eq!(err.details.unwrap()["inputs"], json!({"owner":false}));
        for other in ["default=true", "allow=[{owner=false}]"] {
            assert_eq!(
                resolve(&format!("{policy}{other}"), None).unwrap().answers,
                [true, false]
            );
        }
    }

    #[test]
    fn check_every_selected_tuple_and_reject_incomplete_tables() {
        let mut plan = resolve(ACCESS, None).unwrap();
        let text = "must_deny=[{role=['Guest','Editor']}]";
        let err = check(&plan, text).unwrap_err();
        assert_eq!(err.code, "G908");
        assert_eq!(
            *err.details.unwrap(),
            json!({
                "invariant":"must_deny", "rule":1, "actual":true, "expected":false,
                "inputs":{"owner":false,"role":"Editor","paused":false}
            })
        );
        for invalid in [
            "",
            "must_deny=[]",
            "allow=[{}]",
            "must_deny=[{wrong=false}]",
            "must_allow=[{role='Unknown'}]",
            "must_allow=[{owner=[]}]",
        ] {
            assert_eq!(check(&plan, invalid).unwrap_err().code, "G908");
        }
        plan.answers.pop();
        plan.rows.pop();
        assert_eq!(
            check(&plan, "must_deny=[{paused=true}]").unwrap_err().code,
            "G908"
        );
    }

    #[test]
    fn reject_unknown_schema_and_invalid_selectors_even_after_a_wildcard() {
        for suffix in ["otherwise=true", "default='true'", "deny={}", "inputs=[]"] {
            assert_eq!(
                resolve(&format!("{FLAG}{suffix}"), None).unwrap_err().code,
                "G901"
            );
        }
        for selector in [
            "wrong=true",
            "owner='true'",
            "owner=[false,1]",
            "owner=[]",
            "owner=[[true]]",
            "owner={}",
            "owner=2000-01-01",
        ] {
            let policy = format!("{FLAG}allow=[{{}},{{{selector}}}]");
            assert_eq!(
                resolve(&policy, None).unwrap_err().code,
                "G905",
                "{selector}"
            );
        }
    }

    #[test]
    fn no_source_fragments_keywords_or_duplicate_parameters() {
        for name in [
            "x.y",
            "main",
            "domain",
            "fn",
            "true",
            "module_info",
            "x/y",
            "_",
            "Bad",
            "x() = True",
            "x\ny",
            "a;",
        ] {
            for policy in [
                format!("operation={name:?}\ninputs=[]"),
                format!("operation='visible'\ninputs=[{:?}]", format!("{name}:Bool")),
            ] {
                assert_eq!(resolve(&policy, None).unwrap_err().code, "G902", "{name:?}");
            }
        }
        let duplicate = FLAG.replace("'owner:Bool'", "'owner:Bool','owner:Bool'");
        assert_eq!(resolve(&duplicate, None).unwrap_err().code, "G902");
    }

    #[test]
    fn nominal_symbols_are_shared_across_the_domain() {
        let policy = "operation='same'\ninputs=['a:Role','b:Role']\ndefault=true\n[types]\n";
        let ok = resolve(&format!("{policy}Role=['Guest','Staff']"), None).unwrap();
        assert_eq!(ok.rows.len(), 4);
        for types in [
            "",
            "Role=[]",
            "Role=['Guest','Guest']",
            "Role=['Role']",
            "Role=['True']",
            "Role=['Error']",
            "Role=['Guest()']",
            "Role=['Member | Admin']",
            "Role=['Guest']\nOther=['Guest']",
            "Role=['Guest']\nGuest=['A']",
            "Role=['Guest']\nOther=['A']",
            "Role=['A']\nBool=['Yes']",
        ] {
            assert_eq!(
                resolve(&format!("{policy}{types}"), None).unwrap_err().code,
                "G903"
            );
        }
    }

    #[test]
    fn bounded_cartesian_product_includes_the_empty_signature() {
        let policy = "operation='visible'\ninputs=[]\nallow=[{}]";
        let empty = resolve(policy, Some("must_allow=[{}]")).unwrap();
        assert_eq!(empty.rows, [Vec::<Value>::new()]);
        assert_eq!(empty.answers, [true]);
        let full = policy.replace(
            "[]",
            "['a:Bool','b:Bool','c:Bool','d:Bool','e:Bool','f:Bool','g:Bool','h:Bool']",
        );
        assert_eq!(resolve(&full, None).unwrap().rows.len(), 256);
        let ninth = full.replace("'a:Bool'", "'a:Bool','i:Unit'") + "\n[types]\nUnit=['One']";
        let wide = full.replace("a:Bool", "a:Size") + "\n[types]\nSize=['L','M','S']";
        for too_big in [ninth, wide] {
            assert_eq!(resolve(&too_big, None).unwrap_err().code, "G904");
        }
    }
}
