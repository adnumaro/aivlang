//! A live handle has exactly one current binding site. The checker only admits
//! state changes at sequenced evaluation points and joins equal live sets.
use super::MODULE;
use crate::{Diagnostic, Effects, effects::function_name, operation::InterfaceType};
use aiv_core::{
    ast::{
        AssignmentKind, Pattern, Statement, TypedAssignment, TypedClauseGuard, TypedConstant,
        TypedExpr as Expr, TypedFunction, TypedModule, TypedStatement,
        visit::{self, Visit},
    },
    type_::{Type, TypedCallArg},
};
use serde::Serialize;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Diagnostic>;

// Resolved definition offsets distinguish bindings even under shadowing.
// Reopening a view with identical data never revives a ticket.
type Site = u32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Handle {
    Transaction,
    Loan(Site),
    View(Option<i64>),
    Request(Site),
}
type State = BTreeMap<Site, Handle>;

#[derive(Serialize)]
pub(super) struct Step {
    pub(super) operation: String,
    pub(super) offset: Site,
    pub(super) action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    binds: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ticket: Option<Site>,
}

fn has_handle(ty: &InterfaceType) -> bool {
    use InterfaceType::*;
    match ty {
        Named(_, m, n, args) => (m == MODULE && n != "Failure") || args.iter().any(has_handle),
        Tuple(args) => args.iter().any(has_handle),
        Fn(args, t) => args.iter().any(has_handle) || has_handle(t),
        Var(_) => false,
    }
}

fn handle(ty: &Type) -> bool {
    ty.named_type_name()
        .is_some_and(|(m, n)| m == MODULE && n != "Failure")
}

fn local(e: &Expr) -> Option<Site> {
    if let Expr::Var { constructor, .. } = e
        && constructor.variant.is_local_variable()
    {
        Some(constructor.variant.definition_location().start)
    } else {
        None
    }
}

fn literal(e: &Expr) -> Option<i64> {
    match e {
        Expr::Int { value, .. } => value.parse().ok(),
        Expr::NegateInt { value, .. } => literal(value)?.checked_neg(),
        _ => None,
    }
}

fn ungroup(mut e: &Expr) -> &Expr {
    // The parser groups each let initializer. Strip only transparent groups.
    while let Expr::Block { statements, .. } = e
        && let [Statement::Expression(inner)] = statements.as_slice()
    {
        e = inner;
    }
    e
}

fn action(e: &Expr) -> Option<(String, &[TypedCallArg])> {
    let Expr::Call { fun, arguments, .. } = ungroup(e) else {
        return None;
    };
    let identity = function_name(fun)?;
    let (module, action) = identity.split_once('.')?;
    (module == MODULE).then(|| (action.to_string(), arguments.as_slice()))
}

struct Checker<'a> {
    module: &'a str,
    key: &'a str,
    vote_entry: Option<&'a str>,
    begin: Option<Site>,
    steps: &'a mut Vec<Step>,
    state: State,
}

impl Checker<'_> {
    fn error(&self, code: &str, at: Site, reason: &str) -> Diagnostic {
        Diagnostic::at(code, self.module, at, format!("{} · {reason}", self.key))
    }
    fn origin(&self, e: &Expr) -> Result<(Site, Handle)> {
        let at = e.location().start;
        let site = local(e)
            .ok_or_else(|| self.error("L002", at, "Use the current named handle directly."))?;
        let item = self.state.get(&site).copied().ok_or_else(|| {
            self.error(
                "L003",
                at,
                "The handle was moved, consumed or invalidated. Use its live binding.",
            )
        })?;
        Ok((site, item))
    }
    fn bind(&mut self, binding: Option<Site>, at: Site, kind: Handle) -> Result<()> {
        let id = binding.ok_or_else(|| {
            self.error(
                "L002",
                at,
                "Give the handle a name directly, as in t = protocol.begin(next).",
            )
        })?;
        if self.state.insert(id, kind).is_some() {
            return Err(self.error(
                "L002",
                at,
                "Bind each handle at a distinct source location.",
            ));
        }
        Ok(())
    }

    fn move_handle(&mut self, source: &Expr, to: Site) -> Result<()> {
        let at = source.location().start;
        let (from, kind) = self.origin(source)?;
        self.bind(Some(to), at, kind)?;
        self.state.remove(&from);
        // A move changes the binding of the same owner. Its outstanding
        // loans and requests remain valid until that owner is consumed.
        if matches!(kind, Handle::Transaction | Handle::View(_)) {
            for h in self.state.values_mut() {
                if let Handle::Loan(owner) | Handle::Request(owner) = h
                    && *owner == from
                {
                    *owner = to;
                }
            }
        }
        self.steps.push(Step {
            operation: self.key.to_string(),
            offset: at,
            action: "move".to_string(),
            origin: Some(from),
            binds: Some(to),
            ticket: None,
        });
        Ok(())
    }

    fn passive(&mut self, e: &Expr) -> Result<()> {
        let mut v = Passive {
            checker: self,
            error: None,
        };
        v.visit_typed_expr(e);
        v.finish()
    }

    fn step(
        &mut self,
        method: &str,
        args: &[TypedCallArg],
        at: Site,
        binding: Option<Site>,
        tail: bool,
    ) -> Result<()> {
        // Arity and nominal argument types have already been checked against
        // the embedded library. Only the handle operands may carry authority.
        let arg = |i: usize| &args[i].value;
        let first = match method {
            "begin" | "open" => None,
            _ => Some(self.origin(arg(0))?),
        };
        self.steps.push(Step {
            operation: self.key.to_string(),
            offset: at,
            action: method.to_string(),
            origin: first.map(|(site, _)| site),
            binds: match method {
                "begin" | "borrow" | "open" | "reopen" | "ask" => binding,
                _ => None,
            },
            ticket: if method == "reply" {
                local(arg(1))
            } else {
                None
            },
        });
        match method {
            "begin" if self.begin.take() == Some(at) => {
                self.bind(binding, at, Handle::Transaction)?;
            }
            "begin" => return Err(self.error("L001", at, "Begin once on the current proposal.")),
            "borrow" => {
                let (owner, _) = first.unwrap();
                self.bind(binding, at, Handle::Loan(owner))?;
            }
            "read" => {
                let (_, Handle::Loan(owner)) = first.unwrap() else {
                    return Err(self.error("L003", at, "Expected a live borrow."));
                };
                if !self.state.contains_key(&owner) {
                    return Err(self.error("L003", at, "The loan outlived its transaction."));
                }
            }
            "inspect" => {
                self.passive(arg(1))?;
            }
            "commit" | "cancel" => {
                if !tail {
                    return Err(self.error(
                        "L003",
                        at,
                        "Each path must end directly in commit or cancel.",
                    ));
                }
                if method == "cancel" {
                    self.passive(arg(1))?;
                }
                let (owner, _) = first.unwrap();
                self.state
                    .retain(|site, h| *site != owner && *h != Handle::Loan(owner));
            }
            "open" => {
                self.passive(arg(0))?;
                self.passive(arg(1))?;
                let generation = literal(arg(1));
                if generation.is_some_and(|n| n < 0) {
                    return Err(self.error("L003", at, "View generations start at zero."));
                }
                self.bind(binding, at, Handle::View(generation))?;
            }
            "reopen" | "close" => {
                let (view, Handle::View(generation)) = first.unwrap() else {
                    return Err(self.error("L003", at, "Expected a live view."));
                };
                self.state
                    .retain(|site, h| *site != view && *h != Handle::Request(view));
                if method == "reopen" {
                    self.bind(
                        binding,
                        at,
                        Handle::View(generation.and_then(|n| n.checked_add(1))),
                    )?;
                }
            }
            "ask" => {
                self.bind(binding, at, Handle::Request(first.unwrap().0))?;
            }
            "reply" => {
                let (view, Handle::View(generation)) = first.unwrap() else {
                    return Err(self.error("L003", at, "Expected a live view."));
                };
                let (ticket, issued) = self.origin(arg(1))?;
                if issued != Handle::Request(view)
                    || matches!((generation,literal(arg(2))),(Some(g),Some(n)) if g!=n)
                {
                    return Err(self.error("L003", at, "Issue a new request on the current view."));
                }
                self.passive(arg(2))?;
                self.passive(arg(3))?;
                self.state.remove(&ticket);
            }
            "drop" => {
                self.state.remove(&first.unwrap().0);
            }
            _ => return Err(self.error("L001", at, "Unknown protocol operation.")),
        }
        Ok(())
    }

    fn block(&mut self, stmts: &[TypedStatement], tail: bool) -> Result<()> {
        for (i, s) in stmts.iter().enumerate() {
            let last = tail && i + 1 == stmts.len();
            match s {
                Statement::Expression(e) => self.expr(e, None, last)?,
                Statement::Assignment(a) => {
                    // A final assignment also returns its value from a nested
                    // block, even when the block is not in tail position.
                    let binding = match &a.pattern {
                        Pattern::Variable { location, .. } if i + 1 < stmts.len() => {
                            Some(location.start)
                        }
                        _ => None,
                    };
                    if let Some(to) = binding
                        && matches!(a.kind, AssignmentKind::Let)
                        && let source @ Expr::Var { .. } = ungroup(&a.value)
                        && handle(&source.type_())
                    {
                        self.move_handle(source, to)?;
                        continue;
                    }
                    self.expr(&a.value, binding, last)?;
                    if let AssignmentKind::Assert {
                        message: Some(message),
                        ..
                    } = &a.kind
                    {
                        self.passive(message)?;
                    }
                }
                _ => {
                    let mut v = Passive {
                        checker: self,
                        error: None,
                    };
                    v.visit_typed_statement(s);
                    v.finish()?;
                }
            }
        }
        Ok(())
    }

    fn expr(&mut self, e: &Expr, binding: Option<Site>, tail: bool) -> Result<()> {
        let at = e.location().start;
        if let Some((name, args)) = action(e) {
            return self.step(&name, args, at, binding, tail);
        }
        match e {
            Expr::Block { statements, .. } => self.block(statements, tail),
            Expr::Case {
                subjects, clauses, ..
            } => {
                for subject in subjects {
                    self.expr(subject, None, false)?;
                }
                let initial = self.state.clone();
                let mut merged = None;
                for c in clauses {
                    self.state.clone_from(&initial);
                    if let Some(guard) = &c.guard {
                        let mut v = Passive {
                            checker: self,
                            error: None,
                        };
                        v.visit_typed_clause_guard(guard);
                        v.finish()?;
                    }
                    self.expr(&c.then, None, tail)?;
                    if let Some(ref state) = merged {
                        if state != &self.state {
                            return Err(self.error(
                                "L004",
                                c.location.start,
                                "Every branch must leave the same live handles.",
                            ));
                        }
                    } else {
                        merged = Some(self.state.clone());
                    }
                }
                Ok(())
            }
            _ => self.passive(e),
        }
    }

    fn function(&mut self, f: &TypedFunction, impure: bool) -> Result<()> {
        let before = self.steps.len();
        let name = f.name.as_ref().unwrap().0.start;
        for ty in f
            .arguments
            .iter()
            .map(|arg| &arg.type_)
            .chain([&f.return_type])
        {
            if has_handle(&InterfaceType::of(ty, &mut BTreeMap::new())) {
                return Err(self.error(
                    "L002",
                    name,
                    "Keep handles local. Pass data or use inspect.",
                ));
            }
        }
        if self.vote_entry == Some(self.key) {
            let mut first = f
                .body
                .first()
                .ok_or_else(|| self.error("L001", name, "Missing transaction entry body."))?;
            while let Statement::Expression(Expr::Block { statements, .. }) = first {
                first = statements.first();
            }
            let valid = if let Statement::Assignment(b) = first
                && let Some((method, args)) = action(&b.value)
                && method == "begin"
                && f.arguments.len() == 3
                && let Expr::Var {
                    name, constructor, ..
                } = &args[0].value
                && constructor.variant.is_local_variable()
                && Some(name) == f.arguments[1].get_variable_name()
            {
                self.begin = Some(b.value.location().start);
                true
            } else {
                false
            };
            if !valid {
                return Err(self.error(
                    "L001",
                    first.location().start,
                    "Begin with t = protocol.begin(next).",
                ));
            }
        }
        self.block(&f.body, true)?;
        if let Some((&site, _)) = self.state.first_key_value() {
            return Err(self.error(
                "L004",
                site,
                "Commit or cancel the transaction and close each view.",
            ));
        }
        if impure && self.steps.len() > before {
            return Err(self.error(
                "L005",
                name,
                "Move effects outside the function that holds the live handles.",
            ));
        }
        Ok(())
    }
}

struct Passive<'a, 'b> {
    checker: &'a mut Checker<'b>,
    error: Option<Diagnostic>,
}
impl Passive<'_, '_> {
    fn guard_variable(&mut self, at: Site, ty: &Type) {
        if self.error.is_none() && handle(ty) {
            self.error = Some(self.checker.error(
                "L002",
                at,
                "A guard cannot retain a handle. Inspect its data first.",
            ));
        }
    }

    fn finish(self) -> Result<()> {
        self.error.map_or(Ok(()), Err)
    }
}

impl<'s> Visit<'s> for Passive<'_, '_> {
    // The core visitor omits assertion messages and positional field accesses.
    // Neither is a safe place to hide a nested handle reference.
    fn visit_typed_assignment(&mut self, a: &'s TypedAssignment) {
        if let AssignmentKind::Assert {
            message: Some(message),
            ..
        } = &a.kind
        {
            self.visit_typed_expr(message);
        }
        visit::visit_typed_assignment(self, a);
    }

    fn visit_typed_clause_guard(&mut self, g: &'s TypedClauseGuard) {
        if let TypedClauseGuard::Var {
            location, type_, ..
        } = g
        {
            self.guard_variable(location.start, type_);
        }
        visit::visit_typed_clause_guard(self, g);
    }

    fn visit_typed_constant(&mut self, c: &'s TypedConstant) {
        // A variable inside a guard's list, tuple or constructor is a
        // constant node, even when it refers to a local binding.
        if let TypedConstant::Var {
            location, type_, ..
        } = c
        {
            self.guard_variable(location.start, type_);
        }
        visit::visit_typed_constant(self, c);
    }

    fn visit_typed_expr(&mut self, e: &'s Expr) {
        if self.error.is_some() {
            return;
        }
        let at = e.location().start;
        if let Some((name, args)) = action(e) {
            self.error = match name.as_str() {
                "inspect" | "read" => self.checker.step(&name, args, at, None, false).err(),
                _ => Some(self.checker.error(
                    "L002",
                    at,
                    "Sequence protocol steps in bindings, case subjects or direct expressions.",
                )),
            };
            return;
        }
        if let Some(name) = function_name(e)
            && self.checker.vote_entry == Some(name.as_str())
        {
            self.error = Some(self.checker.error(
                "L001",
                at,
                "The transaction entry is invoked only by its host.",
            ));
        } else if handle(&e.type_()) {
            self.error = Some(self.checker.error(
                "L002",
                at,
                "Never copy, return or forward a protocol handle.",
            ));
        } else if let Expr::PositionalAccess { record, .. } = e {
            self.visit_typed_expr(record);
        } else {
            visit::visit_typed_expr(self, e);
        }
    }
}

pub(super) fn check(
    entry: &str,
    modules: &BTreeMap<String, TypedModule>,
    effects: &Effects,
) -> Result<Vec<Step>> {
    let vote = modules[entry]
        .definitions
        .functions
        .iter()
        .any(|f| {
            f.name.as_ref().is_some_and(|(_, n)| n == "main")
                && f.return_type
                    .named_type_name()
                    .is_some_and(|(m, n)| m == "aiv/tx" && n == "Decision")
        })
        .then(|| format!("{entry}.main"));
    let mut steps = Vec::new();
    for (module, ast) in modules {
        for f in &ast.definitions.functions {
            let key = format!("{module}.{}", f.name.as_ref().unwrap().1);
            let mut verifier = Checker {
                module,
                key: &key,
                vote_entry: vote.as_deref(),
                state: State::new(),
                begin: None,
                steps: &mut steps,
            };
            verifier.function(f, !effects[&key].is_empty())?;
        }
    }
    Ok(steps)
}
