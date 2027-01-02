//! Live service operations are compiled only into the server Kit.
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::{form::LEFT, shown};
use super::*;
use crate::{
    db_policy::{self, Kept, KindRow, Known, Named, Person, Plan, Wrapped},
    runtime,
};
use aiv_postgres::endpoint;
use postgres::Client;
use std::{collections::BTreeSet, fs, path::Path, process::Stdio, time::Duration};

mod erase;

/// Run only the trusted codec under the local provider. Application source,
/// environment key references and credentials never enter the probe.
pub(crate) fn probe_cipher(app: &Checked) -> Result<()> {
    contract(app)?;
    let fail = || {
        Diagnostic::project(
            "P423",
            "Could not confirm the cipher with the local OTP storage codec.",
        )
    };
    let stage = tempfile::tempdir()?;
    let script = [
        include_str!("../../../../runtime/beam/crypto_check.escript"),
        aiv_server::SEAL,
    ]
    .join("\n");
    fs::write(stage.path().join("probe.escript"), script)?;
    let output = aivlang::beam_command("escript", &[])
        .current_dir(stage.path())
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("probe.escript")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| fail())?;
    let result: Value = serde_json::from_slice(&output.stdout).map_err(|_| fail())?;
    if !output.status.success()
        || result["known_answers"] != true
        || result["round_trip"] != true
        || result["rejected"] != json!(["changed_tag", "changed_revision", "wrong_scope", "wrong_key"])
        || !result["providers"]
            .as_array()
            .is_some_and(|libs| !libs.is_empty() && libs.iter().all(Value::is_string))
        || !result["otp"].is_string()
        || !result["signatures"].is_object()
    {
        return Err(fail());
    }
    show::json(&json!({"ok":true,"scope":"local_storage_codec","cipher":result["cipher"],"known_answers":true,
        "providers":result["providers"],"otp":result["otp"],"signatures":result["signatures"],
        "round_trip":true,"rejected":result["rejected"],
        "unverified":["deployment_key","database","service_process"]}));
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
    people: bool,
    sessions: bool,
) -> Result<String> {
    let placeholder = "namespace_for_aiv_generated_policy_000000";
    let token = format!("aiv_tx_{placeholder}");
    let query = db_policy::guard(placeholder, role, read_only, projected, guarded, people, sessions)
        .map_err(invalid)?;
    let embed = |sql: &str| {
        let escaped = sql
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        format!("binary:replace(<<\"{escaped}\"/utf8>>, <<\"{token}\">>, pg_schema(Ns), [global])")
    };
    let queries = format!(
        "pg_policy_query(Ns) -> {}.\npg_format_query() -> <<{:?}/utf8>>.",
        embed(&query), db_policy::FORMAT_DECLARATION
    );
    // Repartition only creates document namespaces with an external directory.
    if people {
        return Ok(format!("{queries}\npg_create_sql(_) -> error(no_repartition)."));
    }
    let plan = Plan {
        namespace: placeholder,
        read_only,
        projected,
        guarded,
        people,
        sessions,
        role,
        shape: "",
        proof: "",
    };
    let statements = db_policy::create_sql(&plan).map_err(invalid)?;
    let create = statements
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
    Ok(format!("{queries}\npg_create_sql(Ns) -> [\n    {create}]."))
}

/// Expose only the verified count and grant status outside the database check.
pub(crate) struct Observation {
    pub history_rows: Option<u64>,
    /// Of the connection that looked, as X25519MLKEM768.
    pub key_exchange: &'static str,
    /// They are rows of the namespace.
    pub people: bool,
    pub split_fenced: bool,
    pub grants: Option<(i64, bool)>,
    /// Who is closed or erased, in numbers, if the people are rows.
    pub erasures: Option<erase::Erasures>,
    /// How many lines the list of everybody who is erased has.
    pub listed: Option<usize>,
}

fn url_name(admin: bool) -> &'static str {
    if admin {
        "AIV_ADMIN_DATABASE_URL"
    } else {
        "AIV_DATABASE_URL"
    }
}

/// A server without the hybrid key exchange on which the operator insists, or another value in the
/// variable that says so.
fn exchange(why: &'static str) -> Diagnostic {
    Diagnostic::project("P440", why)
}

/// Why a worker of the Kit failed. Its client of PostgreSQL has a status of its own for a key
/// exchange, and everything else that it knows stays with it.
pub(crate) fn stopped(
    status: std::process::ExitStatus,
    other: impl FnOnce() -> Diagnostic,
) -> Diagnostic {
    match status.code() {
        Some(78) => exchange(
            endpoint::Trust::from_env()
                .err()
                .unwrap_or(endpoint::DISAGREED),
        ),
        _ => other(),
    }
}

fn connect(admin: bool, role: &str) -> Result<Client> {
    Ok(connected(admin, role)?.0)
}

/// The connection and its key exchange.
fn connected(admin: bool, role: &str) -> Result<(Client, &'static str)> {
    connect_url(
        admin,
        role,
        &std::env::var(url_name(admin)).unwrap_or_default(),
    )
}

/// A classical key exchange is no fault, so a command goes on and says once what it means.
static TOLD: std::sync::Once = std::sync::Once::new();

fn connect_url(admin: bool, role: &str, url: &str) -> Result<(Client, &'static str)> {
    let trust = endpoint::Trust::from_env().map_err(exchange)?;
    let (client, agreed) = connect_with_roots(admin, role, url, trust.as_ref())?;
    if agreed == "classical" {
        TOLD.call_once(|| show::warn(endpoint::CLASSICAL.into()));
    }
    Ok((client, agreed))
}

fn connect_with_roots(
    admin: bool,
    role: &str,
    url: &str,
    trust: Option<&endpoint::Trust>,
) -> Result<(Client, &'static str)> {
    let var = url_name(admin);
    let bad = || {
        Diagnostic::project(
            "P402",
            format!(
                "Check {var}, the login and PostgreSQL trust settings. See aivk teach --postgres."
            ),
        )
    };
    let endpoint = endpoint::parse(url, role, admin, trust).ok_or_else(bad)?;
    let (mut client, agreed) = endpoint
        .connect()
        .map_err(|why| why.map_or_else(bad, exchange))?;
    let row = client
        .query_one("SELECT current_user::text, session_user::text", &[])
        .map_err(|_| bad())?;
    if row.get::<_, &str>(0) != row.get::<_, &str>(1)
        || Some(row.get::<_, &str>(0)) != endpoint.config.get_user()
    {
        return Err(bad());
    }
    Ok((client, agreed))
}

// No secret value is passed in argv, compiled artifacts, diagnostics or JSON.
// The same host performs migration so frame encoding has exactly one owner.
enum HostInputs<'a> {
    Operator,
    SelectedPrimary,
    Local(&'a std::ffi::OsStr),
    /// The key and the address of the database of `aivk dev`.
    Development(&'a str, &'a str),
    Cluster(&'a str, &'a str),
}

fn mode(app: &Checked) -> HostInputs<'static> {
    match app.shards().is_empty() {
        true => HostInputs::Operator,
        false => HostInputs::SelectedPrimary,
    }
}

fn host(app: &Checked, program: &Path, seal: &Seal, args: &[&str]) -> Result<Vec<u8>> {
    host_with(program, seal, args, mode(app))
}

fn host_with(program: &Path, seal: &Seal, args: &[&str], mode: HostInputs<'_>) -> Result<Vec<u8>> {
    host_input(program, seal, args, mode, None)
}

/// The key of the record that `aivk dev` starts of each kind that nobody can create.
pub(crate) const STARTED: &str = "main";

/// What an operator changes about the tokens of one person. A token is its SHA-256.
pub(crate) enum People<'a> {
    Add(&'a str, String),
    Remove(&'a str, String),
    RemoveAll(&'a str),
}

impl People<'_> {
    fn person(&self) -> &str {
        match self {
            Self::Add(name, _) | Self::Remove(name, _) | Self::RemoveAll(name) => name,
        }
    }
}

fn person_name(name: &str) -> Result<()> {
    let letter = |c: u8| c.is_ascii_alphanumeric() || b"._:-".contains(&c);
    match name.is_empty() || name.len() > 128 || !name.bytes().all(letter) {
        true => Err(people_needed("A name has 1 to 128 ASCII letters, digits, dots, underscores, colons or hyphens.")),
        false => Ok(()),
    }
}

/// The fingerprint of a token, as `shasum -a 256` writes it, from the input.
pub(crate) fn token_fingerprint() -> Result<String> {
    use std::io::Read;
    let mut text = String::new();
    let read = std::io::stdin().take(256).read_to_string(&mut text);
    let digest = text.split_ascii_whitespace().next().unwrap_or_default();
    let hex = |c: u8| c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
    if read.is_err() || digest.len() != 64 || !digest.bytes().all(hex) {
        return Err(people_needed(
            "Give the SHA-256 of the token in the input, as 64 lowercase hex digits. Never give the token itself.",
        ));
    }
    Ok(digest.to_owned())
}

fn people_needed(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("P430", why)
}

/// The forms of a file have no people to list, add or remove.
fn with_people(app: &Checked) -> Result<()> {
    match app.rows {
        Some(_) => Ok(()),
        None => Err(people_needed(
            "The people of this service stand in the file of the operator. They are in the database if people create their own records or share them, or if the service has several kinds of record.",
        )),
    }
}

/// What the host says about the keys of a namespace and about each kind of record.
#[derive(Default)]
struct Confirmed {
    proof: String,
    /// The wrapped keys in the line that the host reads.
    line: String,
    /// New keys, if there is no namespace yet.
    keys: Option<Wrapped>,
    kinds: Vec<KindRow>,
    /// The names of the kinds, and whether everybody reads a part of one.
    called: Vec<(i64, String, bool)>,
    /// What the row of a kind says from the day on which an operator gives it up.
    left: Vec<u8>,
    /// The digests by which the table finds the people whom the command names, in their order.
    names: Vec<Vec<u8>>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Open the keys of a namespace, or make new ones if it has none. The host has the root key and
/// no way to the database, and here it is the other way round.
fn confirm(app: &Checked, program: &Path, ns: &str, row: Option<Wrapped>, names: &[&str], mode: HostInputs<'_>) -> Result<Confirmed> {
    let line = |row: &Wrapped| format!("{} {}", hex(&row.mark), hex(&row.sealed));
    let stored = row.as_ref().map(line).unwrap_or_default();
    let seal = contract(app)?.0;
    let check = if app.rows.is_some() { "--people-check" } else { "--key-check" };
    let bytes = host_input(program, seal, &[&[check, ns], names].concat(), mode, Some(&stored))?;
    let bad = || Diagnostic::project("P403", "The host did not confirm the key.");
    let all: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    match all["refused"].as_str() {
        Some("other_root") => return Err(Diagnostic::project("P403", other_root(&seal.key_env, ns))),
        // Without a confirmation the next step finds a contract that does not fit, and says so.
        Some(_) => return Ok(Confirmed::default()),
        None => {}
    }
    let proof = check_proof(all["proof"].as_str().ok_or_else(bad)?.as_bytes())?.to_owned();
    let field = |name: &str| all[name].as_str().map(|text| unhex(text).ok_or_else(bad)).transpose();
    let keys = match (field("mark")?, field("sealed")?) {
        (Some(mark), Some(sealed)) => Some(Wrapped { mark, sealed }),
        _ => None,
    };
    let line = keys.as_ref().map_or(stored, line);
    let kind = |row: &Value| {
        Some(KindRow {
            kind: row["kind"].as_i64()?,
            parent: row["parent"].as_i64()?,
            lowest: row["lowest"].as_i64()?.try_into().ok()?,
            share: row["share"].as_str()?.to_owned(),
            owned: row["owned"].as_i64()?.try_into().ok()?,
            said: unhex(row["said"].as_str()?)?,
            sealed: unhex(row["sealed"].as_str()?)?,
        })
    };
    let kinds = all["kinds"].as_array().into_iter().flatten().map(kind);
    let kinds = kinds.collect::<Option<_>>().ok_or_else(bad)?;
    let called = all["kinds"].as_array().into_iter().flatten();
    let called: Vec<_> = called.filter_map(|row| Some((row["kind"].as_i64()?, row["name"].as_str()?.to_owned(), row["open"] == true))).collect();
    debug_assert!(said_of_everybody(app, &called));
    let left = match app.rows {
        Some(_) => field("left")?.ok_or_else(bad)?,
        None => Vec::new(),
    };
    let names = all["names"].as_array().into_iter().flatten().map(|name| unhex(name.as_str()?));
    let names = names.collect::<Option<_>>().ok_or_else(bad)?;
    Ok(Confirmed { proof, line, keys, kinds, called, left, names })
}

/// An operator hears from the lines of the forms what everybody reads and lists. Whether the host and the
/// program know the same. A command that only looks or closes has no lines.
fn said_of_everybody(app: &Checked, called: &[(i64, String, bool)]) -> bool {
    let lines = &app.contracts.lines;
    let (open, listed) = (crate::contract::public(lines), crate::contract::open_lists(lines));
    let list = |name: &str| app.kinds.iter().any(|kind| kind.name == name && kind.served.as_ref().is_some_and(|web| web.list));
    let same = |(_, name, own): &(i64, String, bool)| *own == open.contains_key(&**name) && (*own && list(name)) == listed.contains(&**name);
    lines.is_empty() || called.iter().all(same)
}

fn other_root(variable: &str, ns: &str) -> String {
    format!(
        "The key in {variable} is not the one that wraps the keys of the namespace {ns}. Give the one with which it was deployed or last migrated. If that is this one, somebody has put older tables in the place of yours. Give no older key then, because after a leak it is the leaked one."
    )
}

/// Only the keys of the namespace seal and open the rows of its people.
fn opened(own: &Confirmed) -> Result<()> {
    match own.proof.is_empty() {
        true => Err(Diagnostic::project(
            "P404",
            "The keys of this namespace do not open for this program. Run audit, which says why.",
        )),
        false => Ok(()),
    }
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |c: u8| (c as char).to_digit(16).map(|n| n as u8);
    let pair = |pair: &[u8]| Some(digit(pair[0])? << 4 | digit(*pair.get(1)?)?);
    text.as_bytes().chunks(2).map(pair).collect()
}

/// The kinds that the operator gives up, each with its name and its number of records. A kind that has
/// records and that the forms do not have any more, or not with this type, stops the command until
/// somebody names it.
fn left_kinds(app: &Checked, program: &Path, plan: &Plan<'_>, leave: &[String]) -> Result<Vec<(i64, String, i64)>> {
    let bytes = host(app, program, contract(app)?.0, &["--people-kinds", plan.namespace])?;
    let bad = || Diagnostic::project("P404", "The kinds of record of this namespace do not open. Check the key and the deployment login.");
    let told: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    let all = told["kinds"].as_array().ok_or_else(bad)?;
    let mut left = Vec::new();
    for own in all {
        let (Some(kind), Some(name), Some(records)) =
            (own["kind"].as_i64(), own["name"].as_str(), own["records"].as_i64())
        else {
            return Err(bad());
        };
        let some = |field: &str| -> Vec<&str> {
            own[field].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
        };
        let many = many(records, "record");
        if own.get("lost").is_some() {
            let lost = some("lost");
            let others = own["about"].as_array().into_iter().flatten().filter_map(|one| {
                let one: Vec<_> = one.as_array()?.iter().filter_map(Value::as_str).collect();
                let [field, was, now] = one[..] else { return None };
                Some(format!("{field} was {was} and is {now}"))
            });
            let others: Vec<_> = others.collect();
            // Also without a version. Somebody could store the first one before the activation.
            if let (Some(versions), false) = (own["versions"].as_i64(), others.is_empty()) {
                let more = emptied(&told["gone"], plan.namespace).map(|(_, gone)| format!(". With that {gone}")).unwrap_or_default();
                return Err(Diagnostic::project("P460", format!(
                    "Nothing was activated. The namespace has another answer to whom a record of the kind {name} is about: {}. {} of it lie under that answer, and an erasure would miss them or take too much. Seal them again: aivk migrate PROJECT --postgres {} --about{more}",
                    others.join(", "), self::many(versions, "version"), plan.namespace
                )));
            }
            if records > 0 && !lost.is_empty() {
                return Err(people_needed(format!(
                    "The namespace has {many} of the kind {name}, and its type can no longer say {}. A record that says it would not open. Put it back.",
                    lost.join(", ")
                )));
            }
        } else if leave.iter().any(|own| own == name) {
            left.push((kind, name.to_owned(), records));
        } else if records > 0 {
            let why = match app.kinds.iter().any(|own| own.name == name) {
                true => format!("The namespace has {many} of the kind {name} with another type. These forms cannot open them, and would begin without any. The other kinds stay as they are. Undo the change of the type"),
                false => format!("The namespace has {many} of the kind {name}, and no form in contracts/access/ has that name. Nobody could reach them. Put the form back"),
            };
            return Err(people_needed(format!(
                "{why}, or leave them in the database and go on without them: aivk grants --postgres {} --expect EPOCH --leave {name}",
                plan.namespace
            )));
        }
    }
    if let Some(name) = leave.iter().find(|name| all.iter().all(|own| own["name"] != name.as_str() || own.get("lost").is_some())) {
        return Err(people_needed(format!(
            "--leave {name} gives up nothing. The namespace has no such kind that the forms do not have."
        )));
    }
    Ok(left)
}

/// How many values other answers would take from everybody, and what an operator reads about them. None if
/// nothing goes.
fn emptied(gone: &Value, ns: &str) -> Option<(i64, String)> {
    let values = gone["values"].as_i64().filter(|values| *values > 0)?;
    let texts = |all: &Value| all.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
    let field = |one: &Value| {
        let names = texts(one);
        Some(format!("{} of {} in {}, in {}", names.get(1)?, names.first()?, many(one[2].as_i64()?, "record"), many(one[3].as_i64()?, "version")))
    };
    let fields: Vec<_> = gone["fields"].as_array().into_iter().flatten().filter_map(field).collect();
    let owner = match &texts(&gone["owners"])[..] {
        [] => String::new(),
        all @ [first, ..] => format!(
            " The owner of {} is closed or erased. Name another one first, and what is about the owner goes to that one: aivk people own NAME {first} PROJECT --postgres {ns}.", all.join(", ")
        ),
    };
    let them = if values == 1 { "it" } else { "them" };
    Some((values, format!(
        "{} would be about somebody who is closed or erased, and nobody would get {them} any more: {}.{owner} If the rest may go: aivk migrate PROJECT --postgres {ns} --about --expect {values}. If not, give the former answers again.",
        many(values, "value"), fields.join(" · ")
    )))
}

/// What an operator activates.
fn activation<'a>(app: &'a Checked, own: &'a Confirmed) -> Result<db_policy::Forms<'a>> {
    let rows = app.rows.as_ref().ok_or_else(unconfirmed_directory)?;
    Ok(db_policy::Forms { digest: &rows.digest, kinds: &own.kinds, left: &own.left })
}

/// A kind of these forms has records, and no row that says under which answers their versions lie.
fn unknown(own: &Confirmed, kind: i64, records: i64) -> Diagnostic {
    let name = own.called.iter().find(|(number, ..)| *number == kind).map_or("", |(_, name, _)| name);
    let about = if records == 1 { "it is" } else { "they are" };
    Diagnostic::project("P460", format!(
        "Nothing was activated. The namespace has {} of the kind {name} that an earlier version of Aiv left, and it did not note whom {about} about. An erasure could miss {}. Give the kind another name.",
        many(records, "record"), if records == 1 { "it" } else { "them" }
    ))
}

fn unchanged(own: &Confirmed, why: db_policy::Unchanged) -> Diagnostic {
    match why {
        db_policy::Unchanged::Refused(why) => people_needed(why),
        db_policy::Unchanged::Unknown(kind, records) => unknown(own, kind, records),
        db_policy::Unchanged::Failed(_) => Diagnostic::project(
            "P421",
            "Grant change unconfirmed. Audit the binding and epoch before retrying.",
        ),
    }
}

fn many(count: i64, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

fn numbers(kinds: &[i64]) -> String {
    kinds.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

/// The records about which these forms say something else than the table has.
fn told(bytes: Result<Vec<u8>>) -> std::result::Result<Vec<db_policy::Said>, String> {
    let bad = || "The records of this namespace do not open. Check the key and the deployment login.".to_owned();
    let all: Vec<Value> = serde_json::from_slice(&bytes.map_err(|_| bad())?).map_err(|_| bad())?;
    let one = |own: &Value| {
        Some(db_policy::Said {
            entity: unhex(own["entity"].as_str()?)?,
            shown: own["shown"].as_bool()?,
            name: unhex(own["name"].as_str()?)?,
            sealed: unhex(own["sealed"].as_str()?)?,
            key: own["key"].as_str()?.to_owned(),
        })
    };
    all.iter().map(one).collect::<Option<_>>().ok_or_else(bad)
}

/// The row of somebody in `keys` as the Kit has read it, if they are there.
fn somebody(db: &mut Client, plan: &Plan<'_>, name: &[u8]) -> Result<Option<Kept>> {
    db_policy::person(db, plan, name).map_err(|e| Diagnostic::project("P404", e))
}

/// Ask the host about the person whom `args` names, and give it their row. It makes one if there is
/// none. Then `more` is the rest of its input.
fn about(program: &Path, seal: &Seal, args: &[&str], mode: HostInputs<'_>, own: &Confirmed, row: Option<&Kept>, more: &str) -> Result<(Value, Person)> {
    let line = row.map(|row| format!("{} {}", hex(&row.holder), hex(&row.keys.sealed)));
    let input = format!("{}\n{}\n{more}", own.line, line.unwrap_or_default());
    let bytes = host_input(program, seal, args, mode, Some(&input))?;
    let bad = || Diagnostic::project("P403", "The host did not seal the row of this person.");
    let told: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    match (told["refused"].as_str(), told["row"].as_str()) {
        (Some("lost"), Some(row)) => return Err(damaged(&[row], "P404", "Nothing was changed. This record is about somebody whose row does not open or is gone. Take it from a backup:")),
        (Some("gone"), _) => {
            return Err(Diagnostic::project("P461", "Nothing was changed. The person whom this record was about is erased, and all of it went with them. So there is nothing to hand over. Start another one, with a key that nobody has used."));
        }
        (Some("leaving"), _) => {
            return Err(Diagnostic::project("P461", "Nothing was changed. The person whom this whole record is about is closed, so nobody gets it. Take them back with aivk people erase NAME --undo, or start another record, with a key that nobody has used."));
        }
        _ => {}
    }
    if let (true, Some(row)) = (told["refused"].is_string(), row) {
        return Err(Diagnostic::project("P404", format!(
            "Nothing was changed. Somebody has changed the table keys: the row that belongs to the name {} does not open, or it has another name in it.\n  | keys WHERE holder='\\x{}'\naivk audit --deep names every such row. Take it from a backup.",
            args[2], hex(&row.holder)
        )));
    }
    let field = |of: &Value, name: &str| unhex(of[name].as_str()?);
    let named = |new: &Value| Some(Named { sealed: field(new, "sealed")?, name: field(new, "name")? });
    let row = match told.get("new") {
        Some(new) => Known::New(named(new).ok_or_else(bad)?),
        None => Known::There(row.ok_or_else(bad)?.keys.sealed.clone()),
    };
    let number = field(&told, "person").ok_or_else(bad)?;
    Ok((told, Person { number, row }))
}

/// Run the host and look at each line of its answer as it comes. False if nobody reads what this
/// command says any more.
fn each(app: &Checked, program: &Path, args: &[&str], admin: bool, failed: impl Fn() -> Diagnostic, mut visit: impl FnMut(Value)) -> Result<bool> {
    let mut inputs = vec![&*contract(app)?.0.key_env, url_name(admin)];
    if !app.shards().is_empty() {
        inputs.push("AIV_SHARD");
    }
    let mut child = runtime::service_command(&inputs)
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let lines = std::io::BufReader::new(child.stdout.take().expect("piped stdout"));
    for line in std::io::BufRead::lines(lines) {
        let line = line?;
        if !line.is_empty() {
            visit(serde_json::from_str(&line).map_err(|_| failed())?);
        }
        if !show::intact() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(false);
        }
    }
    let status = child.wait()?;
    match status.success() {
        true => Ok(true),
        false => Err(stopped(status, failed)),
    }
}

/// What an operator activates, as a line for the host that remembers it.
fn opens(app: &Checked, digest: &str) -> String {
    json!({"digest":digest,"approved_by":app.contracts.approved,"lines":app.contracts.lines}).to_string()
}

/// What the contract gets for the same forms, if it is not what it got before.
const ANOTHER_TYPE: &str = "The same forms, with another type of a record or of an operation.";

fn no_history() -> Diagnostic {
    Diagnostic::project("P404", "The history is not complete. Check the key and the deployment login.")
}

/// The same for whoever closes the service.
const CLOSES: &str = r#"{"digest":""}"#;

/// The row that remembers the next activation. Only the host can seal it.
fn remembered(app: &Checked, program: &Path, ns: &str, expect: i64, given: &str) -> Result<db_policy::Activation> {
    let bad = || Diagnostic::project("P421", "Nothing has changed. The host did not seal the row of this activation.");
    let bytes = host_input(program, contract(app)?.0, &["--activation", ns, &expect.to_string()], mode(app), Some(given))?;
    let row: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    match (row["at"].as_i64(), row["sealed"].as_str().and_then(unhex)) {
        (Some(at), Some(sealed)) => Ok(db_policy::Activation { at, sealed }),
        _ => Err(bad()),
    }
}

/// The rows of `activations` up to one of them. A row has the lines of its forms only if the one before has
/// other ones.
#[derive(Default)]
struct Past {
    /// The number of the last row.
    last: i64,
    /// What the contract got with it: nothing if somebody closed the service. None if it does not open.
    current: Option<String>,
    /// The last forms: the number of their row, what the contract got and a digest of their lines.
    since: i64,
    digest: String,
    forms: String,
    /// The lines of the last row that has some.
    lines: Vec<String>,
    /// Whether the last forms have other ones, which stood in a row that does not open or is gone.
    lost: bool,
}

/// What a row says next to the ones before.
enum Row {
    Broken,
    Closed,
    /// Forms, and whether the contract got another digest with them.
    Forms(Lines, bool),
}

enum Lines {
    /// With what has changed.
    Other(Vec<String>),
    Same,
    Lost,
}

impl Past {
    fn read(&mut self, row: &Value) -> Row {
        let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
        self.last = row["epoch"].as_i64().unwrap_or_default();
        self.current = row["digest"].as_str().map(str::to_owned);
        let Some(digest) = self.current.clone() else { return Row::Broken };
        let forms = text("forms");
        let same = forms == self.forms;
        if digest.is_empty() {
            // It has the digest of the lines before it.
            self.lost |= !same;
            return Row::Closed;
        }
        let lines = match row["lines"].as_array() {
            Some(lines) => {
                let now: Vec<_> = lines.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                let changed = crate::contract::between(&self.lines, &now);
                (self.lines, self.lost) = (now, false);
                Lines::Other(changed)
            }
            None if same => Lines::Same,
            None => {
                self.lost = true;
                Lines::Lost
            }
        };
        let other = digest != self.digest;
        (self.since, self.digest, self.forms) = (self.last, digest, forms);
        Row::Forms(lines, other)
    }

    /// Whether the contract has what the last row says. Whoever also sets its number back cannot hide which
    /// forms are active.
    fn fits(&self, state: &db_policy::GrantState) -> bool {
        self.current.as_ref().is_none_or(|own| if own.is_empty() { !state.enabled() } else { state.matches(own) })
    }

    /// Whether these are the lines of the forms that are active, or that were it before somebody closed the
    /// service.
    fn known(&self, state: &db_policy::GrantState) -> bool {
        state.epoch == 0 || self.last == state.epoch && self.current.is_some() && self.fits(state) && !self.lost
    }
}

/// What an activation changes for somebody without a role, as the operator hears it: the fields of each
/// kind, the lists, the records, and the kinds in `left` that it gives up. `before` and `now` are the lines
/// of the forms, and without any before nobody has read anything.
fn everybody(
    plan: &Plan<'_>, own: &Confirmed, db: &mut Client, forms: &db_policy::Forms<'_>, said: &[db_policy::Said],
    (before, now): (&[String], &[String]), left: &[(i64, String, i64)],
) -> Result<Vec<Shown>> {
    let (was, will) = (crate::contract::public(before), crate::contract::public(now));
    let mut lines = Vec::new();
    let none = BTreeSet::new();
    for kind in was.keys().chain(will.keys()).copied().collect::<BTreeSet<_>>() {
        let (old, new) = (was.get(kind).unwrap_or(&none), will.get(kind).unwrap_or(&none));
        for (start, fields, end) in [
            ("Everybody reads ", new - old, " from then on."),
            ("Nobody without a role reads ", old - new, " any more."),
        ] {
            if !fields.is_empty() {
                let fields = fields.into_iter().collect::<Vec<_>>().join(", ");
                lines.push(shown![start, Name(&fields), " of the kind ", Name(kind), end]);
            }
        }
    }
    // Without a list somebody has to know the key of a record.
    let (had, has) = (crate::contract::open_lists(before), crate::contract::open_lists(now));
    for kind in &had ^ &has {
        let (start, end) = match has.contains(kind) {
            true => ("Everybody can list the records of the kind ", " from then on."),
            false => ("Nobody without a role can list the records of the kind ", " any more."),
        };
        lines.push(shown![start, Name(kind), end]);
    }
    let open = own.called.iter().map(|(kind, name, open)| (*kind, was.contains_key(name.as_str()), *open));
    let open: Vec<_> = open.filter(|(_, before, after)| *before || *after).collect();
    let name = |kind| own.called.iter().find(|(own, ..)| *own == kind).map_or("", |(_, name, _)| name);
    // The database has the kinds in the order of their numbers, which are random.
    let mut seen = db_policy::seen(db, plan, forms, said, &open).map_err(|e| Diagnostic::project("P404", e))?;
    seen.sort_by_key(|(kind, ..)| name(*kind));
    for (kind, more, less) in seen {
        let name = name(kind);
        for (count, one, many) in [(more, " becomes", " become"), (less, " is no longer", " are no longer")] {
            let (records, does) = if count == 1 { (" record of the kind ", one) } else { (" records of the kind ", many) };
            if count > 0 {
                lines.push(shown![count, records, Name(name), does, " visible to everybody."]);
            }
        }
    }
    // No table says whether everybody could read a part of these.
    for (_, name, records) in left.iter().filter(|(.., records)| *records > 0) {
        let (what, stays) = match records {
            1 => (" record of the kind ", " stays in the database, and nobody gets it any more."),
            _ => (" records of the kind ", " stay in the database, and nobody gets them any more."),
        };
        lines.push(shown![*records, what, Name(name), stays]);
    }
    Ok(lines)
}

/// A row that opens for nobody. The database of `aivk dev` ends with the command, so no host has to
/// start and seal one for each saved version.
fn forgotten() -> db_policy::Activation {
    db_policy::Activation { at: 0, sealed: vec![0; 105] }
}

/// Write a record that the host has sealed for its owner. The answer says whether it is new.
fn started(db: &mut Client, plan: &Plan<'_>, (row, person): &(Value, Person)) -> Result<bool> {
    let bad = || Diagnostic::project("P403", "The host did not seal this record.");
    let field = |name: &str| row[name].as_str().and_then(unhex).ok_or_else(bad);
    let (entity, record) = (field("entity")?, field("record")?);
    let (grant, history) = (field("grant")?, field("history")?);
    let stands = row["stands"].as_array().into_iter().flatten().map(|one| unhex(one.as_str()?));
    let stands = stands.collect::<Option<Vec<_>>>().and_then(|all| all.try_into().ok()).ok_or_else(bad)?;
    let passed = row.get("frame").map(|_| Ok::<_, Diagnostic>([field("request")?, field("frame")?])).transpose()?;
    let pair = |one: &Value| Some([unhex(one[0].as_str()?)?, unhex(one[1].as_str()?)?]);
    let keys = row["keys"].as_array().into_iter().flatten().map(pair).collect::<Option<_>>().ok_or_else(bad)?;
    let start = db_policy::Start {
        entity: &entity,
        kind: row["kind"].as_i64().ok_or_else(bad)?,
        record: &record,
        person,
        grant: &grant,
        history: &history,
        at: row["at"].as_i64().ok_or_else(bad)?,
        role: row["role"].as_i64().and_then(|role| role.try_into().ok()).ok_or_else(bad)?,
        stands,
        seen: row["seen"].as_i64(),
        passed,
        keys,
    };
    db_policy::own_record(db, plan, &start).map_err(|e| Diagnostic::project("P407", e))
}

/// The row of a token that the host has sealed for somebody.
fn sealed_token(told: &Value) -> Result<[Vec<u8>; 2]> {
    let field = |name: &str| unhex(told[name].as_str()?);
    match (field("token"), field("sealed")) {
        (Some(token), Some(sealed)) => Ok([token, sealed]),
        _ => Err(Diagnostic::project("P403", "The host did not seal the row of this person.")),
    }
}

fn host_input(
    program: &Path,
    seal: &Seal,
    args: &[&str],
    mode: HostInputs<'_>,
    input: Option<&str>,
) -> Result<Vec<u8>> {
    let key_check = matches!(args[0], "--key-check" | "--people-check" | "--people-row" | "--people-name" | "--people-start");
    let error = || {
        if args[0] == "--activation" {
            Diagnostic::project(
                "P421",
                "Nothing has changed. The host could not seal the row of this activation. Run audit, which says what is wrong with the key, the login or the tables.",
            )
        } else if matches!(args[0], "--people-look" | "--people-close" | "--people-undo" | "--people-there" | "--people-end") {
            erase::unconfirmed()
        } else if args[0] == "--record-activate" {
            Diagnostic::project(
                "P421",
                "Record activation unconfirmed. Verify the epoch, grants, storage identity and previously adopted field defaults before retrying.",
            )
        } else if args[0] == "--grant-check" {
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
                "Migration did not confirm a commit. Audit the original and target contracts before retrying. Check both keys, history integrity and database access.",
            )
        }
    };
    let mut inputs = vec![seal.key_env.as_str()];
    if matches!(mode, HostInputs::SelectedPrimary) {
        inputs.push("AIV_SHARD");
    }
    match args {
        ["--grant-check", _] => inputs = vec!["AIV_IDENTITY_FILE"],
        ["--record-activate", _, _] => {
            inputs.extend(["AIV_ADMIN_DATABASE_URL", "AIV_IDENTITY_FILE"])
        }
        ["--key-check", _]
        | ["--people-check", _, ..]
        | ["--people-row", _, _]
        | ["--people-name", _, _, _] => (),
        ["--people-start", _, _, _, _, _]
        | ["--people-look" | "--people-close" | "--people-undo", _, _, _, _]
        | ["--people-there", _]
        | ["--people-end", _, _] => inputs.push("AIV_ADMIN_DATABASE_URL"),
        ["--verify", _] => inputs.push("AIV_DATABASE_URL"),
        ["--people-kinds", _] | ["--people-told", _, _, _]
        | ["--people-answers" | "--people-told" | "--activation", _, _] => inputs.push("AIV_ADMIN_DATABASE_URL"),
        ["--migrate", _, previous, _] => inputs.extend(["AIV_ADMIN_DATABASE_URL", *previous]),
        _ => return Err(error()),
    }
    let mut cmd = if let HostInputs::Local(value) = mode {
        let [name] = inputs.as_slice() else {
            return Err(error());
        };
        let mut cmd = runtime::service_command(&[]);
        cmd.env(name, value);
        cmd
    } else if let HostInputs::Development(key, url) = mode {
        let mut cmd = runtime::service_command(&[]);
        cmd.env(&seal.key_env, key).env("AIV_ADMIN_DATABASE_URL", url);
        cmd
    } else {
        runtime::service_command(&inputs)
    };
    if let HostInputs::Cluster(id, url) = mode {
        cmd.env("AIV_SHARD", id);
        if args[0] == "--verify" {
            cmd.env("AIV_DATABASE_URL", url);
        }
    }
    let output = cmd
        .arg(program)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .and_then(|mut child| {
            if let (Some(mut pipe), Some(line)) = (child.stdin.take(), input) {
                std::io::Write::write_all(&mut pipe, format!("{line}\n").as_bytes())?;
            }
            child.wait_with_output()
        })
        .map_err(|_| error())?;
    if !output.status.success() {
        return Err(stopped(output.status, error));
    }
    Ok(output.stdout)
}

fn directory_fingerprint(program: &Path, seal: &Seal, namespace: &str) -> Result<String> {
    Ok(directory_binding(program, seal, namespace)?.0)
}

fn directory_binding(
    program: &Path,
    seal: &Seal,
    namespace: &str,
) -> Result<(String, Option<String>)> {
    let bytes = host_with(
        program,
        seal,
        &["--grant-check", namespace],
        HostInputs::Operator,
    )?;
    if bytes.get(64) == Some(&b':') {
        let issuer = std::str::from_utf8(&bytes[65..]).map_err(|_| unconfirmed_directory())?;
        return Ok((
            check_fingerprint(bytes[..64].to_vec())?,
            Some(issuer.to_owned()),
        ));
    }
    Ok((check_fingerprint(bytes)?, None))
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

/// The host names each row that does not open, as the condition that finds it.
fn readable(bytes: &[u8], code: &str, why: &'static str) -> Result<()> {
    let report: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let Some(rows) = report["unreadable"].as_array() else {
        return Ok(());
    };
    let rows: Vec<_> = rows.iter().filter_map(Value::as_str).collect();
    Err(damaged(&rows, code, why))
}

fn damaged(rows: &[&str], code: &str, why: &'static str) -> Diagnostic {
    let mut found = Diagnostic::project(
        code,
        Message::framed(why.into(), &format!("\n{}", rows.join("\n"))),
    );
    found.issues = Some(
        rows.iter()
            .map(|row| Message::from(row.to_string()))
            .collect(),
    );
    found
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

fn catalog_error(issues: Vec<String>) -> Diagnostic {
    let mut d = Diagnostic::project("P404", issues.join(" "));
    d.issues = Some(issues.into_iter().map(Message::from).collect());
    d
}

fn reject(issues: Vec<String>) -> Result<()> {
    if issues.is_empty() { Ok(()) } else { Err(catalog_error(issues)) }
}

/// A failed reload may already have committed an activation. Use the actual
/// epoch and binding seen by the service, including when restoring a version.
fn dev_grants(service: &mut Client, plan: &Plan<'_>) -> Result<db_policy::GrantState> {
    let audit = db_policy::audit_state(service, plan).map_err(invalid)?;
    reject(audit.issues)?;
    audit.grants.ok_or_else(unconfirmed_directory)
}

fn selected_primary(app: &Checked) -> Result<Option<String>> {
    if app.shards().is_empty() {
        return Ok(None);
    }
    let id = std::env::var("AIV_SHARD").unwrap_or_default();
    if !app.shards().contains(&id) {
        return Err(invalid(format!(
            "Select one declared PostgreSQL primary with AIV_SHARD ({}) and its matching connection URL.",
            app.shards().join(", ")
        )));
    }
    Ok(Some(id))
}

fn node_report(app: &Checked, mut output: Value) -> Result<Value> {
    if let Some(id) = selected_primary(app)? {
        output["shard"] = Value::String(id);
    }
    Ok(output)
}

// Keep the shallow catalog probe and the deep OTP scan aligned with serving.
// A standby can have the correct binding and history yet lag a revocation.
fn require_primary(app: &Checked, db: &mut Client) -> Result<()> {
    if !app.shards().is_empty()
        && !db
            .query_one("SELECT NOT pg_catalog.pg_is_in_recovery()", &[])
            .is_ok_and(|row| row.get::<_, bool>(0))
    {
        return Err(Diagnostic::project(
            "P404",
            "Could not confirm a PostgreSQL primary.",
        ));
    }
    Ok(())
}

fn activation_backend(db: &mut Client) -> Result<String> {
    db.query_one("SELECT pg_catalog.pg_backend_pid()", &[])
        .map(|r| r.get::<_, i32>(0).to_string())
        .map_err(|_| unconfirmed_directory())
}

fn audit_catalog(
    app: &Checked,
    db: &mut Client,
    plan: &Plan<'_>,
    own: &Confirmed,
) -> Result<Option<db_policy::GrantState>> {
    require_primary(app, db)?;
    let mut audit = db_policy::audit_state(db, plan).map_err(|e| Diagnostic::project("P404", e))?;
    if plan.people
        && let Some(state) = &audit.grants
        && !state.keeps(&activation(app, own)?)
    {
        audit.issues.push(
            "The database says something else about a kind of record than the active forms.".into(),
        );
    }
    reject(audit.issues)?;
    Ok(audit.grants)
}

fn movement_worker(app: &Checked, dir: &Path) -> Result<PathBuf> {
    runtime::compile_with_admin(
        app,
        dir,
        &[aiv_server::TRANSFER, aiv_server::REBALANCE].join("\n"),
    )
}

impl Target {
    pub fn rebalance(&self, app: &Checked, interval: Option<u64>) -> Result<()> {
        if !name(&self.postgres) || !app.movable() {
            return Err(invalid(
                "Rebalance requires a valid namespace and postgres.rebalance = true.",
            ));
        }
        let seal = contract(app)?.0;
        let urls = runtime::database_inputs(app);
        let mut inputs = vec![seal.key_env.as_str(), "AIV_IDENTITY_FILE"];
        inputs.extend(urls.iter().map(String::as_str));
        if inputs
            .iter()
            .any(|key| std::env::var_os(key).is_none_or(|v| v.is_empty()))
        {
            return Err(invalid(
                "Supply the storage key, identity file and each primary's service URL.",
            ));
        }
        let dir = tempfile::tempdir()?;
        let program = movement_worker(app, dir.path())?;
        // A fresh worker on each pass rechecks the full cluster, closes every
        // connection after failure and never inherits an administrative connection.
        loop {
            let result = runtime::service_command(&inputs)
                .arg(&program)
                .args(["--rebalance", &self.postgres])
                .stdin(Stdio::null())
                .output()?;
            if result.status.success() {
                let report: Value = serde_json::from_slice(&result.stdout)
                    .map_err(|_| invalid("No confirmed placement report. Rerun rebalance."))?;
                show::json(&report);
            } else {
                let why = stopped(result.status, || {
                    invalid(
                        "Rebalance incomplete. Check all primaries, active grants and history. Rerun to resume.",
                    )
                });
                // Another round changes nothing about the key exchange of a server, and the worker
                // has said which one it is.
                if why.code == "P440" {
                    let said = String::from_utf8_lossy(&result.stderr);
                    let last = said.lines().last().unwrap_or_default().to_owned();
                    return Err(Diagnostic::project("P440", last));
                }
                if interval.is_none() {
                    return Err(why);
                }
                show::warn("Rebalance incomplete. Retrying after the watch interval.".into());
            }
            match interval {
                // A watch that nobody can follow ends after the round that it finished.
                Some(seconds) if show::intact() => {
                    std::thread::sleep(Duration::from_secs(seconds))
                }
                _ => return Ok(()),
            }
        }
    }

    pub fn placement(&self, app: &Checked, key: &str) -> Result<()> {
        if !name(&self.postgres)
            || !(1..=128).contains(&key.len())
            || matches!(key, "." | "..")
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
        {
            return Err(invalid(
                "Use a valid ledger namespace and a project key accepted by the HTTP route.",
            ));
        }
        let owner = app
            .shards()
            .iter()
            .max_by_key(|id| {
                runtime::shape_id(&format!("aiv/shards/v1\0{}\0{key}\0{id}", self.postgres))
            })
            .ok_or_else(|| invalid("Placement requires postgres.shards."))?;
        let mut result =
            json!({"namespace":self.postgres, "shard":owner, "algorithm":"aiv/shards/v1"});
        if app.movable() {
            result["scope"] = json!("initial");
        }
        show::json(&result);
        Ok(())
    }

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
        let digest = check_fingerprint(host_with(
            program,
            seal,
            &["--grant-check", &self.postgres],
            HostInputs::Local(identity.as_os_str()),
        )?)?;
        let shape = runtime::contract_shape(app);
        let mut client = connect_with_roots(true, role, db.admin_url(), None)?.0;
        let own = self.keys(app, program, &shape, &mut client, &[], HostInputs::Local(key.as_ref()))?;
        let plan = self.plan(app, &shape, &own.proof)?;
        db_policy::deploy(&mut client, &plan, own.keys.as_ref()).map_err(|e| Diagnostic::project("P407", e))?;
        let mut service = connect_with_roots(false, role, db.service_url(), None)?.0;
        let current = dev_grants(&mut service, &plan)?;
        if current.matches(&digest) {
            return Ok(());
        }
        db_policy::activate_directory(&mut client, &plan, current.epoch, &digest, None, &forgotten())
            .map_err(|_| unconfirmed_directory())?;
        if !dev_grants(&mut service, &plan)?.matches(&digest) {
            return Err(unconfirmed_directory());
        }
        Ok(())
    }

    fn plan<'a>(
        &'a self,
        app: &'a Checked,
        shape: &'a str,
        proof: &'a str,
    ) -> Result<Plan<'a>> {
        let role = contract(app)?.1;
        if !name(&self.postgres) {
            return Err(invalid(
                "Use a lowercase PostgreSQL namespace matching [a-z][a-z0-9_]{0,40}.",
            ));
        }
        Ok(Plan {
            namespace: &self.postgres,
            read_only: app.mode == Entry::Private,
            projected: app.projected(),
            guarded: app.gate.is_some() || app.rows.is_some(),
            people: app.rows.is_some(),
            sessions: crate::web::sessions(app),
            role,
            shape,
            proof,
        })
    }

    /// The keys that the namespace has now, or new ones.
    fn keys(&self, app: &Checked, program: &Path, shape: &str, db: &mut Client, names: &[&str], mode: HostInputs<'_>) -> Result<Confirmed> {
        let row = db_policy::wrapped(db, &self.plan(app, shape, "")?).map_err(|e| catalog_error(vec![e]))?;
        confirm(app, program, &self.postgres, row, names, mode)
    }

    fn execute<T>(
        &self,
        app: &Checked,
        admin: bool,
        run: impl FnOnce(&Path, &Plan<'_>, &Confirmed, &mut Client) -> Result<T>,
    ) -> Result<T> {
        self.execute_for(app, admin, &[], run)
    }

    /// The same for a command that names people.
    fn execute_for<T>(
        &self,
        app: &Checked,
        admin: bool,
        names: &[&str],
        run: impl FnOnce(&Path, &Plan<'_>, &Confirmed, &mut Client) -> Result<T>,
    ) -> Result<T> {
        self.execute_with(app, admin, names, |program, plan, own, db, _| run(program, plan, own, db))
    }

    /// With a connection of the deployment login or of the service, and its key exchange.
    fn execute_with<T>(
        &self,
        app: &Checked,
        admin: bool,
        names: &[&str],
        run: impl FnOnce(&Path, &Plan<'_>, &Confirmed, &mut Client, &'static str) -> Result<T>,
    ) -> Result<T> {
        selected_primary(app)?;
        let shape = runtime::contract_shape(app);
        self.plan(app, &shape, "")?;
        let temp = tempfile::tempdir()?;
        let program = runtime::compile(app, temp.path())?;
        let mut db = connected(admin, contract(app)?.1);
        // Without a database the host still says whether it has a key at all.
        let own = match &mut db {
            Ok((db, _)) => self.keys(app, &program, &shape, db, names, mode(app))?,
            Err(_) => confirm(app, &program, &self.postgres, None, names, mode(app))?,
        };
        let (mut db, key_exchange) = db?;
        run(&program, &self.plan(app, &shape, &own.proof)?, &own, &mut db, key_exchange)
    }

    /// Add a token of a person, or remove one or all of them. The host seals the row,
    /// and the deployment login writes it.
    pub(crate) fn people(&self, app: &Checked, change: &People<'_>) -> Result<()> {
        let person = change.person();
        person_name(person)?;
        with_people(app)?;
        self.execute_for(app, true, &[person], |program, plan, own, db| {
            opened(own)?;
            let none = "0".repeat(64);
            let digest = match change {
                People::RemoveAll(_) => None,
                People::Add(_, digest) | People::Remove(_, digest) => Some(digest),
            };
            let row = somebody(db, plan, &own.names[0])?;
            let args = ["--people-row", plan.namespace, person];
            let (told, who) = about(program, contract(app)?.0, &args, HostInputs::Operator, own, row.as_ref(), digest.unwrap_or(&none))?;
            let [token, sealed] = &sealed_token(&told)?;
            let failed = |e| Diagnostic::project("P407", e);
            let mut report = json!({"ok":true,"namespace":plan.namespace,"person":person});
            if matches!(change, People::Add(..)) {
                let token = db_policy::Token { token, person: &who, sealed };
                let Some(had) = db_policy::add_token(db, plan, &token).map_err(failed)? else {
                    return Err(people_needed(
                        "Another person has this token. Give each person tokens of their own.",
                    ));
                };
                report["added"] = json!(1);
                // Somebody new can have the name of somebody who is there.
                if matches!(who.row, Known::There(_)) {
                    report["note"] = json!(format!(
                        "{person} is here already, with {}, {} and {}. If you mean somebody else, take this token away with aivk people remove {person} --one-token, give the first one another name with aivk people rename {person} NEW, and add {person} again.",
                        many(had.records, "own record"), many(had.roles, "other role"), many(had.tokens, "other token")
                    ));
                }
            } else {
                let token = digest.map(|_| token.as_slice());
                let removed =
                    db_policy::remove_tokens(db, plan, &who.number, token).map_err(failed)?;
                if removed == 0 {
                    return Err(people_needed(match change {
                        People::RemoveAll(_) => {
                            format!("Nothing was removed. {person} has no token here.")
                        }
                        _ => format!("Nothing was removed. {person} does not have this token."),
                    }));
                }
                report["removed"] = json!(removed);
            }
            show::json(&report);
            Ok(())
        })
    }

    /// Give somebody another name. Everything else stays theirs, and the old name is free.
    pub(crate) fn rename(&self, app: &Checked, old: &str, new: &str) -> Result<()> {
        [old, new].into_iter().try_for_each(person_name)?;
        with_people(app)?;
        self.execute_for(app, true, &[old, new], |program, plan, own, db| {
            opened(own)?;
            let Some(row) = somebody(db, plan, &own.names[0])? else {
                return Err(people_needed(format!("Nothing was changed. Nobody here is called {old}. aivk people list prints the names.")));
            };
            if somebody(db, plan, &own.names[1])?.is_some() {
                return Err(people_needed(format!(
                    "Nothing was changed. Somebody here is called {new} already. Choose another name, or first give that person one."
                )));
            }
            let args = ["--people-name", plan.namespace, old, new];
            let (_, who) = about(program, contract(app)?.0, &args, HostInputs::Operator, own, Some(&row), "")?;
            let Known::New(named) = who.row else {
                return Err(Diagnostic::project("P403", "The host did not seal the row of this person."));
            };
            if !db_policy::rename(db, plan, &row, &named).map_err(|e| Diagnostic::project("P407", e))? {
                return Err(people_needed(format!(
                    "Nothing was changed. Something about {old} or {new} has changed at this moment. Run the command again."
                )));
            }
            show::json(&json!({"ok":true,"namespace":plan.namespace,"person":new,"before":old}));
            Ok(())
        })
    }

    /// A line for each person whom the service knows.
    pub(crate) fn list_people(&self, app: &Checked) -> Result<()> {
        with_people(app)?;
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            let failed = || {
                Diagnostic::project(
                    "P404",
                    "The list of people is not complete. Check the key and the deployment login.",
                )
            };
            each(app, program, &["--people-list", plan.namespace], true, failed, |row| show::json(&row))?;
            Ok(())
        })
    }

    /// What operators have activated, the oldest first: when, whose approvals of the forms
    /// counted, and the lines that changed.
    pub fn history(&self, app: &Checked) -> Result<()> {
        if app.gate.is_none() && app.rows.is_none() {
            return Err(Diagnostic::project("P421", "Nobody activates a service without roles, so it has no history."));
        }
        self.execute(app, true, |program, plan, own, db| {
            opened(own)?;
            let audit = db_policy::audit_state(db, plan).map_err(|e| Diagnostic::project("P404", e))?;
            reject(audit.issues)?;
            let state = audit.grants.ok_or_else(unconfirmed_directory)?;
            let (now, mut past, mut lost) = (state.epoch, Past::default(), Vec::new());
            // Every number has a row, so one that is gone is missed.
            let gone = |from: i64, to: i64, lost: &mut Vec<String>| {
                let (rows, place) = match from == to {
                    true => (from.to_string(), format!("='{from}'")),
                    false => (format!("{from} to {to}"), format!(" BETWEEN {from} AND {to}")),
                };
                if from <= to {
                    show::say(shown![Name(&rows), " · No row is there. Somebody has removed it."]);
                    lost.push(format!("activations WHERE epoch{place}"));
                }
            };
            let whole = each(app, program, &["--activations", plan.namespace], true, no_history, |row| {
                let (from, read) = (past.last + 1, past.read(&row));
                let epoch = past.last;
                gone(from, now.min(epoch - 1), &mut lost);
                let by = row["approved_by"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
                let who = match (&read, by.is_empty()) {
                    (Row::Broken, _) => {
                        show::say(shown![epoch, " · This row does not open. Somebody has changed it."]);
                        lost.push(format!("activations WHERE epoch='{epoch}'"));
                        return;
                    }
                    (Row::Closed, _) => "Closed for everybody.".into(),
                    (_, true) => "No approval was asked for.".into(),
                    _ => shown!["Approved by ", Name(&by)],
                };
                show::say(shown![epoch, " · ", Name(&row["at"].as_str().unwrap_or_default().replace('Z', " UTC")), " · ", who]);
                let Row::Forms(lines, other) = read else { return };
                match lines {
                    Lines::Other(changed) => changed.into_iter().for_each(|line| show::say((&Message::from(line)).into())),
                    Lines::Lost => show::say("  The lines of its forms stood in a row that does not open or is gone.".into()),
                    Lines::Same if other && app.rows.is_some() => show::say(shown!["  ", ANOTHER_TYPE]),
                    Lines::Same => show::say("  The same forms.".into()),
                }
                if other && app.rows.is_none() {
                    show::say(shown!["  The file of the people has the SHA-256 ", Name(&past.digest)]);
                }
            })?;
            if !whole {
                return Ok(());
            }
            gone(past.last + 1, now, &mut lost);
            if past.last == now && !past.fits(&state) {
                show::say("The contract has other forms than the last row. Somebody has changed it, or removed a row.".into());
                lost.push("contract WHERE singleton".into());
            }
            if now == 0 {
                show::say("Nobody has activated anything yet.".into());
            } else if !past.lines.is_empty() {
                show::say("A form that needs no activation, such as the one of a page, can have changed before the number that shows it.".into());
            }
            let lost: Vec<_> = lost.iter().map(String::as_str).collect();
            match lost.is_empty() {
                true => Ok(()),
                false => Err(damaged(&lost, "P404", "The history has damage in these rows:")),
            }
        })
    }

    /// Start a record that nobody can create in the service, or give it to another owner.
    pub(crate) fn own(&self, app: &Checked, person: &str, kind: &str, key: &str) -> Result<()> {
        person_name(person)?;
        with_people(app)?;
        let own = app.kinds.iter().find(|own| own.name == kind);
        let names = || app.kinds.iter().filter(|own| own.within.is_none() && own.owned().is_none()).map(|own| own.name.as_str()).collect::<Vec<_>>().join(", ");
        match own {
            None => return Err(people_needed(format!("The service has no kind {kind}. An operator starts {}.", names()))),
            Some(own) if own.within.is_some() || own.owned().is_some() => {
                return Err(people_needed(format!(
                    "People create a {kind} in the service themselves. An operator starts only what lies in no other record and nobody can create: {}.",
                    names()
                )));
            }
            _ => {}
        }
        self.execute_for(app, true, &[person], |program, plan, own, db| {
            opened(own)?;
            let row = somebody(db, plan, &own.names[0])?;
            let args = ["--people-start", plan.namespace, person, kind, key, "3"];
            let start = about(program, contract(app)?.0, &args, mode(app), own, row.as_ref(), "")?;
            let new = started(db, plan, &start)?;
            let mut report = json!({"ok":true,"namespace":plan.namespace,"person":person,"owns":format!("{kind}={key}"),"new":new});
            let passed: Vec<_> = start.0["passed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if let (Some(seen), false) = (start.0["seen"].as_i64(), passed.is_empty()) {
                let former = start.0["former"].as_str().unwrap_or("somebody who has no name any more");
                report["version"] = json!(seen + 1);
                report["note"] = json!(format!(
                    "{} was about {former}, and is about {person} from version {} on. The versions before it stay with {former}.",
                    passed.join(", "), seen + 1
                ));
            }
            show::json(&report);
            Ok(())
        })
    }

    /// The database of `aivk dev`, with its people and a record of each kind that an operator
    /// starts.
    pub(crate) fn prepare_dev_people(
        &self,
        app: &Checked,
        program: &Path,
        db: &crate::devdb::DevDb,
        key: &str,
        people: &[(&str, String)],
    ) -> Result<()> {
        let (seal, role) = contract(app)?;
        let shape = runtime::contract_shape(app);
        let mut client = connect_with_roots(true, role, db.admin_url(), None)?.0;
        let names: Vec<_> = people.iter().map(|(name, _)| *name).collect();
        let own = self.keys(app, program, &shape, &mut client, &names, HostInputs::Local(key.as_ref()))?;
        let plan = self.plan(app, &shape, &own.proof)?;
        let failed = |e| Diagnostic::project("P407", e);
        db_policy::deploy(&mut client, &plan, own.keys.as_ref()).map_err(failed)?;
        let mut service = connect_with_roots(false, role, db.service_url(), None)?.0;
        let current = dev_grants(&mut service, &plan)?;
        let forms = activation(app, &own)?;
        if !current.matches(forms.digest) {
            let backend = activation_backend(&mut client)?;
            let again = |kinds: &[i64]| {
                let mode = HostInputs::Development(key, db.admin_url());
                told(host_input(program, seal, &["--people-told", &self.postgres, &numbers(kinds), &backend], mode, None))
            };
            db_policy::activate_people(&mut client, &plan, current.epoch, &forms, &forgotten(), &[], again)
                .map_err(|why| unchanged(&own, why))?;
        }
        let active = dev_grants(&mut service, &plan)?;
        if !active.matches(forms.digest) || !active.keeps(&forms) {
            return Err(unconfirmed_directory());
        }
        // A reload or a recovery keeps the people and their original tokens.
        if current.epoch != 0 {
            return Ok(());
        }
        // The rows of these people, who are there from the first of these questions on.
        let ask = |client: &mut Client, args: &[&str], more: &str| {
            let at = names.iter().position(|name| *name == args[2]).ok_or_else(unconfirmed_directory)?;
            let row = somebody(client, &plan, &own.names[at])?;
            about(program, seal, args, HostInputs::Development(key, db.admin_url()), &own, row.as_ref(), more)
        };
        for (person, digest) in people {
            let (told, who) = ask(&mut client, &["--people-row", &self.postgres, person], digest)?;
            let [token, sealed] = &sealed_token(&told)?;
            db_policy::add_token(&mut client, &plan, &db_policy::Token { token, person: &who, sealed }).map_err(failed)?;
        }
        let first = app.kinds.iter().filter(|kind| kind.within.is_none() && kind.owned().is_none());
        for kind in first {
            for (person, role) in [("owner", "3"), ("editor", "2"), ("member", "1")] {
                let start = ask(&mut client, &["--people-start", &self.postgres, person, &kind.name, STARTED, role], "")?;
                started(&mut client, &plan, &start)?;
            }
        }
        Ok(())
    }

    pub fn deploy(&self, app: &Checked, dry: bool) -> Result<()> {
        let issuer = std::env::var_os("AIV_ISSUER_ROLE");
        let issuer = issuer
            .as_deref()
            .map(|name| name.to_str().ok_or_else(unconfirmed_directory))
            .transpose()?;
        if issuer.is_some()
            && (dry
                || !app.shards().is_empty()
                || !app
                    .gate
                    .as_ref()
                    .is_some_and(|gate| gate.policy.publish.is_some()))
        {
            return Err(invalid(
                "An online issuer requires deployment of a fresh single-primary publication namespace.",
            ));
        }
        if dry {
            show::page(&db_policy::sql(&self.plan(app, "", "")?).map_err(invalid)?);
            return Ok(());
        }
        let people = app.rows.is_some();
        let seal = contract(app)?.0;
        self.execute(app, true, |_, plan, own, db| {
            db_policy::deploy_with_issuer(db, plan, own.keys.as_ref(), issuer)
                .map_err(|e| Diagnostic::project("P407", e))?;
            let mut report = json!({
                "ok": true, "namespace": plan.namespace, "role": plan.role,
                "cipher": seal.cipher, "key_id": seal.key_id,
                "storage_format": db_policy::STORAGE_FORMAT,
            });
            if people {
                report["people"] = json!("database");
            }
            if let Some(findings) = &app.findings {
                report["findings"] = findings.clone();
            }
            show::json(&node_report(app, report)?);
            Ok(())
        })
    }

    /// What an activation that gives up the kinds in `left` would change, before anybody asks for one: what
    /// everybody sees, then what `--history` will say about it. Whatever stops an activation comes before the
    /// first word.
    fn foresee(
        &self, app: &Checked, program: &Path, plan: &Plan<'_>, own: &Confirmed, db: &mut Client, left: &[(i64, String, i64)],
    ) -> Result<()> {
        let state = db_policy::audit_state(db, plan).map_err(|e| Diagnostic::project("P404", e))?;
        let grants = state.grants.ok_or_else(|| Diagnostic::project("P404", "Inspect the reported drift with aivk audit first."))?;
        let mut past = Past::default();
        each(app, program, &["--activations", plan.namespace], true, no_history, |row| {
            // Somebody can activate other forms in between. Then `--expect` refuses.
            if row["epoch"].as_i64().is_some_and(|epoch| epoch <= grants.epoch) {
                past.read(&row);
            }
        })?;
        let (known, first, now) = (past.known(&grants), past.since == 0, &app.contracts.lines[..]);
        // Nobody reads anything from a closed service. `migrate --about` closes one and works the records out
        // with forms that no row has, so the table does not say either what everybody read until then. Whoever
        // cannot know that hears of everything that is open afterwards.
        let before = if known && grants.enabled() { &past.lines[..] } else { &[] };
        // What the contract gets. An activation needs the file of the people for it, and this does not.
        let (mut digest, mut seen) = (None, Vec::new());
        if let Some(rows) = &app.rows {
            digest = Some(rows.digest.clone());
            let forms = activation(app, own)?;
            if let Some((kind, records)) = db_policy::unknown_kind(db, plan, &forms).map_err(|e| Diagnostic::project("P404", e))? {
                return Err(unknown(own, kind, records));
            }
            let others = grants.others(&forms);
            let said = match others.is_empty() {
                true => Vec::new(),
                false => told(host(app, program, contract(app)?.0, &["--people-told", plan.namespace, &numbers(&others)])).map_err(people_needed)?,
            };
            seen = everybody(plan, own, db, &forms, &said, (before, now), left)?;
            if known && seen.is_empty() {
                seen.push("Nobody without a role may read another record or field than before.".into());
            }
        } else if let Ok(own) = directory_fingerprint(program, contract(app)?.0, plan.namespace) {
            digest = Some(own);
        }
        match (known, first) {
            (false, _) => show::say(shown![
                "Nobody can say here what changes, because the row with the lines of activation ", grants.epoch,
                " is gone or does not open. aivk grants --history names it."
            ]),
            (_, true) => show::say("Nobody has activated anything yet.".into()),
            _ if grants.enabled() => {}
            _ => show::say(match app.rows {
                Some(_) => "The service is closed, so nobody reads anything now. This says all that everybody may read when it opens. The lines compare with the forms that were active before.",
                None => "The service is closed. This compares with the forms that were active before.",
            }.into()),
        }
        seen.into_iter().for_each(show::say);
        if known {
            let changed = crate::contract::between(&past.lines, now);
            let other = digest.as_ref().is_some_and(|own| *own != past.digest);
            show::say(match (first, changed.is_empty(), other && app.rows.is_some()) {
                (true, ..) => "Every line of the forms is new:".into(),
                (_, false, _) => shown!["What changes in the forms since activation ", past.since, ":"],
                (_, _, true) => ANOTHER_TYPE.into(),
                _ => shown!["The forms are those of activation ", past.since, "."],
            });
            changed.into_iter().for_each(|line| show::say((&Message::from(line)).into()));
            match (&app.rows, &digest) {
                (None, None) => show::say("The file of the people cannot be read here or does not fit these forms. An activation needs one that does, and this does not say whether it is another one.".into()),
                (None, Some(own)) if other => show::say(shown!["The file of the people has the SHA-256 ", Name(own)]),
                _ => {}
            }
        }
        // All that there are, because whoever activates the forms decides about each of them. `--history`
        // says afterwards which ones are new.
        let learns = app.kinds.iter().flat_map(|kind| kind.learns.iter().map(move |(way, who)| (kind, way, who)));
        for (kind, way, who) in learns {
            let (kept, learned): (Vec<_>, Vec<_>) = who.split(", ").partition(|who| who.ends_with(LEFT));
            for (says, all) in [("Somebody learns a field that they may not read · ", learned), ("An erasure leaves a copy of a field · ", kept)] {
                if !all.is_empty() {
                    show::say(shown![says, Name(&format!("learns/{} {way}={}", kind.name, all.join(", ")))]);
                }
            }
        }
        let leave = show::Shown::join(left.iter().map(|(_, name, _)| shown![" --leave ", Name(name)]));
        show::say(shown!["Nothing has changed yet. To activate these forms: aivk grants PROJECT --postgres ", Name(plan.namespace), " --expect ", grants.epoch, leave]);
        Ok(())
    }

    pub fn grants(&self, app: &Checked, expect: Option<i64>, disable: bool, leave: &[String]) -> Result<()> {
        if app.gate.is_none() && app.rows.is_none() || expect.is_some_and(|expect| !(0..i64::MAX).contains(&expect)) {
            return Err(Diagnostic::project(
                "P421",
                "Use a guarded ledger and its current nonnegative grant epoch.",
            ));
        }
        let people = app.rows.is_some();
        if !leave.is_empty() && (disable || !people) {
            return Err(Diagnostic::project("P421", "--leave gives up a kind of record of a service whose people are in the database, while its forms are activated."));
        }
        self.execute(app, true, |program, plan, own, db| {
            let Some(expect) = expect else {
                let left = if people { left_kinds(app, program, plan, leave)? } else { Vec::new() };
                return self.foresee(app, program, plan, own, db, &left);
            };
            if people && !disable {
                if !db_policy::namespace_people(db, &self.postgres).map_err(invalid)? {
                    return Err(Diagnostic::project("P407", db_policy::elsewhere(true)));
                }
                let left: Vec<_> = left_kinds(app, program, plan, leave)?.into_iter().map(|(kind, ..)| kind).collect();
                let seal = contract(app)?.0;
                let backend = activation_backend(db)?;
                let again = |kinds: &[i64]| told(host(app, program, seal, &["--people-told", plan.namespace, &numbers(kinds), &backend]));
                let forms = activation(app, own)?;
                let row = remembered(app, program, plan.namespace, expect, &opens(app, forms.digest))?;
                let epoch = db_policy::activate_people(db, plan, expect, &forms, &row, &left, again)
                    .map_err(|why| unchanged(own, why))?;
                show::json(&json!({"ok":true,"namespace":plan.namespace,"epoch":epoch,"enabled":true}));
                return Ok(());
            }
            if !disable && app.web.as_ref().is_some_and(|web| web.records.is_some()) {
                // The host reads the file, so it puts the digest there itself.
                let summary = host_input(
                    program,
                    contract(app)?.0,
                    &["--record-activate", plan.namespace, &expect.to_string()],
                    mode(app),
                    Some(&opens(app, "")),
                )?;
                let expected =
                    json!({"ok":true,"namespace":plan.namespace,"epoch":expect + 1,"enabled":true});
                if serde_json::from_slice::<Value>(&summary).ok().as_ref() != Some(&expected) {
                    return Err(unconfirmed_directory());
                }
                show::json(&expected);
                return Ok(());
            }
            let (digest, issuer) = if disable {
                (String::new(), None)
            } else {
                directory_binding(program, contract(app)?.0, plan.namespace)?
            };
            let given = if disable { CLOSES.into() } else { opens(app, &digest) };
            let row = remembered(app, program, plan.namespace, expect, &given)?;
            let epoch = db_policy::activate_directory(
                db,
                plan,
                expect,
                &digest,
                issuer.as_deref(),
                &row,
            )
            .map_err(|_| {
                Diagnostic::project(
                    "P421",
                    "Grant change unconfirmed. Audit the binding and epoch before retrying.",
                )
            })?;
            show::json(&node_report(
                    app,
                    json!({"ok":true,"namespace":plan.namespace,"epoch":epoch,"enabled":!disable})
                )?);
            Ok(())
        })
    }

    /// `erased` is the list of everybody who is erased. It has to say the same as the tables.
    pub(crate) fn observe(&self, app: &Checked, deep: bool, active: bool, erased: Option<&Path>) -> Result<Observation> {
        if active && app.gate.is_none() && app.rows.is_none() {
            return Err(unconfirmed_directory());
        }
        if erased.is_some() {
            with_people(app)?;
        }
        let people = app.rows.is_some();
        self.execute_with(app, false, &[], |program, plan, own, db, key_exchange| {
            let seal = contract(app)?.0;
            // Without a file, the forms of the project are what an operator activates.
            let approved = || match people {
                true => Ok(app.rows.as_ref().map_or(String::new(), |rows| rows.digest.clone())),
                false => directory_fingerprint(program, seal, plan.namespace),
            };
            let (grants, history_rows) = audit_samples(
                || audit_catalog(app, db, plan, own),
                active.then_some(approved),
                || {
                    deep.then(|| {
                        let out = host(app, program, seal, &["--verify", plan.namespace])?;
                        readable(&out, "P404", "These rows do not open with the key:")?;
                        count(&out)
                    })
                        .transpose()
                },
            )?;
            let listed = erased.map(|list| erase::compared(app, program, db, plan, list)).transpose()?;
            Ok(Observation {
                people,
                history_rows,
                key_exchange,
                split_fenced: grants.as_ref().is_some_and(|state| state.split_fenced),
                grants: grants.map(|state| (state.epoch, state.enabled())),
                erasures: people.then(|| erase::counted(app, program, plan.namespace)).transpose()?,
                listed,
            })
        })
    }

    /// Bracket all primary scans with the same grant observations. This provides
    /// an overlapping grant interval. History is still sampled per primary.
    pub(crate) fn observe_cluster(&self, app: &Checked, deep: bool, active: bool) -> Result<Value> {
        if app.shards().is_empty() {
            return Err(invalid("Cluster observation requires postgres.shards."));
        }
        let shape = runtime::contract_shape(app);
        self.plan(app, &shape, "")?;
        let temp = tempfile::tempdir()?;
        let owners = app.movable() && active;
        let program = if owners {
            movement_worker(app, temp.path())?
        } else {
            runtime::compile(app, temp.path())?
        };
        let (seal, role) = contract(app)?;
        let ns = &self.postgres;
        let mut nodes = Vec::new();
        let catalog = |db: &mut Client, proof: &str| -> Result<_> {
            audit_catalog(app, db, &self.plan(app, &shape, proof)?, &Confirmed::default())?
                .ok_or_else(unconfirmed_directory)
        };
        for id in app.shards() {
            let var = runtime::primary_url_name(id);
            let url = std::env::var(&var)
                .map_err(|_| invalid(format!("Set {var} for the cluster audit.")))?;
            let (mut db, key_exchange) =
                connect_url(false, role, &url).map_err(|why| match why.code.as_str() {
                    "P440" => Diagnostic::project("P440", format!("{var}: {}", why.message)),
                    _ => Diagnostic::project("P402", format!("Check {var} and its service login.")),
                })?;
            let proof = self.keys(app, &program, &shape, &mut db, &[], HostInputs::Cluster(id, &url))?.proof;
            let grants = catalog(&mut db, &proof)?;
            nodes.push((id, url, db, proof, grants, key_exchange));
        }
        let directory = || directory_fingerprint(&program, seal, ns);
        let digest = active.then(directory).transpose()?;
        let mut total = 0u64;
        let mut primaries = BTreeMap::new();
        for (id, url, _, _, grants, key_exchange) in &nodes {
            if digest.as_ref().is_some_and(|d| !grants.matches(d)) {
                return Err(unconfirmed_directory());
            }
            let rows = if deep {
                let bytes = host_with(
                    &program,
                    seal,
                    &["--verify", ns],
                    HostInputs::Cluster(id, url),
                )?;
                let n = count(&bytes)?;
                total = total
                    .checked_add(n)
                    .ok_or_else(|| invalid("Invalid combined history size."))?;
                Some(n)
            } else {
                None
            };
            primaries.insert((*id).clone(), json!({"history_rows":rows,"key_exchange":key_exchange,"grants":{"epoch":grants.epoch,"enabled":grants.enabled()}}));
        }
        let ownership = if owners {
            let urls = runtime::database_inputs(app);
            let mut vars = vec![seal.key_env.as_str(), "AIV_IDENTITY_FILE"];
            vars.extend(urls.iter().map(String::as_str));
            let observed = runtime::service_command(&vars)
                .arg(&program)
                .args(["--ownership", ns])
                .stdin(Stdio::null())
                .output()?;
            if !observed.status.success() {
                return Err(invalid(
                    "Project ownership unconfirmed. Verify every primary and resume interrupted moves with rebalance.",
                ));
            }
            Some(
                serde_json::from_slice::<Value>(&observed.stdout)
                    .map_err(|_| invalid("Invalid project ownership observation."))?,
            )
        } else {
            None
        };
        if let Some(expected) = digest
            && directory()? != expected
        {
            return Err(unconfirmed_directory());
        }
        for (_, _, mut db, proof, grants, _) in nodes {
            if catalog(&mut db, &proof)? != grants {
                return Err(unconfirmed_directory());
            }
        }
        let mut report = json!({
            "scope":"all project primaries", "namespace":ns, "primaries":primaries,
            "history_rows":deep.then_some(total),"active_directory_match":active.then_some(true)
        });
        if let Some(owners) = ownership {
            report["ownership"] = owners;
        }
        Ok(report)
    }

    pub fn declared_format(&self, app: &Checked, machine: bool) -> Result<()> {
        let selected = selected_primary(app)?;
        let role = contract(app)?.1;
        if machine {
            TOLD.call_once(|| ());
        }
        let (mut db, exchange) = connected(false, role)?;
        require_primary(app, &mut db)?;
        let format = db_policy::declared_format(&mut db, &self.postgres, role)
            .map_err(|why| Diagnostic::project("P404", why))?;
        if machine {
            let mut report = json!({
                "namespace": self.postgres, "declared_storage_format": format,
                "key_exchange": exchange, "scope": "catalog declaration only"
            });
            if let Some(id) = selected {
                report["requested_shard"] = json!(id);
            }
            show::json(&report);
        } else {
            let label = format.map_or_else(|| "unnumbered".to_string(), |n| n.to_string());
            show::say(shown![Name(&self.postgres), " · declared storage format · ", Name(&label)]);
        }
        Ok(())
    }

    pub fn audit(&self, app: &Checked, deep: bool, active: bool, machine: bool, erased: Option<&Path>) -> Result<()> {
        if machine {
            TOLD.call_once(|| ()); // The report has a field for it.
        }
        if !app.shards().is_empty() && std::env::var_os("AIV_SHARD").is_none() {
            let mut report = self.observe_cluster(app, deep, active)?;
            if machine {
                report["ok"] = json!(true);
                report["storage"] = storage_report(app).expect("checked storage");
                report["storage_format"] = json!(db_policy::STORAGE_FORMAT);
                report["issues"] = json!([]);
                show::json(&report);
            } else {
                for id in app.shards() {
                    let node = &report["primaries"][id];
                    show::say(shown![
                        "OK · ",
                        Name(id),
                        " · grant epoch ",
                        Shown::json(&node["grants"]["epoch"]),
                        " · enabled ",
                        Shown::json(&node["grants"]["enabled"]),
                        " · verified frames ",
                        node["history_rows"].as_u64().map_or("unchecked".into(), Shown::from),
                        " · key exchange ",
                        Name(node["key_exchange"].as_str().unwrap_or_default())
                    ]);
                }
                if active {
                    show::say("All primary grants matched the active directory.".into());
                }
                if let Some(owners) = report.get("ownership") {
                    show::say(shown!["Project ownership · ", Shown::json(owners)]);
                }
            }
            return Ok(());
        }
        let Observation {
            people,
            history_rows,
            key_exchange,
            split_fenced,
            grants,
            erasures,
            listed,
        } = self.observe(app, deep, active, erased)?;
        let (seal, role) = contract(app)?;
        if machine {
            let storage = storage_report(app).expect("checked storage");
            let mut report = json!({
                "ok": true, "namespace": self.postgres, "role": role,
                "storage_format": db_policy::STORAGE_FORMAT,
                "cipher": seal.cipher, "key_id": seal.key_id, "issues": [],
                "history_rows": history_rows, "scope":"transaction ledger", "storage":storage,
                "key_exchange": key_exchange,
            });
            if let Some((epoch, enabled)) = grants {
                report["grants"] = json!({"epoch":epoch,"enabled":enabled});
            }
            if people {
                report["people"] = json!("database");
            }
            if let Some(all) = erasures {
                report["erasures"] = json!({"closed":all.closed,"overdue":all.overdue,"unfinished":all.unfinished,"erased":all.erased});
            }
            if let Some(lines) = listed {
                report["listed"] = json!(lines);
            }
            if split_fenced {
                report["split_fenced"] = json!(true);
            }
            if active {
                let name = if people {
                    "active_forms_match"
                } else {
                    "active_directory_match"
                };
                report[name] = json!(true);
            }
            show::json(&node_report(app, report)?);
        } else {
            if let Some(primary) = selected_primary(app)? {
                show::say(shown!["PostgreSQL primary · ", Name(&primary)]);
            }
            show::say(shown![
                "OK · ",
                Name(&self.postgres),
                " · ",
                Name(role),
                " · ",
                Name(&seal.cipher),
                " · ",
                Name(&seal.key_id),
                " · catalog, RLS, grants and key binding · storage format ",
                db_policy::STORAGE_FORMAT as i64
            ]);
            let fields = ledger_fields(app);
            let names = if fields.is_empty() {
                "none".to_owned()
            } else {
                fields.join(", ")
            };
            show::say(shown!["SQL plaintext fields (contract) · ", Name(&names)]);
            show::say(shown!["Visible ledger metadata · ", Name(&LEDGER_METADATA.join(", "))]);
            show::say(shown![
                "Key exchange of this connection · ",
                Name(key_exchange)
            ]);
            if let Some((epoch, enabled)) = grants {
                show::say(shown!["Identity grants · epoch ", epoch, " · enabled ", enabled]);
            }
            if split_fenced {
                show::say("Repartition fence · grant changes blocked".into());
            }
            if active {
                show::say(match people {
                    true => "The active forms are the ones of this project.".into(),
                    false => "Private identity file matches active grants.".into(),
                });
            }
            if let Some(all) = erasures.filter(|all| all.closed + all.overdue + all.unfinished + all.erased > 0) {
                show::say(shown!["Erasures · ", all.closed, " closed · ", all.overdue, " overdue · ", all.unfinished, " unfinished · ", all.erased, " erased"]);
                if all.overdue + all.unfinished > 0 {
                    show::say("Nobody gets anything of theirs. aivk people erase --due ends whatever is overdue or unfinished.".into());
                }
            }
            if let Some(lines) = listed {
                show::say(shown!["The list has ", lines, if lines == 1 { " line" } else { " lines" }, ", and everybody in it who is in these tables is erased."]);
            }
            if let Some(n) = history_rows {
                show::say(shown!["Verified ", n, " authenticated frames and revision continuity."]);
            } else {
                show::say("History contents unchecked. Use --deep to verify stored frames.".into());
            }
        }
        Ok(())
    }

    /// Seal the versions again that lie under a former answer to whom they are about, and close the
    /// service until somebody activates the forms with the new ones. If values would go with that,
    /// `expect` has to say how many.
    pub(crate) fn answers(&self, app: &Checked, expect: Option<u32>) -> Result<()> {
        with_people(app)?;
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            let expect = expect.map(|values| values.to_string()).unwrap_or_default();
            let out = host(app, program, contract(app)?.0, &["--people-answers", plan.namespace, &expect])?;
            readable(&out, "P405", "Nothing was changed. These rows do not open or are gone:")?;
            let told: Value = serde_json::from_slice(&out).unwrap_or_default();
            if told["refused"] == "same_answers" {
                return Err(Diagnostic::project("P462", "Nothing was changed. Every record of this namespace lies under the answers of these forms already. If they say something else than you mean, change about.whom or FIELD.about first."));
            }
            if told["refused"] == "empties" {
                let (_, gone) = emptied(&told["more"], plan.namespace).ok_or_else(|| invalid("The host did not say what goes. Run audit."))?;
                return Err(Diagnostic::project("P460", format!("Nothing was changed. {gone}")));
            }
            let (rows, epoch) = (count(&out)?, told["epoch"].as_i64().ok_or_else(|| invalid("The host did not say what it did. Run audit."))?);
            show::json(&json!({
                "ok":true, "namespace":plan.namespace, "rows":rows, "emptied":told["emptied"], "epoch":epoch, "enabled":false,
                "note":format!("These versions are sealed for the people whom the forms name now. The service is closed until you activate the forms: aivk grants PROJECT --postgres {} --expect {epoch}. Start it again with the program of these forms. A request that somebody sent before and sends again is refused, and it has no second effect. Backups still have the versions as they were.", plan.namespace),
            }));
            Ok(())
        })
    }

    pub fn migrate(&self, app: &Checked, path: &Path, leaked: bool) -> Result<()> {
        let (new, role) = contract(app)?;
        if path.is_symlink() || !path.is_file() {
            return Err(invalid("--from requires the previous regular aiv.toml."));
        }
        let m = {
            // A service with roles starts in the module of its record, and its file does not say so.
            let roles = app.gate.is_some() || app.rows.is_some();
            aiv_transition::manifest(&alone(fs::read_to_string(path)?, roles.then_some(&*app.entry)))?
        };
        let Some(Storage::Transaction(prior, login, _)) = storage(
            &app.mode,
            m.encryption,
            m.postgres,
            !app.shards().is_empty(),
        )?
        else {
            return Err(invalid("Missing previous encryption contract."));
        };
        if login != role || m.entry != app.entry {
            return Err(invalid(
                "Keep the entry and service role unchanged while the key changes.",
            ));
        }
        if new.key_env == prior.key_env {
            return Err(invalid(format!(
                "Both files name the variable {}, and this command needs both keys. Name another variable for the new key.",
                new.key_env
            )));
        }
        selected_primary(app)?;
        let shape = runtime::contract_shape(app);
        self.plan(app, &shape, "")?;
        let temp = tempfile::tempdir()?;
        let program = runtime::compile(app, temp.path())?;
        let mut db = connect(true, role)?;
        let what = if leaked { "renew" } else { "wrap" };
        let out = host(app, &program, new, &["--migrate", &self.postgres, &prior.key_env, what])?;
        let refused = |why: String| Err(Diagnostic::project("P405", format!("Nothing was changed. {why}")));
        let told: Value = serde_json::from_slice(&out).unwrap_or_default();
        match told["refused"].as_str() {
            Some("storage_format") => {
                let why = told["more"].as_str().unwrap_or("Unsupported storage format. Run audit --format-only.");
                return Err(Diagnostic::project("P404", format!("Nothing was changed. {why}")));
            }
            Some("same_root") => {
                return refused(format!(
                    "The key in {} already opens the namespace {}. Either this change is done, or both variables have the same key.",
                    new.key_env, self.postgres
                ));
            }
            Some("other_root") => return refused(other_root(&prior.key_env, &self.postgres)),
            Some("no_root") => {
                return refused(format!(
                    "Supply both keys, each as 64 hexadecimal digits: the old one in {} and the new one in {}.",
                    prior.key_env, new.key_env
                ));
            }
            Some(_) => return refused("The keys of the namespace do not open for this program. Run audit, which says why.".into()),
            None => {}
        }
        readable(&out, "P405", "Nothing was changed. These rows do not open with the old key:")?;
        let rows = count(&out)?;
        // Look at it as the next start of the service will.
        let confirmed = self.keys(app, &program, &shape, &mut db, &[], mode(app));
        let issues = confirmed.and_then(|own| {
            db_policy::audit(&mut db, &self.plan(app, &shape, &own.proof)?).map_err(invalid)
        });
        let issues = issues.map_err(|_| {
            Diagnostic::project("P406", "Commit confirmed. Post-migration catalog verification failed. Run audit before serving.")
        })?;
        if !issues.is_empty() {
            return Err(Diagnostic::project("P406","Commit confirmed. Catalog drift detected. Run audit before serving."));
        }
        let mut report = json!({
            "ok": true, "namespace": self.postgres, "cipher": new.cipher,
            "key_id": new.key_id, "rows": rows,
        });
        // Say which of the two changes it was, and for whom it is enough.
        report["note"] = json!(if leaked {
            "Every record has new keys, and so do the people and their roles. A service that still runs has the old ones and refuses every request, so start it again with the new key. Whatever somebody copied before stays readable for them. No older key opens the records of today, so keep a copy of the new one: without it they are lost. A role or a token that they made is still there, so replace the tokens and look at the roles."
        } else {
            "The new key opens the namespace from now on. No record was touched, and a service that runs goes on. Give it the new key at its next start. This is enough when somebody who knew the old key leaves. It is not if one hand may have the old key and the row of the table keys from before, which is in every copy of the database: these two open the records of today as well. Then run the command again with another new key and --leaked. If you lose the new key, the same two are your way back."
        });
        match told["waited"].as_u64() {
            Some(waited) => report["requests_waited_ms"] = json!(waited),
            None if leaked => {
                report["left"] = json!(format!(
                    "The file of the table keys still has the rows from before, because somebody reads the database for longer, such as a backup. When it has ended, run this with the deployment login: VACUUM (FULL) aiv_tx_{}.keys", self.postgres
                ));
            }
            None => {}
        }
        show::json(&node_report(app, report)?);
        Ok(())
    }
}

/// A previous aiv.toml without the settings that mean something only beside a form. The
/// forms of its time are not in it, and a new key needs none of them.
fn alone(config: String, start: Option<&str>) -> String {
    let Ok(mut own) = config.parse::<toml::Table>() else {
        return config;
    };
    // A previous key may come from a release that served pages. Only this
    // old key descriptor ignores that setting. The live manifest rejects it.
    own.remove("ui");
    if let Some(start) = start {
        own.insert("entry".into(), start.into());
    }
    if let Some(postgres) = own.get_mut("postgres").and_then(|own| own.as_table_mut()) {
        postgres.remove("shards");
        postgres.remove("rebalance");
    }
    toml::to_string(&own).unwrap_or(config)
}

#[cfg(test)]
mod tests {
    use super::{alone, audit_samples, db_policy::GrantState};
    use std::cell::{Cell, RefCell};

    #[test]
    fn a_previous_file_is_read_without_the_forms_of_its_time() {
        let own = "entry = 'board'\n[modules.board]\nexports = ['main']\n[encryption]\ncipher = 'aes-256-gcm'\nkey_id = 'v1'\nkey_env = 'AIV_KEY'\n[postgres]\nrole = 'aiv_board'\n";
        let shards = format!("{own}shards = ['east', 'west']\nrebalance = true\n[ui]\ncompatibility = 'modern'\n");
        assert!(aiv_transition::manifest(&shards).is_err());
        let read = |text: &str| aiv_transition::manifest(&alone(text.into(), None)).unwrap();
        for text in [own, &shards] {
            let old = read(text);
            assert_eq!((old.entry.as_str(), old.encryption.is_some()), ("board", true));
            assert_eq!(old.postgres.unwrap().role, "aiv_board");
        }
        // The file of a service with roles has no entry.
        let bare = own.replacen("entry = 'board'\n", "", 1);
        assert!(aiv_transition::manifest(&alone(bare.clone(), None)).is_err());
        assert_eq!(aiv_transition::manifest(&alone(bare, Some("board"))).unwrap().entry, "board");
        // What is no TOML keeps its own refusal.
        assert_eq!(alone("entry = ".into(), None), "entry = ");
    }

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
