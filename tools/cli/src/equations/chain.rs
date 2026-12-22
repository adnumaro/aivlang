//! One physical pipe introduces an entire equation chain. Zero-width pipes
//! are compiler output only. Ordinary call, effect and grant checks still run.
use super::{
    Diagnostic, Spanned, Token, canonical::error, declarations, grouped, positions,
    words::respelled,
};

const FORM: &str = "Use one complete, single-line equation: result x y = x,y |> first second.";
const STAGES: &str =
    "Supply at least two named stages, then optionally ~p. Use calls for a single stage.";
const EXTRA: &str = "Attach fixed arguments to a later stage, as in x |> first next(2,limit). Use only numbers, strings, Booleans or variables.";

pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
) -> Result<Vec<Spanned>, Diagnostic> {
    use Token::*;
    if !tokens.iter().any(|t| t.1 == Pipe) {
        return Ok(tokens);
    }
    let mut out = Vec::with_capacity(tokens.len());
    let mut rest = tokens.as_slice();
    for line in declarations(source, &tokens) {
        let mut pipes = line.iter().enumerate().filter(|(_, t)| t.1 == Pipe);
        let Some((pipe, &(at, _, _))) = pipes.next() else {
            continue;
        };
        if let Some((_, second)) = pipes.next() {
            return Err(error(
                module,
                second.0,
                "Write |> only once. Separate stages with spaces.",
            ));
        }
        let Some(equal) = line[..pipe].iter().position(|t| t.1 == Equal) else {
            return Err(error(module, at, FORM));
        };
        if !matches!(line[0].1, Name { .. })
            || line
                .iter()
                .any(|t| matches!(t.1, NewLine | Case | RArrow | Let))
        {
            return Err(error(module, at, FORM));
        }
        let body = &line[equal + 1..];
        // Layout tokens can share offsets. Work with the actual declaration slice.
        let start = rest.iter().position(|t| std::ptr::eq(t, &body[0])).unwrap();
        out.extend_from_slice(&rest[..start]);
        expand(module, source, body, pipe - equal - 1, &mut out, None)?;
        rest = &rest[start + body.len()..];
    }
    out.extend_from_slice(rest);
    Ok(out)
}

// Test the surface spelling, excluding delimiters. The lexer includes the
// minus sign in a negative numeric literal. Empty items fail the same check.
pub(super) fn simple_arguments(args: &[Spanned], grouped: bool) -> bool {
    use Token::*;
    args.split(|t| t.1 == Comma).all(|mut arg| {
        // Grouping an existing literal cannot justify a competing chain.
        // On the actual stage, only the bare argument is legal.
        if grouped {
            while let [(_, LeftParen, _), inner @ .., (_, RightParen, _)] = arg {
                arg = inner;
            }
        }
        match arg {
            [(_, Int { .. } | Float { .. } | String { .. }, _)] => true,
            [(_, UpName { name }, _)] => matches!(name.as_str(), "True" | "False"),
            [(_, name @ Name { .. }, _)] => super::boolean(name).is_none(),
            _ => false,
        }
    })
}

fn stage_name(token: &Token, edition5: bool) -> bool {
    matches!(token, Token::Name { .. }) || edition5 && matches!(token, Token::UpName { .. })
}

// Strip whole-expression grouping only. A call followed by field access is
// an input expression, not a missing stage. Nullary producers have no seed.
pub(super) fn hidden_stage(input: &[Spanned], edition5: bool) -> Option<u32> {
    use Token::*;
    let start = input.iter().position(|t| t.1 != LeftParen)?;
    let args = match &input[start..] {
        [(_, Name { .. }, _), (_, Dot, _), (_, name, _), args @ ..]
            if stage_name(name, edition5) =>
        {
            args
        }
        [(_, name, _), args @ ..] if stage_name(name, edition5) => args,
        _ => return None,
    };
    let mut args = args.iter().skip_while(|t| t.1 == RightParen);
    if args.next()?.1 != LeftParen {
        return None;
    }
    let mut depth = 1;
    for (i, (_, token, _)) in args.by_ref().enumerate() {
        match token {
            // Named fields stay in their call.
            Colon if depth == 1 => return None,
            LeftParen => depth += 1,
            RightParen => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            return (i > 0 && args.all(|t| t.1 == RightParen)).then_some(input[start].0);
        }
    }
    None
}

/// `single` selects Edition 5 and tells whether one stage is enough.
pub(super) fn expand(
    module: &str,
    source: &str,
    body: &[Spanned],
    split: usize,
    out: &mut Vec<Spanned>,
    single: Option<bool>,
) -> Result<(), Diagnostic> {
    use Token::*;
    let edition5 = single.is_some();
    let stage_help = if edition5 {
        "Separate the stages after |> with spaces, as in x |> first second(2) print."
    } else {
        STAGES
    };
    let marker = body[split].0;
    let top = positions(module, body, |t| {
        matches!(t, Pipe | Comma | Colon | DiscardName { .. } | DotDot)
            || t.guard_precedence().is_some()
    })?;
    if !top.contains(&split) {
        return Err(error(module, marker, FORM));
    }
    let mut start = 0;
    let mut first_end = split;
    for i in top.into_iter().take_while(|&i| i < split) {
        match body[i].1 {
            Comma if i > start => {
                first_end = first_end.min(i);
                start = i + 1;
            }
            Minus if i == start => (),
            // In Edition 5 everything before the pipe is its input.
            _ if edition5 && body[i].1.guard_precedence().is_some() => (),
            _ => {
                return Err(error(
                    module,
                    body[i].0,
                    "Supply positional inputs. Group operators in parentheses.",
                ));
            }
        }
    }
    if start == split {
        return Err(error(module, marker, "Supply a value before |>."));
    }
    let inputs = &body[..split];
    let multiple = first_end < split;
    // A call can become the first stage only if the other inputs can be
    // represented verbatim as fixed arguments. Preserve evaluation order
    // when several input expressions perform work.
    if (!multiple || simple_arguments(&inputs[first_end + 1..], true))
        && let Some(at) = hidden_stage(&inputs[..first_end], edition5)
    {
        if edition5 && !multiple {
            let from = body[0].0 as usize;
            let to = body.last().expect("a stage").2 as usize;
            let input = &source[from..inputs.last().expect("an input").2 as usize];
            let stages = &source[body[split + 1].0 as usize..to];
            if let Some(chain) = super::pipes::moved(input) {
                let changes = vec![(from..to, format!("{chain} {stages}"))];
                let why = "The first call is a stage too.";
                return Err(respelled("P007", module, source, at as usize, why, changes));
            }
        }
        return Err(error(
            module,
            at,
            "Move the first call into the chain, as in x |> first second(2) third.",
        ));
    }

    let mut rest = &body[split + 1..];
    let mut stages: Vec<&[Spanned]> = Vec::new();
    let mut print = None;
    while !rest.is_empty() {
        if stages
            .last()
            .is_some_and(|s| s.last().unwrap().2 == rest[0].0)
        {
            return Err(error(module, rest[0].0, stage_help));
        }
        let mut n = match rest {
            [(_, Name { .. }, end), (dot, Dot, after), (at, name, _), ..]
                if end == dot && after == at && stage_name(name, edition5) =>
            {
                3
            }
            [(_, name, _), ..] if stage_name(name, edition5) => 1,
            [(_, Tilde, after), (at, Name { name }, _)]
                if !edition5 && at == after && name == "p" =>
            {
                print = Some(rest);
                break;
            }
            _ => return Err(error(module, rest[0].0, stage_help)),
        };
        if let Some((at, LeftParen, _)) = rest.get(n) {
            // x |> f(y) reads as f(x,y), and that is what the author means.
            if edition5
                && stages.is_empty()
                && let Some(args) = super::names::arguments(rest, n)
                && let (Some(first), Some(last)) = (args.first(), args.last())
                && body[split].0 < body[split].2
            {
                let close = rest[last.end].2 as usize;
                let text = &source[rest[first.start].0 as usize..rest[last.end - 1].2 as usize];
                let input = inputs.last().expect("an input").2 as usize;
                let changes = vec![
                    (input..input, format!(",{text}")),
                    (*at as usize..close, "".into()),
                ];
                let why = "The first stage takes all its inputs before the pipe.";
                return Err(respelled(
                    "P007",
                    module,
                    source,
                    *at as usize,
                    why,
                    changes,
                ));
            }
            if stages.is_empty() {
                return Err(error(
                    module,
                    *at,
                    "Put all inputs to the first stage before |>.",
                ));
            }
            // Delimiters were balanced by positions. A nested group will
            // fail the literal/variable check before its closing parenthesis.
            let args = &rest[n + 1..];
            let end = args.iter().position(|t| t.1 == RightParen).unwrap();
            if *at != rest[n - 1].2 || !simple_arguments(&args[..end], false) {
                return Err(error(module, *at, EXTRA));
            }
            n += end + 2;
        }
        stages.push(&rest[..n]);
        rest = &rest[n..];
    }
    if edition5 && stages.is_empty() {
        return Err(error(
            module,
            marker,
            "Name the stages after |>, as in x |> first second.",
        ));
    }
    if stages.len() < 2 && single != Some(true) {
        if !edition5 {
            return Err(error(module, marker, stage_help));
        }
        let from = body[0].0 as usize;
        let to = body.last().expect("a stage").2 as usize;
        let inputs = &source[from..inputs.last().expect("an input").2 as usize];
        let word = &source[body[split + 1].0 as usize..to];
        let changes = vec![(from..to, format!("{word}({inputs})"))];
        let why = "One stage is an ordinary call.";
        return Err(respelled(
            "P007",
            module,
            source,
            marker as usize,
            why,
            changes,
        ));
    }
    // Data is built by nesting. A chain holds at least one step.
    if edition5
        && stages
            .iter()
            .all(|s| matches!(s[s.len() - 1].1, UpName { .. }))
    {
        let from = body[0].0 as usize;
        let to = body.last().expect("a stage").2 as usize;
        let mut value = source[from..inputs.last().expect("an input").2 as usize].to_owned();
        for stage in &stages {
            let name = &source[stage[0].0 as usize..stage[stage.len() - 1].2 as usize];
            value = format!("{name}({value})");
        }
        let changes = vec![(from..to, value)];
        let why = "Constructors nest.";
        return Err(respelled(
            "P007",
            module,
            source,
            marker as usize,
            why,
            changes,
        ));
    }

    // a,b |> f g(2) ~p becomes ~p(f(a,b) |> g(2)). The core inserts the
    // previous value before 2. Keep callee spans and the physical RHS end.
    if let Some(sigil) = print {
        out.extend_from_slice(sigil);
        let end = sigil[1].2;
        out.push((end, LeftParen, end));
    }
    let mut stages = stages.into_iter();
    if multiple {
        let first = stages.next().unwrap();
        let end = first.last().unwrap().2;
        out.extend_from_slice(first);
        out.push((end, LeftParen, end));
        out.extend_from_slice(inputs);
        out.push((end, RightParen, end));
    } else if edition5 {
        grouped(out, inputs);
    } else {
        out.extend_from_slice(inputs);
    }
    for stage in stages {
        let at = stage[0].0;
        out.push((at, Pipe, at));
        out.extend_from_slice(stage);
    }
    if let Some(sigil) = print {
        let end = sigil[1].2;
        out.push((end, RightParen, end));
    }
    Ok(())
}
