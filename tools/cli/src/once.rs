//! An opt-in library for applying a request once per revision. Its operations
//! participate in the ordinary call graph. Only the library owns the store.
use crate::{Diagnostic, Effects, Policy, resources};
use std::collections::{BTreeMap, BTreeSet};

pub const PREFIX: &str = "aiv/once/";

pub fn install(
    policies: &mut BTreeMap<String, Policy>,
    contracts: &mut Effects,
    stores: &mut BTreeSet<String>,
) -> Result<BTreeSet<String>, Diagnostic> {
    let mut names = BTreeSet::new();
    for (module, policy) in policies.iter() {
        for dep in &policy.imports {
            let Some(name) = dep.strip_prefix(PREFIX) else {
                continue;
            };
            if !resources::valid_name(name) || stores.contains(name) {
                return Err(Diagnostic::project(
                    "A008",
                    format!(
                        "Invalid conditional store {dep} in {module}. Use a lowercase name without a raw store or grant for the same resource."
                    ),
                ));
            }
            // Omitting calls normally permits all exports. Here that would
            // silently give a committer permission to issue its own requests.
            if policy.calls.is_none() {
                return Err(Diagnostic::project(
                    "A010",
                    format!(
                        "{module} imports {dep}, and calls=any does not cover it. Name what it may call, as aivk form modules/{module} calls={dep}.request, or give calls=none for its types alone."
                    ),
                ));
            }
            names.insert(name.to_owned());
        }
    }
    for name in &names {
        let module = format!("{PREFIX}{name}");
        let read = format!("Read<{name}>");
        let write = format!("Write<{name}>");
        let mut policy = Policy::default();
        for (op, effects) in [
            ("request", vec![]),
            ("stage", vec![read.clone(), write.clone()]),
            ("commit", vec![read.clone(), write.clone()]),
            ("confirm", vec![read]),
        ] {
            policy.exports.insert(op.into());
            policy.grants.extend(effects.iter().cloned());
            contracts.insert(format!("{module}.{op}"), effects.into_iter().collect());
        }
        policies.insert(module, policy);
    }
    stores.extend(names.iter().cloned());
    Ok(names)
}

pub fn source(name: &str) -> String {
    debug_assert!(resources::valid_name(name));
    aiv_standard::once(name)
}
