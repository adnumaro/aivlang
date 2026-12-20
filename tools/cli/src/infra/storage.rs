//! Compile ordered, typed table declarations into a fresh PostgreSQL schema.
use super::{Storage, identifier};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

type Row = BTreeMap<String, toml::Value>;
type Fields = BTreeMap<String, String>;
type SeedKeys = BTreeMap<String, BTreeSet<String>>;

struct Column<'a> {
    name: &'a str,
    ty: &'a str,
    sql: &'static str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    #[serde(default)]
    shape: BTreeMap<String, Shape>,
    table: Vec<Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shape {
    primary: String,
    columns: Vec<String>,
    #[serde(default)]
    references: BTreeMap<String, Reference>,
    #[serde(default)]
    unique: Vec<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    name: String,
    shape: Option<String>,
    primary: Option<String>,
    columns: Vec<String>,
    #[serde(default)]
    references: BTreeMap<String, Reference>,
    #[serde(default)]
    unique: Vec<Vec<String>>,
    #[serde(default)]
    indexes: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    defaults: Row,
    #[serde(default)]
    seed: Vec<Row>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    to: String,
    delete: Option<String>,
    update: Option<String>,
}

fn object(name: &str, names: &mut BTreeSet<String>) -> Result<(), String> {
    if !identifier(name) || name.starts_with("pg_") || name.starts_with("aiv_") {
        return Err(format!(
            "Invalid or reserved PostgreSQL object name '{name}'"
        ));
    }
    if !names.insert(name.to_string()) {
        return Err(format!("Duplicate table or index '{name}'"));
    }
    Ok(())
}

fn quoted(name: &str) -> String {
    // All names are declared identifiers or checked against one.
    format!("\"{name}\"")
}

fn key(columns: &Fields, names: &[String]) -> Result<String, String> {
    if names.is_empty() {
        return Err("A key needs at least one column".into());
    }
    let mut seen = BTreeSet::new();
    for name in names {
        if !columns.contains_key(name) || !seen.insert(name) {
            return Err(format!("Unknown or repeated key column '{name}'"));
        }
    }
    Ok(names
        .iter()
        .map(|name| quoted(name))
        .collect::<Vec<_>>()
        .join(", "))
}

fn literal(ty: &str, value: &toml::Value) -> Option<String> {
    use toml::Value::*;
    match (ty.trim_end_matches('?'), value) {
        ("String", String(s)) if !s.contains('\0') => Some(format!("'{}'", s.replace('\'', "''"))),
        ("Int", Integer(i)) => Some(i.to_string()),
        ("Float", Float(v)) if v.is_finite() => {
            Some(format!("{:?}", if *v == 0.0 { 0.0 } else { *v }))
        }
        ("Bytes", Array(bytes)) => {
            let bytes = bytes
                .iter()
                .map(|v| u8::try_from(v.as_integer()?).ok())
                .collect::<Option<Vec<_>>>()?;
            let hex: std::string::String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            Some(format!("decode('{hex}','hex')"))
        }
        _ => None,
    }
}

fn values(columns: &Fields, row: &Row) -> Result<Fields, String> {
    row.iter()
        .map(|(name, value)| {
            let ty = columns
                .get(name)
                .ok_or_else(|| format!("Unknown column '{name}'"))?;
            let sql =
                literal(ty, value).ok_or_else(|| format!("Expected a {ty} value for '{name}'"))?;
            Ok((name.clone(), sql))
        })
        .collect()
}

impl Reference {
    fn clause(
        &self,
        ty: &str,
        storage: &Storage,
        target: &(String, String),
    ) -> Result<String, String> {
        let (table, field) = target;
        if storage.primary.get(table) != Some(field) {
            return Err(format!(
                "'{}' must name a declared primary key. Declare the parent first.",
                self.to
            ));
        }
        if storage.columns[table][field] != ty.trim_end_matches('?') {
            return Err(format!("Type {ty} does not match '{}'", self.to));
        }
        let mut sql = format!(" REFERENCES {}({})", quoted(table), quoted(field));
        for (event, action) in [("DELETE", &self.delete), ("UPDATE", &self.update)] {
            if let Some(action) = action {
                let keyword = match action.as_str() {
                    "cascade" => "CASCADE",
                    "restrict" => "RESTRICT",
                    "set_null" if ty.ends_with('?') => "SET NULL",
                    "set_null" => return Err("set_null requires an optional column".into()),
                    _ => return Err(format!("Unknown {event} action '{action}'")),
                };
                sql.push_str(&format!(" ON {event} {keyword}"));
            }
        }
        Ok(sql)
    }
}

impl Table {
    fn expand(&mut self, shape: &Shape) -> Result<(), String> {
        if self.primary.replace(shape.primary.clone()).is_some() {
            return Err("A shape already declares the primary key".into());
        }
        self.columns.splice(0..0, shape.columns.clone());
        self.unique.splice(0..0, shape.unique.clone());
        for (name, reference) in &shape.references {
            if self
                .references
                .insert(name.clone(), reference.clone())
                .is_some()
            {
                return Err(format!("Duplicate reference for '{name}'"));
            }
        }
        Ok(())
    }

    fn declare(&self, storage: &mut Storage) -> Result<Vec<Column<'_>>, String> {
        let primary = self.primary.as_ref().ok_or("Declare a primary key")?;
        let mut ordered = vec![];
        let mut columns = Fields::new();
        for group in &self.columns {
            let mut words = group.split_whitespace();
            let ty = words.next().unwrap_or_default();
            let sql = match ty.strip_suffix('?').unwrap_or(ty) {
                "Int" => "BIGINT",
                "String" => "TEXT",
                "Float" => "DOUBLE PRECISION",
                "Bytes" => "BYTEA",
                _ => {
                    return Err(format!(
                        "Unknown column type '{ty}'. Use Int, String, Float or Bytes, optionally followed by ?."
                    ));
                }
            };
            if words.clone().next().is_none() {
                return Err(format!("Missing column name after {ty}"));
            }
            for name in words {
                if !identifier(name) || columns.insert(name.into(), ty.into()).is_some() {
                    return Err(format!("Invalid or duplicate column '{name}'"));
                }
                ordered.push(Column { name, ty, sql });
            }
        }
        if columns.get(primary).is_none_or(|ty| ty.ends_with('?')) {
            return Err(format!(
                "Primary key '{primary}' must name a required column"
            ));
        }
        if columns[primary] == "Int" && self.defaults.contains_key(primary) {
            return Err(format!(
                "PostgreSQL generates '{primary}'. Remove its integer primary key default."
            ));
        }
        for (name, reference) in &self.references {
            if !columns.contains_key(name) {
                return Err(format!("Unknown reference column '{name}'"));
            }
            let Some((table, field)) = reference.to.split_once('.') else {
                return Err(format!("{name} · Use a reference of the form table.column"));
            };
            storage.references.insert(
                (self.name.clone(), name.clone()),
                (table.into(), field.into()),
            );
        }
        storage.primary.insert(self.name.clone(), primary.clone());
        storage.order.push(self.name.clone());
        storage.unique.insert((self.name.clone(), primary.clone()));
        storage.columns.insert(self.name.clone(), columns);
        Ok(ordered)
    }

    fn emit(&self, storage: &mut Storage, seeds: &mut SeedKeys) -> Result<(), String> {
        let ordered = self.declare(storage)?;
        let primary = &storage.primary[&self.name];
        let columns = &storage.columns[&self.name];
        let defaults = values(columns, &self.defaults).map_err(|e| format!("defaults · {e}"))?;
        let mut clauses = vec![];
        for Column { name, ty, sql } in ordered {
            let mut column = format!("{} {sql}", quoted(name));
            if name == primary && ty == "Int" {
                column.push_str(" GENERATED BY DEFAULT AS IDENTITY");
            }
            if !ty.ends_with('?') {
                column.push_str(" NOT NULL");
            }
            if name == primary {
                column.push_str(" PRIMARY KEY");
            }
            if let Some(value) = defaults.get(name) {
                column.push_str(&format!(" DEFAULT {value}"));
            }
            if let Some(reference) = self.references.get(name) {
                let target = &storage.references[&(self.name.clone(), name.into())];
                column.push_str(
                    &reference
                        .clause(ty, storage, target)
                        .map_err(|e| format!("{name} · {e}"))?,
                );
            }
            clauses.push(column);
        }
        let mut keys = BTreeSet::new();
        for unique in &self.unique {
            if !keys.insert(unique) {
                return Err(format!("Duplicate unique constraint {unique:?}"));
            }
            clauses.push(format!("UNIQUE ({})", key(columns, unique)?));
            if let [field] = unique.as_slice() {
                storage.unique.insert((self.name.clone(), field.clone()));
            }
        }
        let table = quoted(&self.name);
        storage.ddl.push_str(&format!(
            "CREATE TABLE {table} (\n    {}\n);\n",
            clauses.join(",\n    ")
        ));
        for (name, fields) in &self.indexes {
            storage.ddl.push_str(&format!(
                "CREATE INDEX {} ON {table} ({});\n",
                quoted(name),
                key(columns, fields)?
            ));
        }
        self.emit_seeds(storage, seeds, &defaults)
    }

    fn emit_seeds(
        &self,
        storage: &mut Storage,
        seeds: &mut SeedKeys,
        defaults: &Fields,
    ) -> Result<(), String> {
        let primary = &storage.primary[&self.name];
        let columns = &storage.columns[&self.name];
        let table = quoted(&self.name);
        let mut unique_rows = BTreeSet::new();
        for (i, seed) in self.seed.iter().enumerate() {
            let row = values(columns, seed).map_err(|e| format!("seed {} · {e}", i + 1))?;
            let mut effective = defaults.clone();
            effective.extend(row.clone());
            for (name, ty) in columns {
                if !ty.ends_with('?') && !effective.contains_key(name) {
                    return Err(format!(
                        "Missing required column '{name}' in seed {}",
                        i + 1
                    ));
                }
            }
            if !seeds
                .entry(self.name.clone())
                .or_default()
                .insert(effective[primary].clone())
            {
                return Err(format!("Duplicate primary key in seed {}", i + 1));
            }
            for name in self.references.keys() {
                let (parent, _) = &storage.references[&(self.name.clone(), name.clone())];
                if let Some(value) = effective.get(name)
                    && !seeds.get(parent).is_some_and(|keys| keys.contains(value))
                {
                    return Err(format!(
                        "Missing referenced seed for '{name}' in seed {}",
                        i + 1
                    ));
                }
            }
            for fields in &self.unique {
                // PostgreSQL permits duplicates if any key component is NULL.
                if let Some(key) = fields
                    .iter()
                    .map(|f| effective.get(f).cloned())
                    .collect::<Option<Vec<_>>>()
                    && !unique_rows.insert((fields, key))
                {
                    return Err(format!("Duplicate unique key {fields:?} in seed {}", i + 1));
                }
            }
            let insert = if row.is_empty() {
                "DEFAULT VALUES".into()
            } else {
                let names = row
                    .keys()
                    .map(|name| quoted(name))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "({names}) VALUES ({})",
                    row.into_values().collect::<Vec<_>>().join(", ")
                )
            };
            storage
                .ddl
                .push_str(&format!("INSERT INTO {table} {insert};\n"));
        }
        // Explicit identities in seed rows do not advance a PostgreSQL sequence.
        if columns[primary] == "Int" && !self.seed.is_empty() {
            storage.ddl.push_str(&format!(
                "SELECT setval(pg_get_serial_sequence('{table}', '{primary}'), GREATEST(MAX(\"{primary}\"), 1), MAX(\"{primary}\") >= 1) FROM {table};\n"
            ));
        }
        Ok(())
    }
}

pub(super) fn compile(source: &str) -> Result<Storage, String> {
    let contract: Contract = toml::from_str(source).map_err(|e| e.to_string())?;
    if contract.table.is_empty() {
        return Err("Declare at least one table".into());
    }
    let mut storage = Storage {
        ddl: "SET LOCAL standard_conforming_strings=on;\n".into(),
        ..Storage::default()
    };
    let mut names = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut seeds = BTreeMap::new();
    for mut table in contract.table {
        object(&table.name, &mut names)?;
        for index in table.indexes.keys() {
            object(index, &mut names)?;
        }
        if let Some(name) = &table.shape {
            let shape = contract
                .shape
                .get(name)
                .filter(|_| identifier(name))
                .ok_or_else(|| format!("{} · Unknown or invalid shape '{name}'", table.name))?;
            used.insert(name.clone());
            table
                .expand(shape)
                .map_err(|e| format!("{} · {e}", table.name))?;
        }
        table
            .emit(&mut storage, &mut seeds)
            .map_err(|e| format!("{} · {e}", table.name))?;
    }
    if let Some(name) = contract.shape.keys().find(|n| !used.contains(*n)) {
        return Err(format!("Unused shape '{name}'"));
    }
    Ok(storage)
}
