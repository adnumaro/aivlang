//! Native I/O primitives for trusted compiler-generated plans.
use postgres::{Client, GenericClient, NoTls, Transaction, types::ToSql};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

use aiv_runtime::beam_command;
pub mod endpoint;
pub mod policy;

pub const CONNECT: &str = include_str!("../connect.hrl");
pub const QUERY: &str = include_str!("../query.hrl");

pub struct Plans {
    entity_projection: bool,
    schema: String,
    contract_digest: String,
    tables: Vec<String>,
    reads: Value,
    routes: Value,
    maps: Value,
    documents: Value,
    refresh: Value,
}

fn string(value: &Value) -> Result<&str> {
    value.as_str().ok_or_else(|| "Expected a string".into())
}

fn list(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "Expected an array".into())
}

fn checked(path: &Path) -> Result<String> {
    if path.is_symlink() || !path.is_file() {
        return Err("Missing or linked artifact".into());
    }
    Ok(fs::read_to_string(path)?)
}

/// The names that SQL may show have forms, and only the Kit reads those. So this
/// compares their bytes with the ones that it built from.
fn visible(root: &Path, expected: &Value) -> Result<bool> {
    let folder = root.join("contracts/visible");
    let mut found = serde_json::Map::new();
    if folder.is_symlink() || root.join("contracts").is_symlink() {
        return Ok(false);
    }
    for entry in fs::read_dir(folder).into_iter().flatten() {
        let entry = entry?;
        let name = entry.file_name().into_string().map_err(|_| "Invalid filename")?;
        if name != ".DS_Store" {
            let digest: String = Sha256::digest(fs::read(entry.path())?)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            found.insert(name, json!(digest));
        }
    }
    Ok(expected.as_object().unwrap_or(&serde_json::Map::new()) == &found)
}

// Omitted fields leave no trace in the DDL. Pin their PII classification
// across rebuilds without storing an inventory of private names in PostgreSQL.
fn contract_digest(schema: &str, entities: Option<&str>) -> Result<String> {
    let Some(source) = entities else {
        return Ok(hash(schema));
    };
    let report: Value = serde_json::from_str(source)?;
    let mut pii = Vec::new();
    for (entity, model) in report.as_object().ok_or("Invalid entity plan")? {
        let fields = model["fields"].as_object().ok_or("Invalid entity fields")?;
        for (name, field) in fields {
            let metadata = field.as_object().ok_or("Invalid entity field")?;
            let Some(classification) = metadata.get("classification") else {
                continue;
            };
            if classification != "PII" || field["projection"] != "omitted" {
                return Err("Expected PII classification on an omitted field.".into());
            }
            pii.push((entity, name, string(&field["type"])?));
        }
    }
    if pii.is_empty() {
        // Existing contracts have exactly the SHA-256 of schema.sql.
        return Ok(hash(schema));
    }
    pii.sort_unstable();
    let contract = serde_json::to_string(&("aiv/entity-pii/v1", schema, pii))?;
    Ok(hash(&contract))
}

/// A consistency check for local builds. Only load a project compiled by a trusted producer.
impl Plans {
    pub fn load(root: &Path) -> Result<Self> {
        let dir = root.join("build/aiv_infra");
        let infra = root.join("infra");
        if root.join("build").is_symlink() || dir.is_symlink() || infra.is_symlink() {
            return Err("Linked bundle".into());
        }
        let manifest: Value = serde_json::from_str(&checked(&dir.join("manifest.json"))?)?;
        if manifest["generator"] != "aivk" || manifest["version"] != env!("CARGO_PKG_VERSION") {
            return Err("Incompatible bundle".into());
        }
        if manifest["project"] != hash(&checked(&root.join("aiv.toml"))?)
            || !visible(root, &manifest["visible"])?
        {
            return Err("Stale visibility policy. Rebuild with aivk.".into());
        }
        let mut files = std::collections::BTreeMap::new();
        for (base, kind) in [(&infra, "contracts"), (&dir, "outputs")] {
            let expected = manifest[kind]
                .as_object()
                .ok_or("Missing manifest section")?;
            let mut found = 0;
            for entry in fs::read_dir(base)? {
                let entry = entry?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "Invalid filename")?;
                if (kind == "contracts" && name == ".DS_Store")
                    || (kind == "outputs" && name == "manifest.json")
                {
                    continue;
                }
                let content = checked(&entry.path())?;
                if expected.get(&name) != Some(&json!(hash(&content))) {
                    return Err(format!("Stale {name}. Rebuild with aivk.").into());
                }
                found += 1;
                if kind == "outputs" {
                    files.insert(name, content);
                }
            }
            if found != expected.len() {
                return Err("Incomplete bundle. Rebuild with aivk.".into());
            }
        }
        let schema = files.remove("schema.sql").unwrap_or_default();
        let entities = files.get("entities.json").map(String::as_str);
        let plan = |name: &str| -> Result<Value> {
            Ok(serde_json::from_str(
                files.get(name).map_or("null", String::as_str),
            )?)
        };
        let tables = files
            .get("storage.json")
            .map(|s| serde_json::from_str(s))
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            entity_projection: entities.is_some(),
            contract_digest: contract_digest(&schema, entities)?,
            schema,
            tables,
            reads: plan("reads.json")?,
            routes: plan("routes.json")?,
            maps: plan("maps.json")?,
            documents: plan("documents.json")?,
            refresh: plan("refresh.json")?,
        })
    }

    /// Serialize setup across processes. Unrecognized or altered schemas need an explicit migration.
    pub fn initialize(&self, db: &mut Client, name: &str) -> Result<()> {
        if self.schema.is_empty() {
            return Err("Missing storage contract".into());
        }
        let schema = namespace(name)?;
        let mut tx = db.transaction()?;
        tx.query_one(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            &[&schema],
        )?;
        let exists = tx
            .query_one(
                "SELECT EXISTS (SELECT FROM pg_namespace WHERE nspname=$1)",
                &[&schema],
            )?
            .get::<_, bool>(0);
        if !exists {
            tx.batch_execute(&format!("CREATE SCHEMA \"{schema}\""))?;
        }
        tx.batch_execute(&format!("SET search_path TO \"{schema}\", pg_temp"))?;
        if !exists {
            tx.batch_execute(&self.schema)?;
            tx.batch_execute(
                "CREATE TABLE aiv_contract (digest TEXT PRIMARY KEY, columns JSONB NOT NULL)",
            )?;
            let columns = self.catalog(&mut tx)?;
            tx.execute(
                "INSERT INTO aiv_contract VALUES ($1,$2)",
                &[&self.contract_digest, &columns],
            )?;
        } else {
            self.check_schema(&mut tx)?;
        }
        tx.commit()?;
        Ok(())
    }

    // Preserve the dev.13 catalog for existing plans. Entity generators and
    // indexes are part of the checked contract for every new entity schema.
    fn catalog(&self, db: &mut impl GenericClient) -> Result<Value> {
        let mut data = catalog(db, &self.tables)?;
        if self.entity_projection {
            data["entity_layout"] = db.query_one("SELECT jsonb_build_object(
                'columns', (SELECT jsonb_agg(jsonb_build_array(c.relname,a.attname,a.atttypmod,
                    a.attcollation,pg_get_expr(d.adbin,d.adrelid)) ORDER BY c.relname,a.attnum)
                    FROM pg_class c JOIN pg_attribute a ON c.oid=a.attrelid
                    LEFT JOIN pg_attrdef d ON d.adrelid=c.oid AND d.adnum=a.attnum
                    WHERE c.relnamespace=current_schema()::regnamespace AND c.relname::text=ANY($1)
                      AND a.attnum>0 AND NOT a.attisdropped),
                'indexes', (SELECT jsonb_agg(jsonb_build_array(pg_get_indexdef(i.indexrelid),
                    i.indisvalid,i.indisready) ORDER BY pg_get_indexdef(i.indexrelid))
                    FROM pg_class c JOIN pg_index i ON i.indrelid=c.oid
                    WHERE c.relnamespace=current_schema()::regnamespace AND c.relname::text=ANY($1)))",
                &[&self.tables])?.get(0);
        }
        Ok(data)
    }

    fn check_schema(&self, db: &mut impl GenericClient) -> Result<()> {
        let token = db
            .query_opt("SELECT digest, columns FROM aiv_contract", &[])?
            .ok_or("Missing schema metadata")?;
        if token.get::<_, String>(0) != self.contract_digest
            || token.get::<_, Value>(1) != self.catalog(db)?
        {
            return Err("Incompatible schema. Migrate before serving.".into());
        }
        Ok(())
    }
}

fn hash(source: &str) -> String {
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for b in Sha256::digest(source.as_bytes()) {
        write!(&mut digest, "{b:02x}").unwrap();
    }
    digest
}

fn namespace(name: &str) -> Result<String> {
    if name.is_empty()
        || name.len() > 59
        || !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    {
        return Err("Invalid PostgreSQL schema name".into());
    }
    Ok(format!("aiv_{name}"))
}

fn catalog(db: &mut impl GenericClient, tables: &[String]) -> Result<Value> {
    Ok(db.query_one("SELECT jsonb_build_object(
        'columns',(SELECT jsonb_agg(jsonb_build_array(c.relname,a.attnum,a.attname,a.atttypid,a.attnotnull,a.attidentity,a.attgenerated) ORDER BY c.relname,a.attnum)
            FROM pg_class c JOIN pg_attribute a ON c.oid=a.attrelid
            WHERE c.relnamespace=current_schema()::regnamespace AND c.relname::text=ANY($1) AND c.relkind='r' AND a.attnum>0 AND NOT a.attisdropped),
        'constraints',(SELECT jsonb_agg(pg_get_constraintdef(k.oid) ORDER BY c.relname,k.conname)
            FROM pg_class c JOIN pg_constraint k ON c.oid=k.conrelid
            WHERE c.relnamespace=current_schema()::regnamespace AND c.relname::text=ANY($1)))",&[&tables])?.get(0))
}

mod documents;
mod http;
mod maps;
mod reads;
mod refresh;
pub use documents::Document;
pub use reads::Query;

type Sql = Box<dyn ToSql + Sync>;
fn parameter(kind: &str, value: &Value) -> Result<Sql> {
    let null = value.is_null() && kind.ends_with('?');
    Ok(match kind.trim_end_matches('?') {
        "Int" => Box::new(if null {
            None
        } else {
            Some(value.as_i64().ok_or("Expected Int")?)
        }),
        "String" => Box::new(if null {
            None
        } else {
            Some(string(value)?.to_owned())
        }),
        "Bool" => Box::new(if null {
            None
        } else {
            Some(i64::from(value.as_bool().ok_or("Expected Bool")?))
        }),
        "Float" => Box::new(if null {
            None
        } else {
            Some(
                value
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("Expected Float")?,
            )
        }),
        "Bytes" => Box::new(if null {
            None
        } else {
            Some(
                list(value)?
                    .iter()
                    .map(|n| {
                        n.as_u64()
                            .and_then(|v| v.try_into().ok())
                            .ok_or("Expected byte")
                    })
                    .collect::<std::result::Result<Vec<u8>, _>>()?,
            )
        }),
        _ => return Err("Unknown column type".into()),
    })
}

fn refs(values: &[Sql]) -> Vec<&(dyn ToSql + Sync)> {
    values.iter().map(|v| &**v).collect()
}

fn rows(db: &mut impl GenericClient, sql: &str, params: &[Sql]) -> Result<Vec<Value>> {
    Ok(db
        .query(
            &format!("SELECT to_jsonb(aiv_row) FROM ({sql}) aiv_row"),
            &refs(params),
        )?
        .into_iter()
        .map(|row| row.get(0))
        .collect())
}
