//! Operational placement belongs to the deployment. The Aiv program and
//! public API have no selector for a database. Only the local codec derives
//! the confirmation for each member of the canonical roster.
use super::*;
use std::collections::BTreeSet;

struct Member {
    name: String,
    url: String,
    proof: String,
}

pub(super) struct Group {
    roster: String,
    nodes: Vec<Member>,
}

fn configuration() -> Diagnostic {
    Diagnostic::project(
        "P402",
        "For independent documents choose one URL or a JSON array of 2–16 distinct [name, loopback URL] pairs. Use AIV_ADMIN_DATABASE_SHARDS for administration and AIV_DATABASE_SHARDS for service access.",
    )
}

fn parse(text: &str) -> Result<Vec<(String, String)>> {
    if text.len() > 65536 {
        return Err(configuration());
    }
    let mut entries: Vec<(String, String)> =
        serde_json::from_str(text).map_err(|_| configuration())?;
    let mut names = BTreeSet::new();
    let mut endpoints = BTreeSet::new();
    if !(2..=16).contains(&entries.len()) {
        return Err(configuration());
    }
    for (id, url) in &entries {
        let config = url
            .parse::<postgres::Config>()
            .map_err(|_| configuration())?;
        if !name(id)
            || !names.insert(id)
            || !endpoints.insert((
                config.get_ports().first().copied().unwrap_or(5432),
                config.get_dbname().ok_or_else(configuration)?.to_owned(),
            ))
        {
            return Err(configuration());
        }
    }
    entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

impl Group {
    pub(super) fn open(
        app: &Checked,
        admin: bool,
        program: &Path,
        ns: &str,
    ) -> Result<Option<Self>> {
        let variable = if admin {
            "AIV_ADMIN_DATABASE_SHARDS"
        } else {
            "AIV_DATABASE_SHARDS"
        };
        let Some(value) = std::env::var_os(variable) else {
            return Ok(None);
        };
        if !app.gate.as_ref().is_some_and(|gate| gate.documents)
            || std::env::var_os(url_name(admin)).is_some()
        {
            return Err(configuration());
        }
        let entries = parse(value.to_str().ok_or_else(configuration)?)?;
        let roster = entries
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let seal = contract(app)?.0;
        let mut nodes = Vec::new();
        for (name, url) in entries {
            let bytes = host_with(
                program,
                seal,
                &["--key-check", ns],
                None,
                Some((&roster, &name, &url)),
            )?;
            let proof = check_proof(&bytes)?.to_owned();
            nodes.push(Member { name, url, proof });
        }
        Ok(Some(Self { roster, nodes }))
    }

    pub(super) fn plans<'a>(&'a self, plan: &Plan<'a>) -> Vec<Plan<'a>> {
        self.nodes
            .iter()
            .map(|node| Plan {
                proof: &node.proof,
                ..*plan
            })
            .collect()
    }

    pub(super) fn connect(&self, plan: &Plan<'_>, admin: bool) -> Result<Vec<Client>> {
        self.nodes
            .iter()
            .map(|node| {
                let mut db = connect_url(admin, plan.role, &node.url)?;
                if admin {
                    // This session spans both grant passes and all per-node
                    // rekey workers. A second operator must never interleave
                    // a reverse rotation or activation between local commits.
                    let locked = db.query_one(
                        "SELECT pg_catalog.pg_try_advisory_lock(1095325205,pg_catalog.hashtext($1))",
                        &[&plan.namespace],
                    ).is_ok_and(|row| row.get::<_,bool>(0));
                    if !locked {
                        return Err(invalid("Could not lock the deployment. Check other shard operations and retry."));
                    }
                }
                Ok(db)
            })
            .collect()
    }

    pub(super) fn observe(
        &self,
        program: &Path,
        seal: &Seal,
        plan: &Plan<'_>,
        deep: bool,
        active: bool,
    ) -> Result<Observation> {
        let plans = self.plans(plan);
        let mut dbs = self.connect(plan, false)?;
        let mut catalog = || -> Result<db_policy::GrantState> {
            let mut first = None;
            for (client, binding) in dbs.iter_mut().zip(&plans) {
                let audit = db_policy::audit_state(client, binding)
                    .map_err(|e| Diagnostic::project("P404", e))?;
                reject(audit.issues)?;
                let grants = audit.grants.ok_or_else(unconfirmed_directory)?;
                if first.as_ref().is_some_and(|state| state != &grants) {
                    return Err(unconfirmed_directory());
                }
                first = Some(grants);
            }
            first.ok_or_else(unconfirmed_directory)
        };
        let grants = catalog()?;
        let verify = || -> Result<()> {
            if active && !grants.matches(&directory_fingerprint(program, seal, plan.namespace)?) {
                return Err(unconfirmed_directory());
            }
            Ok(())
        };
        verify()?;
        let mut counts = Vec::new();
        for node in &self.nodes {
            counts.push(if deep {
                Some(count(&host_with(
                    program,
                    seal,
                    &["--verify", plan.namespace],
                    None,
                    Some((&self.roster, &node.name, &node.url)),
                )?)?)
            } else {
                None
            });
        }
        if deep {
            verify()?;
        }
        if catalog()? != grants {
            return Err(unconfirmed_directory());
        }
        Ok(Observation {
            history_rows: deep.then(|| counts.iter().flatten().sum()),
            grants: Some((grants.epoch, grants.enabled())),
            shards: counts,
        })
    }

    pub(super) fn rotate(
        &self,
        program: &Path,
        new: &Seal,
        old: &Seal,
        plan: &Plan<'_>,
    ) -> Result<()> {
        let mut dbs = self.connect(plan, true)?;
        // Check the whole deployment before rotating any shard. A retry may
        // encounter an already-converted prefix. No active node is eligible.
        let mut epoch = None;
        for ((node, db), binding) in self.nodes.iter().zip(&mut dbs).zip(self.plans(plan)) {
            let mut audit = db_policy::audit_state(db, &binding).map_err(invalid)?;
            if !audit.issues.is_empty() {
                let bytes = host_with(
                    program,
                    new,
                    &[
                        "--prior-check",
                        plan.namespace,
                        &old.cipher,
                        &old.key_id,
                        &old.key_env,
                    ],
                    None,
                    Some((&self.roster, &node.name, &node.url)),
                )?;
                let prior = Plan {
                    cipher: &old.cipher,
                    key_id: &old.key_id,
                    proof: check_proof(&bytes)?,
                    ..binding
                };
                audit = db_policy::audit_state(db, &prior).map_err(invalid)?;
                reject(audit.issues)?;
            }
            let state = audit.grants.ok_or_else(unconfirmed_directory)?;
            if state.enabled() || epoch.is_some_and(|e| e != state.epoch) {
                return Err(invalid(
                    "Disable grants across all shards before rotating keys.",
                ));
            }
            epoch = Some(state.epoch);
        }
        let mut rows = 0;
        for node in &self.nodes {
            rows += count(&host_with(
                program,
                new,
                &[
                    "--migrate",
                    plan.namespace,
                    &old.cipher,
                    &old.key_id,
                    &old.key_env,
                ],
                None,
                Some((&self.roster, &node.name, &node.url)),
            )?)?;
        }
        for (db, binding) in dbs.iter_mut().zip(self.plans(plan)) {
            let audit = db_policy::audit_state(db, &binding).map_err(invalid)?;
            reject(audit.issues)?;
            if !audit
                .grants
                .is_some_and(|state| !state.enabled() && Some(state.epoch) == epoch)
            {
                return Err(unconfirmed_directory());
            }
        }
        println!(
            "{}",
            json!({"ok":true,"namespace":plan.namespace,"cipher":new.cipher,
            "key_id":new.key_id,"rows":rows,"shards":self.nodes.len()})
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shard_names_are_canonical_and_endpoints_are_distinct() {
        let a = "postgresql://test@localhost/a";
        let b = "postgresql://test@127.0.0.1:5433/a";
        let alias = "postgresql://other@127.0.0.1:5432/a";
        let sorted = parse(&json!([["west", b], ["east", a]]).to_string()).unwrap();
        assert_eq!(sorted[0].0, "east");
        for bad in [
            json!([]),
            json!([["west", a]]),
            json!([["bad,name", a], ["east", b]]),
            json!([["x", a], ["x", b]]),
            json!([["x", a], ["y", alias]]),
            json!([["x", a, "other"], ["y", b]]),
            json!({"x":a,"y":b}),
        ] {
            assert!(parse(&bad.to_string()).is_err());
        }
    }
}
