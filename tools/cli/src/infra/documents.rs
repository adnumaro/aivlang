//! Generate revision-guarded document statements from checked column roles.
use super::{Storage, identifier};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Documents {
    table: String,
    partition: String,
    draft: String,
    live: String,
    revision: String,
    owned: String,
    created: String,
    updated: String,
    kinds: Vec<String>,
    #[serde(default)]
    references: BTreeMap<String, Vec<String>>,
}

fn column(model: &Storage, table: &str, field: &str, ty: &str) -> Result<(), String> {
    if model
        .columns
        .get(table)
        .and_then(|cols| cols.get(field))
        .map(String::as_str)
        != Some(ty)
    {
        return Err(format!("Expected {table}.{field} to have type {ty}."));
    }
    Ok(())
}

pub(super) fn compile(source: &str, model: &mut Storage) -> Result<String, String> {
    let c: Documents = toml::from_str(source).map_err(|e| e.to_string())?;
    let key = model
        .primary
        .get(&c.table)
        .ok_or_else(|| format!("Unknown table {}.", c.table))?;
    let mut roles = BTreeSet::new();
    for (name, ty) in [
        (key, "String"),
        (&c.partition, "String"),
        (&c.draft, "String"),
        (&c.live, "String?"),
        (&c.revision, "String"),
        (&c.owned, "Int"),
        (&c.created, "String?"),
        (&c.updated, "String?"),
    ] {
        column(model, &c.table, name, ty)?;
        if !roles.insert(name) {
            return Err(format!("Repeated document role {name}."));
        }
    }
    if roles.len() != model.columns[&c.table].len() {
        return Err("Each document column needs exactly one role.".into());
    }
    let kinds = c.kinds.iter().collect::<BTreeSet<_>>();
    if kinds.is_empty()
        || kinds.len() != c.kinds.len()
        || kinds.iter().any(|name| !identifier(name))
    {
        return Err("Use distinct document kinds.".into());
    }
    let mut references = BTreeMap::new();
    for (kind, projections) in c.references {
        if !kinds.contains(&kind) || projections.is_empty() {
            return Err(format!(
                "Missing document kind or empty reference list for {kind}."
            ));
        }
        let mut queries = Vec::new();
        for projection in projections {
            let parts = projection.split_ascii_whitespace().collect::<Vec<_>>();
            let [from, value, hidden] = parts.as_slice() else {
                return Err(
                    "Use table value_column hidden_column or table =literal hidden_column.".into(),
                );
            };
            let pk = model
                .primary
                .get(*from)
                .ok_or_else(|| format!("Unknown table {from}."))?;
            column(model, from, pk, "String")?;
            column(model, from, hidden, "Int")?;
            let selection = if let Some(literal) = value.strip_prefix('=') {
                if !identifier(literal) {
                    return Err("Expected a literal identifier.".into());
                }
                format!("'{literal}'")
            } else {
                column(model, from, value, "String")?;
                format!("\"{value}\"")
            };
            queries.push(format!(
                "SELECT \"{pk}\",{selection} FROM \"{from}\" WHERE \"{hidden}\"=0"
            ));
        }
        references.insert(kind, queries.join(" UNION ALL "));
    }
    let [t, id, k, d, l, r, o, a, b] = [
        &c.table,
        key,
        &c.partition,
        &c.draft,
        &c.live,
        &c.revision,
        &c.owned,
        &c.created,
        &c.updated,
    ]
    .map(|s| format!("\"{s}\""));
    let row = format!("FROM {t} WHERE {id}=$1 AND {k}=$2");
    let guard =
        format!("{o}=1,{r}=$3,{b}=CURRENT_TIMESTAMP::text WHERE {id}=$1 AND {k}=$2 AND {r}=$4");
    let spec = serde_json::json!({
        "kinds":c.kinds,"references":references,
        "read":format!("SELECT {r},{d},{l} {row}"),
        "start":format!("INSERT INTO {t}({id},{k},{d},{l},{o},{r},{a},{b}) VALUES($1,$2,$4,NULL,1,$3,CURRENT_TIMESTAMP::text,CURRENT_TIMESTAMP::text) ON CONFLICT({id}) DO NOTHING"),
        "withdraw":format!("UPDATE {t} SET {l}=NULL,{guard}"),
        "save":format!("UPDATE {t} SET {d}=$5,{guard}"),
        "publish":format!("UPDATE {t} SET {d}=$5,{l}=$5,{guard}"),
    });
    model.draft = Some((c.table, c.draft));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&spec).unwrap()
    ))
}
