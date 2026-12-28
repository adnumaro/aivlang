//! A call to itself that cannot stop. An equation without effects gives the same answer
//! for the same values. If a call to itself keeps every value that led to it, it takes the
//! same way again and never ends. Equations that always use each other never end either.
//! A definition without parameters takes the same rows each time. So a use in
//! one of its rows either never runs or leads into the same circle again. Anything else is
//! left alone.
use super::{Diagnostic, canonical::ungroup};
use crate::Effects;
use aiv_core::{
    ast::{
        BinOp, CallArg, ClauseGuard, Pattern, PipelineAssignmentKind, TypedAssignment, TypedClause,
        TypedClauseGuard, TypedExpr, TypedFunction, TypedModule, TypedPattern,
        TypedPipelineAssignment, TypedStatement,
        visit::{self, Visit},
    },
    exhaustiveness::CompiledCase,
    type_::{Type, TypedCallArg, ValueConstructorVariant},
};
use src_span::SrcSpan;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::Arc,
};

/// The parameters that decide a value, by position.
type Uses = BTreeSet<usize>;

type Names<'a> = Rc<BTreeMap<String, Value<'a>>>;

/// What a local name stands for. A binding, a stage of a pipe and an argument can write the
/// same value, so each one leads back to where the value comes from.
#[derive(Clone)]
enum Value<'a> {
    /// These parameters, as they came.
    Same(Uses),
    /// Something else, with the place that binds it.
    Part(Uses, u32),
    /// The result of an expression, with the names that it could see.
    Built(Uses, &'a TypedExpr, Names<'a>),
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
    names: Names<'a>,
    /// What a parameter looks like in the arm that is open.
    shapes: Vec<(usize, &'a TypedPattern)>,
    led: Vec<Uses>,
    found: Vec<Call>,
}

/// The local names that an expression takes from around it.
struct Locals {
    own: SrcSpan,
    names: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Locals {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let TypedExpr::Var {
            constructor, name, ..
        } = expr
            && let ValueConstructorVariant::LocalVariable { location, .. } = constructor.variant
            // What the expression binds itself, such as a stage, comes from its other names.
            && !(self.own.start <= location.start && location.end <= self.own.end)
        {
            self.names.insert(name.to_string());
        }
        visit::visit_typed_expr(self, expr);
    }
}

fn locals(expr: &TypedExpr) -> BTreeSet<String> {
    let mut found = Locals {
        own: expr.location(),
        names: BTreeSet::new(),
    };
    found.visit_typed_expr(expr);
    found.names
}

fn local<'e>(expr: &'e TypedExpr) -> Option<&'e str> {
    match ungroup(expr) {
        TypedExpr::Var {
            constructor, name, ..
        } if matches!(
            constructor.variant,
            ValueConstructorVariant::LocalVariable { .. }
        ) =>
        {
            Some(name.as_str())
        }
        _ => None,
    }
}

/// Whether an expression builds exactly what this pattern took apart.
fn rebuilds(names: &Names, expr: &TypedExpr, pattern: &TypedPattern) -> bool {
    let expr = ungroup(expr);
    if let Pattern::Assign {
        pattern, location, ..
    } = pattern
    {
        let whole = local(expr).and_then(|name| names.get(name));
        return matches!(whole, Some(Value::Part(_, at)) if *at == location.start)
            || rebuilds(names, expr, pattern);
    }
    if let Some(name) = local(expr) {
        return match (names.get(name), pattern) {
            (Some(Value::Part(_, at)), Pattern::Variable { location, .. }) => *at == location.start,
            (Some(Value::Built(_, expr, names)), _) => rebuilds(names, expr, pattern),
            _ => false,
        };
    }
    let all = |parts: &[TypedExpr], patterns: &[TypedPattern]| {
        let mut pairs = parts.iter().zip(patterns);
        parts.len() == patterns.len() && pairs.all(|(part, pattern)| rebuilds(names, part, pattern))
    };
    match (expr, pattern) {
        (
            TypedExpr::Int { int_value, .. },
            Pattern::Int {
                int_value: other, ..
            },
        ) => int_value == other,
        (TypedExpr::String { value, .. }, Pattern::String { value: other, .. }) => value == other,
        (
            TypedExpr::Float { float_value, .. },
            Pattern::Float {
                float_value: other, ..
            },
        ) => float_value == other,
        (
            TypedExpr::List { elements, tail, .. },
            Pattern::List {
                elements: parts,
                tail: rest,
                ..
            },
        ) => {
            all(elements, parts)
                && match (tail, rest) {
                    (None, None) => true,
                    (Some(tail), Some(rest)) => rebuilds(names, tail, &rest.pattern),
                    _ => false,
                }
        }
        (
            TypedExpr::Tuple { elements, .. },
            Pattern::Tuple {
                elements: parts, ..
            },
        ) => all(elements, parts),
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
                && pairs.all(|(CallArg { value, .. }, part)| rebuilds(names, value, &part.value))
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

impl<'a> Walk<'a> {
    /// A name from anywhere else counts as a parameter that no call can keep.
    fn uses(&self, names: impl IntoIterator<Item = String>) -> Uses {
        let uses = |name: String| match self.names.get(&name) {
            Some(Value::Same(uses) | Value::Part(uses, _) | Value::Built(uses, ..)) => uses.clone(),
            None => Uses::from([usize::MAX]),
        };
        names.into_iter().flat_map(uses).collect()
    }

    /// The parameters that this expression gives back.
    fn same(&self, expr: &TypedExpr) -> Uses {
        if let Some(Value::Same(uses)) = local(expr).and_then(|name| self.names.get(name)) {
            return uses.clone();
        }
        let shapes = self.shapes.iter();
        let whole = shapes.filter(|(_, pattern)| rebuilds(&self.names, expr, pattern));
        whole.map(|(i, _)| *i).collect()
    }

    fn bind(&mut self, name: &str, value: Value<'a>) {
        Rc::make_mut(&mut self.names).insert(name.to_owned(), value);
    }

    /// A name for the result of an expression, as a binding and each stage of a pipe give it.
    fn assign(&mut self, name: &str, expr: &'a TypedExpr) {
        let same = self.same(expr);
        let value = match local(expr).and_then(|name| self.names.get(name)) {
            Some(value) => value.clone(),
            None if !same.is_empty() => Value::Same(same),
            None => Value::Built(self.uses(locals(expr)), expr, self.names.clone()),
        };
        self.bind(name, value);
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

    // Aiv binds one name on a row.
    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        self.visit_typed_expr(&assignment.value);
        if let Pattern::Variable { name, .. } = &assignment.pattern {
            self.assign(name, &assignment.value);
        }
    }

    fn visit_typed_expr_pipeline(
        &mut self,
        _: &'ast SrcSpan,
        first: &'ast TypedPipelineAssignment,
        stages: &'ast [(TypedPipelineAssignment, PipelineAssignmentKind)],
        finally: &'ast TypedExpr,
        _: &'ast PipelineAssignmentKind,
    ) {
        let outer = self.names.clone();
        for stage in std::iter::once(first).chain(stages.iter().map(|(stage, _)| stage)) {
            self.visit_typed_expr(&stage.value);
            self.assign(&stage.name, &stage.value);
        }
        self.visit_typed_expr(finally);
        self.names = outer;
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
                let same = self.same(subject);
                for bound in pattern.bound_variables() {
                    let value = Value::Part(uses.clone(), bound.location.start);
                    self.bind(&bound.name(), value);
                }
                if !same.is_empty() && clause.alternative_patterns.is_empty() {
                    self.shapes.extend(same.iter().map(|i| (*i, pattern)));
                    // `all -> ...` names the whole value once more.
                    if let Pattern::Variable { name, .. } | Pattern::Assign { name, .. } = pattern {
                        self.bind(name, Value::Same(same));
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
        let form = crate::effects::function_name(fun);
        if let Some((own, values)) = arguments.split_last()
            && form.is_some_and(|name| crate::loops::form(&name).is_some())
        {
            for value in values {
                self.visit_typed_expr(&value.value);
            }
            // An empty list keeps the function of a form from running.
            let list = match local(&values[0].value) {
                Some(name) => BTreeSet::from([name.to_owned()]),
                None => locals(&values[0].value),
            };
            self.led.push(match list.is_empty() {
                true => Uses::from([usize::MAX]),
                false => self.uses(list),
            });
            self.visit_typed_expr(&own.value);
            self.led.pop();
            return;
        }
        visit::visit_typed_expr_call(self, at, ty, fun, arguments, open);
        if !self.itself(fun) {
            return;
        }
        let arguments = arguments.iter().enumerate();
        let kept: Uses = arguments
            .filter(|(i, argument)| self.same(&argument.value).contains(i))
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

/// `effects` holds what the Kit worked out, because a private header can leave it out.
pub(crate) fn check(
    module: &str,
    source: &str,
    ast: &TypedModule,
    effects: &Effects,
) -> Result<(), Diagnostic> {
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
            names: Rc::new(
                named
                    .map(|(name, i)| (name, Value::Same(Uses::from([i]))))
                    .collect(),
            ),
            shapes: vec![],
            led: vec![],
            found: vec![],
        };
        for statement in &fun.body {
            walk.visit_typed_statement(statement);
        }
        found.extend(walk.found.into_iter().map(|call| (fun, call)));
    }
    // What the world answers can change, so an equation with effects can wait for it.
    let pure = |fun: &TypedFunction| {
        let name = fun.name.as_ref().map_or("", |(_, name)| name.as_str());
        let own = effects.get(&format!("{module}.{name}"));
        own.is_some_and(|own| own.is_empty())
    };
    found.retain(|(fun, _)| pure(fun));
    found.sort_by_key(|(_, call)| call.at.start);
    let Some((fun, call)) = found.first() else {
        return Ok(());
    };
    let text = &source[call.at.start as usize..call.at.end as usize];
    let name = fun.name.as_ref().map_or("", |(_, name)| name.as_str());
    // A stage of a pipe holds only a part of its call.
    let text = match text.lines().count() == 1 && text.contains('(') {
        true => text.to_owned(),
        false => format!("This call of {name}"),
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

/// Another equation of the module that this one uses, and the place.
struct Use<'a> {
    name: &'a str,
    at: u32,
    /// In an arm of a case or on the right side of && or ||, which can stay out.
    behind: bool,
}

/// The uses in an equation. A function that is only named does not run.
struct Used<'a> {
    module: &'a str,
    behind: bool,
    found: Vec<Use<'a>>,
}

impl<'a> Used<'a> {
    fn behind(&mut self, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.behind, true);
        visit(self);
        self.behind = outer;
    }
}

impl<'ast> Visit<'ast> for Used<'ast> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if !matches!(expr, TypedExpr::Fn { .. }) {
            visit::visit_typed_expr(self, expr);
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
        if let TypedExpr::Var { constructor, .. } = ungroup(fun)
            && let ValueConstructorVariant::ModuleFn { name, module, .. } = &constructor.variant
            && module == self.module
        {
            self.found.push(Use {
                name,
                at: fun.location().start,
                behind: self.behind,
            });
        }
        visit::visit_typed_expr_call(self, at, ty, fun, arguments, open);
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
        match operator {
            BinOp::And | BinOp::Or => self.behind(|used| used.visit_typed_expr(right)),
            _ => self.visit_typed_expr(right),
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
        for clause in clauses {
            self.behind(|used| used.visit_typed_expr(&clause.then));
        }
    }
}

/// The first circle of these uses, in the order of the calls, with the place of each one.
fn circle<'a>(uses: &BTreeMap<&'a str, Vec<(&'a str, u32)>>) -> Option<Vec<(&'a str, u32)>> {
    let mut done = BTreeSet::new();
    for start in uses.keys() {
        // Each equation on the way, and how many of its uses are behind us.
        let mut way = vec![(*start, 0)];
        while let Some((name, next)) = way.last_mut() {
            let name = *name;
            let used = uses.get(name).and_then(|uses| uses.get(*next));
            *next += 1;
            match used {
                None => {
                    done.insert(name);
                    way.pop();
                }
                // A call to itself is the business of the check above.
                Some((used, _)) if *used == name || done.contains(used) => {}
                Some((used, _)) => match way.iter().position(|(name, _)| name == used) {
                    Some(first) => {
                        let place =
                            |(name, next): &(&'a str, usize)| (*name, uses[name][next - 1].1);
                        return Some(way[first..].iter().map(place).collect());
                    }
                    None => way.push((used, 0)),
                },
            }
        }
    }
    None
}

/// An equation and what it uses. Without parameters it takes the same rows each time.
struct Equation<'a> {
    fixed: bool,
    uses: Vec<Use<'a>>,
}

/// Refuse equations without effects that use each other and never give a value. In one with
/// parameters only a use that always runs counts. In one without parameters each use counts:
/// if it runs once it runs each time, and if it never runs nobody needs it. No module can
/// import one that imports it, so a circle stays in its module.
pub(crate) fn circles(
    modules: &BTreeMap<String, TypedModule>,
    effects: &Effects,
) -> Result<(), Diagnostic> {
    for (module, ast) in modules {
        let mut equations = BTreeMap::new();
        for fun in &ast.definitions.functions {
            let Some((_, name)) = &fun.name else { continue };
            let own = effects.get(&format!("{module}.{name}"));
            // What the world answers can end a circle, and one without an end can be wanted.
            if own.is_none_or(|own| !own.is_empty()) {
                continue;
            }
            let mut used = Used {
                module: &ast.name,
                behind: false,
                found: vec![],
            };
            for statement in &fun.body {
                used.visit_typed_statement(statement);
            }
            let equation = Equation {
                fixed: fun.arguments.is_empty(),
                uses: used.found,
            };
            equations.insert(name.as_str(), equation);
        }
        // A circle without a condition is the plainer one, so look for it first.
        let found = |rows: bool| {
            let counts = |equation: &Equation, used: &Use| !used.behind || rows && equation.fixed;
            let uses = equations.iter().map(|(name, equation)| {
                let uses = equation.uses.iter().filter(|used| counts(equation, used));
                (*name, uses.map(|used| (used.name, used.at)).collect())
            });
            circle(&uses.collect())
        };
        let Some(mut circle) = found(false).or_else(|| found(true)) else {
            continue;
        };
        // Start with the use that comes first in the source.
        let first = (0..circle.len()).min_by_key(|i| circle[*i].1);
        circle.rotate_left(first.unwrap_or_default());
        let message = never(&circle, &equations);
        return Err(Diagnostic::at("T006", module, circle[0].1, message));
    }
    Ok(())
}

/// What each equation of a circle uses, why no value comes of it and what to write.
fn never(circle: &[(&str, u32)], equations: &BTreeMap<&str, Equation>) -> String {
    let behind = |name: &str, at: u32| {
        let mut uses = equations[name].uses.iter();
        uses.any(|used| used.at == at && used.behind)
    };
    let next = circle.iter().cycle().skip(1).map(|(name, _)| *name);
    let uses: Vec<_> = circle
        .iter()
        .zip(next)
        .map(|((name, at), used)| (*name, used, behind(name, *at)))
        .collect();
    let mut each: Vec<_> = uses
        .iter()
        .map(|(name, used, behind)| match behind {
            true => format!("{name} uses {used} behind a condition"),
            false => format!("{name} always uses {used}"),
        })
        .collect();
    let last = each.pop().unwrap_or_default();
    let each = format!("{}, and {last}", each.join(", "));
    let none = match circle.len() {
        2 => "neither",
        _ => "none of them",
    };
    let rows: Vec<_> = uses.iter().filter(|(.., behind)| *behind).collect();
    let why = match rows[..] {
        [] => format!(", so {none} ever gives a value."),
        [(name, used, _)] => format!(
            ". A definition without parameters takes the same rows each time. So either {name} never uses {used}, or {none} ever gives a value."
        ),
        _ => format!(
            ". A definition without parameters takes the same rows each time. So either one of these uses never runs, or {none} ever gives a value."
        ),
    };
    // Only what a caller passes can keep a use away the next time.
    let function = uses.iter().find(|(name, ..)| !equations[name].fixed);
    let write = match function {
        Some((name, used, _)) => format!(
            "Remove one of these uses, or let a parameter of {name} decide whether {name} uses {used}."
        ),
        None => "Remove one of these uses.".to_owned(),
    };
    format!("{each}{why} {write}")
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
            Profile::Aiv(Default::default(), None, None, &Default::default(), &Default::default(), None, None, None),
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
