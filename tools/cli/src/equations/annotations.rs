//! Edition 5 writes the type of a parameter only where it says something. An
//! annotation stays if the signature of its equation needs it.
use super::words::respelled;
use crate::Diagnostic;
use aiv_core::{
    ast::{
        Arg, Definition, Publicity, TargetedDefinition, TypedFunction, TypedModule, UntypedExpr,
        UntypedFunction, UntypedModule,
    },
    ast_folder::{PatternFolder, TypeAstFolder, UntypedConstantFolder, UntypedExprFolder},
    type_::printer::Printer,
};

/// An equation and the place of one of its parameters.
type Place = (String, usize);

/// A recursive equation must meet itself without the annotation.
struct Rename<'a> {
    from: &'a str,
    to: &'a str,
}

impl TypeAstFolder for Rename<'_> {}
impl UntypedConstantFolder for Rename<'_> {}
impl PatternFolder for Rename<'_> {}
impl UntypedExprFolder for Rename<'_> {
    fn update_expr(&mut self, mut expression: UntypedExpr) -> UntypedExpr {
        if let UntypedExpr::Var { name, .. } = &mut expression
            && name == self.from
        {
            *name = self.to.into();
        }
        expression
    }
}

/// The host adds the types of [inputs]. Those have no place of their own.
fn written(arg: &Arg<()>) -> bool {
    let ty = arg.annotation.as_ref().map(|ty| ty.location());
    ty.is_some_and(|at| at != arg.location)
}

fn functions(ast: &UntypedModule) -> impl Iterator<Item = &UntypedFunction> {
    ast.definitions
        .iter()
        .filter_map(|item| match &item.definition {
            Definition::Function(fun) => Some(fun),
            _ => None,
        })
}

fn signature(module: &TypedModule, fun: &TypedFunction) -> Vec<String> {
    let mut printer = Printer::new(&module.names);
    let types = fun.arguments.iter().map(|arg| &arg.type_);
    let types = types.chain([&fun.return_type]);
    types.map(|ty| printer.print_type(ty).to_string()).collect()
}

fn find<'a>(module: &'a TypedModule, name: &str) -> Option<&'a TypedFunction> {
    let named = |fun: &&TypedFunction| fun.name.as_ref().is_some_and(|(_, own)| own == name);
    module.definitions.functions.iter().find(named)
}

/// Every annotation that says nothing. Canonical source costs one inference for the
/// first annotation of all its equations, one for the second, and so on. `infer` gives
/// the module and the offset of each error.
pub(crate) fn redundant(
    ast: &UntypedModule,
    checked: &TypedModule,
    infer: impl Fn(UntypedModule) -> Option<(TypedModule, Vec<u32>)>,
) -> Vec<Place> {
    let same = |module: &TypedModule, copy: &str, name: &str| {
        let pair = find(module, copy).zip(find(checked, name));
        pair.is_some_and(|(new, old)| signature(module, new) == signature(checked, old))
    };
    let annotated: Vec<(&UntypedFunction, &str, Vec<usize>)> = functions(ast)
        .filter_map(|fun| {
            let places = fun.arguments.iter().enumerate();
            let places = places.filter(|(_, arg)| written(arg)).map(|(i, _)| i);
            let name = fun.name.as_ref()?.1.as_str();
            // A hole says nothing about the parameters yet.
            let places = match find(checked, name).is_some_and(crate::holes::open) {
                true => vec![],
                false => places.collect(),
            };
            Some((fun, name, places))
        })
        .collect();
    let rounds = annotated.iter().map(|(.., places)| places.len()).max();
    let mut found: Vec<Place> = Vec::new();
    for round in 0..rounds.unwrap_or(0) {
        // Infer a copy of each equation beside the original, so that a caller still
        // sees the signature that it had.
        let mut probe = ast.clone();
        let mut copies = Vec::new();
        for (fun, name, places) in &annotated {
            let Some(&place) = places.get(round) else {
                continue;
            };
            let mut copy = format!("{name}_probe");
            while annotated.iter().any(|(_, name, _)| *name == copy) {
                copy.push('0');
            }
            let mut folder = Rename {
                from: name,
                to: &copy,
            };
            let mut next = (*fun).clone();
            next.arguments[place].annotation = None;
            next.publicity = Publicity::Private;
            next.body = next
                .body
                .into_iter()
                .map(|statement| folder.fold_statement(statement))
                .collect();
            if let Some((_, own)) = &mut next.name {
                *own = copy.as_str().into();
            }
            probe.definitions.push(TargetedDefinition {
                definition: Definition::Function(next),
                target: None,
            });
            copies.push((*fun, *name, copy, place));
        }
        let Some((module, errors)) = infer(probe) else {
            continue;
        };
        for (fun, name, copy, place) in copies {
            let body = fun.full_location();
            let fails = errors.iter().any(|at| body.contains(*at));
            if !fails && same(&module, &copy, name) {
                found.push((name.into(), place));
            }
        }
    }
    // Two of them can lean on each other. Then only one goes.
    let without = |places: &[Place]| {
        let mut next = ast.clone();
        for item in &mut next.definitions {
            if let Definition::Function(fun) = &mut item.definition
                && let Some((_, name)) = &fun.name
            {
                for (_, i) in places.iter().filter(|(own, _)| name == own) {
                    fun.arguments[*i].annotation = None;
                }
            }
        }
        infer(next).is_some_and(|(module, errors)| {
            errors.is_empty()
                && annotated
                    .iter()
                    .all(|(_, name, _)| same(&module, name, name))
        })
    };
    if found.is_empty() || without(&found) {
        return found;
    }
    let mut kept: Vec<Place> = Vec::new();
    for place in found {
        kept.push(place);
        if !without(&kept) {
            kept.pop();
        }
    }
    kept
}

pub(crate) fn refuse(
    module: &str,
    source: &str,
    ast: &UntypedModule,
    places: &[Place],
) -> Option<Diagnostic> {
    let mut changes = Vec::new();
    let mut first: Option<(u32, String)> = None;
    for fun in functions(ast) {
        let Some((_, name)) = &fun.name else { continue };
        for (_, i) in places.iter().filter(|(own, _)| name == own) {
            let arg = &fun.arguments[*i];
            let ty = arg.annotation.as_ref()?.location();
            let own = arg.get_variable_name().map_or("_", |name| name.as_str());
            if first.as_ref().is_none_or(|(at, _)| ty.start < *at) {
                let why = format!("The type of {own} is inferred without this annotation.");
                first = Some((ty.start, why));
            }
            let before = &source[..ty.start as usize];
            changes.push((before.trim_end().len()..ty.end as usize, String::new()));
        }
    }
    let (at, why) = first?;
    Some(respelled(
        "P010",
        module,
        source,
        at as usize,
        &why,
        changes,
    ))
}
