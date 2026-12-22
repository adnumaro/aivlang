//! Edition 5 print prefixes and chains occupy a complete expression row.
//! Reuse the checked sigil and string expansions, retaining all source spans.
use super::{Diagnostic, Spanned, Token, canonical, canonical::error, chain, grouped, positions};
use aiv_core::{
    ast::{Statement, TypedExpr, TypedModule, TypedStatement},
    type_::{ModuleValueConstructor, TypedCallArg},
};

const PRINT: &str = "Use ~p value, ~p\"text\" or inputs |> function ~p. Escape a literal dollar in ~p\"...\" as $$.";
const CHAIN: &str = "Write a chain as inputs |> first second, with optional final ~p. Constructors count as stages.";

fn print_at(tokens: &[Spanned]) -> Option<usize> {
    tokens.windows(2).position(
        |pair| matches!(pair, [(_,Token::Tilde,_),(_,Token::Name{name},_)] if name == "p"),
    )
}

pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
) -> Result<Vec<Spanned>, Diagnostic> {
    use Token::*;
    if !tokens.iter().any(|t| matches!(t.1, Pipe | Tilde)) {
        return Ok(tokens);
    }
    let mut out = Vec::with_capacity(tokens.len());
    for line in tokens.split_inclusive(|t| t.1 == NewLine) {
        let print = print_at(line);
        let mut pipes = line.iter().enumerate().filter(|(_, t)| t.1 == Pipe);
        let pipe = pipes.next().map(|(i, _)| i);
        if print.is_none() && pipe.is_none() {
            out.extend_from_slice(line);
            continue;
        }
        if let Some((_, second)) = pipes.next() {
            return Err(error(
                module,
                second.0,
                "Write |> only once. Separate stages with spaces.",
            ));
        }

        // Layout wraps each case result in a zero-width pair and closes
        // nested cases before the next newline. Leave these wrappers intact.
        let mut start = line
            .iter()
            .rposition(|t| matches!(t.1, Equal | RArrow))
            .map_or(0, |i| i + 1);
        if matches!(line.get(start), Some((at, LeftParen, end)) if at == end) {
            start += 1;
        }
        let end = line
            .iter()
            .rposition(|(at, t, end)| *t != NewLine && at != end)
            .map_or(0, |i| i + 1);
        if let Some(i) = print
            .into_iter()
            .chain(pipe)
            .find(|&i| i < start || i >= end)
        {
            return Err(error(
                module,
                line[i].0,
                "Use a complete print or chain as a result expression.",
            ));
        }
        let body = &line[start..end];
        out.extend_from_slice(&line[..start]);
        if let Some(i) = pipe {
            let suffix = &line[i + 1..end];
            if matches!(suffix, [(_, Name { name }, _), (_, String { .. }, _), ..] if name == "f")
                || matches!(suffix, [(_, Tilde, _), (_, Name { name }, _), (_, String { .. }, _), ..] if name == "p")
            {
                template(
                    module,
                    source,
                    &line[..start],
                    &line[start..i],
                    &line[i..end],
                    &mut out,
                )?;
                out.extend_from_slice(&line[end..]);
                continue;
            }
            if let Some(p) = print {
                if p + 2 != end || p < i {
                    return Err(error(module, line[p].0, "Put ~p at the end of the chain."));
                }
                if p == i + 1 {
                    bind_then_print(
                        module,
                        &line[..start],
                        &line[start..i],
                        &line[i..end],
                        &mut out,
                    )?;
                    out.extend_from_slice(&line[end..]);
                    continue;
                }
            }
            chain::expand(module, body, i - start, &mut out, true)?;
        } else if let Some(p) = print {
            if p != start || line[p].2 != line[p + 1].0 {
                return Err(error(module, line[p].0, PRINT));
            }
            prefix(module, body, &mut out)?;
        }
        out.extend_from_slice(&line[end..]);
    }
    Ok(out)
}

// Runtime inputs stay expressions. Bind each one before interpolation so
// reordering, repeating and projecting slots never replays their producers.
fn template(
    module: &str,
    source: &str,
    header: &[Spanned],
    values: &[Spanned],
    suffix: &[Spanned],
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let pipe = suffix[0].0;
    let (print, quote, end) = match &suffix[1..] {
        [(_, Name { .. }, a), (q, String { .. }, end)] if a == q => (false, *q, *end),
        [(_, Tilde, a), (b, Name { .. }, c), (q, String { .. }, end)] if a == b && c == q => {
            (true, *q, *end)
        }
        _ => {
            return Err(error(
                module,
                pipe,
                "End the pipe with f\"...\" to build a String or ~p\"...\" to print it directly.",
            ));
        }
    };
    if print_at(values).is_some() {
        return Err(error(
            module,
            pipe,
            "Use a value as the input to a template.",
        ));
    }
    let cuts = positions(module, values, |t| *t == Comma)?;
    let mut inputs = Vec::new();
    let mut start = 0;
    for stop in cuts.into_iter().chain([values.len()]) {
        if stop == start {
            return Err(error(
                module,
                pipe,
                "Supply one expression per template input.",
            ));
        }
        inputs.push(&values[start..stop]);
        start = stop + 1;
    }
    // A named print binding stores its original value, exactly as with
    // let name = expression |> ~p. A pure template stores its result.
    let bound;
    if print && let [(_, Let, _), (_, Name { name }, _), (_, Equal, _)] = header {
        if inputs.len() != 1 {
            return Err(error(
                module,
                pipe,
                "A named print binding keeps one input. Bind a tuple or use a pure template.",
            ));
        }
        out.extend_from_slice(values);
        out.push((pipe, NewLine, pipe));
        // The group starts after the synthetic newline, or the expression
        // parser would read a call on the preceding binding.
        let at = suffix[1].0;
        bound = [(at, Name { name: name.clone() }, at)];
        inputs[0] = &bound;
    }
    let at = inputs[0][0].0;
    out.push((at, LeftBrace, at));
    for (index, input) in inputs.iter().enumerate() {
        let at = input[0].0;
        out.extend([
            (at, Let, at),
            (at, aiv_frontend::template_input(index), at),
            (at, Equal, at),
        ]);
        grouped(out, input);
    }
    if print {
        out.extend_from_slice(&suffix[1..3]);
        out.push((quote, LeftParen, quote));
    }
    aiv_frontend::lower_template(module, source, quote, end, inputs.len(), out)?;
    if print {
        out.push((end, RightParen, end));
    }
    out.push((end, RightBrace, end));
    Ok(())
}

// Only a named binding can feed a lone print. Separate the statements before
// ordinary sigil expansion so that the producer is evaluated once and the
// generated read resolves to the local, including when it shadows a function.
fn bind_then_print(
    module: &str,
    header: &[Spanned],
    value: &[Spanned],
    suffix: &[Spanned],
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let [(_, Let, _), (_, Name { name }, _), (_, Equal, _)] = header else {
        return Err(error(module, suffix[0].0, PRINT));
    };
    let [
        (pipe, Pipe, _),
        (at, Tilde, after),
        (letter, Name { .. }, end),
    ] = suffix
    else {
        return Err(error(module, suffix[0].0, PRINT));
    };
    if after != letter || value.is_empty() || !positions(module, value, |t| *t == Comma)?.is_empty()
    {
        return Err(error(
            module,
            *pipe,
            "Bind one expression before printing with let name = value |> ~p.",
        ));
    }
    out.extend_from_slice(value);
    // The zero-width newline marks this compiler-generated expression. Keep
    // its original sigil span for error reporting and the declaration end.
    out.push((*pipe, NewLine, *pipe));
    out.extend_from_slice(&suffix[1..]);
    out.extend([
        (*end, LeftParen, *end),
        (*at, Name { name: name.clone() }, *end),
        (*end, RightParen, *end),
    ]);
    Ok(())
}

fn prefix(module: &str, body: &[Spanned], out: &mut Vec<Spanned>) -> Result<(), Diagnostic> {
    use Token::*;
    let at = body[0].0;
    let quote = body[1].2;
    let value = &body[2..];
    let literal = matches!(value.first(), Some((_, String { .. }, _)));
    if value.is_empty()
        || literal != (value[0].0 == quote)
        || value[0].1 == LeftParen
        || matches!(value, [(_,Name{name},end),(start,String{..},_),..] if name == "f" && end == start)
        || print_at(value).is_some()
        || !positions(module, value, |t| *t == Comma)?.is_empty()
    {
        return Err(error(module, at, PRINT));
    }
    if let Some(call) = chain::hidden_stage(value, true) {
        return Err(error(
            module,
            call,
            "Print a call using inputs |> function ~p.",
        ));
    }

    // Only the leading attached literal is interpolated. The closing
    // delimiter belongs after all operators, including concatenation.
    let end = value.last().unwrap().2;
    out.extend_from_slice(&body[..2]);
    out.push((quote, LeftParen, quote));
    if literal {
        out.push((quote - 1, Name { name: "f".into() }, quote));
    }
    out.extend_from_slice(value);
    out.push((end, RightParen, end));
    Ok(())
}

// Only a resolved, explicit call with a seed is movable. Compiler-generated
// calls, error sigils, variables and bare nullary producers stay in place.
fn stage<'a>(source: &str, expr: &'a TypedExpr) -> Option<&'a [TypedCallArg]> {
    let TypedExpr::Call { fun, arguments, .. } = canonical::ungroup(expr) else {
        return None;
    };
    let span = fun.location();
    if arguments.is_empty()
        || span.is_empty()
        || source.as_bytes().get(span.start as usize) == Some(&b'~')
    {
        return None;
    }
    let constructor = match fun.as_ref() {
        TypedExpr::Var { constructor, .. } => constructor.variant.is_record(),
        TypedExpr::ModuleSelect {
            constructor: ModuleValueConstructor::Record { .. },
            ..
        } => true,
        _ => false,
    };
    (constructor || crate::effects::function_name(fun).is_some()).then_some(arguments)
}

// Restrict canonicalization to complete results. A call inside an operator,
// a guard or a computed side argument cannot be moved into a row-level pipe.
fn result(source: &str, expr: &TypedExpr) -> Option<(u32, String)> {
    match canonical::ungroup(expr) {
        TypedExpr::Block { statements, .. } => rows(source, statements.as_slice()),
        TypedExpr::Case { clauses, .. } => clauses.iter().find_map(|c| result(source, &c.then)),
        // Check the raw spelling only after interpolation and type checking.
        // This leaves unknown names, non-Strings and escaped dollars alone.
        TypedExpr::Call { fun, location, .. } if fun.location().is_empty() => {
            let text = source.get(location.start as usize..location.end as usize)?;
            if text == "~p\"$0\"" {
                return Some((
                    location.start,
                    "Print one String with ~p value, or use let name = value |> ~p to keep it."
                        .to_owned(),
                ));
            }
            let name = text.strip_prefix("~p\"$")?.strip_suffix('"')?;
            if aiv_transition::valid_name(name)
                && !name.contains('/')
                && crate::effects::function_name(fun).as_deref() == Some("aiv/console.println")
            {
                Some((
                    location.start,
                    format!("Print a single String directly with ~p {name}."),
                ))
            } else {
                None
            }
        }
        top => match stage(source, top) {
            Some([first, rest @ ..])
                if stage(source, &first.value).is_some()
                    && rest
                        .iter()
                        .all(|arg| canonical::stage_argument(source, arg)) =>
            {
                Some((top.location().start, CHAIN.to_owned()))
            }
            _ => None,
        },
    }
}

fn rows(source: &str, statements: &[TypedStatement]) -> Option<(u32, String)> {
    statements.iter().find_map(|s| match s {
        Statement::Expression(e) => result(source, e),
        Statement::Assignment(a) => result(source, &a.value),
        _ => None,
    })
}

pub(super) fn check_typed(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    for fun in &ast.definitions.functions {
        if let Some((at, message)) = rows(source, fun.body.as_slice()) {
            return Err(error(module, at, &message));
        }
    }
    Ok(())
}
