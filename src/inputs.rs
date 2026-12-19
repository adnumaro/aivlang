//! Nominal input contracts are part of the project policy. Never derive them
//! from an argument's spelling, field usage, caller order, or intent prose.
use crate::{Diagnostic, Policy};
use aiv_core::{
    ast::{
        Definition, TypeAst, TypeAstConstructor, TypeAstConstructorName, TypedModule, UntypedModule,
    },
    parse::lexer::string_to_keyword,
};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Contracts = BTreeMap<String, ModuleInputs>;
pub(crate) type ModuleInputs = BTreeMap<String, Vec<Input>>;

pub(crate) struct Input {
    name: String,
    pub(crate) module: String,
    ty: String,
}

fn identifier(name: &str) -> bool {
    !name.contains('/') && aiv_transition::valid_name(name) && string_to_keyword(name).is_none()
}

fn qualifier(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn parse(
    entries: BTreeMap<String, Vec<String>>,
    policies: &BTreeMap<String, Policy>,
) -> Result<Contracts, Diagnostic> {
    let mut contracts = Contracts::new();
    for (operation, fields) in entries {
        let invalid = |reason: &str| {
            Diagnostic::project("D002", format!("Input contract {operation} · {reason}"))
        };
        let Some((module, function)) = operation.split_once('.') else {
            return Err(invalid("Expected module.function."));
        };
        let Some(policy) = policies.get(module) else {
            return Err(invalid("Unknown application module."));
        };
        if !identifier(function) || fields.is_empty() {
            return Err(invalid("Name one equation and its ordered parameters."));
        }
        let mut names = BTreeSet::new();
        let mut args = Vec::new();
        for field in &fields {
            let syntax = || invalid("Expected name:module.Type with a concrete domain type.");
            let (name, qualified) = field.split_once(':').ok_or_else(syntax)?;
            let (path, ty) = qualified.split_once('.').ok_or_else(syntax)?;
            if !identifier(name)
                || !path.split('/').all(identifier)
                || !ty.starts_with(|c: char| c.is_ascii_uppercase())
                || !ty.bytes().all(|b| b.is_ascii_alphanumeric())
                || module == path
                || !policies.contains_key(path)
            {
                return Err(syntax());
            }
            if !names.insert(name) {
                return Err(invalid("Duplicate parameter."));
            }
            if !policy.imports.contains(path) {
                return Err(Diagnostic::project(
                    "A002",
                    format!("Input {operation}.{name} requires an approved {path} import."),
                ));
            }
            if policy
                .imports
                .iter()
                .any(|other| other != path && qualifier(other) == qualifier(path))
            {
                return Err(invalid("Ambiguous module qualifier in approved imports."));
            }
            args.push(Input {
                name: name.into(),
                module: path.into(),
                ty: ty.into(),
            });
        }
        contracts
            .entry(module.into())
            .or_default()
            .insert(function.into(), args);
    }
    Ok(contracts)
}

// Change the parsed annotations only. Source bytes, body spans, permissions
// and the normal inference path are identical for written and omitted types.
pub(crate) fn bind(
    module: &str,
    ast: &mut UntypedModule,
    inputs: &ModuleInputs,
) -> Result<(), Diagnostic> {
    let mut pending: BTreeSet<_> = inputs.keys().map(String::as_str).collect();
    for item in &mut ast.definitions {
        let Definition::Function(fun) = &mut item.definition else {
            continue;
        };
        let Some((span, name)) = &fun.name else {
            continue;
        };
        let Some(args) = inputs.get(name.as_str()) else {
            continue;
        };
        pending.remove(name.as_str());
        let error = |at, reason: &str| {
            Diagnostic::at("D002", module, at, format!("{module}.{name} · {reason}"))
        };
        if args.len() != fun.arguments.len() {
            return Err(error(
                span.start,
                "Parameter count differs from the input contract.",
            ));
        }
        for (spec, arg) in args.iter().zip(&mut fun.arguments) {
            let location = arg.location;
            let conflict = || {
                error(
                    location.start,
                    &format!(
                        "Expected {}:{}.{} from the input contract.",
                        spec.name, spec.module, spec.ty
                    ),
                )
            };
            if arg.get_variable_name().map(|n| n.as_str()) != Some(&spec.name) {
                return Err(conflict());
            }
            let expected = TypeAst::Constructor(TypeAstConstructor {
                name: TypeAstConstructorName::Qualified {
                    module: qualifier(&spec.module).into(),
                    module_location: location,
                    dot_location: location.start,
                    name: Some((spec.ty.as_str().into(), location)),
                },
                location,
                arguments: vec![],
                start_parentheses: None,
            });
            match &arg.annotation {
                Some(ty) if !ty.is_logically_equal(&expected) => return Err(conflict()),
                Some(_) => (),
                None => arg.annotation = Some(expected),
            }
        }
    }
    if let Some(name) = pending.first() {
        return Err(Diagnostic::project(
            "D002",
            format!("Missing equation for input contract {module}.{name}."),
        ));
    }
    Ok(())
}

// The core expands aliases. A lookalike or a transparent alias to another
// type must not satisfy a contract merely because the surface names match.
pub(crate) fn verify(
    contracts: &Contracts,
    modules: &BTreeMap<String, TypedModule>,
) -> Result<(), Diagnostic> {
    for (module, inputs) in contracts {
        for fun in &modules[module].definitions.functions {
            let Some((_, name)) = &fun.name else { continue };
            let Some(specs) = inputs.get(name.as_str()) else {
                continue;
            };
            for (spec, arg) in specs.iter().zip(&fun.arguments) {
                let matches = arg
                    .type_
                    .named_type_information()
                    .is_some_and(|(path, ty, args)| {
                        path == spec.module && ty == spec.ty && args.is_empty()
                    });
                if !matches {
                    return Err(Diagnostic::at(
                        "D002",
                        module,
                        arg.location.start,
                        format!(
                            "{}.{} must resolve to the nominal type {}.{} without aliases.",
                            name, spec.name, spec.module, spec.ty
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}
