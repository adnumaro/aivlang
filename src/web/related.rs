//! The manifest selects relationships and transaction boundaries. Item
//! schemas always come from the typed Aiv record.
use super::{Checked, Diagnostic, Ty, Web, fields, invalid, runtime, segment, typed_vote};
use aiv_core::type_::PRELUDE_MODULE_NAME;
use std::collections::BTreeMap;

pub(super) fn builtin<'a>(ty: &'a Ty, name: &str) -> Option<&'a [Ty]> {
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

// Root -> local collection -> required parent reference. The root's own
// reference is empty. Field names are checked before emitting host code.
type Documents = BTreeMap<String, BTreeMap<String, String>>;

// Collection -> required reference field and its target collection.
type RequiredLinks<'a> = BTreeMap<&'a str, Vec<(&'a str, &'a str)>>;

fn check_creation_order<'a>(
    name: &'a str,
    documents: &Documents,
    required: &mut RequiredLinks<'a>,
    path: &mut Vec<(&'a str, &'a str)>,
) -> Result<(), Diagnostic> {
    // A single batch can create a root and its children in any order.
    // Only a cycle that leaves this document needs an existing root.
    if let Some(members) = documents.get(name)
        && let Some(start) = path.iter().position(|(from, _)| *from == name)
        && path[start..]
            .iter()
            .any(|(from, _)| !members.contains_key(*from))
    {
        let links = path[start..]
            .iter()
            .map(|(name, field)| format!("{name}.{field}"))
            .collect::<Vec<_>>()
            .join(" -> ");
        return Err(invalid(format!(
            "Required document references form a cycle ({links} -> {name}). No document in the cycle can be created first. Make one reference nullable with Result(String, Nil) or use one shared revision."
        )));
    }
    // Only children reached from a root by required links have to exist
    // at creation. Follow their dependencies once, even in a local cycle.
    for (field, target) in required.remove(name).unwrap_or_default() {
        path.push((name, field));
        check_creation_order(target, documents, required, path)?;
        path.pop();
    }
    Ok(())
}

pub(super) struct Related {
    pub(super) shape: String,
    pub(super) documents: Documents,
}

// Keep document visibility uniform. A sole revision and a deletion conflict
// would otherwise leak changes to siblings with a stricter read role.
fn document_member(
    documents: &mut Documents,
    web: &Web,
    gate: &crate::access::Gate,
    name: &str,
    item: &BTreeMap<String, Ty>,
) -> Result<(), Diagnostic> {
    let collection = &web.collections[name];
    let mut within = collection.within.as_ref();
    if within.is_none() && !web.documents.is_empty() && !web.documents.contains(name) {
        // A nullable link cannot identify the owner of every row. Do not
        // choose between multiple possible owners using names or roles.
        let mut candidates = collection.refs.iter().filter_map(|(field, target)| {
            (web.documents.contains(target) && item.get(field).is_some_and(string)).then_some(field)
        });
        within = candidates.next();
        if candidates.next().is_some() {
            return Err(invalid(format!(
                "Several required references on {name} point to document roots. Set web.collections.{name}.within to the field that owns the item."
            )));
        }
    }
    let mut parent = name;
    if let Some(field) = within {
        if web.documents.is_empty() {
            return Err(invalid(format!(
                "Set web.documents before using web.collections.{name}.within or omit within for one shared revision."
            )));
        }
        if web.documents.contains(name) {
            return Err(invalid(format!(
                "Remove web.collections.{name}.within. A root in web.documents owns its own revision."
            )));
        }
        let Some(root) = collection
            .refs
            .get(field)
            .filter(|target| web.documents.contains(*target))
        else {
            return Err(invalid(format!(
                "Set web.collections.{name}.within to the name of a refs field pointing directly to a root in web.documents."
            )));
        };
        if !item.get(field).is_some_and(string) {
            return Err(invalid(format!(
                "web.collections.{name}.within requires a non-null String reference on the item."
            )));
        }
        parent = root;
        if collection.write != web.collections[root].write
            || ["member", "editor"]
                .iter()
                .any(|role| gate.can_read(role, name) != gate.can_read(role, root))
        {
            return Err(invalid(format!(
                "Use identical access.read and write roles for {name} and its document root {root}. Keep differently protected data in another document."
            )));
        }
    } else if !web.documents.is_empty() && !web.documents.contains(name) {
        return Err(invalid(format!(
            "Set web.collections.{name}.within to a reference field or declare {name} as a root in web.documents."
        )));
    }
    if !web.documents.is_empty() {
        documents
            .entry(parent.to_owned())
            .or_default()
            .insert(name.to_owned(), within.cloned().unwrap_or_default());
    }
    Ok(())
}

pub(super) fn check(
    app: &Checked,
    state: &BTreeMap<String, Ty>,
    web: &Web,
) -> Result<Option<Related>, Diagnostic> {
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
    if !web.documents.is_empty() {
        if !web.post.is_empty() {
            return Err(invalid(
                "Omit named web.queries and web.post for web.documents. A project view cannot select a document revision.",
            ));
        }
        for (field, ty) in state {
            if builtin(ty, "List").is_some() && !web.collections.contains_key(field) {
                return Err(invalid(format!(
                    "Declare the list {field} in web.collections. Each list must be a root in web.documents or belong to one through within."
                )));
            }
        }
    }
    let mut documents = Documents::new();
    let mut required = RequiredLinks::new();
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
        document_member(&mut documents, web, gate, name, &item)?;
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
            if !web.documents.is_empty() && name != target && string(&item[field]) {
                required.entry(name).or_default().push((field, target));
            }
        }
        structure.insert(name, (collection.limit, &collection.refs));
    }
    // The policy also binds write roles. Keep those out of the storage identity
    // so operators can revoke a write grant without migrating the record.
    let shape = if documents.is_empty() {
        let shape = serde_json::to_string(&structure).unwrap();
        runtime::shape_id(&format!("aiv/related v1\n{shape}"))
    } else {
        for members in documents.values() {
            for name in members.keys() {
                for (field, target) in &web.collections[name].refs {
                    if !web.documents.contains(target) && !members.contains_key(target) {
                        return Err(invalid(format!(
                            "Reference {name}.{field} points to a child of another document. Reference a document root or a list in the same document."
                        )));
                    }
                }
            }
        }
        for root in &web.documents {
            check_creation_order(root, &documents, &mut required, &mut Vec::new())?;
        }
        let shape = serde_json::to_string(&(structure, &documents)).unwrap();
        runtime::shape_id(&format!("aiv/documents v1\n{shape}"))
    };
    Ok(Some(Related { shape, documents }))
}

pub(super) fn document_dispatch(documents: &Documents) -> String {
    let entries = documents
        .iter()
        .map(|(root, members)| {
            let fields = members
                .iter()
                .map(|(name, reference)| format!("<<\"{name}\">> => <<\"{reference}\">>"))
                .collect::<Vec<_>>()
                .join(",");
            format!("<<\"{root}\">> => #{{{fields}}}")
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("web_documents() -> #{{{entries}}}.\n")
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
