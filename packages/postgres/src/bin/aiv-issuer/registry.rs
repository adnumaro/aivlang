//! Canonical issuer state. Bindings survive revocation and key rotation.
//! Only the directory commitment and fingerprints cross the SQL boundary.
use postgres::{Client, IsolationLevel};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

type Object = Map<String, Value>;

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn hash(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Directory<'a> {
    issuer: &'a str,
    serial: i64,
    subjects: &'a Object,
    tokens: &'a Object,
}

fn validate<'a>(root: &'a Value, ns: &str, data: &[u8]) -> Result<Directory<'a>, ()> {
    let issuer = root["issuer"].as_object().ok_or(())?;
    let id = root["issuer"]["id"].as_str().ok_or(())?;
    let serial = root["issuer"]["serial"].as_i64().ok_or(())?;
    if root.as_object().ok_or(())?.len() != 5
        || root["namespace"].as_str() != Some(ns)
        || !hex(root["policy"].as_str().ok_or(())?)
        || issuer.len() != 3
        || !identifier(id)
        || serial < 1
    {
        return Err(());
    }

    let subjects = root["issuer"]["subjects"].as_object().ok_or(())?;
    let tokens = root["tokens"].as_object().ok_or(())?;
    let records = root["records"].as_object().ok_or(())?;
    let mut people = BTreeSet::new();
    for (subject, person) in subjects {
        let person = person.as_str().ok_or(())?;
        if !identifier(subject) || !identifier(person) || !people.insert(person) {
            return Err(());
        }
    }
    let known = |value: &Value| value.as_str().is_some_and(|s| subjects.contains_key(s));
    for (token, actor) in tokens {
        if !hex(token) || !known(actor) {
            return Err(());
        }
    }
    let mut members = 5 + issuer.len() + subjects.len() + tokens.len() + records.len();
    for (key, grant) in records {
        if !identifier(key)
            || grant.as_object().ok_or(())?.len() != 5
            || !known(&grant["owner"])
            || grant["revision"].as_i64().ok_or(())? < 0
        {
            return Err(());
        }
        for field in ["members", "editors", "approvals"] {
            if !grant[field].as_array().ok_or(())?.iter().all(known) {
                return Err(());
            }
        }
        members += 5;
    }
    // Every string in this grammar excludes ':'. Each object member needs
    // one literal separator, including duplicate or escaped keys folded by Value.
    if data.iter().filter(|&&b| b == b':').count() != members {
        return Err(());
    }
    Ok(Directory {
        issuer: id,
        serial,
        subjects,
        tokens,
    })
}

// Grants are append-only for the issuer login. An omitted binding gets
// a permanent tombstone. Even reissuing the same mapping cannot revive it.
fn bind(
    tx: &mut postgres::Transaction<'_>,
    schema: &str,
    kind: &str,
    entries: &Object,
) -> Result<(), ()> {
    let mut names = Vec::with_capacity(entries.len());
    let mut bindings = Vec::with_capacity(entries.len());
    for (name, value) in entries {
        names.push(hash(name.as_bytes()));
        bindings.push(hash(value.as_str().ok_or(())?.as_bytes()));
    }
    tx.execute(
        &format!(
            "INSERT INTO {schema}.retired
            SELECT $2::text, fingerprint FROM ONLY {schema}.{kind}
            WHERE fingerprint NOT IN (SELECT unnest($1::text[]))
            ON CONFLICT DO NOTHING"
        ),
        &[&names, &kind],
    )
    .map_err(|_| ())?;
    tx.execute(
        &format!(
            "INSERT INTO {schema}.{kind} SELECT unnest($1::text[]), unnest($2::text[])
                  ON CONFLICT (fingerprint) DO NOTHING"
        ),
        &[&names, &bindings],
    )
    .map_err(|_| ())?;
    let matched: i64 = tx.query_one(
        &format!("SELECT count(*) FROM unnest($1::text[], $2::text[]) AS requested(fingerprint,binding)
                 JOIN {schema}.{kind} USING (fingerprint,binding)
                 WHERE NOT EXISTS (SELECT FROM {schema}.retired r
                     WHERE r.kind=$3 AND r.fingerprint=requested.fingerprint)"),
        &[&names,&bindings,&kind],
    ).map_err(|_| ())?.get(0);
    if matched != entries.len() as i64 {
        return Err(());
    }
    Ok(())
}

fn change(
    db: &mut Client,
    ns: &str,
    expected: i64,
    issue: Option<(Directory<'_>, String)>,
) -> Result<i64, ()> {
    let next = expected.checked_add(1).ok_or(())?;
    if expected < 0
        || ns.len() > 41
        || !ns.starts_with(|c: char| c.is_ascii_lowercase())
        || !ns
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(());
    }
    let schema = format!("aiv_issuer_{ns}");
    let mut tx = db
        .build_transaction()
        .isolation_level(IsolationLevel::ReadCommitted)
        .start()
        .map_err(|_| ())?;
    tx.batch_execute(
        "SET LOCAL search_path = pg_catalog, pg_temp;
         SET LOCAL synchronous_commit = on;
         SET LOCAL lock_timeout = '4s'",
    )
    .map_err(|_| ())?;
    // The serving transaction holds the shared counterpart through commit.
    // Read state in a new snapshot only after the exclusive lock is ours.
    tx.query_one(
        "SELECT pg_catalog.pg_advisory_xact_lock(1095325210, pg_catalog.hashtext($1))",
        &[&ns],
    )
    .map_err(|_| ())?;
    let login: String = tx
        .query_one("SELECT CURRENT_USER::text", &[])
        .map_err(|_| ())?
        .get(0);
    if expected == 0 {
        let fresh: bool = tx
            .query_one(&format!("SELECT eligible FROM {schema}.fresh"), &[])
            .map_err(|_| ())?
            .get(0);
        if !fresh {
            return Err(());
        }
    }
    let digest = issue.as_ref().map_or("", |(_, digest)| digest.as_str());
    let changed = tx
        .execute(
            &format!(
                "UPDATE ONLY {schema}.authority SET serial=serial+1, digest=$1
                 WHERE singleton AND issuer=CURRENT_USER::text AND serial=$2"
            ),
            &[&digest, &expected],
        )
        .map_err(|_| ())?;
    if changed != 1 {
        return Err(());
    }
    if let Some((directory, _)) = issue {
        if directory.issuer != login {
            return Err(());
        }
        bind(&mut tx, &schema, "subjects", directory.subjects)?;
        bind(&mut tx, &schema, "credentials", directory.tokens)?;
    }
    tx.commit().map_err(|_| ())?;
    Ok(next)
}

pub(super) fn issue(db: &mut postgres::Client, ns: &str, data: &[u8]) -> Result<i64, ()> {
    if data.len() > 1_048_576 {
        return Err(());
    }
    let root: Value = serde_json::from_slice(data).map_err(|_| ())?;
    let directory = validate(&root, ns, data)?;
    change(db, ns, directory.serial - 1, Some((directory, hash(data))))
}

pub(super) fn revoke(db: &mut postgres::Client, ns: &str, expected: i64) -> Result<i64, ()> {
    if expected < 1 {
        return Err(());
    }
    change(db, ns, expected, None)
}
