//! Revision compare-and-set. Existing publication bytes survive equivalent edits.
use super::*;

pub struct Document<'a> {
    pub kind: &'a str,
    pub key: &'a str,
    pub action: &'a str,
    pub expected: Option<&'a str>,
    pub fields: &'a [(&'a str, Value)],
}

fn checked_document(db: &mut impl GenericClient, raw: &str, key: &str) -> Result<Value> {
    if !db
        .query_one("SELECT $1::text IS JSON OBJECT WITH UNIQUE KEYS", &[&raw])?
        .get::<_, bool>(0)
    {
        return Err("invalid_document".into());
    }
    let body: Value = serde_json::from_str(raw)?;
    if body["id"] != key {
        return Err("invalid_document".into());
    }
    Ok(body)
}

impl Plans {
    fn check_kind(&self, kind: &str) -> Result<()> {
        if !list(&self.documents["kinds"])?.iter().any(|k| k == kind) {
            return Err("bad_key".into());
        }
        Ok(())
    }

    pub fn state(
        &self,
        db: &mut impl GenericClient,
        kind: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        self.check_kind(kind)?;
        let Some(row) = db.query_opt(string(&self.documents["read"])?, &[&key, &kind])? else {
            return Ok(None);
        };
        let mut fields = checked_document(db, row.get(1), key)?;
        fields
            .as_object_mut()
            .ok_or("invalid_document")?
            .remove("id");
        Ok(Some(
            json!({"id":key,"kind":kind,"expected":row.get::<_,String>(0),"fields":fields}),
        ))
    }

    pub fn references(&self, db: &mut impl GenericClient, kind: &str) -> Result<Value> {
        self.check_kind(kind)?;
        let mut values = json!({});
        if let Some(sql) = self.documents["references"][kind].as_str() {
            for row in db.query(sql, &[])? {
                let key: &str = row.get(0);
                if values.get(key).is_some() {
                    return Err("ambiguous_reference".into());
                }
                values[key] = json!(row.get::<_, String>(1));
            }
        }
        Ok(values)
    }

    pub fn save(&self, db: &mut Transaction<'_>, input: Document<'_>) -> Result<String> {
        let Document {
            kind,
            key,
            action,
            expected,
            fields,
        } = input;
        self.check_kind(kind)?;
        if !matches!(action, "start" | "publish" | "save" | "withdraw") {
            return Err("bad_action".into());
        }
        if (action == "start") != expected.is_none() {
            return Err("stale".into());
        }
        let revision: String = db.query_one("SELECT gen_random_uuid()::text", &[])?.get(0);
        let sql = string(&self.documents[action])?;
        let mut args: Vec<&(dyn ToSql + Sync)> = vec![&key, &kind, &revision];
        let body;
        if expected.is_some() {
            args.push(&expected)
        }
        if action != "withdraw" {
            let mut selected = json!({"id":key});
            let mut pairs = vec![format!("\"id\":{}", json!(key))];
            for (name, value) in fields {
                if selected.get(*name).is_some() {
                    return Err("invalid_document".into());
                }
                selected[*name] = value.clone();
                pairs.push(format!("{}:{value}", json!(name)));
            }
            let mut wire = format!("{{{}}}", pairs.join(","));
            if let Some(token) = expected {
                let row = db
                    .query_opt(string(&self.documents["read"])?, &[&key, &kind])?
                    .ok_or("stale")?;
                if row.get::<_, &str>(0) != token {
                    return Err("stale".into());
                }
                for i in [2, 1] {
                    if let Some(previous) = row.get::<_, Option<&str>>(i)
                        && checked_document(db, previous, key)? == selected
                    {
                        wire = previous.to_owned();
                        break;
                    }
                }
            }
            body = wire;
            args.push(&body);
        }
        if db.execute(sql, &args)? != 1 {
            return Err("stale".into());
        }
        Ok(revision)
    }
}
