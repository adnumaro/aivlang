//! Nominal input contracts are part of the project policy. Never derive them
//! from an argument's spelling, field usage, caller order, or intent prose.
use crate::{Diagnostic, Policy};
use aiv_core::{
    ast::{
        Definition, TypeAst, TypeAstConstructor, TypeAstConstructorName, TypedModule, UntypedArg,
        UntypedModule,
    },
    parse::lexer::string_to_keyword,
};
use src_span::SrcSpan;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Contracts = BTreeMap<String, ModuleInputs>;
pub(crate) type ModuleInputs = BTreeMap<String, Vec<Input>>;

pub(crate) struct Input {
    name: String,
    pub(crate) module: String,
    pub(crate) ty: String,
}

fn identifier(name: &str) -> bool {
    !name.contains('/') && aiv_transition::valid_name(name) && string_to_keyword(name).is_none()
}

fn qualifier(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn prelude(name: &str, location: SrcSpan, arguments: Vec<TypeAst>) -> TypeAst {
    TypeAst::Constructor(TypeAstConstructor {
        name: TypeAstConstructorName::Unqualified {
            name: name.into(),
            location,
        },
        location,
        arguments,
        start_parentheses: None,
    })
}

/// The parameters of a stored main whose types repeat what the second one says.
pub(crate) fn given(ast: &UntypedModule, source: &str) -> Vec<(String, usize)> {
    let text = |at: SrcSpan| -> String {
        let text = &source[at.start as usize..at.end as usize];
        text.split_whitespace().collect()
    };
    for item in &ast.definitions {
        let Definition::Function(fun) = &item.definition else {
            continue;
        };
        let main = fun.name.as_ref().is_some_and(|(_, name)| name == "main");
        let [key, next, prior] = fun.arguments.as_slice() else {
            continue;
        };
        let Some(record) = next.annotation.as_ref().filter(|_| main) else {
            continue;
        };
        let stored = format!("Result({},Nil)", text(record.location()));
        let same = |arg: &UntypedArg, ty: &str| {
            let written = arg.annotation.as_ref().map(TypeAst::location);
            written.is_some_and(|at| at != arg.location && text(at) == ty)
        };
        let places = [(0, same(key, "String")), (2, same(prior, &stored))];
        let places = places.into_iter().filter(|(_, same)| *same);
        return places.map(|(i, _)| ("main".to_owned(), i)).collect();
    }
    vec![]
}

// The only public main/3 entry is a transaction. The author selects T once.
// Never infer T from field uses, change explicit types, or add an import.
// The ordinary effect, tx.Decision and typed_vote checks still apply.
// Return the span of a mixed header and body for a local repair if inference
// fails. Older programs can already infer an omitted type from the body.
pub(crate) fn bind_vote(ast: &mut UntypedModule) -> Option<SrcSpan> {
    for item in &mut ast.definitions {
        let Definition::Function(fun) = &mut item.definition else {
            continue;
        };
        if !fun.publicity.is_public() || fun.name.as_ref().is_none_or(|(_, n)| n != "main") {
            continue;
        }
        let [key, next, prior] = fun.arguments.as_mut_slice() else {
            return None;
        };
        let Some(TypeAst::Constructor(record)) = &next.annotation else {
            return None;
        };
        if !record.name.is_qualified() || !record.arguments.is_empty() {
            return None;
        }
        match (&key.annotation, &prior.annotation) {
            (None, None) => (),
            (Some(_), Some(_)) => return None,
            _ => return Some(SrcSpan::new(fun.location.start, fun.end_position)),
        }
        key.annotation = Some(prelude("String", key.location, vec![]));
        prior.annotation = Some(prelude(
            "Result",
            prior.location,
            vec![
                TypeAst::Constructor(record.clone()),
                prelude("Nil", prior.location, vec![]),
            ],
        ));
    }
    None
}

/// The last parameter of a function that a contract gives a page. The host passes a Page there,
/// and a function that only hands it on would leave its type to whatever takes it. `home` is the
/// module of the type. The answer is the place of an annotation that says it once more.
pub(crate) fn bind_page(
    ast: &mut UntypedModule,
    name: &str,
    takes: usize,
    home: &str,
) -> Option<(String, usize)> {
    let own = ast.definitions.iter_mut().find_map(|item| match &mut item.definition {
        Definition::Function(fun) if fun.name.as_ref().is_some_and(|(_, own)| own == name) => Some(fun),
        _ => None,
    })?;
    if own.arguments.len() != takes {
        return None;
    }
    let page = own.arguments.last_mut()?;
    let at = page.location;
    let ty = TypeAstConstructorName::Qualified {
        module: qualifier(home).into(),
        module_location: at,
        dot_location: at.start,
        name: Some(("Page".into(), at)),
    };
    match &page.annotation {
        None => {
            page.annotation = Some(TypeAst::Constructor(TypeAstConstructor {
                name: ty,
                location: at,
                arguments: vec![],
                start_parentheses: None,
            }));
            None
        }
        Some(TypeAst::Constructor(own)) if matches!(&own.name, TypeAstConstructorName::Qualified { module, name: Some((name, _)), .. } if *module == qualifier(home) && name == "Page") => {
            Some((name.to_owned(), takes - 1))
        }
        Some(_) => None,
    }
}

/// If a source declares this type, as Party(..), Party = .. or pub type Party.
fn declares(source: &str, name: &str) -> bool {
    source.lines().any(|line| {
        let line = line.trim_start_matches("pub opaque type ");
        let line = line.trim_start_matches("pub type ");
        let rest = line.strip_prefix(name).map(str::trim_start);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['(', '=', '{']))
    })
}

pub(crate) fn parse(
    entries: BTreeMap<String, Vec<String>>,
    policies: &BTreeMap<String, Policy>,
    sources: &BTreeMap<String, String>,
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
            let syntax = || {
                invalid("Write each parameter with a type that an imported module of the project declares.")
            };
            let (name, written) = field.split_once(':').ok_or_else(syntax)?;
            let homes = || -> Vec<&str> {
                let imports = policy.imports.iter().map(String::as_str);
                imports
                    .filter(|path| sources.get(*path).is_some_and(|own| declares(own, written)))
                    .collect()
            };
            let (path, ty) = match written.split_once('.') {
                Some(own) => own,
                None => match homes()[..] {
                    [path] => (path, written),
                    [] => {
                        return Err(invalid(&format!(
                            "{name} has the type {written}, and no module that {module} imports declares it."
                        )));
                    }
                    [one, other, ..] => {
                        return Err(invalid(&format!(
                            "{written} is a type of {one} and of {other}. Write {one}.{written} or {other}.{written}."
                        )));
                    }
                },
            };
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
                    format!("The parameter {name} of {operation} has a type of {path}, and {module} does not import {path}."),
                )
                .unapproved(&["modules", module, "imports", path]));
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

#[cfg(feature = "server")]
#[test]
fn generated_vote_matches_explicit_erlang_and_keeps_source_offsets() {
    let task = include_str!("../../../examples/tasks/src/task.aivl");
    let explicit = task.replacen(
        "main key next Task prior =",
        "main key String next Task prior Result(Task,Nil) =",
        1,
    );
    assert_ne!(explicit, task);
    let compiled = |source: &str| {
        let mut sources = BTreeMap::from([
            ("task".into(), source.into()),
            (
                "domain".into(),
                include_str!("../../../examples/tasks/src/domain.aivl").into(),
            ),
        ]);
        // P010 refuses the long header of an author. The program is the same.
        let app = crate::project::check_given(
            &crate::project::config(std::path::Path::new("../../examples/tasks")).unwrap(),
            &mut sources,
            &Default::default(),
        )
        .unwrap();
        let module = &app.modules["task"];
        assert_eq!(sources["task"], source);
        assert_eq!(
            module.definitions.functions[0].body_start,
            Some(source.find('=').unwrap() as u32),
        );
        (
            crate::backend::generate(module, &app.effects),
            app.vote_shape,
            app.web.unwrap().host(),
        )
    };
    let first = compiled(task);
    assert_eq!(first, compiled(&explicit));
    assert_eq!(first, compiled(task));
}
