//! Describe resolved calls without guessing product intent from source text.
use crate::{Diagnostic, effects::function_name, project::Checked};
use aiv_core::{
    ast::{
        AssignmentKind, TypedAssignment, TypedExpr, TypedFunction,
        visit::{self, Visit},
    },
    type_::printer::Printer,
};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Default)]
struct Calls(BTreeSet<String>);
impl<'ast> Visit<'ast> for Calls {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        // The core visitor skips positional access and let-assert messages.
        if let TypedExpr::PositionalAccess { record, .. } = expr {
            return self.visit_typed_expr(record);
        }
        if let TypedExpr::Call { fun, .. } = expr
            && let Some(key) = function_name(fun)
        {
            self.0.insert(key);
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

fn calls(fun: &TypedFunction) -> BTreeSet<String> {
    let mut result = Calls::default();
    result.visit_typed_function(fun);
    result.0
}

fn find<'a>(app: &'a Checked, key: &str) -> Result<&'a TypedFunction, Diagnostic> {
    if let Some((module, name)) = key.split_once('.')
        && let Some(ast) = app.modules.get(module)
        && let Some(fun) = ast
            .definitions
            .functions
            .iter()
            .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
    {
        return Ok(fun);
    }
    Err(Diagnostic::project(
        "D001",
        format!("Unknown application operation {key:?}. Use module.function."),
    ))
}

pub fn validate(app: &Checked) -> Result<(), Diagnostic> {
    for (key, intent) in &app.intent {
        let fun = find(app, key)?;
        let error = |message: String| Diagnostic::project("D001", format!("{key} · {message}"));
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
            && !calls(fun).contains(required)
        {
            return Err(error(format!("Expected a direct call to {required:?}.")));
        }
    }
    Ok(())
}

pub fn show(app: &Checked, key: &str, machine: bool) -> Result<(), Diagnostic> {
    let fun = find(app, key)?;
    let (module, _) = key.split_once('.').expect("resolved operation");
    let mut printer = Printer::new(&app.modules[module].names);
    let params: Vec<_> = fun
        .arguments
        .iter()
        .map(|arg| {
            let name = arg.get_variable_name().map_or("_", |n| n.as_str());
            format!("{name}:{}", printer.print_type(&arg.type_))
        })
        .collect();
    let result = printer.print_type(&fun.return_type).to_string();
    let effects = &app.effects[key];
    let direct = calls(fun);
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
        println!(
            "{}",
            json!({
                "ok":true, "operation":key, "declared":declared,
                "inferred":{"params":params,"returns":result,"public":fun.publicity.is_public(),
                            "effects":effects,"calls":direct,"called_by":callers}
            })
        );
    } else {
        let list = |items: &BTreeSet<String>| items.iter().cloned().collect::<Vec<_>>().join(",");
        let visibility = if fun.publicity.is_public() {
            "public"
        } else {
            "private"
        };
        println!("{visibility} {key}({}) -> {result}", params.join(","));
        if effects.is_empty() {
            println!("Pure");
        } else {
            println!("May use {}", list(effects));
        }
        if !direct.is_empty() {
            println!("Calls {}", list(&direct));
        }
        if !callers.is_empty() {
            println!("Called by {}", list(&callers));
        }
        if let Some(intent) = declared {
            println!("Declared {}", json!(intent));
        }
    }
    Ok(())
}
