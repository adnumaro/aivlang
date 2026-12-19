//! Compile a closed, read-only SQLite projection vocabulary against the storage contract.
use super::{Storage, identifier};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeMap<String, String>;
type ResultOf<T> = Result<T, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    #[serde(default)]
    count: Names,
    #[serde(default)]
    read: BTreeMap<String, View>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    table: Option<String>,
    order: Option<String>,
    fields: String,
    #[serde(default)]
    filter: Names,
    #[serde(default)]
    object: Names,
    #[serde(default)]
    fallback: Names,
    #[serde(default)]
    one: Names,
    #[serde(default)]
    many: Names,
}

struct Plan<'a> {
    table: &'a str,
    order: &'a str,
    columns: BTreeSet<String>,
    computed: Vec<String>,
    shape: Value,
    filters: BTreeMap<String, Value>,
    links: BTreeMap<String, Link>,
}

struct Link {
    table: String,
    local: String,
    remote: String,
    order: String,
    one: bool,
    target: Option<String>,
    columns: BTreeSet<String>,
    shape: Value,
}

fn name(key: &str) -> ResultOf<()> {
    identifier(key)
        .then_some(())
        .ok_or_else(|| format!("expected an identifier, found {key:?}"))
}

fn column<'a>(storage: &'a Storage, table: &str, key: &str) -> ResultOf<&'a str> {
    if let Some((owner, draft)) = &storage.draft
        && owner == table
        && draft == key
    {
        return Err(format!(
            "{table}.{key} is a private draft. Use the published column or the editor state API."
        ));
    }
    storage
        .columns
        .get(table)
        .ok_or_else(|| format!("unknown table {table:?}"))?
        .get(key)
        .map(|s| s.trim_end_matches('?'))
        .ok_or_else(|| format!("unknown column {table}.{key}"))
}

fn require(storage: &Storage, table: &str, key: &str, allowed: &[&str]) -> ResultOf<()> {
    let ty = column(storage, table, key)?;
    if allowed.contains(&ty) {
        Ok(())
    } else {
        Err(format!(
            "{table}.{key} has type {ty}, expected {}",
            allowed.join(" or ")
        ))
    }
}

// Order is part of the output contract. Object keys and aliases are checked per scope.
fn fields(
    storage: &Storage,
    table: &str,
    spec: &str,
    columns: &mut BTreeSet<String>,
    members: &mut BTreeMap<String, Value>,
) -> ResultOf<Value> {
    let mut keys = BTreeSet::new();
    let mut shape = vec![];
    for token in spec.split_whitespace() {
        let (source, op) = token.split_once(':').unwrap_or((token, "value"));
        let (key, field) = source.split_once('=').unwrap_or((source, source));
        name(key)?;
        if !keys.insert(key) {
            return Err(format!("duplicate output field {key}"));
        }
        let expr = if let Some(value) = members.remove(token) {
            value
        } else {
            match op {
                "value" => require(storage, table, field, &["Int", "String", "Float"])?,
                "bool" => require(storage, table, field, &["Int"])?,
                "number" => require(storage, table, field, &["Int", "Float"])?,
                _ => return Err(format!("unknown conversion {op:?} on {field}")),
            }
            columns.insert(field.into());
            json!([op, field])
        };
        shape.push(json!([key, expr]));
    }
    if shape.is_empty() {
        return Err("expected at least one output field".into());
    }
    Ok(json!(shape))
}

fn relation(
    storage: &Storage,
    views: &BTreeMap<String, View>,
    table: &str,
    spec: &str,
    one: bool,
) -> ResultOf<Link> {
    let mut words = spec.split_whitespace();
    let (from, remote) = words
        .next()
        .and_then(|s| s.split_once('.'))
        .ok_or("expected table.column or @view.column")?;
    let target = from.strip_prefix('@');
    let child = if let Some(key) = target {
        views
            .get(key)
            .ok_or_else(|| format!("unknown read {key}"))?
            .table
            .as_deref()
            .unwrap_or(key)
    } else {
        from
    };
    let next = words
        .next()
        .ok_or("specify the local key for one or the order column for many")?;
    let (local, order) = if one {
        (next, remote)
    } else {
        (storage.primary[table].as_str(), next)
    };
    let parent_type = column(storage, table, local)?;
    require(storage, child, remote, &[parent_type])?;
    if parent_type == "Bytes" {
        return Err("relation keys must be JSON scalars".into());
    }
    let left = (table.to_string(), local.to_string());
    let right = (child.to_string(), remote.to_string());
    if one && !storage.unique.contains(&right) {
        return Err(format!(
            "{child}.{remote} must be a primary or unique key for one. Use many for a collection"
        ));
    }
    let referenced = storage.references.get(&left) == Some(&right)
        || storage.references.get(&right) == Some(&left);
    // Independent rows may share an identity without sharing a deletion policy.
    let shared_key = storage.primary[table] == local && storage.primary[child] == remote;
    if !referenced && !shared_key {
        return Err(format!(
            "join {table}.{local} to {child}.{remote} requires a declared reference or two primary keys"
        ));
    }
    column(storage, child, order)?;
    let mut columns = BTreeSet::from([remote.to_string()]);
    let rest = words.collect::<Vec<_>>().join(" ");
    let shape = if target.is_some() {
        if !rest.is_empty() {
            return Err("a referenced view already defines its projection".into());
        }
        Value::Null
    } else if let Some(field) = rest.strip_prefix(':') {
        require(storage, child, field, &["Int", "String", "Float"])?;
        columns.insert(field.into());
        json!(field)
    } else {
        fields(storage, child, &rest, &mut columns, &mut BTreeMap::new())?
    };
    Ok(Link {
        table: child.into(),
        local: local.into(),
        remote: remote.into(),
        order: order.into(),
        one,
        target: target.map(String::from),
        columns,
        shape,
    })
}

fn filter(
    storage: &Storage,
    table: &str,
    spec: &str,
    links: &BTreeMap<String, Link>,
) -> ResultOf<Value> {
    let terms = spec.split_whitespace().collect::<Vec<_>>();
    let bind = |sql: String, ty: &str| Ok(json!([sql, ty]));
    match terms.as_slice() {
        [field] => bind(format!("r.\"{field}\" = ?"), column(storage, table, field)?),
        ["zero", field] => {
            require(storage, table, field, &["Int"])?;
            bind(format!("r.\"{field}\" = 0"), "constant")
        }
        ["present", field] => {
            column(storage, table, field)?;
            bind(format!("r.\"{field}\" IS NOT NULL"), "constant")
        }
        ["in", field] => {
            require(storage, table, field, &["String", "Int", "Float"])?;
            Ok(json!([
                format!("r.\"{field}\" IN (SELECT value FROM json_each(?))"),
                "in",
                column(storage, table, field)?
            ]))
        }
        ["present", field, key] => {
            column(storage, table, field)?;
            bind(
                format!("r.\"{field}\" IS NOT NULL AND r.\"{key}\" = ?"),
                column(storage, table, key)?,
            )
        }
        ["like", fields @ ..] if !fields.is_empty() => {
            let mut tests = vec![];
            for field in fields {
                require(storage, table, field, &["String"])?;
                tests.push(format!(r#"aiv_lower(r."{field}") LIKE ? ESCAPE '\'"#));
            }
            Ok(json!([
                format!("({})", tests.join(" OR ")),
                "like",
                tests.len()
            ]))
        }
        ["has", link, key] => {
            let rel = links
                .get(*link)
                .ok_or_else(|| format!("unknown relation {link}"))?;
            let ty = column(storage, &rel.table, key)?;
            bind(
                format!(
                    r#"EXISTS (SELECT 1 FROM "{}" AS c WHERE c."{}" = r."{}" AND c."{key}" = ?)"#,
                    rel.table, rel.remote, rel.local
                ),
                ty,
            )
        }
        ["exists", path] => {
            let (child, foreign) = path.split_once('.').ok_or("expected exists table.column")?;
            column(storage, child, foreign)?;
            let primary = &storage.primary[table];
            let target = storage.references.get(&(child.into(), foreign.into()));
            if target != Some(&(table.into(), primary.clone())) {
                return Err(format!("{path} must reference {table}.{primary}"));
            }
            bind(
                format!(
                    r#"EXISTS (SELECT 1 FROM "{child}" AS c WHERE c."{foreign}" = r."{primary}")"#
                ),
                "constant",
            )
        }
        _ => Err(format!(
            "unknown filter {spec:?}, expected column, zero, present, in, like, has or exists"
        )),
    }
}

fn plan<'a>(
    storage: &'a Storage,
    views: &'a BTreeMap<String, View>,
    key: &'a str,
) -> ResultOf<Plan<'a>> {
    name(key)?;
    let view = &views[key];
    let table = view.table.as_deref().unwrap_or(key);
    let primary = storage
        .primary
        .get(table)
        .ok_or_else(|| format!("unknown table {table}"))?;
    let order = view.order.as_deref().unwrap_or(primary);
    column(storage, table, order)?;
    let mut columns = BTreeSet::new();
    let mut computed = vec![];
    let mut links = BTreeMap::new();
    let mut members = BTreeMap::new();
    for (one, group) in [(true, &view.one), (false, &view.many)] {
        for (alias, spec) in group {
            name(alias)?;
            let child =
                relation(storage, views, table, spec, one).map_err(|e| format!("{alias}: {e}"))?;
            columns.insert(child.local.clone());
            if links.insert(alias.clone(), child).is_some() || view.object.contains_key(alias) {
                return Err(format!("duplicate relation or object {alias}"));
            }
            members.insert(alias.clone(), json!(["link", alias]));
        }
    }
    // Let SQLite skip a potentially large value. A partial set of alternatives
    // stays visible to the caller, which decides whether that row is usable.
    for (alias, spec) in &view.fallback {
        name(alias)?;
        if members.contains_key(alias)
            || view.object.contains_key(alias)
            || storage.columns[table].contains_key(alias)
        {
            return Err(format!("fallback.{alias} needs a distinct output name"));
        }
        let terms = spec.split_whitespace().collect::<Vec<_>>();
        let [field, guards @ ..] = terms.as_slice() else {
            return Err(format!("fallback.{alias} needs a source column"));
        };
        require(storage, table, field, &["Int", "String", "Float"])?;
        if guards.is_empty() || guards.contains(field) {
            return Err(format!("fallback.{alias} needs other nullable columns"));
        }
        let mut tests = vec![];
        for guard in guards {
            column(storage, table, guard)?;
            if !storage.columns[table][*guard].ends_with('?') {
                return Err(format!("fallback.{alias} expects nullable {table}.{guard}"));
            }
            tests.push(format!("r.\"{guard}\" IS NULL"));
        }
        computed.push(format!(
            r#"CASE WHEN {} THEN r."{field}" END AS "{alias}""#,
            tests.join(" AND ")
        ));
        members.insert(alias.clone(), json!(["fallback", field, guards]));
    }
    let mut objects = BTreeMap::new();
    for (alias, spec) in &view.object {
        name(alias)?;
        let (guard, body) = if let Some(tail) = spec.strip_prefix('?') {
            let (field, body) = tail
                .split_once(char::is_whitespace)
                .ok_or("expected ?field followed by fields")?;
            column(storage, table, field)?;
            columns.insert(field.into());
            (Some(field), body)
        } else {
            (None, spec.as_str())
        };
        let shape = fields(storage, table, body, &mut columns, &mut members)
            .map_err(|e| format!("{alias}: {e}"))?;
        objects.insert(alias.clone(), json!(["object", guard, shape]));
    }
    members.extend(objects);
    let shape = fields(storage, table, &view.fields, &mut columns, &mut members)?;
    if let Some(key) = members.keys().next() {
        return Err(format!("include {key} in fields or remove its definition"));
    }
    let mut filters = BTreeMap::new();
    for (alias, spec) in &view.filter {
        name(alias)?;
        filters.insert(
            alias.clone(),
            filter(storage, table, spec, &links).map_err(|e| format!("filter.{alias}: {e}"))?,
        );
    }
    Ok(Plan {
        table,
        order,
        columns,
        computed,
        shape,
        filters,
        links,
    })
}

fn select(table: &str, columns: &BTreeSet<String>, computed: &[String]) -> String {
    let list = columns
        .iter()
        .map(|key| format!("r.\"{key}\""))
        .chain(computed.iter().cloned())
        .collect::<Vec<_>>()
        .join(", ");
    format!("SELECT {list} FROM \"{table}\" AS r")
}

fn emit(plans: &BTreeMap<String, Plan<'_>>) -> ResultOf<Value> {
    let mut output = BTreeMap::new();
    let mut remaining = plans.keys().collect::<BTreeSet<_>>();
    while !remaining.is_empty() {
        let before = remaining.len();
        remaining.retain(|key| {
            let view = &plans[*key];
            let mut links = BTreeMap::new();
            for (alias, rel) in &view.links {
                let mut columns = rel.columns.clone();
                let mut computed: &[String] = &[];
                if let Some(target) = &rel.target {
                    if !output.contains_key(target) {
                        return true;
                    }
                    columns.extend(plans[target].columns.clone());
                    computed = &plans[target].computed;
                }
                let sql = format!(r#"{} WHERE r."{}" IN (SELECT value FROM json_each(?)) ORDER BY r."{}", r."{}""#,
                    select(&rel.table, &columns, computed), rel.remote, rel.remote, rel.order);
                links.insert(alias, json!({"sql":sql, "local":rel.local, "remote":rel.remote,
                    "one":rel.one, "target":rel.target, "shape":rel.shape}));
            }
            output.insert((*key).clone(), json!({
                "select": select(view.table, &view.columns, &view.computed),
                "count": format!("SELECT COUNT(*) FROM \"{}\" AS r", view.table),
                "order": format!(" ORDER BY r.\"{}\"", view.order),
                "links": links, "shape": view.shape, "filters": view.filters
            }));
            false
        });
        if before == remaining.len() {
            return Err(format!("cyclic read dependencies involving {remaining:?}"));
        }
    }
    Ok(json!(output))
}

pub(super) fn compile(source: &str, storage: &Storage) -> Result<String, String> {
    let contract: Contract = toml::from_str(source).map_err(|e| e.to_string())?;
    if contract.read.is_empty() && contract.count.is_empty() {
        return Err("expected a [read.name] or [count] declaration".into());
    }
    let mut counts = BTreeMap::new();
    for (alias, tables) in &contract.count {
        name(alias)?;
        let mut queries = vec![];
        let mut seen = BTreeSet::new();
        for table in tables.split_whitespace() {
            if !storage.columns.contains_key(table) || !seen.insert(table) {
                return Err(format!("count.{alias}: unknown or repeated table {table}"));
            }
            queries.push(format!(r#"(SELECT COUNT(*) FROM "{table}") AS "{table}""#));
        }
        if queries.is_empty() {
            return Err(format!("count.{alias} requires at least one table"));
        }
        counts.insert(alias, format!("SELECT {}", queries.join(", ")));
    }
    let mut plans = BTreeMap::new();
    for key in contract.read.keys() {
        plans.insert(
            key.clone(),
            plan(storage, &contract.read, key).map_err(|e| format!("read.{key}: {e}"))?,
        );
    }
    let data = json!([emit(&plans)?, counts]);
    Ok(format!(
        "# Generated from infra/reads.toml.\nimport json\nfrom aiv_reads import Reads\n\n_reads = Reads(*json.loads({}))\nquery = _reads.query\nproject = _reads.project\ncounts = _reads.counts\nnames = _reads.names\n",
        json!(data.to_string())
    ))
}
