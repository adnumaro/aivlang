//! A manifest grant authorizes a built-in module. Source imports and effect
//! annotations never create grants. Each module owns distinct opaque types.
use crate::{Diagnostic, KNOWN, Policy};
use aiv_core::parse::{Token, lexer::make_tokenizer};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub const PREFIX: &str = "aiv/store/";

/// The record of a service, which its pages read from the store with its name.
pub(crate) struct Record<'a> {
    access: &'a aiv_transition::Access,
    web: Option<&'a aiv_transition::Web>,
}

impl<'a> Record<'a> {
    pub(crate) fn new(
        access: &'a aiv_transition::Access,
        web: Option<&'a aiv_transition::Web>,
    ) -> Self {
        Self { access, web }
    }

    /// Its name in the form, as `task` for access/task.
    pub(crate) fn name(&self) -> &'a str {
        named(self.access)
    }

    /// Whether everybody who reads a record reads this field. Another field is a Result for a
    /// view, so that nobody forgets who does not see it.
    fn plain(&self, field: &str) -> bool {
        let role = |role: &String| role.strip_suffix(" Exp").unwrap_or(role).to_owned();
        let own = self.access.read.get(field).map(role);
        // Somebody who has not signed in reads a record that has a public field.
        if self.access.read.values().any(|one| role(one) == "public") {
            return own.as_deref() == Some("public");
        }
        let alone = self.access.share.is_none() && self.web.is_some_and(|web| web.owned.is_some());
        alone || own.as_deref() == Some("member")
    }

    /// Whether the record holds this field. In a service with documents each item of a list is
    /// stored alone.
    fn holds(&self, field: &str) -> bool {
        let apart = |web: &aiv_transition::Web| !web.documents.is_empty() && web.collections.contains_key(field);
        !self.web.is_some_and(apart)
    }

    /// The fields that a view gets, each with whether everybody has it.
    pub(crate) fn shown<'f>(&self, fields: impl Iterator<Item = &'f String>) -> Vec<(String, bool)> {
        let held = fields.filter(|field| self.holds(field));
        held.map(|field| (field.clone(), self.plain(field))).collect()
    }

    pub(crate) fn listed(&self) -> bool {
        self.web.is_some_and(|web| web.collection)
    }

    /// The module that a view imports. `fields` has each field with its type as a module of
    /// this program writes it, and `modules` says which name stands for which of them.
    pub(crate) fn source(&self, fields: &[(String, String)], modules: &[String]) -> String {
        let name = self.name();
        let mut out = String::new();
        for (at, module) in modules.iter().enumerate() {
            writeln!(out, "import {module} as m{at}").unwrap();
        }
        let field = |(field, ty): &(String, String)| match self.plain(field) {
            true => format!("{field}: {ty}"),
            false => format!("{field}: Result({ty}, Nil)"),
        };
        let fields = fields.iter().filter(|(field, _)| self.holds(field));
        let fields: Vec<_> = fields.map(field).collect();
        write!(
            out,
            r#"pub opaque type Key {{ Key(String) }}
pub fn key(id: String) -> Key {{ Key(id) }}
pub type Shown {{ Shown({}) }}
pub type Found {{ Found(key: Key, version: Int, value: Shown) }}
@external(erlang, "aiv_rt", "asked")
fn found(question: String, record: String, key: String) -> Result(Found, Nil)
pub fn get(key: Key) -> Result(Found, Nil) {{
  let Key(id) = key
  found("get", "{name}", id)
}}
"#,
            fields.join(", ")
        )
        .unwrap();
        if self.listed() {
            write!(
                out,
                r#"pub type Listed {{ Listed(items: List(Found), next: Result(String, Nil)) }}
@external(erlang, "aiv_rt", "asked")
fn listed(question: String, record: String, after: Result(String, Nil)) -> Listed
pub fn list(after: Result(String, Nil)) -> Listed {{ listed("list", "{name}", after) }}
"#
            )
            .unwrap();
        }
        out
    }
}

/// The name of the record in the form of its readers.
pub(crate) fn named(access: &aiv_transition::Access) -> &str {
    access.form.strip_prefix("access/").unwrap_or_default()
}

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
