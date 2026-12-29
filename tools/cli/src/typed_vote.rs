//! Derive a closed transport shape from the checked Aiv entry. The runtime
//! owns the id, revision and proposed write. Application code sees values.
use crate::{Diagnostic, operation::InterfaceType as Ty};
use aiv_core::{
    ast::{TypedFunction, TypedModule},
    strings::to_snake_case,
    type_::PRELUDE_MODULE_NAME,
};
use std::collections::{BTreeMap, BTreeSet};

const OPAQUE: &str =
    "Generic, external, private and opaque types have no transport representation.";

fn invalid(reason: &str) -> Diagnostic {
    Diagnostic::project("D004", format!("Typed transaction · {reason}"))
}

pub(crate) fn schema(
    f: &TypedFunction,
    modules: &BTreeMap<String, TypedModule>,
) -> Result<String, Diagnostic> {
    let args = &f.arguments;
    let ty = |i: usize| Ty::of(&args[i].type_, &mut BTreeMap::new());
    let next = ty(1);
    if !args[0].type_.is_string()
        || !args[2].type_.is_result()
        || !matches!(ty(2),Ty::Named(_,_,_,parts) if matches!(&parts[..], [t, Ty::Named(_,m,n,_)] if t==&next && m==PRELUDE_MODULE_NAME && n=="Nil"))
    {
        return Err(invalid(
            "Expected main(String, T, Result(T, Nil)) with the same nominal T.",
        ));
    }
    record(&next, modules, false)
}

pub(crate) fn predicate(
    f: &TypedFunction,
    modules: &BTreeMap<String, TypedModule>,
) -> Result<String, Diagnostic> {
    let input = Ty::of(&f.arguments[0].type_, &mut BTreeMap::new());
    record(&input, modules, false)
}

pub(crate) fn web_record(
    ty: &Ty,
    modules: &BTreeMap<String, TypedModule>,
) -> Result<String, Diagnostic> {
    record(ty, modules, true)
}

/// Any argument or result of a rule, with the same closed shapes as a request.
pub(crate) fn case_value(
    ty: &Ty,
    modules: &BTreeMap<String, TypedModule>,
) -> Result<String, Diagnostic> {
    shape(ty, modules, &mut 256, 0, true, None)
}

/// Generate the stored baseline only after validating the complete current
/// record. Omit additions at the root, never fields on nested records.
pub(crate) fn record_baseline(
    ty: &Ty,
    modules: &BTreeMap<String, TypedModule>,
    added: impl Fn(&str) -> bool,
) -> Result<String, Diagnostic> {
    shape(ty, modules, &mut 256, 0, true, Some(&added))
}

fn record(
    next: &Ty,
    modules: &BTreeMap<String, TypedModule>,
    round_trip: bool,
) -> Result<String, Diagnostic> {
    let body = shape(next, modules, &mut 256, 0, round_trip, None)?;
    if !body.starts_with("{record,") {
        return Err(invalid("T must be a non-empty public record."));
    }
    Ok(body)
}

fn shape(
    ty: &Ty,
    modules: &BTreeMap<String, TypedModule>,
    budget: &mut usize,
    depth: usize,
    round_trip: bool,
    added: Option<&dyn Fn(&str) -> bool>,
) -> Result<String, Diagnostic> {
    if depth > 16 || *budget == 0 {
        return Err(invalid(
            "Recursive or oversized record. Limit 16 levels and 256 nodes.",
        ));
    }
    *budget -= 1;
    let Ty::Named(_, path, name, args) = ty else {
        return Err(invalid("Expected a concrete named field."));
    };
    if path == PRELUDE_MODULE_NAME {
        return match (name.as_str(), &args[..]) {
            ("Int" | "String" | "Bool", []) => Ok(name.to_lowercase()),
            ("Result", [item, Ty::Named(_, m, n, _)]) if m == PRELUDE_MODULE_NAME && n == "Nil" => {
                let child = shape(item, modules, budget, depth + 1, round_trip, None)?;
                if child.starts_with("{nullable,") {
                    return Err(invalid("Nested nullable fields are ambiguous."));
                }
                Ok(format!("{{nullable,{child}}}"))
            }
            ("List", [item]) => Ok(format!(
                "{{list,{}}}",
                shape(item, modules, budget, depth + 1, round_trip, None)?
            )),
            _ => Err(invalid(
                "Use Int, String, Bool, List, a public record or a fieldless enum.",
            )),
        };
    }
    // The key of another record. Its shape names the kind, so a changed name is another type.
    if let Some(kind) = path.strip_prefix(crate::resources::KEYS) {
        return Ok(format!("{{key,<<\"{kind}\">>}}"));
    }
    let t = modules
        .get(path)
        .and_then(|m| {
            m.definitions
                .custom_types
                .iter()
                .find(|t| t.name.as_str() == name)
        })
        .filter(|t| t.publicity.is_public() && args.is_empty() && !t.constructors.is_empty())
        .ok_or_else(|| invalid(OPAQUE))?;
    if t.opaque {
        let alone = modules[path].definitions.functions.is_empty();
        return Err(invalid(&match alone {
            true => OPAQUE.to_owned(),
            false => format!(
                "{name} belongs to {path}, and only its equations build one. The host builds the values that it reads, so declare {name} in a module that holds only types."
            ),
        }));
    }
    let id = format!("<<\"{path}.{name}\">>");
    if t.constructors.iter().all(|c| c.arguments.is_empty()) {
        // A web response must recover exactly one spelling from each BEAM atom.
        let mut tags = BTreeSet::new();
        let mut options = Vec::new();
        for c in &t.constructors {
            let tag = to_snake_case(&c.name);
            if round_trip && !tags.insert(tag.clone()) {
                return Err(Diagnostic::project(
                    "D004",
                    format!("Web record · Ambiguous BEAM enum tag {tag} in {path}.{name}."),
                ));
            }
            options.push(format!("{{<<\"{}\">>,'{tag}'}}", c.name));
        }
        let options = options.join(",");
        return Ok(format!("{{enum,{id},[{options}]}}"));
    }
    let [constructor] = &t.constructors[..] else {
        return Err(invalid(
            "Use a single record constructor or a fieldless enum.",
        ));
    };
    let mut fields = Vec::new();
    for field in &constructor.arguments {
        let (_, key) = field
            .label
            .as_ref()
            .ok_or_else(|| invalid("Every record field must be named."))?;
        if added.is_some_and(|is_new| is_new(key)) {
            continue;
        }
        let child = Ty::of(&field.type_, &mut BTreeMap::new());
        fields.push(format!(
            "{{<<\"{key}\">>,{}}}",
            shape(&child, modules, budget, depth + 1, round_trip, None)?
        ));
    }
    Ok(format!(
        "{{record,{id},'{}',[{}]}}",
        to_snake_case(&constructor.name),
        fields.join(",")
    ))
}
