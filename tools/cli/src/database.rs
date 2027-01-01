//! The compiler fixes the storage policy. Neither a request nor an Aiv function
//! can select an SQL role, and no project selects a cipher.
use aiv_transition::show::{Message};
use crate::{
    Diagnostic,
    project::{Checked, Entry},
};
use aiv_transition::Postgres;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};

type Result<T> = std::result::Result<T, Diagnostic>;
#[cfg(feature = "server")]
mod live;
#[cfg(feature = "server")]
pub(crate) use live::{People, STARTED, policy_template, probe_cipher, stopped, token_fingerprint};

/// The variable with the path of the file that has the root key of a namespace.
pub(crate) const KEY_FILE: &str = "AIV_KEY_FILE";

/// The one cipher, which no project chooses.
pub(crate) const CIPHER: &str = "xaes-256-gcm";

pub(crate) enum Storage {
    Transaction(String, bool),
    Visible(BTreeMap<String, String>),
}

// Keep the original visible metadata separate from plaintext application fields.
// The projection uses this exact order when authenticating each stored frame.
const LEDGER_METADATA: [&str; 5] = ["schema", "contract", "revision", "size", "equality indexes"];

fn ledger_fields(app: &Checked) -> &[String] {
    app.gate
        .as_ref()
        .map_or(&[], |gate| gate.exposed.as_slice())
}

pub(crate) fn storage_report(app: &Checked) -> Option<Value> {
    Some(match app.storage.as_ref()? {
        Storage::Transaction(role, read_only) => json!({
            "encryption":CIPHER, "role":role, "policy":if *read_only {"read-only"} else {"append-only"},
            "visible":LEDGER_METADATA, "sql_plaintext":ledger_fields(app)
        }),
        Storage::Visible(fields) => {
            let columns: Vec<_> = fields
                .iter()
                .flat_map(|(table, names)| {
                    names
                        .split_ascii_whitespace()
                        .map(move |name| format!("{table}.{name}"))
                })
                .collect();
            json!({"encryption":"explicit SQL visibility","visible":fields,"sql_plaintext":columns})
        }
    })
}

fn invalid(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("P401", message)
}

fn name(s: &str) -> bool {
    s.len() <= 41
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// The name after --postgres, which the file with the root key has too.
#[cfg(feature = "server")]
pub(crate) fn namespace(own: &str) -> Result<()> {
    match name(own) {
        true => Ok(()),
        false => Err(invalid("Use a lowercase PostgreSQL namespace matching [a-z][a-z0-9_]{0,40}.")),
    }
}

pub(crate) fn valid_service_role(role: &str) -> bool {
    name(role)
        && !role.starts_with("pg_")
        && !matches!(
            role,
            "public" | "postgres" | "current_user" | "session_user"
        )
}

pub(crate) fn storage(
    mode: &Entry,
    visible: BTreeMap<String, String>,
    postgres: Option<Postgres>,
) -> Result<Option<Storage>> {
    let sealed = matches!(mode, Entry::Transaction | Entry::Private);
    match postgres {
        Some(Postgres { role, .. }) if sealed && visible.is_empty() => {
            if !valid_service_role(&role) {
                return Err(invalid(
                    "Use a dedicated non-owner PostgreSQL login with a short lowercase identifier.",
                ));
            }
            Ok(Some(Storage::Transaction(role, *mode == Entry::Private)))
        }
        _ if sealed => Err(invalid(
            "Transactions and protected replies require [postgres] role in aiv.toml. Plaintext is unavailable.",
        )),
        None if visible.is_empty() => Ok(None),
        None => Ok(Some(Storage::Visible(visible))),
        Some(_) => Err(invalid(
            "Only transaction entries use a sealed ledger and PostgreSQL role. SQL projections require a form in contracts/visible/ for each table.",
        )),
    }
}

/// The login of the service, which only a transaction or a protected reply has.
#[cfg(feature = "server")]
pub(crate) fn login(app: &Checked) -> Result<&str> {
    match &app.storage {
        Some(Storage::Transaction(role, _)) => Ok(role),
        _ => Err(invalid("Expected an encrypted Aiv transaction entry.")),
    }
}

#[derive(clap::Args)]
pub(crate) struct Target {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// An isolated ledger name, never a connection string.
    #[arg(long, value_name = "NAMESPACE")]
    pub(crate) postgres: String,
}
