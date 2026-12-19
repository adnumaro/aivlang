//! Compile an explicit ownership list and optional stable identity for a refresh.
use super::{Storage, identifier};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Refresh {
    source: String,
    stable: Option<String>,
    cursor: Option<String>,
}

pub(super) fn compile(source: &str, model: &Storage) -> Result<String, String> {
    let contract: Refresh = toml::from_str(source).map_err(|e| e.to_string())?;
    let mut owned = BTreeSet::new();
    for name in contract.source.split_whitespace() {
        if !model.columns.contains_key(name) || !owned.insert(name) {
            return Err(format!("Unknown or repeated source table {name}."));
        }
    }
    if owned.is_empty() {
        return Err("Declare at least one source table.".into());
    }
    for ((child, column), (parent, _)) in &model.references {
        if owned.contains(parent.as_str()) && (!owned.contains(child.as_str()) || parent == child) {
            return Err(format!(
                "Source table {parent} must have separate source-owned children. Check {child}.{column}."
            ));
        }
    }

    let mut remap = BTreeSet::new();
    let identity = match (contract.stable, contract.cursor) {
        (None, None) => None,
        (Some(stable), Some(cursor)) => {
            if !identifier(&cursor)
                || cursor.starts_with("sqlite_")
                || model.columns.contains_key(&cursor)
            {
                return Err("Use a separate, valid table name for the high-water cursor.".into());
            }
            let (table, field) = stable
                .split_once('.')
                .ok_or("Use stable = \"table.column\".")?;
            let role = (table.to_string(), field.to_string());
            if !owned.contains(table)
                || !model.unique.contains(&role)
                || model.columns[table][field].ends_with('?')
                || field == model.primary[table]
            {
                return Err(format!(
                    "{stable} must be a required unique source column distinct from the primary key."
                ));
            }
            let key = &model.primary[table];
            let pk = (table.to_string(), key.clone());
            if model.columns[table][key] != "Int" || model.references.contains_key(&pk) {
                return Err(format!(
                    "{table}.{key} must be an independent Int primary key."
                ));
            }
            remap.insert(pk);
            Some(json!({
                "cursor": cursor,
                "read": format!("SELECT \"{key}\",\"{field}\" FROM main.\"{table}\" ORDER BY \"{key}\"")
            }))
        }
        _ => return Err("Declare stable and cursor together.".into()),
    };

    let mut steps = Vec::new();
    for name in &model.order {
        if !owned.contains(name.as_str()) {
            continue;
        }
        let mut positions = Vec::new();
        let mut columns = Vec::new();
        for field in model.columns[name].keys() {
            let column = (name.clone(), field.clone());
            if remap.contains(&column)
                || model
                    .references
                    .get(&column)
                    .is_some_and(|target| remap.contains(target))
            {
                positions.push(columns.len());
                remap.insert(column);
            }
            columns.push(format!("\"{field}\""));
        }
        let params = vec!["?"; columns.len()].join(",");
        let columns = columns.join(",");
        let key = &model.primary[name];
        steps.push(json!({
            "table": name, "positions": positions,
            "clear": format!("DELETE FROM main.\"{name}\""),
            "read": format!("SELECT {columns} FROM main.\"{name}\" ORDER BY \"{key}\""),
            "write": format!("INSERT INTO main.\"{name}\" ({columns}) VALUES ({params})"),
        }));
    }
    let spec = json!({"tables": model.order, "steps": steps, "identity": identity});
    let literal = serde_json::to_string(&spec.to_string()).unwrap();
    Ok(format!(
        "# Generated from infra/refresh.toml\nimport json\nfrom pathlib import Path\nfrom aiv_refresh import Refresh\n\nreplace = Refresh(json.loads({literal}), Path(__file__).with_name('schema.sql')).replace\n"
    ))
}
