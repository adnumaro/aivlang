//! Keep Unknown visible until a row names it. Gleam already requires every
//! constructor of an outcome or a wildcard. This pass removes the wildcard and
//! the other ways to read an outcome without looking at Unknown.
use crate::{Diagnostic, effects::function_name, outbound::OUTCOME};
use aiv_core::{
    ast::{
        BinOp, Pattern, TypedClause, TypedExpr, TypedModule, TypedPattern,
        visit::{self, Visit},
    },
    type_::{Type, TypeVar},
};
use std::collections::BTreeMap;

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
pub(crate) fn mentions(ty: &Type) -> bool {
    is_outcome(ty)
        || match ty {
            Type::Named { arguments, .. } => arguments.iter().any(|t| mentions(t)),
            Type::Tuple { elements } => elements.iter().any(|t| mentions(t)),
            Type::Var { type_ } => {
                matches!(&*type_.borrow(), TypeVar::Link { type_ } if mentions(type_))
            }
            Type::Fn { .. } => false,
        }
}

/// `outbound.Unknown(_, _)` with nothing narrowed.
fn names_unknown(pattern: &TypedPattern) -> bool {
    match pattern {
        Pattern::Assign { pattern, .. } => names_unknown(pattern),
        Pattern::Constructor {
            name,
            type_,
            arguments,
            ..
        } => {
            name == "Unknown"
                && is_outcome(type_)
                && arguments.iter().all(|arg| arg.value.always_matches())
        }
        _ => false,
    }
}

/// The position of a wildcard or name that would match any outcome.
fn absorbs(pattern: &TypedPattern) -> Option<u32> {
    match pattern {
        Pattern::Variable {
            location, type_, ..
        }
        | Pattern::Discard {
            location, type_, ..
        } => mentions(type_).then_some(location.start),
        Pattern::Assign { pattern, .. } => absorbs(pattern),
        Pattern::Constructor { arguments, .. } => {
            arguments.iter().find_map(|arg| absorbs(&arg.value))
        }
        Pattern::Tuple { elements, .. } => elements.iter().find_map(absorbs),
        Pattern::List { elements, tail, .. } => elements
            .iter()
            .find_map(absorbs)
            .or_else(|| tail.as_ref().and_then(|t| absorbs(&t.pattern))),
        _ => None,
    }
}

struct Rows<'a> {
    modules: &'a BTreeMap<String, TypedModule>,
    found: Option<(u32, &'static str)>,
}

const ROW: &str = "This row also matches outbound.Unknown. Add the row outbound.Unknown(_, _) before it and decide what an unanswered request means.";
const EQUAL: &str =
    "Comparing outcomes hides outbound.Unknown. Match the outcome with case and name its rows.";
const PASS: &str = "This function accepts any value and could drop outbound.Unknown. Declare its parameter as outbound.Outcome(reply, refusal).";

impl Rows<'_> {
    fn report(&mut self, at: u32, message: &'static str) {
        self.found.get_or_insert((at, message));
    }

    fn clauses(&mut self, clauses: &[TypedClause]) {
        // A later wildcard is safe only after one row takes every Unknown.
        let mut taken = false;
        for clause in clauses {
            for row in std::iter::once(&clause.pattern).chain(&clause.alternative_patterns) {
                for pattern in row {
                    if !(taken && pattern.always_matches())
                        && let Some(at) = absorbs(pattern)
                    {
                        self.report(at, ROW);
                    }
                }
                taken |= clause.guard.is_none() && matches!(&row[..], [one] if names_unknown(one));
            }
        }
    }
}

impl<'ast> Visit<'ast> for Rows<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        match expr {
            TypedExpr::Case {
                subjects, clauses, ..
            } if subjects.iter().any(|s| mentions(&s.type_())) => self.clauses(clauses),
            TypedExpr::BinOp {
                operator: BinOp::Eq | BinOp::NotEq,
                operator_start,
                left,
                ..
            } if mentions(&left.type_()) => self.report(*operator_start, EQUAL),
            TypedExpr::Call { fun, arguments, .. } => {
                let declared = function_name(fun).and_then(|key| {
                    let (module, name) = key.split_once('.')?;
                    let value = self.modules.get(module)?.type_info.values.get(name)?;
                    Some(value.type_.fn_types()?.0)
                });
                for (arg, ty) in arguments.iter().zip(declared.iter().flatten()) {
                    if mentions(&arg.value.type_()) && !mentions(ty) {
                        self.report(arg.value.location().start, PASS);
                    }
                }
            }
            _ => {}
        }
        visit::visit_typed_expr(self, expr);
    }
}

pub(crate) fn check(modules: &BTreeMap<String, TypedModule>) -> Result<(), Diagnostic> {
    for (name, ast) in modules {
        // A type that stores an outcome would carry it past this check.
        for data in &ast.definitions.custom_types {
            for field in data.constructors.iter().flat_map(|c| &c.arguments) {
                if mentions(&field.type_) {
                    return Err(Diagnostic::at(
                        "T005",
                        name,
                        data.location.start,
                        "Settle an outcome before storing it. A declared type that holds outbound.Outcome could hide outbound.Unknown from a later row.",
                    ));
                }
            }
        }
        for fun in &ast.definitions.functions {
            let mut rows = Rows {
                modules,
                found: None,
            };
            rows.visit_typed_function(fun);
            if let Some((at, message)) = rows.found {
                return Err(Diagnostic::at("T005", name, at, message));
            }
        }
    }
    Ok(())
}
