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

/// A bounded list field on the guarded record. Its item type comes from Aiv.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collection {
    pub limit: u16,
    #[serde(default = "owner")]
    pub write: String,
    #[serde(default)]
    pub refs: BTreeMap<String, String>,
    /// A required reference to the document that owns each child item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
}

impl Collection {
    /// In a checked document contract every child has a declared parent reference.
    pub fn document_root<'a>(&'a self, name: &'a str) -> &'a str {
        match &self.within {
            Some(field) => &self.refs[field],
            None => name,
        }
    }
}

fn owner() -> String {
    "owner".into()
}

/// One family of child records managed by pure operations on a project.
/// Defaults extend stored rows. They must never relax request decoding.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Records {
    pub create: String,
    #[serde(default)]
    pub test_clock: bool,
    #[serde(default = "owner")]
    pub write: String,
    pub capacity: Option<String>,
    pub units: Option<String>,
    #[serde(default)]
    pub update: BTreeMap<String, String>,
    #[serde(default)]
    pub defaults: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub nullable: Vec<String>,
}

/// Opt in to a resource listener. Exporting an operation alone never gives it a route.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Web {
    pub base: String,
    #[serde(default)]
    pub records: BTreeMap<String, Records>,
    #[serde(default)]
    pub collection: bool,
    /// Maximum host-assigned records per preauthorized owner.
    pub owned: Option<u8>,
    #[serde(default)]
    pub collections: BTreeMap<String, Collection>,
    /// Each item of these lists gets an independent revision and transaction.
    #[serde(default)]
    pub documents: BTreeSet<String>,
    /// Stable logical primary IDs. Connection strings are deployment secrets.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub shards: BTreeSet<String>,
    /// Include online ownership fences and the encrypted handoff journal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rebalance: bool,
    /// One room per existing item in each selected shared list.
    #[serde(default)]
    pub collaborate: BTreeSet<String>,
    #[serde(default)]
    pub post: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub external: Option<External>,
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
    /// Ordered, nominal parameters for an equation.
    #[serde(default)]
    pub inputs: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct External {
    pub policy: String,
}

pub fn valid_name(name: &str) -> bool {
    name.split('/').all(|segment| {
        segment.starts_with(|c: char| c.is_ascii_lowercase())
            && segment
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

// Preserve the distinction between absent and empty tables until the two
// mutually exclusive wiring forms have been checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    external: Option<External>,
    access: Option<Access>,
    web: Option<WebSource>,
    encryption: Option<Encryption>,
    postgres: Option<Postgres>,
    edition: Option<u8>,
    entry: Option<String>,
    modules: Option<BTreeMap<String, Policy>>,
    #[serde(default)]
    transitions: BTreeMap<String, Schema>,
    #[serde(default)]
    intent: BTreeMap<String, Intent>,
    #[serde(default)]
    inputs: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WebSource {
    base: String,
    records: Option<BTreeMap<String, Records>>,
    #[serde(default)]
    collection: bool,
    owned: Option<u8>,
    collections: Option<BTreeMap<String, Collection>>,
    documents: Option<Vec<String>>,
    shards: Option<Vec<String>>,
    rebalance: Option<bool>,
    collaborate: Option<Vec<String>>,
    post: Option<BTreeMap<String, String>>,
    service: Option<String>,
    queries: Option<Vec<String>>,
}

fn service_name(name: &str) -> bool {
    name.len() <= 64 && valid_name(name) && !name.contains('/') && !super::lexer::reserved(name)
}

fn select_collections(
    field: &str,
    names: Option<Vec<String>>,
    collections: &BTreeMap<String, Collection>,
    owned: Option<u8>,
) -> Result<BTreeSet<String>, Diagnostic> {
    let mut selected = BTreeSet::new();
    let Some(names) = names else {
        return Ok(selected);
    };
    if owned.is_some() {
        return Err(Diagnostic::project(
            "H001",
            format!("web.{field} requires shared records. Omit {field} for web.owned."),
        ));
    }
    if names.is_empty() || collections.is_empty() {
        return Err(Diagnostic::project(
            "H001",
            format!(
                "List at least one declared web.collections field in web.{field} or omit {field}."
            ),
        ));
    }
    for (i, name) in names.into_iter().enumerate() {
        if !collections.contains_key(&name) {
            return Err(Diagnostic::project(
                "H001",
                format!(
                    "Entry {} in web.{field} must name a declared web.collections field. Use the field name without a path.",
                    i + 1
                ),
            ));
        }
        if !selected.insert(name) {
            return Err(Diagnostic::project(
                "H001",
                format!(
                    "Remove the duplicate at entry {} in web.{field}. List each collection once.",
                    i + 1
                ),
            ));
        }
    }
    Ok(selected)
}

impl Source {
    fn expand_web(&mut self, web: WebSource) -> Result<Web, Diagnostic> {
        if let Some(records) = &web.records
            && (self.edition != Some(4)
                || records.len() != 1
                || web.collection
                || web.owned.is_some()
                || web.collections.is_some()
                || web.documents.is_some()
                || web.collaborate.is_some()
                || web.shards.is_some()
                || web.rebalance.is_some()
                || web.post.is_some()
                || web.queries.is_some()
                || web.service.is_some())
        {
            return Err(Diagnostic::project(
                "H001",
                "Declare one [web.records.name] family with edition 4, explicit modules and a web base. Keep collections, queries and shards separate.",
            ));
        }
        if let Some(quota) = web.owned
            && (!web.collection || !(1..=64).contains(&quota))
        {
            return Err(Diagnostic::project(
                "H001",
                "web.owned requires collection = true and a quota of 1 to 64 records per owner. Omit owned for per-record grants.",
            ));
        }
        if let Some(collections) = &web.collections
            && (!web.collection || !(1..=16).contains(&collections.len()))
        {
            return Err(Diagnostic::project(
                "H001",
                "web.collections requires collection = true and 1 to 16 declared list fields.",
            ));
        }
        let collections = web.collections.unwrap_or_default();
        let documents = select_collections("documents", web.documents, &collections, web.owned)?;
        let mut shards = BTreeSet::new();
        if let Some(ids) = web.shards {
            if documents.is_empty()
                || web.owned.is_some()
                || !(2..=8).contains(&ids.len())
                || !ids.into_iter().all(|id| {
                    (1..=24).contains(&id.len())
                        && id.starts_with(|c: char| c.is_ascii_lowercase())
                        && id
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                        && shards.insert(id)
                })
            {
                return Err(Diagnostic::project(
                    "H001",
                    "web.shards requires web.documents and 2 to 8 distinct primary names matching [a-z][a-z0-9_]{0,23}. Omit shards for a single server.",
                ));
            }
        }
        if web.rebalance.is_some() && (shards.is_empty() || web.rebalance != Some(true)) {
            return Err(Diagnostic::project(
                "H001",
                "Use web.rebalance = true with web.shards for a new movable namespace. Omit rebalance for fixed placement.",
            ));
        }
        let rebalance = web.rebalance.unwrap_or_default();
        let collaborate =
            select_collections("collaborate", web.collaborate, &collections, web.owned)?;
        if !documents.is_empty() && !collaborate.is_subset(&documents) {
            return Err(Diagnostic::project(
                "H001",
                "With independent documents, select only document roots from web.documents in web.collaborate.",
            ));
        }
        let Some(service) = web.service else {
            if web.queries.is_some() {
                return Err(Diagnostic::project(
                    "H003",
                    "web.queries requires web.service.",
                ));
            }
            return Ok(Web {
                base: web.base,
                records: web.records.unwrap_or_default(),
                collection: web.collection,
                owned: web.owned,
                collections,
                documents,
                shards,
                rebalance,
                collaborate,
                post: web.post.unwrap_or_default(),
            });
        };
        if self.entry.is_some() || self.modules.is_some() || web.post.is_some() {
            return Err(Diagnostic::project(
                "H003",
                "With web.service omit entry, modules and web.post. Use web.queries for named routes.",
            ));
        }
        if !service_name(&service)
            || matches!(
                service.as_str(),
                "domain" | "aiv" | "gleam" | "aiv_entry" | "aiv_rt" | "aiv_json"
            )
        {
            return Err(Diagnostic::project(
                "H003",
                "Use a non-reserved service module name of up to 64 characters. Keep domain separate.",
            ));
        }
        let mut policy = Policy {
            imports: BTreeSet::from(["domain".into(), "aiv/tx".into()]),
            exports: BTreeSet::from(["main".into()]),
            ..Policy::default()
        };
        let mut post = BTreeMap::new();
        for name in web.queries.unwrap_or_default() {
            if post.len() == 32
                || !service_name(&name)
                || name == "publish"
                || !policy.exports.insert(name.clone())
            {
                return Err(Diagnostic::project(
                    "H003",
                    "Use up to 32 distinct query names of up to 64 characters. Omit main, publish and keywords.",
                ));
            }
            post.insert(name.clone(), format!("{service}.{name}"));
        }
        self.modules = Some(BTreeMap::from([
            ("domain".into(), Policy::default()),
            (service.clone(), policy),
        ]));
        self.entry = Some(service);
        Ok(Web {
            base: web.base,
            records: BTreeMap::new(),
            collection: web.collection,
            owned: web.owned,
            collections,
            documents,
            shards,
            rebalance,
            collaborate,
            post,
        })
    }

    fn normalize(mut self) -> Result<Manifest, Diagnostic> {
        let web = self
            .web
            .take()
            .map(|web| self.expand_web(web))
            .transpose()?;
        let (Some(entry), Some(modules)) = (self.entry, self.modules) else {
            return Err(Diagnostic::project(
                "A000",
                "Declare entry and modules in aiv.toml or select web.service.",
            ));
        };
        Ok(Manifest {
            external: self.external,
            access: self.access,
            web,
            encryption: self.encryption,
            postgres: self.postgres,
            edition: self.edition,
            entry,
            modules,
            transitions: self.transitions,
            intent: self.intent,
            inputs: self.inputs,
        })
    }
}

pub fn manifest(config: &str) -> Result<Manifest, Diagnostic> {
    let m = toml::from_str::<Source>(config)
        .map_err(|error| {
            // Diagnose policy mistakes without quoting any user values.
            if let Ok(table) = config.parse::<toml::Table>()
                && let Some(web) = table.get("web")
            {
                if table.get("access").and_then(|a| a.get("write")).is_some() {
                    return Diagnostic::project(
                        "H004",
                        "Unsupported access.write. The owner writes by default. List actual member fields in access.read. Do not silently drop a different write requirement.",
                    );
                }
                if web.get("collection").is_some_and(|v| !v.is_bool()) {
                    return Diagnostic::project(
                        "A000",
                        "web.collection requires a boolean. Omit it to keep listing disabled. Use true only to publish readable keys and versions.",
                    );
                }
                if web.get("owned").is_some_and(|v| !matches!(v.as_integer(), Some(1..=64))) {
                    return Diagnostic::project(
                        "A000",
                        "web.owned requires an integer quota from 1 to 64. Omit it for per-record grants.",
                    );
                }
                if web.get("documents").is_some_and(|v|
                    !v.as_array().is_some_and(|names| names.iter().all(|n| n.as_str().is_some()))
                ) {
                    return Diagnostic::project(
                        "A000",
                        "web.documents requires an array of collection names. Use documents = ['flows', 'scenes'] under [web] or omit it.",
                    );
                }
                if web.get("within").is_some() {
                    return Diagnostic::project(
                        "A000",
                        "Set within on a child [web.collections.name] table. Use the field name of a reference to a root from web.documents.",
                    );
                }
                if web.get("collaborate").is_some_and(|v|
                    !v.as_array().is_some_and(|names| names.iter().all(|n| n.as_str().is_some()))
                ) {
                    return Diagnostic::project(
                        "A000",
                        "web.collaborate requires an array of collection names. Use collaborate = ['flows', 'scenes'] under [web] or omit it.",
                    );
                }
                if let Some(raw) = web.get("collections") {
                    if raw.as_table().is_some_and(|fields| fields.values().any(|entry| entry.get("documents").is_some())) {
                        return Diagnostic::project(
                            "A000",
                            "Move documents to [web] before the collection tables. List all document roots in one array.",
                        );
                    }
                    if raw.as_table().is_some_and(|fields| fields.values().any(|entry| entry.get("within").is_some_and(|v| !v.is_str()))) {
                        return Diagnostic::project(
                            "A000",
                            "web.collections.name.within requires the field name of a reference to a document root. Use a string such as within = 'flow'.",
                        );
                    }
                    if raw.as_table().is_some_and(|fields| fields.values().any(|entry| entry.get("collaborate").is_some())) {
                        return Diagnostic::project(
                            "A000",
                            "Move collaborate to [web] before the collection tables. List the shared fields in one array.",
                        );
                    }
                    let parsed: Result<BTreeMap<String, Collection>, _> = raw.clone().try_into();
                    if parsed.is_err() {
                        return Diagnostic::project(
                            "A000",
                            "Use [web.collections.name] with an integer limit from 1 to 256, optional write (owner or editor) and an optional refs table mapping fields to collection names.",
                        );
                    }
                }
            }
            // Escaped table names can hide a sensitive section from a text search.
            if ["encryption", "postgres", "web", "\\"].iter().any(|key| config.contains(key)) {
                let location = error.span().map(|s| format!(" near byte {}", s.start)).unwrap_or_default();
                Diagnostic::project("A000", format!(
                    "Invalid aiv.toml{location}. Check the manifest fields. Use [encryption] cipher, key_id, key_env and [postgres] role. Never paste key material."
                ))
            } else {
                Diagnostic::project("A000", format!("aiv.toml · {error}"))
            }
        })?
        .normalize()?;
    if let Some(settings) = &m.external
        && !matches!(settings.policy.as_str(), "strict" | "warn" | "skip")
    {
        return Err(Diagnostic::project(
            "X101",
            "Use strict, warn or skip for external.policy.",
        ));
    }
    let equations = matches!(m.edition, Some(3 | 4));
    if m.web.is_some() && (!equations || m.access.is_none()) {
        return Err(Diagnostic::project(
            "H001",
            "Web routes require edition 3 or 4 and a guarded [access] contract.",
        ));
    }
    if !m.inputs.is_empty() && !equations {
        return Err(Diagnostic::project(
            "D002",
            "Input contracts require edition 3 or 4.",
        ));
    }
    if !m.intent.is_empty() && !equations {
        return Err(Diagnostic::project(
            "D001",
            "Operation properties require edition 3 or 4.",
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
