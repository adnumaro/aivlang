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
    /// Stable logical primary IDs. Connection strings are deployment secrets.
    #[serde(default)]
    pub shards: Vec<String>,
    /// Include online ownership fences and the encrypted handoff journal.
    #[serde(default)]
    pub rebalance: bool,
    /// How many days the last backup lives, as the operator says. Without it nobody knows when the last
    /// copy of somebody who is erased is gone.
    pub backup_days: Option<u16>,
}

/// What the form of the people says.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct People {
    /// How many days an erasure can be undone.
    pub erase_days: u32,
}

/// Without a form the field has the value that a form starts with.
impl Default for People {
    fn default() -> Self {
        let start = |name| crate::form::PEOPLE.about(name).and_then(|field| field.start.parse().ok());
        Self { erase_days: start("erase_days").expect("a number of the Kit") }
    }
}

/// What a site says about its look. It changes no program and no page.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DesignLimits {
    /// The least contrast of a text and the color behind it.
    pub contrast: f64,
    /// Pairs of a design that pass with less, each as the Kit prints it: `#777777 on #ffffff`.
    pub low_contrast: Vec<String>,
}

/// The contrast that WCAG 2.2 asks of a text of normal size.
pub const CONTRAST: f64 = 4.5;

impl Default for DesignLimits {
    fn default() -> Self {
        Self { contrast: CONTRAST, low_contrast: Vec::new() }
    }
}

impl DesignLimits {
    /// Whether this text, as the Kit prints its color, may stand on this one. No setting lets a text
    /// have the color behind it.
    pub fn allow(&self, text: &str, fill: &str, ratio: f64) -> bool {
        let same = text.eq_ignore_ascii_case(fill);
        !same && (ratio >= self.contrast || self.low_contrast.iter().any(|pair| pair.eq_ignore_ascii_case(&format!("{text} on {fill}"))))
    }

    fn validate(&self) -> Result<(), Diagnostic> {
        if !(1.0..=21.0).contains(&self.contrast) {
            return Err(Diagnostic::project("A000", "aiv.toml · Give design.contrast a number from 1 to 21, as contrast = 4.5."));
        }
        // Chromium mixes colors that no six digits hold. The Kit prints those with their three parts.
        let part = |text: &str| text.parse::<f64>().is_ok_and(|n| (0.0..=1.0).contains(&n));
        let mixed = |text: &str| text.strip_prefix("color(srgb ").and_then(|own| own.strip_suffix(')')).is_some_and(|own| own.split(' ').count() == 3 && own.split(' ').all(part));
        let digits = |text: &str| text.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        let color = |text: &str| digits(text) || mixed(text);
        let pair = |pair: &String| pair.split_once(" on ").is_some_and(|(text, fill)| color(text) && color(fill));
        if !self.low_contrast.iter().all(pair) {
            return Err(Diagnostic::project("A000", "aiv.toml · Write each pair of design.low_contrast as the Kit prints it, first the text and then the color behind it: \"#777777 on #ffffff\"."));
        }
        Ok(())
    }
}

/// SQL projections require explicit visibility for every named column.
/// No wildcard or plaintext variant exists for transaction entries.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Encryption {
    Sealed(Seal),
    Projection { visible: BTreeMap<String, String> },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    /// The form that says all of this, as access/page. It is no part of the policy.
    #[serde(default, skip_serializing)]
    pub form: String,
    pub publish: Option<String>,
    pub minimum: Option<u8>,
    /// The lowest role that may share a record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<String>,
    #[serde(default)]
    pub read: BTreeMap<String, String>,
    /// Who learns a field that this policy keeps from them, under the field and what hands it on.
    /// The Kit finds that out, and an operator activates it with the rest.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub learns: BTreeMap<String, String>,
}

/// One kind of record of a service whose people are in the database.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindForms {
    pub access: Access,
    /// The field with the key of the record in which this one lies.
    pub within: Option<String>,
    /// The field with a name that no other record in the same one has.
    pub named: Option<String>,
    /// The lowest role that changes one.
    #[serde(default = "owner")]
    pub write: String,
    /// What each of these fields says in a record that everybody may see.
    #[serde(default)]
    pub when: BTreeMap<String, String>,
    /// About whom a record is, and each field that is about somebody else.
    pub whom: String,
    #[serde(default)]
    pub about: BTreeMap<String, String>,
    pub web: Option<Served>,
}

/// What people do with the records of one kind, at its address and on a page.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Served {
    /// The form that says it, as web/orders.
    pub form: String,
    pub base: String,
    pub list: bool,
    /// Whether a list begins with the record that came last.
    pub newest: bool,
    /// How many records of this kind each person can create.
    pub owned: Option<u32>,
    /// The operation that builds a new one.
    pub create: Option<String>,
    #[serde(default)]
    pub update: BTreeMap<String, String>,
    #[serde(default)]
    pub post: BTreeMap<String, String>,
    #[serde(default)]
    pub reads: BTreeMap<String, Vec<String>>,
}

impl Served {
    /// The module and the function of each query, with the fields that it reads.
    pub fn routes(&self) -> Vec<(&str, &str, &Vec<String>)> {
        routes(&self.post, &self.reads)
    }
}

fn routes<'a>(
    post: &'a BTreeMap<String, String>,
    reads: &'a BTreeMap<String, Vec<String>>,
) -> Vec<(&'a str, &'a str, &'a Vec<String>)> {
    let route = |(name, fields): (&String, &'a Vec<String>)| {
        let (module, function) = post.get(name)?.split_once('.')?;
        Some((module, function, fields))
    };
    reads.iter().filter_map(route).collect()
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
    /// The form of the service, as web/pages.
    pub form: String,
    pub base: String,
    #[serde(default)]
    pub records: BTreeMap<String, Records>,
    #[serde(default)]
    pub collection: bool,
    /// Maximum host-assigned records per preauthorized owner.
    pub owned: Option<u32>,
    #[serde(default)]
    pub collections: BTreeMap<String, Collection>,
    /// Each item of these lists gets an independent revision and transaction.
    #[serde(default)]
    pub documents: BTreeSet<String>,
    /// The primaries of `Postgres`, for a service whose documents move.
    #[serde(skip)]
    pub shards: BTreeSet<String>,
    #[serde(skip)]
    pub rebalance: bool,
    /// One room per existing item in each selected shared list.
    #[serde(default)]
    pub collaborate: BTreeSet<String>,
    #[serde(default)]
    pub post: BTreeMap<String, String>,
    /// The member fields that each route reads.
    #[serde(default)]
    pub reads: BTreeMap<String, Vec<String>>,
}

impl Web {
    /// The module and the function of each query, with the fields that it reads.
    pub fn routes(&self) -> Vec<(&str, &str, &Vec<String>)> {
        routes(&self.post, &self.reads)
    }
}

/// The module with the type Look and the function that gives its styles.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Looks {
    pub module: String,
    pub dress: String,
}

/// The pages of a program, for the type `Page` of a module.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pages {
    pub module: String,
    pub view: String,
    pub looks: Option<Looks>,
    /// The value with the pages that have fields and become files.
    pub write: Option<String>,
    /// The page for an address that leads to none.
    pub missing: Option<String>,
    /// The page for a view that fails.
    pub failed: Option<String>,
    /// The page for somebody who has to sign in first.
    pub sign_in: Option<String>,
    /// How long a browser stays signed in.
    pub session_minutes: u32,
    /// The other sites whose images a page can show, each as `form::origin` takes it.
    #[serde(default)]
    pub img: Vec<String>,
    #[serde(default)]
    pub page: BTreeMap<String, Address>,
}

/// What people can ask of a program, for the type `Act` of a module.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acts {
    pub module: String,
    /// The function with the page and the words after each act.
    pub done: String,
    /// The function with the words for a refusal of the service.
    pub refused: Option<String>,
    /// The function with the words for what the Kit finds wrong in a form.
    pub say: String,
    /// What the service does for an act, as task.change.
    #[serde(default)]
    pub does: BTreeMap<String, String>,
}

/// The address of one page: its path, and the fields of its query with what each is at the
/// start, as the form has them.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    pub path: String,
    #[serde(default)]
    pub state: BTreeMap<String, String>,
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
    /// Every kind of record of a service whose people are in the database. Then `access` and
    /// `web` say nothing.
    #[serde(default)]
    pub kinds: BTreeMap<String, KindForms>,
    pub pages: Option<Pages>,
    pub acts: Option<Acts>,
    pub people: Option<People>,
    #[serde(default)]
    pub design: DesignLimits,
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
    access: Option<Access>,
    web: Option<WebSource>,
    #[serde(default)]
    kinds: BTreeMap<String, KindForms>,
    pages: Option<Pages>,
    acts: Option<Acts>,
    people: Option<People>,
    #[serde(default)]
    design: DesignLimits,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WebSource {
    form: String,
    base: String,
    records: Option<BTreeMap<String, Records>>,
    #[serde(default)]
    collection: bool,
    owned: Option<u32>,
    collections: Option<BTreeMap<String, Collection>>,
    documents: Option<Vec<String>>,
    collaborate: Option<Vec<String>>,
    #[serde(default)]
    post: BTreeMap<String, String>,
    #[serde(default)]
    reads: BTreeMap<String, Vec<String>>,
}

/// The modules that the Kit puts beside those of a program. A module of a project with
/// one of these names would take its place.
const RESERVED: [&str; 8] = [
    "aiv", "gleam", "aiv_entry", "aiv_rt", "aiv_json", "aiv_search", "aiv_value", "aiv_bridge",
];

/// A name that no module of a project can have.
pub fn reserved_module(name: &str) -> bool {
    RESERVED.contains(&name) || name.starts_with("aiv/")
}

/// A name of a destination, a call or a field. No word of the language is one.
pub fn service_name(name: &str) -> bool {
    name.len() <= 64 && valid_name(name) && !name.contains('/') && !super::lexer::reserved(name)
}

/// The lists whose form says true for a field.
fn select_collections(
    field: &str,
    names: Option<Vec<String>>,
    owned: Option<u32>,
) -> Result<BTreeSet<String>, Diagnostic> {
    match names {
        Some(names) if owned.is_some() => Err(Diagnostic::project(
            "H001",
            format!(
                "{field}=true in collections/{} needs records that people share. Take it out, or owned out of the form of the service.",
                names.first().map_or("", String::as_str)
            ),
        )),
        names => Ok(names.unwrap_or_default().into_iter().collect()),
    }
}

impl Source {
    fn expand_web(&mut self, web: WebSource) -> Result<Web, Diagnostic> {
        let refuse = |why: &'static str| Err(Diagnostic::project("H001", why));
        let (shards, rebalance) = self
            .postgres
            .as_ref()
            .map_or((&[][..], false), |own| (&own.shards[..], own.rebalance));
        if web.records.is_some()
            && (web.collection
                || web.owned.is_some()
                || web.collections.is_some()
                || !shards.is_empty()
                || !web.post.is_empty())
        {
            return refuse(
                "A service with a form in contracts/records/ has no list, collections, queries or shards. Take them out or serve them separately.",
            );
        }
        if web.collections.is_some() && !web.collection {
            return refuse(
                "A service with forms in contracts/collections/ needs list=true in its form.",
            );
        }
        if web.collections.as_ref().is_some_and(|all| all.len() > 16) {
            return refuse("A service has at most 16 forms in contracts/collections/.");
        }
        let collections = web.collections.unwrap_or_default();
        let documents = select_collections("document", web.documents, web.owned)?;
        let mut names = BTreeSet::new();
        let named = |id: &String| {
            (1..=24).contains(&id.len())
                && id.starts_with(|c: char| c.is_ascii_lowercase())
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        };
        if (rebalance || !shards.is_empty())
            && (documents.is_empty()
                || web.owned.is_some()
                || !(2..=8).contains(&shards.len())
                || !shards.iter().all(|id| named(id) && names.insert(id.clone())))
        {
            return refuse(
                "postgres.shards needs a collection with document=true and 2 to 8 distinct primary names matching [a-z][a-z0-9_]{0,23}. Omit shards for a single server.",
            );
        }
        let collaborate = select_collections("rooms", web.collaborate, web.owned)?;
        if !documents.is_empty() && !collaborate.is_subset(&documents) {
            return refuse(
                "With documents, only a collection with document=true can have rooms=true.",
            );
        }
        if web.post.len() > 32 {
            return Err(Diagnostic::project(
                "H003",
                "A service has at most 32 forms in contracts/queries/.",
            ));
        }
        Ok(Web {
            form: web.form,
            base: web.base,
            records: web.records.unwrap_or_default(),
            collection: web.collection,
            owned: web.owned,
            collections,
            documents,
            shards: names,
            rebalance,
            collaborate,
            post: web.post,
            reads: web.reads,
        })
    }

    fn normalize(mut self) -> Result<Manifest, Diagnostic> {
        let servers = |own: &Postgres| own.rebalance || !own.shards.is_empty();
        if self.web.is_none() && self.postgres.as_ref().is_some_and(servers) {
            return Err(Diagnostic::project(
                "H001",
                "postgres.shards needs a web service with a collection that has document=true. Omit shards and rebalance for a single server.",
            ));
        }
        let web = self
            .web
            .take()
            .map(|web| self.expand_web(web))
            .transpose()?;
        if web
            .as_ref()
            .is_some_and(|web| !web.documents.is_empty() && !web.post.is_empty())
        {
            return Err(Diagnostic::project(
                "H001",
                "Take out the forms in contracts/queries/, or document=true. A query about the whole record cannot select the version of a document.",
            ));
        }
        // The rule of a kind of record is main of the module with its name, so a service with
        // roles starts there. With several kinds it is the first one that lies in no other.
        let own = self.access.as_ref().and_then(|access| access.form.strip_prefix("access/"));
        let first = || self.kinds.iter().find(|(_, kind)| kind.within.is_none()).or_else(|| self.kinds.iter().next());
        let started = own.or_else(|| first().map(|(name, _)| name.as_str())).map(str::to_owned);
        let Some(entry) = self.entry.or(started) else {
            return Err(Diagnostic::project(
                "A000",
                "aiv.toml names no entry. Write entry = \"main\" for a program that starts in src/main.aivl.",
            ));
        };
        let modules = self.modules.unwrap_or_default();
        Ok(Manifest {
            external: self.external,
            outbound: self.outbound,
            dispatch: self.dispatch,
            access: self.access,
            web,
            kinds: self.kinds,
            pages: self.pages,
            acts: self.acts,
            people: self.people,
            design: self.design,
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
const MOVED: &[(&str, &str)] = &[
    ("modules", "modules/MODULE"),
    ("intent", "modules/MODULE"),
    ("inputs", "modules/MODULE"),
    ("external", "modules/MODULE"),
    ("outbound", "outbound/NAME"),
    ("dispatch", "queue/RECORD"),
    ("access", "access/RECORD"),
    ("kinds", "access/RECORD"),
    ("web", "web/NAME"),
    ("pages", "pages/MODULE"),
    ("acts", "acts/MODULE"),
    ("people", "people/service"),
    ("transitions", "transitions/MODULE"),
];

/// What a person writes in aiv.toml. Only the Kit writes the tables of a contract,
/// from the forms, and `manifest` reads both.
pub fn configuration(config: &str) -> Result<(), Diagnostic> {
    // A text that is no TOML is refused where it is read.
    let Ok(table) = config.parse::<toml::Table>() else {
        return Ok(());
    };
    if table.contains_key("ui") || table.get("web").is_some_and(|web| web.get("ui").is_some()) {
        return Err(Diagnostic::project(
            "A000",
            "aiv.toml · This Kit cannot serve UI pages. Use a matching earlier Kit to run this project.",
        ));
    }
    let moved = MOVED.iter().find(|(name, _)| table.contains_key(*name));
    let visible = || table.get("encryption")?.get("visible");
    let (name, form) = match moved {
        Some((name, form)) => (*name, *form),
        None if visible().is_some() => ("encryption.visible", "visible/TABLE"),
        None => {
            let known = ["entry", "design", "encryption", "postgres", "edition"];
            return match table.keys().find(|name| !known.contains(&name.as_str())) {
                Some(name) => Err(Diagnostic::project(
                    "A000",
                    format!(
                        "aiv.toml · It has no {name}. It holds entry, [design], [encryption] and [postgres], and a contract is a form in contracts/."
                    ),
                )),
                None => Ok(()),
            };
        }
    };
    let known = table.get("modules").and_then(own).filter(|_| name == "modules");
    let form = known.unwrap_or_else(|| form.into());
    Err(Diagnostic::project(
        "A000",
        format!(
            "aiv.toml · [{name}] is a contract, and this file holds none. Fill its form with aivk form {form} and take the table out."
        ),
    ))
}

/// The form of the first module in an old table, with the values that it had.
fn own(modules: &toml::Value) -> Option<String> {
    let (name, policy) = modules.as_table()?.iter().find(|(name, _)| valid_name(name))?;
    let mut command = format!("modules/{name}");
    for field in ["exports", "imports", "calls", "grants"] {
        let all = policy.get(field).and_then(|own| own.as_array());
        let all = all.map(|all| all.iter().filter_map(|one| one.as_str()).collect::<Vec<_>>());
        // The message repeats nothing that is no name.
        let word = |b: u8| b.is_ascii_alphanumeric() || b"_/.<>".contains(&b);
        let value = match all {
            Some(all) if !all.iter().all(|one| one.bytes().all(word)) => return None,
            Some(all) if !all.is_empty() => all.join(","),
            _ if field == "exports" => "none".into(),
            _ => continue,
        };
        command += &format!(" {}", crate::form::argument(&format!("{field}={value}")));
    }
    Some(command)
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
            let own = |modules: &toml::Table| {
                let named = modules.iter().find(|(_, own)| own.get("effects").is_some());
                named.map(|(name, _)| name.clone())
            };
            let modules = table.as_ref().and_then(|t| t.get("modules"));
            if let Some(module) = modules.and_then(|m| m.as_table()).and_then(own) {
                return Diagnostic::project("A000", format!(
                    "contracts/modules/{module}.aivf · effects is for a source in Gleam. The header of an Aiv function names its effects, so write effects=none."
                ));
            }
            // Escaped table names can hide a sensitive section from a text search.
            if ["encryption", "postgres", "outbound", "\\"].iter().any(|key| config.contains(key)) {
                let location = error.span().map(|s| format!(" near byte {}", s.start)).unwrap_or_default();
                Diagnostic::project("A000", format!(
                    "Invalid aiv.toml{location}. Check the manifest fields. Use [encryption] cipher, key_id, key_env and [postgres] role, with backup_days, and shards and rebalance for several servers. Never paste key material."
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
            "Use strict, warn or skip for advisories, as aivk form modules/MODULE advisories=strict.",
        ));
    }
    m.design.validate()?;
    super::outbound::validate(&m.outbound)?;
    if m.web.is_some() && m.access.is_none() {
        return Err(Diagnostic::project(
            "H001",
            "A web service needs a form in contracts/access/.",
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
            || reserved_module(module)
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
