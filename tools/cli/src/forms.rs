//! When the provider adds a form to a reply, somebody has to decide what it
//! means. The author declares the new constructor, and the compiler asks for a
//! row in each `case` that decides by the type. A row `_` answers in its place,
//! and nobody notices. So where one row names a constructor of such a type, no
//! other row takes a constructor that does not exist yet.
//!
//! The question is asked as it is meant: would the rows still cover everything
//! with one more constructor? A row that only passes the value on is free, since
//! nothing there decides by the type.
use crate::{
    Diagnostic,
    outbound::{Destinations, PREFIX},
};
use aiv_core::{
    ast::{
        Pattern, TypedExpr, TypedModule, TypedPattern,
        visit::{self, Visit},
    },
    type_::{Type, TypeVar},
};
use aiv_transition::{Kind, Shape};
use std::collections::BTreeMap;

/// A type by its module and its name.
type Name = (String, String);
/// Each constructor and the number of its fields.
type Forms = Vec<(String, usize)>;
type Modules = BTreeMap<String, TypedModule>;

/// One column of a row.
#[derive(Clone, Copy)]
enum Cell<'a> {
    /// `_` or a name, by its place in the source. It takes every value.
    Any(u32),
    One(&'a TypedPattern),
    /// The elements of a list from here on, and what takes the rest of it.
    Items(&'a [TypedPattern], Option<u32>),
}

#[derive(Clone)]
struct Row<'a> {
    cells: Vec<Cell<'a>>,
    /// Its guard can refuse it, so it covers nothing for sure.
    guarded: bool,
}

/// What a cell asks for first, and the cells inside it.
enum Head<'a> {
    Any(u32),
    Node {
        key: String,
        inner: Vec<Cell<'a>>,
        ty: Option<Name>,
    },
}

struct Check<'a> {
    forms: &'a BTreeMap<Name, Forms>,
    modules: [&'a Modules; 2],
    /// The first row that hides a form, and the forms that it takes now.
    found: Option<(u32, String)>,
    /// shortcut: a table that needs more steps is accepted without an answer.
    /// Decide by one type at a time when a program has one.
    left: usize,
}

const STEPS: usize = 100_000;

fn named(ty: &Type) -> Option<Name> {
    match ty {
        Type::Named { module, name, .. } => Some((module.to_string(), name.to_string())),
        Type::Var { type_ } => match &*type_.borrow() {
            TypeVar::Link { type_ } => named(type_),
            _ => None,
        },
        _ => None,
    }
}

fn items<'a>(elements: &'a [TypedPattern], tail: Option<u32>) -> Head<'a> {
    let (key, inner) = match (elements, tail) {
        ([], Some(at)) => return Head::Any(at),
        ([], None) => ("[]", Vec::new()),
        ([first, rest @ ..], _) => ("[_]", vec![Cell::One(first), Cell::Items(rest, tail)]),
    };
    let ty = Some(("gleam".into(), "List".into()));
    let key = key.into();
    Head::Node { key, inner, ty }
}

fn head<'a>(cell: Cell<'a>) -> Head<'a> {
    let pattern = match cell {
        Cell::Any(at) => return Head::Any(at),
        Cell::Items(elements, tail) => return items(elements, tail),
        Cell::One(pattern) => pattern,
    };
    let literal = |key: String| Head::Node {
        key,
        inner: Vec::new(),
        ty: None,
    };
    match pattern {
        Pattern::Assign { pattern, .. } => head(Cell::One(pattern)),
        Pattern::Variable { .. } | Pattern::Discard { .. } | Pattern::Invalid { .. } => {
            Head::Any(pattern.location().start)
        }
        Pattern::Constructor {
            name, arguments, ..
        } => Head::Node {
            key: name.to_string(),
            inner: arguments.iter().map(|arg| Cell::One(&arg.value)).collect(),
            ty: named(&pattern.type_()),
        },
        Pattern::Tuple { elements, .. } => Head::Node {
            key: "#".into(),
            inner: elements.iter().map(Cell::One).collect(),
            ty: Some((String::new(), "#".into())),
        },
        Pattern::List { elements, tail, .. } => {
            items(elements, tail.as_ref().map(|tail| tail.location.start))
        }
        // Two spellings of one literal count as two. Then a row looks less
        // complete than it is, and nothing is refused for that.
        other => literal(format!("{:?}", other.location())),
    }
}

impl<'a> Check<'a> {
    /// How many keys a type has, if they can all be named.
    fn keys(&self, ty: &Name) -> Option<usize> {
        match (&*ty.0, &*ty.1) {
            ("", "#") | ("gleam", "Nil") => return Some(1),
            ("gleam", "List" | "Bool" | "Result") => return Some(2),
            _ => {}
        }
        let module = self.modules.iter().find_map(|all| all.get(&ty.0))?;
        let constructors = module.type_info.types_value_constructors.get(&*ty.1)?;
        Some(constructors.variants.len())
    }

    /// Whether the rows take every value. On the way it asks each column that
    /// decides by a form whether a new one would go unnoticed.
    fn covers(&mut self, rows: &[Row<'a>]) -> bool {
        self.left = self.left.saturating_sub(rows.len());
        let Some(first) = rows.first().filter(|_| self.left > 0) else {
            return false;
        };
        if first.cells.is_empty() {
            return rows.iter().any(|row| !row.guarded);
        }
        let heads: Vec<_> = rows.iter().map(|row| head(row.cells[0])).collect();
        let mut keys = BTreeMap::new();
        let mut ty = None;
        for one in &heads {
            if let Head::Node {
                key,
                inner,
                ty: own,
            } = one
            {
                keys.insert(key.clone(), inner.len());
                ty = ty.or(own.clone());
            }
        }
        // The rows for one key. Without a key those that name none, where a
        // constructor arrives that nobody has named.
        let of = |wanted: Option<(&str, usize)>| -> Vec<Row<'a>> {
            let rows = rows.iter().zip(&heads);
            let rows = rows.filter_map(|(row, head)| {
                let inner = match (head, wanted) {
                    (Head::Any(at), Some((_, count))) => vec![Cell::Any(*at); count],
                    (Head::Any(_), None) => Vec::new(),
                    (Head::Node { key, inner, .. }, Some((wanted, _))) if key == wanted => {
                        inner.clone()
                    }
                    _ => return None,
                };
                Some(Row {
                    cells: [&inner[..], &row.cells[1..]].concat(),
                    guarded: row.guarded,
                })
            });
            rows.collect()
        };
        let unnamed = self.covers(&of(None));
        let mut named = true;
        for (key, count) in &keys {
            named &= self.covers(&of(Some((key, *count))));
        }
        let forms = ty.as_ref().and_then(|ty| self.forms.get(ty));
        if let (Some(forms), true) = (forms, unnamed) {
            let hidden = heads.iter().find_map(|head| match head {
                Head::Any(at) => Some(*at),
                Head::Node { .. } => None,
            });
            let at = hidden.expect("a row that names none");
            // What no row names as a whole, for whoever writes the others.
            let mut quiet = Check {
                found: None,
                ..*self
            };
            let mut whole = |form: &str| {
                let named = rows
                    .iter()
                    .zip(&heads)
                    .filter_map(|(row, head)| match head {
                        Head::Node { key, inner, .. } if key == form => Some(Row {
                            cells: inner.clone(),
                            guarded: row.guarded,
                        }),
                        _ => None,
                    });
                quiet.covers(&named.collect::<Vec<_>>())
            };
            let open: Vec<_> = forms.iter().filter(|(form, _)| !whole(form)).collect();
            if self.found.as_ref().is_none_or(|(old, _)| at < *old) {
                let (module, _) = ty.as_ref().expect("a type with forms");
                self.found = Some((at, told(&module[PREFIX.len()..], &open)));
            }
        }
        match ty.as_ref().and_then(|ty| self.keys(ty)) {
            Some(all) if all == keys.len() => named,
            _ => named && unnamed,
        }
    }
}

fn told(module: &str, open: &[&(String, usize)]) -> String {
    let form = |(name, count): &&(String, usize)| match count {
        0 => format!("{module}.{name}"),
        n => format!("{module}.{name}({})", vec!["_"; *n].join(", ")),
    };
    let open: Vec<_> = open.iter().map(form).collect();
    format!(
        "This row would also take a form that the provider adds later, and nobody would decide about it. Name each one that has no row of its own: {}.",
        open.join(", ")
    )
}

impl<'a> Visit<'a> for Check<'a> {
    fn visit_typed_expr(&mut self, expr: &'a TypedExpr) {
        if let TypedExpr::Case { clauses, .. } = expr {
            let rows = clauses.iter().flat_map(|clause| {
                let all = std::iter::once(&clause.pattern).chain(&clause.alternative_patterns);
                all.map(|row| Row {
                    cells: row.iter().map(Cell::One).collect(),
                    guarded: clause.guard.is_some(),
                })
            });
            self.left = STEPS;
            self.covers(&rows.collect::<Vec<_>>());
        }
        visit::visit_typed_expr(self, expr);
    }
}

/// The types with alternatives that a reply of a contract can hold. What only the
/// program sends gets no new form from anybody else.
fn received(destinations: &Destinations) -> BTreeMap<Name, Forms> {
    fn reach(kind: &Kind, shapes: &BTreeMap<String, Shape>, found: &mut Vec<String>) {
        let name = match kind {
            Kind::List(inner) | Kind::Optional(inner) => return reach(inner, shapes, found),
            Kind::Named(name) if !found.contains(name) => name,
            _ => return,
        };
        found.push(name.clone());
        let fields = match &shapes[name] {
            Shape::Set(_) => Vec::new(),
            Shape::Record(fields) => fields.iter().collect(),
            Shape::Choice { cases, .. } => cases.iter().flat_map(|(_, fields)| fields).collect(),
        };
        for field in fields {
            reach(&field.kind, shapes, found);
        }
    }
    let mut forms = BTreeMap::new();
    for (name, d) in destinations
        .iter()
        .filter(|(_, d)| d.constructors.is_some())
    {
        let shapes = d.shapes().expect("validated types");
        let mut found = Vec::new();
        for reply in d.calls.values().map(|call| &call.reply).chain(&d.error) {
            reach(&Kind::Named(reply.clone()), &shapes, &mut found);
        }
        for ty in found {
            let own: Forms = match &shapes[&ty] {
                Shape::Record(_) => continue,
                Shape::Set(texts) => texts.iter().map(|text| (text.name.clone(), 0)).collect(),
                Shape::Choice { cases, other, .. } => {
                    let cases = cases
                        .iter()
                        .map(|(text, own)| (text.name.clone(), own.len()));
                    cases
                        .chain(other.iter().map(|name| (name.clone(), 1)))
                        .collect()
                }
            };
            forms.insert((format!("{PREFIX}{name}"), ty), own);
        }
    }
    forms
}

pub(crate) fn check(
    modules: &Modules,
    builtins: &Modules,
    destinations: &Destinations,
) -> Result<(), Diagnostic> {
    let forms = received(destinations);
    if forms.is_empty() {
        return Ok(());
    }
    for (name, ast) in modules {
        for fun in &ast.definitions.functions {
            let mut check = Check {
                forms: &forms,
                modules: [modules, builtins],
                found: None,
                left: STEPS,
            };
            for statement in &fun.body {
                check.visit_typed_statement(statement);
            }
            if let Some((at, why)) = check.found {
                return Err(Diagnostic::at("T007", name, at, why));
            }
        }
    }
    Ok(())
}
