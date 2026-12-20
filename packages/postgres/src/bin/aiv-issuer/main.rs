// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Separate operator process for single-primary publication. Never receives
//! a service password, bearer, encryption key, application command or vote.
#[cfg(unix)]
mod peer;
#[cfg(unix)]
mod registry;
#[cfg(unix)]
mod socket;

#[cfg(unix)]
fn connect(ns: &str) -> Result<postgres::Client, ()> {
    let url = std::env::var("AIV_ISSUER_DATABASE_URL").map_err(|_| ())?;
    let ca = std::env::var_os("AIV_PG_CA_FILE");
    let (mut config, tls) =
        aiv_postgres::endpoint::parse(&url, "", true, ca.as_deref().map(std::path::Path::new))
            .ok_or(())?;
    config.connect_timeout(std::time::Duration::from_secs(2));
    let mut db = match tls {
        Some(tls) => config.connect(tls),
        None => config.connect(postgres::NoTls),
    }
    .map_err(|_| ())?;
    // The issuer can only update its private registry. Never use the ledger
    // owner, an administrator or a replica to issue approvals.
    db.batch_execute(
        "SET search_path = pg_catalog, pg_temp;
         SET default_transaction_isolation = 'read committed';
         SET statement_timeout = '5s'",
    )
    .map_err(|_| ())?;
    db.query_one(
        "SELECT 1 FROM pg_namespace n JOIN pg_roles r ON r.rolname=CURRENT_USER
         JOIN pg_namespace ledger ON ledger.nspname=$2 AND ledger.nspowner=n.nspowner
         WHERE n.nspname=$1 AND CURRENT_USER=SESSION_USER
           AND obj_description(ledger.oid,'pg_namespace')='aiv/issuer/1/'||r.rolname
           AND NOT EXISTS (SELECT FROM pg_namespace other WHERE other.oid<>n.oid
               AND starts_with(other.nspname,'aiv_issuer_')
               AND has_schema_privilege(r.oid,other.oid,'USAGE'))
           AND NOT pg_is_in_recovery() AND current_setting('server_version_num')::integer >= 190000
           AND NOT (r.rolsuper OR r.rolcreaterole OR r.rolcreatedb OR r.rolreplication OR r.rolbypassrls)
           AND NOT EXISTS (SELECT FROM pg_auth_members WHERE r.oid IN (member,roleid))
           AND NOT has_schema_privilege(r.oid,ledger.oid,'USAGE,CREATE')
           AND NOT has_database_privilege(r.oid,current_database(),'CREATE')
           AND has_schema_privilege(r.oid,n.oid,'USAGE') AND NOT has_schema_privilege(r.oid,n.oid,'CREATE')
           AND NOT EXISTS (SELECT FROM aclexplode(n.nspacl) WHERE grantee NOT IN (n.nspowner,r.oid))",
        &[&format!("aiv_issuer_{ns}"), &format!("aiv_tx_{ns}")],
    ).map_err(|_| ())?;
    Ok(db)
}

#[cfg(unix)]
fn run() -> Result<(), ()> {
    use std::io::Read;
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [action, ns, rest @ ..] = args.as_slice() else {
        return Err(());
    };
    if ns.len() > 41
        || !ns.starts_with(|c: char| c.is_ascii_lowercase())
        || !ns
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    {
        return Err(());
    }
    let mut db = connect(ns)?;
    let serial = match (action.as_str(), rest) {
        ("issue", []) => {
            let mut input = Vec::new();
            std::io::stdin()
                .take(1_048_577)
                .read_to_end(&mut input)
                .map_err(|_| ())?;
            registry::issue(&mut db, ns, &input)?
        }
        ("revoke", [serial]) => registry::revoke(&mut db, ns, serial.parse().map_err(|_| ())?)?,
        ("serve", [path]) => {
            drop(db);
            return socket::serve(ns, std::path::Path::new(path));
        }
        _ => return Err(()),
    };
    println!("{serial}");
    Ok(())
}

fn main() {
    std::panic::set_hook(Box::new(|_| eprintln!("Issuer stopped.")));
    #[cfg(unix)]
    if run().is_ok() {
        return;
    }
    eprintln!("Issuer operation unconfirmed. Check the private authority, directory and serial.");
    std::process::exit(1)
}
