//! Ordered JSON projections and parameterized inserts for checked storage maps.
use super::{Storage, identifier};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Map {
    table: Option<String>,
    fields: String,
    #[serde(default)]
    args: String,
    parent: Option<String>,
    position: Option<String>,
    #[serde(default)]
    set: BTreeMap<String, Value>,
}

impl Map {
    fn table<'a>(&'a self, name: &'a str) -> &'a str {
        self.table.as_deref().unwrap_or(name)
    }
}

type Maps = BTreeMap<String, Map>;

fn path(value: &str) -> bool {
    value.split('.').all(|segment| {
        segment.starts_with(|c: char| c.is_ascii_alphabetic())
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn check_map(name: &str, map: &Map, maps: &Maps, storage: &Storage) -> Result<Value, String> {
    let table = map.table(name);
    let columns = storage
        .columns
        .get(table)
        .ok_or_else(|| format!("unknown table {table}"))?;
    let key = &storage.primary[table];
    if !identifier(name) || !identifier(table) || map.fields.trim().is_empty() {
        return Err("expected a named map with one or more fields".into());
    }
    let mut bound = BTreeMap::new();
    let mut bind = |column: &str| {
        let kind = columns
            .get(column)
            .filter(|_| identifier(column))
            .ok_or_else(|| format!("unknown column {table}.{column}"))?;
        if bound.insert(column.to_owned(), kind).is_some() {
            return Err(format!("bind {table}.{column} only once"));
        }
        Ok(kind.as_str())
    };
    let args: Vec<_> = map.args.split_whitespace().collect();
    for column in &args {
        bind(column)?;
    }
    if let Some(column) = &map.parent {
        bind(column)?;
    }
    if let Some(column) = &map.position
        && (map.parent.is_none() || bind(column)? != "Int")
    {
        return Err(format!(
            "position {column} requires a child map and an Int column"
        ));
    }
    for (column, literal) in &map.set {
        let kind = bind(column)?;
        if !matches!((kind, literal), ("String", Value::String(_)))
            && !(kind == "Int" && literal.is_i64())
        {
            return Err(format!(
                "constant for {column} must match its String or Int column"
            ));
        }
    }

    let mut leaves = BTreeSet::new();
    let mut groups = BTreeMap::new();
    let mut fields = Vec::new();
    for token in map.fields.split_whitespace() {
        let (target, source) = token
            .split_once('@')
            .map_or((token, None), |(a, b)| (a, Some(b)));
        let (wire, column) = target
            .split_once('=')
            .map_or((target, None), |(a, b)| (a, Some(b)));
        let (wire, kind) = wire
            .split_once(':')
            .map_or((wire, None), |(a, b)| (a, Some(b)));
        let list = wire.ends_with("[]");
        let omit = wire.ends_with('?');
        let wire = wire
            .strip_suffix("[]")
            .or_else(|| wire.strip_suffix('?'))
            .unwrap_or(wire);
        let scalar = wire == "$";
        let clean = wire.replace("?.", ".");
        if scalar
            && (map.fields.split_whitespace().count() != 1 || list || omit || source.is_some())
            || !scalar && !path(&clean)
            || source.is_some_and(|p| !path(p))
        {
            return Err(format!("invalid field {token}"));
        }
        let mut group = String::new();
        let mut nullable_group = false;
        let mut parts = wire.split('.').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                break;
            }
            if !group.is_empty() {
                group.push('.');
            }
            let nullable = part.ends_with('?');
            nullable_group |= nullable;
            group.push_str(part.strip_suffix('?').unwrap_or(part));
            if leaves.contains(&group)
                || groups
                    .insert(group.clone(), nullable)
                    .is_some_and(|n| n != nullable)
            {
                return Err(format!("conflicting object path {group} in {token}"));
            }
        }
        if groups.contains_key(&clean) || !leaves.insert(clean.clone()) {
            return Err(format!("duplicate or conflicting path {clean}"));
        }
        let column = column.unwrap_or(&clean);
        let read = source.unwrap_or(if list { &clean } else { column });
        let mut field = json!({"path": wire, "read": read});
        if list {
            let child = maps
                .get(column)
                .ok_or_else(|| format!("unknown child map {column}"))?;
            let parent = child
                .parent
                .as_ref()
                .ok_or_else(|| format!("declare parent on {column}"))?;
            let child_table = child.table(column);
            if kind.is_some()
                || nullable_group
                || !child.args.trim().is_empty()
                || storage
                    .references
                    .get(&(child_table.into(), parent.clone()))
                    != Some(&(table.into(), key.clone()))
            {
                return Err(format!(
                    "{token} requires a child without args and a matching foreign key from {child_table}.{parent} to {table}.{key}"
                ));
            }
            field["child"] = json!(column);
        } else {
            let stored = bind(column)?;
            let base = stored.trim_end_matches('?');
            let ty = kind.unwrap_or(base);
            if !matches!(ty, "Int" | "String" | "Float" | "Bool")
                || !(ty == base || ty == "Bool" && base == "Int")
                || (omit || nullable_group)
                    && base == stored
                    && !(omit && ty == "Bool" && !nullable_group)
            {
                return Err(format!(
                    "field {token} is incompatible with {table}.{column} ({stored})"
                ));
            }
            field["column"] = json!(column);
            field["type"] = json!(ty);
            field["omit"] = json!(omit);
        }
        fields.push(field);
    }
    for (col, ty) in columns {
        if !bound.contains_key(col) && !(col == key && ty == "Int") && !ty.ends_with('?') {
            return Err(format!("map or bind required column {table}.{col}"));
        }
    }
    let names = bound
        .keys()
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let params = vec!["?"; bound.len()].join(", ");
    let sql = if bound.is_empty() {
        format!("INSERT INTO \"{table}\" DEFAULT VALUES")
    } else {
        format!("INSERT INTO \"{table}\" ({names}) VALUES ({params})")
    };
    Ok(
        json!({"fields": fields, "key": key, "columns": bound, "sql": sql, "args": args,
              "parent": map.parent, "position": map.position, "set": map.set}),
    )
}

pub(super) fn compile(source: &str, storage: &Storage) -> Result<String, String> {
    let maps: Maps = toml::from_str(source).map_err(|e| e.to_string())?;
    if maps.is_empty() {
        return Err("declare at least one map".into());
    }
    let mut plans = BTreeMap::new();
    for (name, map) in &maps {
        let plan = check_map(name, map, &maps, storage).map_err(|e| format!("{name}: {e}"))?;
        plans.insert(name.as_str(), plan);
    }
    // A child is entered through its owner. Reject cycles and unreachable children.
    let mut reached = BTreeSet::new();
    let mut pending: Vec<_> = maps
        .iter()
        .filter(|(_, m)| m.parent.is_none())
        .map(|(k, _)| k.as_str())
        .collect();
    while let Some(name) = pending.pop() {
        if !reached.insert(name) {
            return Err(format!("child map {name} has multiple owners or a cycle"));
        }
        for field in plans[name]["fields"].as_array().unwrap() {
            if let Some(child) = field["child"].as_str() {
                pending.push(child);
            }
        }
    }
    if let Some(name) = maps.keys().find(|k| !reached.contains(k.as_str())) {
        return Err(format!("child map {name} needs a reachable owner"));
    }
    let data = serde_json::to_string(&plans).unwrap();
    let literal = serde_json::to_string(&data).unwrap();
    Ok(format!(
        "# Generated from infra/maps.toml\nimport json\nfrom aiv_maps import Maps\n\n_maps = Maps(json.loads({literal}))\ninsert = _maps.insert\nproject = _maps.project\n"
    ))
}
