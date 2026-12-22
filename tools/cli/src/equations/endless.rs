//! A call to itself that cannot stop. An equation without effects gives the same answer
//! for the same values. If a call to itself keeps every value that led to it, it takes the
//! same way again and never ends. Anything else is left alone, so this never refuses a
//! program that could end.
use super::{Diagnostic, Token, canonical::ungroup, declarations, scan};
use aiv_core::{
    ast::{
        BinOp, CallArg, ClauseGuard, Pattern, TypedAssignment, TypedClause, TypedClauseGuard,
        TypedExpr, TypedFunction, TypedModule, TypedPattern, TypedStatement,
        visit::{self, Visit},
    },
    exhaustiveness::CompiledCase,
    type_::{Type, TypedCallArg, ValueConstructorVariant},
};
use src_span::SrcSpan;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// The parameters that decide a value, by position.
type Uses = BTreeSet<usize>;

#[derive(Clone)]
enum Value {
    /// This parameter, as it came.
    Same(usize),
    /// Something else, with the place that binds it.
    Other(Uses, u32),
}

/// A call to itself that keeps the parameters that led to it.
struct Call {
    at: SrcSpan,
    led: Uses,
    /// For a list that was matched, the name of its tail.
    tail: Option<String>,
}

struct Walk<'a> {
    module: &'a str,
    name: &'a str,
    names: BTreeMap<String, Value>,
    /// What a parameter looks like in the arm that is open.
    shapes: Vec<(usize, &'a TypedPattern)>,
    led: Vec<Uses>,
    found: Vec<Call>,
}

/// The local names in an expression.
#[derive(Default)]
struct Locals(BTreeSet<String>);

impl<'ast> Visit<'ast> for Locals {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let TypedExpr::Var {
            constructor, name, ..
        } = expr
            && let ValueConstructorVariant::LocalVariable { .. } = constructor.variant
        {
            self.0.insert(name.to_string());
        }
        visit::visit_typed_expr(self, expr);
    }
}

fn locals(expr: &TypedExpr) -> BTreeSet<String> {
    let mut found = Locals::default();
    found.visit_typed_expr(expr);
    found.0
}

impl<'a> Walk<'a> {
    /// A name from anywhere else counts as a parameter that no call can keep.
    fn uses(&self, names: impl IntoIterator<Item = String>) -> Uses {
        let uses = |name: String| match self.names.get(&name) {
            Some(Value::Same(i)) => Uses::from([*i]),
            Some(Value::Other(uses, _)) => uses.clone(),
            None => Uses::from([usize::MAX]),
        };
        names.into_iter().flat_map(uses).collect()
    }

    /// Which parameter this expression gives back.
    fn same(&self, expr: &TypedExpr) -> Option<usize> {
        let expr = ungroup(expr);
        if let TypedExpr::Var { name, .. } = expr {
            return match self.names.get(name.as_str()) {
                Some(Value::Same(i)) => Some(*i),
                _ => None,
            };
        }
        let mut shapes = self.shapes.iter().rev();
        let shape = shapes.find(|(_, pattern)| self.rebuilds(expr, pattern));
        shape.map(|(i, _)| *i)
    }

    /// Whether an expression builds exactly what this pattern took apart.
    fn rebuilds(&self, expr: &TypedExpr, pattern: &TypedPattern) -> bool {
        let expr = ungroup(expr);
        match (expr, pattern) {
            (TypedExpr::Var { name, .. }, Pattern::Variable { location, .. }) => {
                matches!(self.names.get(name.as_str()), Some(Value::Other(_, at)) if *at == location.start)
            }
            (
                TypedExpr::Int { int_value, .. },
                Pattern::Int {
                    int_value: other, ..
                },
            ) => int_value == other,
            (TypedExpr::String { value, .. }, Pattern::String { value: other, .. }) => {
                value == other
            }
            (
                TypedExpr::List { elements, tail, .. },
                Pattern::List {
                    elements: parts,
                    tail: rest,
                    ..
                },
            ) => {
                let tails = match (tail, rest) {
                    (None, None) => true,
                    (Some(tail), Some(rest)) => self.rebuilds(tail, &rest.pattern),
                    _ => false,
                };
                let mut pairs = elements.iter().zip(parts);
                tails
                    && elements.len() == parts.len()
                    && pairs.all(|(element, part)| self.rebuilds(element, part))
            }
            (
                TypedExpr::Tuple { elements, .. },
                Pattern::Tuple {
                    elements: parts, ..
                },
            ) => {
                let mut pairs = elements.iter().zip(parts);
                elements.len() == parts.len()
                    && pairs.all(|(element, part)| self.rebuilds(element, part))
            }
            (
                TypedExpr::Call { fun, arguments, .. },
                Pattern::Constructor {
                    name,
                    arguments: parts,
                    ..
                },
            ) => {
                let mut pairs = arguments.iter().zip(parts);
                constructor(fun) == Some(name.as_str())
                    && arguments.len() == parts.len()
                    && pairs.all(|(CallArg { value, .. }, part)| self.rebuilds(value, &part.value))
            }
            (
                expr,
                Pattern::Constructor {
                    name, arguments, ..
                },
            ) => arguments.is_empty() && constructor(expr) == Some(name.as_str()),
            _ => false,
        }
    }

    fn itself(&self, fun: &TypedExpr) -> bool {
        let named = |variant: &ValueConstructorVariant| {
            matches!(variant, ValueConstructorVariant::ModuleFn { name, module, .. }
                if name == self.name && module == self.module)
        };
        matches!(ungroup(fun), TypedExpr::Var { constructor, .. } if named(&constructor.variant))
    }
}

fn constructor(expr: &TypedExpr) -> Option<&str> {
    let record = |variant: &ValueConstructorVariant| {
        matches!(variant, ValueConstructorVariant::Record { .. })
    };
    match ungroup(expr) {
        TypedExpr::Var {
            constructor, name, ..
        } if record(&constructor.variant) => Some(name.as_str()),
        TypedExpr::ModuleSelect {
            constructor: aiv_core::type_::ModuleValueConstructor::Record { name, .. },
            ..
        } => Some(name.as_str()),
        _ => None,
    }
}

impl<'ast> Visit<'ast> for Walk<'ast> {
    fn visit_typed_expr_block(&mut self, at: &'ast SrcSpan, statements: &'ast [TypedStatement]) {
        let outer = self.names.clone();
        visit::visit_typed_expr_block(self, at, statements);
        self.names = outer;
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        self.visit_typed_expr(&assignment.value);
        let value = match (self.same(&assignment.value), &assignment.pattern) {
            (Some(i), Pattern::Variable { .. }) => Some(Value::Same(i)),
            _ => None,
        };
        let uses = self.uses(locals(&assignment.value));
        for bound in assignment.pattern.bound_variables() {
            let other = Value::Other(uses.clone(), bound.location.start);
            let value = value.clone().unwrap_or(other);
            self.names.insert(bound.name().to_string(), value);
        }
    }

    fn visit_typed_expr_bin_op(
        &mut self,
        _: &'ast SrcSpan,
        _: &'ast Arc<Type>,
        operator: &'ast BinOp,
        _: &'ast u32,
        left: &'ast TypedExpr,
        right: &'ast TypedExpr,
    ) {
        self.visit_typed_expr(left);
        // The left side decides whether the right one runs.
        let decides = matches!(operator, BinOp::And | BinOp::Or);
        if decides {
            self.led.push(self.uses(locals(left)));
        }
        self.visit_typed_expr(right);
        if decides {
            self.led.pop();
        }
    }

    fn visit_typed_expr_case(
        &mut self,
        _: &'ast SrcSpan,
        _: &'ast Arc<Type>,
        subjects: &'ast [TypedExpr],
        clauses: &'ast [TypedClause],
        _: &'ast CompiledCase,
    ) {
        for subject in subjects {
            self.visit_typed_expr(subject);
        }
        let mut led = self.uses(subjects.iter().flat_map(locals));
        for clause in clauses {
            let names = self.names.clone();
            let shapes = self.shapes.len();
            for (subject, pattern) in subjects.iter().zip(&clause.pattern) {
                let uses = self.uses(locals(subject));
                for bound in pattern.bound_variables() {
                    let value = Value::Other(uses.clone(), bound.location.start);
                    self.names.insert(bound.name().to_string(), value);
                }
                if let Some(i) = self.same(subject)
                    && clause.alternative_patterns.is_empty()
                {
                    self.shapes.push((i, pattern));
                    // `all -> ...` names the whole value once more.
                    if let Pattern::Variable { name, .. } = pattern {
                        self.names.insert(name.to_string(), Value::Same(i));
                    }
                }
            }
            // A guard decides about its own row and about the rows below it.
            if let Some(guard) = &clause.guard {
                let mut guarded = Guarded::default();
                guarded.visit_typed_clause_guard(guard);
                led.extend(self.uses(guarded.0));
            }
            self.led.push(led.clone());
            self.visit_typed_expr(&clause.then);
            self.led.pop();
            self.names = names;
            self.shapes.truncate(shapes);
        }
    }

    fn visit_typed_expr_call(
        &mut self,
        at: &'ast SrcSpan,
        ty: &'ast Arc<Type>,
        fun: &'ast TypedExpr,
        arguments: &'ast [TypedCallArg],
        open: &'ast Option<u32>,
    ) {
        visit::visit_typed_expr_call(self, at, ty, fun, arguments, open);
        if !self.itself(fun) {
            return;
        }
        let arguments = arguments.iter().enumerate();
        let kept: Uses = arguments
            .filter(|(i, argument)| self.same(&argument.value) == Some(*i))
            .map(|(i, _)| i)
            .collect();
        let led: Uses = self.led.iter().flatten().copied().collect();
        if !led.is_subset(&kept) {
            return;
        }
        let tail = self
            .shapes
            .iter()
            .rev()
            .find_map(|(i, pattern)| match pattern {
                Pattern::List {
                    tail: Some(tail), ..
                } if led.contains(i) => match &tail.pattern {
                    Pattern::Variable { name, .. } => Some(name.to_string()),
                    _ => None,
                },
                _ => None,
            });
        self.found.push(Call { at: *at, led, tail });
    }
}

/// The local names in a guard.
#[derive(Default)]
struct Guarded(BTreeSet<String>);

impl<'ast> Visit<'ast> for Guarded {
    fn visit_typed_clause_guard(&mut self, guard: &'ast TypedClauseGuard) {
        if let ClauseGuard::Var { name, .. } = guard {
            self.0.insert(name.to_string());
        }
        visit::visit_typed_clause_guard(self, guard);
    }
}

pub(super) fn check(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    // Only the runtime inside the Kit can call the system without a declared effect.
    let mut imports = ast.definitions.imports.iter();
    if imports.any(|import| import.module == "aiv/internal/machine") {
        return Ok(());
    }
    let mut found: Vec<(&TypedFunction, Call)> = Vec::new();
    for fun in &ast.definitions.functions {
        let Some((_, name)) = &fun.name else { continue };
        let named = fun.arguments.iter().enumerate();
        let named = named.filter_map(|(i, arg)| Some((arg.get_variable_name()?.to_string(), i)));
        let mut walk = Walk {
            module: &ast.name,
            name,
            names: named.map(|(name, i)| (name, Value::Same(i))).collect(),
            shapes: vec![],
            led: vec![],
            found: vec![],
        };
        for statement in &fun.body {
            walk.visit_typed_statement(statement);
        }
        found.extend(walk.found.into_iter().map(|call| (fun, call)));
    }
    if found.is_empty() {
        return Ok(());
    }
    // What the world answers can change, so an equation with effects can wait for it.
    let tokens = scan(module, source)?;
    let acts: BTreeSet<&str> = declarations(source, &tokens)
        .iter()
        .filter(|line| {
            let header = line.iter().take_while(|t| t.1 != Token::Equal);
            header.into_iter().any(|t| t.1 == Token::Bang)
        })
        .filter_map(|line| match &line[0].1 {
            Token::Name { name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    let pure = |fun: &TypedFunction| {
        let name = fun.name.as_ref().map(|(_, name)| name.as_str());
        name.is_some_and(|name| !acts.contains(name))
    };
    found.retain(|(fun, _)| pure(fun));
    found.sort_by_key(|(_, call)| call.at.start);
    let Some((fun, call)) = found.first() else {
        return Ok(());
    };
    let text = &source[call.at.start as usize..call.at.end as usize];
    let name = fun.name.as_ref().map_or("", |(_, name)| name.as_str());
    let text = match text.lines().count() {
        1 => text,
        _ => name,
    };
    let kept = call.led.iter().filter_map(|i| {
        let name = fun.arguments[*i].get_variable_name()?;
        Some(name.to_string())
    });
    let kept: Vec<_> = kept.collect();
    let message = match (kept.is_empty(), &call.tail) {
        (true, _) => format!("{text} never ends, because nothing decides whether {name} goes on."),
        (_, Some(tail)) => format!(
            "{text} never ends. It gets the same {} and takes this row again. Pass {tail}.",
            kept.join(" and ")
        ),
        _ => format!(
            "{text} never ends. It gets the same {} and takes this row again.",
            kept.join(" and ")
        ),
    };
    Err(Diagnostic::at("T006", module, call.at.start, message))
}

#[cfg(all(test, feature = "native"))]
mod tests {
    use crate::project::{self, Profile};
    use aiv_transition::Policy;
    use std::collections::BTreeMap;

    fn check(body: &str) -> Result<(), String> {
        let mut policy = Policy::default();
        policy.imports.insert("aiv/internal/machine".into());
        policy.exports.insert("main".into());
        project::check_modules_inner(
            "mem".into(),
            BTreeMap::from([("mem".to_owned(), policy)]),
            &mut BTreeMap::from([("mem".to_owned(), body.to_owned())]),
            Profile::Aiv(
                5,
                Default::default(),
                false,
                None,
                &Default::default(),
                None,
            ),
            true,
            aiv_core::build::Target::Erlang,
        )
        .map(|_| ())
        .map_err(|error| error.message.to_string())
    }

    /// The system can answer the same call in another way, as after an interruption.
    #[test]
    fn the_runtime_of_the_kit_can_repeat_a_system_call() {
        let report = "main = report(1,2)\nreport p n =\n  machine.sys(64,2,p,n,0,0,0) == 0-4 -> report(p,n)\n  _ -> 0\n";
        assert_eq!(check(report), Ok(()));
    }
}
