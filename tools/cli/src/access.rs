//! Derive a field filter and a separately bound storage format. The voter
//! never receives credentials, the identity directory or the disclosure map.
use crate::{Diagnostic, project::Checked, resources::Record, runtime};
use aiv_transition::{Access, Web, form::text_of};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) struct Gate {
    pub policy: Access,
    pub digest: String,
    pub unary: bool,
    pub owned: Option<u32>,
    pub related: Option<String>,
    pub documents: bool,
    pub exposed: Vec<String>,
    /// The fields that a page gets, each with whether every reader has it.
    pub shown: Vec<(String, bool)>,
    roles: BTreeMap<String, String>,
}

fn invalid(reason: &'static str) -> Diagnostic {
    Diagnostic::project("P420", reason)
}

/// The rule and the queries are pure, which their own checks say. With pages (`paged`) other
/// functions can have an effect, and crate::pages says which one a view may have.
pub(crate) fn check(
    app: &Checked,
    policy: Access,
    web: Option<&Web>,
    paged: bool,
) -> Result<Gate, Diagnostic> {
    if app.vote_shape.is_none() || !paged && app.effects.values().any(|e| !e.is_empty()) {
        return Err(invalid(
            "Access requires a typed transaction and pure application modules.",
        ));
    }
    if !matches!(
        (&policy.publish, policy.minimum),
        (None, None) | (Some(_), Some(1..=64))
    ) {
        return Err(invalid(
            "Pair publish with minimum between 1 and 64, or omit both for owner writes.",
        ));
    }
    let entry = app.modules[&app.entry]
        .definitions
        .functions
        .iter()
        .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == "main"))
        .unwrap();
    let unary = entry.arguments.len() == 1;
    let (module, record, _) = entry.arguments[usize::from(!unary)]
        .type_
        .named_type_information()
        .unwrap();
    let own = format!("access/{}", text_of(&record));
    if !policy.form.is_empty() && policy.form != own {
        return Err(Diagnostic::project(
            "P420",
            format!(
                "contracts/{}.aivf · {record} is the record of {}.main, so its form is {own}. Give this one that name.",
                policy.form, app.entry
            ),
        ));
    }
    let shape = app.modules[module.as_str()]
        .definitions
        .custom_types
        .iter()
        .find(|t| t.name == record)
        .unwrap();
    let fields = &shape.constructors[0].arguments;
    let mut roles = BTreeMap::new();
    let mut exposed = Vec::new();
    for field in fields {
        let name = field.label.as_ref().unwrap().1.to_string();
        let access = policy.read.get(&name).map_or("owner", String::as_str);
        let role = access.strip_suffix(" Exp").unwrap_or(access);
        if !matches!(role, "owner" | "editor" | "member" | "public") {
            return Err(invalid(
                "Use one read role (owner, editor, member or public) and optionally Exp.",
            ));
        }
        let (m, t, _) = field.type_.named_type_information().unwrap();
        let tags = app
            .modules
            .get(m.as_str())
            .and_then(|module| {
                module
                    .definitions
                    .custom_types
                    .iter()
                    .find(|def| def.name == t)
            })
            .filter(|def| def.constructors.iter().all(|c| c.arguments.is_empty()));
        if Some(&name) == policy.publish.as_ref()
            && !tags.is_some_and(|def| {
                def.constructors.len() == 2
                    && ["Draft", "Published"]
                        .iter()
                        .all(|tag| def.constructors.iter().any(|c| c.name == *tag))
            })
        {
            return Err(invalid(
                "The published field must have exactly the tags Draft and Published.",
            ));
        }
        if access != role {
            if !(tags.is_some()
                || m == aiv_core::type_::PRELUDE_MODULE_NAME
                    && matches!(t.as_str(), "String" | "Bool" | "Int"))
            {
                return Err(invalid(
                    "Expose only a reviewed scalar or fieldless enum. Nested values stay encrypted.",
                ));
            }
            exposed.push(name.clone());
        }
        roles.insert(name, role.to_owned());
    }
    let mut named = policy.read.keys().chain(policy.publish.iter());
    if let Some(name) = named.find(|name| !roles.contains_key(*name)) {
        let known: Vec<_> = roles.keys().map(String::as_str).collect();
        return Err(Diagnostic::project(
            "P420",
            format!(
                "contracts/{own}.aivf · The record {record} has no field {name}. It has {}.",
                known.join(", ")
            ),
        ));
    }
    let mut terms = json!({"access":policy,"record":app.vote_shape,"v":2});
    if let Some(delivery) = &app.dispatch {
        // Who may write an outcome is part of what an operator activates.
        terms["queue"] = json!([
            delivery.on,
            delivery.people,
            delivery.also.keys().collect::<Vec<_>>()
        ]);
    }
    let digest = runtime::shape_id(&terms.to_string());
    let shown = Record::new(&policy, web).shown(roles.keys());
    Ok(Gate {
        policy,
        digest,
        owned: None,
        related: None,
        documents: false,
        exposed,
        shown,
        roles,
        unary,
    })
}

impl Gate {
    pub(crate) fn can_read(&self, role: &str, field: &str) -> bool {
        self.roles.get(field).is_some_and(|label| match label.as_str() {
            "public" => true,
            "member" => role != "public",
            "editor" => matches!(role, "editor" | "owner"),
            _ => role == "owner",
        })
    }

    /// Whether somebody who has not signed in reads a part of a record.
    pub(crate) fn open(&self) -> bool {
        self.shown.iter().any(|(field, _)| self.can_read("public", field))
    }

    /// The fields that a page gets, each with who reads it.
    pub(crate) fn readers(&self) -> BTreeMap<&str, &str> {
        let reader = |(field, _): &'_ (String, bool)| self.roles.get_key_value(field);
        let named = self.shown.iter().filter_map(reader);
        named.map(|(field, role)| (field.as_str(), role.as_str())).collect()
    }

    pub fn report(&self) -> Value {
        let mut report = json!({"policy":self.digest,"vote":if self.unary {"predicate"}else{"decision"},"read":self.roles,"sql_plaintext":self.exposed,"write":"owner","publish":self.policy.publish,"minimum":self.policy.minimum,"identity":"operator_directory","delivery":"filtered","writer":"sealed_per_revision","receipts":"same_actor","request_ids":"per_actor_and_record"});
        if self.owned.is_some() {
            report["identity"] = json!("operator_owners");
            report["delivery"] = json!("owner_only");
            if let Some(role) = &self.policy.share {
                report["delivery"] = json!("filtered");
                report["share"] = json!(role);
            }
            report["request_ids"] = json!("per_owner");
        }
        if self.related.is_some() {
            report["collection_writes"] = json!("contracts/collections");
            if self.documents {
                report["document_request_ids"] = json!("per_actor_project_and_document");
            }
        }
        report
    }
    #[cfg(feature = "server")]
    pub fn host(&self) -> String {
        let field = self.policy.publish.as_deref().unwrap_or("");
        let minimum = self.policy.minimum.unwrap_or_default();
        let rules = self
            .roles
            .iter()
            .map(|(k, r)| format!("<<\"{k}\">> => {r}"))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "gate_policy() -> {{<<\"{}\">>, <<\"{field}\">>, {minimum}, #{{{rules}}}}}.\n",
            self.digest
        )
    }
}
