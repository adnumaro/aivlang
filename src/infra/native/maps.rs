//! Bind map values at the storage boundary. Child rows share a savepoint.
use super::*;

struct Field<'a> {
    key: &'a str,
    nullable: bool,
    spec: &'a Value,
    children: Vec<Field<'a>>,
}

impl<'a> Field<'a> {
    fn tree(plan: &'a Value) -> Result<Vec<Self>> {
        let mut root = Vec::<Self>::new();
        for field in list(&plan["fields"])? {
            let mut fields = &mut root;
            for part in string(&field["path"])?.split('.') {
                let key = part.trim_end_matches('?');
                let index = fields.iter().position(|f| f.key == key).unwrap_or_else(|| {
                    fields.push(Self {
                        key,
                        nullable: part.ends_with('?'),
                        spec: field,
                        children: vec![],
                    });
                    fields.len() - 1
                });
                fields = &mut fields[index].children;
            }
        }
        Ok(root)
    }
}

fn typed(plan: &Value, field: &Value, v: &Value, reading: bool) -> Result<Value> {
    let column = string(&field["column"])?;
    if v.is_null() && string(&plan["columns"][column])?.ends_with('?') {
        return Ok(Value::Null);
    }
    Ok(match string(&field["type"])? {
        "Bool" if reading => match v.as_i64() {
            Some(0) => json!(false),
            Some(1) => json!(true),
            _ if v.is_boolean() => v.clone(),
            _ => return Err("Expected boolean".into()),
        },
        "Bool" => json!(i64::from(v.as_bool().ok_or("Expected boolean")?)),
        "Float" => json!(
            v.as_f64()
                .filter(|n| n.is_finite())
                .ok_or("Expected finite float")?
        ),
        ty => {
            parameter(ty, v)?;
            v.clone()
        }
    })
}

fn unpack<'a>(
    plan: &'a Value,
    fields: &[Field<'a>],
    item: Option<&'a Value>,
    columns: &mut Value,
    children: &mut Vec<(&'a str, &'a [Value])>,
) -> Result<()> {
    if let Some(item) = item
        && !fields.iter().any(|f| f.key == "$")
        && item
            .as_object()
            .ok_or("Expected an object")?
            .keys()
            .any(|key| !fields.iter().any(|f| f.key == key))
    {
        return Err("Unmapped field".into());
    }
    for f in fields {
        let value = match item {
            None => &Value::Null,
            Some(v) if f.key == "$" => v,
            Some(v) => match v.get(f.key) {
                Some(v) => v,
                None if f.spec["omit"] == true && f.spec["type"] == "Bool" => &Value::Bool(false),
                None if f.spec["omit"] == true => &Value::Null,
                None => return Err(format!("Missing {}", f.key).into()),
            },
        };
        if !f.children.is_empty() {
            let nested = (item.is_some() && !(f.nullable && value.is_null())).then_some(value);
            unpack(plan, &f.children, nested, columns, children)?;
        } else if let Some(name) = f.spec["child"].as_str() {
            children.push((name, list(value)?));
        } else {
            columns[string(&f.spec["column"])?] = typed(plan, f.spec, value, false)?;
        }
    }
    Ok(())
}

impl Plans {
    /// A transaction handle is required by the type signature.
    pub fn insert(
        &self,
        db: &mut Transaction<'_>,
        name: &str,
        item: &Value,
        args: &Value,
    ) -> Result<Value> {
        let plan = &self.maps[name];
        let keys = list(&plan["args"])?;
        if !plan["parent"].is_null()
            || args.as_object().ok_or("Expected named arguments")?.len() != keys.len()
            || keys
                .iter()
                .any(|k| k.as_str().and_then(|s| args.get(s)).is_none())
        {
            return Err("Invalid map arguments".into());
        }
        let mut tx = db.transaction()?;
        let key = self.insert_row(&mut tx, plan, item, args)?;
        tx.commit()?;
        Ok(key)
    }

    fn insert_row(
        &self,
        tx: &mut Transaction<'_>,
        plan: &Value,
        item: &Value,
        args: &Value,
    ) -> Result<Value> {
        let mut columns = plan["set"].clone();
        for (k, v) in args.as_object().ok_or("Expected bindings")? {
            columns[k] = v.clone()
        }
        let mut children = Vec::new();
        unpack(
            plan,
            &Field::tree(plan)?,
            Some(item),
            &mut columns,
            &mut children,
        )?;
        let params = plan["columns"]
            .as_object()
            .ok_or("Missing map columns")?
            .iter()
            .map(|(key, ty)| parameter(string(ty)?, &columns[key]))
            .collect::<Result<Vec<_>>>()?;
        let key: Value = tx.query_one(string(&plan["sql"])?, &refs(&params))?.get(0);
        for (child, items) in children {
            let child = &self.maps[child];
            let mut bindings = json!({});
            bindings[string(&child["parent"])?] = key.clone();
            for (i, sub) in items.iter().enumerate() {
                if let Some(pos) = child["position"].as_str() {
                    bindings[pos] = json!(i + 1)
                }
                self.insert_row(tx, child, sub, &bindings)?;
            }
        }
        Ok(key)
    }

    /// Encode fields in the declared order, including nested groups.
    pub fn project_map(&self, name: &str, row: &Value) -> Result<String> {
        let plan = &self.maps[name];
        self.pack(plan, &Field::tree(plan)?, row, false)
    }

    fn pack(&self, plan: &Value, fields: &[Field], row: &Value, nullable: bool) -> Result<String> {
        let mut out = Vec::new();
        let mut all_null = true;
        for f in fields {
            let wire = if !f.children.is_empty() {
                self.pack(plan, &f.children, row, f.nullable)?
            } else {
                let mut value = row;
                if f.key != "$" {
                    for segment in string(&f.spec["read"])?.split('.') {
                        if value.is_null() {
                            break;
                        }
                        value = value.get(segment).ok_or("Missing projection field")?;
                    }
                }
                if let Some(child) = f.spec["child"].as_str() {
                    let items = list(value)?
                        .iter()
                        .map(|v| self.project_map(child, v))
                        .collect::<Result<Vec<_>>>()?;
                    format!("[{}]", items.join(","))
                } else {
                    let val = typed(plan, f.spec, value, true)?;
                    if f.key == "$" {
                        return Ok(val.to_string());
                    }
                    if f.spec["omit"] == true && (val.is_null() || val == false) {
                        continue;
                    }
                    val.to_string()
                }
            };
            all_null &= wire == "null";
            out.push(format!("{}:{wire}", json!(f.key)));
        }
        if nullable && all_null {
            return Ok("null".into());
        }
        Ok(format!("{{{}}}", out.join(",")))
    }
}
