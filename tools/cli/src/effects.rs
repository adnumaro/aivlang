//! First-order effect checking on Gleam's typed syntax tree.
//! Grants authorize local use of primitives. A function's effects
//! also include the effects of the operations it calls.
use crate::equations::{
    explain,
    patterns::GUARD,
    words::{Change, respelled},
};
use crate::{Diagnostic, Policy, loops, once, outbound, project::Held, record::Record, resources};
use aiv_core::{
    ast::{
        AssignmentKind, Constant, Pattern, Statement, TypedAssert, TypedAssignment,
        TypedClauseGuard, TypedConstant, TypedExpr, TypedModule, TypedStatement,
        visit::{self, Visit},
    },
    type_::{ModuleValueConstructor, Type, ValueConstructorVariant},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Effects = BTreeSet<String>;
type Summary = BTreeMap<String, Effects>;

pub(crate) enum Primitive {
    Pure,
    Effect(String),
}

pub(crate) fn primitive(name: &str) -> Option<Primitive> {
    if name.starts_with("aiv/machine.") {
        return Some(Primitive::Effect("Machine".into()));
    }
    if name.starts_with("aiv/internal/machine.") {
        return Some(Primitive::Pure);
    }
    // This reserved, compiler-supplied module only constructs or inspects values.
    if name.starts_with("aiv/json.")
        || name.starts_with("aiv/html.")
        || name.starts_with("aiv/ui.")
        || name.starts_with("aiv/pages.")
        || name.starts_with("aiv/$form.")
        || name.starts_with("aiv/protocol.")
        || name.starts_with(resources::KEYS)
        || name == "aiv/outbound.header"
        || loops::form(name).is_some()
        || loops::joins(name)
    {
        return Some(Primitive::Pure);
    }
    if let Some(path) = name.strip_prefix(outbound::PREFIX) {
        let (destination, _) = path.split_once('.')?;
        return Some(Primitive::Effect(format!("Http<{destination}>")));
    }
    if let Some(path) = name.strip_prefix(resources::PREFIX) {
        let (resource, op) = path.split_once('.')?;
        return match op {
            "key" | "key_of" | "value" => Some(Primitive::Pure),
            "get" | "named" | "many" | "list" | "mine" | "public" => Some(Primitive::Effect(format!("Read<{resource}>"))),
            "put" => Some(Primitive::Effect(format!("Write<{resource}>"))),
            _ => None,
        };
    }
    let effect = match name {
        "aiv/privacy.reply" | "aiv/privacy.deny" | "aiv/$template.decimal" => {
            return Some(Primitive::Pure);
        }
        "aiv/colors.pair" | "aiv/colors.dark" | "aiv/flow.run" | "aiv/text.length" | "aiv/text.bytes" | "aiv/text.trim"
        | "aiv/text.nonblank" | "aiv/text.matches" | "aiv/list.length" => {
            return Some(Primitive::Pure);
        }
        "aiv/dict.new" | "aiv/dict.get" | "aiv/dict.insert" | "aiv/dict.delete"
        | "aiv/dict.size" => return Some(Primitive::Pure),
        "aiv/console.println" | "aiv/console.print" => Some("Print"),
        "aiv/external/decimal.add"
        | "aiv/external/gleam_string.reverse"
        | "aiv/external/gleam_string.uppercase" => Some("External"),
        "aiv/observe.tap" | "aiv/observe.trace" => Some("Trace"),
        "aiv/clock.now" => Some("Clock"),
        "aiv/person.signed_in" => Some("Person"),
        "aiv/store.get" => Some("Read"),
        "aiv/store.put" => Some("Write"),
        _ => None,
    }?;
    Some(Primitive::Effect(effect.into()))
}

// Gleam's resolved identity survives aliasing and shadowing.
pub(crate) fn function_name(expr: &TypedExpr) -> Option<String> {
    let (module, name) = match expr {
        TypedExpr::Var { constructor, .. } => match &constructor.variant {
            ValueConstructorVariant::ModuleFn { module, name, .. } => (module, name),
            _ => return None,
        },
        TypedExpr::ModuleSelect {
            constructor: ModuleValueConstructor::Fn { module, name, .. },
            ..
        } => (module, name),
        _ => return None,
    };
    Some(format!("{module}.{name}"))
}

pub(crate) fn is_constructor(expr: &TypedExpr) -> bool {
    match expr {
        TypedExpr::Var { constructor, .. } => constructor.variant.is_record(),
        TypedExpr::ModuleSelect {
            constructor: ModuleValueConstructor::Record { .. },
            ..
        } => true,
        _ => false,
    }
}

/// Where the name of a function can stand.
const FORM: &str = "For each element of a list, name the function in map(xs, f) or map(xs, f(y)).";

#[derive(Default)]
struct Body {
    // (effect, primitive, position) or (callee, position)
    direct: Vec<(String, String, u32)>,
    calls: Vec<(String, u32)>,
    // A named callback is also an ordinary edge for visibility and effects.
    callbacks: Vec<(String, u32)>,
    /// The constants of a module, with their places. A contract allows them as it does calls.
    constants: Vec<(String, u32)>,
    unsupported: Option<(u32, String)>,
    invalid_json: Option<u32>,
    // Each binding site identifies its statement, even through shadowing.
    // All names in a pattern such as `let r as alias = ...` share one obligation.
    result_bindings: BTreeMap<u32, u32>,
    unconsumed: BTreeSet<u32>,
    discarded: Option<u32>,
}

/// A Result, or a list of them as `map(orders, save)` gives it.
fn holds_result(ty: &Type) -> bool {
    ty.is_result() || ty.list_type().is_some_and(|item| holds_result(&item))
}

impl Body {
    fn results(&mut self, statements: &[TypedStatement]) {
        // The last expression is returned, even inside a nested block.
        let Some((_, prefix)) = statements.split_last() else {
            return;
        };
        for s in prefix {
            if !holds_result(&s.type_()) {
                continue;
            }
            let at = s.location().start;
            match s {
                Statement::Expression(_) => {
                    self.discarded.get_or_insert(at);
                }
                Statement::Assignment(binding) if binding.pattern.always_matches() => {
                    // Irrefutable Result patterns only bind or discard the value.
                    // Matching a specific constructor already inspects the Result.
                    self.unconsumed.insert(at);
                    for variable in binding.pattern.bound_variables() {
                        self.result_bindings.insert(variable.location.start, at);
                    }
                }
                _ => {}
            }
        }
    }

    fn use_binding(&mut self, site: u32) {
        if let Some(statement) = self.result_bindings.get(&site) {
            self.unconsumed.remove(statement);
        }
    }

    fn constant(&mut self, variant: &ValueConstructorVariant, at: u32) {
        if let ValueConstructorVariant::ModuleConstant { module, name, .. } = variant {
            self.constants.push((format!("{module}.{name}"), at));
        }
    }

    /// The first operation of another module that its contract does not list.
    fn unlisted(&self, key: &str, module: &str, policy: &Policy) -> Result<(), Diagnostic> {
        let Some(allowed) = &policy.calls else {
            return Ok(());
        };
        let used = |callee: &str| match callee.split_once('.') {
            Some((from, _)) => from != module && !allowed.contains(callee),
            None => false,
        };
        // The libraries of Aiv need no entry, and their constants stand in no form.
        let constants = self
            .constants
            .iter()
            .filter(|(c, _)| !c.starts_with("aiv/"));
        let mut all = self.calls.iter().chain(constants);
        let Some((callee, at)) = all.find(|(callee, _)| used(callee)) else {
            return Ok(());
        };
        let message = format!(
            "{key} calls {callee}, and the contract of {module} does not allow that call. It allows {}.",
            crate::project::allowed(allowed)
        );
        let refused = Diagnostic::at("A010", module, *at, message);
        Err(refused.unapproved(&["modules", module, "calls", callee]))
    }

    fn reject(&mut self, offset: u32, message: impl Into<String>) {
        self.unsupported
            .get_or_insert_with(|| (offset, message.into()));
    }
}

impl<'ast> Visit<'ast> for Body {
    fn visit_typed_clause_guard(&mut self, guard: &'ast TypedClauseGuard) {
        if let TypedClauseGuard::Var {
            definition_location,
            ..
        } = guard
        {
            self.use_binding(definition_location.start);
        }
        if let TypedClauseGuard::ModuleSelect {
            module_name,
            label,
            location,
            ..
        } = guard
        {
            let name = format!("{module_name}.{label}");
            self.constants.push((name, location.start));
        }
        visit::visit_typed_clause_guard(self, guard);
    }

    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        let at = expr.location().start;
        match expr {
            TypedExpr::Block { statements, .. } => self.results(statements),
            TypedExpr::Var { constructor, .. } if constructor.variant.is_local_variable() => {
                self.use_binding(constructor.variant.definition_location().start);
            }
            TypedExpr::Call { fun, arguments, .. } => {
                if let Some(name) = function_name(fun) {
                    // Resolve aliases and piped arguments before checking provenance.
                    // Only the compiler inserts both tokens at the call's start.
                    if name == "aiv/observe.tap" {
                        let point = src_span::SrcSpan::new(at, at);
                        if fun.location() != point
                            || !matches!(
                                arguments.first().map(|arg| &arg.value),
                                Some(TypedExpr::String { location, value, .. })
                                    if *location == point && !value.is_empty()
                            )
                        {
                            self.reject(
                                at,
                                "Use trace(value) instead of calling observe.tap directly.",
                            );
                        }
                    }
                    // Only the compiler knows the place of a trace.
                    if name == "aiv/observe.trace"
                        && !matches!(
                            arguments.last().map(|arg| &arg.value),
                            Some(TypedExpr::String { location, .. }) if location.is_empty()
                        )
                    {
                        self.reject(at, "Use trace(value) with one value.");
                    }
                    if name == "aiv/json.value"
                        && let Some(arg) = arguments.first()
                    {
                        let ty = arg.value.type_();
                        if !(ty.is_int()
                            || ty.is_bool()
                            || ty.is_string()
                            || ty
                                .named_type_name()
                                .is_some_and(|(m, n)| m == "aiv/json" && n == "Value"))
                        {
                            self.invalid_json.get_or_insert(arg.value.location().start);
                        }
                    }
                    // A form calls its function for each element, in order. So the caller has
                    // the effects of that call, and it needs the same approvals.
                    if loops::form(&name).is_some() {
                        for arg in arguments {
                            match loops::repeated(&arg.value) {
                                Some(call) => self.visit_typed_expr(call),
                                None => self.visit_typed_expr(&arg.value),
                            }
                        }
                        return;
                    }
                    if name == "aiv/flow.run" || name == "aiv/protocol.inspect" {
                        // Only resolved callback positions of compiler-owned
                        // functions can receive a direct reference to a pure step.
                        let callbacks = if name == "aiv/flow.run" { 2..=5 } else { 1..=1 };
                        for (index, arg) in arguments.iter().enumerate() {
                            if callbacks.contains(&index) {
                                let at = arg.value.location().start;
                                // inspect calls this literal immediately, once. Attribute all
                                // effects, call grants and discarded results to its caller.
                                // The lifetime pass also requires this whole caller to be pure.
                                if name == "aiv/protocol.inspect"
                                    && let TypedExpr::Fn { body, .. } = &arg.value
                                {
                                    self.results(body);
                                    visit::visit_typed_expr(self, &arg.value);
                                    continue;
                                }
                                let Some(target) = function_name(&arg.value) else {
                                    self.reject(at, "Use a named pure function as a callback.");
                                    continue;
                                };
                                if primitive(&target).is_some() {
                                    self.reject(
                                        at,
                                        "Use a named application function as a callback.",
                                    );
                                    continue;
                                }
                                self.callbacks.push((target.clone(), at));
                                self.calls.push((target, at));
                            } else {
                                self.visit_typed_expr(&arg.value);
                            }
                        }
                        return;
                    }
                    match primitive(&name) {
                        Some(Primitive::Pure) => {}
                        Some(Primitive::Effect(effect)) => self.direct.push((effect, name, at)),
                        None => self.calls.push((name, at)),
                    }
                } else if !is_constructor(fun) {
                    self.reject(
                        at,
                        "Indirect call without an effect contract. Call the function directly.",
                    );
                }
                // Gleam has resolved the callee. Check the arguments,
                // including functions passed as values.
                for arg in arguments {
                    self.visit_typed_expr(&arg.value);
                }
                return;
            }
            TypedExpr::Fn { .. } => self.reject(
                at,
                format!(
                    "Closures and callbacks require an effect contract. Use a direct call. {FORM}"
                ),
            ),
            TypedExpr::ModuleSelect {
                constructor: ModuleValueConstructor::Constant { .. },
                module_name,
                label,
                ..
            } => self.constants.push((format!("{module_name}.{label}"), at)),
            TypedExpr::Var { .. } | TypedExpr::ModuleSelect { .. } => {
                if let Some(name) = function_name(expr) {
                    self.reject(
                        at,
                        format!(
                            "Cannot pass {} as a value. Call the operation directly. {FORM}",
                            public_name(&name)
                        ),
                    );
                }
            }
            TypedExpr::Echo { .. } => self.direct.push(("Print".into(), "echo".into(), at)),
            TypedExpr::Panic { .. } => self.direct.push(("Abort".into(), "panic".into(), at)),
            // A hole does nothing yet. No program with one is built.
            TypedExpr::Todo { location, .. } if location.end - location.start == 1 => {}
            TypedExpr::Todo { .. } => self.direct.push(("Abort".into(), "todo".into(), at)),
            TypedExpr::PositionalAccess { record, .. } => self.visit_typed_expr(record),
            TypedExpr::Invalid { .. } => {
                self.reject(at, "Cannot verify the effects of this expression.")
            }
            _ => {}
        }
        visit::visit_typed_expr(self, expr);
    }

    fn visit_typed_assert(&mut self, assert: &'ast TypedAssert) {
        self.direct
            .push(("Abort".into(), "assert".into(), assert.location.start));
        visit::visit_typed_assert(self, assert);
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        if let AssignmentKind::Assert {
            location, message, ..
        } = &assignment.kind
        {
            self.direct
                .push(("Abort".into(), "let assert".into(), location.start));
            // Gleam's visitor skips the optional message on let assert.
            if let Some(message) = message {
                self.visit_typed_expr(message);
            }
        }
        visit::visit_typed_assignment(self, assignment);
    }

    fn visit_typed_constant(&mut self, constant: &'ast TypedConstant) {
        match constant {
            Constant::Var {
                constructor: Some(value),
                ..
            } if value.variant.is_module_fn() => {
                self.reject(
                    constant.location().start,
                    "Cannot store a function in a constant.",
                );
            }
            Constant::Todo { .. } | Constant::Invalid { .. } => {
                self.reject(
                    constant.location().start,
                    "A constant must be pure and defined.",
                );
            }
            _ => {
                if let Constant::Var {
                    constructor: Some(value),
                    ..
                } = constant
                {
                    self.constant(&value.variant, constant.location().start);
                }
                visit::visit_typed_constant(self, constant);
            }
        }
    }
}

/// The effects that private functions have and do not name in their headers, with what a
/// question about them needs.
#[derive(Clone, Default)]
pub(crate) struct Unnamed {
    /// Each function and effect.
    found: Vec<(String, String)>,
    /// What a function and effect has it from.
    causes: BTreeMap<(String, String), String>,
    callers: BTreeMap<String, Vec<String>>,
    public: BTreeSet<String>,
}

impl Unnamed {
    /// One question for each function that got an effect since the record. If it got the
    /// effect from another one that did, the question about that one names it.
    pub(crate) fn gained(&self, record: &Record) -> Vec<Notice> {
        let found = self.found.iter();
        let gained: Vec<_> = found
            .filter(|(name, effect)| record.lacks(name, effect))
            .collect();
        let got = |name: &str, effect: &str| {
            let mut all = gained.iter();
            all.any(|(own, other)| own == name && other == effect)
        };
        let mut notices: Vec<Notice> = Vec::new();
        for (name, effect) in &gained {
            let next = |from: &String| self.causes.get(&(from.clone(), effect.clone())).cloned();
            let path: Vec<_> = std::iter::successors(Some(name.clone()), next).collect();
            if path[1..].iter().any(|other| got(other, effect)) {
                continue;
            }
            let path = path
                .iter()
                .map(|part| public_name(part).to_owned())
                .collect();
            let heirs = self.reached(name, true).into_iter();
            let heirs: Vec<_> = heirs.filter(|heir| got(heir, effect)).collect();
            match notices.iter_mut().find(|own| own.function == *name) {
                Some(own) => {
                    // In the order of a header.
                    own.effects.push((effect.clone(), path));
                    own.effects.sort();
                    let new: Vec<_> = heirs.iter().filter(|h| !own.heirs.contains(h)).collect();
                    let new: Vec<_> = new.into_iter().cloned().collect();
                    own.heirs.extend(new);
                }
                None => {
                    let mut exported = self.reached(name, false);
                    exported.retain(|caller| self.public.contains(caller));
                    notices.push(Notice {
                        function: name.clone(),
                        effects: vec![(effect.clone(), path)],
                        heirs,
                        exported,
                    });
                }
            }
        }
        notices
    }

    /// Every function whose calls lead to this one, the nearest first. Without `beyond`, no
    /// way goes on after an exported function.
    fn reached(&self, name: &str, beyond: bool) -> Vec<String> {
        let mut all = vec![name.to_owned()];
        let mut next = 0;
        while let Some(own) = all.get(next) {
            let ends = !beyond && self.public.contains(own);
            let callers = self.callers.get(own).filter(|_| !ends);
            for caller in callers.into_iter().flatten() {
                if !all.contains(caller) {
                    all.push(caller.clone());
                }
            }
            next += 1;
        }
        all.split_off(1)
    }
}

/// A question to the author about the effects that a private function got.
pub(crate) struct Notice {
    function: String,
    /// Each effect with the calls from the function to the operation.
    effects: Vec<(String, Vec<String>)>,
    /// The other private functions that got them through this one.
    heirs: Vec<String>,
    /// The first exported function on each way from there to the callers.
    exported: Vec<String>,
}

/// The names in a sentence. The data for a program holds all of them.
fn named(names: &[String]) -> String {
    let shown = names[..names.len().min(4)].join(", ");
    match names.len().saturating_sub(4) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

impl Notice {
    /// What the program does, whether its author wants that, and what to do in each case.
    pub(crate) fn message(&self) -> String {
        let name = &self.function;
        let effects = self.effects.iter();
        let effects = effects.map(|(effect, path)| format!("{effect} ({})", path.join(" → ")));
        let effects = effects.collect::<Vec<_>>().join(" and ");
        let (word, before, it) = match self.effects.len() {
            1 => ("effect", "it did not", "it"),
            _ => ("effects", "it had none of them", "them"),
        };
        let has = if self.heirs.len() == 1 { "has" } else { "have" };
        let heirs = format!("{} {has} {it} too", named(&self.heirs));
        let verb = match self.exported.len() {
            1 => "performs",
            _ => "perform",
        };
        let exported = format!("the exported {} {verb} {it}", named(&self.exported));
        let so = match (self.heirs.is_empty(), self.exported.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!(" So {heirs}."),
            (true, false) => format!(" So {exported}."),
            (false, false) => format!(" So {heirs}, and {exported}."),
        };
        let mut calls: Vec<_> = self.effects.iter().map(|(_, path)| &path[1]).collect();
        calls.sort();
        calls.dedup();
        let calls = calls.iter().map(|call| format!("{name} → {call}"));
        let calls: Vec<_> = calls.collect();
        let word_call = if calls.len() == 1 { "call" } else { "calls" };
        let calls = calls.join(" and ");
        format!(
            "{name} has the {word} {effects}, and at the last check {before}.{so} Is this intended? If it is, do nothing: aivk build writes {it} in the headers. You can also write {it} there yourself. If it is not intended, remove the {word_call} {calls}."
        )
    }

    pub(crate) fn report(&self) -> serde_json::Value {
        let effects = self.effects.iter();
        let effects =
            effects.map(|(effect, path)| serde_json::json!({"effect":effect,"path":path}));
        serde_json::json!({"code":GAINED,"function":self.function,
            "effects":effects.collect::<Vec<_>>(),"inherited_by":self.heirs,
            "exported":self.exported,"message":self.message()})
    }
}

/// The code of a question to the author. The program is accepted.
pub(crate) const GAINED: &str = "E208";

struct Function<'a> {
    module: &'a str,
    public: bool,
    body: Body,
}

// Use source-level identities for diagnostics and agent-facing contracts.
// Keep resolved module identities inside the compiler and code generator.
pub(crate) fn public_name(key: &str) -> &str {
    match key {
        "aiv/console.print" => "print",
        "aiv/observe.trace" => "trace",
        _ => loops::form(key).unwrap_or(key),
    }
}

fn unexported(key: &str, module: &str, at: u32) -> Diagnostic {
    let name = key.rsplit('.').next().unwrap_or(key);
    let message = format!("{key} is public and the contract of {module} does not export it.");
    Diagnostic::at("A006", module, at, message).unapproved(&["modules", module, "exports", name])
}

pub fn analyze(
    modules: &BTreeMap<String, TypedModule>,
    policies: &BTreeMap<String, Policy>,
    annotations: &Summary,
    stores: &BTreeSet<String>,
) -> Result<(Summary, Summary, Unnamed), Diagnostic> {
    let mut functions = BTreeMap::new();
    // The compiler owns these library modules. Their public contracts propagate
    // to callers through the same edges and allow lists as application calls.
    for (module, policy) in policies {
        if module.starts_with(once::PREFIX) {
            for name in &policy.exports {
                functions.insert(
                    format!("{module}.{name}"),
                    Function {
                        module,
                        public: true,
                        body: Body::default(),
                    },
                );
            }
        }
    }
    for (module, ast) in modules {
        let policy = policies.get(module).ok_or_else(|| {
            Diagnostic::at("A001", module, 0, "The module has no architecture policy.")
        })?;
        let mut missing = policy.exports.clone();
        // A constant that an import names can stand where no pass can tell its module.
        let mut named = Body::default();
        for import in &ast.definitions.imports {
            let own = modules.get(import.module.as_str());
            let constants = own.map_or(&[][..], |own| &own.definitions.constants);
            for value in &import.unqualified_values {
                if constants.iter().any(|constant| constant.name == value.name) {
                    let name = format!("{}.{}", import.module, value.name);
                    named.constants.push((name, value.location.start));
                }
            }
        }
        named.unlisted(module, module, policy)?;
        for constant in &ast.definitions.constants {
            let key = format!("{module}.{}", constant.name);
            if constant.publicity.is_importable() && !missing.remove(constant.name.as_str()) {
                return Err(unexported(&key, module, constant.name_location.start));
            }
            let mut body = Body::default();
            body.visit_typed_module_constant(constant);
            if let Some((at, why)) = body.unsupported {
                return Err(Diagnostic::at("E203", module, at, why));
            }
            body.unlisted(&key, module, policy)?;
        }
        for fun in &ast.definitions.functions {
            let Some((span, name)) = &fun.name else {
                return Err(Diagnostic::at(
                    "E203",
                    module,
                    fun.location.start,
                    "Missing function name.",
                ));
            };
            let key = format!("{module}.{name}");
            // A delegated effect may refer to a store declared by a different
            // module. The contract itself cannot introduce a new resource.
            for effect in annotations.get(&key).into_iter().flatten() {
                // Installation accepts only declared destinations as imports.
                if let Some(name) = outbound::scope(effect)
                    && !policies
                        .values()
                        .any(|p| p.imports.contains(&format!("{}{name}", outbound::PREFIX)))
                {
                    return Err(Diagnostic::at(
                        "N102",
                        module,
                        span.start,
                        format!(
                            "No module may use {effect} in {key}. A contract describes the service, as aivk form outbound/{name} lists it, and a module gets the grant {effect}."
                        ),
                    ));
                }
                if let Some(store) = resources::scope(effect)
                    && !stores.contains(store)
                {
                    return Err(Diagnostic::at(
                        "E206",
                        module,
                        span.start,
                        format!(
                            "Unknown store in {key} · {effect}. Name a store that the contract of {module} grants."
                        ),
                    ));
                }
            }
            let public = fun.publicity.is_importable();
            if public && !missing.remove(name.as_str()) {
                return Err(unexported(&key, module, span.start));
            }
            if public && !annotations.contains_key(&key) {
                return Err(Diagnostic::at(
                    "E202",
                    module,
                    span.start,
                    format!("Missing effect contract for {key}. Use ! {{}} for a pure function."),
                ));
            }
            if let Some(arg) = fun
                .arguments
                .iter()
                .find(|arg| arg.type_.fn_types().is_some())
            {
                return Err(Diagnostic::at(
                    "E203",
                    module,
                    arg.location.start,
                    format!(
                        "{key} accepts a function without an effect contract. Use a direct call. {FORM}"
                    ),
                ));
            }
            let mut body = Body::default();
            body.results(&fun.body);
            body.visit_typed_function(fun);
            if let Some((at, why)) = body.unsupported {
                return Err(Diagnostic::at("E203", module, at, why));
            }
            if let Some(at) = body.invalid_json {
                return Err(Diagnostic::at(
                    "T003",
                    module,
                    at,
                    "JSON fields require a concrete String, Int, Bool or json.Value. Annotate unresolved parameters or construct an explicit JSON value.",
                ));
            }
            body.unlisted(&key, module, policy)?;
            for (effect, origin, at) in &body.direct {
                if !policy.grants.contains(effect) {
                    return Err(Diagnostic::at(
                        "E301",
                        module,
                        *at,
                        format!(
                            "{key} uses {}, and the contract of {module} does not grant {effect}.",
                            public_name(origin)
                        ),
                    )
                    .unapproved(&["modules", module, "grants", effect]));
                }
            }
            functions.insert(
                key,
                Function {
                    module,
                    public,
                    body,
                },
            );
        }
        if let Some(name) = missing.first() {
            return Err(Diagnostic::at(
                "A006",
                module,
                0,
                format!("Declared operation {module}.{name} is missing or private."),
            )
            .expects(serde_json::json!({"definition":format!("{module}.{name}")})));
        }
    }
    let (summary, reachable, unnamed) = infer(&functions, annotations)?;
    for function in functions.values() {
        for (callee, at) in &function.body.callbacks {
            let effects = &summary[callee];
            if !effects.is_empty() {
                return Err(Diagnostic::at(
                    "E207",
                    function.module,
                    *at,
                    format!("Callback {callee} must be pure. Its effects are {effects:?}."),
                ));
            }
        }
    }
    // Preserve the more specific authorization and effect errors on an
    // illegal call even when its result would also be dropped.
    for (key, function) in &functions {
        let body = &function.body;
        if let Some(at) = body
            .discarded
            .into_iter()
            .chain(body.unconsumed.iter().copied())
            .min()
        {
            return Err(Diagnostic::at(
                "T004",
                function.module,
                at,
                format!(
                    "{key} discards a Result. Return it, match Ok and Error, or pass it to a handler."
                ),
            ));
        }
    }
    Ok((summary, reachable, unnamed))
}

// Each effect travels along each reverse edge at most once, even in a cycle.
// One predecessor per function and effect lets us reconstruct the error path.
// Only a public contract limits its function. A private one inherits what reaches it.
fn infer(
    functions: &BTreeMap<String, Function<'_>>,
    annotations: &Summary,
) -> Result<(Summary, Summary, Unnamed), Diagnostic> {
    let mut callers = BTreeMap::<&str, Vec<(&str, u32)>>::new();
    let mut work = VecDeque::new();
    let mut contracts = VecDeque::new();
    let mut effects = Summary::new();
    for (name, fun) in functions {
        effects.insert(name.clone(), Effects::new());
        for (callee, at) in &fun.body.calls {
            if !functions.contains_key(callee) {
                return Err(Diagnostic::at(
                    "E204",
                    fun.module,
                    *at,
                    format!("The effects of {callee} are unknown."),
                ));
            }
            callers.entry(callee).or_default().push((name, *at));
        }
        for (effect, origin, at) in &fun.body.direct {
            work.push_back((name.as_str(), effect.as_str(), origin.as_str(), *at));
        }
        if fun.public {
            for effect in &annotations[name] {
                // Generated operations have no application body to visit.
                // Their declared effects describe the primitive itself.
                if fun.module.starts_with(once::PREFIX) {
                    work.push_back((name.as_str(), effect.as_str(), "conditional store", 0));
                } else {
                    contracts.push_back((name.as_str(), effect.as_str(), "public contract", 0));
                }
            }
        }
    }
    let mut causes = BTreeMap::new();
    let mut lacking = Vec::new();
    // Process primitives first so a diagnostic can point to the source.
    // Then propagate public contracts even when a body uses fewer effects.
    let mut reachable = Summary::new();
    for (from_body, mut work) in [(true, work), (false, contracts)] {
        while let Some((name, effect, source, at)) = work.pop_front() {
            let known = effects
                .get_mut(name)
                .expect("function registered before effect propagation");
            if !known.insert(effect.to_string()) {
                continue;
            }
            if functions[name].public && !annotations[name].contains(effect) {
                return Err(Diagnostic::at(
                    "E201",
                    functions[name].module,
                    at,
                    format!(
                        "{effect} exceeds the contract of {name} ({}).",
                        path(name, source, effect, &causes).join(" → ")
                    ),
                ));
            }
            causes.insert((name, effect), source);
            if annotations
                .get(name)
                .is_some_and(|header| !header.contains(effect))
            {
                lacking.push((name, effect));
            }
            if let Some(sites) = callers.get(name) {
                for &(caller, site) in sites {
                    work.push_back((caller, effect, name, site));
                }
            }
        }
        if from_body {
            // Public contracts are upper bounds. Retain the graph-reachable
            // primitives separately so a scoped edit cannot silently drop one.
            for (name, row) in &effects {
                if !row.is_empty() && functions[name].public {
                    reachable.insert(name.clone(), row.clone());
                }
            }
        }
    }
    let mut unnamed = Unnamed::default();
    if !lacking.is_empty() {
        let pair = |(name, effect): (&str, &str)| (name.to_owned(), effect.to_owned());
        let from = causes
            .iter()
            .map(|(own, from)| (pair(*own), from.to_string()));
        let callers = callers.iter().map(|(name, sites)| {
            let sites = sites.iter().map(|(caller, _)| caller.to_string());
            (name.to_string(), sites.collect())
        });
        let public = functions.iter().filter(|(_, own)| own.public);
        unnamed = Unnamed {
            found: lacking.into_iter().map(pair).collect(),
            causes: from.collect(),
            callers: callers.collect(),
            public: public.map(|(name, _)| name.clone()).collect(),
        };
    }
    Ok((effects, reachable, unnamed))
}

/// The calls from a function to the operation that has the effect.
fn path<'a>(
    name: &'a str,
    source: &'a str,
    effect: &'a str,
    causes: &BTreeMap<(&'a str, &'a str), &'a str>,
) -> Vec<String> {
    let next = |source: &&'a str| causes.get(&(*source, effect)).copied();
    let way = std::iter::successors(Some(source), next);
    let all = std::iter::once(name).chain(way);
    all.map(|name| public_name(name).to_owned()).collect()
}

/// Rules that need the checked effects of each call.
///
/// Named arguments run in the order of the declaration. Free order is safe while at
/// most one of them has an effect, so refuse the calls where the text misleads.
///
/// A declaration without parameters is a value while it has no effects, so its name
/// is its only spelling. With effects each use acts again, and `()` says so.
struct Uses<'a> {
    source: &'a str,
    effects: &'a Summary,
    issue: Option<(&'static str, u32, String)>,
    /// Parentheses to drop or to add. Each one repairs itself.
    calls: Vec<(u32, &'static str, Change)>,
}

fn acts(effects: &Summary, name: &str) -> bool {
    matches!(primitive(name), Some(Primitive::Effect(_)))
        || effects.get(name).is_some_and(|row| !row.is_empty())
}

/// Whether evaluating this expression can perform an effect.
struct Performs<'a>(&'a Summary, bool);

impl<'ast> Visit<'ast> for Performs<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        self.1 |= match expr {
            TypedExpr::Call { fun, .. } => {
                function_name(fun).is_some_and(|name| acts(self.0, &name))
            }
            TypedExpr::Echo { .. } | TypedExpr::Panic { .. } | TypedExpr::Todo { .. } => true,
            TypedExpr::PositionalAccess { record, .. } => {
                return self.visit_typed_expr(record);
            }
            _ => false,
        };
        visit::visit_typed_expr(self, expr);
    }
}

impl<'ast> Visit<'ast> for Uses<'_> {
    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        // The compiler binds what a guard names, so no () fits there.
        if let Pattern::Variable { name, location, .. } = &assignment.pattern
            && name.starts_with(GUARD)
        {
            let mut performs = Performs(self.effects, false);
            performs.visit_typed_expr(&assignment.value);
            if performs.1 {
                let own = &self.source[location.start as usize..location.end as usize];
                self.issue
                    .get_or_insert(("T001", location.start, explain::guard(own)));
                return;
            }
        }
        visit::visit_typed_assignment(self, assignment);
    }

    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        let mut arguments: &[_] = &[];
        match expr {
            TypedExpr::PositionalAccess { record, .. } => {
                return self.visit_typed_expr(record);
            }
            TypedExpr::Call {
                fun,
                arguments: given,
                open_parenthesis,
                ..
            } => {
                if is_constructor(fun) {
                    arguments = given;
                } else if given.is_empty()
                    && let Some(name) = function_name(fun)
                {
                    let (end, whole) = (fun.location().end as usize, expr.location());
                    match (open_parenthesis, acts(self.effects, &name)) {
                        (Some(open), false) => {
                            let why = "A declaration without effects is a value.";
                            let cut = (end..whole.end as usize, String::new());
                            self.calls.push((*open, why, cut));
                        }
                        // A template holds names and no calls.
                        (None, true)
                            if self.source[..fun.location().start as usize].ends_with('$') =>
                        {
                            let name = name.rsplit('.').next().unwrap_or(&name);
                            let why = format!(
                                "{name} has effects, so each use needs (), and a template holds only names. Name the result in a row above, as in value = {name}(), and write $value here."
                            );
                            self.issue
                                .get_or_insert(("P007", fun.location().start, why));
                        }
                        (None, true) => {
                            let why = "Each use of a declaration with effects runs them again.";
                            let add = (end..end, "()".to_owned());
                            self.calls.push((fun.location().start, why, add));
                        }
                        _ => {}
                    }
                }
            }
            TypedExpr::RecordUpdate {
                arguments: given, ..
            } => arguments = given,
            _ => {}
        }
        // The typed tree already holds them in the order in which they run.
        let run: Vec<_> = arguments
            .iter()
            .filter(|arg| arg.implicit.is_none())
            .filter(|arg| {
                let mut performs = Performs(self.effects, false);
                performs.visit_typed_expr(&arg.value);
                performs.1
            })
            .collect();
        if let Some(pair) = run
            .windows(2)
            .find(|pair| pair[0].location.start > pair[1].location.start)
        {
            let labels: Vec<_> = run.iter().filter_map(|arg| arg.label.as_deref()).collect();
            let why = format!(
                "These arguments have effects and run in the declared order: {}. Write them in that order, or give each result a name first, as in first = f(x).",
                labels.join(", ")
            );
            self.issue
                .get_or_insert(("P009", pair[1].location.start, why));
        }
        visit::visit_typed_expr(self, expr);
    }
}

pub fn uses(
    modules: &BTreeMap<String, TypedModule>,
    sources: &BTreeMap<String, String>,
    effects: &Summary,
) -> Result<(), Diagnostic> {
    Held::all(|held| {
        for (module, ast) in modules {
            held.pass(uses_in(module, ast, &sources[module], effects))?;
        }
        Ok(())
    })
}

fn uses_in(
    module: &str,
    ast: &TypedModule,
    source: &str,
    effects: &Summary,
) -> Result<(), Diagnostic> {
    let mut uses = Uses {
        source,
        effects,
        issue: None,
        calls: Vec::new(),
    };
    uses.visit_typed_module(ast);
    uses.calls.sort_by_key(|(at, ..)| *at);
    if let Some((at, why, _)) = uses.calls.first() {
        let changes = uses.calls.iter().map(|(_, _, change)| change.clone());
        let changes = changes.collect();
        let refused = respelled("P007", module, source, *at as usize, *why, changes);
        return Err(refused.known());
    }
    match uses.issue {
        Some((code, at, why)) => Err(Diagnostic::at(code, module, at, why)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend;

    fn check(
        source: &str,
        grants: &[&str],
        budget: &[&str],
    ) -> Result<(Summary, Summary), Diagnostic> {
        let name = "app".to_owned();
        let parsed = BTreeMap::from([(name.clone(), backend::parse(&name, source)?)]);
        let sources = BTreeMap::from([(name.clone(), source.to_owned())]);
        let (modules, _) = backend::infer(
            std::slice::from_ref(&name),
            parsed,
            &sources,
            aiv_core::build::Target::Erlang,
            None,
            &[],
        )?;
        let policy = Policy {
            exports: Effects::from(["main".to_owned()]),
            grants: grants.iter().map(|s| s.to_string()).collect(),
            ..Policy::default()
        };
        let annotations = Summary::from([(
            "app.main".to_owned(),
            budget.iter().map(|s| s.to_string()).collect(),
        )]);
        analyze(
            &modules,
            &BTreeMap::from([(name, policy)]),
            &annotations,
            &BTreeSet::new(),
        )
        .map(|(effects, reachable, _)| (effects, reachable))
    }

    #[test]
    fn assert_message_can_also_perform_effects() {
        let source = r#"pub fn main() {
            let assert Ok(n) = Ok(42) as echo "error"
            n
        }"#;
        let error = check(source, &["Abort"], &["Abort", "Print"]).unwrap_err();
        assert_eq!(error.code, "E301", "{error:?}");
        assert_eq!(error.offset as usize, source.find("echo").unwrap());
        check(source, &["Abort", "Print"], &["Abort", "Print"]).unwrap();
    }

    #[test]
    fn indirect_calls_and_function_constants_fail_closed() {
        for src in [
            "pub fn main(f: fn() -> Int) { f() }",
            "pub fn main() { fn() { 1 } }",
            "fn hidden() { 1 } const f = #(hidden, 2) pub fn main() { f }",
        ] {
            let error = check(src, &[], &[]).unwrap_err();
            assert_eq!(error.code, "E203", "{error:?}");
        }
    }

    #[test]
    fn constructors_and_record_updates_do_not_need_grants() {
        let source = r#"
          pub type Item { Item(id: Int) }
          pub fn main() {
            let item = Item(1)
            Ok(Item(..item, id: 2))
          }"#;
        check(source, &[], &[]).unwrap();
    }
}
