//! Keep Unknown visible until a row names it. An outcome has three uses. A
//! `case` can match it with a row for Unknown, a call can pass it to a
//! parameter declared for it, and a function can return it. Any other use
//! could lose the difference between a failure and a lost reply. The use must
//! happen on every path, because a branch that ignores it answers for it.
use crate::{Diagnostic, effects::function_name, equations::names, outbound::OUTCOME};
use aiv_core::{
    ast::{
        BinOp, Pattern, Statement, TypedClause, TypedClauseGuard, TypedExpr, TypedModule,
        TypedPattern, TypedStatement,
        visit::{self, Visit},
    },
    type_::{Type, TypeVar},
};
use std::collections::{BTreeMap, BTreeSet};

fn is_outcome(ty: &Type) -> bool {
    match ty {
        Type::Named { module, name, .. } => module == OUTCOME && name == "Outcome",
        Type::Var { type_ } => {
            matches!(&*type_.borrow(), TypeVar::Link { type_ } if is_outcome(type_))
        }
        _ => false,
    }
}

/// An outcome, or a container that holds one.
fn mentions(ty: &Type) -> bool {
    is_outcome(ty)
        || match ty {
            Type::Named { arguments, .. } => arguments.iter().any(|t| mentions(t)),
            Type::Tuple { elements } => elements.iter().any(|t| mentions(t)),
            Type::Var { type_ } => {
                matches!(&*type_.borrow(), TypeVar::Link { type_ } if mentions(type_))
            }
            Type::Fn { arguments, return_ } => {
                arguments.iter().any(|t| mentions(t)) || mentions(return_)
            }
        }
}

/// `Unknown(..)` with nothing narrowed.
fn names_unknown(pattern: &TypedPattern) -> bool {
    match pattern {
        Pattern::Assign { pattern, .. } => names_unknown(pattern),
        Pattern::Constructor {
            name, arguments, ..
        } => name == "Unknown" && arguments.iter().all(|arg| arg.value.always_matches()),
        _ => false,
    }
}

const ROW: &str = "This row also matches Unknown. Add the row Unknown(..) before it and decide what an unanswered request means.";
const USE: &str = "This use could hide Unknown. Match the outcome with case, pass it to a parameter declared as Outcome(reply, refusal), or return it.";
const HOLD: &str = "Settle an outcome before storing it. A value that holds an Outcome could hide Unknown from a later row.";
const PATH: &str = "Some path ignores this outcome, and it could be Unknown. Match it, pass it on or return it on every path. Bind it after the decisions that do not need it.";

/// What the surrounding expression does with a value.
#[derive(Clone, Copy, Default, PartialEq)]
enum Place {
    /// Matched, returned, bound to a name or passed to a declared parameter.
    Accepts,
    #[default]
    Refuses,
}

struct Flow<'a> {
    modules: &'a BTreeMap<String, TypedModule>,
    place: Place,
    /// Outcomes in scope, innermost last. A later name hides an earlier one.
    scope: Vec<(String, usize)>,
    next: usize,
    /// Bindings that every path so far has used.
    used: BTreeSet<usize>,
    found: Option<(u32, &'static str)>,
}

impl<'a> Flow<'a> {
    fn report(&mut self, at: u32, message: &'static str) {
        self.found.get_or_insert((at, message));
    }

    fn bind(&mut self, name: &str) -> usize {
        self.next += 1;
        self.scope.push((name.to_owned(), self.next));
        self.next
    }

    fn at(&mut self, place: Place, expr: &'a TypedExpr) {
        self.place = place;
        self.visit_typed_expr(expr);
    }

    /// Evaluate something that may not run. Only its mistakes count.
    fn maybe(&mut self, expr: &'a TypedExpr) {
        let before = self.used.clone();
        self.at(Place::Refuses, expr);
        self.used = before;
    }

    /// A sequence ends its own names and must have used each of them.
    fn finish(&mut self, depth: usize, bound: Vec<(usize, u32)>) {
        self.scope.truncate(depth);
        for (id, at) in bound {
            if !self.used.contains(&id) {
                self.report(at, PATH);
            }
        }
    }

    fn sequence(&mut self, place: Place, statements: &'a [TypedStatement]) {
        let depth = self.scope.len();
        let mut bound = Vec::new();
        for (i, statement) in statements.iter().enumerate() {
            match statement {
                Statement::Expression(expr) => {
                    let last = i + 1 == statements.len();
                    self.at(if last { place } else { Place::Refuses }, expr);
                }
                Statement::Assignment(let_) if is_outcome(&let_.value.type_()) => {
                    self.at(Place::Accepts, &let_.value);
                    match &let_.pattern {
                        Pattern::Variable { location, name, .. } => {
                            bound.push((self.bind(name), location.start));
                        }
                        // A discard and a partial match both drop Unknown.
                        _ => self.report(let_.location.start, USE),
                    }
                }
                _ => {
                    self.place = Place::Refuses;
                    self.visit_typed_statement(statement);
                }
            }
        }
        self.finish(depth, bound);
    }

    fn clauses(&mut self, place: Place, outcome: bool, clauses: &'a [TypedClause]) {
        // A later wildcard is safe only after one row takes every Unknown.
        let mut taken = false;
        let before = self.used.clone();
        let mut common: Option<BTreeSet<usize>> = None;
        for clause in clauses {
            let depth = self.scope.len();
            for row in std::iter::once(&clause.pattern).chain(&clause.alternative_patterns) {
                if !outcome {
                    continue;
                }
                let [pattern] = &row[..] else {
                    self.report(clause.location.start, USE);
                    continue;
                };
                if pattern.always_matches() && !taken {
                    self.report(pattern.location().start, ROW);
                }
                // Unknown already has its row, so this name carries no duty.
                for variable in pattern.bound_variables() {
                    self.bind(&variable.name());
                }
                taken |= clause.guard.is_none() && names_unknown(pattern);
            }
            if let Some(guard) = &clause.guard {
                self.visit_typed_clause_guard(guard);
            }
            self.used = before.clone();
            self.at(place, &clause.then);
            self.scope.truncate(depth);
            common = Some(match common {
                Some(paths) => paths.intersection(&self.used).copied().collect(),
                None => self.used.clone(),
            });
        }
        self.used = common.unwrap_or(before);
    }

    /// The parameter types that a function declares, before a call narrows them.
    fn declared(&self, fun: &TypedExpr) -> Vec<bool> {
        let types = function_name(fun).and_then(|key| {
            let (module, name) = key.split_once('.')?;
            let value = self.modules.get(module)?.type_info.values.get(name)?;
            Some(value.type_.fn_types()?.0)
        });
        types.iter().flatten().map(|ty| is_outcome(ty)).collect()
    }
}

impl<'a> Visit<'a> for Flow<'a> {
    fn visit_typed_expr(&mut self, expr: &'a TypedExpr) {
        let place = std::mem::take(&mut self.place);
        let at = expr.location().start;
        let ty = expr.type_();
        // A function that takes or returns an outcome is only called by name.
        let callee = matches!(&*ty, Type::Fn { .. });
        if is_outcome(&ty) {
            if place == Place::Refuses {
                self.report(at, USE);
            }
        } else if !callee && mentions(&ty) {
            self.report(at, HOLD);
        }
        match expr {
            TypedExpr::Var { name, .. } if is_outcome(&ty) => {
                if let Some((_, id)) = self.scope.iter().rev().find(|(n, _)| name == n) {
                    self.used.insert(*id);
                }
            }
            TypedExpr::Block { statements, .. } => self.sequence(place, statements),
            // Each stage is a name that only the next stage reads.
            TypedExpr::Pipeline {
                first_value,
                assignments,
                finally,
                ..
            } => {
                let depth = self.scope.len();
                let mut bound = Vec::new();
                for stage in std::iter::once(first_value).chain(assignments.iter().map(|(a, _)| a))
                {
                    let outcome = is_outcome(&stage.value.type_());
                    self.at(
                        if outcome {
                            Place::Accepts
                        } else {
                            Place::Refuses
                        },
                        &stage.value,
                    );
                    if outcome {
                        bound.push((self.bind(&stage.name), stage.location.start));
                    }
                }
                self.at(place, finally);
                self.finish(depth, bound);
            }
            TypedExpr::Call { fun, arguments, .. } => {
                let declared = self.declared(fun);
                self.visit_typed_expr(fun);
                for (i, arg) in arguments.iter().enumerate() {
                    let accepts = declared.get(i).copied().unwrap_or_default();
                    self.at(
                        if accepts {
                            Place::Accepts
                        } else {
                            Place::Refuses
                        },
                        &arg.value,
                    );
                }
            }
            TypedExpr::Case {
                subjects, clauses, ..
            } => {
                let outcome = subjects.iter().any(|s| is_outcome(&s.type_()));
                for subject in subjects {
                    self.at(
                        if outcome {
                            Place::Accepts
                        } else {
                            Place::Refuses
                        },
                        subject,
                    );
                }
                self.clauses(place, outcome, clauses);
            }
            TypedExpr::BinOp {
                operator: BinOp::And | BinOp::Or,
                left,
                right,
                ..
            } => {
                self.at(Place::Refuses, left);
                self.maybe(right);
            }
            // A closure may never run, and it outlives the names around it.
            TypedExpr::Fn { body, .. } => {
                let before = self.used.clone();
                self.sequence(Place::Refuses, body);
                self.used = before;
            }
            // The core visitor skips this one.
            TypedExpr::PositionalAccess { record, .. } => self.at(Place::Refuses, record),
            _ => visit::visit_typed_expr(self, expr),
        }
    }

    fn visit_typed_clause_guard(&mut self, guard: &'a TypedClauseGuard) {
        if mentions(&guard.type_()) {
            self.report(guard.location().start, USE);
        }
        visit::visit_typed_clause_guard(self, guard);
    }
}

pub(crate) fn check(
    modules: &BTreeMap<String, TypedModule>,
    bare: &names::Bare,
) -> Result<(), Diagnostic> {
    for (name, ast) in modules {
        // A module that sees another Unknown has to write which one it means.
        let unknown = names::written(bare, name, OUTCOME, "Unknown");
        // A type that stores an outcome would carry it past this check.
        for data in &ast.definitions.custom_types {
            for field in data.constructors.iter().flat_map(|c| &c.arguments) {
                if mentions(&field.type_) {
                    return Err(Diagnostic::at("T005", name, data.location.start, HOLD));
                }
            }
        }
        for constant in &ast.definitions.constants {
            if mentions(&constant.type_) {
                return Err(Diagnostic::at("T005", name, constant.location.start, HOLD));
            }
        }
        for fun in &ast.definitions.functions {
            let mut flow = Flow {
                modules,
                place: Place::default(),
                scope: Vec::new(),
                next: 0,
                used: BTreeSet::new(),
                found: None,
            };
            let mut parameters = Vec::new();
            for arg in &fun.arguments {
                if is_outcome(&arg.type_) {
                    // A discarded parameter has no name that could be used.
                    let id = flow.bind(arg.get_variable_name().map_or("", |n| n.as_str()));
                    parameters.push((id, arg.location.start));
                } else if mentions(&arg.type_) {
                    flow.report(arg.location.start, HOLD);
                }
            }
            flow.sequence(Place::Accepts, &fun.body);
            flow.finish(0, parameters);
            if let Some((at, message)) = flow.found {
                return Err(Diagnostic::at("T005", name, at, message.replace("Unknown", &unknown)));
            }
        }
    }
    Ok(())
}
