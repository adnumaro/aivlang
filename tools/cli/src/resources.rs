//! A manifest grant authorizes a built-in module. Source imports and effect
//! annotations never create grants. Each module owns distinct opaque types.
use crate::{Diagnostic, KNOWN, Policy};
use aiv_core::parse::{Token, lexer::make_tokenizer};
use std::collections::{BTreeMap, BTreeSet};

pub const PREFIX: &str = "aiv/store/";

pub fn valid_name(name: &str) -> bool {
    // The name is both a module segment and a literal in generated source.
    // Leave room for the module prefix and .beam in a 255-byte filename.
    if name.len() + PREFIX.len() + ".beam".len() > 255
        || !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    {
        return false;
    }
    matches!(make_tokenizer(name).next(), Some(Ok((_, Token::Name { name: id }, _))) if id == name)
}

pub fn scope(effect: &str) -> Option<&str> {
    let (kind, tail) = effect.split_once('<')?;
    let name = tail.strip_suffix('>')?;
    (matches!(kind, "Read" | "Write") && valid_name(name)).then_some(name)
}

pub fn expand(policies: &mut BTreeMap<String, Policy>) -> Result<BTreeSet<String>, Diagnostic> {
    let mut resources = BTreeSet::new();
    for (module, policy) in policies {
        for grant in &policy.grants {
            if KNOWN.contains(&grant.as_str()) || crate::outbound::scope(grant).is_some() {
                continue;
            }
            let Some(name) = scope(grant) else {
                return Err(Diagnostic::project(
                    "A008",
                    format!("Unknown capability in {module} · {grant}"),
                )
                .declared(
                    &["modules", module, "grants", grant],
                    serde_json::json!({"grants":KNOWN}),
                ));
            };
            policy.imports.insert(format!("{PREFIX}{name}"));
        }
        for dep in &policy.imports {
            if let Some(name) = dep.strip_prefix(PREFIX) {
                if !valid_name(name) {
                    return Err(Diagnostic::project(
                        "A008",
                        format!(
                            "Invalid store resource in {module} · {dep}. Use one lowercase identifier."
                        ),
                    ));
                }
                resources.insert(name.to_string());
            }
        }
    }
    Ok(resources)
}

pub fn source(name: &str) -> String {
    debug_assert!(valid_name(name));
    aiv_standard::store(name)
}
