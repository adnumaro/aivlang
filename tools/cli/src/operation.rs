//! Only the trusted client selects a project and fully typed public operations.
//! Proposed bodies never select a path, policy or signature.
use crate::{Diagnostic, gleam, project};
use aiv_core::{
    ast::{ArgNames, Statement, TypeAst, TypedFunction},
    parse::{
        Token,
        lexer::{make_equation_tokenizer, make_open_equation_tokenizer},
    },
    type_::{Type, TypeVar, printer::Printer},
};
use aiv_transition::show::{self, Message};
use serde_json::json;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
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
    equation: Option<&'a TypedFunction>,
}

fn target<'a>(
    app: &'a project::Checked,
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
            equation: None,
        });
    }
    let begin = fun.body_start.ok_or_else(absent)? as usize;
    let end = fun.end_position as usize;
    // The equation parser maps '=' and the exclusive end of the last token
    // back to the original line. Leave even the spacing around the RHS intact.
    if source.as_bytes().get(begin) == Some(&b'=') {
        let declaration = fun.location.start as usize..end;
        let header = source.get(declaration.start..begin).ok_or_else(absent)?;
        let rhs = source.get(begin + 1..end).ok_or_else(absent)?.trim_start();
        if declaration.start >= begin
            || header.contains(['\n', '\r'])
            || rhs.is_empty()
            || !matches!(fun.body.as_slice(), [Statement::Expression(_)])
        {
            return Err(absent());
        }
        return Ok(Selection {
            module,
            name,
            declaration,
            body: end - rhs.len()..end,
            equation: Some(fun),
        });
    }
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
        equation: None,
    })
}

pub(crate) enum Signature {
    Equation(String),
    Function(String),
}

/// Render the typed header for an author. Comments, the body and adjacent
/// declarations stay outside the brief. Transitions get their own schema.
pub(crate) fn signature(
    app: &project::Checked,
    module: &str,
    name: &str,
    source: &str,
) -> Result<Signature, Diagnostic> {
    let selection = target(app, module, name, source)?;
    if let Some(fun) = selection.equation {
        // A single printer preserves repeated type variables across parameters
        // and the return type. No submitted expression enters the author card.
        let mut printer = Printer::new(&app.modules[module].names);
        let args = fun
            .arguments
            .iter()
            .map(|arg| {
                let name = match &arg.names {
                    ArgNames::Named { name, .. }
                    | ArgNames::NamedLabelled { name, .. }
                    | ArgNames::Discard { name, .. }
                    | ArgNames::LabelledDiscard { name, .. } => name,
                };
                let ty = printer.print_type(&arg.type_);
                match app.edition {
                    // A lone type variable would read as another parameter.
                    5 if ty.bytes().all(|b| b.is_ascii_lowercase()) => name.to_string(),
                    5 => format!("{name} {ty}"),
                    _ => format!("{name}: {ty}"),
                }
            })
            .collect::<Vec<_>>();
        let result = printer.print_type(&fun.return_type);
        let head = if app.edition == 5 {
            std::iter::once(name)
                .chain(args.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            format!("{name}({})", args.join(", "))
        };
        return Ok(Signature::Equation(format!("{head} -> {result}")));
    }
    let brace = selection.body.start.checked_sub(1).ok_or_else(|| {
        Diagnostic::project("C002", "Use the transition schema for this operation.")
    })?;
    let header = &source[selection.declaration.start..brace];
    Ok(Signature::Function(
        header
            .lines()
            .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
            .flat_map(str::split_whitespace)
            .collect::<Vec<_>>()
            .join(" "),
    ))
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

fn equation_body<'a>(text: &'a str, prefix: &str, edition: u8) -> Result<Cow<'a, str>, Diagnostic> {
    let canonical = edition >= 4;
    // Accept one newline from a pipe. Check before trimming so a blank
    // first or last line cannot silently become part of a valid submission.
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    let text = text.trim_matches([' ', '\t']);
    let invalid = || {
        Diagnostic::project(
            "C004",
            "Supply optional leading 'let' bindings and one expression or decision rows. Omit comments and declarations.",
        )
    };
    if text.is_empty()
        || text.starts_with(['\n', '\r'])
        || text.ends_with('\n')
        || text.contains(['\u{85}', '\u{2028}', '\u{2029}'])
        || text.lines().any(|line| line.contains('\r'))
    {
        return Err(invalid());
    }
    // Distinguish comments from '//' inside a string. An unmatched closing
    // brace must never reach the generated function wrapper.
    let mut depth = 0usize;
    let lexer = match edition {
        5 => make_open_equation_tokenizer(text),
        _ => make_equation_tokenizer(text),
    };
    let tokens = lexer
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid())?;
    let tokens = crate::case_layout::lower("<body>", text, tokens).map_err(|_| invalid())?;
    let starts_match = matches!(tokens.first(), Some((_, Token::Case, _)))
        && tokens
            .iter()
            .take_while(|t| t.1 != Token::NewLine)
            .any(|t| t.1 == Token::LeftBrace && t.0 == t.2);
    let mut leading = true;
    let mut align = false;
    for line in tokens
        .split(|t| t.1 == Token::NewLine)
        .filter(|line| !line.is_empty())
    {
        if depth == 0 {
            leading = leading && crate::equations::binding_line(line, canonical);
            align |= leading;
        }
        for (i, (_, token, _)) in line.iter().enumerate() {
            match token {
                Token::CommentNormal | Token::CommentModule | Token::CommentDoc { .. } => {
                    return Err(invalid());
                }
                Token::LeftBrace => depth += 1,
                Token::RightBrace => depth = depth.checked_sub(1).ok_or_else(invalid)?,
                Token::Equal if depth == 0 && !(leading && i == 2) => return Err(invalid()),
                Token::RArrow if depth == 0 => align = true,
                _ => {}
            }
        }
    }
    if depth != 0 {
        return Err(invalid());
    }
    if canonical {
        // A scoped reply contains only the expression. The Kit owns the
        // whitespace after '=' so an edit can change the body shape.
        return Ok(if align {
            Cow::Owned(format!("\n  {}", text.replace('\n', "\n  ")))
        } else {
            Cow::Owned(format!(" {text}"))
        });
    }
    // A standalone layout match starts at column one in the reply. Restore
    // the original base indentation when the body follows '=' on a new line.
    let base = prefix.rsplit('\n').next().unwrap_or_default();
    if starts_match && !base.is_empty() && base.bytes().all(|c| c == b' ') {
        return Ok(Cow::Owned(text.replace('\n', &format!("\n{base}"))));
    }
    if text.lines().skip(1).any(|line| {
        !line.is_empty() && !line.starts_with([' ', '\t', '}', ']', ')']) && !line.starts_with(">>")
    }) {
        if !align {
            return Err(invalid());
        }
        // Standalone bindings and rows can start at column zero. Align continuations
        // with the first row or indent them under an inline equation header.
        let line = prefix.rsplit('\n').next().unwrap_or_default();
        let spaces = line.len() - line.trim_start().len();
        let indent = spaces + if spaces == line.len() { 0 } else { 2 };
        return Ok(Cow::Owned(
            text.replace('\n', &format!("\n{}", " ".repeat(indent))),
        ));
    }
    Ok(Cow::Borrowed(text))
}

// Adding a call can join a recursive inference group and specialize an
// untouched export. Keep the nominal identity and equality of type variables,
// ignoring their compiler-assigned IDs and the spelling of type aliases.
#[derive(Clone, PartialEq)]
pub(crate) enum InterfaceType {
    Named(String, String, String, Vec<Self>),
    Fn(Vec<Self>, Box<Self>),
    Tuple(Vec<Self>),
    Var(usize),
}

impl InterfaceType {
    pub(crate) fn of(t: &Type, vars: &mut BTreeMap<u64, usize>) -> Self {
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

/// What an edit does to the type of an equation, and what its author can do. Edition 5
/// has no place for the type of a result, so only the body can state it.
fn changed_type(
    before: &aiv_core::ast::TypedModule,
    after: &aiv_core::ast::TypedModule,
    name: &str,
    edited: impl Fn(&str) -> bool,
) -> Option<Message> {
    let types = |module: &aiv_core::ast::TypedModule| {
        let mut functions = module.definitions.functions.iter();
        let fun = functions.find(|fun| fun.name.as_ref().is_some_and(|(_, own)| own == name))?;
        let mut printer = Printer::new(&before.names);
        let arguments = fun.arguments.iter().map(|arg| &arg.type_);
        let types = arguments.map(|ty| printer.print_type(ty).to_string());
        let arguments: Vec<_> = types.collect();
        Some((arguments, printer.print_type(&fun.return_type).to_string()))
    };
    let (old, new) = types(before).zip(types(after))?;
    let module = &before.name;
    if !edited(name) {
        return Some(
            Message::from(format!(
                "The new body changes the type of {module}.{name}, which uses it."
            ))
            .and("Use each value as the type that it had before."),
        );
    }
    let (given, wanted) = (new.1, old.1);
    if given == wanted {
        return None;
    }
    // A type variable stands for what this body leaves open.
    let word = |c: char| !c.is_alphanumeric() && c != '_' && c != '.';
    let open = |ty: &str| ty.split(word).any(|part| part.len() == 1);
    let first = format!("{module}.{name} gives {wanted}, and this body gives {given}.");
    Some(match open(&given) && !open(&wanted) {
        true => Message::from(first)
            .and("No header can state the type of a result, so the body has to give all of it.")
            .and("Keep a row for the part that is missing. To give less on purpose, edit the module itself."),
        false => Message::from(first).and(format!("Every row has to give {wanted}.")),
    })
}

fn preserve_signatures(
    before: &project::Checked,
    after: &project::Checked,
    edits: &[(Selection<'_>, String)],
) -> Result<(), Diagnostic> {
    for (module, ast) in &before.modules {
        let exports = &before.policies[module].exports;
        // An equation can infer its entire interface from a private helper.
        // Freeze both sides of that dependency, including recursive groups.
        let names;
        let fixed = if edits
            .iter()
            .any(|(edit, _)| edit.module == module && edit.equation.is_some())
        {
            let functions = |tree: &aiv_core::ast::TypedModule| {
                tree.definitions
                    .functions
                    .iter()
                    .filter_map(|fun| fun.name.as_ref().map(|(_, name)| name.to_string()))
                    .collect::<BTreeSet<_>>()
            };
            names = functions(ast);
            if names != functions(&after.modules[module]) {
                return Err(Diagnostic::project(
                    "C004",
                    "The replacement changes equation declarations.",
                ));
            }
            &names
        } else {
            exports
        };
        for name in fixed {
            let signature = |tree: &aiv_core::ast::TypedModule| {
                tree.type_info
                    .values
                    .get(name.as_str())
                    .map(|value| InterfaceType::of(&value.type_, &mut BTreeMap::new()))
            };
            if signature(ast) != signature(&after.modules[module]) {
                if before.edition == 5
                    && let Some(message) = changed_type(ast, &after.modules[module], name, |name| {
                        let mut edits = edits.iter().map(|(edit, _)| edit);
                        edits.any(|edit| edit.module == module && edit.name == name)
                    })
                {
                    return Err(Diagnostic::project("C008", message));
                }
                if !exports.contains(name) {
                    return Err(Diagnostic::project(
                        "C008",
                        format!(
                            "The edit changes the type of private helper {module}.{name}. Keep its inferred signature fixed."
                        ),
                    ));
                }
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
        show::exact(source);
    } else {
        show::json(&json!({"ok":true,"operation":operation}));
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

/// Stock Gleam declares no outbound call, so its samples/ is its own.
pub(crate) fn beside(root: &Path, is_gleam: bool) -> Result<project::Beside, Diagnostic> {
    if is_gleam {
        Ok(project::Beside {
            infra: crate::infra::inputs(root)?,
            ..Default::default()
        })
    } else {
        project::Beside::read(root)
    }
}

pub(crate) fn check(
    config: &str,
    is_gleam: bool,
    sources: &Sources,
    beside: &project::Beside,
) -> Result<project::Checked, Diagnostic> {
    open(config, is_gleam, sources, beside)?.finished(sources)
}

/// A project whose other equations can still have holes.
pub(crate) fn open(
    config: &str,
    is_gleam: bool,
    sources: &Sources,
    beside: &project::Beside,
) -> Result<project::Checked, Diagnostic> {
    // The checker installs generated and trusted modules in its working copy.
    let mut sources = sources.clone();
    if is_gleam {
        project::whole(gleam::check_config(config, &mut sources)?, beside)
    } else {
        project::check_open(config, &mut sources, beside)
    }
}

pub(crate) fn select<'a>(
    app: &'a project::Checked,
    sources: &Sources,
    op: &'a str,
) -> Result<Selection<'a>, Diagnostic> {
    let (module, name) = split(op)?;
    let source = sources
        .get(module)
        .ok_or_else(|| Diagnostic::project("C002", "Unknown application module."))?;
    target(app, module, name, source)
}

/// An edited operation and the range of its new body.
type Spliced<'a> = (&'a Selection<'a>, std::ops::Range<usize>);

/// Check the new bodies. The author owns the body and the Kit owns the header, so a
/// type that the new body already gives leaves the header here.
fn headed(
    config: &str,
    is_gleam: bool,
    sources: &mut Sources,
    beside: &project::Beside,
    expected: &mut [Spliced],
) -> Result<project::Checked, Diagnostic> {
    loop {
        let error = match open(config, is_gleam, sources, beside) {
            Ok(revised) => return Ok(revised),
            Err(error) => error,
        };
        let rows = project::mechanical(&error).filter(|_| error.code == "P010");
        let (Some(rows), Some(source)) = (rows, sources.get_mut(&error.module)) else {
            return Err(error);
        };
        for row in rows {
            row.apply(source);
            for (edit, span) in &mut *expected {
                if edit.module == error.module && row.start < span.start {
                    let cut = row.from.len() - row.to.len();
                    *span = span.start - cut..span.end - cut;
                }
            }
        }
    }
}

/// Write the checked type of every parameter that an edited header leaves out.
fn annotate(original: &project::Checked, sources: &mut Sources, expected: &mut [Spliced]) {
    for i in 0..expected.len() {
        let (edit, span) = expected[i].clone();
        let (Some(fun), Some(source)) = (edit.equation, sources.get_mut(edit.module)) else {
            continue;
        };
        let mut printer = Printer::new(&original.modules[edit.module].names);
        let types = fun.arguments.iter().map(|arg| {
            let ty = printer.print_type(&arg.type_).to_string();
            let known = arg.annotation.is_some() || ty.bytes().all(|b| b.is_ascii_lowercase());
            (arg.location.end as usize, (!known).then_some(ty))
        });
        // The header did not change, so count from its '='.
        let old = fun.body_start.map_or(0, |at| at as usize);
        let Some(equal) = source[..span.start].rfind('=') else {
            continue;
        };
        for (at, ty) in types.collect::<Vec<_>>().into_iter().rev() {
            let Some(ty) = ty else { continue };
            source.insert_str(equal - (old - at), &format!(" {ty}"));
            for (other, span) in &mut expected[i..] {
                if other.module == edit.module {
                    *span = span.start + ty.len() + 1..span.end + ty.len() + 1;
                }
            }
        }
    }
}

/// Splice only spans selected from the checked baseline. Record the *new*
/// byte ranges so the reparse must agree even after earlier bodies grew.
pub(crate) fn apply(
    original: &project::Checked,
    config: &str,
    is_gleam: bool,
    sources: &mut Sources,
    beside: &project::Beside,
    edits: &mut [(Selection<'_>, String)],
) -> Result<(), Diagnostic> {
    edits.sort_unstable_by_key(|(e, _)| (e.module, e.body.start));
    let mut expected: Vec<Spliced> = Vec::with_capacity(edits.len());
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
            let mut start = next.len();
            if edit.equation.is_some() {
                let body = equation_body(text, &next, original.edition)?;
                if original.canonical {
                    next.truncate(next.trim_end().len());
                    start = next.len() + body.len() - body.trim_start().len();
                }
                next.push_str(&body);
            } else if edit.body.start == 0 {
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
    let checked = |sources: &mut Sources, expected: &mut Vec<Spliced>| {
        let revised = headed(config, is_gleam, sources, beside, expected)?;
        for (edit, span) in &*expected {
            let actual = target(&revised, edit.module, edit.name, &sources[edit.module])?;
            if actual.body != *span || actual.equation.is_some() != edit.equation.is_some() {
                return Err(Diagnostic::at(
                    "C004",
                    edit.module,
                    span.start as u32,
                    "The replacement must stay inside the selected function.",
                ));
            }
        }
        preserve_signatures(original, &revised, edits)?;
        Ok(revised)
    };
    let (mut typed, mut spans) = (sources.clone(), expected.clone());
    let revised = match checked(sources, &mut expected) {
        // The body can need a type that the header left to inference, or say less about
        // a parameter than the old one. The Kit knows it from the checked signature.
        Err(error) if original.edition == 5 && error.code != "C004" => {
            annotate(original, &mut typed, &mut spans);
            let revised = checked(&mut typed, &mut spans);
            (*sources, expected) = (typed, spans);
            revised?
        }
        revised => revised?,
    };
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
    let beside = beside(root, is_gleam)?;
    // The policy fixes the entire transition module, including a pure ABI.
    // It supports a first submission even if no valid earlier body exists.
    if let Some(export) = emit
        && !is_gleam
        && project::contract(&config, operation)?.1.is_some()
    {
        let body = read_body()?;
        require_body(&body)?;
        sources.insert(module.to_owned(), body);
        open(&config, is_gleam, sources, &beside)?;
        deliver(export, operation, &sources[module]);
        return Ok(());
    }
    let original = open(&config, is_gleam, sources, &beside)?;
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
        show::json(&view);
        return Ok(());
    };

    apply(
        &original,
        &config,
        is_gleam,
        sources,
        &beside,
        &mut [(selection, read_body()?)],
    )?;
    deliver(export, operation, &sources[module]);
    Ok(())
}
