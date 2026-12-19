//! Bind a read-only JSON worker to a finite set of typed host projections.
use super::identifier;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Http {
    mount: String,
    database: String,
    #[serde(default)]
    aliases: BTreeMap<String, String>,
    #[serde(default)]
    absent: Vec<String>,
    #[serde(default)]
    stateless: Vec<String>,
    #[serde(default)]
    plans: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    public: BTreeMap<String, Endpoint>,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    view: String,
    limit: u16,
}

fn path(s: &str) -> bool {
    s.strip_prefix('/')
        .is_some_and(|p| p.split('/').all(identifier))
}

pub(super) fn compile(
    source: &str,
    entry: &str,
    views: Option<&String>,
) -> Result<(String, bool), String> {
    let mut contract: Http = toml::from_str(source).map_err(|e| e.to_string())?;
    if !path(&contract.mount)
        || !contract
            .database
            .strip_suffix(".sqlite")
            .is_some_and(identifier)
    {
        return Err("Use a literal /path and a local name.sqlite database.".into());
    }
    let mut aliases = BTreeMap::new();
    for (pattern, to) in &contract.aliases {
        let (from, suffix) = pattern
            .split_once("/*.")
            .ok_or("Expected /path/*.suffix for digest aliases.")?;
        if !identifier(suffix)
            || !path(from)
            || !path(to)
            || !to.starts_with(&(contract.mount.clone() + "/"))
            || from == contract.mount
            || from.starts_with(&(contract.mount.clone() + "/"))
            || aliases.insert(from, (suffix, to)).is_some()
        {
            return Err(format!("Invalid external alias {from} -> {to}."));
        }
    }
    let mut plans = BTreeMap::new();
    let standalone = !contract.public.is_empty();
    if standalone {
        if !contract.plans.is_empty()
            || !contract.stateless.is_empty()
            || !contract.absent.is_empty()
        {
            return Err("Choose public views or custom adapters for a listener.".into());
        }
        let reads: toml::Table = toml::from_str(views.ok_or("Public views require reads.toml.")?)
            .map_err(|e| e.to_string())?;
        let declared = reads
            .get("read")
            .and_then(toml::Value::as_table)
            .ok_or("Declare a read view.")?;
        let mut actions = BTreeMap::from([("missing".into(), String::new())]);
        for (name, endpoint) in &contract.public {
            if !identifier(name)
                || name == "missing"
                || !declared.contains_key(&endpoint.view)
                || !(1..=1000).contains(&endpoint.limit)
            {
                return Err(format!(
                    "Expected a public action, declared view and limit 1..1000 for {name}."
                ));
            }
            actions.insert(name.clone(), String::new());
        }
        contract.plans.insert("public".into(), actions);
        contract.stateless.push("missing".into());
        contract.absent.push("missing".into());
    }
    if contract.plans.is_empty() {
        return Err("Declare at least one named adapter.".into());
    }
    for (adapter, actions) in contract.plans {
        if !identifier(&adapter) || actions.is_empty() {
            return Err(format!("Invalid or empty adapter {adapter}."));
        }
        for (action, spec) in actions {
            if !action.split('.').all(identifier) || plans.contains_key(&action) {
                return Err(format!("Invalid or ambiguous read action {action}."));
            }
            let mut fields = BTreeMap::new();
            for pair in spec.split_ascii_whitespace() {
                let (name, ty) = pair
                    .split_once(':')
                    .ok_or_else(|| format!("{action} expects name:Type."))?;
                if !identifier(name)
                    || name == "action"
                    || !matches!(
                        ty,
                        "String"
                            | "Int"
                            | "Bool"
                            | "Natural"
                            | "Positive"
                            | "Status"
                            | "Strings"
                            | "Pairs"
                            | "Digest"
                            | "Relative"
                    )
                    || fields.insert(name.to_string(), ty.to_string()).is_some()
                {
                    return Err(format!("Invalid or repeated {action} field {pair}."));
                }
            }
            plans.insert(action, (adapter.clone(), fields));
        }
    }
    for list in [&contract.stateless, &contract.absent] {
        let mut unique = std::collections::BTreeSet::new();
        for action in list {
            if !plans.contains_key(action) || !unique.insert(action) {
                return Err(format!("Unknown or repeated action {action}."));
            }
        }
    }
    for action in &contract.absent {
        let fields = &plans[action].1;
        if !fields.is_empty() && fields.get("status").map(String::as_str) != Some("Status") {
            return Err(format!(
                "Absent action {action} must be empty or include status:Status."
            ));
        }
    }
    let plan = serde_json::json!({"mount":contract.mount, "aliases":aliases,
        "stateless":contract.stateless, "absent":contract.absent, "public":contract.public,
        "database":contract.database, "worker":entry.replace('/',"_")+".escript", "plans":plans});
    // All values are checked names, literal paths, or schema types.
    Ok((
        format!(
            "# Generated by Aiv. Edit infra/http.toml.\nfrom aiv_http import Listener\n\n_contract = {plan}\n\ndef bind(root, adapters, *, assets=None, base):\n    return Listener(_contract, root, adapters, assets=assets, base=base).server()\n"
        ),
        standalone,
    ))
}
