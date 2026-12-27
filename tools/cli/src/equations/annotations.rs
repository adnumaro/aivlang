//! Aiv writes the type of a parameter only where it says something. An
//! annotation stays if the signature of its equation needs it. A private header
//! names the effects that its equation has and no others.
use super::words::respelled;
use crate::{Diagnostic, Effects, repair::Edit};
use aiv_core::{
    analyse::Probes,
    ast::{
        Arg, Definition, Publicity, TypedFunction, TypedModule, UntypedExpr, UntypedFunction,
        UntypedModule,
    },
    ast_folder::{PatternFolder, TypeAstFolder, UntypedConstantFolder, UntypedExprFolder},
    type_::printer::Printer,
};
use std::collections::{HashMap, HashSet};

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

/// The type that the header of each parameter leaves out, with its place, as this module
/// spells it. A type with a variable has no spelling.
pub(crate) fn missing(module: &TypedModule) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for fun in &module.definitions.functions {
        let mut printer = Printer::new(&module.names);
        for arg in fun.arguments.iter().filter(|arg| arg.annotation.is_none()) {
            let ty = printer.print_type(&arg.type_).to_string();
            let mut words = ty.split(|c: char| !c.is_alphanumeric());
            if !words.any(|word| word.len() == 1 && word.starts_with(char::is_lowercase)) {
                found.push((arg.location.end as usize, format!(" {ty}")));
            }
        }
    }
    found.sort();
    found
}

/// A copy of an equation for each annotation that its author wrote, without that
/// annotation, and the place that each copy leaves out. The first annotation of every
/// equation comes first, then the second, and so on. A copy is private and calls itself,
/// so that a caller still sees the signature that the equation had.
pub(crate) fn probes(ast: &UntypedModule) -> (Vec<UntypedFunction>, Vec<Place>) {
    let named = functions(ast).filter_map(|fun| Some((fun, fun.name.as_ref()?.1.as_str())));
    let annotated: Vec<(&UntypedFunction, &str, Vec<usize>)> = named
        .map(|(fun, name)| {
            let places = fun.arguments.iter().enumerate();
            let places = places.filter(|(_, arg)| written(arg)).map(|(i, _)| i);
            (fun, name, places.collect())
        })
        .collect();
    let named = functions(ast).filter_map(|fun| fun.name.as_ref());
    let mut taken: HashSet<String> = named.map(|(_, name)| name.to_string()).collect();
    let rounds = annotated.iter().map(|(.., places)| places.len()).max();
    let (mut copies, mut left) = (Vec::new(), Vec::new());
    for round in 0..rounds.unwrap_or(0) {
        for (fun, name, places) in &annotated {
            let Some(&place) = places.get(round) else {
                continue;
            };
            let mut copy = format!("{name}_probe");
            while !taken.insert(copy.clone()) {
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
            copies.push(next);
            left.push(((*name).to_string(), place));
        }
    }
    (copies, left)
}

/// Every annotation that says nothing. `probed` is what the copies of `probes` were when
/// they were inferred with the module, so canonical source costs no other inference.
/// `infer` gives a module and tells whether it has an error.
pub(crate) fn redundant(
    ast: &UntypedModule,
    checked: &TypedModule,
    places: &[Place],
    probed: &Probes,
    infer: impl Fn(UntypedModule) -> Option<(TypedModule, bool)>,
) -> Vec<Place> {
    let same = |module: &TypedModule, name: &str| {
        let pair = find(module, name).zip(find(checked, name));
        pair.is_some_and(|(new, old)| signature(module, new) == signature(checked, old))
    };
    let mut found: Vec<Place> = Vec::new();
    for ((name, place), copy) in places.iter().zip(&probed.functions) {
        let Some(old) = find(checked, name) else {
            continue;
        };
        // A hole says nothing about the parameters yet.
        if !crate::holes::open(old) && !copy.fails && copy.signature == signature(checked, old) {
            found.push((name.clone(), *place));
        }
    }
    // A copy with one annotation less is its equation without the annotations that go, if
    // no other one of that equation goes and no equation that it uses also uses it. Its
    // signature is the same, so every other equation is what it was.
    let mut each: HashMap<&str, usize> = HashMap::new();
    for (name, _) in &found {
        *each.entry(name).or_default() += 1;
    }
    if each.iter().all(|(name, count)| *count == 1 && !probed.cycles.contains(*name)) {
        return found;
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
        infer(next).is_some_and(|(module, fails)| {
            let mut named = functions(ast).filter_map(|fun| fun.name.as_ref());
            !fails && named.all(|(_, name)| same(&module, name))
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

/// An annotation that its equation does without. The host can still read it.
#[derive(Clone, Debug)]
pub(crate) struct Needless {
    pub cut: Edit,
    at: u32,
    parameter: String,
}

pub(crate) fn needless(
    module: &str,
    source: &str,
    ast: &UntypedModule,
    places: &[Place],
) -> Vec<Needless> {
    let mut found = Vec::new();
    for fun in functions(ast) {
        let Some((_, name)) = &fun.name else { continue };
        for (_, i) in places.iter().filter(|(own, _)| name == own) {
            let arg = &fun.arguments[*i];
            let Some(ty) = &arg.annotation else { continue };
            let ty = ty.location();
            let start = source[..ty.start as usize].trim_end().len();
            found.push(Needless {
                cut: Edit {
                    module: module.into(),
                    start,
                    from: source[start..ty.end as usize].into(),
                    to: String::new(),
                    why: None,
                },
                at: ty.start,
                parameter: arg.get_variable_name().map_or("_", |own| own).to_string(),
            });
        }
    }
    found.sort_by_key(|needless| needless.at);
    found
}

/// Those of one module that go together without breaking any rule. `checks` tells
/// whether the project passes every rule without them.
pub(crate) fn removable(
    needless: Vec<Needless>,
    checks: impl Fn(&[Needless]) -> bool,
) -> Vec<Needless> {
    if needless.is_empty() || checks(&needless) {
        return needless;
    }
    let mut kept = Vec::new();
    for annotation in needless {
        kept.push(annotation);
        if !checks(&kept) {
            kept.pop();
        }
    }
    kept
}

pub(crate) fn refuse(source: &str, needless: &[Needless]) -> Option<Diagnostic> {
    let first = needless.first()?;
    let module = &first.cut.module;
    let own = needless.iter().filter(|n| n.cut.module == *module);
    let changes = own.map(|n| (n.cut.start..n.cut.start + n.cut.from.len(), String::new()));
    let refused = respelled(
        "P010",
        module,
        source,
        first.at as usize,
        format!(
            "The type of {} is inferred without this annotation.",
            first.parameter
        ),
        changes.collect(),
    );
    Some(refused.known())
}

/// Each private function of a checked module whose header does not name exactly the effects
/// that the function has, with the edit that corrects it, the last one first. A public
/// header is an upper bound that its author writes.
pub(crate) fn headers(
    module: &str,
    source: &str,
    ast: &TypedModule,
    effects: &Effects,
) -> Vec<(String, Edit)> {
    let functions = ast.definitions.functions.iter();
    let private = functions.filter(|fun| !fun.publicity.is_importable());
    let edit = |fun: &TypedFunction| {
        let (span, name) = fun.name.as_ref()?;
        let start = span.start as usize;
        let (header, _) = source.get(start..)?.split_once('=')?;
        let header = header.trim_end();
        let own = effects.get(&format!("{module}.{name}"))?;
        let own: Vec<_> = own.iter().map(String::as_str).collect();
        let own = match own.is_empty() {
            true => String::new(),
            false => format!("!{}", own.join(",")),
        };
        let row = header.find('!').unwrap_or(header.len());
        let written: String = header[row..].split_whitespace().collect();
        // The space before the sign goes too.
        let row = header[..row].trim_end().len();
        let edit = Edit {
            module: module.into(),
            start: start + row,
            from: header[row..].into(),
            to: own,
            why: None,
        };
        (written != edit.to).then(|| (name.to_string(), edit))
    };
    let mut found: Vec<_> = private.filter_map(edit).collect();
    found.sort_by_key(|(_, edit)| std::cmp::Reverse(edit.start));
    found
}
