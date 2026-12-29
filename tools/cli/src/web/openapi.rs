//! Render only closed types accepted by the wire codec. The operator can
//! export this document offline without starting a server or opening a key.
use super::{
    COLLECTION_DEFAULT, COLLECTION_MAX, Checked, EDIT_WINDOW, ROOM_MAX_PEERS, ROOM_TTL_SECONDS, Ty,
    Web, fields,
};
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
    if let Some(kind) = crate::kinds::key_of(ty) {
        let mut own = key(None);
        own["x-aiv-key-of"] = json!(kind);
        return own;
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

pub(super) fn revision() -> Value {
    json!({"type":"integer","minimum":1,"maximum":i64::MAX})
}

// People in the database have a version for the fields they see. The HTTP host
// accepts exactly representable JavaScript integers. Zero starts an operator's record.
fn view_version(min: u64) -> Value {
    json!({
        "type":"integer","minimum":min,"maximum":(1_u64 << 53) - 1,
        "description":"Return the exact version for this record and role. A write can leave it unchanged."
    })
}

fn snapshot(key: &Value, value: Value) -> Value {
    object(json!({"key":key,"version":revision(),"value":value}))
}

fn receipt(key: &Value, version: Value) -> Value {
    object(json!({"commit":{"const":true},"id":id(),"key":key,"version":version}))
}

pub(super) fn key(owned: Option<u32>) -> Value {
    if let Some(quota) = owned {
        // With more records than slots the people are in the database, and a key ends in 01.
        let last = if quota > super::OWNED_IN_FILE {
            1
        } else {
            quota
        };
        let slots = (1..=last)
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

/// An address that also answers whoever has no role, with what everybody may read.
fn opened(op: &mut Value, says: &str) {
    op["security"] = json!([{}, {"bearer":[]}]);
    op["description"] = json!(says);
}

const OPEN: &str = "A caller without a role on the record gets the fields that everybody may read, if everybody may see it. That needs no token. A token that nobody has is denied.";

/// `most` is how many records the caller can have, if nobody shares one. A position is a key in a
/// list of keys that an operator has chosen, and says nothing in every other one.
fn collection(record_key: &Value, most: Option<u32>, place: bool, version: &Value) -> Value {
    let item = object(json!({"key":record_key,"version":version}));
    let max = most.map_or(COLLECTION_MAX, |most| most as usize).min(COLLECTION_MAX);
    let (next, order, after) = if place {
        (
            id(),
            "in a fixed order",
            "Send back the value of next as it is. It gives the records after that page.",
        )
    } else {
        (
            record_key.clone(),
            "in ascending key byte order",
            "Return keys strictly greater than this literal key.",
        )
    };
    let page = object(json!({
        "items":{"type":"array","maxItems":max,"items":item},
        "next":{"anyOf":[next,{"type":"null"}],
            "description":"Where the next page starts when more results exist, otherwise null."}
    }));
    let mut op = operation(None, None, page);
    op["description"] = json!(format!(
        "List existing records readable by the caller {order}. Each page checks current grants. Omit the body and use each query parameter at most once."
    ));
    op["parameters"] = Value::Array(page_parameters(key(None), after));
    op
}

/// Who has a record, and the change of a role. Only a caller who may share sees it.
fn people(record: &Value, role: &str) -> Value {
    let person = id();
    let item = object(json!({"person":person,"role":{"enum":["owner","editor","member"]}}));
    let page = object(json!({
        "items":{"type":"array","maxItems":COLLECTION_MAX,"items":item},
        "next":{"anyOf":[id(),{"type":"null"}],
            "description":"Where the next page starts when more results exist, otherwise null."}
    }));
    let mut get = operation(Some(record), None, page);
    get["description"] = json!("List the people who have a role on this record, in a fixed order.");
    get["parameters"]
        .as_array_mut()
        .unwrap()
        .extend(page_parameters(
            id(),
            "Send back the value of next as it is. It gives the people after that page.",
        ));
    let given = json!({"enum":["editor","member","none"]});
    let body = object(json!({"person":person,"role":given}));
    let mut post = operation(
        Some(record),
        Some(body),
        object(json!({"key":record,"person":person,"role":given})),
    );
    post["description"] = json!(
        "Give a person a role on this record, or take it back with none. The caller gives only roles below their own. A caller who is not the owner can always give up their own role with none. The answer is the same for a name that the service does not know. Repeating a request changes nothing."
    );
    for op in [&mut get, &mut post] {
        op["x-aiv-share"] = json!(role);
    }
    json!({"get":get,"post":post})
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

fn item_operation(parent: &Value, reader: &str, body: Option<Value>, answer: Value) -> Value {
    let mut op = operation(Some(parent), body, answer);
    op["x-aiv-read"] = json!(reader);
    op["parameters"]
        .as_array_mut()
        .unwrap()
        .push(json!({"in":"path","name":"item","required":true,"schema":key(None)}));
    op
}

fn room_paths(paths: &mut Value, route: &str, parent: &Value, reader: &str, document: bool) {
    let peer = json!({"type":"string","pattern":"^[0-9a-f]{64}$"});
    let coordinate = json!({"type":"integer","minimum":-1_000_000,"maximum":1_000_000});
    let point = object(json!({"x":coordinate,"y":coordinate}));
    let cursor = json!({"anyOf":[point,{"type":"null"}]});
    let participant = object(json!({"peer":peer,"cursor":cursor}));
    let presence = object(json!({
        "key":parent,"version":revision(),"self":peer,
        "peers":{"type":"array","maxItems":ROOM_MAX_PEERS,"items":participant}
    }));
    let mut get = item_operation(parent, reader, None, presence.clone());
    get["description"] = json!("Show one peer per actor with their latest cursor across sessions.");
    let mut update = object(json!({"cursor":cursor}));
    let mut leave = object(json!({"leave":{"const":true}}));
    // Both operations accept an optional tab identifier. Keep it out of
    // the required fields, responses and event stream.
    for variant in [&mut update, &mut leave] {
        variant["properties"]["session"] = key(None);
    }
    let body = json!({"oneOf":[update, leave]});
    let reply = object(json!({"key":parent,"version":revision(),"peer":peer}));
    let mut post = item_operation(parent, reader, Some(body), reply);
    post["responses"]["503"]["description"] =
        json!("Room, peer or tab capacity reached. Retry after a lease expires.");
    post["description"] = json!(format!(
        "Readers can join or refresh presence for {ROOM_TTL_SECONDS} seconds with a cursor or null, or leave the room. Give each tab a distinct session key to leave independently. Presence does not update the record."
    ));
    for op in [&mut get, &mut post] {
        op["responses"]["405"]["headers"]["Allow"]["schema"] =
            json!({"type":"string","const":"GET, POST"});
    }
    // OpenAPI 3.1 describes the event stream as text. Publish the exact
    // schema for each JSON data field alongside the wire representation.
    let mut events = item_operation(parent, reader, None, Value::Null);
    events["responses"]["503"]["description"] =
        json!("Stream capacity reached or room service unavailable. Reconnect with backoff.");
    events["responses"]["405"]["headers"]["Allow"]["schema"] =
        json!({"type":"string","const":"GET"});
    events["responses"]["200"] = json!({
        "description":"Server-sent events named snapshot. Each data field is the JSON response from GET presence.",
        "content":{"text/event-stream":{
            "schema":{"type":"string"},"x-aiv-event":"snapshot","x-aiv-data-schema":presence
        }}
    });
    if document {
        for op in [&mut get, &mut post, &mut events] {
            op["x-aiv-revision-scope"] = json!("document");
        }
    }
    paths[format!("{route}/{{item}}/presence")] = json!({"get":get,"post":post});
    paths[format!("{route}/{{item}}/events")] = json!({"get":events});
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
    let mut get = item_operation(parent, reader, None, page);
    get["description"] = json!(
        "List visible references to an existing item within this record in ascending byte order of the complete collection.field.id cursor. Omit the body. Only limit and after are accepted, each at most once."
    );
    get["parameters"].as_array_mut().unwrap().extend(page_parameters(
        cursor, "Return references strictly after this literal collection.field.id cursor. The ID may contain dots."
    ));
    get
}

fn reader(web: &Web, access: &crate::access::Gate, name: &str) -> &'static str {
    ["member", "editor", "owner"]
        .into_iter()
        .find(|role| (web.owned.is_none() || *role == "owner") && access.can_read(role, name))
        .unwrap()
}

// Generate changes from the same closed lists that can be read at the
// selected revision boundary. A document has no operations on sibling lists.
fn batch(web: &Web, record: &Value, min: u64) -> (Value, bool) {
    let item_id = key(None);
    let mut changes = Vec::new();
    let mut has_edits = false;
    for (name, collection) in &web.collections {
        let Some(list) = record["properties"].get(name) else {
            continue;
        };
        let item = &list["items"];
        for (action, schema) in [("put", item), ("remove", &item_id)] {
            let mut change = object(json!({"collection":{"const":name}, (action):schema}));
            change["x-aiv-write"] = json!(collection.write);
            changes.push(change);
        }
        // An ID-only record can have a room but no editable fields.
        if !web.collaborate.is_empty() && item["properties"].as_object().unwrap().len() > 1 {
            has_edits = true;
            let mut props = item["properties"].clone();
            props.as_object_mut().unwrap().remove("id");
            let set = json!({
                "type":"object","properties":props,"additionalProperties":false,"minProperties":1
            });
            let mut edit = object(json!({"collection":{"const":name},"edit":item_id,"set":set}));
            edit["x-aiv-write"] = json!(collection.write);
            changes.push(edit);
        }
    }
    let body = object(json!({
        "id":id(),"version":version(min),
        "changes":{"type":"array","minItems":1,"maxItems":64,"items":{"oneOf":changes}}
    }));
    (body, has_edits)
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
    for (name, collection) in &web.collections {
        let route = format!("{path}/{name}");
        let reader = reader(web, access, name);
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

        let get = item_operation(parent, reader, None, snapshot(parent, item.clone()));
        paths[format!("{route}/{{item}}")] = json!({"get":get});
        paths[format!("{route}/{{item}}/references")] = json!({"get":references(parent, reader)});
        if web.collaborate.contains(name) {
            room_paths(paths, &route, parent, reader, false);
        }
    }
    let (body, has_edits) = batch(web, full, 1);
    let mut updated = revision();
    updated["minimum"] = json!(2);
    let mut post = operation(Some(parent), Some(body), receipt(parent, updated));
    post["description"] = json!(
        "Apply all changes to one existing record at its current version. Put a complete item or remove an existing item by ID. Use each collection and ID pair at most once. Every reference must resolve within the resulting record."
    );
    if has_edits {
        post["description"] = json!(format!(
            "Put, remove or edit items atomically. Use each collection and ID pair once at most. All references must resolve in the result. For edits, set one or more complete fields except id. Only batches consisting entirely of edits can rebase across up to {EDIT_WINDOW} revisions. All other batches require the current record version."
        ));
        post["x-aiv-edit-window"] = json!(EDIT_WINDOW);
        let conflict = object(json!({"error":{"const":"conflict"},"version":revision()}));
        post["responses"]["409"] = json!({
            "description":"Edit conflict. Read the latest item, merge the intended changes and submit the result at the new parent version.",
            "content":{"application/json":{"schema":conflict,"example":{"error":"conflict","version":9}}}
        });
    }
    post["x-aiv-request-scope"] = json!(if web.owned.is_some() {
        "per_owner"
    } else {
        "per_actor_and_record"
    });
    paths[format!("{path}/changes")] = json!({"post":post});
}

fn document_list(parent: &Value, reader: &str, limit: u16) -> Value {
    let item = object(json!({"id":key(None),"version":revision()}));
    let page = object(json!({
        "items":{"type":"array","maxItems":COLLECTION_MAX.min(usize::from(limit)),"items":item},
        "next":{"anyOf":[key(None),{"type":"null"}]}
    }));
    let mut list = operation(Some(parent), None, page);
    list["x-aiv-read"] = json!(reader);
    list["x-aiv-document-limit"] = json!(limit);
    list["description"] = json!(
        "List active documents in ascending ID byte order. Each item reports its own version. Use the last returned ID in next to request the next page."
    );
    list["parameters"]
        .as_array_mut()
        .unwrap()
        .extend(key_parameters());
    list
}

fn document_references(parent: &Value, reader: &str) -> Value {
    let name = json!({"type":"string","pattern":"^[a-z][a-z0-9_]{0,63}$"});
    let cursor =
        json!({"type":"string","pattern":"^[A-Za-z0-9_-]+$","minLength":12,"maxLength":604});
    let usage = object(json!({
        "document":name,"item":key(None),"collection":name,"field":name,"id":key(None)
    }));
    // The total of the visible index revisions may exceed a single counter.
    let page = object(json!({
        "key":parent,"version":{"type":"integer","minimum":0},
        "items":{"type":"array","maxItems":COLLECTION_MAX,"items":usage},
        "next":{"anyOf":[cursor,{"type":"null"}]}
    }));
    let mut get = item_operation(parent, reader, None, page);
    get["x-aiv-revision-scope"] = json!("references");
    get["description"] = json!(format!(
        "List visible inbound references from other documents in this project. The version belongs to the visible reference index. Read the source document using document and item. The collection, id and field identify its referring value. Each source root collection can contribute up to {} references to this target.",
        super::DOCUMENT_MAX_USES
    ));
    get["parameters"]
        .as_array_mut()
        .unwrap()
        .extend(page_parameters(
            cursor,
            "Use the opaque cursor returned in next, encoded as unpadded URL-safe base64.",
        ));
    get
}

fn document_record(web: &Web, full: &Value, root: &str) -> Value {
    let mut fields = json!({});
    for (name, collection) in &web.collections {
        if collection.document_root(name) != root {
            continue;
        }
        let mut list = full["properties"][name].clone();
        if let Some(field) = &collection.within {
            list["x-aiv-within"] = json!(field);
            list["description"] = json!(format!(
                "Each {field} must match the document ID. Item IDs are unique in this document's {name} list."
            ));
        } else {
            list["minItems"] = json!(1);
            list["maxItems"] = json!(1);
            list["description"] = json!("One root item with the ID from the path.");
        }
        fields[name] = list;
    }
    object(fields)
}

fn document_changes(web: &Web, parent: &Value, reader: &str, root: &str, record: &Value) -> Value {
    let (mut body, has_edits) = batch(web, record, 0);
    // At creation all lists start empty. Require exactly one root and
    // prevent the client from editing or removing a nonexistent item.
    body["if"] = json!({"properties":{"version":{"const":0}}});
    body["then"] = json!({"properties":{"changes":{
        "items":{"required":["put"]},
        "contains":{"properties":{"collection":{"const":root}}},
        "minContains":1,"maxContains":1
    }}});
    let mut post = item_operation(parent, reader, Some(body), receipt(parent, revision()));
    post["x-aiv-write"] = json!(web.collections[root].write);
    post["x-aiv-request-scope"] = json!("per_actor_project_and_document");
    post["x-aiv-max-changed-targets"] = json!(super::DOCUMENT_MAX_TARGETS);
    post["x-aiv-max-uses-per-source-root"] = json!(super::DOCUMENT_MAX_USES);
    post["x-aiv-revision-scope"] = json!("document");
    let mut description = format!(
        "Apply one atomic batch to this document. To create it, use version 0 and put one {root} item matching the path ID. For later writes use the current document version. Use each collection and ID pair at most once. Removing the root requires an empty result and no inbound references. Removed document IDs stay retired."
    );
    if has_edits {
        post["x-aiv-edit-window"] = json!(EDIT_WINDOW);
        description.push_str(&format!(
            " An edit-only batch may rebase across up to {EDIT_WINDOW} document revisions if each selected field remained unchanged."
        ));
    }
    post["description"] = json!(description);
    let mut version = revision();
    version["minimum"] = json!(0);
    let conflict = object(json!({"error":{"const":"conflict"},"version":version}));
    post["responses"]["409"] = json!({
        "description":"Document version conflict. Reconcile the draft with this document's current state.",
        "content":{"application/json":{"schema":conflict}}
    });
    post
}

fn document_paths(
    paths: &mut Value,
    path: &str,
    parent: &Value,
    full: &Value,
    web: &Web,
    access: &crate::access::Gate,
) {
    for root in &web.documents {
        let route = format!("{path}/{root}");
        let detail = format!("{route}/{{item}}");
        let reader = reader(web, access, root);
        let list = document_list(parent, reader, web.collections[root].limit);
        paths[&route] = json!({"get":list});

        let record = document_record(web, full, root);
        let post = document_changes(web, parent, reader, root, &record);
        paths[format!("{detail}/changes")] = json!({"post":post});
        let mut get = item_operation(parent, reader, None, snapshot(parent, record));
        get["x-aiv-revision-scope"] = json!("document");
        get["description"] = json!("Read this document's lists and independent version.");
        paths[&detail] = json!({"get":get});
        paths[format!("{detail}/references")] = json!({"get":document_references(parent, reader)});

        if web.collaborate.contains(root) {
            room_paths(paths, &route, parent, reader, true);
        }
    }
}

pub(super) fn query(
    app: &Checked,
    body: &Ty,
    answer: &Ty,
    rejected: Option<&Ty>,
    key: Value,
    version: Value,
) -> Value {
    let mut op = operation(
        Some(&key),
        Some(schema(app, body)),
        object(json!({"key":key,"version":version,"value":schema(app, answer)})),
    );
    if let Some(reason) = rejected {
        let error = object(json!({"key":key,"version":version,
            "error":schema(app,reason)}));
        op["responses"]["422"] = json!({"description":"Domain rejection","content":{"application/json":{"schema":error}}});
    }
    op
}

pub(super) fn record_paths(
    app: &Checked,
    paths: &mut Value,
    base: &str,
    family: &str,
    role: &str,
    item: &Ty,
    inputs: &std::collections::BTreeMap<&str, super::records::Request>,
) {
    let path = format!("{base}/{{key}}/{family}");
    let parent = project_key();
    let record = json!({"type":"string","pattern":"^[1-9][0-9]{0,38}$",
        "description":"Host-assigned positive unsigned 128-bit integer, in canonical decimal form."});
    let created = json!({"type":"integer","description":"Creation time in Unix seconds."});
    let metadata =
        json!({"key":record,"created":created,"position":revision(),"version":revision()});
    let mut snapshot = metadata.clone();
    snapshot["value"] = schema(app, item);
    let mut receipt = metadata.clone();
    receipt["commit"] = json!({"const":true});
    receipt["id"] = id();
    let receipt = object(receipt);
    let batch = |item: &Value| json!({"type":"array","minItems":1,"maxItems":512,"items":item});
    let multiple =
        object(json!({"commit":{"const":true},"id":id(),"items":batch(&object(metadata))}));
    let route = |body: Option<Value>, answer: Value, by_id: bool| {
        let mut op = operation(Some(&parent), body, answer);
        op["x-aiv-read"] = json!(role);
        if by_id {
            op["parameters"].as_array_mut().unwrap().push(json!({
                "in":"path","name":"record","required":true,"schema":record
            }));
        }
        if op.get("requestBody").is_some() {
            op["x-aiv-write"] = json!(role);
            op["x-aiv-request-scope"] = json!("per_actor_and_project");
            op["description"] = json!(
                "All items commit together. Replay the same payload and request ID to recover the original receipt."
            );
        }
        op
    };
    paths[format!("{path}/{{record}}")]["get"] = route(None, object(snapshot), true);
    for (&name, command) in inputs {
        let input = schema(app, &command.input);
        if name == "create" {
            let one = object(json!({"id":id(),"input":input}));
            let many = object(json!({"id":id(),"items":batch(&input)}));
            paths[&path]["post"] = route(
                Some(json!({"oneOf":[one,many]})),
                json!({"oneOf":[receipt,multiple]}),
                false,
            );
        } else {
            let one = object(json!({"id":id(),"version":version(1),"input":input}));
            let row = object(json!({"key":record,"version":version(1),"input":input}));
            let many = object(json!({"id":id(),"items":batch(&row)}));
            let update = |body, response, by_id| {
                let mut op = route(Some(body), response, by_id);
                if let Some(requires) = command.requires {
                    op["x-aiv-requires"] = json!(requires);
                    let actor = match requires {
                        "author" => "the original author",
                        "other-actor" => "someone other than the original author",
                        _ => unreachable!("checked actor relation"),
                    };
                    op["description"] = json!(format!(
                        "For a new change the caller must be {actor} of each record. Other rules still apply. All items commit together. Retry the identical request to recover its receipt under current access."
                    ));
                }
                op
            };
            paths[format!("{path}/{{record}}/{name}")]["post"] = update(one, receipt.clone(), true);
            paths[format!("{path}/{name}")]["post"] = update(many, multiple.clone(), false);
        }
    }
}

fn project_key() -> Value {
    let mut parent = key(None);
    parent["not"] = json!({"anyOf":[{"enum":[".",".."]},{"pattern":"^r:"}]});
    parent
}

/// The addresses of every kind of a service whose people are in the database.
pub(crate) fn kinds(app: &Checked, kinds: &[crate::kinds::Kind]) -> Value {
    let mut paths = json!({});
    for kind in kinds {
        let Some(web) = &kind.served else { continue };
        let full = schema(app, &kind.ty);
        // An operator chooses the key of a record that nobody can create in the service.
        let own = match kind.grows() {
            true => json!({"type":"string","pattern":"^[0-9a-f]{32}$"}),
            false => key(None),
        };
        let one = format!("{}/{{key}}", web.base);
        // Without a record around, and if nobody can share one, only its owner has a role.
        let others = kind.within.is_some() || kind.share().is_some();
        let views: Vec<_> = ["public", "member", "editor", "owner"]
            .into_iter()
            .filter(|role| others || *role == "owner" || *role == "public")
            .filter(|role| kind.roles.keys().any(|field| kind.can_read(role, field)))
            .map(|role| {
                let mut props = full["properties"].clone();
                props.as_object_mut().unwrap().retain(|field, _| kind.can_read(role, field));
                let mut view = object(props);
                view["x-aiv-role"] = json!(role);
                view
            })
            .collect();
        // Whoever changes a record sends the fields that they read.
        let blind = kind.write == "editor" && kind.roles.keys().any(|field| !kind.can_read("editor", field));
        let whole = match blind {
            true => json!({"anyOf":views.iter().filter(|view| view["x-aiv-role"] == "editor" || view["x-aiv-role"] == "owner").collect::<Vec<_>>()}),
            false => full.clone(),
        };
        let asks = |own: &crate::kinds::Operation, base: Value| {
            let mut body = base;
            if let Some(input) = &own.input {
                body["input"] = schema(app, input);
            }
            object(body)
        };
        if web.list {
            let mut list = collection(&own, web.owned.filter(|_| !others), true, &view_version(1));
            if let Some((_, above)) = &kind.within {
                list["parameters"].as_array_mut().unwrap().push(json!({
                    "in":"query","name":"within","allowReserved":true,"schema":key(None),"x-aiv-key-of":above,
                    "description":format!("The key of a {above}. The list has the records in it on which the caller has a role. Without it the caller gets those that they own.")
                }));
            }
            if kind.open() {
                list["parameters"].as_array_mut().unwrap().push(json!({
                    "in":"query","name":"public","allowReserved":true,"schema":{"const":"true"},
                    "description":"The records that everybody may see, the same for every caller. That needs no token."
                }));
                list["security"] = json!([{}, {"bearer":[]}]);
            }
            paths[&web.base]["get"] = list;
        }
        if kind.grows() {
            let body = match kind.operations.get("create") {
                Some(own) => asks(own, json!({"id":id()})),
                None => object(json!({"id":id(),"value":full})),
            };
            let mut post = operation(None, Some(body), receipt(&own, json!({"type":"integer","const":1})));
            post["description"] = json!(
                "Create a record. A request ID belongs to the caller. Repeat the same request to recover its receipt."
            );
            if let Some(most) = web.owned {
                post["x-aiv-owner-quota"] = json!(most);
            }
            paths[&web.base]["post"] = post;
        }
        let read = object(json!({"key":own,"version":view_version(1),"value":{"anyOf":views}}));
        let mut get = operation(Some(&own), None, read);
        if kind.open() {
            opened(&mut get, OPEN);
        }
        paths[&one]["get"] = get;
        let changed = |body: Value| {
            let mut change = operation(Some(&own), Some(body), receipt(&own, view_version(1)));
            change["x-aiv-write"] = json!(kind.write);
            change["x-aiv-request-scope"] = json!("per_person_and_record");
            change
        };
        if !kind.operated() || !kind.grows() {
            let start = if kind.operated() {
                json!({"type":"integer","const":0})
            } else {
                view_version(u64::from(kind.grows()))
            };
            paths[&one]["put"] = changed(object(json!({"id":id(),"version":start,"value":whole})));
        }
        for (name, ask) in kind.operations.iter().filter(|(name, _)| *name != "create") {
            let mut post = changed(asks(ask, json!({"id":id(),"version":view_version(1)})));
            post["x-aiv-operation"] = json!(ask.function);
            paths[format!("{one}/{name}")]["post"] = post;
        }
        if let Some(role) = kind.share() {
            paths[format!("{one}/people")] = people(&own, role);
        }
        for (name, function) in &web.post {
            if let Ok(ask) = super::asked(app, name, function, web.reads.get(name), &|_, _| true) {
                let mut post = query(app, &ask.body, &ask.answer, ask.rejected.as_ref(), own.clone(), view_version(1));
                post["x-aiv-operation"] = json!(function);
                paths[format!("{one}/{name}")]["post"] = post;
            }
        }
    }
    let first = kinds.iter().find_map(|kind| kind.served.as_ref()).map_or("", |web| &web.base);
    json!({
        "openapi":"3.1.1","info":{"title":format!("Aiv {first}"),"version":env!("CARGO_PKG_VERSION")},
        "components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},
        "security":[{"bearer":[]}],
        "paths":paths
    })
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
    let key = if config.records.is_empty() {
        key(config.owned)
    } else {
        project_key()
    };
    let access = app.gate.as_ref().unwrap();
    let documents = !config.documents.is_empty();
    let mut paths = json!({});
    if documents {
        document_paths(&mut paths, &path, &key, &full, config, access);
        // The host supplies the empty lists for the metadata vote.
        let mut metadata = full["properties"].take();
        metadata
            .as_object_mut()
            .unwrap()
            .retain(|name, _| !config.collections.contains_key(name));
        full = object(metadata);
    }
    let open = access.can_open();
    let views: Vec<_> = ["public", "member", "editor", "owner"]
        .into_iter()
        .filter(|role| match *role {
            "public" => open,
            role => config.owned.is_none() || role == "owner",
        })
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
    let mut write = object(json!({"id":id(),"version":version(min),"value":full}));
    let mut read = snapshot(&key, json!({"anyOf":views}));
    let mut updated = revision();
    // With reader counts the first edit can leave the value and the version at 1.
    if access.related.is_some() {
        updated["minimum"] = json!(min + 1);
    }
    if documents {
        write["properties"]["version"] = json!({"type":"integer","const":0});
        updated = json!({"type":"integer","const":1});
        read["properties"]["version"] = updated.clone();
    }
    if config.collection {
        paths[base] =
            json!({"get":collection(&key, config.owned, config.owned.is_some(), &read["properties"]["version"])});
    }
    paths[&path] = json!({
        "get":operation(Some(&key),None,read),
        "put":operation(Some(&key),Some(write),receipt(&key, updated))
    });
    let mut doc = json!({
        "openapi":"3.1.1","info":{"title":format!("Aiv {base}"),"version":env!("CARGO_PKG_VERSION")},
        "components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},
        "security":[{"bearer":[]}],
        "paths":paths
    });
    if access.policy.publish.is_some() {
        let request = object(json!({"id":id(),"version":version(1)}));
        doc["paths"][format!("{path}/publish")] =
            json!({"post":operation(Some(&key),Some(request),receipt(&key, revision()))});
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
    if documents {
        let project = &mut doc["paths"][&path];
        project["get"]["description"] =
            json!("Read the authorized project metadata. Read each document at its own path.");
        project["put"]["description"] = json!(
            "Create immutable project metadata as owner at version 0. Omit all collection fields."
        );
        project["put"]["x-aiv-write"] = json!("owner");
        project["put"]["x-aiv-request-scope"] = json!("per_actor_and_record");
        for methods in doc["paths"].as_object_mut().unwrap().values_mut() {
            let methods = methods.as_object_mut().unwrap();
            let allowed = methods
                .keys()
                .map(|name| name.to_ascii_uppercase())
                .collect::<Vec<_>>()
                .join(", ");
            for op in methods.values_mut() {
                op["responses"]["405"]["headers"]["Allow"]["schema"]["const"] = json!(allowed);
            }
        }
    } else if !config.collections.is_empty() {
        related_paths(&mut doc["paths"], &path, &key, &full, config, access);
    }
    if config.collections.values().any(|c| c.write == "editor") {
        let limits = json!({
            "editor_visible_json_bytes": 511 * 1024,
            "owner_only_json_bytes": 511 * 1024
        });
        if documents {
            doc["paths"][&path]["put"]["x-aiv-record-limits"] = limits;
        } else {
            doc["x-aiv-record-limits"] = limits;
        }
    }
    if open {
        opened(&mut doc["paths"][&path]["get"], OPEN);
    }
    doc
}
