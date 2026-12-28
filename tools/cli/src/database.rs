//! The compiler fixes the storage policy. Neither a request nor an Aiv function
//! can select an SQL role, a key reference, or a more permissive cipher.
use aiv_transition::show::{Message};
use crate::{
    Diagnostic,
    project::{Checked, Entry},
};
use aiv_transition::{Encryption, Postgres, Seal};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};

type Result<T> = std::result::Result<T, Diagnostic>;
#[cfg(feature = "server")]
mod live;
#[cfg(feature = "server")]
pub(crate) use live::{People, STARTED, policy_template, probe_cipher, stopped, token_fingerprint};

pub(crate) enum Storage {
    Transaction(Seal, String, bool),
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
        Storage::Transaction(seal, role, read_only) => json!({
            "encryption":seal, "role":role, "policy":if *read_only {"read-only"} else {"append-only"},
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
    encryption: Option<Encryption>,
    postgres: Option<Postgres>,
    distributed: bool,
) -> Result<Option<Storage>> {
    match (mode, encryption, postgres) {
        (
            Entry::Transaction | Entry::Private,
            Some(Encryption::Sealed(seal)),
            Some(Postgres { role, .. }),
        ) => {
            if !matches!(seal.cipher.as_str(), "aes-256-gcm" | "chacha20-poly1305") {
                return Err(invalid(
                    "Select aes-256-gcm or chacha20-poly1305 in [encryption].",
                ));
            }
            if !seal.key_id.starts_with(|c: char| c.is_ascii_alphanumeric())
                || seal.key_id.len() > 63
                || !seal
                    .key_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return Err(invalid(
                    "Use a non-secret key_id of 1–63 ASCII letters, digits, dots, underscores or hyphens starting with a letter or digit.",
                ));
            }
            if !(1..=63).contains(&seal.key_env.len())
                || !seal.key_env.starts_with(|c: char| c.is_ascii_uppercase())
                || !seal
                    .key_env
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
                || aivlang::BEAM_ENV.contains(&seal.key_env.as_str())
                || distributed
                    && (seal.key_env.starts_with("AIV_DATABASE_URL_")
                        || seal.key_env == "AIV_SHARD")
                || matches!(
                    seal.key_env.as_str(),
                    "AIV_ADMIN_DATABASE_URL"
                        | "AIV_DATABASE_URL"
                        | "AIV_PG_CA_FILE"
                        | "AIV_PG_KEY_EXCHANGE"
                        | "AIV_TEST_RECORD_TIME"
                        | "AIV_TEST_DATABASE_URL"
                        | "AIV_TRACE"
                        | "AIV_IDENTITY_FILE"
                        | "ERL_CRASH_DUMP_SECONDS"
                )
            {
                return Err(invalid(
                    "Set key_env to a dedicated uppercase environment variable name. Never include a key in aiv.toml.",
                ));
            }
            if !valid_service_role(&role) {
                return Err(invalid(
                    "Use a dedicated non-owner PostgreSQL login with a short lowercase identifier.",
                ));
            }
            Ok(Some(Storage::Transaction(
                seal,
                role,
                *mode == Entry::Private,
            )))
        }
        (Entry::Transaction | Entry::Private, ..) => Err(invalid(
            "Transactions and protected replies require [encryption] cipher, key_id, key_env and [postgres] role in aiv.toml. Plaintext is unavailable.",
        )),
        (_, None, None) => Ok(None),
        (_, Some(Encryption::Projection { visible }), None) if !visible.is_empty() => {
            Ok(Some(Storage::Visible(visible)))
        }
        _ => Err(invalid(
            "Only transaction entries use a sealed ledger and PostgreSQL role. SQL projections require a form in contracts/visible/ for each table.",
        )),
    }
}

pub(crate) fn contract(app: &Checked) -> Result<(&Seal, &str)> {
    match &app.storage {
        Some(Storage::Transaction(seal, role, _)) => Ok((seal, role)),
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
