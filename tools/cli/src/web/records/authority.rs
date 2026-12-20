//! Discovery only. A necessary condition for a successful vote never grants access.
use aiv_core::{
    analyse::Inferred,
    ast::{ArgNames, BinOp, Pattern, Statement, TypedClause, TypedExpr as Expr, TypedFunction},
    type_::{PRELUDE_MODULE_NAME, ValueConstructorVariant, error::VariableDeclaration},
};
use src_span::SrcSpan;

// The record signature and host context have already been checked by handler.
pub(super) fn relation(fun: &TypedFunction) -> Option<&'static str> {
    let ArgNames::Named { location, .. } = &fun.arguments.first()?.names else {
        return None;
    };
    let [Statement::Expression(body)] = fun.body.as_slice() else {
        return None;
    };
    let Expr::Case {
        subjects, clauses, ..
    } = ungroup(body)
    else {
        return None;
    };
    let ([condition], [accept, reject]) = (subjects.as_slice(), clauses.as_slice()) else {
        return None;
    };
    // Decision rows lower the final fallback to False. A further decision or
    // a computed Result in either arm is outside this proof.
    if !branch(accept, "True", "Ok") || !branch(reject, "False", "Error") {
        return None;
    }

    let mut required = None;
    let mut terms = vec![condition];
    while let Some(term) = terms.pop() {
        match ungroup(term) {
            Expr::BinOp {
                operator: BinOp::And,
                left,
                right,
                ..
            } => {
                terms.extend([left.as_ref(), right.as_ref()]);
            }
            Expr::BinOp {
                operator: BinOp::Or,
                ..
            }
            | Expr::Case { .. }
            | Expr::Block { .. } => {
                return None;
            }
            Expr::BinOp {
                operator,
                left,
                right,
                ..
            } if matches!(
                (field(left, *location), field(right, *location)),
                (Some("actor"), Some("author")) | (Some("author"), Some("actor"))
            ) =>
            {
                let relation = match operator {
                    BinOp::Eq => "author",
                    BinOp::NotEq => "other-actor",
                    _ => return None,
                };
                if required
                    .replace(relation)
                    .is_some_and(|prior| prior != relation)
                {
                    return None;
                }
            }
            // Other conjuncts may still deny the operation.
            _ => {}
        }
    }
    required
}

fn ungroup(mut e: &Expr) -> &Expr {
    while let Expr::Block { statements, .. } = e
        && let [Statement::Expression(inner)] = statements.as_slice()
    {
        e = inner;
    }
    e
}

fn branch(clause: &TypedClause, boolean: &str, result: &str) -> bool {
    if let [
        Pattern::Constructor {
            constructor: Inferred::Known(c),
            arguments,
            ..
        },
    ] = clause.pattern.as_slice()
        && clause.guard.is_none()
        && clause.alternative_patterns.is_empty()
        && c.module == PRELUDE_MODULE_NAME
        && c.name == boolean
        && arguments.is_empty()
        && let Expr::Call { fun, arguments, .. } = ungroup(&clause.then)
        && let [arg] = arguments.as_slice()
    {
        builtin(fun, result) && (result == "Ok" || builtin(&arg.value, "Nil"))
    } else {
        false
    }
}

fn builtin(expr: &Expr, expected: &str) -> bool {
    matches!(ungroup(expr), Expr::Var { constructor, .. }
        if matches!(&constructor.variant, ValueConstructorVariant::Record { module, name, .. }
            if module == PRELUDE_MODULE_NAME && name == expected))
}

// Compare the binding site, not the spelling of the variable.
fn field(expr: &Expr, context: SrcSpan) -> Option<&str> {
    if let Expr::RecordAccess { record, label, .. } = ungroup(expr)
        && let Expr::Var { constructor, .. } = ungroup(record)
        && let ValueConstructorVariant::LocalVariable { location, origin } = &constructor.variant
        && *location == context
        && matches!(
            origin.declaration,
            VariableDeclaration::FunctionParameter { index: 0, .. }
        )
    {
        Some(label.as_str())
    } else {
        None
    }
}
