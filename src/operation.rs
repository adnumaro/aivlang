//! Only the trusted client selects a project and fully typed public operations.
//! Proposed bodies never select a path, policy or signature.
use crate::{Diagnostic, gleam, project};
use aiv_core::{
    ast::TypeAst,
    type_::{Type, TypeVar},
};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;

pub(crate) type Sources = BTreeMap<String, String>;

fn complete(t: &TypeAst) -> bool {
    match t {
        TypeAst::Hole(_) => false,
        TypeAst::Var(_) => true,
        TypeAst::Tuple(t) => t.elements.iter().all(complete),
        TypeAst::Constructor(t) => t.arguments.iter().all(complete),
        TypeAst::Fn(t) => t.arguments.iter().all(complete) && complete(&t.return_),
    }
}

pub(crate) struct Selection<'a> {
    pub module: &'a str,
    name: &'a str,
    declaration: Range<usize>,
    body: Range<usize>,
}

fn target<'a>(
    app: &project::Checked,
    module: &'a str,
    name: &'a str,
    source: &str,
) -> Result<Selection<'a>, Diagnostic> {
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
    // The parser sees generated source for transitions. Its offsets do not
    // belong to the original file, which contains only the editable body.
    if app.transitions.contains_key(&format!("{module}.{name}")) {
        return Ok(Selection {
            module,
            name,
            declaration: 0..source.len(),
            body: 0..source.len(),
        });
    }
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
    Ok(Selection {
        module,
        name,
        declaration: fun.location.start as usize..end,
        body: begin + 1..end - 1,
    })
}

/// Render the typed header for an author. Comments, the body and adjacent
/// declarations stay outside the brief. Transitions get their own schema.
pub(crate) fn signature(
    app: &project::Checked,
    module: &str,
    name: &str,
    source: &str,
) -> Result<String, Diagnostic> {
    let selection = target(app, module, name, source)?;
    let brace = selection.body.start.checked_sub(1).ok_or_else(|| {
        Diagnostic::project("C002", "Use the transition schema for this operation.")
    })?;
    let header = &source[selection.declaration.start..brace];
    Ok(header
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" "))
}

fn require_body(body: &str) -> Result<(), Diagnostic> {
    if body.lines().all(|line| {
        let line = line.trim();
        line.is_empty() || line.starts_with("//")
    }) {
        return Err(Diagnostic::project(
            "C004",
            "Expected a function body on standard input.",
        ));
    }
    Ok(())
}

// Adding a call can join a recursive inference group and specialize an
// untouched export. Keep the nominal identity and equality of type variables,
// ignoring their compiler-assigned IDs and the spelling of type aliases.
#[derive(PartialEq)]
enum InterfaceType {
    Named(String, String, String, Vec<Self>),
    Fn(Vec<Self>, Box<Self>),
    Tuple(Vec<Self>),
    Var(usize),
}

impl InterfaceType {
    fn of(t: &Type, vars: &mut BTreeMap<u64, usize>) -> Self {
        match t {
            Type::Named {
                package,
                module,
                name,
                arguments,
                ..
            } => Self::Named(
                package.to_string(),
                module.to_string(),
                name.to_string(),
                arguments.iter().map(|x| Self::of(x, vars)).collect(),
            ),
            Type::Fn { arguments, return_ } => Self::Fn(
                arguments.iter().map(|x| Self::of(x, vars)).collect(),
                Box::new(Self::of(return_, vars)),
            ),
            Type::Tuple { elements } => {
                Self::Tuple(elements.iter().map(|x| Self::of(x, vars)).collect())
            }
            Type::Var { type_ } => match &*type_.borrow() {
                TypeVar::Link { type_ } => Self::of(type_, vars),
                TypeVar::Generic { id } | TypeVar::Unbound { id } => {
                    let index = vars.len();
                    Self::Var(*vars.entry(*id).or_insert(index))
                }
            },
        }
    }
}

fn preserve_exports(before: &project::Checked, after: &project::Checked) -> Result<(), Diagnostic> {
    for (module, ast) in &before.modules {
        for name in &before.policies[module].exports {
            let signature = |tree: &aiv_core::ast::TypedModule| {
                tree.type_info
                    .values
                    .get(name.as_str())
                    .map(|value| InterfaceType::of(&value.type_, &mut BTreeMap::new()))
            };
            if signature(ast) != signature(&after.modules[module]) {
                return Err(Diagnostic::project(
                    "C008",
                    format!(
                        "The edit changes the public type of {module}.{name}. Keep all exported signatures fixed."
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn read_body() -> Result<String, Diagnostic> {
    let mut body = String::new();
    io::stdin().read_to_string(&mut body)?;
    Ok(body)
}

fn deliver(export: bool, operation: &str, source: &str) {
    if export {
        print!("{source}");
    } else {
        println!("{}", json!({"ok":true,"operation":operation}));
    }
}

fn split(operation: &str) -> Result<(&str, &str), Diagnostic> {
    operation.rsplit_once('.').ok_or_else(|| {
        Diagnostic::project(
            "C002",
            "Choose a public application function as module.function.",
        )
    })
}

pub(crate) fn config(root: &Path, is_gleam: bool) -> Result<String, Diagnostic> {
    if is_gleam {
        gleam::config(root)
    } else {
        project::config(root)
    }
}

pub(crate) fn check(
    config: &str,
    is_gleam: bool,
    sources: &Sources,
) -> Result<project::Checked, Diagnostic> {
    // The checker installs generated and trusted modules in its working copy.
    let check = if is_gleam {
        gleam::check_config
    } else {
        project::check_config
    };
    check(config, &mut sources.clone())
}

pub(crate) fn select<'a>(
    app: &project::Checked,
    sources: &Sources,
    op: &'a str,
) -> Result<Selection<'a>, Diagnostic> {
    let (module, name) = split(op)?;
    let source = sources
        .get(module)
        .ok_or_else(|| Diagnostic::project("C002", "Unknown application module."))?;
    target(app, module, name, source)
}

/// Splice only spans selected from the checked baseline. Record the *new*
/// byte ranges so the reparse must agree even after earlier bodies grew.
pub(crate) fn apply(
    original: &project::Checked,
    config: &str,
    is_gleam: bool,
    sources: &mut Sources,
    edits: &mut [(Selection<'_>, String)],
) -> Result<(), Diagnostic> {
    edits.sort_unstable_by_key(|(e, _)| (e.module, e.body.start));
    let mut expected = Vec::with_capacity(edits.len());
    for group in edits.chunk_by(|(a, _), (b, _)| a.module == b.module) {
        let (first, _) = &group[0];
        let source = sources.get_mut(first.module).expect("selected module");
        let mut next = String::with_capacity(source.len());
        let mut cursor = 0;
        for (edit, text) in group {
            require_body(text)?;
            if edit.body.start < cursor {
                return Err(Diagnostic::project("C007", "Overlapping operation bodies."));
            }
            next.push_str(&source[cursor..edit.body.start]);
            let start = next.len();
            if edit.body.start == 0 {
                // A transition owns the entire module, without enclosing braces.
                next.push_str(text);
            } else {
                // Keep a final single-line comment inside its function.
                next.push('\n');
                next.push_str(text);
                next.push('\n');
            }
            expected.push((edit, start..next.len()));
            cursor = edit.body.end;
        }
        next.push_str(&source[cursor..]);
        *source = next;
    }
    let revised = check(config, is_gleam, sources)?;
    for (edit, span) in &expected {
        let actual = target(&revised, edit.module, edit.name, &sources[edit.module])?;
        if actual.body != *span {
            return Err(Diagnostic::at(
                "C004",
                edit.module,
                span.start as u32,
                "The replacement must stay inside the selected function.",
            ));
        }
    }
    preserve_exports(original, &revised)?;
    if original.effects != revised.effects || original.reachable != revised.reachable {
        let (edit, span) = expected
            .iter()
            .find(|(edit, _)| {
                let op = format!("{}.{}", edit.module, edit.name);
                original.reachable.get(&op) != revised.reachable.get(&op)
            })
            .unwrap_or(&expected[0]);
        return Err(Diagnostic::at(
            "C005",
            edit.module,
            span.start as u32,
            "The replacement changes the effects reachable from a public operation.",
        ));
    }
    Ok(())
}

pub fn run(
    root: &Path,
    operation: &str,
    sources: &mut Sources,
    emit: Option<bool>,
    is_gleam: bool,
) -> Result<(), Diagnostic> {
    let (module, _) = split(operation)?;
    let config = config(root, is_gleam)?;
    // The policy fixes the entire transition module, including a pure ABI.
    // It supports a first submission even if no valid earlier body exists.
    if let Some(export) = emit
        && !is_gleam
        && project::contract(&config, operation)?.1.is_some()
    {
        let body = read_body()?;
        require_body(&body)?;
        sources.insert(module.to_owned(), body);
        check(&config, is_gleam, sources)?;
        deliver(export, operation, &sources[module]);
        return Ok(());
    }
    let original = check(&config, is_gleam, sources)?;
    let selection = select(&original, sources, operation)?;
    let Some(export) = emit else {
        let policy = &original.policies[module];
        let mut view = json!({
            "operation":operation, "source":&sources[module][selection.declaration],
            "grants":policy.grants,"imports":policy.imports,"calls":policy.calls,
            "effects":original.effects[operation],
        });
        if let Some(schema) = original.transitions.get(operation) {
            view["transition"] = json!(schema);
        }
        println!("{view}");
        return Ok(());
    };

    apply(
        &original,
        &config,
        is_gleam,
        sources,
        &mut [(selection, read_body()?)],
    )?;
    deliver(export, operation, &sources[module]);
    Ok(())
}
