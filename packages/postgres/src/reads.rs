use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Query<'a> {
    pub filters: &'a [(&'a str, Value)],
    pub limit: Option<u64>,
    pub offset: u64,
    pub count: bool,
    pub only: Option<&'a [&'a str]>,
}

/// Preserve contract order on the wire without relying on map iteration order.
pub struct Projection {
    pub total: Option<i64>,
    pub json: String,
    /// SQL templates never include bound arguments.
    pub statements: Vec<String>,
}

fn filter(kind: &str, v: &Value) -> Result<Value> {
    if kind == "Int"
        && let Some(n) = v.as_str()
    {
        return Ok(json!(n.parse::<i64>()?));
    }
    parameter(kind, v)?;
    Ok(v.clone())
}

// Only compiler-generated predicates contain bind markers.
fn bind(sql: &str) -> String {
    let mut pieces = sql.split('?');
    let mut out = pieces.next().unwrap_or_default().to_owned();
    for (i, piece) in pieces.enumerate() {
        out.push_str(&format!("${}{}", i + 1, piece))
    }
    out
}

fn links(fields: &Value, out: &mut BTreeSet<String>) -> Result<()> {
    for f in list(fields)? {
        let expr = &f[1];
        match expr[0].as_str() {
            Some("link") => {
                out.insert(string(&expr[1])?.into());
            }
            Some("object") => links(&expr[2], out)?,
            _ => (),
        }
    }
    Ok(())
}

fn render(shape: &Value, row: &Value, links: &BTreeMap<&str, String>) -> Result<String> {
    let get = |key: &str| row.get(key).ok_or("Missing source column");
    if let Some(column) = shape.as_str() {
        return Ok(get(column)?.to_string());
    }
    let mut fields = Vec::new();
    for field in list(shape)? {
        let key = string(&field[0])?;
        let expr = &field[1];
        let source = expr[1].as_str().unwrap_or_default();
        let value = match string(&expr[0])? {
            "link" => links.get(source).ok_or("Missing relation")?.clone(),
            "object" if !source.is_empty() && get(source)?.is_null() => "null".into(),
            "object" => render(&expr[2], row, links)?,
            "fallback" => {
                if let Some(value) = row.get(key) {
                    value.to_string()
                } else if list(&expr[2])?.iter().all(|guard| {
                    guard
                        .as_str()
                        .and_then(|k| row.get(k))
                        .is_some_and(Value::is_null)
                }) {
                    get(source)?.to_string()
                } else {
                    "null".into()
                }
            }
            "bool" if !get(source)?.is_null() => {
                (get(source)?.as_i64().ok_or("Expected integer flag")? != 0).to_string()
            }
            "number"
                if get(source)?.is_f64()
                    && get(source)?.as_f64().is_some_and(|x| x.fract() == 0.) =>
            {
                format!("{:.0}", get(source)?.as_f64().unwrap())
            }
            _ => get(source)?.to_string(),
        };
        fields.push(format!("{}:{value}", field[0]));
    }
    Ok(format!("{{{}}}", fields.join(",")))
}

impl Plans {
    pub fn counts(&self, db: &mut impl GenericClient, name: &str) -> Result<Value> {
        rows(db, string(&self.reads[1][name])?, &[])?
            .pop()
            .ok_or_else(|| "Missing count".into())
    }

    pub fn names(&self, name: &str, group: Option<&str>) -> Result<Vec<&str>> {
        let mut shape = &self.reads[0][name]["shape"];
        if let Some(group) = group {
            shape = &list(shape)?
                .iter()
                .find(|f| f[0] == group && f[1][0] == "object")
                .ok_or("Missing object")?[1][2];
        }
        list(shape)?.iter().map(|f| string(&f[0])).collect()
    }

    pub fn query(&self, db: &mut impl GenericClient, name: &str, q: Query) -> Result<Projection> {
        let view = &self.reads[0][name];
        let mut predicates = Vec::new();
        let mut args: Vec<Sql> = Vec::new();
        let mut statements = Vec::new();
        for (key, value) in q.filters {
            let rule = &view["filters"][*key];
            predicates.push(string(&rule[0])?);
            match string(&rule[1])? {
                "constant" => (),
                "like" => {
                    let n = rule[2].as_u64().ok_or("Missing filter count")?;
                    for _ in 0..n {
                        args.push(Box::new(string(value)?.to_string()))
                    }
                }
                "in" => {
                    let values = list(value)?
                        .iter()
                        .map(|v| filter(string(&rule[2])?, v))
                        .collect::<Result<Vec<_>>>()?;
                    args.push(Box::new(json!(values).to_string()))
                }
                ty => args.push(parameter(ty, &filter(ty, value)?)?),
            }
        }
        let condition = if predicates.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", predicates.join(" AND "))
        };
        let total = if q.count {
            let sql = format!("{}{condition}", string(&view["count"])?);
            let sql = bind(&sql);
            let n = db.query_one(&sql, &refs(&args))?.get(0);
            statements.push(sql);
            Some(n)
        } else {
            None
        };
        let mut sql = format!(
            "{}{condition}{}",
            string(&view["select"])?,
            string(&view["order"])?
        );
        if let Some(limit) = q.limit {
            sql.push_str(" LIMIT ? OFFSET ?");
            args.push(Box::new(i64::try_from(limit)?));
            args.push(Box::new(i64::try_from(q.offset)?));
        } else if q.offset != 0 {
            return Err("Offset requires limit".into());
        }
        let sql = bind(&sql);
        let records = rows(db, &sql, &args)?;
        statements.push(sql);
        let wire = self.project_rows(db, name, &records, q.only, &mut statements)?;
        Ok(Projection {
            total,
            json: format!("[{}]", wire.join(",")),
            statements,
        })
    }

    pub fn project(
        &self,
        db: &mut impl GenericClient,
        name: &str,
        records: &[Value],
    ) -> Result<String> {
        Ok(format!(
            "[{}]",
            self.project_rows(db, name, records, None, &mut Vec::new())?
                .join(",")
        ))
    }

    fn project_rows(
        &self,
        db: &mut impl GenericClient,
        name: &str,
        records: &[Value],
        only: Option<&[&str]>,
        trace: &mut Vec<String>,
    ) -> Result<Vec<String>> {
        let view = &self.reads[0][name];
        let mut shape = view["shape"].clone();
        if let Some(only) = only {
            let fields = shape.as_array_mut().ok_or("Expected shape")?;
            fields.retain(|f| f[0].as_str().is_some_and(|s| only.contains(&s)));
            if fields.is_empty() || fields.len() != only.len() {
                return Err("Unknown or empty field selection".into());
            }
        }
        let mut names = BTreeSet::new();
        links(&shape, &mut names)?;
        let mut projected = vec![BTreeMap::new(); records.len()];
        for key in &names {
            let link = &view["links"][key];
            let local = string(&link["local"])?;
            let remote = string(&link["remote"])?;
            let keys = records
                .iter()
                .filter_map(|row| row.get(local))
                .filter(|k| !k.is_null())
                .map(Value::to_string)
                .collect::<BTreeSet<_>>();
            let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
            if !keys.is_empty() {
                let sql = bind(string(&link["sql"])?);
                trace.push(sql.clone());
                let bound = format!("[{}]", keys.into_iter().collect::<Vec<_>>().join(","));
                let children = rows(db, &sql, &[Box::new(bound)])?;
                let values = if let Some(target) = link["target"].as_str() {
                    self.project_rows(db, target, &children, None, trace)?
                } else {
                    children
                        .iter()
                        .map(|row| render(&link["shape"], row, &BTreeMap::new()))
                        .collect::<Result<_>>()?
                };
                for (row, value) in children.iter().zip(values) {
                    groups
                        .entry(row[remote].to_string())
                        .or_default()
                        .push(value);
                }
            }
            for (row, output) in records.iter().zip(&mut projected) {
                let group = groups
                    .get(&row.get(local).ok_or("Missing relation key")?.to_string())
                    .map_or(&[][..], Vec::as_slice);
                let value = if link["one"] == true {
                    match group {
                        [] => "null".into(),
                        [v] => v.clone(),
                        _ => return Err("Non-unique relation".into()),
                    }
                } else {
                    format!("[{}]", group.join(","))
                };
                output.insert(key.as_str(), value);
            }
        }
        records
            .iter()
            .zip(&projected)
            .map(|(row, links)| render(&shape, row, links))
            .collect()
    }
}
