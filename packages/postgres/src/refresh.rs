//! Refresh a declared subset using a read-only source and one target savepoint.
use super::*;
use postgres::{Row, types::Type};
use std::collections::BTreeMap;

fn guard(db: &mut Transaction<'_>, owned: &[String]) -> Result<()> {
    if db
        .query_one(
            "SELECT EXISTS (
        SELECT FROM pg_trigger t JOIN pg_class c ON c.oid=t.tgrelid
        WHERE NOT t.tgisinternal AND c.relnamespace=current_schema()::regnamespace
        AND c.relname::text=ANY($1))",
            &[&owned],
        )?
        .get::<_, bool>(0)
    {
        return Err("Unexpected refresh trigger".into());
    }
    if db.query_one("SELECT EXISTS (
        SELECT FROM pg_constraint k JOIN pg_class p ON p.oid=k.confrelid JOIN pg_class c ON c.oid=k.conrelid
        WHERE k.contype='f' AND p.relnamespace=current_schema()::regnamespace AND p.relname::text=ANY($1)
        AND (c.relnamespace<>p.relnamespace OR c.relname::text<>ALL($1)))",&[&owned])?.get::<_,bool>(0){
        return Err("Retained table depends on refreshed rows".into())
    }
    Ok(())
}

fn identity(
    db: &mut Transaction<'_>,
    src: &mut Transaction<'_>,
    plan: &Value,
) -> Result<BTreeMap<i64, i64>> {
    let mut keys = BTreeMap::new();
    if plan.is_null() {
        return Ok(keys);
    }
    let cursor = string(&plan["cursor"])?;
    let read = string(&plan["read"])?;
    let existing = db.query(read, &[])?;
    let mut known = BTreeMap::new();
    let mut high = 0_i64;
    let stable = |row: &Row| -> Result<String> {
        Ok(match *row.columns()[1].type_() {
            Type::INT8 => row.try_get::<_, i64>(1)?.to_string(),
            Type::FLOAT8 => row.try_get::<_, f64>(1)?.to_string(),
            Type::TEXT => row.try_get(1)?,
            Type::BYTEA => json!(row.try_get::<_, Vec<u8>>(1)?).to_string(),
            _ => return Err("Invalid stable key".into()),
        })
    };
    for row in existing {
        let id: i64 = row.try_get(0)?;
        high = high.max(id);
        known.insert(stable(&row)?, id);
    }
    let table = format!("\"{cursor}\"");
    let present = db
        .query_one("SELECT to_regclass($1) IS NOT NULL", &[&table])?
        .get::<_, bool>(0);
    if present {
        let valid=db.query_one("SELECT array_agg(attname::text || ':' || atttypid::regtype::text || ':' || attnotnull::text ORDER BY attnum)=ARRAY['slot:bigint:true','high:bigint:true']
            FROM pg_attribute WHERE attrelid=$1::text::regclass AND attnum>0 AND NOT attisdropped",&[&table])?.get::<_,Option<bool>>(0);
        if valid != Some(true) {
            return Err("Invalid cursor schema".into());
        }
        let row = db.query_one(&format!("SELECT slot, high FROM {table} FOR UPDATE"), &[])?;
        let mark: i64 = row.try_get(1)?;
        if row.get::<_, i64>(0) != 1 || mark < 0 {
            return Err("Invalid high-water mark".into());
        }
        high = high.max(mark);
    } else {
        db.batch_execute(&format!(
            "CREATE TABLE {table}(slot BIGINT PRIMARY KEY CHECK(slot=1),high BIGINT NOT NULL)"
        ))?;
    }
    for row in src.query(read, &[])? {
        let id = match known.get(&stable(&row)?) {
            Some(id) => *id,
            None => {
                high = high.checked_add(1).ok_or("Exhausted identity cursor")?;
                high
            }
        };
        keys.insert(row.try_get(0)?, id);
    }
    db.execute(
        &format!(
            "INSERT INTO {table} VALUES (1,$1) ON CONFLICT(slot) DO UPDATE SET high=excluded.high"
        ),
        &[&high],
    )?;
    Ok(keys)
}

fn copied(row: &Row, index: usize, remap: bool, keys: &BTreeMap<i64, i64>) -> Result<Sql> {
    Ok(match *row.columns()[index].type_() {
        Type::INT8 => {
            let mut value = row.try_get::<_, Option<i64>>(index)?;
            if remap && let Some(id) = value {
                value = Some(*keys.get(&id).ok_or("Unknown incoming identity")?)
            }
            Box::new(value)
        }
        Type::TEXT => Box::new(row.try_get::<_, Option<String>>(index)?),
        Type::BYTEA => Box::new(row.try_get::<_, Option<Vec<u8>>>(index)?),
        Type::FLOAT8 => Box::new(row.try_get::<_, Option<f64>>(index)?),
        _ => return Err("Unsupported refresh type".into()),
    })
}

impl Plans {
    /// Target changes roll back together on a copy or reconciliation error.
    pub fn replace<T>(
        &self,
        db: &mut Transaction<'_>,
        source: &mut Client,
        reconcile: impl FnOnce(&mut Transaction<'_>, &mut Transaction<'_>) -> Result<T>,
    ) -> Result<T> {
        let mut src = source
            .build_transaction()
            .read_only(true)
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()?;
        let mut tx = db.transaction()?;
        let steps = list(&self.refresh["steps"])?;
        let mut owned = steps
            .iter()
            .map(|step| string(&step["table"]).map(str::to_owned))
            .collect::<Result<Vec<_>>>()?;
        for name in &owned {
            tx.batch_execute(&format!(
                "LOCK TABLE \"{name}\" IN SHARE ROW EXCLUSIVE MODE"
            ))?;
        }
        if let Some(cursor) = self.refresh["identity"]["cursor"].as_str() {
            owned.push(cursor.into())
        }
        self.check_schema(&mut tx)?;
        self.check_schema(&mut src)?;
        guard(&mut tx, &owned)?;
        let keys = identity(&mut tx, &mut src, &self.refresh["identity"])?;
        for step in steps.iter().rev() {
            tx.execute(string(&step["clear"])?, &[])?;
        }
        for step in steps {
            let positions = list(&step["positions"])?;
            let write = tx.prepare(string(&step["write"])?)?;
            let mut input = src.query_raw(string(&step["read"])?, std::iter::empty::<&str>())?;
            while let Some(row) = postgres::fallible_iterator::FallibleIterator::next(&mut input)? {
                let values = (0..row.len())
                    .map(|i| copied(&row, i, positions.contains(&json!(i)), &keys))
                    .collect::<Result<Vec<_>>>()?;
                tx.execute(&write, &refs(&values))?;
            }
            if let Some(key) = step["sequence"].as_str() {
                let table = string(&step["table"])?;
                let high = tx
                    .query_one(
                        &format!("SELECT GREATEST(MAX(\"{key}\"),0) FROM \"{table}\""),
                        &[],
                    )?
                    .get::<_, i64>(0);
                let next = high.checked_add(1).ok_or("Exhausted sequence")?;
                tx.batch_execute(&format!(
                    "ALTER TABLE \"{table}\" ALTER COLUMN \"{key}\" RESTART WITH {next}"
                ))?;
            }
        }
        let outcome = reconcile(&mut tx, &mut src)?;
        src.commit()?;
        tx.commit()?;
        Ok(outcome)
    }
}
