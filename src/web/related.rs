//! A collection is a list on the one typed transaction record. The manifest
//! selects relationships, never a second copy of the item schema.
use super::{Checked, Diagnostic, Ty, Web, fields, invalid, runtime, segment, typed_vote};
use aiv_core::type_::PRELUDE_MODULE_NAME;
use std::collections::BTreeMap;

fn builtin<'a>(ty: &'a Ty, name: &str) -> Option<&'a [Ty]> {
    match ty {
        Ty::Named(_, m, t, args) if m == PRELUDE_MODULE_NAME && t == name => Some(args),
        _ => None,
    }
}

fn string(ty: &Ty) -> bool {
    matches!(builtin(ty, "String"), Some([]))
}

fn reference(ty: &Ty) -> bool {
    string(ty)
        || matches!(builtin(ty, "Result"), Some([value, nil])
            if string(value) && matches!(builtin(nil, "Nil"), Some([])))
}

pub(super) fn check(
    app: &Checked,
    state: &BTreeMap<String, Ty>,
    web: &Web,
) -> Result<Option<String>, Diagnostic> {
    if web.collections.is_empty() {
        return Ok(None);
    }
    let gate = app.gate.as_ref().unwrap();
    if gate.policy.publish.is_some() || !gate.exposed.is_empty() {
        return Err(invalid(
            "Related collections cannot use publication approvals or plaintext SQL fields (Exp).",
        ));
    }
    if web.post.contains_key("changes") {
        return Err(invalid("Reserve changes for collection writes."));
    }
    let mut structure = BTreeMap::new();
    for (name, collection) in &web.collections {
        if !segment(name)
            || matches!(name.as_str(), "changes" | "publish")
            || web.post.contains_key(name)
        {
            return Err(invalid(
                "Use a lowercase collection name of up to 64 characters. Reserve changes, publish and all POST query names.",
            ));
        }
        if !(1..=256).contains(&collection.limit) {
            return Err(invalid(format!(
                "Set web.collections.{name}.limit to 1 through 256."
            )));
        }
        let Some([item]) = state.get(name).and_then(|t| builtin(t, "List")) else {
            return Err(invalid(format!(
                "Collection {name} requires a List of public records on the transaction record."
            )));
        };
        typed_vote::web_record(item, &app.modules)?;
        let item = fields(app, item);
        if !item.get("id").is_some_and(string) {
            return Err(invalid(format!(
                "Each {name} item requires an id: String field."
            )));
        }
        if web.collaborate.contains(name) && !gate.can_read("editor", name) {
            return Err(invalid(format!(
                "Remove {name} from web.collaborate or explicitly grant member or editor read access in access.read. Owner-only fields cannot host rooms."
            )));
        }
        if !matches!(collection.write.as_str(), "owner" | "editor")
            || !gate.can_read(&collection.write, name)
            || (web.owned.is_some() && collection.write != "owner")
        {
            return Err(invalid(format!(
                "Collection {name} requires owner writes or an editor who can read the field. Use owner with web.owned."
            )));
        }
        for (field, target) in &collection.refs {
            if !segment(field)
                || matches!(field.as_str(), "id" | "limit" | "after")
                || !item.get(field).is_some_and(reference)
            {
                return Err(invalid(format!(
                    "Use a String or Result(String, Nil) field for each reference in {name}. Reserve id, limit and after."
                )));
            }
            let Some(destination) = web.collections.get(target) else {
                return Err(invalid(format!(
                    "Reference {name}.{field} requires a declared collection as its target."
                )));
            };
            if ["member", "editor"]
                .iter()
                .any(|role| gate.can_read(role, name) && !gate.can_read(role, target))
            {
                return Err(invalid(format!(
                    "Readers of {name}.{field} must also be able to read {target}."
                )));
            }
            // Refusing a delete would disclose the existence of an unseen reference.
            if destination.write == "editor" && !gate.can_read("editor", name) {
                return Err(invalid(format!(
                    "Editors who can remove {target} must be able to read referring collection {name}."
                )));
            }
        }
        structure.insert(name, (collection.limit, &collection.refs));
    }
    // The policy also binds write roles. Keep those out of the storage identity
    // so operators can revoke a write grant without migrating the record.
    let shape = serde_json::to_string(&structure).unwrap();
    Ok(Some(runtime::shape_id(&format!("aiv/related v1\n{shape}"))))
}

pub(super) fn dispatch(web: &Web) -> String {
    let entries = web
        .collections
        .iter()
        .map(|(name, collection)| {
            let refs = collection
                .refs
                .iter()
                .map(|(field, target)| format!("<<\"{field}\">> => <<\"{target}\">>"))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "<<\"{name}\">> => {{{},{},#{{{refs}}}}}",
                collection.limit, collection.write
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("web_collections() -> #{{{entries}}}.\n")
}
