//! Describe resolved calls without guessing product intent from source text.
use crate::{
    Diagnostic,
    effects::function_name,
    equations::{forms, html},
    operation, pages,
    project::Checked,
};
use aiv_core::{
    ast::{
        AssignmentKind, TypedAssignment, TypedExpr, TypedFunction,
        visit::{self, Visit},
    },
    type_::{TypedCallArg, printer::Printer},
};
use aiv_transition::show::{self, Name, Shown};
use aiv_transition::shown;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

struct Calls<F>(F);
impl<'ast, F: FnMut(String, &'ast TypedExpr, &'ast [TypedCallArg])> Visit<'ast> for Calls<F> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        // The core visitor skips positional access and let-assert messages.
        if let TypedExpr::PositionalAccess { record, .. } = expr {
            return self.visit_typed_expr(record);
        }
        if let TypedExpr::Call { fun, arguments, .. } = expr
            && let Some(key) = function_name(fun)
            && !crate::loops::joins(&key)
        {
            (self.0)(key, fun, arguments);
        }
        visit::visit_typed_expr(self, expr);
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        if let AssignmentKind::Assert {
            message: Some(message),
            ..
        } = &assignment.kind
        {
            self.visit_typed_expr(message);
        }
        visit::visit_typed_assignment(self, assignment);
    }
}

pub(crate) fn calls(fun: &TypedFunction) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    Calls(|key, _, _| {
        keys.insert(key);
    })
    .visit_typed_function(fun);
    keys
}

/// The functions that a body calls or passes on by name.
pub(crate) fn uses(fun: &TypedFunction) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    Calls(|key, _, args: &[TypedCallArg]| {
        keys.insert(key);
        keys.extend(args.iter().filter_map(|arg| function_name(&arg.value)));
    })
    .visit_typed_function(fun);
    keys
}

/// Keep one actual spelling per resolved function for operation cards.
/// The zero-width callees generated for field reads and objects remain part
/// of the full call graph used by describe and intent validation.
pub(crate) fn written_calls(fun: &TypedFunction) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    let mut remember = |key: String, callee: &TypedExpr| {
        if callee.location().is_empty() {
            return;
        }
        let spelling = match callee {
            TypedExpr::Var { name, .. } => name.to_string(),
            TypedExpr::ModuleSelect {
                module_alias,
                label,
                ..
            } => match crate::effects::public_name(&key) {
                // The words print and trace need no module.
                word if !word.contains('.') => word.to_owned(),
                _ => format!("{module_alias}.{label}"),
            },
            _ => return,
        };
        names.entry(key).or_insert(spelling);
    };
    Calls(|key, callee, args: &[TypedCallArg]| {
        remember(key, callee);
        // Effect checking admits named functions only in trusted callback
        // positions. Show their signatures without counting them as direct
        // calls for intent.via. Inline closures are visited normally.
        for arg in args {
            if let Some(callback) = function_name(&arg.value) {
                remember(callback, &arg.value);
            }
        }
    })
    .visit_typed_function(fun);
    names
}

pub(crate) fn find<'a>(app: &'a Checked, key: &str) -> Result<&'a TypedFunction, Diagnostic> {
    let (module, name) = operation::split(key)?;
    let ast = app.modules.get(module).ok_or_else(|| operation::no_module(module))?;
    let mut all = ast.definitions.functions.iter();
    all.find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
        .ok_or_else(|| operation::no_function(module, name))
}

fn source_calls(fun: &TypedFunction) -> BTreeSet<String> {
    calls(fun)
        .into_iter()
        .map(|key| crate::effects::public_name(&key).to_string())
        .collect()
}

pub fn validate(app: &Checked) -> Result<(), Diagnostic> {
    for (key, intent) in &app.intent {
        let error = |message: String| Diagnostic::project("D001", format!("{key} · {message}"));
        let fun = find(app, key).map_err(|_| error("The module has no such function.".into()))?;
        if intent.goal.is_none() && intent.params.is_empty() && intent.via.is_none() {
            return Err(error(
                "Remove empty intent or declare goal, params or via.".into(),
            ));
        }
        for text in intent.goal.iter().chain(intent.params.values()) {
            if text.trim().is_empty()
                || text.chars().count() > 240
                || text.chars().any(char::is_control)
            {
                return Err(error(
                    "Use a nonempty single line of at most 240 characters.".into(),
                ));
            }
        }
        for param in intent.params.keys() {
            if !fun.arguments.iter().any(|arg| {
                arg.get_variable_name()
                    .is_some_and(|name| name.as_str() == param)
            }) {
                return Err(error(format!("Unknown parameter {param:?}.")));
            }
        }
        if let Some(required) = &intent.via
            && !source_calls(fun).contains(required)
        {
            return Err(error(format!("Expected a direct call to {required}.")));
        }
    }
    Ok(())
}

pub fn show(app: &Checked, key: &str, machine: bool, signature: bool) -> Result<(), Diagnostic> {
    let fun = find(app, key)?;
    let (module, _) = key.split_once('.').expect("resolved operation");
    let mut printer = Printer::new(&app.modules[module].names);
    let params: Vec<_> = fun
        .arguments
        .iter()
        .map(|arg| {
            let name = arg.get_variable_name().map_or("_", |n| n.as_str());
            let ty = printer.print_type(&html::plain(&arg.type_));
            // Aiv writes a type after its name in every place, and Gleam after a colon.
            format!("{name}{}{ty}", if app.canonical { ' ' } else { ':' })
        })
        .collect();
    let result = printer.print_type(&html::plain(&fun.return_type)).to_string();
    let rules = html::rules([(key, key.to_owned(), &html::places(fun))], false);
    let effects = &app.effects[key];
    let list = |items: &BTreeSet<String>| items.iter().cloned().collect::<Vec<_>>().join(",");
    if signature {
        let line = format!("{key}({})->{result}", params.join(","));
        let mut line = line.replace(", ", ",").replace(" -> ", "->");
        if !effects.is_empty() {
            line.push('!');
            line.push_str(&list(effects));
        }
        show::say(Name(&line).into());
        for rule in &rules {
            show::say(Name(rule).into());
        }
        return Ok(());
    }
    let mut direct = source_calls(fun);
    // The Kit writes these calls, and no source can.
    direct.retain(|name| {
        ![forms::MODULE, pages::MODULE].contains(&name.split('.').next().unwrap_or_default())
    });
    let mut callers = BTreeSet::new();
    for (path, ast) in &app.modules {
        for f in &ast.definitions.functions {
            if let Some((_, name)) = &f.name
                && calls(f).contains(key)
            {
                callers.insert(format!("{path}.{name}"));
            }
        }
    }
    let declared = app.intent.get(key);
    if machine {
        let mut report = json!({
            "ok":true, "operation":key, "declared":declared,
            "inferred":{"params":params,"returns":result,"public":fun.publicity.is_public(),
                        "effects":effects,"calls":direct,"called_by":callers}
        });
        if !rules.is_empty() {
            report["inferred"]["parts"] = json!(rules);
        }
        show::json(&report);
    } else {
        let visibility = if fun.publicity.is_public() {
            "public"
        } else {
            "private"
        };
        show::say(shown![
            visibility,
            " ",
            Name(&format!("{key}({}) -> {result}", params.join(",")))
        ]);
        for rule in &rules {
            show::say(Name(rule).into());
        }
        if effects.is_empty() {
            show::say("Pure".into());
        } else {
            show::say(shown!["May use ", Name(&list(effects))]);
        }
        if !direct.is_empty() {
            show::say(shown!["Calls ", Name(&list(&direct))]);
        }
        if !callers.is_empty() {
            show::say(shown!["Called by ", Name(&list(&callers))]);
        }
        if let Some(intent) = declared {
            show::say(shown!["Declared ", Shown::json(&json!(intent))]);
        }
    }
    Ok(())
}
