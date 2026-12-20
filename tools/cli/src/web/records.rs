//! Bind child operations to nominal domain records and a host-owned context.
//! Only the signatures selected by this contract can write a child record.
mod authority;

use super::{
    Checked, Diagnostic, Ty, Web, backend, exported, fields, invalid, openapi, related::builtin,
    runtime, segment, typed_vote,
};
use aiv_transition::{Records, valid_name};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) struct Family {
    pub shape: String,
    pub report: Value,
    pub dispatch: String,
}

fn context_type(field: &str) -> Option<&'static str> {
    match field {
        "actor" | "author" | "key" => Some("String"),
        "now" | "created" | "position" => Some("Int"),
        _ => None,
    }
}

fn scalar(ty: &Ty, name: &str) -> bool {
    matches!(builtin(ty, name), Some([]))
}

// No default is inferred for an existing required field, and a nullable
// addition must be declared just as explicitly as a required addition.
fn additions(
    app: &Checked,
    item: &Ty,
    config: &Records,
) -> Result<BTreeMap<String, Value>, Diagnostic> {
    let attributes = fields(app, item);
    let mut defaults = BTreeMap::new();
    for field in &config.nullable {
        if attributes
            .get(field)
            .and_then(|ty| builtin(ty, "Result"))
            .is_none()
            || defaults.insert(field.clone(), Value::Null).is_some()
        {
            return Err(invalid(
                "List each added Result(T, Nil) field once in nullable.",
            ));
        }
    }
    for (field, value) in &config.defaults {
        let matches = attributes.get(field).is_some_and(|ty| {
            (scalar(ty, "Int") && value.is_integer())
                || (scalar(ty, "Bool") && value.is_bool())
                || (scalar(ty, "String") && value.is_str())
        });
        if !matches {
            return Err(invalid(
                "Give each added required field a matching Int, Bool or String in defaults.",
            ));
        }
        defaults.insert(field.clone(), json!(value));
    }
    if defaults.len() == attributes.len() {
        return Err(invalid("Keep at least one original field in the record."));
    }
    Ok(defaults)
}

pub(super) struct Request {
    pub input: Ty,
    // Optional evidence for the caller. Never part of admission or storage.
    pub requires: Option<&'static str>,
}

struct Handler {
    request: Request,
    context: Vec<String>,
    item: Ty,
    code: String,
}

fn handler(
    app: &Checked,
    parent: &Ty,
    name: &str,
    operation: &str,
    prior: Option<&Ty>,
) -> Result<Handler, Diagnostic> {
    let signature = || {
        let args = if prior.is_some() {
            "context, parent, old, input"
        } else {
            "context, parent, input"
        };
        invalid(format!(
            "Record operation {name} requires an exported pure ({args}) -> Result(Item, Nil) with the same parent and item types."
        ))
    };
    let (module, function) = operation.split_once('.').ok_or_else(signature)?;
    if !valid_name(module)
        || !valid_name(function)
        || function.contains('/')
        || !app.effects.get(operation).is_some_and(|row| row.is_empty())
    {
        return Err(signature());
    }
    let fun = exported(app, module, function).ok_or_else(signature)?;
    let args: Vec<_> = fun
        .arguments
        .iter()
        .map(|arg| Ty::of(&arg.type_, &mut BTreeMap::new()))
        .collect();
    let (context, input, pattern, old) = match (&args[..], prior) {
        ([ctx, project, body], None) if project == parent => (ctx, body, "_", ""),
        ([ctx, project, prev, body], Some(item)) if project == parent && prev == item => {
            (ctx, body, "Old", "decode_record(rec_schema(), Old), ")
        }
        _ => return Err(signature()),
    };
    let output = Ty::of(&fun.return_type, &mut BTreeMap::new());
    let Some([item, nil]) = builtin(&output, "Result") else {
        return Err(signature());
    };
    if !scalar(nil, "Nil") || prior.is_some_and(|old| old != item) {
        return Err(signature());
    }
    let projection = typed_vote::web_record(context, &app.modules)?;
    let request = typed_vote::web_record(input, &app.modules)?;
    let selected = fields(app, context);
    if selected
        .iter()
        .any(|(field, ty)| !context_type(field).is_some_and(|name| scalar(ty, name)))
    {
        return Err(invalid(
            "Use only actor, author, key (String) and now, created, position (Int) in record context.",
        ));
    }
    if fields(app, input)
        .keys()
        .any(|field| context_type(field).is_some())
    {
        return Err(invalid("Keep host context fields out of client input."));
    }
    let target = aiv_core::erlang::escape_erlang_existing_name(function);
    let module = backend::beam_name(module);
    let code = format!(
        "rec_apply(<<\"{name}\">>, Ctx, Parent, {pattern}, Input) ->
    Context = web_project({projection}, Ctx),
    Project = decode_record(aiv_schema(), Parent),
    Body = decode_record({request}, Input),
    case '{module}':'{target}'(Context, Project, {old}Body) of
        {{ok,V}} -> web_encode(rec_schema(), V);
        {{error,nil}} -> throw(aiv_rejected)
    end;\n"
    );
    Ok(Handler {
        request: Request {
            input: input.clone(),
            requires: prior.and_then(|_| authority::relation(fun)),
        },
        context: selected.into_keys().collect(),
        item: item.clone(),
        code,
    })
}

pub(super) fn check(
    app: &Checked,
    web: &Web,
    parent: &Ty,
    rule: &str,
    spec: &mut Value,
) -> Result<Family, Diagnostic> {
    let (family, config) = web.records.first_key_value().unwrap();
    let gate = app.gate.as_ref().unwrap();
    if gate.policy.publish.is_some() || !gate.exposed.is_empty() {
        return Err(invalid(
            "Record operations cannot mix with publication or SQL exposure.",
        ));
    }
    if !segment(family) || matches!(family.as_str(), "changes" | "publish") {
        return Err(invalid(
            "Use a lowercase record family of up to 64 characters. Reserve changes and publish.",
        ));
    }
    let project = fields(app, parent);
    let role = &config.write;
    if !matches!(role.as_str(), "owner" | "editor")
        || project.keys().any(|k| !gate.can_read(role, k))
    {
        return Err(invalid(
            "Use owner or editor for record write. The writer must also be allowed to read every parent field used by the operation.",
        ));
    }
    if config
        .capacity
        .as_ref()
        .is_some_and(|field| !project.get(field).is_some_and(|t| scalar(t, "Int")))
    {
        return Err(invalid(
            "Record capacity must name an Int field of the parent.",
        ));
    }
    if config.update.len() > 32
        || config
            .update
            .iter()
            .any(|(name, handler)| !segment(name) || name == "create" || handler == &config.create)
    {
        return Err(invalid(
            "Use at most 32 named record updates. Reserve create for host allocation.",
        ));
    }
    let create = handler(app, parent, "create", &config.create, None)?;
    let item = &create.item;
    let schema = typed_vote::web_record(item, &app.modules)?;
    let defaults = additions(app, item, config)?;
    let capacity = config.capacity.as_deref().unwrap_or("");
    if let Some(units) = &config.units
        && (capacity.is_empty()
            || defaults.contains_key(units)
            || !fields(app, item)
                .get(units)
                .is_some_and(|ty| scalar(ty, "Int")))
    {
        return Err(invalid(
            "Record units require capacity on the parent and an original Int field on the child.",
        ));
    }
    let test_clock = config.test_clock;
    // Render constant bytes, never concatenate an application string literal
    // into the generated module. The decoder accepts only validated scalars.
    let bytes = serde_json::to_vec(&defaults).unwrap();
    if bytes.len() > 32768 {
        return Err(invalid("Keep the encoded record defaults within 32 KiB."));
    }
    let literal = bytes
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let mut dispatch = format!(
        "-define(AIV_RECORDS,true).
rec_family() -> <<\"{family}\">>.
rec_role() -> {role}.
rec_capacity() -> <<\"{capacity}\">>.
rec_test_clock() -> {test_clock}.
rec_rule() -> <<\"{rule}\">>.
rec_schema() -> {schema}.
rec_defaults() -> json:decode(<<{literal}>>).\n"
    );
    if let Some(units) = &config.units {
        // This name has already resolved to a field of the typed child.
        writeln!(dispatch, "-define(REC_UNITS, <<\"{units}\">>).").unwrap();
    }
    let mut calls = create.code;
    let mut operations = json!({"create":{"operation":config.create,"context":create.context}});
    let mut inputs = BTreeMap::from([("create", create.request)]);
    for (name, operation) in &config.update {
        let update = handler(app, parent, name, operation, Some(item))?;
        writeln!(dispatch, "rec_updatable(<<\"{name}\">>) -> true;").unwrap();
        calls.push_str(&update.code);
        operations[name] = json!({"operation":operation,"context":update.context});
        if let Some(requires) = update.request.requires {
            operations[name]["requires"] = json!(requires);
        }
        inputs.insert(name, update.request);
    }
    dispatch.push_str("rec_updatable(_) -> false.\n");
    dispatch.push_str(&calls);
    dispatch.push_str("rec_apply(_,_,_,_,_) -> throw(bad_record).\n");
    openapi::record_paths(
        app,
        &mut spec["paths"],
        &web.base,
        family,
        role,
        item,
        &inputs,
    );

    // Keep storage independent of the OpenAPI renderer and rule versions.
    let base = typed_vote::record_baseline(item, &app.modules, |k| defaults.contains_key(k))?;
    // Never reinterpret a count-only header as a weighted balance, even
    // when the parent and child types have exactly the same fields.
    let layout = match &config.units {
        None => json!(["aiv/records/v1", family, base]),
        Some(field) => json!(["aiv/records/units/v1", family, base, capacity, field]),
    };
    let shape = runtime::shape_id(&layout.to_string());
    let mut report = json!({family:{
        "write":role,"read":role,"capacity":config.capacity,"rule":rule,
        "operations":operations,"defaults":defaults,"max_batch":512,"test_clock":test_clock
    }});
    if let Some(units) = &config.units {
        report[family]["units"] = json!(units);
        spec["x-aiv-capacity"] = json!({
            "family":family, "parent":capacity, "sum":units, "scope":"project",
            "checked":"final_batch", "minimum":0, "maximum":i64::MAX
        });
    }
    Ok(Family {
        shape,
        report,
        dispatch,
    })
}
