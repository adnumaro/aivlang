// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use super::{Diagnostic, Schema};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Policy {
    pub imports: BTreeSet<String>,
    pub exports: BTreeSet<String>,
    pub grants: BTreeSet<String>,
    /// When present, restrict calls to functions in other application modules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calls: Option<BTreeSet<String>>,
}
/// Optional claims, separate from the compiler's account of an operation.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// A key reference is part of the checked contract. Key bytes never enter it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Seal {
    pub cipher: String,
    pub key_id: String,
    pub key_env: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Postgres {
    pub role: String,
}

/// SQL projections require explicit visibility for every named column.
/// No wildcard or plaintext variant exists for transaction entries.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Encryption {
    Sealed(Seal),
    Projection { visible: BTreeMap<String, String> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    pub publish: Option<String>,
    pub minimum: Option<u8>,
    #[serde(default)]
    pub read: BTreeMap<String, String>,
}

/// Opt in to a resource listener. Exporting an operation alone never gives it a route.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Web {
    pub base: String,
    #[serde(default)]
    pub post: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub access: Option<Access>,
    pub web: Option<Web>,
    pub encryption: Option<Encryption>,
    pub postgres: Option<Postgres>,
    pub edition: Option<u8>,
    pub entry: String,
    pub modules: BTreeMap<String, Policy>,
    #[serde(default)]
    pub transitions: BTreeMap<String, Schema>,
    #[serde(default)]
    pub intent: BTreeMap<String, Intent>,
    /// Ordered, nominal parameters for an edition 3 equation.
    #[serde(default)]
    pub inputs: BTreeMap<String, Vec<String>>,
}

pub fn valid_name(name: &str) -> bool {
    name.split('/').all(|segment| {
        segment.starts_with(|c: char| c.is_ascii_lowercase())
            && segment
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

pub fn manifest(config: &str) -> Result<Manifest, Diagnostic> {
    let m: Manifest = toml::from_str(config).map_err(|e| {
        // TOML excerpts can contain a mistakenly pasted credential.
        if config.contains("encryption") || config.contains("postgres") {
            Diagnostic::project("A000", "Invalid aiv.toml. Check the manifest fields. Use [encryption] cipher, key_id, key_env and [postgres] role. Never paste key material.")
        } else {
            Diagnostic::project("A000", format!("aiv.toml · {e}"))
        }
    })?;
    if m.web.is_some() && (m.edition != Some(3) || m.access.is_none()) {
        return Err(Diagnostic::project(
            "H001",
            "Web routes require edition 3 and a guarded [access] contract.",
        ));
    }
    if !m.inputs.is_empty() && m.edition != Some(3) {
        return Err(Diagnostic::project(
            "D002",
            "Input contracts require edition 3.",
        ));
    }
    if !m.intent.is_empty() && m.edition != Some(3) {
        return Err(Diagnostic::project(
            "D001",
            "Operation properties require edition 3.",
        ));
    }
    for (operation, schema) in &m.transitions {
        let invalid = || {
            Diagnostic::project(
                "R010",
                format!(
                    "Transition {operation} requires edition 2 and a dedicated module with one matching export, no grants and no imports."
                ),
            )
        };
        let (module, name) = operation.split_once('.').ok_or_else(invalid)?;
        let policy = m.modules.get(module).ok_or_else(invalid)?;
        if m.edition != Some(2)
            || !valid_name(module)
            // erlc flattens the module name and needs room for its .bea# temporary.
            || module.len() > 250
            || module.split('/').any(super::lexer::reserved)
            || module.starts_with("aiv/")
            || matches!(module, "aiv" | "gleam" | "aiv_entry" | "aiv_rt" | "aiv_json")
            || module == m.entry
            || policy.exports.len() != 1
            || !policy.exports.contains(name)
            || !policy.imports.is_empty()
            || !policy.grants.is_empty()
            || policy.calls.as_ref().is_some_and(|calls| !calls.is_empty())
        {
            return Err(invalid());
        }
        schema.validate(module, name)?;
    }
    Ok(m)
}
