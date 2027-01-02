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
use std::collections::{BTreeMap, BTreeSet};

/// The way from a function to the first call that has this effect: the names, and the place of
/// the call in the source. With a page, only what gives that page counts at first.
pub(super) fn trail(
    app: &Checked,
    start: &str,
    page: Option<&str>,
    effect: &str,
) -> (Vec<String>, String, u32) {
    let reach = Reach::all(app, start, page, effect);
    let mut path: Vec<String> = Vec::new();
    let (mut module, mut at) = (start.split('.').next().unwrap_or_default().to_owned(), 0);
    if let Some((owner, call, place)) = reach.acts.get(effect) {
        (module, at) = (owner.split('.').next().unwrap_or_default().into(), *place);
        path.push(call.clone());
        let mut name = owner.clone();
        // The first caller of each function was there before it, so this ends at the start.
        while path.len() <= reach.callers.len() + 1 {
            path.push(name.clone());
            match reach.callers.get(&name) {
                Some(caller) if name != start => name = caller.clone(),
                _ => break,
            }
        }
    } else {
        path.push(start.into());
    }
    path.reverse();
    (path, module, at)
}

/// Whether what gives this page can call an operation that has this effect.
pub(super) fn calls(app: &Checked, view: &str, page: &str, effect: &str, operation: &str) -> bool {
    Reach::all(app, view, Some(page), effect).operations.contains(operation)
}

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
    session: bool,
    /// Each call of aiv/html with its module, its place and a text that comes first.
    calls: Vec<Said>,
    /// Where the names that hold the value were given, in the function that is read.
    held: BTreeSet<u32>,
    /// The function that is read, and who called each one first.
    owner: String,
    callers: BTreeMap<String, String>,
    /// Functions of the program that do not get the value.
    outside: BTreeSet<String>,
    /// The first call with each effect: its function, what it calls and its place.
    acts: BTreeMap<String, (String, String, u32)>,
    /// Every operation with an effect that something calls.
    operations: BTreeSet<String>,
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

/// Read each constructor separately. A shared helper may supply either the
/// form or its sheet without taking the page as an argument.
pub(super) fn local_sheets(app: &Checked, site: &super::Site) -> BTreeSet<(String, u32)> {
    let mut sheets = BTreeSet::new();
    let mut inspect = |view: &str, name: &str, at| {
        let mut reach = Reach::new(app, name);
        reach.enter(view, at);
        for helper in reach.whole.clone() {
            reach.enter(&helper, usize::MAX);
        }
        if reach.calls.iter().any(|call| call.name == "local_form") {
            sheets.extend(reach.calls.into_iter()
                .filter(|call| call.name == "stylesheet")
                .map(|call| (call.module, call.at)));
        }
    };
    for page in &site.pages {
        inspect(&site.view, &page.name, 0);
    }
    for view in [&site.missing, &site.failed, &site.sign_in].into_iter().flatten() {
        inspect(view, "", usize::MAX);
    }
    sheets
}

/// The functions behind one page: those that get it, and everything that they use for it.
#[cfg(feature = "server")]
pub(crate) fn behind(app: &Checked, view: &str, page: &str) -> BTreeSet<String> {
    let mut reach = Reach::new(app, page);
    reach.enter(view, 0);
    let seen = reach.seen.into_iter().map(|(name, _)| name);
    seen.chain(reach.whole).collect()
}

/// What the view does for this constructor, the acts that it offers there, and whether it has a
/// form of a session.
pub(super) fn effects(
    app: &Checked,
    view: &str,
    constructor: &str,
) -> (BTreeSet<String>, BTreeSet<String>, bool) {
    let mut reach = Reach::new(app, constructor);
    reach.enter(view, 0);
    (reach.found, reach.asks, reach.session)
}

/// The two forms that say whether somebody has signed in.
fn session(name: &str) -> bool {
    matches!(name, "aiv/html.sign_in" | "aiv/html.sign_out")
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
    /// Also what lies behind each function that does not get the page. Everything counts there.
    fn all(app: &'a Checked, start: &str, page: Option<&'a str>, effect: &str) -> Self {
        let mut reach = Reach::new(app, page.unwrap_or_default());
        reach.enter(start, if page.is_some() { 0 } else { usize::MAX });
        let has = |name: &String| app.effects.get(name).is_some_and(|row| row.contains(effect));
        let mut open: Vec<_> = reach.outside.iter().filter(|name| has(name)).cloned().collect();
        while let Some(name) = open.pop() {
            let known = reach.outside.clone();
            reach.enter(&name, usize::MAX);
            open.extend(reach.outside.difference(&known).filter(|name| has(name)).cloned());
        }
        reach
    }

    fn new(app: &'a Checked, constructor: &'a str) -> Self {
        Reach {
            app,
            constructor,
            whole: BTreeSet::new(),
            seen: BTreeSet::new(),
            found: BTreeSet::new(),
            asks: BTreeSet::new(),
            session: false,
            calls: Vec::new(),
            held: BTreeSet::new(),
            owner: String::new(),
            callers: BTreeMap::new(),
            outside: BTreeSet::new(),
            acts: BTreeMap::new(),
            operations: BTreeSet::new(),
        }
    }

    fn enter(&mut self, name: &str, at: usize) {
        let Some(fun) = function(self.app, name).filter(|_| self.seen.insert((name.into(), at)))
        else {
            return;
        };
        let own = fun.arguments.get(at).map(|arg| arg.location.start);
        let outer = std::mem::replace(&mut self.held, own.into_iter().collect());
        let caller = std::mem::replace(&mut self.owner, name.into());
        fun.body
            .iter()
            .for_each(|statement| self.visit_typed_statement(statement));
        self.held = outer;
        self.owner = caller;
    }

    /// The module of the function that is read.
    fn module(&self) -> &str {
        self.owner.split('.').next().unwrap_or_default()
    }

    fn holds(&self, expr: &TypedExpr) -> bool {
        matches!(expr, TypedExpr::Var { constructor, .. }
            if matches!(&constructor.variant, ValueConstructorVariant::LocalVariable { location, .. }
                if self.held.contains(&location.start)))
    }

    /// The forms of a function that does not get the value, and of all that it calls.
    fn offers(&mut self, name: &str) {
        let app = self.app;
        let mut next = vec![name.to_owned()];
        while let Some(name) = next.pop() {
            self.session |= session(&name);
            if let Some(fun) = function(app, &name).filter(|_| self.whole.insert(name.clone())) {
                if let Some(acts) = &app.acts {
                    self.asks
                        .extend(crate::acts::built(&fun.body, &acts.module));
                }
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
            TypedExpr::Call {
                fun,
                arguments,
                location,
                ..
            } => {
                if let Some(name) = function_name(fun) {
                    self.session |= session(&name);
                    if let Some(own) = name.strip_prefix("aiv/html.") {
                        let first = match arguments.first().map(|arg| &arg.value) {
                            Some(TypedExpr::String { value, .. }) => Some(value.to_string()),
                            _ => None,
                        };
                        self.calls.push(Said {
                            name: own.to_owned(),
                            module: self.module().to_owned(),
                            at: expr.location().start,
                            first,
                        });
                    }
                    let own = primitive(&name);
                    if own.is_none() && name != self.owner {
                        let owner = self.owner.clone();
                        self.callers.entry(name.clone()).or_insert(owner);
                    }
                    match own {
                        Some(Primitive::Pure) => {}
                        Some(Primitive::Effect(effect)) => {
                            self.operations.insert(name.clone());
                            let act = (self.owner.clone(), name, location.start);
                            self.acts.entry(effect.clone()).or_insert(act);
                            self.found.insert(effect);
                        }
                        None => match arguments.iter().position(|arg| self.holds(&arg.value)) {
                            Some(at) if function(self.app, &name).is_some() => {
                                self.enter(&name, at)
                            }
                            _ => {
                                let own = self.app.effects.get(&name).into_iter().flatten();
                                self.found.extend(own.cloned());
                                // Its effects are known, and what it offers is not.
                                self.offers(&name);
                                self.outside.insert(name);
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
