//! The compiler fixes the storage policy. Neither a request nor an Aiv function
//! can select an SQL role, a key reference, or a more permissive cipher.
mod shards;
use crate::{
    Diagnostic,
    db_policy::{self, Plan},
    project::{Checked, Entry},
    runtime,
};
use aiv_transition::{Encryption, Postgres, Seal};
use postgres::{Client, NoTls, config::Host};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

type Result<T> = std::result::Result<T, Diagnostic>;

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

fn invalid(message: impl Into<String>) -> Diagnostic {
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
) -> Result<Option<Storage>> {
    match (mode, encryption, postgres) {
        (
            Entry::Transaction | Entry::Private,
            Some(Encryption::Sealed(seal)),
            Some(Postgres { role }),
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
                || matches!(
                    seal.key_env.as_str(),
                    "AIV_ADMIN_DATABASE_URL"
                        | "AIV_DATABASE_URL"
                        | "AIV_DATABASE_SHARDS"
                        | "AIV_ADMIN_DATABASE_SHARDS"
                        | "AIV_TEST_DATABASE_URL"
                        | "AIV_TEST_SECOND_DATABASE_URL"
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
            "Only transaction entries use a sealed ledger and PostgreSQL role. SQL projections require explicit [encryption.visible] columns.",
        )),
    }
}

pub(crate) fn contract(app: &Checked) -> Result<(&Seal, &str)> {
    match &app.storage {
        Some(Storage::Transaction(seal, role, _)) => Ok((seal, role)),
        _ => Err(invalid("Expected an encrypted Aiv transaction entry.")),
    }
}

/// Run only the trusted codec under the local provider. Application source,
/// environment key references and credentials never enter the probe.
pub(crate) fn probe_cipher(app: &Checked) -> Result<()> {
    let (seal, _) = contract(app)?;
    let fail = || {
        Diagnostic::project(
            "P423",
            "Could not confirm the configured cipher with the local OTP storage codec.",
        )
    };
    let stage = tempfile::tempdir()?;
    let script = concat!(
        include_str!("../runtime/crypto_check.escript"),
        "\n",
        include_str!("../runtime/seal.hrl")
    );
    fs::write(stage.path().join("probe.escript"), script)?;
    let output = aivlang::beam_command("escript", &[])
        .current_dir(stage.path())
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("probe.escript")
        .arg(&seal.cipher)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| fail())?;
    let result: Value = serde_json::from_slice(&output.stdout).map_err(|_| fail())?;
    if !output.status.success()
        || result["cipher"] != seal.cipher
        || result["round_trip"] != true
        || result["rejected"] != json!(["changed_tag", "changed_revision", "wrong_scope"])
        || !result["providers"]
            .as_array()
            .is_some_and(|libs| !libs.is_empty() && libs.iter().all(Value::is_string))
        || !result["otp"].is_string()
    {
        return Err(fail());
    }
    println!(
        "{}",
        json!({"ok":true,"scope":"local_storage_codec","cipher":seal.cipher,
        "providers":result["providers"],"otp":result["otp"],"round_trip":true,"rejected":result["rejected"],
        "unverified":["deployment_key","database","service_process"]})
    );
    Ok(())
}

/// Keep the generated service's catalog gate identical to the CLI audit.
/// The only substitution is a validated identifier. The developer's role
/// may not collide with the schema placeholder (longer than a role).
pub(crate) fn policy_template(
    role: &str,
    read_only: bool,
    projected: bool,
    guarded: bool,
) -> Result<String> {
    let placeholder = "namespace_for_aiv_generated_policy_000000";
    let token = format!("aiv_tx_{placeholder}");
    let query =
        db_policy::guard(placeholder, role, read_only, projected, guarded).map_err(invalid)?;
    let plan = Plan {
        namespace: placeholder,
        read_only,
        projected,
        guarded,
        role,
        shape: "",
        cipher: "",
        key_id: "",
        proof: "",
    };
    let statements = db_policy::import_sql(&plan).map_err(invalid)?;
    let embed = |sql: &str| {
        let escaped = sql
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        format!("binary:replace(<<\"{escaped}\"/utf8>>, <<\"{token}\">>, pg_schema(Ns), [global])")
    };
    let import = statements
        .iter()
        .map(|sql| {
            if sql == &query {
                "pg_policy_query(Ns)".to_owned()
            } else {
                embed(sql)
            }
        })
        .collect::<Vec<_>>()
        .join(",\n    ");
    Ok(format!(
        "pg_policy_query(Ns) -> {}.\npg_import_sql(Ns) -> [\n    {import}].",
        embed(&query)
    ))
}

#[derive(clap::Args)]
pub(crate) struct Target {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// An isolated ledger name, never a connection string.
    #[arg(long, value_name = "NAMESPACE")]
    pub(crate) postgres: String,
}

/// Expose only the verified count and grant status outside the database check.
pub(crate) struct Observation {
    pub history_rows: Option<u64>,
    pub grants: Option<(i64, bool)>,
    shards: Vec<Option<u64>>,
}

fn url_name(admin: bool) -> &'static str {
    if admin {
        "AIV_ADMIN_DATABASE_URL"
    } else {
        "AIV_DATABASE_URL"
    }
}

fn connect(admin: bool, role: &str) -> Result<Client> {
    connect_url(
        admin,
        role,
        &std::env::var(url_name(admin)).unwrap_or_default(),
    )
}

fn connect_url(admin: bool, role: &str, url: &str) -> Result<Client> {
    let var = url_name(admin);
    let bad = || {
        Diagnostic::project(
            "P402",
            format!("Set {var} to a loopback PostgreSQL URL with the correct login."),
        )
    };
    if !(url.starts_with("postgresql://") || url.starts_with("postgres://"))
        || url.contains(['?', '#'])
    {
        return Err(bad());
    }
    let mut config = url.parse::<postgres::Config>().map_err(|_| bad())?;
    if !matches!(config.get_hosts(),[Host::Tcp(addr)] if addr=="127.0.0.1" || addr=="localhost")
        || !config.get_hostaddrs().is_empty()
        || !matches!(config.get_user(),Some(user) if (user != role) == admin)
        || config.get_dbname().is_none_or(str::is_empty)
    {
        return Err(bad());
    }
    // Match Postgrex even when localhost also resolves to IPv6.
    config.hostaddr(std::net::Ipv4Addr::LOCALHOST.into());
    config.connect_timeout(Duration::from_secs(5));
    let mut client = config.connect(NoTls).map_err(|_| bad())?;
    let row = client
        .query_one("SELECT current_user::text, session_user::text", &[])
        .map_err(|_| bad())?;
    if row.get::<_, &str>(0) != row.get::<_, &str>(1)
        || Some(row.get::<_, &str>(0)) != config.get_user()
    {
        return Err(bad());
    }
    Ok(client)
}

// No secret value is passed in argv, compiled artifacts, diagnostics or JSON.
// Postgrex is used for migration so frame encoding has exactly one owner.
fn host(program: &Path, seal: &Seal, args: &[&str]) -> Result<Vec<u8>> {
    host_with(program, seal, args, None, None)
}

fn host_with(
    program: &Path,
    seal: &Seal,
    args: &[&str],
    local: Option<&std::ffi::OsStr>,
    shard: Option<(&str, &str, &str)>,
) -> Result<Vec<u8>> {
    let key_check = matches!(args[0], "--key-check" | "--prior-check");
    let error = || {
        if args[0] == "--grant-check" {
            Diagnostic::project(
                "P421",
                "Check the private identity file, namespace, policy and grant records.",
            )
        } else if key_check {
            Diagnostic::project(
                "P403",
                "Key confirmation failed. Supply a random 32-byte key as 64 hex digits through the configured variable.",
            )
        } else if args[0] == "--verify" {
            Diagnostic::project(
                "P404",
                "History verification failed. Check frame authenticity, revision order and database availability.",
            )
        } else {
            Diagnostic::project(
                "P405",
                "Migration did not confirm a commit. Audit the original and target contracts before retrying. Check both keys, history integrity, driver and database access.",
            )
        }
    };
    let mut inputs = vec![seal.key_env.as_str()];
    match args {
        ["--grant-check", _] => inputs = vec!["AIV_IDENTITY_FILE"],
        ["--key-check", _] => (),
        ["--prior-check", _, _, _, previous] if shard.is_some() => inputs = vec![*previous],
        ["--verify", _] => inputs.push("AIV_DATABASE_URL"),
        ["--import-v1", _] => inputs.push("AIV_ADMIN_DATABASE_URL"),
        ["--migrate", _, _, _, previous] => inputs.extend(["AIV_ADMIN_DATABASE_URL", *previous]),
        _ => return Err(error()),
    }
    let mut cmd = if let Some(value) = local {
        let [name] = inputs.as_slice() else {
            return Err(error());
        };
        let mut cmd = aivlang::beam_command("escript", &[]);
        cmd.env(name, value);
        cmd
    } else {
        runtime::driver_command(&inputs)
    };
    cmd.arg(program);
    if let Some((set, name, url)) = shard {
        cmd.args(["--shard", set, name]);
        match args[0] {
            "--key-check" | "--prior-check" => {}
            "--verify" => {
                cmd.env("AIV_DATABASE_URL", url);
            }
            "--migrate" => {
                cmd.env("AIV_ADMIN_DATABASE_URL", url);
            }
            _ => return Err(error()),
        }
    }
    let output = cmd
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| error())?;
    if !output.status.success() {
        return Err(error());
    }
    Ok(output.stdout)
}

fn directory_fingerprint(program: &Path, seal: &Seal, namespace: &str) -> Result<String> {
    let bytes = host(program, seal, &["--grant-check", namespace])?;
    check_fingerprint(bytes)
}

fn check_fingerprint(bytes: Vec<u8>) -> Result<String> {
    let fingerprint = String::from_utf8(bytes).unwrap_or_default();
    if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Diagnostic::project("P421", "Invalid grant confirmation."));
    }
    Ok(fingerprint)
}

fn unconfirmed_directory() -> Diagnostic {
    Diagnostic::project(
        "P422",
        "Active grants unconfirmed. Check the guarded namespace, epoch and private identity file.",
    )
}

// Enclose every file observation in one stable database epoch. Never hold a
// PostgreSQL lock while waiting for the local validator or history scan.
fn audit_samples(
    mut catalog: impl FnMut() -> Result<Option<db_policy::GrantState>>,
    directory: Option<impl Fn() -> Result<String>>,
    history: impl FnOnce() -> Result<Option<u64>>,
) -> Result<(Option<db_policy::GrantState>, Option<u64>)> {
    let grants = catalog()?;
    let Some(read) = directory else {
        return Ok((grants, history()?));
    };
    let state = grants.as_ref().ok_or_else(unconfirmed_directory)?;
    let matches = || read().is_ok_and(|fingerprint| state.matches(&fingerprint));
    if !matches() {
        return Err(unconfirmed_directory());
    }
    let rows = history()?;
    if (rows.is_some() && !matches()) || catalog()? != grants {
        return Err(unconfirmed_directory());
    }
    Ok((grants, rows))
}

fn count(bytes: &[u8]) -> Result<u64> {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .and_then(|v| v["rows"].as_u64())
        .ok_or_else(|| {
            Diagnostic::project(
                "P406",
                "No verified record count. Check the installed contract before retrying.",
            )
        })
}

fn check_proof(bytes: &[u8]) -> Result<&str> {
    let proof = std::str::from_utf8(bytes).unwrap_or_default().trim();
    if proof.len() != 64 || !proof.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Invalid host key confirmation."));
    }
    Ok(proof)
}

fn reject(issues: Vec<String>) -> Result<()> {
    if issues.is_empty() {
        return Ok(());
    }
    let mut d = Diagnostic::project("P404", issues.join(" "));
    d.issues = Some(issues.into_boxed_slice());
    Err(d)
}

impl Target {
    /// Only for a fresh local cluster. Never give the application the
    /// deployment login. Reuse the compiled program and audit the service role.
    pub(crate) fn prepare_dev(
        &self,
        app: &Checked,
        program: &Path,
        db: &crate::devdb::DevDb,
        key: &str,
        identity: &Path,
    ) -> Result<()> {
        let (seal, role) = contract(app)?;
        let proof = host_with(
            program,
            seal,
            &["--key-check", &self.postgres],
            Some(key.as_ref()),
            None,
        )?;
        let digest = check_fingerprint(host_with(
            program,
            seal,
            &["--grant-check", &self.postgres],
            Some(identity.as_os_str()),
            None,
        )?)?;
        let shape = runtime::contract_shape(app);
        let plan = self.plan(app, &shape, check_proof(&proof)?)?;
        let mut client = connect_url(true, role, db.admin_url())?;
        db_policy::deploy(&mut client, &plan).map_err(|e| Diagnostic::project("P407", e))?;
        db_policy::activate(&mut client, &plan, 0, &digest).map_err(|_| unconfirmed_directory())?;
        let mut service = connect_url(false, role, db.service_url())?;
        let audit = db_policy::audit_state(&mut service, &plan).map_err(invalid)?;
        reject(audit.issues)?;
        if !audit.grants.is_some_and(|grant| grant.matches(&digest)) {
            return Err(unconfirmed_directory());
        }
        Ok(())
    }

    fn plan<'a>(&'a self, app: &'a Checked, shape: &'a str, proof: &'a str) -> Result<Plan<'a>> {
        let (seal, role) = contract(app)?;
        if !name(&self.postgres) {
            return Err(invalid(
                "Use a lowercase PostgreSQL namespace matching [a-z][a-z0-9_]{0,40}.",
            ));
        }
        Ok(Plan {
            namespace: &self.postgres,
            read_only: app.mode == Entry::Private,
            projected: app.projected(),
            guarded: app.gate.is_some(),
            role,
            shape,
            cipher: &seal.cipher,
            key_id: &seal.key_id,
            proof,
        })
    }

    fn execute<T>(
        &self,
        app: &Checked,
        admin: bool,
        run: impl FnOnce(&Path, &Plan<'_>, Option<&shards::Group>) -> Result<T>,
    ) -> Result<T> {
        let shape = runtime::contract_shape(app);
        self.plan(app, &shape, "")?;
        let temp = tempfile::tempdir()?;
        let program = runtime::compile(app, temp.path())?;
        if let Some(group) = shards::Group::open(app, admin, &program, &self.postgres)? {
            return run(&program, &self.plan(app, &shape, "")?, Some(&group));
        }
        let bytes = host(&program, contract(app)?.0, &["--key-check", &self.postgres])?;
        let proof = check_proof(&bytes)?;
        run(&program, &self.plan(app, &shape, proof)?, None)
    }

    pub fn deploy(&self, app: &Checked, dry: bool, upgrade: bool) -> Result<()> {
        if upgrade && app.gate.is_none() {
            return Err(invalid(
                "--upgrade-access requires an existing [access] ledger.",
            ));
        }
        if dry {
            print!(
                "{}",
                db_policy::sql(&self.plan(app, "", "")?).map_err(invalid)?
            );
            return Ok(());
        }
        self.execute(app, true, |_, plan, group| {
            if let Some(group) = group {
                if upgrade {
                    return Err(invalid("Project shards require a new namespace."));
                }
                db_policy::deploy_shards(&mut group.connect(plan, true)?, &group.plans(plan))
            } else {
                let mut db = connect(true, plan.role)?;
                if upgrade {
                    db_policy::upgrade_access(&mut db, plan, &runtime::storage_shape(app))
                } else {
                    db_policy::deploy(&mut db, plan)
                }
            }
            .map_err(|e| Diagnostic::project("P407", e))?;
            println!(
                "{}",
                json!({
                    "ok": true, "namespace": plan.namespace, "role": plan.role,
                    "cipher": plan.cipher, "key_id": plan.key_id,
                })
            );
            Ok(())
        })
    }

    pub fn grants(&self, app: &Checked, expect: i64, disable: bool) -> Result<()> {
        if app.gate.is_none() || !(0..i64::MAX).contains(&expect) {
            return Err(Diagnostic::project(
                "P421",
                "Use a guarded ledger and its current nonnegative grant epoch.",
            ));
        }
        self.execute(app, true, |program, plan, group| {
            let digest = if disable {
                String::new()
            } else {
                directory_fingerprint(program, contract(app)?.0, plan.namespace)?
            };
            let epoch = if let Some(group) = group {
                db_policy::activate_shards(
                    &mut group.connect(plan, true)?,
                    &group.plans(plan),
                    expect,
                    &digest,
                )
            } else {
                db_policy::activate(&mut connect(true, plan.role)?, plan, expect, &digest)
            }
            .map_err(|_| {
                Diagnostic::project(
                    "P421",
                    "Grant change unconfirmed. Audit the binding and epoch before retrying.",
                )
            })?;
            println!(
                "{}",
                json!({"ok":true,"namespace":plan.namespace,"epoch":epoch,"enabled":!disable})
            );
            Ok(())
        })
    }

    pub(crate) fn observe(&self, app: &Checked, deep: bool, active: bool) -> Result<Observation> {
        if active && app.gate.is_none() {
            return Err(unconfirmed_directory());
        }
        self.execute(app, false, |program, plan, group| {
            let seal = contract(app)?.0;
            if let Some(group) = group {
                return group.observe(program, seal, plan, deep, active);
            }
            let mut db = connect(false, plan.role)?;
            let (grants, history_rows) = audit_samples(
                || {
                    let audit = db_policy::audit_state(&mut db, plan)
                        .map_err(|e| Diagnostic::project("P404", e))?;
                    reject(audit.issues)?;
                    Ok(audit.grants)
                },
                active.then_some(|| directory_fingerprint(program, seal, plan.namespace)),
                || {
                    deep.then(|| count(&host(program, seal, &["--verify", plan.namespace])?))
                        .transpose()
                },
            )?;
            Ok(Observation {
                history_rows,
                grants: grants.map(|state| (state.epoch, state.enabled())),
                shards: Vec::new(),
            })
        })
    }

    pub fn audit(&self, app: &Checked, deep: bool, active: bool, machine: bool) -> Result<()> {
        let Observation {
            history_rows,
            grants,
            shards,
        } = self.observe(app, deep, active)?;
        let (seal, role) = contract(app)?;
        if machine {
            let storage = storage_report(app).expect("checked storage");
            let mut report = json!({
                "ok": true, "namespace": self.postgres, "role": role,
                "cipher": seal.cipher, "key_id": seal.key_id, "issues": [],
                "history_rows": history_rows, "scope":"transaction ledger", "storage":storage,
            });
            if let Some((epoch, enabled)) = grants {
                report["grants"] = json!({"epoch":epoch,"enabled":enabled});
            }
            if active {
                report["active_directory_match"] = json!(true);
            }
            if !shards.is_empty() {
                report["shards"] = json!({"count":shards.len(),"history_rows":shards});
            }
            println!("{report}");
        } else {
            println!(
                "OK · {} · {} · {} · {} · catalog, RLS, grants and key binding",
                self.postgres, role, seal.cipher, seal.key_id
            );
            let fields = ledger_fields(app);
            let names = if fields.is_empty() {
                "none".to_owned()
            } else {
                fields.join(", ")
            };
            println!("SQL plaintext fields (contract) · {names}");
            println!("Visible ledger metadata · {}", LEDGER_METADATA.join(", "));
            if !shards.is_empty() {
                println!("Project shards · {}", shards.len());
            }
            if let Some((epoch, enabled)) = grants {
                println!("Identity grants · epoch {epoch} · enabled {enabled}");
            }
            if active {
                println!("Private identity file matches active grants.");
            }
            if let Some(n) = history_rows {
                println!("Verified {n} authenticated frames and revision continuity.");
            } else {
                println!("History contents unchecked. Use --deep to verify stored frames.");
            }
        }
        Ok(())
    }

    pub fn migrate(&self, app: &Checked, from: Option<&Path>) -> Result<()> {
        let (new, role) = contract(app)?;
        if (app.mode == Entry::Private || app.gate.is_some()) && from.is_none() {
            return Err(invalid("Protected histories have no plaintext v1 format."));
        }
        let old = if let Some(path) = from {
            if path.is_symlink() || !path.is_file() {
                return Err(invalid("--from requires the previous regular aiv.toml."));
            }
            let m = aiv_transition::manifest(&fs::read_to_string(path)?)?;
            let Some(Storage::Transaction(prior, login, _)) =
                storage(&app.mode, m.encryption, m.postgres)?
            else {
                return Err(invalid("Missing previous encryption contract."));
            };
            if login != role || m.entry != app.entry {
                return Err(invalid(
                    "Keep the entry and service role unchanged during rotation.",
                ));
            }
            if new.key_id == prior.key_id && new.cipher == prior.cipher {
                return Err(invalid(
                    "Select a different cipher or a new key_id for rotation.",
                ));
            }
            Some(prior)
        } else {
            None
        };
        self.execute(app, true, |program, plan, group| {
            if let Some(group) = group {
                return group.rotate(program, new, old.as_ref().ok_or_else(|| invalid("Supply the previous encryption policy."))?, plan);
            }
            let mut db = connect(true, plan.role)?;
            let out = if let Some(ref prior) = old {
                host(program, new, &[
                    "--migrate", plan.namespace, &prior.cipher, &prior.key_id, &prior.key_env,
                ])?
            } else {
                host(program, new, &["--import-v1", plan.namespace])?
            };
            let rows = count(&out)?;
            let issues = db_policy::audit(&mut db, plan).map_err(|_| {
                Diagnostic::project("P406", "Commit confirmed. Post-migration catalog verification failed. Run audit before serving.")
            })?;
            if !issues.is_empty() {
                return Err(Diagnostic::project("P406","Commit confirmed. Catalog drift detected. Run audit before serving."));
            }
            println!("{}", json!({
                "ok": true, "namespace": plan.namespace, "cipher": plan.cipher,
                "key_id": plan.key_id, "rows": rows,
            }));
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{audit_samples, db_policy::GrantState};
    use std::cell::{Cell, RefCell};

    #[test]
    fn file_reads_are_inside_the_catalog_samples_even_without_history() {
        for deep in [false, true] {
            let events = RefCell::new(Vec::new());
            let result = audit_samples(
                || {
                    events.borrow_mut().push("catalog");
                    Ok(Some(GrantState::new(1, "current".into())))
                },
                Some(|| {
                    events.borrow_mut().push("file");
                    Ok("current".into())
                }),
                || {
                    if deep {
                        events.borrow_mut().push("history");
                    }
                    Ok(deep.then_some(0))
                },
            );
            assert!(result.is_ok());
            let events = events.into_inner();
            if deep {
                assert_eq!(events, ["catalog", "file", "history", "file", "catalog"]);
            } else {
                assert_eq!(events, ["catalog", "file", "catalog"]);
            }
        }
    }

    #[test]
    fn changing_the_epoch_even_to_the_same_bytes_invalidates_active_audit() {
        for deep in [false, true] {
            let epoch = Cell::new(1);
            let result = audit_samples(
                || Ok(Some(GrantState::new(epoch.get(), "same".into()))),
                Some(|| {
                    epoch.set(3);
                    Ok("same".into())
                }),
                || Ok(deep.then_some(1)),
            );
            assert!(result.is_err_and(|e| e.code == "P422"));
        }
    }

    #[test]
    fn local_file_drift_during_a_deep_scan_fails_at_the_same_epoch() {
        let contents = Cell::new("initial");
        let result = audit_samples(
            || Ok(Some(GrantState::new(1, "initial".into()))),
            Some(|| Ok(contents.get().into())),
            || {
                contents.set("changed");
                Ok(Some(0))
            },
        );
        assert!(result.is_err_and(|e| e.code == "P422"));
    }
}
