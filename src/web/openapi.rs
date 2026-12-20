//! Render only closed types accepted by the wire codec. The operator can
//! export this document offline without starting a server or opening a key.
use super::{COLLECTION_DEFAULT, COLLECTION_MAX, Checked, Ty, fields};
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

fn id() -> Value {
    json!({"type":"string","pattern":"^[A-Za-z0-9._:-]{1,128}$"})
}

fn version(min: u64) -> Value {
    json!({"type":"integer","minimum":min,"maximum":i64::MAX - 1})
}

fn revision() -> Value {
    json!({"type":"integer","minimum":1,"maximum":i64::MAX})
}

fn snapshot(value: Value) -> Value {
    object(json!({"key":key(),"version":revision(),"value":value}))
}

fn key() -> Value {
    let mut value = id();
    value["not"] = json!({"enum":[".",".."]});
    value
}

fn operation(body: Option<Value>, answer: Value) -> Value {
    let mut op = json!({
        "parameters":[{"in":"path","name":"key","required":true,"schema":key()}],
        "responses":{
            "200":{"description":"Authorized result","content":{"application/json":{"schema":answer}}},
            "400":{"description":"Invalid request"},
            "403":{"description":"Request denied or grant unavailable"},
            "404":{"description":"No matching resource"},
            "405":{"description":"Unsupported method","headers":{"Allow":{"schema":{"type":"string"}}}},
            "503":{"description":"Query unavailable"}
        }
    });
    if let Some(schema) = body {
        op["requestBody"] =
            json!({"required":true,"content":{"application/json":{"schema":schema}}});
    }
    op
}

pub(super) fn collection() -> Value {
    let item = object(json!({"key":key(),"version":revision()}));
    let page = object(json!({
        "items":{"type":"array","maxItems":COLLECTION_MAX,"items":item},
        "next":{"anyOf":[key(),{"type":"null"}],
            "description":"Last returned key when more results exist, otherwise null."}
    }));
    let mut op = operation(None, page);
    op["description"] = json!(
        "List existing records readable by the caller in ascending key byte order. Each page checks current grants. Omit the body and use each query parameter at most once."
    );
    op["parameters"] = json!([
        {"in":"query","name":"limit","description":"Decimal digits without a sign or leading zeros.",
         "schema":{"type":"integer","minimum":1,"maximum":COLLECTION_MAX,"default":COLLECTION_DEFAULT}},
        {"in":"query","name":"after","allowReserved":true,
         "description":"Return keys strictly greater than this literal key.","schema":key()}
    ]);
    op
}

pub(super) fn query(app: &Checked, body: &Ty, answer: &Ty, rejected: Option<&Ty>) -> Value {
    let mut op = operation(Some(schema(app, body)), snapshot(schema(app, answer)));
    if let Some(reason) = rejected {
        let error = object(json!({"key":key(),"version":revision(),
            "error":schema(app,reason)}));
        op["responses"]["422"] = json!({"description":"Domain rejection","content":{"application/json":{"schema":error}}});
    }
    op
}

pub(super) fn resource(app: &Checked, state: &Ty, base: &str, publish: bool) -> Value {
    let path = format!("{base}/{{key}}");
    let full = schema(app, state);
    let access = app.gate.as_ref().unwrap();
    let views: Vec<_> = ["member", "editor", "owner"]
        .into_iter()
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
    let write = object(json!({"id":id(),"version":version(0),"value":full}));
    let receipt = object(json!({"commit":{"const":true},"id":id(),"key":key(),
        "version":revision()}));
    let mut doc = json!({
        "openapi":"3.1.1","info":{"title":format!("Aiv {base}"),"version":env!("CARGO_PKG_VERSION")},
        "components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},
        "security":[{"bearer":[]}],
        "paths":{(&path):{
            "get":operation(None,snapshot(json!({"anyOf":views}))),
            "put":operation(Some(write),receipt.clone())
        }}
    });
    if publish {
        let request = object(json!({"id":id(),"version":version(1)}));
        doc["paths"][format!("{path}/publish")] = json!({"post":operation(Some(request),receipt)});
    }
    doc
}
