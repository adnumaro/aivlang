//! Render only closed types accepted by the wire codec. The operator can
//! export this document offline without starting a server or opening a key.
use super::{COLLECTION_DEFAULT, COLLECTION_MAX, Checked, Ty, Web, fields};
use aiv_core::type_::PRELUDE_MODULE_NAME;
use serde_json::{Value, json};

fn object(properties: Value) -> Value {
    let required = properties.as_object().unwrap().keys().collect::<Vec<_>>();
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}

fn schema(app: &Checked, ty: &Ty) -> Value {
    let Ty::Named(_, module, name, args) = ty else {
        unreachable!()
    };
    if module == PRELUDE_MODULE_NAME {
        return match name.as_str() {
            "String" => json!({"type":"string"}),
            "Bool" => json!({"type":"boolean"}),
            "Int" => json!({"type":"integer"}),
            "List" => json!({"type":"array","items":schema(app, &args[0])}),
            "Result" => json!({"anyOf":[schema(app,&args[0]),{"type":"null"}]}),
            _ => unreachable!(),
        };
    }
    let def = app.modules[module]
        .definitions
        .custom_types
        .iter()
        .find(|t| t.name == name.as_str())
        .unwrap();
    let mut value = if def.constructors[0].arguments.is_empty() {
        let options: Vec<_> = def.constructors.iter().map(|t| t.name.as_str()).collect();
        json!({"type":"string","enum":options})
    } else {
        let props = fields(app, ty)
            .into_iter()
            .map(|(field, t)| (field, schema(app, &t)))
            .collect();
        object(Value::Object(props))
    };
    value["title"] = json!(format!("{module}.{name}"));
    value
}

const IDENTIFIER: &str = "[A-Za-z0-9._:-]{1,128}";

fn id() -> Value {
    json!({"type":"string","pattern":format!("^{IDENTIFIER}$")})
}

fn version(min: u64) -> Value {
    json!({"type":"integer","minimum":min,"maximum":i64::MAX - 1})
}

fn revision() -> Value {
    json!({"type":"integer","minimum":1,"maximum":i64::MAX})
}

fn snapshot(key: &Value, value: Value) -> Value {
    object(json!({"key":key,"version":revision(),"value":value}))
}

fn receipt(key: &Value, version: Value) -> Value {
    object(json!({"commit":{"const":true},"id":id(),"key":key,"version":version}))
}

fn key(owned: Option<u8>) -> Value {
    if let Some(quota) = owned {
        let slots = (1..=quota)
            .map(|n| format!("{n:02}"))
            .collect::<Vec<_>>()
            .join("|");
        return json!({"type":"string","pattern":format!("^[0-9a-f]{{64}}[.]({slots})$")});
    }
    let mut value = id();
    value["not"] = json!({"enum":[".",".."]});
    value
}

fn operation(key: Option<&Value>, body: Option<Value>, answer: Value) -> Value {
    let mut op = json!({
        "responses":{
            "200":{"description":"Authorized result","content":{"application/json":{"schema":answer}}},
            "400":{"description":"Invalid request"},
            "403":{"description":"Request denied or grant unavailable"},
            "404":{"description":"No matching resource"},
            "405":{"description":"Unsupported method","headers":{"Allow":{"schema":{"type":"string"}}}},
            "503":{"description":"Query unavailable"}
        }
    });
    if let Some(key) = key {
        op["parameters"] = json!([{"in":"path","name":"key","required":true,"schema":key}]);
    }
    if let Some(schema) = body {
        op["requestBody"] =
            json!({"required":true,"content":{"application/json":{"schema":schema}}});
    }
    op
}

fn collection(record_key: &Value, owned: Option<u8>) -> Value {
    let item = object(json!({"key":record_key,"version":revision()}));
    let max = owned
        .map_or(COLLECTION_MAX, usize::from)
        .min(COLLECTION_MAX);
    let page = object(json!({
        "items":{"type":"array","maxItems":max,"items":item},
        "next":{"anyOf":[record_key,{"type":"null"}],
            "description":"Last returned key when more results exist, otherwise null."}
    }));
    let mut op = operation(None, None, page);
    op["description"] = json!(
        "List existing records readable by the caller in ascending key byte order. Each page checks current grants. Omit the body and use each query parameter at most once."
    );
    op["parameters"] = Value::Array(key_parameters());
    op
}

fn key_parameters() -> Vec<Value> {
    page_parameters(
        key(None),
        "Return keys strictly greater than this literal key.",
    )
}

fn page_parameters(after: Value, description: &str) -> Vec<Value> {
    vec![
        json!({
            "in":"query","name":"limit","description":"Decimal digits without a sign or leading zeros.",
            "schema":{"type":"integer","minimum":1,"maximum":COLLECTION_MAX,"default":COLLECTION_DEFAULT}
        }),
        json!({"in":"query","name":"after","allowReserved":true,
            "description":description,"schema":after}),
    ]
}

fn item_operation(parent: &Value, reader: &str, answer: Value) -> Value {
    let mut get = operation(Some(parent), None, answer);
    get["x-aiv-read"] = json!(reader);
    get["parameters"]
        .as_array_mut()
        .unwrap()
        .push(json!({"in":"path","name":"item","required":true,"schema":key(None)}));
    get
}

fn references(parent: &Value, reader: &str) -> Value {
    const SEGMENT: &str = "[a-z][a-z0-9_]{0,63}";
    let name = json!({"type":"string","pattern":format!("^{SEGMENT}$")});
    // The first two dots delimit names. The remaining bytes form a normal
    // item key, including any dots except the standalone keys "." and "..".
    let cursor = json!({
        "type":"string","pattern":format!("^{SEGMENT}[.]{SEGMENT}[.]{IDENTIFIER}$"),
        "not":{"pattern":"^[^.]+[.][^.]+[.][.]{1,2}$"}
    });
    let usage = object(json!({"collection":name,"field":name,"id":key(None)}));
    let page = object(json!({
        "key":parent,"version":revision(),
        "items":{"type":"array","maxItems":COLLECTION_MAX,"items":usage},
        "next":{"anyOf":[cursor,{"type":"null"}],
            "description":"Last returned collection.field.id cursor when more results exist, otherwise null."}
    }));
    let mut get = item_operation(parent, reader, page);
    get["description"] = json!(
        "List visible references to an existing item within this record in ascending byte order of the complete collection.field.id cursor. Omit the body. Only limit and after are accepted, each at most once."
    );
    get["parameters"].as_array_mut().unwrap().extend(page_parameters(
        cursor, "Return references strictly after this literal collection.field.id cursor. The ID may contain dots."
    ));
    get
}

fn related_paths(
    paths: &mut Value,
    path: &str,
    parent: &Value,
    full: &Value,
    web: &Web,
    access: &crate::access::Gate,
) {
    let item_id = key(None);
    let mut changes = Vec::new();
    for (name, collection) in &web.collections {
        let route = format!("{path}/{name}");
        let reader = ["member", "editor", "owner"]
            .into_iter()
            .find(|role| (web.owned.is_none() || *role == "owner") && access.can_read(role, name))
            .unwrap();
        let item = &full["properties"][name]["items"];
        let max = COLLECTION_MAX.min(usize::from(collection.limit));
        let page = object(json!({
            "key":parent,"version":revision(),
            "items":{"type":"array","maxItems":max,"items":item},
            "next":{"anyOf":[item_id,{"type":"null"}],
                "description":"Last returned item ID when more results exist, otherwise null."}
        }));
        let mut list = operation(Some(parent), None, page);
        list["x-aiv-read"] = json!(reader);
        list["description"] = json!(
            "List items in ascending ID byte order. Omit the body. Use at most one exact reference filter and each parameter at most once. The version belongs to the parent record."
        );
        let params = list["parameters"].as_array_mut().unwrap();
        params.extend(key_parameters());
        for (field, target) in &collection.refs {
            params.push(json!({"in":"query","name":field,"allowReserved":true,
                "schema":item_id,"x-aiv-ref":target}));
        }
        paths[&route] = json!({"get":list});

        let get = item_operation(parent, reader, snapshot(parent, item.clone()));
        paths[format!("{route}/{{item}}")] = json!({"get":get});
        paths[format!("{route}/{{item}}/references")] = json!({"get":references(parent, reader)});

        for (action, schema) in [("put", item), ("remove", &item_id)] {
            let mut change = object(json!({"collection":{"const":name}, (action):schema}));
            change["x-aiv-write"] = json!(collection.write);
            changes.push(change);
        }
    }
    let body = object(json!({
        "id":id(),"version":version(1),
        "changes":{"type":"array","minItems":1,"maxItems":64,"items":{"oneOf":changes}}
    }));
    let mut updated = revision();
    updated["minimum"] = json!(2);
    let mut post = operation(Some(parent), Some(body), receipt(parent, updated));
    post["description"] = json!(
        "Apply all changes to one existing record at its current version. Put a complete item or remove an existing item by ID. Use each collection and ID pair at most once. Every reference must resolve within the resulting record."
    );
    post["x-aiv-request-scope"] = json!(if web.owned.is_some() {
        "per_owner"
    } else {
        "per_actor_and_record"
    });
    paths[format!("{path}/changes")] = json!({"post":post});
}

pub(super) fn query(
    app: &Checked,
    body: &Ty,
    answer: &Ty,
    rejected: Option<&Ty>,
    owned: Option<u8>,
) -> Value {
    let key = key(owned);
    let mut op = operation(
        Some(&key),
        Some(schema(app, body)),
        snapshot(&key, schema(app, answer)),
    );
    if let Some(reason) = rejected {
        let error = object(json!({"key":key,"version":revision(),
            "error":schema(app,reason)}));
        op["responses"]["422"] = json!({"description":"Domain rejection","content":{"application/json":{"schema":error}}});
    }
    op
}

pub(super) fn resource(app: &Checked, state: &Ty, config: &Web) -> Value {
    let base = &config.base;
    let path = format!("{base}/{{key}}");
    let mut full = schema(app, state);
    // The aggregate and the derived routes use the same item constraints.
    for (name, collection) in &config.collections {
        let list = &mut full["properties"][name];
        list["maxItems"] = json!(collection.limit);
        list["description"] = json!("IDs must be unique within this collection on this record.");
        let props = &mut list["items"]["properties"];
        props["id"] = key(None);
        for (field, target) in &collection.refs {
            let reference = &mut props[field];
            if reference.get("anyOf").is_some() {
                reference["anyOf"][0] = key(None);
            } else {
                *reference = key(None);
            }
            reference["x-aiv-ref"] = json!(target);
        }
    }
    let key = key(config.owned);
    let access = app.gate.as_ref().unwrap();
    let views: Vec<_> = ["member", "editor", "owner"]
        .into_iter()
        .filter(|role| config.owned.is_none() || *role == "owner")
        .map(|role| {
            let mut props = full["properties"].clone();
            props
                .as_object_mut()
                .unwrap()
                .retain(|field, _| access.can_read(role, field));
            let mut view = object(props);
            view["x-aiv-role"] = json!(role);
            view
        })
        .collect();
    let min = u64::from(config.owned.is_some());
    let write = object(json!({"id":id(),"version":version(min),"value":full}));
    let mut updated = revision();
    updated["minimum"] = json!(min + 1);
    let mut doc = json!({
        "openapi":"3.1.1","info":{"title":format!("Aiv {base}"),"version":env!("CARGO_PKG_VERSION")},
        "components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},
        "security":[{"bearer":[]}],
        "paths":{(&path):{
            "get":operation(Some(&key),None,snapshot(&key,json!({"anyOf":views}))),
            "put":operation(Some(&key),Some(write),receipt(&key, updated))
        }}
    });
    if access.policy.publish.is_some() {
        let request = object(json!({"id":id(),"version":version(1)}));
        doc["paths"][format!("{path}/publish")] =
            json!({"post":operation(Some(&key),Some(request),receipt(&key, revision()))});
    }
    if config.collection {
        doc["paths"][base] = json!({"get":collection(&key, config.owned)});
    }
    if let Some(quota) = config.owned {
        let create = object(json!({"id":id(),"value":full}));
        let mut post = operation(
            None,
            Some(create),
            receipt(&key, json!({"type":"integer","const":1})),
        );
        post["description"] = json!(
            "Create a private record with a host-assigned key. Request IDs are unique per owner across POST and PUT. Repeat the same request to recover its receipt while authorized."
        );
        post["x-aiv-owner-quota"] = json!(quota);
        doc["paths"][base]["post"] = post;
        doc["paths"][&path]["put"]["description"] = json!(
            "Update an existing private record using its current positive version. Request IDs share the owner's creation and update scope."
        );
    }
    if !config.collections.is_empty() {
        related_paths(&mut doc["paths"], &path, &key, &full, config, access);
        if config.collections.values().any(|c| c.write == "editor") {
            doc["x-aiv-record-limits"] = json!({
                "editor_visible_json_bytes": 511 * 1024,
                "owner_only_json_bytes": 511 * 1024
            });
        }
    }
    doc
}
