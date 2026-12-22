//! Equation headers. The ordinary parser still owns every expression.
//! Inserted punctuation occupies zero bytes, except the opening brace at '='.
pub(crate) mod canonical;
mod chain;
pub(crate) mod names;
mod printpipe;
use crate::{Diagnostic, Effects, Policy, backend, syntax};
use aiv_core::{
    ast::{Definition, Publicity, Statement, UntypedModule},
    parse::{
        Token,
        lexer::{Spanned, make_equation_tokenizer, string_to_keyword},
        parse_aiv_tokens,
    },
};
use aiv_frontend::{Lowered, boolean, declarations, lower_expressions};
use std::collections::{BTreeMap, BTreeSet};

fn error(module: &str, at: u32, message: impl Into<String>) -> Diagnostic {
    Diagnostic::at("P003", module, at, message)
}

fn ordinary(tokens: &[Spanned]) -> bool {
    use Token::*;
    let mut code = tokens.iter().map(|t| &t.1).filter(|t| {
        !matches!(
            t,
            NewLine | CommentNormal | CommentModule | CommentDoc { .. }
        )
    });
    match code.next() {
        Some(UpName { .. }) => false,
        Some(Name { name }) => {
            matches!(name.as_str(), "pure" | "query" | "command")
                && matches!(code.next(), Some(Name { .. }))
                && matches!(code.next(), Some(LeftParen))
        }
        _ => true,
    }
}

/// Only a qualified use can select an existing grant. Unmatched names may
/// denote local record values, so leave those to ordinary name resolution.
fn imports<'a>(
    module: &str,
    tokens: &[Spanned],
    policy: &'a Policy,
) -> Result<BTreeMap<&'a str, (u32, u32)>, Diagnostic> {
    use Token::*;
    let mut found = BTreeMap::new();
    // The parser accepts continuations on either side of a qualifier's dot.
    let tokens: Vec<_> = tokens.iter().filter(|t| t.1 != NewLine).collect();
    for (i, window) in tokens.windows(3).enumerate() {
        let [
            (start, Name { name }, end),
            (_, Dot, _),
            (_, Name { .. } | UpName { .. }, _),
        ] = window
        else {
            continue;
        };
        if i > 0 && tokens[i - 1].1 == Dot {
            continue;
        }
        let mut matches = policy
            .imports
            .iter()
            .filter(|path| path.rsplit('/').next() == Some(name.as_str()));
        let Some(path) = matches.next() else { continue };
        if let Some(other) = matches.next() {
            return Err(error(
                module,
                *start,
                format!(
                    "Ambiguous qualifier {name} matches {path} and {other}. Use explicit imports in a regular module."
                ),
            ));
        }
        if !aiv_transition::valid_name(path)
            || path.split('/').any(|s| string_to_keyword(s).is_some())
        {
            return Err(error(
                module,
                *start,
                format!("Invalid import path {path}."),
            ));
        }
        found.entry(path.as_str()).or_insert((*start, *end));
    }
    Ok(found)
}

enum Expected<'a> {
    Function(Equation<'a>),
    Variant {
        name: &'a str,
        span: src_span::SrcSpan,
        end: u32,
    },
}

struct Equation<'a> {
    name: &'a str,
    start: u32,
    name_end: u32,
    arity: usize,
    equal: u32,
    end: u32,
}

// Find the next parameter without interpreting the type itself. Commas
// belong only to nested type arguments. The core validates the annotation.
fn parameter_end(
    module: &str,
    header: &[Spanned],
    start: usize,
    edition: u8,
) -> Result<usize, Diagnostic> {
    use Token::*;
    let mut i = start + 1;
    if !matches!(header.get(i), Some((_, Colon, _))) {
        return Ok(i);
    }
    i += 1;
    if edition == 5 {
        if !matches!(header.get(i), Some((at, Colon, _)) if *at == header[i-1].2) {
            return Err(canonical::error(
                module,
                header[i - 1].0,
                "Annotate an equation parameter with name::Type, or omit its type for inference.",
            ));
        }
        i += 1;
    }
    let annotation = i;
    let mut depth = 0usize;
    while let Some((at, token, _)) = header.get(i) {
        match token {
            Name { .. } | DiscardName { .. }
                if depth == 0 && i > annotation && header[i - 1].1 != RArrow =>
            {
                break;
            }
            LeftParen => depth += 1,
            RightParen if depth > 0 => depth -= 1,
            Comma if depth > 0 => (),
            Name { .. } | DiscardName { .. } | UpName { .. } | Dot | Hash | Fn | RArrow => (),
            _ => {
                return Err(error(
                    module,
                    *at,
                    "Expected a parameter type or a space before the next parameter.",
                ));
            }
        }
        i += 1;
    }
    if i == annotation || depth > 0 {
        return Err(error(
            module,
            header[annotation - 1].0,
            "Expected a complete parameter type.",
        ));
    }
    Ok(i)
}

// The RHS may be a regular expression containing its own case clauses.
// Never treat an arrow inside a delimiter as a decision separator.
fn arrows(module: &str, body: &[Spanned]) -> Result<Vec<usize>, Diagnostic> {
    positions(module, body, |token| *token == Token::RArrow)
}

fn positions(
    module: &str,
    body: &[Spanned],
    select: impl Fn(&Token) -> bool,
) -> Result<Vec<usize>, Diagnostic> {
    use Token::*;
    let mut stack = Vec::new();
    let mut found = Vec::new();
    for (i, (at, token, _)) in body.iter().enumerate() {
        let open = match token {
            LeftParen => RightParen,
            LeftBrace => RightBrace,
            LeftSquare => RightSquare,
            LtLt => GtGt,
            RightParen | RightBrace | RightSquare | GtGt => {
                if stack.pop().as_ref() != Some(token) {
                    return Err(error(module, *at, "Unmatched closing delimiter."));
                }
                continue;
            }
            token if stack.is_empty() && select(token) => {
                found.push(i);
                continue;
            }
            _ => continue,
        };
        stack.push(open);
    }
    if !stack.is_empty() {
        return Err(error(
            module,
            body.last().unwrap().2,
            "Expected a closing delimiter.",
        ));
    }
    Ok(found)
}

fn grouped(out: &mut Vec<Spanned>, expression: &[Spanned]) {
    let start = expression[0].0;
    let end = expression[expression.len() - 1].2;
    out.push((start, Token::LeftParen, start));
    out.extend_from_slice(expression);
    out.push((end, Token::RightParen, end));
}

pub(crate) fn binding_line(line: &[Spanned], canonical: bool) -> bool {
    use Token::*;
    matches!(
        line,
        [(_, Let, _), (_, Name { .. }, _), (_, Equal, _), _, ..]
    ) || canonical
        && matches!(line, [(_, Let, _), (_, DiscardName{name}, _), (_, Equal, _), _, ..] if name == "_")
}

// A single layout match can span physical lines. Only its synthetic brace
// opens the exception. Other leading bindings still occupy one line.
fn binding_end(rest: &[Spanned]) -> usize {
    use Token::*;
    let mut depth = 0usize;
    for (i, (at, token, end)) in rest.iter().enumerate() {
        match token {
            NewLine if depth == 0 => return i,
            LeftBrace if depth > 0 || (at == end && matches!(rest.get(3), Some((_, Case, _)))) => {
                depth += 1
            }
            RightBrace if depth > 0 => depth -= 1,
            _ => {}
        }
    }
    rest.len()
}

// Keep the entire sequence inside one block expression. Group each value
// separately so a second statement cannot hide on the same line, and keep
// real newlines so the final group cannot become a call on the last value.
fn equation_body(
    module: &str,
    body: &[Spanned],
    out: &mut Vec<Spanned>,
    canonical: bool,
) -> Result<(), Diagnostic> {
    use Token::*;
    let Some(first) = body.iter().position(|t| t.1 != NewLine) else {
        return Err(error(module, body[0].0, "Expected an expression."));
    };
    let mut rest = &body[first..];
    if rest[0].1 != Let {
        return expression(module, body, out);
    }
    let start = rest[0].0;
    let end = body.last().unwrap().2;
    out.push((start, LeftBrace, start));
    let mut count = 0;
    while rest[0].1 == Let {
        if count == 8 {
            return Err(error(module, rest[0].0, "Use at most 8 leading bindings."));
        }
        let split = binding_end(rest);
        let (line, mut after) = rest.split_at(split);
        if !binding_line(line, canonical) || !arrows(module, &line[3..])?.is_empty() {
            return Err(error(
                module,
                line[0].0,
                "Write one 'let name = expression' per line.",
            ));
        }
        out.extend_from_slice(&line[..3]);
        grouped(out, &line[3..]);
        // A lone print after a named binding is the final result unless more
        // rows follow. In that case sequence it inside this block, without
        // charging another binding or opening the grammar to extra statements.
        if let [(at, NewLine, stop), generated @ ..] = after
            && at == stop
            && let Some(boundary) = generated.iter().position(|t| t.1 == NewLine)
            && boundary > 0
        {
            out.push(after[0].clone());
            grouped(out, &generated[..boundary]);
            after = &generated[boundary..];
        }
        let Some(next) = after.iter().position(|t| t.1 != NewLine) else {
            return Err(error(
                module,
                end,
                "Follow the bindings with an expression or decision rows.",
            ));
        };
        out.extend_from_slice(&after[..next]);
        rest = &after[next..];
        count += 1;
    }
    out.push((rest[0].0, LeftParen, rest[0].0));
    expression(module, rest, out)?;
    out.extend([(end, RightParen, end), (end, RightBrace, end)]);
    Ok(())
}

// A decision is one ordinary case per condition. Later conditions appear
// only in the preceding False branch, preserving short-circuit evaluation.
fn expression(module: &str, body: &[Spanned], out: &mut Vec<Spanned>) -> Result<(), Diagnostic> {
    use Token::*;
    let first = body.iter().find(|t| t.1 != NewLine);
    if arrows(module, body)?.is_empty() || matches!(first, Some((_, Fn, _))) {
        out.extend_from_slice(body);
        return Ok(());
    }
    let mut rows = body
        .split(|t| t.1 == NewLine)
        .filter(|line| !line.is_empty())
        .peekable();
    let mut guards: Vec<&[Spanned]> = Vec::new();
    while let Some(line) = rows.next() {
        let start = line[0].0;
        let positions = arrows(module, line)?;
        let &[split] = positions.as_slice() else {
            return Err(error(
                module,
                start,
                "Write one condition -> result per line.",
            ));
        };
        let guard = &line[..split];
        let result = &line[split + 1..];
        let arrow = line[split].0;
        if guard.is_empty() || result.is_empty() {
            return Err(error(
                module,
                arrow,
                "Supply an expression on both sides of '->'.",
            ));
        }
        let fallback = matches!(guard, [(_, DiscardName { name }, _)] if name == "_");
        if fallback && (guards.is_empty() || rows.peek().is_some()) {
            return Err(error(
                module,
                start,
                "Place one '_' fallback after all conditions.",
            ));
        }
        if !guards.is_empty() {
            out.push((
                start,
                UpName {
                    name: "False".into(),
                },
                start,
            ));
            if fallback {
                out.push(line[split].clone());
                grouped(out, result);
                let end = line.last().unwrap().2;
                out.extend(std::iter::repeat_n((end, RightBrace, end), guards.len()));
                return Ok(());
            }
            out.push((start, RArrow, start));
        }
        if guards.len() == 16 {
            return Err(error(module, start, "Use at most 16 decision conditions."));
        }
        let mut atom = guard;
        while let [(_, LeftParen, _), inner @ .., (_, RightParen, _)] = atom {
            atom = inner;
        }
        if matches!(atom, [(_, UpName { name }, _)] if name == "True" || name == "False") {
            return Err(error(
                module,
                start,
                "A literal Boolean is not a decision condition. Use '_' for the fallback.",
            ));
        }
        if guards
            .iter()
            .any(|prior| prior.iter().map(|t| &t.1).eq(guard.iter().map(|t| &t.1)))
        {
            return Err(error(module, start, "Repeated decision condition."));
        }
        guards.push(guard);
        out.push((start, Case, start));
        grouped(out, guard);
        out.push((arrow, LeftBrace, arrow));
        out.push((
            arrow,
            UpName {
                name: "True".into(),
            },
            arrow,
        ));
        out.push(line[split].clone());
        grouped(out, result);
    }
    Err(error(
        module,
        body.last().unwrap().2,
        "Finish the decision with '_ -> result'.",
    ))
}

// Keep legacy identifiers intact. An argument, pattern alias or string
// suffix can bind either name. If so, preserve it throughout the equation.
// Let targets and types are not expressions.
// Field and object keys have already become string literals at this point.
fn normalize_booleans<'a>(
    body: &'a [Spanned],
    mut bound: BTreeSet<&'static str>,
) -> std::borrow::Cow<'a, [Spanned]> {
    use Token::*;
    let mut result = std::borrow::Cow::Borrowed(body);
    if !body.iter().any(|t| boolean(&t.1).is_some()) {
        return result;
    }
    let code = || body.iter().enumerate().filter(|(_, t)| t.1 != NewLine);
    for ((_, a), (_, b)) in code().zip(code().skip(1)) {
        if matches!(a.1, As | Concatenate)
            && let Some(name) = boolean(&b.1)
        {
            bound.insert(name);
        }
    }
    let mut binding = false;
    let mut previous: Option<&Token> = None;
    let mut tokens = code().peekable();
    while let Some((i, (_, token, _))) = tokens.next() {
        match token {
            Let => binding = true,
            Equal => binding = false,
            _ => (),
        }
        if !binding
            && let Some(name) = boolean(token)
            && !bound.contains(name)
            && !matches!(previous, Some(Dot))
            && !matches!(tokens.peek(), Some((_, (_, Dot | Colon, _))))
            && !matches!(body.get(i + 1), Some((_, LeftParen, _)))
        {
            result.to_mut()[i].1 = UpName { name: name.into() };
        }
        previous = Some(token);
    }
    result
}

fn lower<'a>(
    module: &str,
    line: &'a [Spanned],
    policy: &Policy,
    mut bound: BTreeSet<&'static str>,
    out: &mut Vec<Spanned>,
    effects: &mut Effects,
    edition: u8,
) -> Result<Equation<'a>, Diagnostic> {
    use Token::*;
    let canonical = edition >= 4;
    let (start, Name { name }, name_end) = &line[0] else {
        return Err(error(
            module,
            line[0].0,
            "Start each equation with a function name.",
        ));
    };
    let (start, name_end) = (*start, *name_end);
    let Some(split) = line.iter().position(|t| t.1 == Equal) else {
        return Err(error(
            module,
            start,
            "Start the equation with a name and write '=' on the same line.",
        ));
    };
    let (equal, _, after) = line[split];
    let body = &line[split + 1..];
    let Some(&(_, _, end)) = body.last() else {
        return Err(error(
            module,
            after,
            "Write an expression after '=' or indent it on the next line.",
        ));
    };
    let bang = line[..split].iter().position(|t| t.1 == Bang);
    let header = &line[..bang.unwrap_or(split)];
    if policy.exports.contains(name.as_str()) {
        out.push((start, Pub, start));
    }
    out.extend([
        (start, Fn, start),
        line[0].clone(),
        (name_end, LeftParen, name_end),
    ]);
    let mut arity = 0;
    let mut i = 1;
    while i < header.len() {
        let at = header[i].0;
        if !matches!(header[i].1, Name { .. } | DiscardName { .. }) || at == header[i - 1].2 {
            return Err(error(
                module,
                at,
                "Separate equation parameters with spaces.",
            ));
        }
        if arity > 0 {
            out.push((at, Comma, at));
        }
        let next = parameter_end(module, header, i, edition)?;
        if let Some(name) = boolean(&header[i].1) {
            bound.insert(name);
        }
        if edition == 5 && next > i + 1 {
            // Fold only the annotation separator, retaining both source bytes.
            out.push(header[i].clone());
            out.push((header[i + 1].0, Colon, header[i + 2].2));
            out.extend_from_slice(&header[i + 3..next]);
        } else {
            out.extend_from_slice(&header[i..next]);
        }
        i = next;
        arity += 1;
    }
    let mut row = BTreeSet::new();
    if let Some(bang) = bang {
        i = bang + 1;
        loop {
            let at = line[i].0;
            if i >= split {
                return Err(error(module, at, "Expected an effect name."));
            }
            let effect = syntax::parse_effect(module, &line[..split], &mut i)?;
            if canonical && row.last().is_some_and(|prev| prev > &effect) {
                return Err(canonical::error(
                    module,
                    at,
                    "List effects in alphabetical order.",
                ));
            }
            if let Some(duplicate) = row.replace(effect) {
                return Err(error(module, at, format!("Duplicate effect {duplicate}.")));
            }
            if i == split {
                break;
            }
            if line[i].1 != Comma {
                return Err(error(module, line[i].0, "Separate effects with commas."));
            }
            i += 1;
        }
    }
    if effects.insert(format!("{module}.{name}"), row).is_some() {
        return Err(error(
            module,
            start,
            format!("Duplicate equation for {name}."),
        ));
    }
    out.extend([(equal, RightParen, equal), (equal, LeftBrace, after)]);
    equation_body(module, &normalize_booleans(body, bound), out, canonical)?;
    out.push((end, RightBrace, end));
    Ok(Equation {
        name,
        start,
        name_end,
        arity,
        equal,
        end,
    })
}

fn scan(module: &str, source: &str) -> Result<Vec<Spanned>, Diagnostic> {
    make_equation_tokenizer(source)
        .map(|token| {
            token.map_err(|e| {
                Diagnostic::at(
                    "P001",
                    module,
                    e.location.start,
                    format!("Invalid token in source ({:?})", e.error),
                )
            })
        })
        .collect()
}

/// The imports that the uses in one module selected.
fn import(out: &mut Vec<Spanned>, path: &str, (start, end): (u32, u32), alias: Option<&str>) {
    let name = |text: &str, end| (start, Token::Name { name: text.into() }, end);
    out.push((start, Token::Import, start));
    let mut segments = path.split('/').peekable();
    while let Some(segment) = segments.next() {
        let last = segments.peek().is_none();
        out.push(name(segment, if last { end } else { start }));
        if !last {
            out.push((start, Token::Slash, start));
        }
    }
    if let Some(alias) = alias {
        out.extend([(start, Token::As, start), name(alias, start)]);
    }
}

/// `names` holds the public names that Edition 5 writes without a module.
pub fn parse(
    module: &str,
    source: &str,
    policy: &Policy,
    inputs: Option<&crate::inputs::ModuleInputs>,
    edition: u8,
    names: &names::Index,
) -> Result<Option<(UntypedModule, Effects)>, Diagnostic> {
    let canonical = edition >= 4;
    let tokens = scan(module, source)?;
    if edition == 5 {
        names::no_imports(module, &tokens)?;
    }
    let data = ordinary(&tokens);
    if canonical {
        canonical::surface(module, source, &tokens, data, edition == 5)?;
    }
    if data {
        if inputs.is_some() {
            return Err(Diagnostic::project(
                "D002",
                format!("Input contracts in {module} require equation declarations."),
            ));
        }
        return Ok(None);
    }
    for (at, token, end) in &tokens {
        let slashes = match token {
            Token::CommentNormal => 2,
            Token::CommentDoc { .. } => 3,
            Token::CommentModule => 4,
            Token::String { .. } if source[*at as usize..*end as usize].contains(['\n', '\r']) => {
                return Err(error(
                    module,
                    *at,
                    "Keep strings on one physical line in equations.",
                ));
            }
            _ => continue,
        };
        return Err(error(
            module,
            at.saturating_sub(slashes),
            "Comments are forbidden in equation modules.",
        ));
    }
    let mut aliases = BTreeMap::new();
    let tokens = if edition == 5 {
        let lowered = names::lower(module, source, &tokens, names, policy, false)?;
        aliases = lowered.aliases;
        lowered.tokens
    } else {
        tokens
    };
    let tokens = crate::case_layout::lower(module, source, tokens)?;
    let tokens = if edition == 5 {
        printpipe::lower(module, source, tokens)?
    } else if canonical {
        chain::lower(module, source, tokens)?
    } else {
        tokens
    };
    let Lowered {
        tokens,
        error_sigil,
    } = lower_expressions(module, source, tokens, &policy.imports)?;
    let mut paths = imports(module, &tokens, policy)?;
    for (path, (_, at)) in &aliases {
        paths.entry(path).or_insert((*at, *at));
    }
    // An input type can be the sole reference to an approved module.
    if let Some(inputs) = inputs {
        for field in inputs.values().flatten() {
            paths.entry(&field.module).or_insert((0, 0));
        }
    }
    let mut out = Vec::new();
    let alias = |path: &str| aliases.get(path).map(|(alias, _)| alias.as_str());
    for (path, span) in &paths {
        import(&mut out, path, *span, alias(path));
    }
    let mut effects = Effects::new();
    let mut expected = Vec::new();
    let lines = declarations(source, &tokens);
    // A named function can also appear without parentheses in a pipeline.
    let functions: BTreeSet<_> = lines
        .iter()
        .filter_map(|line| boolean(&line[0].1))
        .collect();
    for line in lines {
        if let (start, Token::UpName { name }, name_end) = &line[0] {
            crate::variants::lower(module, line, &mut out, error_sigil, edition == 5)?;
            expected.push(Expected::Variant {
                name,
                span: src_span::SrcSpan::new(*start, *name_end),
                end: line.last().unwrap().2,
            });
        } else {
            expected.push(Expected::Function(lower(
                module,
                line,
                policy,
                functions.clone(),
                &mut out,
                &mut effects,
                edition,
            )?));
        }
    }
    let mut ast =
        backend::finish_parse(module, source, parse_aiv_tokens(out)).map_err(|mut d| {
            d.code = "P003".into();
            d
        })?;
    // A closing brace or another declaration on the right must never escape
    // the synthetic function, even if the resulting module would parse.
    let mut defs = ast.definitions.iter();
    for (path, &(start, end)) in &paths {
        let valid = defs.next().is_some_and(|d| {
            let Definition::Import(import) = &d.definition else {
                return false;
            };
            d.target.is_none()
                && import.module.as_str() == *path
                && import.location == src_span::SrcSpan::new(start, end)
                && import.as_name.is_some() == aliases.contains_key(*path)
                && import.unqualified_values.is_empty()
                && import.unqualified_types.is_empty()
        });
        if !valid {
            return Err(error(
                module,
                start,
                "Unexpected import in an equation module.",
            ));
        }
    }
    for item in expected {
        let eq = match item {
            Expected::Variant { name, span, end } => {
                let valid = defs.next().is_some_and(|d| {
                    let Definition::CustomType(t) = &d.definition else {
                        return false;
                    };
                    d.target.is_none()
                        && t.name == name
                        && t.name_location == span
                        && t.location == span
                        && t.end_position == end
                        && matches!(t.publicity, Publicity::Private)
                        && !t.opaque
                        && t.parameters.is_empty()
                        && !t.constructors.is_empty()
                        && t.external_erlang.is_none()
                        && t.external_javascript.is_none()
                });
                if !valid {
                    return Err(error(
                        module,
                        span.start,
                        "Expected exactly one private variant declaration.",
                    ));
                }
                continue;
            }
            Expected::Function(eq) => eq,
        };
        let bad = || {
            error(
                module,
                eq.equal,
                "Expected exactly one expression on the right of '='.",
            )
        };
        let Some(def) = defs.next() else {
            return Err(bad());
        };
        let Definition::Function(fun) = &def.definition else {
            return Err(bad());
        };
        let Some((span, name)) = &fun.name else {
            return Err(bad());
        };
        if def.target.is_some()
            || name != eq.name
            || *span != src_span::SrcSpan::new(eq.start, eq.name_end)
            || fun.location.start != eq.start
            || fun.body_start != Some(eq.equal)
            || fun.end_position != eq.end
            || fun.arguments.len() != eq.arity
            || fun.publicity.is_public() != policy.exports.contains(eq.name)
            || !matches!(fun.body.as_slice(), [Statement::Expression(_)])
        {
            return Err(bad());
        }
    }
    if let Some(extra) = defs.next() {
        return Err(error(
            module,
            extra.definition.location().start,
            "Unexpected extra declaration.",
        ));
    }
    if let Some(inputs) = inputs {
        if canonical {
            canonical::contract_parameters(module, &ast, inputs)?;
        }
        crate::inputs::bind(module, &mut ast, inputs)?;
    }
    Ok(Some((ast, effects)))
}
