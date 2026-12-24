// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use super::{Diagnostic, Schema, delivery::Delivery, outbound::Destination};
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
    /// The Kit wrote this module from a transition. No manifest can say so.
    #[serde(skip)]
    pub generated: bool,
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

/// Select the CSS emitted for the service, independently of browser identity.
#[derive(Default, Deserialize)]
#[serde(try_from = "String")]
pub enum UiCompatibility {
    #[default]
    Baseline,
    Modern,
}

// TOML also decodes a unit variant from a table. Accept only the string form.
impl TryFrom<String> for UiCompatibility {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "baseline" => Ok(Self::Baseline),
            "modern" => Ok(Self::Modern),
            _ => Err("Invalid web.ui.compatibility"),
        }
    }
}

/// Two explicit operations share one nominal, member-visible projection.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ui {
    pub view: String,
    pub update: String,
    /// Opt in to an ordered page of readable records at the web base.
    pub row: Option<String>,
    /// Explicit opt-in for editors to submit the member projection.
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub multiline: Vec<String>,
    #[serde(default)]
    pub compatibility: UiCompatibility,
}

/// Opt in to a resource listener. Exporting an operation alone never gives it a route.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Web {
    pub base: String,
    pub ui: Option<Ui>,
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
    /// Ordered member fields for generated query records, keyed by route.
    #[serde(skip)]
    pub projections: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub external: Option<External>,
    #[serde(default)]
    pub outbound: BTreeMap<String, Destination>,
    pub dispatch: Option<Delivery>,
    pub access: Option<Access>,
    pub web: Option<Web>,
    pub encryption: Option<Encryption>,
    pub postgres: Option<Postgres>,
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
    #[serde(default)]
    outbound: BTreeMap<String, Destination>,
    dispatch: Option<Delivery>,
    access: Option<AccessSource>,
    web: Option<WebSource>,
    encryption: Option<Encryption>,
    postgres: Option<Postgres>,
    entry: Option<String>,
    modules: Option<BTreeMap<String, Policy>>,
    #[serde(default)]
    transitions: BTreeMap<String, Schema>,
    #[serde(default)]
    intent: BTreeMap<String, Intent>,
    #[serde(default)]
    inputs: BTreeMap<String, Vec<String>>,
}

// Keep omitted and empty declarations distinct. Only the normalized field map
// reaches the type checker, storage planner, host and policy fingerprint.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccessSource {
    publish: Option<String>,
    minimum: Option<u8>,
    read: Option<BTreeMap<String, String>>,
    member: Option<Vec<String>>,
    editor: Option<Vec<String>>,
    owner: Option<Vec<String>>,
    sql_plaintext: Option<Vec<String>>,
}

impl AccessSource {
    fn expand(self) -> Result<Access, Diagnostic> {
        fn invalid(message: impl Into<crate::show::Message>) -> Diagnostic {
            Diagnostic::project("P427", message)
        }
        let groups = [
            ("member", self.member),
            ("editor", self.editor),
            ("owner", self.owner),
        ];
        let grouped =
            groups.iter().any(|(_, fields)| fields.is_some()) || self.sql_plaintext.is_some();
        if grouped && self.read.is_some() {
            return Err(invalid(
                "Do not mix role lists or sql_plaintext with access.read.",
            ));
        }
        let mut access = Access {
            publish: self.publish,
            minimum: self.minimum,
            read: self.read.unwrap_or_default(),
        };
        for (role, fields) in groups {
            let Some(fields) = fields else { continue };
            if fields.is_empty() {
                return Err(invalid(format!(
                    "Omit empty access.{role}. Unlisted fields stay owner-only."
                )));
            }
            for (i, field) in fields.into_iter().enumerate() {
                if !valid_name(&field) || field.contains('/') {
                    return Err(invalid(format!(
                        "Entry {} in access.{role} must name one field without paths or wildcards.",
                        i + 1
                    )));
                }
                if let Some(previous) = access.read.insert(field, role.to_owned()) {
                    return Err(invalid(format!(
                        "Entry {} in access.{role} repeats a field in access.{previous}. Restore the approved lists.",
                        i + 1
                    )));
                }
            }
        }
        if let Some(fields) = self.sql_plaintext {
            if fields.is_empty() {
                return Err(invalid("Omit sql_plaintext to keep all fields encrypted."));
            }
            for (i, field) in fields.into_iter().enumerate() {
                let Some(role) = access.read.get_mut(&field) else {
                    return Err(invalid(format!(
                        "Entry {} in access.sql_plaintext needs an explicit read role.",
                        i + 1
                    )));
                };
                if role.ends_with(" Exp") {
                    return Err(invalid(format!(
                        "Remove repeated entry {} in access.sql_plaintext.",
                        i + 1
                    )));
                }
                role.push_str(" Exp");
            }
        }
        Ok(access)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WebSource {
    base: String,
    ui: Option<Ui>,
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
    queries: Option<Queries>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Queries {
    Named(Vec<String>),
    Selected(BTreeMap<String, Vec<String>>),
}

/// A name of a destination, a call or a field. No word of the language is one.
pub fn service_name(name: &str) -> bool {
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
        if web.ui.is_some()
            && (self.postgres.is_none()
                || self
                    .access
                    .as_ref()
                    .is_none_or(|a| a.publish.is_some() || a.minimum.is_some())
                || web.collection
                || web.owned.is_some()
                || web.records.is_some()
                || web.collections.is_some()
                || web.documents.is_some()
                || web.collaborate.is_some()
                || web.shards.is_some()
                || web.rebalance.is_some())
        {
            return Err(Diagnostic::project(
                "H001",
                "Use [web.ui] with one guarded PostgreSQL resource. Omit publication, collections, owned records and shards. Declare web.ui.row to list its records.",
            ));
        }
        if let Some(records) = &web.records
            && (records.len() != 1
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
                "Declare one [web.records.name] family with explicit modules and a web base. Keep collections, queries and shards separate.",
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
        if let Some(ids) = web.shards
            && (documents.is_empty()
                || web.owned.is_some()
                || !(2..=8).contains(&ids.len())
                || !ids.into_iter().all(|id| {
                    (1..=24).contains(&id.len())
                        && id.starts_with(|c: char| c.is_ascii_lowercase())
                        && id
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                        && shards.insert(id)
                }))
        {
            return Err(Diagnostic::project(
                "H001",
                "web.shards requires web.documents and 2 to 8 distinct primary names matching [a-z][a-z0-9_]{0,23}. Omit shards for a single server.",
            ));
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
                ui: web.ui,
                records: web.records.unwrap_or_default(),
                collection: web.collection,
                owned: web.owned,
                collections,
                documents,
                shards,
                rebalance,
                collaborate,
                post: web.post.unwrap_or_default(),
                projections: BTreeMap::new(),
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
                "domain" | "aiv" | "gleam" | "aiv_entry" | "aiv_rt" | "aiv_json" | "aiv_search" | "aiv_value"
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
        let (names, projections) = match web.queries {
            None => (vec![], BTreeMap::new()),
            Some(Queries::Named(names)) => (names, BTreeMap::new()),
            Some(Queries::Selected(routes)) => {
                if routes.is_empty() {
                    return Err(Diagnostic::project(
                        "H005",
                        "Select fields for each generated query. Omit queries for no routes.",
                    ));
                }
                (routes.keys().cloned().collect(), routes)
            }
        };
        let mut post = BTreeMap::new();
        for name in names {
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
            if let Some(fields) = projections.get(&name) {
                let mut seen = BTreeSet::new();
                if !(1..=255).contains(&fields.len())
                    || fields.iter().any(|field| {
                        !valid_name(field) || field.contains('/') || !seen.insert(field)
                    })
                {
                    return Err(Diagnostic::project(
                        "H005",
                        format!(
                            "web.queries.{name} requires 1 to 255 distinct member field names."
                        ),
                    ));
                }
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
            ui: web.ui,
            records: BTreeMap::new(),
            collection: web.collection,
            owned: web.owned,
            collections,
            documents,
            shards,
            rebalance,
            collaborate,
            post,
            projections,
        })
    }

    fn normalize(mut self) -> Result<Manifest, Diagnostic> {
        let web = self
            .web
            .take()
            .map(|web| self.expand_web(web))
            .transpose()?;
        if web
            .as_ref()
            .is_some_and(|w| w.ui.is_some() && w.post.contains_key("ui"))
        {
            return Err(Diagnostic::project(
                "H001",
                "Reserve the ui route for [web.ui]. Choose a different POST query name.",
            ));
        }
        if web.as_ref().is_some_and(|w| {
            w.ui.as_ref().is_some_and(|ui| ui.row.is_some())
                && ["login", "logout"]
                    .iter()
                    .any(|name| w.post.contains_key(*name))
        }) {
            return Err(Diagnostic::project(
                "H001",
                "Reserve the login and logout routes for web.ui.row. Choose different POST query names.",
            ));
        }
        if web
            .as_ref()
            .is_some_and(|web| !web.documents.is_empty() && !web.post.is_empty())
        {
            return Err(Diagnostic::project(
                "H001",
                "Omit named web.queries and web.post for web.documents. A project view cannot select a document revision.",
            ));
        }
        let (Some(entry), Some(modules)) = (self.entry, self.modules) else {
            return Err(Diagnostic::project(
                "A000",
                "Declare entry and modules in aiv.toml or select web.service.",
            ));
        };
        Ok(Manifest {
            external: self.external,
            outbound: self.outbound,
            dispatch: self.dispatch,
            access: self.access.map(|a| a.expand()).transpose()?,
            web,
            encryption: self.encryption,
            postgres: self.postgres,
            entry,
            modules,
            transitions: self.transitions,
            intent: self.intent,
            inputs: self.inputs,
        })
    }
}

/// The tables of aiv.toml that are contracts now, and the form that holds each.
const MOVED: &[(&str, &str)] = &[("outbound", "outbound/NAME"), ("dispatch", "queue/RECORD")];

/// What a person writes in aiv.toml. Only the Kit writes the tables of a contract,
/// from the forms, and `manifest` reads both.
pub fn configuration(config: &str) -> Result<(), Diagnostic> {
    // A text that is no TOML is refused where it is read.
    let Ok(table) = config.parse::<toml::Table>() else {
        return Ok(());
    };
    let moved = MOVED.iter().find(|(name, _)| table.contains_key(*name));
    let Some((name, form)) = moved else {
        return Ok(());
    };
    Err(Diagnostic::project(
        "A000",
        format!(
            "aiv.toml · [{name}] is a contract, and this file holds none. Fill its form with aivk form {form} and take the table out."
        ),
    ))
}

pub fn manifest(config: &str) -> Result<Manifest, Diagnostic> {
    let m = toml::from_str::<Source>(config)
        .map_err(|error| {
            // Diagnose policy mistakes without quoting any user values.
            let table = config.parse::<toml::Table>().ok();
            if table.as_ref().is_some_and(|t| t.contains_key("edition")) {
                return Diagnostic::project(
                    "A000",
                    "Aiv has one syntax. Remove the edition line from aiv.toml.",
                );
            }
            if let Some(access) = table.as_ref().and_then(|t| t.get("access")) {
                if access.get("write").is_some() {
                    return Diagnostic::project(
                        "H004",
                        "Unsupported access.write. The owner writes by default. List approved read roles in [access]. Do not silently drop a different write requirement.",
                    );
                }
                let parsed: Result<AccessSource, _> = access.clone().try_into();
                if parsed.is_err() {
                    return Diagnostic::project(
                        "A000",
                        "Invalid [access]. Check publish and minimum. Use a read map or arrays of field names under member, editor, owner and optional sql_plaintext.",
                    );
                }
            }
            if let Some(outbound) = table.as_ref().and_then(|t| t.get("outbound"))
                && BTreeMap::<String, Destination>::deserialize(outbound.clone()).is_err()
            {
                return Diagnostic::project(
                    "N101",
                    "Declare host, timeout_ms and max_bytes in [outbound.name]. Optional port, secret_env, test_loopback, body, fixed, keep, error and samples. Name records and closed sets in [outbound.name.types]. In [outbound.name.calls.name] declare method, path, inputs and reply. Optional headers, accept, refuse and sequence, from 1 to 1000. Never paste a credential.",
                );
            }
            if let Some(dispatch) = table.as_ref().and_then(|t| t.get("dispatch"))
                && Delivery::deserialize(dispatch.clone()).is_err()
            {
                return Diagnostic::project(
                    "N201",
                    "Declare on, send and deadline_seconds in [dispatch]. Set send and the optional lookup to { call = 'destination.call', key = 'input', request = 'module.function', settle = 'module.function' }.",
                );
            }
            if let Some(web) = table.as_ref().and_then(|t| t.get("web")) {
                if let Some(raw) = web.get("ui")
                    && Ui::deserialize(raw.clone()).is_err()
                {
                    return Diagnostic::project(
                        "A000",
                        "Declare view and update in [web.ui]. Optional shared is a boolean, multiline is an array of input names and compatibility accepts \"baseline\" (default) or \"modern\".",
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
            if ["encryption", "postgres", "web", "access", "outbound", "\\"].iter().any(|key| config.contains(key)) {
                let location = error.span().map(|s| format!(" near byte {}", s.start)).unwrap_or_default();
                Diagnostic::project("A000", format!(
                    "Invalid aiv.toml{location}. Check the manifest fields. Use [encryption] cipher, key_id, key_env and [postgres] role. Never paste key material."
                ))
            } else {
                Diagnostic::project("A000", crate::show::Message::framed("aiv.toml · ".into(), &error.to_string()))
            }
        })
        .map_err(|mut found: Diagnostic| {
            // The message can hide the text. The offset only says where to look.
            let span = toml::from_str::<Source>(config).err().and_then(|e| e.span());
            found.offset = span.map_or(0, |span| span.start as u32);
            found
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
    super::outbound::validate(&m.outbound)?;
    if m.web.is_some() && m.access.is_none() {
        return Err(Diagnostic::project(
            "H001",
            "Web routes require a guarded [access] contract.",
        ));
    }
    for (operation, schema) in &m.transitions {
        let invalid = || {
            Diagnostic::project(
                "R010",
                format!(
                    "Transition {operation} requires a dedicated module with one matching export, no grants and no imports."
                ),
            )
        };
        let (module, name) = operation.split_once('.').ok_or_else(invalid)?;
        let policy = m.modules.get(module).ok_or_else(invalid)?;
        if !valid_name(module)
            // erlc flattens the module name and needs room for its .bea# temporary.
            || module.len() > 250
            || module.split('/').any(super::lexer::reserved)
            || module.starts_with("aiv/")
            || matches!(module, "aiv" | "gleam" | "aiv_entry" | "aiv_rt" | "aiv_json" | "aiv_search" | "aiv_value")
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
