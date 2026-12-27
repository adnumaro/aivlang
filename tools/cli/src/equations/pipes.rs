//! Chains occupy a complete expression row. A template can feed one.
//! Reuse the checked string expansion, retaining all source spans.
use super::{
    Diagnostic, Spanned, Token, canonical, canonical::error, chain, grouped, html, loops,
    names::arguments, positions, scan,
    words::{Change, respelled},
};
use crate::project::Held;
use aiv_core::{
    ast::{Statement, TypedExpr, TypedModule, TypedStatement},
    type_::TypedCallArg,
};
use src_span::SrcSpan;
use std::ops::Range;

pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
) -> Result<Vec<Spanned>, Diagnostic> {
    if !tokens.iter().any(|t| t.1 == Token::Pipe) {
        return Ok(tokens);
    }
    Held::all(|held| read(module, source, tokens, held))
}

fn read(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    held: &mut Held,
) -> Result<Vec<Spanned>, Diagnostic> {
    use Token::*;
    let mut out = Vec::with_capacity(tokens.len());
    let mut offset = 0;
    for line in tokens.split_inclusive(|t| t.1 == NewLine) {
        offset += line.len();
        let mut pipes = line.iter().enumerate().filter(|(_, t)| t.1 == Pipe);
        let Some((pipe, &(at, ..))) = pipes.next() else {
            out.extend_from_slice(line);
            continue;
        };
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
        while matches!(line.get(start), Some((at, LeftParen | LeftBrace, end)) if at == end) {
            start += 1;
        }
        // The compiler names the module of a print with zero-width tokens.
        let end = line
            .iter()
            .rposition(|(at, t, end)| *t != NewLine && at != end)
            .map_or(0, |i| i + 1);
        if pipe < start || pipe >= end {
            return Err(error(
                module,
                at,
                "Use a complete chain as a result expression.",
            ));
        }
        let mut header = &line[..start];
        let mut body = line[start..end].to_vec();
        let mut split = pipe - start;
        let mut templated = false;
        if let [(name_end, String { .. }, _), ..] = &line[(pipe + 2).min(end)..end]
            && matches!(&line[pipe + 1], (_, Name { name }, stop) if name == "f" && stop == name_end)
        {
            let mut value = Vec::new();
            template(
                module,
                source,
                &body[..split],
                &line[pipe + 2],
                at,
                &mut value,
            )?;
            let rest = &line[pipe + 3..end];
            if rest.is_empty() {
                out.extend_from_slice(header);
                out.extend(value);
                out.extend_from_slice(&line[end..]);
                continue;
            }
            templated = true;
            split = value.len();
            value.push((at, Pipe, at));
            value.extend_from_slice(rest);
            body = value;
        }
        // s = value |> print binds the text and prints it. When the last row of
        // an equation prints, the same text is its result.
        let binding = matches!(header, [(_, Let, _), (_, Name { .. }, _), (_, Equal, _)]);
        let lone = matches!(
            &body[split + 1..],
            [(at, Name { .. }, end), (_, Dot, _), (_, Name { .. }, _)] if at == end
        );
        let prints = matches!(
            &body[split + 1..],
            [.., (at, Name { .. }, end), (_, Dot, _), (_, Name { name }, _)]
                if at == end && name == "print"
        );
        if binding && prints {
            let next = tokens[offset..].iter().find(|t| t.1 != NewLine);
            if next.is_none_or(|t| source[..t.0 as usize].ends_with(['\n', '\r'])) {
                header = &[];
            }
        }
        out.extend_from_slice(header);
        let single = templated || binding && lone;
        held.pass(chain::expand(module, source, &body, split, &mut out, single))?;
        out.extend_from_slice(&line[end..]);
    }
    Ok(out)
}

// Runtime inputs stay expressions. Bind each one before interpolation so
// reordering, repeating and projecting slots never replays their producers.
fn template(
    module: &str,
    source: &str,
    values: &[Spanned],
    text: &Spanned,
    pipe: u32,
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let &(quote, _, end) = text;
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
    aiv_frontend::lower_template(module, source, quote, end, inputs.len(), out)?;
    out.push((end, RightBrace, end));
    Ok(())
}

// Only a resolved, explicit call with a seed is movable. Compiler-generated
// calls, variables and bare nullary producers stay in place.
fn stage<'a>(source: &str, expr: &'a TypedExpr) -> Option<Vec<&'a TypedCallArg>> {
    let TypedExpr::Call { fun, arguments, .. } = canonical::ungroup(expr) else {
        return None;
    };
    // The compiler supplies the place of a trace.
    let written = arguments.iter().filter(|a| !a.value.location().is_empty());
    let written: Vec<_> = written.collect();
    if written.is_empty() || fun.location().is_empty() {
        return None;
    }
    // A value that no stage can hold keeps a form as a call.
    let form = crate::effects::function_name(fun);
    let form = form.is_some_and(|name| crate::loops::form(&name).is_some());
    if form && !written[1..].iter().all(|arg| canonical::stage_argument(source, arg)) {
        return None;
    }
    // Several fields are written by name, so a pipe cannot supply them.
    let constructor = arguments.len() == 1 && crate::effects::is_constructor(fun);
    (constructor || crate::effects::function_name(fun).is_some()).then_some(written)
}

/// The nested call that a chain must replace. Data is built by nesting, so
/// constructors alone never need one.
fn nested<'a>(source: &str, arguments: &[&'a TypedCallArg]) -> Option<&'a TypedExpr> {
    let [first, rest @ ..] = arguments else {
        return None;
    };
    let simple = rest
        .iter()
        .all(|arg| canonical::stage_argument(source, arg));
    let first = html::alone::inside(&first.value);
    (simple && stage(source, first).is_some()).then_some(first)
}

fn steps(source: &str, expr: &TypedExpr) -> bool {
    let TypedExpr::Call { fun, .. } = canonical::ungroup(expr) else {
        return false;
    };
    let inner = stage(source, expr).and_then(|arguments| nested(source, &arguments));
    crate::effects::function_name(fun).is_some() || inner.is_some_and(|e| steps(source, e))
}

/// One call that covers all of these tokens and can move into a chain: its name and
/// its arguments.
fn movable(tokens: &[Spanned]) -> Option<(&[Spanned], Vec<Range<usize>>)> {
    use Token::*;
    let open = match tokens {
        [(_, Name { .. } | UpName { .. }, _), (_, LeftParen, _), ..] => 1,
        [
            (_, Name { .. }, _),
            (_, Dot, _),
            (_, Name { .. } | UpName { .. }, _),
            (_, LeftParen, _),
            ..,
        ] => 3,
        _ => return None,
    };
    let found = arguments(tokens, open)?;
    let named = |arg: &Range<usize>| {
        let field = matches!(tokens.get(arg.start + 1), Some((_, Colon, _)));
        field || tokens[arg.start].1 == DotDot
    };
    let whole = found.last()?.end + 1 == tokens.len();
    let several = matches!(tokens[open - 1].1, UpName { .. }) && found.len() > 1;
    (whole && !several && !found.iter().any(named)).then_some((&tokens[..open], found))
}

fn slice<'a>(source: &'a str, tokens: &[Spanned]) -> &'a str {
    let end = tokens.last().map_or(0, |t| t.2 as usize);
    &source[tokens.first().map_or(end, |t| t.0 as usize)..end]
}

/// The chain that starts with this call, ready for more stages.
pub(super) fn moved(source: &str) -> Option<String> {
    let mut tokens = scan("", source).ok()?;
    while let [(_, Token::LeftParen, _), .., (_, Token::RightParen, _)] = tokens.as_slice() {
        tokens = tokens[1..tokens.len() - 1].to_vec();
    }
    let source = slice(source, &tokens);
    chained(source).or_else(|| {
        let tokens = scan("", source).ok()?;
        if let Some((list, stage)) = loops::stage(&tokens, source) {
            return Some(format!("{} |> {stage}", slice(source, &tokens[list])));
        }
        let (name, found) = movable(&tokens)?;
        let inputs = &tokens[found[0].start..found.last()?.end];
        Some(format!(
            "{} |> {}",
            slice(source, inputs),
            slice(source, name)
        ))
    })
}

/// The chain that says the same as nested calls, if at least one is a step.
pub(super) fn chained(source: &str) -> Option<String> {
    fn walk(source: &str, tokens: &[Spanned]) -> Option<(String, Vec<String>, bool)> {
        if loops::is_form(tokens, 0) {
            let (list, stage) = loops::stage(tokens, source)?;
            let mut list = &tokens[list];
            while let [(_, Token::LeftParen, _), rest @ .., (_, Token::RightParen, _)] = list {
                list = rest;
            }
            let (inputs, mut stages, _) =
                walk(source, list).unwrap_or_else(|| (slice(source, list).to_owned(), vec![], true));
            stages.push(stage);
            return Some((inputs, stages, true));
        }
        let (name, found) = movable(tokens)?;
        let step = matches!(name[name.len() - 1].1, Token::Name { .. });
        let mut inner = &tokens[found[0].clone()];
        while let [
            (_, Token::LeftParen, _),
            rest @ ..,
            (_, Token::RightParen, _),
        ] = inner
        {
            inner = rest;
        }
        let last = found.last()?.end;
        let rest = match found.get(1) {
            Some(second) => &tokens[second.start..last],
            None => &[],
        };
        let name = slice(source, name).to_owned();
        // A form reads its act where it stands, so no stage gives it one.
        if name != "html.form"
            && (rest.is_empty() || chain::simple_arguments(rest, true))
            && let Some((inputs, mut stages, steps)) = walk(source, inner)
        {
            stages.push(match rest {
                [] => name,
                rest => format!("{name}({})", slice(source, rest)),
            });
            return Some((inputs, stages, step || steps));
        }
        let inputs = slice(source, &tokens[found[0].start..last]).to_owned();
        Some((inputs, vec![name], step))
    }
    let tokens = scan("", source).ok()?;
    let (inputs, stages, steps) = walk(source, &tokens)?;
    (steps && stages.len() > 1).then(|| format!("{inputs} |> {}", stages.join(" ")))
}

// Restrict canonicalization to complete results. A call inside an operator,
// a guard or a computed side argument cannot be moved into a row-level pipe.
fn result<'a>(
    source: &str,
    expr: &'a TypedExpr,
    found: &mut Vec<&'a TypedExpr>,
    whole: &mut Vec<&'a TypedExpr>,
) {
    match canonical::ungroup(expr) {
        TypedExpr::Block { statements, .. } => rows(source, statements.as_slice(), found, whole),
        TypedExpr::Case { clauses, .. } => {
            clauses.iter().for_each(|c| result(source, &c.then, found, whole));
        }
        top => {
            whole.push(top);
            if let Some(arguments) = stage(source, top)
                && nested(source, &arguments).is_some()
                && steps(source, top)
            {
                found.push(top);
            }
        }
    }
}

fn rows<'a>(
    source: &str,
    statements: &'a [TypedStatement],
    found: &mut Vec<&'a TypedExpr>,
    whole: &mut Vec<&'a TypedExpr>,
) {
    for statement in statements {
        match statement {
            Statement::Expression(e) => result(source, e, found, whole),
            Statement::Assignment(a) => result(source, &a.value, found, whole),
            _ => {}
        }
    }
}

/// `html.p([a, b])` as a whole row is `[a, b] |> html.p`, so that no row ends in a run of
/// closers. Every other call with one stage stays a call.
fn parted(source: &str, expr: &TypedExpr) -> Option<Change> {
    let text = |at: SrcSpan| source.get(at.start as usize..at.end as usize);
    let (fun, inputs) = match canonical::ungroup(expr) {
        TypedExpr::Call { fun, arguments, .. } if !crate::effects::is_constructor(fun) => {
            let written = arguments.iter().filter(|arg| !arg.value.location().is_empty());
            (&**fun, written.map(|arg| &arg.value).collect::<Vec<_>>())
        }
        TypedExpr::Pipeline {
            first_value,
            assignments,
            finally,
            ..
        } if assignments.is_empty() => match &**finally {
            TypedExpr::Call { fun, arguments, .. } if arguments.len() == 1 => {
                (&**fun, vec![&*first_value.value])
            }
            _ => return None,
        },
        _ => return None,
    };
    let (first, last) = (inputs.first()?.location(), inputs.last()?);
    let (name, list) = (text(fun.location())?, text(last.location())?);
    let tokens = scan("", list).ok()?;
    let several = || {
        let ends = positions("", &tokens[1..tokens.len() - 1], |t| *t == Token::Comma);
        ends.is_ok_and(|commas| !commas.is_empty())
    };
    let listed = matches!(tokens.as_slice(), [(_, Token::LeftSquare, _), _, .., (_, Token::RightSquare, _)] if several());
    if !listed || name.is_empty() {
        return None;
    }
    let inputs = text(SrcSpan::new(first.start, last.location().end))?;
    let chain = first.start < fun.location().start;
    let parts = html::is_list_of_parts(&last.type_());
    let to = match (chain, parts) {
        (false, true) => format!("{inputs} |> {name}"),
        (true, false) => format!("{name}({inputs})"),
        _ => return None,
    };
    let start = first.start.min(fun.location().start) as usize;
    let end = match chain {
        true => fun.location().end as usize,
        false => expr.location().end as usize,
    };
    Some((start..end, to))
}

pub(super) fn check_typed(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    let mut found = Vec::new();
    let mut whole = Vec::new();
    for fun in &ast.definitions.functions {
        rows(source, fun.body.as_slice(), &mut found, &mut whole);
    }
    if found.is_empty() {
        let changes = whole.into_iter().filter_map(|row| parted(source, row));
        let changes: Vec<_> = changes.collect();
        let Some(at) = changes.iter().map(|(range, _)| range.start).min() else {
            return Ok(());
        };
        let why = match changes.iter().all(|(_, to)| to.contains(" |> ")) {
            true => "A row that builds an element from several parts has them before |>.",
            false => "A row has |> for the parts of an element or for two calls and more. Any other call has its values in parentheses.",
        };
        return Err(respelled("P007", module, source, at, why, changes).known());
    }
    found.sort_by_key(|e| e.location().start);
    let Some(first) = found.first() else {
        return Ok(());
    };
    let at = first.location().start as usize;
    let changes = found.iter().filter_map(|call| {
        let span = call.location();
        let span = span.start as usize..span.end as usize;
        Some((span.clone(), chained(&source[span])?))
    });
    let why = "Two or more calls in a row are a chain.";
    Err(respelled("P007", module, source, at, why, changes.collect()).known())
}
