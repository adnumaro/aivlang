//! Match immutable snapshots of the checked types. Only the candidate's
//! variables may be instantiated. Caller type variables remain rigid.
use super::{Scope, invalid};
use crate::{Diagnostic, equations::html, operation::InterfaceType as Ty};
use aiv_core::type_::{self, PRELUDE_MODULE_NAME, PRELUDE_PACKAGE_NAME, Type};
use std::collections::BTreeMap;

type Bindings = BTreeMap<usize, Ty>;

fn accepts(pattern: &Ty, value: &Ty, bound: &mut Bindings) -> bool {
    let (a, b) = match (pattern, value) {
        (Ty::Var(id), value) => return bound.entry(*id).or_insert_with(|| value.clone()) == value,
        (Ty::Named(p, m, n, a), Ty::Named(q, k, s, b)) if (p, m, n) == (q, k, s) => (a, b),
        (Ty::Tuple(a), Ty::Tuple(b)) => (a, b),
        _ => return false,
    };
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| accepts(x, y, bound))
}

fn apply(ty: Ty, bound: &Bindings) -> Option<Ty> {
    let list = |items: Vec<Ty>| {
        items
            .into_iter()
            .map(|t| apply(t, bound))
            .collect::<Option<Vec<_>>>()
    };
    Some(match ty {
        Ty::Var(id) => bound.get(&id)?.clone(),
        Ty::Named(p, m, n, args) => Ty::Named(p, m, n, list(args)?),
        Ty::Tuple(items) => Ty::Tuple(list(items)?),
        Ty::Fn(..) => return None,
    })
}

fn field(scope: &Scope<'_>, owner: &Ty, label: &str) -> Option<Ty> {
    let Ty::Named(_, path, name, _) = owner else {
        return None;
    };
    let fields = scope.module(path)?.type_info.accessors.get(name.as_str())?;
    if path != scope.caller && !fields.publicity.is_importable() {
        return None;
    }
    let mut ids = BTreeMap::new();
    let mut bound = Bindings::new();
    let record = Ty::of(&fields.type_, &mut ids);
    if !accepts(&record, owner, &mut bound) {
        return None;
    }
    let accessor = fields.shared_accessors.get(label)?;
    apply(Ty::of(&accessor.type_, &mut ids), &bound)
}

// Split only outer commas so Dict(Int,List(String)) remains one selector.
fn split(text: &str) -> Option<Vec<&str>> {
    let mut fields = vec![];
    let mut depth = 0usize;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' if depth >= 32 => return None,
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                fields.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    fields.push(text[start..].trim());
    (depth == 0 && fields.iter().all(|s| !s.is_empty())).then_some(fields)
}

fn resolve(scope: &Scope<'_>, selector: &str) -> Option<Ty> {
    let (name, args) = if let Some((name, rest)) = selector.split_once('(') {
        let args = split(rest.strip_suffix(')')?)?
            .into_iter()
            .map(|s| resolve(scope, s))
            .collect::<Option<Vec<_>>>()?;
        (name, args)
    } else {
        let mut path = selector.split('.');
        if let Some(ty) = scope.params.get(path.next()?)
            && !selector
                .rsplit('.')
                .next()?
                .starts_with(|c: char| c.is_ascii_uppercase())
        {
            return path.try_fold(ty.clone(), |t, label| field(scope, &t, label));
        }
        (selector, vec![])
    };
    if name == "#" && selector.contains('(') {
        return Some(Ty::Tuple(args));
    }
    let owner = scope.module(scope.caller)?;
    let (path, name) = if let Some((alias, item)) = name.rsplit_once('.') {
        (scope.qualifiers.get(alias)?.as_str(), item)
    } else if let Some(imported) = owner.definitions.imports.iter().find_map(|i| {
        i.unqualified_types
            .iter()
            .find(|t| t.used_name() == name)
            .map(|t| (i.module.as_str(), t.name.as_str()))
    }) {
        imported
    } else if let Some((name, path)) = scope
        .app
        .bare
        .get(scope.caller)
        .and_then(|bare| bare.get_key_value(name))
    {
        (path.as_str(), name.as_str())
    } else if owner.type_info.types.contains_key(name) {
        (scope.caller, name)
    } else {
        let arity = match name {
            "Bool" | "Int" | "Float" | "String" | "Nil" | "BitArray" | "UtfCodepoint" => Some(0),
            "List" => Some(1),
            "Result" => Some(2),
            _ => None,
        };
        if let Some(arity) = arity {
            return (arity == args.len()).then(|| {
                Ty::Named(
                    PRELUDE_PACKAGE_NAME.into(),
                    PRELUDE_MODULE_NAME.into(),
                    name.into(),
                    args,
                )
            });
        }
        return None;
    };
    let ty = scope.module(path)?.type_info.types.get(name)?;
    if (path != scope.caller && !ty.publicity.is_importable()) || args.len() != ty.parameters.len()
    {
        return None;
    }
    let mut ids = BTreeMap::new();
    let mut bound = Bindings::new();
    for (parameter, arg) in ty.parameters.iter().zip(args) {
        if !accepts(&Ty::of(parameter, &mut ids), &arg, &mut bound) {
            return None;
        }
    }
    apply(Ty::of(&ty.type_, &mut ids), &bound)
}

enum Inputs {
    Any(Vec<Ty>),
    Exact(Vec<Ty>),
    Unrestricted,
}

pub(super) struct Filter {
    inputs: Inputs,
    returns: Option<Ty>,
}

impl Filter {
    /// No function turns an Int into a String. A template does.
    pub(super) fn template(&self) -> Option<String> {
        let ty = |ty: &type_::Type| Ty::of(ty, &mut BTreeMap::new());
        let (int, string) = (ty(&type_::int()), ty(&type_::string()));
        if self.returns.as_ref() != Some(&string) {
            return None;
        }
        let args = match &self.inputs {
            Inputs::Exact(args) => args.as_slice(),
            Inputs::Any(args) if !args.contains(&int) => return None,
            _ => std::slice::from_ref(&int),
        };
        // One name for each input, as an equation around this String would have.
        let slot = |(i, arg): (usize, &Ty)| {
            let name = match args.len() {
                1 => 'n',
                _ => char::from(b'a' + i as u8),
            };
            match arg {
                arg if *arg == int => Some((format!("{name} Int"), format!("${name}:d"))),
                arg if *arg == string => Some((format!("{name} String"), format!("${name}"))),
                _ => None,
            }
        };
        let slots = args.iter().take(26).enumerate().map(slot);
        let slots = slots.collect::<Option<Vec<_>>>()?;
        let (inputs, slots): (Vec<_>, Vec<_>) = slots.into_iter().unzip();
        (!inputs.is_empty())
            .then(|| format!("f\"{}\" {}->String", slots.join(" "), inputs.join(" ")))
    }

    pub(super) fn new(scope: &Scope<'_>, query: &super::Query) -> Result<Self, Diagnostic> {
        let read = |s: &str| {
            resolve(scope,s.trim()).ok_or_else(||invalid(format!(
            "Unknown or inaccessible selector '{s}'. Use a parameter, a visible field or a concrete type."
        )))
        };
        let inputs = if let Some(args) = &query.args {
            let args = if args == "()" {
                vec![]
            } else {
                split(args)
                    .ok_or_else(|| invalid("Write ordered selectors separated by commas."))?
                    .into_iter()
                    .map(read)
                    .collect::<Result<_, _>>()?
            };
            Inputs::Exact(args)
        } else if let Some(input) = &query.from {
            Inputs::Any(vec![read(input)?])
        } else if query.all || query.name.is_some() || query.to.is_some() {
            Inputs::Unrestricted
        } else {
            if scope.params.is_empty() {
                return Err(invalid(
                    "No named inputs. Supply --to, --args, --name or --all.",
                ));
            }
            Inputs::Any(scope.params.values().cloned().collect())
        };
        Ok(Self {
            inputs,
            returns: query.to.as_deref().map(read).transpose()?,
        })
    }

    pub(super) fn matches(&self, ty: &Type) -> bool {
        self.matches_call(ty, "")
    }

    pub(super) fn matches_call(&self, ty: &Type, key: &str) -> bool {
        let Ty::Fn(args, ret) = Ty::of(ty, &mut BTreeMap::new()) else {
            return false;
        };
        // Only this resolved callback is a direct synchronous inspection.
        // Keep arbitrary higher-order functions out of the inventory.
        if key != "aiv/protocol.inspect" && args.iter().any(|a| matches!(a, Ty::Fn(..))) {
            return false;
        }
        // A list of parts takes a text by itself. The elements of the Kit have one line for
        // all of them, see --library=html.
        let accepts = |a: &Ty, v: &Ty, bound: &mut Bindings| {
            let named = |ty: &Ty, own: [&str; 2]| {
                matches!(ty, Ty::Named(_, module, name, _) if [module.as_str(), name.as_str()] == own)
            };
            let inner = |ty: &Ty, own: [&str; 2]| match ty {
                Ty::Named(.., all) if named(ty, own) => all.first().cloned(),
                _ => None,
            };
            let text = || {
                let part = inner(a, [PRELUDE_MODULE_NAME, "List"])?;
                inner(&part, [html::MODULE, "Node"])
            };
            accepts(a, v, bound)
                || !key.starts_with("aiv/")
                    && named(v, [PRELUDE_MODULE_NAME, "String"])
                    && text().is_some_and(|place| named(&place, [html::MODULE, "Inside"]))
        };
        let mut bound = Bindings::new();
        if let Some(required) = &self.returns
            && !accepts(&ret, required, &mut bound)
        {
            return false;
        }
        match &self.inputs {
            Inputs::Any(values) => values
                .iter()
                .any(|v| args.iter().any(|a| accepts(a, v, &mut bound.clone()))),
            Inputs::Exact(values) => {
                args.len() == values.len()
                    && args
                        .iter()
                        .zip(values)
                        .all(|(a, v)| accepts(a, v, &mut bound))
            }
            Inputs::Unrestricted => true,
        }
    }
}
