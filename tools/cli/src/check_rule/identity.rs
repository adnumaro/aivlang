//! Follow the acting identity through a checked operation and collect every
//! comparison it takes part in. A use this walk cannot follow stops the check.
//! It must never count as covered.
use crate::{effects, project::Checked};
use aiv_core::{
    ast::{
        ArgNames, BinOp, Pattern, Statement, TypedAssignment, TypedClauseGuard, TypedExpr as Expr,
        visit::{self, Visit},
    },
    type_::{TypedCallArg, ValueConstructorVariant},
};
use src_span::SrcSpan;
use std::collections::{BTreeMap, BTreeSet};

/// A parameter of the operation followed by the fields read from it.
pub(super) type Path = Vec<String>;

pub(super) struct Comparison {
    pub module: String,
    pub equal: bool,
    pub left: SrcSpan,
    pub right: SrcSpan,
    /// The operand that carries the acting identity.
    pub actor: SrcSpan,
}

pub(super) struct Walk<'a> {
    app: &'a Checked,
    actor: &'a [String],
    module: String,
    // Binding sites, not spellings. Offsets are unique within one module.
    bound: BTreeMap<u32, Path>,
    comparing: bool,
    seen: BTreeSet<(String, Vec<Option<Path>>)>,
    pub found: Vec<Comparison>,
    /// First use outside the supported forms, as module and offset.
    pub lost: Option<(String, u32)>,
}

pub(super) fn walk<'a>(
    app: &'a Checked,
    operation: &str,
    parameters: &[String],
    actor: &'a [String],
) -> Walk<'a> {
    let mut walk = Walk {
        app,
        actor,
        module: String::new(),
        bound: BTreeMap::new(),
        comparing: false,
        seen: BTreeSet::new(),
        found: Vec::new(),
        lost: None,
    };
    let paths = parameters.iter().map(|name| Some(vec![name.clone()]));
    walk.enter(operation, paths.collect());
    walk
}

impl Walk<'_> {
    fn enter(&mut self, operation: &str, paths: Vec<Option<Path>>) {
        let app = self.app;
        let Some((module, name)) = operation.split_once('.') else {
            return;
        };
        if !self.seen.insert((operation.to_string(), paths.clone())) {
            return;
        }
        let functions = &app.modules[module].definitions.functions;
        let fun = functions
            .iter()
            .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
            .expect("checked application function");
        let mut bound = BTreeMap::new();
        for (arg, path) in fun.arguments.iter().zip(paths) {
            if let (
                ArgNames::Named { location, .. }
                | ArgNames::NamedLabelled {
                    name_location: location,
                    ..
                },
                Some(path),
            ) = (&arg.names, path)
            {
                bound.insert(location.start, path);
            }
        }
        let bound = std::mem::replace(&mut self.bound, bound);
        let module = std::mem::replace(&mut self.module, module.to_string());
        let comparing = std::mem::take(&mut self.comparing);
        self.visit_typed_function(fun);
        (self.bound, self.module, self.comparing) = (bound, module, comparing);
    }

    fn path(&self, mut expr: &Expr) -> Option<Path> {
        while let Expr::Block { statements, .. } = expr
            && let [Statement::Expression(inner)] = statements.as_slice()
        {
            expr = inner;
        }
        match expr {
            Expr::Var { constructor, .. } => match &constructor.variant {
                ValueConstructorVariant::LocalVariable { location, .. } => {
                    self.bound.get(&location.start).cloned()
                }
                _ => None,
            },
            Expr::RecordAccess { record, label, .. } => {
                let mut path = self.path(record)?;
                path.push(label.to_string());
                Some(path)
            }
            _ => None,
        }
    }

    fn guard_path(&self, guard: &TypedClauseGuard) -> Option<Path> {
        match guard {
            TypedClauseGuard::Block { value, .. } => self.guard_path(value),
            TypedClauseGuard::Var {
                definition_location,
                ..
            } => self.bound.get(&definition_location.start).cloned(),
            TypedClauseGuard::FieldAccess {
                container, label, ..
            } => {
                let mut path = self.guard_path(container)?;
                path.push(label.to_string());
                Some(path)
            }
            _ => None,
        }
    }

    // A whole record carries the identity it contains.
    fn carries(&self, path: &Option<Path>) -> bool {
        path.as_ref().is_some_and(|p| self.actor.starts_with(p))
    }

    fn lose(&mut self, at: SrcSpan) {
        self.lost.get_or_insert((self.module.clone(), at.start));
    }

    fn compare(&mut self, operator: BinOp, [left, right]: [(SrcSpan, bool); 2]) {
        let Some((actor, _)) = [left, right].into_iter().find(|(_, carries)| *carries) else {
            return;
        };
        let known = |c: &Comparison| c.module == self.module && c.left == left.0;
        if !self.found.iter().any(known) {
            self.found.push(Comparison {
                module: self.module.clone(),
                equal: operator == BinOp::Eq,
                left: left.0,
                right: right.0,
                actor,
            });
        }
    }

    // Storing the identity in a record is data flow. Comparing that record
    // later would hide the identity, so inside a comparison it is lost.
    fn arguments(&mut self, arguments: &[TypedCallArg], followed: bool) {
        for arg in arguments {
            if !(followed && self.carries(&self.path(&arg.value))) {
                self.visit_typed_expr(&arg.value);
            }
        }
    }
}

impl<'ast> Visit<'ast> for Walk<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast Expr) {
        if let path @ Some(_) = self.path(expr) {
            if self.carries(&path) {
                self.lose(expr.location());
            }
            return;
        }
        match expr {
            Expr::BinOp {
                operator: operator @ (BinOp::Eq | BinOp::NotEq),
                left,
                right,
                ..
            } => {
                let outer = std::mem::replace(&mut self.comparing, true);
                let sides = [left, right].map(|e| (e.location(), self.carries(&self.path(e))));
                self.compare(*operator, sides);
                for (side, (_, carries)) in [left, right].into_iter().zip(sides) {
                    if !carries {
                        self.visit_typed_expr(side);
                    }
                }
                self.comparing = outer;
            }
            Expr::Call { fun, arguments, .. } => {
                let name = effects::function_name(fun).filter(|n| {
                    n.split_once('.')
                        .is_some_and(|(m, _)| self.app.modules.contains_key(m))
                });
                let stores = fun.is_record_constructor_function() && !self.comparing;
                self.arguments(arguments, name.is_some() || stores);
                if let Some(name) = name {
                    let paths: Vec<_> = arguments
                        .iter()
                        .map(|arg| {
                            Some(self.path(&arg.value))
                                .filter(|p| self.carries(p))
                                .flatten()
                        })
                        .collect();
                    if paths.iter().any(Option::is_some) {
                        self.enter(&name, paths);
                    }
                } else {
                    self.visit_typed_expr(fun);
                }
            }
            Expr::RecordUpdate {
                updated_record,
                arguments,
                ..
            } => {
                self.visit_typed_expr(updated_record);
                self.arguments(arguments, !self.comparing);
            }
            // The generic visitor omits this child.
            Expr::PositionalAccess { record, .. } => self.visit_typed_expr(record),
            _ => visit::visit_typed_expr(self, expr),
        }
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        let path = self.path(&assignment.value);
        if self.carries(&path)
            && let Pattern::Variable { location, .. } = &assignment.pattern
        {
            self.bound.insert(location.start, path.unwrap());
        } else {
            visit::visit_typed_assignment(self, assignment);
        }
    }

    fn visit_typed_clause_guard(&mut self, guard: &'ast TypedClauseGuard) {
        if let path @ Some(_) = self.guard_path(guard) {
            if self.carries(&path) {
                self.lose(guard.location());
            }
            return;
        }
        if let TypedClauseGuard::BinaryOperator {
            operator: operator @ (BinOp::Eq | BinOp::NotEq),
            left,
            right,
            ..
        } = guard
        {
            let sides = [left, right].map(|g| (g.location(), self.carries(&self.guard_path(g))));
            self.compare(*operator, sides);
            for (side, (_, carries)) in [left, right].into_iter().zip(sides) {
                if !carries {
                    self.visit_typed_clause_guard(side);
                }
            }
        } else {
            visit::visit_typed_clause_guard(self, guard);
        }
    }
}
