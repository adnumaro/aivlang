//! What a function does when one of its arguments is a value of a certain constructor. The
//! effects of a view are those of all its pages together. A host has to know them for each
//! one: a page that reads nothing can be a file.
use crate::{
    effects::{Primitive, function_name, primitive},
    project::Checked,
};
use aiv_core::{
    ast::{
        AssignmentKind, Pattern, TypedAssert, TypedAssignment, TypedExpr, TypedFunction,
        TypedPattern,
        visit::{self, Visit},
    },
    type_::ValueConstructorVariant,
};
use std::collections::BTreeSet;

struct Reach<'a> {
    app: &'a Checked,
    constructor: &'a str,
    /// The functions that were read for their acts alone.
    whole: BTreeSet<String>,
    /// Each function and the parameter that had the value.
    seen: BTreeSet<(String, usize)>,
    found: BTreeSet<String>,
    /// The acts that it builds, each of which it offers.
    asks: BTreeSet<String>,
    /// Each call of aiv/html with its module, its place and a text that comes first.
    calls: Vec<Said>,
    module: &'a str,
    /// Where the names that hold the value were given, in the function that is read.
    held: BTreeSet<u32>,
}

pub(crate) fn function<'a>(app: &'a Checked, name: &str) -> Option<&'a TypedFunction> {
    let (module, own) = name.split_once('.')?;
    let mut all = app.modules.get(module)?.definitions.functions.iter();
    all.find(|fun| fun.name.as_ref().is_some_and(|(_, name)| name == own))
}

/// A call of a function of aiv/html.
pub(crate) struct Said {
    pub(crate) name: String,
    pub(crate) module: String,
    pub(crate) at: u32,
    /// Its first value, if it is a text in the source.
    pub(crate) first: Option<String>,
}

/// What a function says with aiv/html if its first value is this constructor.
pub(crate) fn said(app: &Checked, function: &str, constructor: &str) -> Vec<Said> {
    let mut reach = Reach::new(app, constructor);
    reach.enter(function, 0);
    reach.calls
}

/// What the view does for this constructor, and the acts that it offers there.
pub(super) fn effects(
    app: &Checked,
    view: &str,
    constructor: &str,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut reach = Reach::new(app, constructor);
    reach.enter(view, 0);
    (reach.found, reach.asks)
}

/// Whether a pattern takes the value, and whether it takes every one of this constructor.
fn takes(pattern: &TypedPattern, constructor: &str) -> (bool, bool) {
    match pattern {
        Pattern::Variable { .. } | Pattern::Discard { .. } => (true, true),
        Pattern::Assign { pattern, .. } => takes(pattern, constructor),
        Pattern::Constructor {
            name, arguments, ..
        } if name == constructor => (true, arguments.iter().all(|arg| arg.value.always_matches())),
        Pattern::Constructor { .. } => (false, false),
        _ => (true, false),
    }
}

impl<'a> Reach<'a> {
    fn new(app: &'a Checked, constructor: &'a str) -> Self {
        Reach {
            app,
            constructor,
            whole: BTreeSet::new(),
            seen: BTreeSet::new(),
            found: BTreeSet::new(),
            asks: BTreeSet::new(),
            calls: Vec::new(),
            module: "",
            held: BTreeSet::new(),
        }
    }

    fn enter(&mut self, name: &str, at: usize) {
        let Some(fun) = function(self.app, name).filter(|_| self.seen.insert((name.into(), at)))
        else {
            return;
        };
        let own = name
            .split_once('.')
            .and_then(|(module, _)| self.app.modules.get_key_value(module));
        let outside =
            std::mem::replace(&mut self.module, own.map_or("", |(name, _)| name.as_str()));
        let own = fun.arguments.get(at).map(|arg| arg.location.start);
        let outer = std::mem::replace(&mut self.held, own.into_iter().collect());
        fun.body
            .iter()
            .for_each(|statement| self.visit_typed_statement(statement));
        self.held = outer;
        self.module = outside;
    }

    fn holds(&self, expr: &TypedExpr) -> bool {
        matches!(expr, TypedExpr::Var { constructor, .. }
            if matches!(&constructor.variant, ValueConstructorVariant::LocalVariable { location, .. }
                if self.held.contains(&location.start)))
    }

    /// The acts of a function that does not get the value, and of all that it calls.
    fn offers(&mut self, name: &str) {
        let (Some(acts), app) = (&self.app.acts, self.app) else {
            return;
        };
        let mut next = vec![name.to_owned()];
        while let Some(name) = next.pop() {
            if let Some(fun) = function(app, &name).filter(|_| self.whole.insert(name.clone())) {
                self.asks
                    .extend(crate::acts::built(&fun.body, &acts.module));
                next.extend(crate::describe::uses(fun));
            }
        }
    }

    fn abort(&mut self) {
        self.found.insert("Abort".into());
    }
}

impl<'ast> Visit<'ast> for Reach<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let Some(acts) = &self.app.acts {
            self.asks.extend(crate::acts::offered(expr, &acts.module));
        }
        match expr {
            TypedExpr::Call { fun, arguments, .. } => {
                if let Some(name) = function_name(fun) {
                    if let Some(own) = name.strip_prefix("aiv/html.") {
                        let first = match arguments.first().map(|arg| &arg.value) {
                            Some(TypedExpr::String { value, .. }) => Some(value.to_string()),
                            _ => None,
                        };
                        self.calls.push(Said {
                            name: own.to_owned(),
                            module: self.module.to_owned(),
                            at: expr.location().start,
                            first,
                        });
                    }
                    match primitive(&name) {
                        Some(Primitive::Pure) => {}
                        Some(Primitive::Effect(effect)) => drop(self.found.insert(effect)),
                        None => match arguments.iter().position(|arg| self.holds(&arg.value)) {
                            Some(at) if function(self.app, &name).is_some() => {
                                self.enter(&name, at)
                            }
                            _ => {
                                self.found.extend(
                                    self.app.effects.get(&name).into_iter().flatten().cloned(),
                                );
                                // Its effects are known, and what it offers is not.
                                self.offers(&name);
                            }
                        },
                    }
                }
            }
            TypedExpr::Case {
                subjects, clauses, ..
            } => {
                let Some(at) = subjects.iter().position(|subject| self.holds(subject)) else {
                    return visit::visit_typed_expr(self, expr);
                };
                subjects
                    .iter()
                    .for_each(|subject| self.visit_typed_expr(subject));
                for clause in clauses {
                    let rows = std::iter::once(&clause.pattern).chain(&clause.alternative_patterns);
                    let rows: Vec<_> = rows.collect();
                    let own: Vec<_> = rows
                        .iter()
                        .map(|row| takes(&row[at], self.constructor))
                        .collect();
                    if own.iter().all(|(some, _)| !some) {
                        continue;
                    }
                    // A name for the whole value, and not for one of its fields.
                    self.held
                        .extend(rows.iter().filter_map(|row| match &row[at] {
                            Pattern::Variable { location, .. }
                            | Pattern::Assign { location, .. } => Some(location.start),
                            _ => None,
                        }));
                    if let Some(guard) = &clause.guard {
                        self.visit_typed_clause_guard(guard);
                    }
                    self.visit_typed_expr(&clause.then);
                    let others = |row: &&&Vec<TypedPattern>| {
                        let mut all = row.iter().enumerate();
                        all.all(|(i, pattern)| i == at || pattern.always_matches())
                    };
                    let every = rows
                        .iter()
                        .zip(&own)
                        .any(|(row, (_, every))| *every && others(&row));
                    // No later row gets the value.
                    if every && clause.guard.is_none() {
                        return;
                    }
                }
                return;
            }
            TypedExpr::Echo { .. } => drop(self.found.insert("Print".into())),
            TypedExpr::Panic { .. } | TypedExpr::Todo { .. } => self.abort(),
            _ => {}
        }
        visit::visit_typed_expr(self, expr);
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        if matches!(assignment.kind, AssignmentKind::Assert { .. }) {
            self.abort();
        }
        if let Pattern::Variable { location, .. } = &assignment.pattern
            && self.holds(&assignment.value)
        {
            self.held.insert(location.start);
        }
        visit::visit_typed_assignment(self, assignment);
    }

    fn visit_typed_assert(&mut self, assert: &'ast TypedAssert) {
        self.abort();
        visit::visit_typed_assert(self, assert);
    }
}
