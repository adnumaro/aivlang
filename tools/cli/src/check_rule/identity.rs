//! Follow the acting identity through a checked operation and collect every
//! comparison it takes part in. A value that holds the actor may be stored,
//! named, read back or returned. Any other use stops the check. It must never
//! count as covered.
use crate::{effects, project::Checked};
use aiv_core::{
    analyse::Inferred,
    ast::{
        ArgNames, AssignmentKind, BinOp, BitArraySize, CallArg, Pattern, Statement, TypedArg,
        TypedClause, TypedClauseGuard as Guard, TypedExpr as Expr, TypedPattern, TypedStatement,
    },
    type_::ValueConstructorVariant,
};
use src_span::SrcSpan;
use std::{
    collections::{BTreeMap, BTreeSet},
    iter,
};

/// A parameter of the operation followed by the fields read from it.
pub(super) type Path = Vec<String>;

/// How often the actor is compared with each part of the arguments. None
/// stands for a constant or a computed value.
pub(super) type Tally = BTreeMap<Option<Path>, usize>;

/// One operation with what is known about each argument.
type Entered = (String, Vec<Flow>);

const MAX_DEPTH: usize = 8;

/// What the walk knows about one value.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Flow {
    /// Does not hold the actor and has no known place in the arguments.
    Plain,
    /// An argument or a part of one. "[]" stands for any item of a list.
    Input(Path),
    /// A record or tuple built here, by position.
    Built(Vec<Flow>),
    /// Holds the actor in a form the walk cannot read.
    Hidden,
}

pub(super) struct Comparison {
    pub module: String,
    pub equal: bool,
    pub left: SrcSpan,
    pub right: SrcSpan,
    /// The operand that carries the acting identity.
    pub actor: SrcSpan,
    /// Where the other operand comes from. None for a constant or a computed value.
    pub others: BTreeSet<Option<Path>>,
}

/// A Boolean helper that receives the actor.
pub(super) struct Call {
    pub module: String,
    pub span: SrcSpan,
    pub function: String,
}

pub(super) struct Walk<'a> {
    app: &'a Checked,
    actor: &'a [String],
    module: String,
    // Binding sites, not spellings. Offsets are unique within one module.
    bound: BTreeMap<u32, Flow>,
    // None while the same call is still being followed.
    seen: BTreeMap<Entered, Option<(Flow, Tally)>>,
    /// Counted at every call, as if each helper were written in its place.
    pub tally: Tally,
    pub found: Vec<Comparison>,
    pub calls: Vec<Call>,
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
        seen: BTreeMap::new(),
        tally: Tally::new(),
        found: Vec::new(),
        calls: Vec::new(),
        lost: None,
    };
    let inputs = parameters.iter().map(|name| walk.input(vec![name.clone()]));
    walk.enter(operation, inputs.collect());
    walk
}

fn depth(flow: &Flow) -> usize {
    match flow {
        Flow::Built(parts) => 1 + parts.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

impl Walk<'_> {
    fn input(&self, path: Path) -> Flow {
        // A recursive type could extend a path forever.
        if path.len() <= MAX_DEPTH || self.actor.starts_with(&path) {
            Flow::Input(path)
        } else {
            Flow::Plain
        }
    }

    fn carries(&self, flow: &Flow) -> bool {
        match flow {
            Flow::Plain => false,
            Flow::Input(path) => self.actor.starts_with(path),
            Flow::Built(parts) => parts.iter().any(|part| self.carries(part)),
            Flow::Hidden => true,
        }
    }

    /// The same content in a form that no later read can take apart.
    fn hidden<'f>(&self, flows: impl IntoIterator<Item = &'f Flow>) -> Flow {
        if flows.into_iter().any(|flow| self.carries(flow)) {
            Flow::Hidden
        } else {
            Flow::Plain
        }
    }

    fn build(&self, parts: Vec<Flow>) -> Flow {
        if parts.iter().all(|part| *part == Flow::Plain) {
            return Flow::Plain;
        }
        // A recursive helper could nest forever.
        if parts.iter().map(depth).max() >= Some(MAX_DEPTH) {
            return self.hidden(&parts);
        }
        Flow::Built(parts)
    }

    fn part(&self, flow: &Flow, label: Option<&str>, index: usize) -> Flow {
        match (flow, label) {
            (Flow::Input(path), Some(label)) => {
                self.input(path.iter().cloned().chain([label.to_string()]).collect())
            }
            (Flow::Built(parts), _) if index < parts.len() => parts[index].clone(),
            _ => self.hidden([flow]),
        }
    }

    fn item(&self, list: &Flow) -> Flow {
        match list {
            Flow::Input(_) if !self.carries(list) => self.part(list, Some("[]"), 0),
            _ => self.hidden([list]),
        }
    }

    fn join(&self, a: Flow, b: Flow) -> Flow {
        match (a, b) {
            (a, b) if a == b => a,
            (Flow::Built(a), Flow::Built(b)) if a.len() == b.len() => {
                self.build(iter::zip(a, b).map(|(a, b)| self.join(a, b)).collect())
            }
            (a, b) => self.hidden([&a, &b]),
        }
    }

    fn lose(&mut self, at: SrcSpan) {
        self.lost.get_or_insert((self.module.clone(), at.start));
    }

    fn consume(&mut self, flow: &Flow, at: SrcSpan) {
        if self.carries(flow) {
            self.lose(at);
        }
    }

    fn consumed(&mut self, expr: &Expr) {
        let flow = self.value(expr);
        self.consume(&flow, expr.location());
    }

    // A binding this walk missed must not look harmless.
    fn local(&self, definition: SrcSpan) -> Flow {
        let flow = self.bound.get(&definition.start);
        flow.cloned().unwrap_or(Flow::Hidden)
    }

    fn enter(&mut self, operation: &str, inputs: Vec<Flow>) -> Flow {
        let app = self.app;
        if inputs.iter().all(|flow| *flow == Flow::Plain) {
            return Flow::Plain;
        }
        let (module, name) = operation.split_once('.').expect("qualified operation");
        let functions = &app.modules[module].definitions.functions;
        let fun = functions
            .iter()
            .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
            .expect("checked application function");
        let key = (operation.to_string(), inputs);
        match self.seen.get(&key) {
            Some(Some((flow, tally))) => {
                let (flow, tally) = (flow.clone(), tally.clone());
                self.count(&tally);
                return flow;
            }
            // Recursion. Its own pass collects the comparisons.
            Some(None) if fun.return_type.is_bool() => return Flow::Plain,
            Some(None) => return self.hidden(&key.1),
            None => {}
        }
        self.seen.insert(key.clone(), None);
        let outside = std::mem::take(&mut self.tally);
        let bound = std::mem::take(&mut self.bound);
        let module = std::mem::replace(&mut self.module, module.to_string());
        self.parameters(&fun.arguments, &key.1);
        if fun.body.is_empty() && self.carries(&self.hidden(&key.1)) {
            self.lose(fun.location);
        }
        let flow = self.body(&fun.body);
        (self.bound, self.module) = (bound, module);
        let inside = std::mem::replace(&mut self.tally, outside);
        self.count(&inside);
        self.seen.insert(key, Some((flow.clone(), inside)));
        flow
    }

    fn count(&mut self, tally: &Tally) {
        for (other, times) in tally {
            let total = self.tally.entry(other.clone()).or_default();
            *total = total.saturating_add(*times);
        }
    }

    fn parameters(&mut self, arguments: &[TypedArg], inputs: &[Flow]) {
        for (i, arg) in arguments.iter().enumerate() {
            if let ArgNames::Named { location, .. }
            | ArgNames::NamedLabelled {
                name_location: location,
                ..
            } = &arg.names
            {
                let flow = inputs.get(i).cloned().unwrap_or(Flow::Plain);
                self.bound.insert(location.start, flow);
            }
        }
    }

    fn body(&mut self, statements: &[TypedStatement]) -> Flow {
        let mut last = Flow::Plain;
        for statement in statements {
            last = match statement {
                Statement::Expression(expr) => self.value(expr),
                Statement::Assignment(assignment) => {
                    let flow = self.value(&assignment.value);
                    self.bind(&assignment.pattern, &flow);
                    if let AssignmentKind::Assert {
                        message: Some(message),
                        ..
                    } = &assignment.kind
                    {
                        self.consumed(message);
                    }
                    flow
                }
                Statement::Use(call) => self.value(&call.call),
                Statement::Assert(assert) => {
                    for expr in iter::once(&assert.value).chain(&assert.message) {
                        self.consumed(expr);
                    }
                    Flow::Plain
                }
            };
        }
        last
    }

    /// A form gives each element of its list to a named function, as a recursion would.
    fn form(&mut self, fun: &Expr, arguments: &[CallArg<Expr>]) -> Option<Flow> {
        let name = effects::function_name(fun)?;
        if crate::loops::joins(&name) {
            let flows = self.values(arguments.iter().map(|arg| &arg.value));
            return Some(self.hidden(&flows));
        }
        let form = crate::loops::form(&name)?;
        let (own, given) = arguments.split_last()?;
        let Expr::Fn {
            arguments: parameters,
            body,
            ..
        } = &own.value
        else {
            return None;
        };
        let given = self.values(given.iter().map(|arg| &arg.value));
        let item = self.item(&given[0]);
        // What a fold carries can hold an element from its second step on.
        let first = self.hidden(given.iter().chain([&item]));
        let inputs = match form {
            "fold" => vec![first, item],
            _ => vec![item],
        };
        self.parameters(parameters, &[inputs, vec![Flow::Plain]].concat());
        let result = self.body(body);
        Some(match form {
            "all" | "any" => Flow::Plain,
            "map" => self.hidden([&result]),
            "fold" => self.hidden(given[1..].iter().chain([&result])),
            _ => self.hidden(&given),
        })
    }

    fn values<'e>(&mut self, exprs: impl IntoIterator<Item = &'e Expr>) -> Vec<Flow> {
        exprs.into_iter().map(|expr| self.value(expr)).collect()
    }

    fn value(&mut self, expr: &Expr) -> Flow {
        match expr {
            Expr::Int { .. }
            | Expr::Float { .. }
            | Expr::String { .. }
            | Expr::ModuleSelect { .. } => Flow::Plain,
            Expr::Var { constructor, .. } => match &constructor.variant {
                ValueConstructorVariant::LocalVariable { location, .. } => self.local(*location),
                _ => Flow::Plain,
            },
            Expr::Block { statements, .. } => self.body(statements),
            Expr::Pipeline {
                first_value,
                assignments,
                finally,
                ..
            } => {
                for step in iter::once(first_value).chain(assignments.iter().map(|(a, _)| a)) {
                    let flow = self.value(&step.value);
                    // The next step names either of these two places.
                    for at in [step.location, step.value.location()] {
                        self.bound.insert(at.start, flow.clone());
                    }
                }
                self.value(finally)
            }
            // Unknown code calls it with unknown arguments and keeps the result.
            Expr::Fn {
                arguments,
                body,
                location,
                ..
            } => {
                self.parameters(arguments, &[]);
                let flow = self.body(body);
                self.consume(&flow, *location);
                Flow::Plain
            }
            Expr::List { elements, tail, .. } => {
                let flows = self.values(elements.iter().chain(tail.as_deref()));
                self.hidden(&flows)
            }
            Expr::Tuple { elements, .. } => {
                let flows = self.values(elements);
                self.build(flows)
            }
            Expr::Call {
                fun,
                arguments,
                location,
                type_,
                ..
            } => {
                if let Some(flow) = self.form(fun, arguments) {
                    return flow;
                }
                let flows = self.values(arguments.iter().map(|arg| &arg.value));
                if fun.is_record_constructor_function() {
                    return self.build(flows);
                }
                // A comparison inside a library is not part of the rule.
                let name = effects::function_name(fun).filter(|name| {
                    let module = name.split_once('.').map(|(module, _)| module);
                    !name.starts_with("aiv/")
                        && module.is_some_and(|module| self.app.modules.contains_key(module))
                });
                if let Some(name) = name {
                    if type_.is_bool() && flows.iter().any(|flow| self.carries(flow)) {
                        self.call(*location, &name);
                    }
                    return self.enter(&name, flows);
                }
                self.consumed(fun);
                for (arg, flow) in arguments.iter().zip(&flows) {
                    self.consume(flow, arg.value.location());
                }
                Flow::Plain
            }
            Expr::BinOp {
                operator,
                left,
                right,
                ..
            } => {
                let sides = [left, right].map(|side| (side.location(), self.value(side)));
                self.operate(*operator, sides)
            }
            Expr::Case {
                subjects, clauses, ..
            } => self.case(subjects, clauses),
            Expr::RecordAccess {
                record,
                label,
                index,
                ..
            } => {
                let flow = self.value(record);
                self.part(&flow, Some(label), *index as usize)
            }
            Expr::PositionalAccess { record, index, .. }
            | Expr::TupleIndex {
                tuple: record,
                index,
                ..
            } => {
                let flow = self.value(record);
                self.part(&flow, None, *index as usize)
            }
            // The copied fields read a generated name placed on this record.
            Expr::RecordUpdate {
                updated_record,
                updated_record_assigned_name,
                arguments,
                ..
            } => {
                let flow = self.value(updated_record);
                if updated_record_assigned_name.is_some() {
                    let at = updated_record.location().start;
                    self.bound.insert(at, flow);
                }
                let flows = self.values(arguments.iter().map(|arg| &arg.value));
                self.build(flows)
            }
            Expr::Todo { message, .. } | Expr::Panic { message, .. } => {
                if let Some(message) = message {
                    self.consumed(message);
                }
                Flow::Plain
            }
            Expr::Echo {
                expression,
                message,
                ..
            } => {
                if let Some(message) = message {
                    self.consumed(message);
                }
                expression.as_ref().map_or(Flow::Plain, |e| self.value(e))
            }
            Expr::BitArray { segments, .. } => {
                for size in segments.iter().flat_map(|s| &s.options) {
                    if let Some(size) = size.value() {
                        self.consumed(size);
                    }
                }
                let flows = self.values(segments.iter().map(|s| s.value.as_ref()));
                self.hidden(&flows)
            }
            Expr::NegateBool { value, .. } | Expr::NegateInt { value, .. } => {
                self.consumed(value);
                Flow::Plain
            }
            Expr::Invalid { location, .. } => {
                self.lose(*location);
                Flow::Plain
            }
        }
    }

    fn case(&mut self, subjects: &[Expr], clauses: &[TypedClause]) -> Flow {
        let flows = self.values(subjects);
        let mut result = None;
        for clause in clauses {
            let single = clause.alternative_patterns.is_empty();
            for ((pattern, flow), subject) in clause.pattern.iter().zip(&flows).zip(subjects) {
                if single {
                    self.bind(pattern, flow);
                } else {
                    // One name can hold a different part in each alternative.
                    self.consume(flow, subject.location());
                    self.bind(pattern, &Flow::Plain);
                }
            }
            if let Some(guard) = &clause.guard {
                let flow = self.guard(guard);
                self.consume(&flow, guard.location());
            }
            let flow = self.value(&clause.then);
            result = Some(match result {
                Some(other) => self.join(other, flow),
                None => flow,
            });
        }
        result.unwrap_or(Flow::Plain)
    }

    fn guard(&mut self, guard: &Guard) -> Flow {
        match guard {
            Guard::Block { value, .. } => self.guard(value),
            Guard::BinaryOperator {
                operator,
                left,
                right,
                ..
            } => {
                let sides = [left, right].map(|side| (side.location(), self.guard(side)));
                self.operate(*operator, sides)
            }
            Guard::Not { expression, .. } => {
                let flow = self.guard(expression);
                self.consume(&flow, expression.location());
                Flow::Plain
            }
            Guard::Var {
                definition_location,
                ..
            } => self.local(*definition_location),
            Guard::TupleIndex { tuple, index, .. } => {
                let flow = self.guard(tuple);
                self.part(&flow, None, *index as usize)
            }
            Guard::FieldAccess {
                container,
                label,
                index,
                ..
            } => {
                let flow = self.guard(container);
                let index = index.map_or(usize::MAX, |index| index as usize);
                self.part(&flow, Some(label), index)
            }
            Guard::ModuleSelect { .. } | Guard::Constant(_) => Flow::Plain,
            Guard::Invalid { location, .. } => {
                self.lose(*location);
                Flow::Plain
            }
        }
    }

    fn bind(&mut self, pattern: &TypedPattern, flow: &Flow) {
        match pattern {
            Pattern::Discard { .. } | Pattern::BitArraySize(BitArraySize::Int { .. }) => {}
            Pattern::Variable { location, .. } => {
                self.bound.insert(location.start, flow.clone());
            }
            Pattern::Assign {
                location, pattern, ..
            } => {
                self.bound.insert(location.start, flow.clone());
                self.bind(pattern, flow);
            }
            Pattern::Constructor {
                arguments,
                constructor,
                ..
            } => {
                let labels = match constructor {
                    Inferred::Known(known) => known.field_map.as_ref(),
                    Inferred::Unknown => None,
                };
                let labels = labels
                    .map(|map| map.indices_to_labels())
                    .unwrap_or_default();
                for (i, arg) in arguments.iter().enumerate() {
                    let label = labels.get(&(i as u32)).map(|label| label.as_str());
                    self.bind(&arg.value, &self.part(flow, label, i));
                }
            }
            Pattern::Tuple { elements, .. } => {
                for (i, element) in elements.iter().enumerate() {
                    self.bind(element, &self.part(flow, None, i));
                }
            }
            Pattern::List { elements, tail, .. } => {
                let item = self.item(flow);
                for element in elements {
                    self.bind(element, &item);
                }
                if let Some(tail) = tail {
                    self.bind(&tail.pattern, flow);
                }
            }
            // These look inside the value.
            Pattern::Int { location, .. }
            | Pattern::Float { location, .. }
            | Pattern::String { location, .. } => self.consume(flow, *location),
            Pattern::StringPrefix {
                location,
                left_side_assignment,
                right_location,
                ..
            } => {
                self.consume(flow, *location);
                let left = left_side_assignment.iter();
                let left = left.flat_map(|name| [name.name_start_position, name.location.start]);
                for at in left.chain([right_location.start]) {
                    self.bound.insert(at, Flow::Plain);
                }
            }
            Pattern::BitArray { segments, location } => {
                self.consume(flow, *location);
                for segment in segments {
                    self.bind(&segment.value, &Flow::Plain);
                    for size in segment.options.iter().filter_map(|option| option.value()) {
                        self.bind(size, &Flow::Plain);
                    }
                }
            }
            // A size can name any earlier variable.
            Pattern::BitArraySize(size) => self.lose(size.location()),
            Pattern::Invalid { location, .. } => self.lose(*location),
        }
    }

    fn operate(&mut self, operator: BinOp, sides: [(SrcSpan, Flow); 2]) -> Flow {
        match operator {
            BinOp::Eq | BinOp::NotEq => self.compare(operator, &sides),
            BinOp::Concatenate => return self.hidden(sides.iter().map(|(_, flow)| flow)),
            _ => {
                for (at, flow) in &sides {
                    self.consume(flow, *at);
                }
            }
        }
        Flow::Plain
    }

    fn compare(&mut self, operator: BinOp, sides: &[(SrcSpan, Flow); 2]) {
        let [(left, a), (right, b)] = sides;
        let (actor, held, other) = if self.carries(a) {
            (left, a, b)
        } else if self.carries(b) {
            (right, b, a)
        } else {
            return;
        };
        for (at, flow) in sides {
            // Comparing a value built here can hide which part decides.
            if !matches!(flow, Flow::Plain | Flow::Input(_)) {
                self.consume(flow, *at);
            }
        }
        // Whole records compare the part of the other one where the actor sits.
        let other = match (held, other) {
            (Flow::Input(held), Flow::Input(other)) => {
                Some([other.as_slice(), &self.actor[held.len()..]].concat())
            }
            _ => None,
        };
        self.count(&Tally::from([(other.clone(), 1)]));
        let known = |c: &&mut Comparison| c.module == self.module && c.left == *left;
        if let Some(known) = self.found.iter_mut().find(known) {
            known.others.insert(other);
            return;
        }
        self.found.push(Comparison {
            module: self.module.clone(),
            equal: operator == BinOp::Eq,
            left: *left,
            right: *right,
            actor: *actor,
            others: BTreeSet::from([other]),
        });
    }

    fn call(&mut self, span: SrcSpan, function: &str) {
        let known = |c: &Call| c.module == self.module && c.span == span;
        // A recursive call belongs to the body it repeats.
        let mut calls = self.seen.iter();
        let running = calls.any(|((name, _), flow)| name == function && flow.is_none());
        if !running && !self.calls.iter().any(known) {
            self.calls.push(Call {
                module: self.module.clone(),
                span,
                function: function.to_string(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;
    use std::path::Path as File;

    /// An unbound name counts as the actor, so a binding form that the walk
    /// misses would reject sound rules. Use the examples as the sample.
    #[test]
    fn every_local_name_in_the_examples_has_a_known_origin() {
        let mut functions = 0;
        let examples = File::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for entry in examples.read_dir().unwrap() {
            let root = entry.unwrap().path();
            let Ok(app) = project::load(&root).and_then(|mut s| project::check(&root, &mut s))
            else {
                continue;
            };
            for (module, checked) in &app.modules {
                for fun in &checked.definitions.functions {
                    let mut walk = Walk {
                        app: &app,
                        actor: &["nobody".into()],
                        module: module.clone(),
                        bound: BTreeMap::new(),
                        seen: BTreeMap::new(),
                        tally: Tally::new(),
                        found: Vec::new(),
                        calls: Vec::new(),
                        lost: None,
                    };
                    walk.parameters(&fun.arguments, &[]);
                    let flow = walk.body(&fun.body);
                    let place = format!("{} · {:?}", root.display(), fun.name);
                    assert!(flow == Flow::Plain && walk.found.is_empty(), "{place}");
                    assert_eq!(walk.lost, None, "{place}");
                    functions += 1;
                }
            }
        }
        assert!(functions > 50, "{functions}");
    }
}
