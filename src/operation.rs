//! Let a trusted client supply a fixed project and one fully typed public
//! operation. The proposed text never selects a path, policy or signature.
use crate::{Diagnostic, project};
use aiv_core::ast::TypeAst;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;

fn complete(t: &TypeAst) -> bool {
    match t {
        TypeAst::Hole(_) => false,
        TypeAst::Var(_) => true,
        TypeAst::Tuple(t) => t.elements.iter().all(complete),
        TypeAst::Constructor(t) => t.arguments.iter().all(complete),
        TypeAst::Fn(t) => t.arguments.iter().all(complete) && complete(&t.return_),
    }
}

fn target(
    app: &project::Checked,
    module: &str,
    name: &str,
    source: &str,
) -> Result<(usize, Range<usize>), Diagnostic> {
    let absent = || {
        Diagnostic::project(
            "C002",
            "Choose a public application function as module.function.",
        )
    };
    let ast = app.modules.get(module).ok_or_else(absent)?;
    let fun = ast
        .definitions
        .functions
        .iter()
        .find(|f| f.publicity.is_public() && f.name.as_ref().is_some_and(|(_, n)| n == name))
        .ok_or_else(absent)?;
    let begin = fun.body_start.ok_or_else(absent)? as usize;
    let end = fun.end_position as usize;
    if !fun.return_annotation.as_ref().is_some_and(complete)
        || fun
            .arguments
            .iter()
            .any(|a| !a.annotation.as_ref().is_some_and(complete))
    {
        return Err(Diagnostic::at(
            "C003",
            module,
            fun.location.start,
            "Give the operation an explicit parameter and return type before delegating its body.",
        ));
    }
    if source.as_bytes().get(begin) != Some(&b'{')
        || end <= begin + 1
        || source.as_bytes().get(end - 1) != Some(&b'}')
    {
        return Err(absent());
    }
    Ok((fun.location.start as usize, begin + 1..end - 1))
}

pub fn run(
    root: &Path,
    operation: &str,
    sources: &mut BTreeMap<String, String>,
    emit: Option<bool>,
) -> Result<(), Diagnostic> {
    let (module, name) = operation.rsplit_once('.').ok_or_else(|| {
        Diagnostic::project(
            "C002",
            "Choose a public application function as module.function.",
        )
    })?;
    let config = project::config(root)?;
    let original = project::check_config(&config, &mut sources.clone())?;
    let source = sources
        .get(module)
        .ok_or_else(|| Diagnostic::project("C002", "Unknown application module."))?;
    let (start, span) = target(&original, module, name, source)?;
    let Some(export) = emit else {
        let policy = &original.policies[module];
        println!(
            "{}",
            json!({
                "operation":operation, "source":&source[start..=span.end],
                "grants":policy.grants,"imports":policy.imports,"calls":policy.calls,
                "effects":original.effects[operation],
            })
        );
        return Ok(());
    };

    let mut body = String::new();
    io::stdin().read_to_string(&mut body)?;
    if body.trim().is_empty() {
        return Err(Diagnostic::project(
            "C004",
            "Expected a function body on standard input.",
        ));
    }
    // Line boundaries keep a final single-line comment inside the operation.
    let text = format!("\n{body}\n");
    let end = span.start + text.len();
    let mut changed = source.clone();
    changed.replace_range(span.clone(), &text);
    sources.insert(module.to_string(), changed);
    let revised = project::check_config(&config, &mut sources.clone())?;
    let source = &sources[module];
    let (_, actual) = target(&revised, module, name, source)?;
    if actual != (span.start..end) {
        return Err(Diagnostic::at(
            "C004",
            module,
            span.start as u32,
            "The replacement must stay inside the selected function.",
        ));
    }
    if original.effects != revised.effects || original.reachable != revised.reachable {
        return Err(Diagnostic::at(
            "C005",
            module,
            span.start as u32,
            "The replacement changes the effects reachable from a public operation.",
        ));
    }
    if export {
        print!("{source}");
    } else {
        println!("{}", json!({"ok":true,"operation":operation}));
    }
    Ok(())
}
