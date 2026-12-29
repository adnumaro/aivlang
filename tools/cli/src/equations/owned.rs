//! A type beside equations belongs to its module. Any module can name it, hold its values
//! and pass them on. Only its own module builds one or looks inside, so an attempt from
//! outside names the exported equations that do it.
use aiv_core::{
    ast::{
        Definition, Pattern, TypedCustomType, TypedFunction, TypedModule, UntypedModule,
        UntypedPattern,
    },
    ast_folder::{PatternFolder, TypeAstFolder, UntypedConstantFolder, UntypedExprFolder},
    type_::{Error, Type, collapse_links},
};
use src_span::SrcSpan;
use std::{collections::BTreeMap, sync::Arc};

/// The places of every constructor that a pattern names.
#[derive(Default)]
struct Patterns(Vec<SrcSpan>);

impl TypeAstFolder for Patterns {}
impl UntypedConstantFolder for Patterns {}
impl UntypedExprFolder for Patterns {}
impl PatternFolder for Patterns {
    fn update_pattern(&mut self, pattern: UntypedPattern) -> UntypedPattern {
        if let Pattern::Constructor { location, .. } = &pattern {
            self.0.push(*location);
        }
        pattern
    }
}

fn mentions(ty: &Arc<Type>, module: &str, name: &str) -> bool {
    let ty = collapse_links(ty.clone());
    let inside = |types: &[Arc<Type>]| types.iter().any(|ty| mentions(ty, module, name));
    match ty.as_ref() {
        Type::Named {
            module: path,
            name: own,
            arguments,
            ..
        } => (path == module && own == name) || inside(arguments),
        Type::Tuple { elements } => inside(elements),
        _ => false,
    }
}

/// An exported equation as another module calls it.
fn call(module: &str, fun: &TypedFunction, effects: bool) -> Option<String> {
    let name = &fun.name.as_ref()?.1;
    let inputs = fun.arguments.iter().enumerate();
    let inputs = inputs.map(|(i, arg)| match arg.get_variable_name() {
        Some(name) => name.to_string(),
        None => format!("x{i}"),
    });
    let inputs = inputs.collect::<Vec<_>>().join(",");
    let module = module.rsplit('/').next().unwrap_or(module);
    Some(match inputs.is_empty() && !effects {
        true => format!("{module}.{name}"),
        false => format!("{module}.{name}({inputs})"),
    })
}

fn listed(calls: &[String]) -> String {
    match calls {
        [only] => format!("Call {only}."),
        [first, second] => format!("Call {first} or {second}."),
        [first, second, third] => format!("Call {first}, {second} or {third}."),
        [first, second, rest @ ..] => {
            format!("Call {first}, {second} or one of {} more.", rest.len())
        }
        [] => String::new(),
    }
}

/// The code and the message for an attempt to build a value or to look inside one.
pub(crate) fn explain(
    error: &Error,
    ast: &UntypedModule,
    modules: &BTreeMap<String, TypedModule>,
    acts: impl Fn(&str, &str) -> bool,
) -> Option<(&'static str, String)> {
    let owned = |module: &str, holds: &dyn Fn(&TypedCustomType) -> bool| {
        let module = modules.get(module)?;
        let mut types = module.definitions.custom_types.iter();
        Some((module, types.find(|t| t.opaque && holds(t))?))
    };
    let (module, ty, field, inside) = match error {
        Error::UnknownModuleValue {
            location,
            name,
            module_name,
            ..
        }
        | Error::PrivateValueUse {
            location,
            name,
            module_name,
        } => {
            // The constructors of a module of the Kit are its own affair, so its author writes the type.
            let kit = module_name.starts_with("aiv/");
            let builds = |t: &TypedCustomType| {
                t.constructors.iter().any(|c| c.name == *name) || kit && t.name == *name
            };
            let (module, ty) = owned(module_name, &builds)?;
            let mut patterns = Patterns::default();
            for item in &ast.definitions {
                if let Definition::Function(fun) = &item.definition {
                    for statement in &fun.body {
                        let _ = patterns.fold_statement(statement.clone());
                    }
                }
            }
            let within = |span: &SrcSpan| span.start <= location.start && location.end <= span.end;
            (module, ty, None, patterns.0.iter().any(within))
        }
        Error::UnknownRecordField { type_, label, .. } => {
            let (path, name) = type_.named_type_name()?;
            let (module, ty) = owned(&path, &|t| t.name == name)?;
            (module, ty, Some(label), true)
        }
        _ => return None,
    };
    let (path, name) = (module.name.as_str(), ty.name.as_str());
    let own = |ty: &Arc<Type>| mentions(ty, path, name);
    let functions = module.definitions.functions.iter();
    let calls: Vec<_> = functions
        .filter(|fun| fun.publicity.is_public())
        .filter(|fun| match inside {
            true => fun.arguments.iter().any(|arg| own(&arg.type_)) && !own(&fun.return_type),
            false => own(&fun.return_type),
        })
        .collect();
    // The equation that a field is named after says exactly what the author wanted.
    let named = |fun: &&&TypedFunction| {
        let name = fun.name.as_ref().map(|(_, name)| name);
        field.is_some() && name == field
    };
    let exact: Vec<_> = calls.iter().filter(named).copied().collect();
    let calls = if exact.is_empty() { calls } else { exact };
    let text = |fun: &&TypedFunction| {
        let name = fun.name.as_ref()?.1.as_str();
        call(path, fun, acts(path, name))
    };
    let calls: Vec<_> = calls.iter().filter_map(text).collect();
    let (code, does, missing) = match inside {
        true => ("T009", "looks inside", "reads"),
        false => ("T008", "builds", "gives"),
    };
    let next = match calls.is_empty() {
        false if path.starts_with("aiv/") && calls.len() > 3 => {
            let name = &path["aiv/".len()..];
            format!("{} aivk teach --library={name} prints them.", listed(&calls))
        }
        false => listed(&calls),
        true if path.starts_with("aiv/") => format!("No function of {path} {missing} one."),
        true => format!(
            "{path} exports nothing that {missing} one. Export an equation that does, or declare {name} in a module that holds only types."
        ),
    };
    Some((code, format!("Only {path} {does} {name}. {next}")))
}
