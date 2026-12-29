//! An entity contract describes a SQL projection. A private field has no
//! column here. Only a separate, authenticated history may persist its value.
use super::{Storage, identifier};
use aiv_core::strings::to_snake_case;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
enum Generator {
    Ordered,
    Random,
    Incremental,
}

impl Generator {
    fn label(self) -> &'static str {
        match self {
            Self::Ordered => "uuidv7",
            Self::Random => "uuidv4",
            Self::Incremental => "identity",
        }
    }

    fn sql(self) -> &'static str {
        match self {
            Self::Ordered | Self::Random => "UUID",
            Self::Incremental => "BIGINT",
        }
    }

    fn primary(self) -> String {
        match self {
            Self::Incremental => {
                "BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY CHECK (id > 0)".into()
            }
            Self::Ordered | Self::Random => {
                let v = if matches!(self, Self::Ordered) { 7 } else { 4 };
                // PostgreSQL returns NULL for some UUID variants. A CHECK
                // accepts NULL unless the condition explicitly excludes it.
                format!(
                    "UUID DEFAULT pg_catalog.uuidv{v}() PRIMARY KEY CHECK (pg_catalog.uuid_extract_version(id) IS NOT DISTINCT FROM {v})"
                )
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Disclosure {
    Omitted,
    Explicit,
    Pii,
}

struct Field {
    line: usize,
    name: String,
    ty: String,
    disclosure: Disclosure,
}

struct Entity {
    line: usize,
    name: String,
    table: String,
    fields: Vec<Field>,
    indexes: BTreeMap<String, usize>,
    storage: bool,
}

fn problem(line: usize, why: &str) -> String {
    format!("line {line} · {why}")
}

fn nominal(name: &str) -> bool {
    name.len() <= 63
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|c| c.is_ascii_alphanumeric())
}

// PostgreSQL puts indexes, sequences and tables in one namespace. Generated
// names keep their suffix even when the prefix is shortened or a number added.
fn generated_relation(name: &str) -> bool {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    ["_pkey", "_id_seq", "_idx"]
        .iter()
        .any(|suffix| stem.ends_with(suffix))
}

fn parse(source: &str) -> Result<Vec<Entity>> {
    let mut entities = Vec::<Entity>::new();
    let mut tables = BTreeSet::new();
    for (i, raw) in source.lines().enumerate() {
        let n = i + 1;
        let s = raw.trim_end_matches(' ');
        if s.is_empty() {
            continue;
        }
        let err = |why: &str| problem(n, why);
        if !s.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
            return Err(err(
                "Use ASCII identifiers and spaces in the entity contract.",
            ));
        }
        if let Some(name) = s.strip_prefix("entity ") {
            let table = to_snake_case(name).to_string();
            if generated_relation(&table) {
                return Err(err(
                    "Table suffixes _pkey, _id_seq and _idx are reserved for generated PostgreSQL relations, including numbered variants.",
                ));
            }
            if !nominal(name)
                || !identifier(&table)
                || table.starts_with("aiv_")
                || table.starts_with("pg_")
                || matches!(name, "Id" | "Exp" | "UUID" | "Incremental")
                || !tables.insert(table.clone())
            {
                return Err(err(
                    "Expected a unique entity name with a valid PostgreSQL table name.",
                ));
            }
            entities.push(Entity {
                line: n,
                name: name.into(),
                table,
                fields: vec![],
                indexes: BTreeMap::new(),
                storage: false,
            });
            continue;
        }
        let entity = entities
            .last_mut()
            .ok_or_else(|| err("Start with entity Name."))?;
        match s {
            "access" => {
                return Err(err(
                    "Access rules need an authenticated actor. This projection compiler cannot enforce them.",
                ));
            }
            "storage" if !entity.storage => {
                entity.storage = true;
                continue;
            }
            _ => {}
        }
        let body = s
            .strip_prefix("  ")
            .filter(|b| !b.starts_with(' '))
            .ok_or_else(|| err("Indent a field or index by two spaces."))?;
        let words = body.split_ascii_whitespace().collect::<Vec<_>>();
        if entity.storage {
            match &words[..] {
                ["index", name] if identifier(name) => {
                    if entity.indexes.insert((*name).into(), n).is_some() {
                        return Err(err("Duplicate index."));
                    }
                }
                ["visible", ..] => {
                    return Err(err(
                        "Visibility belongs to the field. Only approved plaintext fields take Exp.",
                    ));
                }
                _ => return Err(err("Use one index field per line without duplicates.")),
            }
            continue;
        }
        let Some((name, ty)) = words.split_first() else {
            return Err(err("Expected a field and its type."));
        };
        if !identifier(name)
            || matches!(
                *name,
                "tableoid" | "xmin" | "xmax" | "cmin" | "cmax" | "ctid"
            )
            || entity.fields.iter().any(|f| f.name == *name)
        {
            return Err(err("Invalid, reserved or duplicate field name."));
        }
        // PII was already a legal enum tag. Preserve it on either side of
        // a bar regardless of spacing, including "A| PII Exp".
        let marker = ty.iter().enumerate().position(|(i, &word)| {
            word == "PII"
                && !ty[..i].last().is_some_and(|s| s.ends_with('|'))
                && !ty[i + 1..].first().is_some_and(|s| s.starts_with('|'))
        });
        let (ty, disclosure) = if let Some(i) = marker {
            if i == 0 || i + 1 != ty.len() || ty.contains(&"Exp") {
                return Err(err("Use one final PII after a data type without Exp."));
            }
            (&ty[..i], Disclosure::Pii)
        } else if let Some(ty) = ty.strip_suffix(&["Exp"]) {
            (ty, Disclosure::Explicit)
        } else {
            (ty, Disclosure::Omitted)
        };
        if ty.is_empty() || ty.contains(&"Exp") {
            return Err(err("Use one type and at most one final Exp."));
        }
        entity.fields.push(Field {
            line: n,
            name: (*name).into(),
            ty: ty.join(" "),
            disclosure,
        });
    }
    if entities.is_empty() {
        return Err("Declare at least one entity.".into());
    }
    Ok(entities)
}

impl Entity {
    fn generator(&self) -> Result<Generator> {
        let id = self
            .fields
            .iter()
            .find(|f| f.name == "id")
            .ok_or_else(|| problem(self.line, "Declare id Id on the entity."))?;
        if id.disclosure == Disclosure::Pii {
            return Err(problem(
                id.line,
                "An identity is visible in SQL. PII requires an omitted data field.",
            ));
        }
        if id.disclosure == Disclosure::Explicit {
            return Err(problem(
                id.line,
                "An identity is already visible. Remove Exp.",
            ));
        }
        match id.ty.as_str() {
            "Id" => Ok(Generator::Ordered),
            "Id(UUID)" => Ok(Generator::Random),
            "Id(Incremental)" => Ok(Generator::Incremental),
            _ => Err(problem(
                id.line,
                "Use id Id, id Id(UUID) or id Id(Incremental).",
            )),
        }
    }
}

// A single B-tree key has to fit on an index page even when its value is
// incompressible. Allow up to 2 KiB of UTF-8 data on standard 8 KiB pages.
fn scalar(field: &Field) -> Result<(String, bool)> {
    let ty = field.ty.as_str();
    let name = &field.name;
    let err = |why: &str| problem(field.line, why);
    let (sql, indexable) = match ty {
        "String" => ("TEXT".into(), false),
        "Bool" => ("BOOLEAN".into(), true),
        "Bytes" => ("BYTEA".into(), false),
        "Int16" => ("SMALLINT".into(), true),
        "Int32" => ("INTEGER".into(), true),
        "Int64" => ("BIGINT".into(), true),
        _ if ty.starts_with("String(") => {
            let digits = ty
                .strip_prefix("String(")
                .and_then(|v| v.strip_suffix(')'))
                .unwrap_or("");
            let n = digits
                .parse::<i32>()
                .ok()
                .filter(|v| *v > 0 && v.to_string() == digits)
                .ok_or_else(|| err("String(n) requires a positive character limit."))?;
            (
                format!("TEXT CHECK (pg_catalog.char_length(\"{name}\") <= {n})"),
                n <= 512,
            )
        }
        _ if ty.contains('|') => {
            let mut seen = BTreeSet::new();
            let mut options = vec![];
            for tag in ty.split('|').map(str::trim) {
                if !nominal(tag) || matches!(tag, "Exp" | "Expose" | "Exps") || !seen.insert(tag) {
                    return Err(err(
                        "Use distinct enum tags separated by | and at most one final Exp.",
                    ));
                }
                options.push(format!("'{tag}'"));
            }
            // A stray bar in "String | PII" would drop the classification.
            if seen.contains("PII")
                && ["String", "Bool", "Bytes", "Int16", "Int32", "Int64"]
                    .iter()
                    .any(|ty| seen.contains(ty))
            {
                return Err(err("Remove the bar before PII, as in String PII."));
            }
            (
                format!(
                    "TEXT COLLATE \"C\" CHECK (\"{name}\" IN ({}))",
                    options.join(", ")
                ),
                true,
            )
        }
        _ => {
            return Err(err(
                "Expected a declared EntityId, String, String(n), Bool, Bytes, Int16, Int32, Int64 or an enum. Only Exp permits plaintext.",
            ));
        }
    };
    Ok((sql, indexable))
}

pub(super) fn compile(source: &str) -> Result<(Storage, Value)> {
    let entities = parse(source)?;
    // Resolve every reference before emitting DDL, including forward references.
    let mut identities = BTreeMap::new();
    for e in &entities {
        identities.insert(format!("{}Id", e.name), (e.table.as_str(), e.generator()?));
    }
    let mut storage = Storage::default();
    let mut report = BTreeMap::new();
    let mut foreign_keys = String::new();
    for e in &entities {
        let table = &e.table;
        let mut columns = BTreeMap::new();
        let mut fields = BTreeMap::new();
        let mut clauses = vec![];
        if e.storage && e.indexes.is_empty() {
            return Err(problem(e.line, "Remove empty storage or declare an index."));
        }
        for f in &e.fields {
            let name = &f.name;
            let (sql, visibility) = if name == "id" {
                (e.generator()?.primary(), "identity")
            } else if let Some((target, kind)) = identities.get(&f.ty) {
                if f.disclosure == Disclosure::Pii {
                    return Err(problem(
                        f.line,
                        "A reference is visible in SQL. PII requires an omitted data field.",
                    ));
                }
                if f.disclosure == Disclosure::Explicit {
                    return Err(problem(
                        f.line,
                        "A reference is already visible. Remove Exp.",
                    ));
                }
                foreign_keys.push_str(&format!("ALTER TABLE \"{table}\" ADD FOREIGN KEY (\"{name}\") REFERENCES \"{target}\" (\"id\");\n"));
                (format!("{} NOT NULL", kind.sql()), "reference")
            } else {
                let (ty, indexable) = scalar(f)?;
                if let Some(&line) = e.indexes.get(name) {
                    if f.disclosure == Disclosure::Pii {
                        return Err(problem(
                            line,
                            "Remove the SQL index on the omitted PII field.",
                        ));
                    }
                    if f.disclosure == Disclosure::Explicit && !indexable {
                        return Err(problem(
                            line,
                            "Index a reference, fixed-width scalar, enum or String(n) with n <= 512.",
                        ));
                    }
                }
                let projection = match f.disclosure {
                    Disclosure::Explicit => "explicit",
                    Disclosure::Omitted | Disclosure::Pii => "omitted",
                };
                (format!("{ty} NOT NULL"), projection)
            };
            let mut field = json!({"type":f.ty,"projection":visibility});
            if f.disclosure == Disclosure::Pii {
                field["classification"] = json!("PII");
            }
            fields.insert(name, field);
            if visibility != "omitted" {
                columns.insert(name.clone(), f.ty.clone());
                clauses.push(format!("\"{name}\" {sql}"));
            }
        }
        storage.ddl.push_str(&format!("CREATE TABLE \"{table}\" (\n    {}\n);\nREVOKE ALL ON TABLE \"{table}\" FROM PUBLIC;\n", clauses.join(",\n    ")));
        for (field, line) in &e.indexes {
            if field == "id" || !columns.contains_key(field) {
                return Err(problem(
                    *line,
                    "Index a projected non-primary field. A private field cannot be indexed.",
                ));
            }
            storage
                .ddl
                .push_str(&format!("CREATE INDEX ON \"{table}\" (\"{field}\");\n"));
        }
        storage.order.push(table.clone());
        storage.columns.insert(table.clone(), columns);
        report.insert(&e.name,json!({"table":table,"generator":e.generator()?.label(),"fields":fields,"indexes":e.indexes.keys().collect::<Vec<_>>()}));
    }
    storage.ddl.push_str(&foreign_keys);
    Ok((storage, json!(report)))
}
