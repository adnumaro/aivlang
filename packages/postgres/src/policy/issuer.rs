//! Deployment alone selects the mode, before either grants or history exist.
//! The issuer has no privileges in the ledger schema. Its only view exposes
//! whether first enrollment is still possible.
use super::{Plan, checked_schema, failure};
use postgres::Transaction;

const PREFIX: &str = "aiv/issuer/1/";

// Take the same fence as the service before locking the contract. This
// also orders a first issue against a simultaneous operator disable.
pub(super) fn fence(tx: &mut Transaction<'_>, ns: &str) -> Result<(), String> {
    tx.query(
        "SELECT pg_advisory_xact_lock_shared(1095325210, hashtext($1))
         FROM pg_namespace WHERE nspname=$2",
        &[&ns, &format!("aiv_issuer_{ns}")],
    )
    .map_err(failure)?;
    Ok(())
}

pub(super) fn require(
    tx: &mut Transaction<'_>,
    schema: &str,
    proposed: Option<&str>,
) -> Result<(), String> {
    let registry = schema.replacen("aiv_tx_", "aiv_issuer_", 1);
    let row = tx
        .query_one(
            "SELECT obj_description(l.oid,'pg_namespace'), i.oid IS NOT NULL,
                    i.nspowner=l.nspowner
             FROM pg_namespace l LEFT JOIN pg_namespace i ON i.nspname=$2
             WHERE l.nspname=$1",
            &[&schema, &registry],
        )
        .map_err(failure)?;
    let registration: Option<String> = row.get(0);
    let present: bool = row.get(1);
    if registration.as_deref().and_then(|s| s.strip_prefix(PREFIX)) != proposed
        || present != proposed.is_some()
        || present && !row.get::<_, bool>(2)
    {
        return Err("The directory does not match the namespace authority.".into());
    }
    Ok(())
}

pub(super) fn install(tx: &mut Transaction<'_>, plan: &Plan<'_>, role: &str) -> Result<(), String> {
    let ledger = checked_schema(plan.namespace, role)?;
    let schema = format!("aiv_issuer_{}", plan.namespace);
    // Two simultaneous namespace creations must not allocate independent
    // subject registries to the same issuer in this database.
    tx.query_one(
        "SELECT pg_advisory_xact_lock(1095325211, hashtext($1))",
        &[&role],
    )
    .map_err(failure)?;
    if !plan.guarded || plan.read_only || role == plan.role || tx.query_opt(
        "SELECT 1 FROM pg_roles r WHERE rolname=$1 AND rolcanlogin AND rolname<>current_user
         AND current_setting('server_version_num')::integer >= 190000
         AND NOT (rolsuper OR rolcreaterole OR rolcreatedb OR rolreplication OR rolbypassrls)
         AND NOT EXISTS (SELECT FROM pg_namespace n
             WHERE (starts_with(n.nspname,'aiv_issuer_') AND has_schema_privilege(r.oid,n.oid,'USAGE'))
                OR obj_description(n.oid,'pg_namespace')='aiv/issuer/1/'||r.rolname)
         AND NOT EXISTS (SELECT FROM pg_auth_members WHERE r.oid IN (member, roleid))
         AND NOT has_database_privilege(r.oid,current_database(),'CREATE')",
        &[&role],
    ).map_err(failure)?.is_none() {
        return Err("Use a separate restricted issuer login on PostgreSQL 19.".into());
    }
    tx.batch_execute(&format!(
        r#"COMMENT ON SCHEMA {ledger} IS '{PREFIX}{role}';
           CREATE SCHEMA {schema};
           REVOKE ALL ON SCHEMA {schema} FROM PUBLIC;
           CREATE VIEW {schema}.fresh AS
             SELECT grant_epoch=0 AND grant_digest='' AND NOT EXISTS (SELECT FROM ONLY {ledger}.ledger)
             AS eligible FROM ONLY {ledger}.contract WHERE singleton;
           CREATE TABLE {schema}.authority (
             singleton boolean PRIMARY KEY CHECK (singleton),
             issuer text COLLATE "C" NOT NULL,
             serial bigint NOT NULL CHECK (serial >= 0),
             digest text COLLATE "C" NOT NULL CHECK (digest = '' OR digest ~ '^[0-9a-f]{{64}}$')
           );
           INSERT INTO {schema}.authority VALUES (true, '{role}', 0, '');
           CREATE TABLE {schema}.subjects (
             fingerprint text COLLATE "C" PRIMARY KEY,
             binding text COLLATE "C" NOT NULL UNIQUE
           );
           CREATE TABLE {schema}.credentials (
             fingerprint text COLLATE "C" PRIMARY KEY,
             binding text COLLATE "C" NOT NULL REFERENCES {schema}.subjects(fingerprint)
           );
           CREATE TABLE {schema}.retired (
             kind text COLLATE "C" NOT NULL,
             fingerprint text COLLATE "C" NOT NULL,
             PRIMARY KEY (kind,fingerprint)
           );
           REVOKE ALL ON ALL TABLES IN SCHEMA {schema} FROM PUBLIC;
           GRANT USAGE ON SCHEMA {schema} TO "{role}";
           GRANT SELECT ON ALL TABLES IN SCHEMA {schema} TO "{role}";
           GRANT UPDATE (serial,digest) ON {schema}.authority TO "{role}";
           GRANT INSERT ON {schema}.subjects, {schema}.credentials, {schema}.retired TO "{role}""#
    )).map_err(failure)
}
