//! A manifest grant authorizes a built-in module. Source imports and effect
//! annotations never create grants. Each module owns distinct opaque types.
use crate::{Diagnostic, KNOWN, Policy};
use aiv_core::parse::{Token, lexer::make_tokenizer};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub const PREFIX: &str = "aiv/store/";

/// The type of the key of each kind of record has a module of its own. A record can hold the
/// key of another one, and the store of a kind needs the types of its fields, so one module
/// for both would need itself.
pub const KEYS: &str = "aiv/key/";

/// Who may read a field, from the fewest people to the most.
pub(crate) const READERS: [&str; 4] = ["owner", "editor", "member", "public"];

/// The place of a role among the readers. A field that nobody mentions is for the owner.
pub(crate) fn reader(role: &str) -> usize {
    let role = role.strip_suffix(" Exp").unwrap_or(role);
    READERS.iter().position(|own| *own == role).unwrap_or(0)
}

/// A kind of record of a service, which its pages read from the store with its name.
pub(crate) struct Record {
    pub(crate) name: String,
    read: BTreeMap<String, String>,
    /// The fields that are stored apart. In a service with documents each item of a list is.
    apart: BTreeSet<String>,
    /// Whether nobody but the owner reads a record.
    alone: bool,
    /// Whether the people and the records of the service are rows of the database.
    rows: bool,
    /// The field with the key of the record in which one lies.
    pub(crate) within: Option<String>,
    /// Whether each has a name that no other one in the same record has.
    named: bool,
    listed: bool,
    owned: bool,
}

/// What says that a field with this name is no key of the record around.
pub(crate) fn apart(kind: &str, record: &str, field: &str, others: &[&str]) -> crate::Diagnostic {
    crate::Diagnostic::project("H014", format!(
        "contracts/access/{kind}.aivf · within.field · {field} says in which record a {record} lies, so its type is the key of another kind, as {field} {}.Key. There is {}.",
        others.first().unwrap_or(&"shop"),
        if others.is_empty() { "none".to_owned() } else { others.join(", ") }
    ))
}

/// Every kind of record that the forms of a service name.
pub(crate) fn records(
    access: Option<&aiv_transition::Access>,
    web: Option<&aiv_transition::Web>,
    kinds: &BTreeMap<String, aiv_transition::KindForms>,
) -> Vec<Record> {
    let of_file = access.map(|access| {
        let documents = web.filter(|web| !web.documents.is_empty());
        let apart = documents.map(|web| web.collections.keys().cloned().collect());
        Record {
            name: named(access).to_owned(),
            read: access.read.clone(),
            apart: apart.unwrap_or_default(),
            alone: web.is_some_and(|web| web.owned.is_some()),
            rows: false,
            within: None,
            named: false,
            listed: web.is_some_and(|web| web.collection),
            owned: false,
        }
    });
    let of_rows = kinds.iter().map(|(name, kind)| Record {
        name: name.clone(),
        read: kind.access.read.clone(),
        apart: BTreeSet::new(),
        // Nobody has a role by the record above, and nobody can give one.
        alone: kind.within.is_none() && kind.access.share.is_none(),
        rows: true,
        within: kind.within.clone(),
        named: kind.named.is_some(),
        listed: kind.web.as_ref().is_some_and(|web| web.list),
        owned: kind.web.as_ref().is_some_and(|web| web.owned.is_some()),
    });
    of_file.into_iter().chain(of_rows).collect()
}

impl Record {
    fn role(&self, field: &str) -> usize {
        self.read.get(field).map_or(0, |role| reader(role))
    }

    /// Whether somebody who has not signed in reads a part of a record.
    pub(crate) fn open(&self) -> bool {
        self.read.values().any(|role| reader(role) == 3)
    }

    /// Whether everybody who reads a record reads this field. Another field is a Result for a
    /// view, so that nobody forgets who does not see it.
    fn plain(&self, field: &str) -> bool {
        let own = self.role(field);
        let most = self.read.values().map(|role| reader(role)).max().unwrap_or(0);
        match (self.rows, self.open()) {
            // Whoever reads no field of a record does not get it.
            (true, open) => self.alone && !open || own == most,
            // Somebody who has not signed in reads a record that has a public field.
            (false, true) => own == 3,
            (false, false) => self.alone || own == 2,
        }
    }

    fn holds(&self, field: &str) -> bool {
        !self.apart.contains(field)
    }

    /// The fields that a view gets, each with whether everybody has it.
    pub(crate) fn shown<'f>(&self, fields: impl Iterator<Item = &'f String>) -> Vec<(String, bool)> {
        let held = fields.filter(|field| self.holds(field));
        held.map(|field| (field.clone(), self.plain(field))).collect()
    }

    /// The questions with which a view gets a list, by the name of the function.
    pub(crate) fn lists(&self) -> Vec<&'static str> {
        let all = [
            ("list", self.listed),
            ("mine", self.listed && self.owned),
            ("public", self.listed && self.rows && self.open()),
        ];
        all.into_iter().filter(|(_, has)| *has).map(|(name, _)| name).collect()
    }

    /// The module that a view imports. `fields` has each field with its type as a module of
    /// this program writes it, and `modules` says which name stands for which of them.
    pub(crate) fn source(&self, fields: &[(String, String)], modules: &[String]) -> String {
        let name = &self.name;
        let mut out = format!("import {KEYS}{name} as own\n");
        for (at, module) in modules.iter().enumerate() {
            writeln!(out, "import {module} as m{at}").unwrap();
        }
        let field = |(field, ty): &(String, String)| match self.plain(field) {
            true => format!("{field}: {ty}"),
            false => format!("{field}: Result({ty}, Nil)"),
        };
        let held = fields.iter().filter(|(field, _)| self.holds(field));
        let held: Vec<_> = held.map(field).collect();
        write!(
            out,
            r#"pub type Key = own.Key
pub fn key(id: String) -> own.Key {{ own.key(id) }}
pub type Shown {{ Shown({}) }}
pub type Found {{ Found(key: own.Key, version: Int, value: Shown) }}
@external(erlang, "aiv_rt", "asked")
fn found(question: String, record: String, key: own.Key) -> Result(Found, Nil)
pub fn get(key: own.Key) -> Result(Found, Nil) {{ found("get", "{name}", key) }}
"#,
            held.join(", ")
        )
        .unwrap();
        if self.rows {
            write!(
                out,
                r#"@external(erlang, "aiv_rt", "asked")
fn several(question: String, record: String, keys: List(own.Key)) -> List(Found)
pub fn many(keys: List(own.Key)) -> List(Found) {{ several("many", "{name}", keys) }}
"#
            )
            .unwrap();
        }
        // The type of the key of the record above.
        let above = self.within.as_ref().and_then(|own| fields.iter().find(|(field, _)| field == own));
        if self.named {
            let (takes, place) = match above {
                Some((_, ty)) => (format!("above: {ty}, "), "Ok(above)"),
                None => (String::new(), "Error(Nil)"),
            };
            write!(
                out,
                r#"@external(erlang, "aiv_rt", "asked")
fn called(question: String, record: String, place: #(a, String)) -> Result(Found, Nil)
pub fn named({takes}name: String) -> Result(Found, Nil) {{ called("named", "{name}", #({place}, name)) }}
"#
            )
            .unwrap();
        }
        let lists = self.lists();
        if !lists.is_empty() {
            out += r#"pub type Listed { Listed(items: List(Found), next: Result(String, Nil)) }
@external(erlang, "aiv_rt", "asked")
fn listed(question: String, record: String, place: #(a, Result(String, Nil))) -> Listed
"#;
        }
        for list in lists {
            // What a person owns can lie in several records.
            let (takes, place) = match above.filter(|_| list != "mine") {
                Some((_, ty)) => (format!("above: {ty}, "), "Ok(above)"),
                None => (String::new(), "Error(Nil)"),
            };
            writeln!(
                out,
                r#"pub fn {list}({takes}after: Result(String, Nil)) -> Listed {{ listed("{list}", "{name}", #({place}, after)) }}"#
            )
            .unwrap();
        }
        out
    }
}

/// The module with the type of the key of a kind of record. Each kind has its own.
pub(crate) const KEY: &str =
    "pub opaque type Key { Key(String) }\npub fn key(id: String) -> Key { Key(id) }\n";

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
