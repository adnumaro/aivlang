//! The forms that go through a list, after the checks and before the code. A form is checked
//! as a call that takes a function. Here each use becomes a loop of its module that calls the
//! named function directly, so no target ever has a value that is a function. The loops
//! stand once, in packages/collections/loops.gleam.
use crate::{backend, effects::function_name, equations};
use aiv_core::{
    ast::{
        ArgNames, CallArg, Publicity, Statement, TypedArg, TypedExpr, TypedFunction, TypedModule,
        TypedStatement,
    },
    build::Target,
    parse::JOIN,
    type_::{
        Type, TypeVar, ValueConstructor, ValueConstructorVariant,
        error::VariableOrigin,
        printer::{Names, Printer},
    },
};
use src_span::SrcSpan;
use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

/// No source can write this name.
pub(crate) const MODULE: &str = "aiv/$list";
pub(crate) const SOURCE: &str = aiv_collections::LOOPS;
pub(crate) const FORMS: [&str; 6] = ["map", "filter", "all", "any", "find", "fold"];

/// What the lowered source calls the values that a loop gives to the named function. In a
/// source a name with an underscore in front names nothing.
pub(crate) const RESULT: &str = "_aiv_done";
pub(crate) const ELEMENT: &str = "_aiv_first";
pub(crate) const POSITION: &str = "_aiv_at";

fn own(name: &str) -> Option<&str> {
    name.strip_prefix(MODULE)?.strip_prefix('.')
}

/// The form that this name of the checked tree stands for.
pub(crate) fn form(name: &str) -> Option<&str> {
    own(name).filter(|name| FORMS.contains(name))
}

/// Whether this name puts a list before another one, as in `[..xs, ..ys]`. The parser of the
/// core writes the call, and a source has no name for it.
pub(crate) fn joins(name: &str) -> bool {
    own(name) == Some(JOIN.1)
}

/// The call that a form repeats, from its last argument. A hole has none.
pub(crate) fn repeated(argument: &TypedExpr) -> Option<&TypedExpr> {
    match argument {
        TypedExpr::Fn { body, .. } => match body.as_slice() {
            [Statement::Expression(call)] => Some(call),
            _ => None,
        },
        _ => None,
    }
}

thread_local! {
    static LOOPS: Vec<TypedFunction> = {
        let order = [MODULE.to_owned()];
        let source = BTreeMap::from([(MODULE.to_owned(), SOURCE.to_owned())]);
        let parsed = backend::parse(MODULE, SOURCE).map(|ast| BTreeMap::from([(MODULE.to_owned(), ast)]));
        let checked = parsed.and_then(|ast| backend::infer(&order, ast, &source, Target::Erlang, None, vec![]));
        let Ok((mut modules, _)) = checked else {
            unreachable!("the loops of the Kit are checked by its tests");
        };
        modules.remove(MODULE).expect("the loops").definitions.functions
    };
}

fn named(functions: &[TypedFunction], name: &str) -> TypedFunction {
    let own = |f: &&TypedFunction| f.name.as_ref().is_some_and(|(_, own)| own == name);
    functions
        .iter()
        .find(own)
        .expect("a loop of the Kit")
        .clone()
}

/// Each form as `aivk discover` prints it, with the type that a query compares: the list and
/// the result.
pub(crate) fn signatures(names: &Names) -> Vec<(&'static str, String, Type)> {
    LOOPS.with(|loops| {
        let signature = |form: &&'static str| {
            let own = named(loops, form);
            let mut written = Vec::new();
            let mut print = Printer::new(names);
            for argument in &own.arguments {
                written.push(match &*argument.type_ {
                    Type::Fn { arguments, return_ } => {
                        // The last one is the position, which only a # reads.
                        let given = &arguments[..arguments.len() - 1];
                        let given: Vec<_> = given.iter().map(|ty| print.print_type(ty)).collect();
                        format!("f({})->{}", given.join(","), print.print_type(return_))
                    }
                    ty => print.print_type(ty).to_string(),
                });
            }
            let result = print.print_type(&own.return_type);
            let text = format!("{form}({})->{result}", written.join(","));
            let ty = Type::Fn {
                arguments: vec![own.arguments[0].type_.clone()],
                return_: own.return_type.clone(),
            };
            (*form, text.replace(", ", ","), ty)
        };
        FORMS.iter().map(signature).collect()
    })
}

/// Write each form of this module as a loop.
pub(crate) fn direct(module: &TypedModule) -> Cow<'_, TypedModule> {
    if !module
        .definitions
        .imports
        .iter()
        .any(|i| i.module == MODULE)
    {
        return Cow::Borrowed(module);
    }
    let mut module = module.clone();
    module.definitions.imports.retain(|i| i.module != MODULE);
    LOOPS.with(|loops| {
        let mut writer = Writer {
            loops,
            module: module.name.to_string(),
            inside: SrcSpan::default(),
            written: vec![],
            reverses: None,
        };
        let unused = &module.unused_definition_positions;
        for fun in &mut module.definitions.functions {
            writer.inside = fun.location;
            fun.body.iter_mut().for_each(|s| writer.statement(s));
            // One function serves every loop, so it stays if one of them does.
            if let Some(at) = &mut writer.reverses
                && unused.contains(&at.start)
            {
                *at = fun.location;
            }
        }
        writer.reverse();
        module.definitions.functions.extend(writer.written);
    });
    Cow::Owned(module)
}

struct Writer<'a> {
    loops: &'a [TypedFunction],
    module: String,
    /// The equation that is read. The generators leave out what starts where an unused
    /// equation does, so its loops take its place.
    inside: SrcSpan,
    written: Vec<TypedFunction>,
    /// The first equation with a loop that has to turn its finished list around.
    reverses: Option<SrcSpan>,
}

const REVERSE: &str = "$reverse";

impl Writer<'_> {
    fn statement(&mut self, statement: &mut TypedStatement) {
        for expr in statement_parts(statement) {
            self.expr(expr);
        }
    }

    fn expr(&mut self, expr: &mut TypedExpr) {
        // A form inside another one comes first, so the named function is always a plain call.
        parts(expr).into_iter().for_each(|part| self.expr(part));
        let TypedExpr::Call {
            fun,
            arguments,
            type_,
            location,
            ..
        } = expr
        else {
            return;
        };
        let name = function_name(fun);
        if name.as_deref().is_some_and(joins) {
            let given = std::mem::take(arguments).into_iter().map(|arg| arg.value);
            *expr = self.join(given.collect());
            return;
        }
        let Some(form) = name.as_deref().and_then(form) else {
            return;
        };
        let Some(call) = arguments
            .last()
            .and_then(|arg| repeated(&arg.value))
            .cloned()
        else {
            return;
        };
        let _ = arguments.pop();
        let given = std::mem::take(arguments);
        *expr = self.write(form, given, call, type_.clone(), *location);
    }

    /// Copy the loop of a form for one use and give back the call that starts it.
    fn write(
        &mut self,
        form: &str,
        given: Vec<CallArg<TypedExpr>>,
        mut call: TypedExpr,
        result: Arc<Type>,
        at: SrcSpan,
    ) -> TypedExpr {
        let name = format!("${form}_{}", self.written.len() + 1);
        let own = format!("{form}_loop");
        let mut copy = named(self.loops, &own);
        // The values of the named function that no element changes are computed once, before
        // the loop, and go along as parameters.
        let mut once = Vec::new();
        if let TypedExpr::Call { arguments, .. } = &mut call {
            for argument in arguments {
                if !stays(&argument.value) {
                    let value = variable(once.len(), argument.value.type_());
                    once.push(std::mem::replace(&mut argument.value, value));
                }
            }
        }
        let counts = matches!(&call, TypedExpr::Call { arguments, .. }
            if arguments.iter().any(|arg| local(&arg.value) == Some(POSITION)));
        let mut types = BTreeMap::new();
        pair(
            &copy.arguments[0].type_,
            &given[0].value.type_(),
            &mut types,
        );
        pair(&copy.return_type, &result, &mut types);
        let mut body = Body {
            form: &own,
            name: &name,
            module: &self.module,
            call: &call,
            once: once.iter().map(|value| value.type_()).collect(),
            counts,
            types: &types,
            reverses: false,
        };
        copy.body.iter_mut().for_each(|s| body.statement(s));
        let reverses = body.reverses;
        copy.arguments = body.kept(copy.arguments);
        for arg in &mut copy.arguments {
            arg.type_ = concrete(&arg.type_, &types);
        }
        for (i, value) in once.iter().enumerate() {
            copy.arguments.push(parameter(i, value.type_()));
        }
        copy.return_type = concrete(&copy.return_type, &types);
        copy.location = self.inside;
        copy.end_position = at.end;
        copy.name = Some((at, name.as_str().into()));
        // The public function of the template says how the loop starts.
        let start = named(self.loops, form);
        let [Statement::Expression(TypedExpr::Call { fun, arguments, .. })] = start.body.as_slice()
        else {
            unreachable!("a form starts its loop");
        };
        let mut fun = fun.clone();
        rename(&mut fun, &name, &self.module, copy.arguments.len());
        let names: Vec<_> = start
            .arguments
            .iter()
            .filter_map(|a| a.get_variable_name())
            .collect();
        let mut given = given.into_iter().map(Some).collect::<Vec<_>>();
        let first = body
            .kept(arguments.clone())
            .into_iter()
            .map(|mut argument| {
                let place =
                    local(&argument.value).and_then(|own| names.iter().position(|n| *n == own));
                if let Some(value) = place.and_then(|i| given.get_mut(i)?.take()) {
                    argument.value = value.value;
                }
                argument
            });
        let arguments = first.chain(once.into_iter().map(argument)).collect();
        self.written.push(copy);
        if reverses {
            self.reverses.get_or_insert(self.inside);
        }
        TypedExpr::Call {
            location: at,
            type_: result,
            fun,
            arguments,
            open_parenthesis: Some(at.start),
        }
    }

    /// Put a list before the rest. The template says how, and each part runs once, in order.
    fn join(&mut self, given: Vec<TypedExpr>) -> TypedExpr {
        fn fill(expr: &mut TypedExpr, given: &mut Vec<(String, TypedExpr)>, module: &str) {
            let place = given.iter().position(|(name, _)| local(expr) == Some(name));
            if let Some(place) = place {
                *expr = given.remove(place).1;
                return;
            }
            if let TypedExpr::Call { fun, arguments, .. } = expr {
                rename(fun, REVERSE, module, arguments.len());
            }
            parts(expr)
                .into_iter()
                .for_each(|part| fill(part, given, module));
        }
        self.reverses.get_or_insert(self.inside);
        let template = named(self.loops, JOIN.1);
        let names = template
            .arguments
            .iter()
            .filter_map(|a| a.get_variable_name());
        let mut given = names.map(|name| name.to_string()).zip(given).collect();
        let [Statement::Expression(body)] = template.body.as_slice() else {
            unreachable!("one expression joins two lists");
        };
        let mut body = body.clone();
        fill(&mut body, &mut given, &self.module);
        body
    }

    /// The function that turns a finished list around, if a loop needs it.
    fn reverse(&mut self) {
        let Some(at) = self.reverses else { return };
        let mut turn = named(self.loops, "reverse");
        let count = turn.arguments.len();
        let mut next = turn
            .body
            .iter_mut()
            .flat_map(statement_parts)
            .collect::<Vec<_>>();
        while let Some(expr) = next.pop() {
            if let TypedExpr::Call { fun, .. } = expr {
                rename(fun, REVERSE, &self.module, count);
            }
            next.extend(parts(expr));
        }
        (turn.location, turn.end_position) = (at, at.end);
        turn.name = Some((at, REVERSE.into()));
        self.written.push(turn);
    }
}

/// The copy of a loop while the named function takes the place of `f`.
struct Body<'a> {
    form: &'a str,
    name: &'a str,
    module: &'a str,
    call: &'a TypedExpr,
    once: Vec<Arc<Type>>,
    counts: bool,
    types: &'a BTreeMap<u64, Arc<Type>>,
    reverses: bool,
}

impl Body<'_> {
    /// What is left of the parameters or arguments `list, f, at, done` of a loop.
    fn kept<T>(&self, all: Vec<T>) -> Vec<T> {
        let kept = all.into_iter().enumerate();
        let kept = kept.filter(|(i, _)| *i != 1 && (*i != 2 || self.counts));
        kept.map(|(_, one)| one).collect()
    }

    fn statement(&mut self, statement: &mut TypedStatement) {
        for expr in statement_parts(statement) {
            self.expr(expr);
        }
    }

    fn expr(&mut self, expr: &mut TypedExpr) {
        parts(expr).into_iter().for_each(|part| self.expr(part));
        match expr {
            TypedExpr::Var { constructor, .. } => {
                constructor.type_ = concrete(&constructor.type_, self.types);
            }
            TypedExpr::Call { fun, arguments, .. } if local(fun) == Some("f") => {
                let mut call = self.call.clone();
                let TypedExpr::Call { arguments: own, .. } = &mut call else {
                    unreachable!("a form repeats a call");
                };
                for value in own.iter_mut().map(|arg| given(&mut arg.value)) {
                    // The last three names of the lowering are the last three arguments of `f`.
                    let place = [ELEMENT, POSITION, RESULT]
                        .iter()
                        .position(|name| local(value) == Some(name));
                    let from = match (place, arguments.len()) {
                        (Some(2), _) => Some(0),
                        (Some(i), count) => Some(count - 2 + i),
                        (None, _) => None,
                    };
                    if let Some(from) = from {
                        *value = arguments[from].value.clone();
                    }
                }
                *expr = call;
            }
            TypedExpr::Call { fun, arguments, .. } => {
                let Some(called) = function_name(fun) else {
                    return;
                };
                if called == format!("{MODULE}.{}", self.form) {
                    *arguments = self.kept(std::mem::take(arguments));
                    let once = self.once.iter().enumerate();
                    let once = once.map(|(i, ty)| variable(i, ty.clone()));
                    arguments.extend(once.map(argument));
                    rename(fun, self.name, self.module, arguments.len());
                } else {
                    self.reverses = true;
                    rename(fun, REVERSE, self.module, arguments.len());
                }
            }
            _ => {}
        }
    }
}

/// Whether an argument of the named function stands in the loop as it is: what the loop gives
/// and what the source writes out, such as a pattern that a target reads while it builds.
fn stays(value: &TypedExpr) -> bool {
    match value {
        TypedExpr::Int { .. } | TypedExpr::Float { .. } | TypedExpr::String { .. } => true,
        TypedExpr::Call { .. } | TypedExpr::List { .. } if converts(value) => {
            matches!(local(given(&mut value.clone())), Some(ELEMENT))
        }
        TypedExpr::List { elements, tail, .. } => elements.is_empty() && tail.is_none(),
        _ => matches!(local(value), Some(ELEMENT | POSITION | RESULT)),
    }
}

/// Whether the compiler put this call or list around a value, to make an address of it or the
/// parts of an element. The source has nothing at the place of such a function.
fn converts(value: &TypedExpr) -> bool {
    match value {
        TypedExpr::Call { fun, .. } => function_name(fun).is_some_and(|name| {
            let made = name == equations::html::TEXT && fun.location().is_empty();
            made || name.split('.').next() == Some(crate::pages::MODULE)
        }),
        TypedExpr::List {
            elements,
            tail: None,
            ..
        } => matches!(elements.as_slice(), [one] if converts(one) || local(one) == Some(ELEMENT)),
        _ => false,
    }
}

/// The value itself, or the one inside such a call or list.
fn given(value: &mut TypedExpr) -> &mut TypedExpr {
    if !converts(value) {
        return value;
    }
    match value {
        TypedExpr::Call { arguments, .. } => given(&mut arguments[0].value),
        TypedExpr::List { elements, .. } => given(&mut elements[0]),
        value => value,
    }
}

fn local(expr: &TypedExpr) -> Option<&str> {
    match expr {
        TypedExpr::Var {
            constructor, name, ..
        } if constructor.variant.is_local_variable() => Some(name),
        _ => None,
    }
}

/// The name and the place of a value that goes along. The generator for Erlang tells two
/// variables apart by their places alone, so each one has its own, behind those of the template.
fn value(i: usize) -> (String, SrcSpan) {
    let at = (SOURCE.len() + i) as u32;
    (format!("value_{i}"), SrcSpan::new(at, at))
}

fn variable(i: usize, type_: Arc<Type>) -> TypedExpr {
    let (name, at) = value(i);
    TypedExpr::Var {
        location: at,
        constructor: ValueConstructor::local_variable(at, VariableOrigin::generated(), type_),
        name: name.into(),
    }
}

fn argument(value: TypedExpr) -> CallArg<TypedExpr> {
    CallArg {
        label: None,
        location: value.location(),
        value,
        implicit: None,
    }
}

fn parameter(i: usize, type_: Arc<Type>) -> TypedArg {
    let (name, location) = value(i);
    TypedArg {
        names: ArgNames::Named {
            name: name.into(),
            location,
        },
        location,
        annotation: None,
        type_,
    }
}

/// Let this callee name a function of the module that is written.
fn rename(fun: &mut TypedExpr, to: &str, own: &str, count: usize) {
    if let TypedExpr::Var {
        constructor, name, ..
    } = fun
        && let ValueConstructorVariant::ModuleFn {
            name: called,
            module,
            arity,
            ..
        } = &mut constructor.variant
    {
        constructor.publicity = Publicity::Private;
        *name = to.into();
        *called = to.into();
        *module = own.into();
        *arity = count;
    }
}

/// The type that stands in one use for each open type of a loop.
fn pair(open: &Arc<Type>, given: &Arc<Type>, found: &mut BTreeMap<u64, Arc<Type>>) {
    if let Type::Var { type_ } = &**open {
        match &*type_.borrow() {
            TypeVar::Link { type_ } => pair(type_, given, found),
            TypeVar::Generic { id } | TypeVar::Unbound { id } => {
                found.insert(*id, given.clone());
            }
        }
        return;
    }
    if let Type::Var { type_ } = &**given {
        if let TypeVar::Link { type_ } = &*type_.borrow() {
            pair(open, type_, found);
        }
        return;
    }
    if let (
        Type::Named { arguments, .. },
        Type::Named {
            arguments: given, ..
        },
    ) = (&**open, &**given)
    {
        arguments
            .iter()
            .zip(given)
            .for_each(|(open, given)| pair(open, given, found));
    }
}

fn concrete(ty: &Arc<Type>, types: &BTreeMap<u64, Arc<Type>>) -> Arc<Type> {
    match &**ty {
        Type::Var { type_ } => match &*type_.borrow() {
            TypeVar::Link { type_ } => concrete(type_, types),
            TypeVar::Generic { id } | TypeVar::Unbound { id } => {
                types.get(id).unwrap_or(ty).clone()
            }
        },
        Type::Named {
            publicity,
            package,
            module,
            name,
            arguments,
            inferred_variant,
        } => Arc::new(Type::Named {
            publicity: *publicity,
            package: package.clone(),
            module: module.clone(),
            name: name.clone(),
            arguments: arguments.iter().map(|ty| concrete(ty, types)).collect(),
            inferred_variant: *inferred_variant,
        }),
        _ => ty.clone(),
    }
}

pub(crate) fn statement_parts(statement: &mut TypedStatement) -> Vec<&mut TypedExpr> {
    match statement {
        Statement::Expression(expr) => vec![expr],
        Statement::Assignment(assignment) => vec![&mut assignment.value],
        Statement::Use(call) => vec![&mut call.call],
        Statement::Assert(assert) => {
            let all = std::iter::once(&mut assert.value).chain(&mut assert.message);
            all.collect()
        }
    }
}

/// The expressions directly inside this one.
pub(crate) fn parts(expr: &mut TypedExpr) -> Vec<&mut TypedExpr> {
    use TypedExpr::*;
    fn values(arguments: &mut [CallArg<TypedExpr>]) -> impl Iterator<Item = &mut TypedExpr> {
        arguments.iter_mut().map(|arg| &mut arg.value)
    }
    match expr {
        Int { .. }
        | Float { .. }
        | String { .. }
        | Var { .. }
        | ModuleSelect { .. }
        | Invalid { .. } => vec![],
        Block { statements, .. } => statements.iter_mut().flat_map(statement_parts).collect(),
        Fn { body, .. } => body.iter_mut().flat_map(statement_parts).collect(),
        Pipeline {
            first_value,
            assignments,
            finally,
            ..
        } => {
            let stages = assignments.iter_mut().map(|(stage, _)| &mut *stage.value);
            let first = std::iter::once(&mut *first_value.value).chain(stages);
            first.chain(std::iter::once(&mut **finally)).collect()
        }
        List { elements, tail, .. } => elements.iter_mut().chain(tail.as_deref_mut()).collect(),
        Tuple { elements, .. } => elements.iter_mut().collect(),
        Call { fun, arguments, .. } => std::iter::once(&mut **fun)
            .chain(values(arguments))
            .collect(),
        BinOp { left, right, .. } => vec![left, right],
        Case {
            subjects, clauses, ..
        } => {
            let results = clauses.iter_mut().map(|clause| &mut clause.then);
            subjects.iter_mut().chain(results).collect()
        }
        RecordAccess { record, .. } | PositionalAccess { record, .. } => vec![record],
        TupleIndex { tuple, .. } => vec![tuple],
        Todo { message, .. } | Panic { message, .. } => {
            message.as_deref_mut().into_iter().collect()
        }
        Echo {
            expression,
            message,
            ..
        } => {
            let all = expression.as_deref_mut().into_iter();
            all.chain(message.as_deref_mut()).collect()
        }
        BitArray { segments, .. } => segments.iter_mut().map(|s| &mut *s.value).collect(),
        RecordUpdate {
            updated_record,
            constructor,
            arguments,
            ..
        } => {
            let first = [&mut **updated_record, &mut **constructor].into_iter();
            first.chain(values(arguments)).collect()
        }
        NegateBool { value, .. } | NegateInt { value, .. } => vec![value],
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    /// The code for the virtual machine calls the named function by its name.
    #[test]
    fn a_program_has_no_function_as_a_value() {
        let config = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\"]\ngrants = [\"Print\"]\n";
        let source = include_str!("../tests/fixtures/lists.aivl");
        let source = format!("main!Print = print(answers)\n{source}");
        let mut sources = BTreeMap::from([("main".to_owned(), source)]);
        let app = crate::project::check_config(config, &mut sources, &Default::default()).unwrap();
        assert!(!app.builtins.contains_key(super::MODULE));
        let code = crate::backend::generate(&app.modules["main"], &app.effects);
        // A value without parameters is computed once, in a function that OTP keeps.
        let code = code.replace("}, fun() ->", "}, KEPT ->");
        assert!(!code.contains("fun(") && !code.contains("fun "), "{code}");
        assert!(
            !code.contains("$list") && code.contains("'$fold_"),
            "{code}"
        );
    }

    /// Unused equations leave the program, and so do their loops.
    #[test]
    fn an_unused_equation_takes_its_loop_along() {
        let config = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
        for (main, used) in [("main = 1", false), ("main = names([1])", true)] {
            // The first equation joins two lists, and nothing uses it.
            let source =
                format!("{main}\nlonger xs = [..xs, 1]\nnames xs = map(xs, id)\nid x = x\n");
            let mut sources = BTreeMap::from([("main".to_owned(), source)]);
            let app =
                crate::project::check_config(config, &mut sources, &Default::default()).unwrap();
            let code = crate::backend::generate(&app.modules["main"], &app.effects);
            assert_eq!(code.contains("$map_1"), used, "{code}");
            assert_eq!(code.contains("$reverse"), used, "{code}");
        }
    }
}
