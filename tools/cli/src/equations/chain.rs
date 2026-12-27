//! One physical pipe introduces an entire equation chain. Zero-width pipes
//! are compiler output only. Ordinary call, effect and grant checks still run.
use super::{
    Diagnostic, Spanned, Token, canonical::error, grouped, loops, names::arguments, positions,
    words::respelled,
};

const FORM: &str = "Use one complete, single-line equation: result x y = x,y |> first second.";
const EXTRA: &str = "Attach fixed arguments to a later stage, as in x |> first next(2,limit). Use only numbers, strings, Booleans or variables.";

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
            [(_, Name { .. }, _)] => true,
            _ => false,
        }
    })
}

/// Whether the last input before the pipe is a list with more than one element.
fn several(body: &[Spanned], split: usize) -> bool {
    let mut depth = 0usize;
    let mut commas = false;
    for (i, (_, token, _)) in body[..split].iter().enumerate().rev() {
        match token {
            Token::RightParen | Token::RightSquare | Token::RightBrace => depth += 1,
            Token::LeftParen | Token::LeftSquare | Token::LeftBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let first = i == 0 || body[i - 1].1 == Token::Comma;
                    return commas && first && *token == Token::LeftSquare;
                }
            }
            Token::Comma if depth == 1 => commas = true,
            _ => {}
        }
        if depth == 0 {
            return false;
        }
    }
    false
}

/// `_` stands for the value that a stage receives, in the first place.
fn marks(argument: &[Spanned]) -> bool {
    matches!(argument, [(_, Token::DiscardName { name }, _)] if name == "_")
}

fn stage_name(token: &Token) -> bool {
    matches!(token, Token::Name { .. } | Token::UpName { .. })
}

// Strip whole-expression grouping only. A call followed by field access is
// an input expression, not a missing stage. Nullary producers have no seed.
pub(super) fn hidden_stage(input: &[Spanned]) -> Option<u32> {
    use Token::*;
    let start = input.iter().position(|t| t.1 != LeftParen)?;
    // A value that no stage can hold keeps the form in its parentheses.
    if loops::is_form(input, start) && !stage_form(&input[start..], 1)? {
        return None;
    }
    let args = match &input[start..] {
        [(_, Name { .. }, _), (_, Dot, _), (_, name, _), args @ ..] if stage_name(name) => args,
        [(_, name, _), args @ ..] if stage_name(name) => args,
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

/// Whether the values in the parentheses of a list form can stand in a chain, after the first
/// `lists`. The form refuses another number of values itself.
fn stage_form(tokens: &[Spanned], lists: usize) -> Option<bool> {
    let found = arguments(tokens, 1)?;
    let Some((function, values)) = found.split_last() else {
        return Some(true);
    };
    let mut values = values
        .iter()
        .skip(lists)
        .map(|value| &tokens[value.clone()]);
    let function = &tokens[function.clone()];
    let hole = matches!(function, [(_, Token::Todo, _)]);
    Some(values.all(|value| simple_arguments(value, false)) && (hole || loops::simple(function)))
}

/// `single` tells whether one stage is enough.
pub(super) fn expand(
    module: &str,
    source: &str,
    body: &[Spanned],
    split: usize,
    out: &mut Vec<Spanned>,
    single: bool,
) -> Result<(), Diagnostic> {
    use Token::*;
    let stage_help = "Separate the stages after |> with spaces, as in x |> first second(2) print.";
    let marker = body[split].0;
    let top = positions(module, body, |t| {
        matches!(t, Pipe | Comma | Colon | DiscardName { .. } | DotDot)
            || t.guard_precedence().is_some()
    })?;
    if !top.contains(&split) {
        // The parentheses hold the whole row, so they say nothing.
        let mut depth = 0i32;
        let close = body.iter().position(|t| {
            depth += i32::from(t.1 == LeftParen) - i32::from(t.1 == RightParen);
            depth == 0
        });
        let whole = body[0].1 == LeftParen && close == Some(body.len() - 1);
        let range = |t: &Spanned| (t.0 as usize..t.2 as usize, "".into());
        return Err(match whole && body[0].0 < body[0].2 {
            true => {
                let changes = vec![range(&body[0]), range(&body[body.len() - 1])];
                respelled("P007", module, source, marker as usize, FORM, changes).known()
            }
            false => error(module, marker, FORM),
        });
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
            // Everything before the pipe is its input.
            _ if body[i].1.guard_precedence().is_some() => (),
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
    // when several input expressions perform work. A form reads its act where it stands.
    if !super::forms::starts(body, split)
        && (!multiple || simple_arguments(&inputs[first_end + 1..], true))
        && let Some(at) = hidden_stage(&inputs[..first_end])
    {
        let text = |tokens: &[Spanned]| {
            let ends = tokens.first().zip(tokens.last());
            ends.map_or("", |(first, last)| {
                &source[first.0 as usize..last.2 as usize]
            })
        };
        let stages = &body[split + 1..];
        // The other inputs of `f(x),2 |> g h` stay with g.
        let named = match stages {
            [
                (_, Name { .. }, end),
                (dot, Dot, after),
                (at, Name { .. }, _),
                ..,
            ] if end == dot && after == at => Some(3),
            [(_, Name { name }, _), ..] => {
                (!crate::loops::FORMS.contains(&name.as_str())).then_some(1)
            }
            _ => None,
        };
        let named = named.filter(|n| !matches!(stages.get(*n), Some((_, LeftParen | Dot, _))));
        let stages = match (multiple, named) {
            (false, _) => Some(text(stages).to_owned()),
            (true, Some(n)) => {
                let more = text(&inputs[first_end + 1..]);
                let rest = format!("{}({more}) {}", text(&stages[..n]), text(&stages[n..]));
                Some(rest.trim_end().to_owned())
            }
            (true, None) => None,
        };
        let chain = super::pipes::moved(text(&inputs[..first_end]));
        if let Some((chain, stages)) = chain.zip(stages) {
            let whole = body[0].0 as usize..body.last().expect("a stage").2 as usize;
            let changes = vec![(whole, format!("{chain} {stages}"))];
            let why = "The first call is a stage too.";
            let refused = respelled("P007", module, source, at as usize, why, changes);
            return Err(refused.known());
        }
        return Err(error(
            module,
            at,
            "Move the first call into the chain, as in x |> first second(2) third.",
        ));
    }

    let mut rest = &body[split + 1..];
    let mut stages: Vec<&[Spanned]> = Vec::new();
    while !rest.is_empty() {
        if stages
            .last()
            .is_some_and(|s| s.last().unwrap().2 == rest[0].0)
        {
            return Err(error(module, rest[0].0, stage_help));
        }
        let mut n = match rest {
            [(_, Name { .. }, end), (dot, Dot, after), (at, name, _), ..]
                if end == dot && after == at && stage_name(name) =>
            {
                3
            }
            [(_, name, _), ..] if stage_name(name) => 1,
            _ => return Err(error(module, rest[0].0, stage_help)),
        };
        if n == 1
            && let (at, Name { name }, _) = &rest[0]
            && crate::loops::FORMS.contains(&name.as_str())
        {
            let own = loops::is_form(rest, 0) && !(stages.is_empty() && multiple);
            let stage = loops::stage_of(name);
            let Some(simple) = stage_form(rest, 0).filter(|_| own) else {
                let why = format!(
                    "{name} takes one list before |>, and its function stands in its parentheses, as in xs |> {stage} g."
                );
                return Err(Diagnostic::at("P007", module, *at, why));
            };
            if !simple {
                let why = format!(
                    "In a chain, the function of {name} takes only numbers, strings, Booleans, variables or #, as in xs |> {} g. Name any other value in a row above.",
                    stage.replace("f)", "f(2))")
                );
                return Err(Diagnostic::at("P007", module, *at, why));
            }
            let found = arguments(rest, 1).unwrap_or_default();
            n = found.last().map_or(3, |last| last.end + 1);
            stages.push(&rest[..n]);
            rest = &rest[n..];
            continue;
        }
        if let Some((at, LeftParen, _)) = rest.get(n) {
            // x |> f(y) reads as f(x,y), and that is what the author means.
            if stages.is_empty()
                && let Some(args) = super::names::arguments(rest, n)
                && let (Some(first), Some(last)) = (args.first(), args.last())
                && body[split].0 < body[split].2
            {
                let close = rest[last.end].2 as usize;
                // `f(_, y)` marks the place of the value, which is the first one here.
                let first = first.start + 2 * usize::from(marks(&rest[first.clone()]));
                let text = match first < last.end {
                    true => format!(
                        ", {}",
                        &source[rest[first].0 as usize..rest[last.end - 1].2 as usize]
                    ),
                    false => "".into(),
                };
                let input = inputs.last().expect("an input").2 as usize;
                let changes = vec![
                    (input..input, text),
                    (rest[n - 1].2 as usize..close, "".into()),
                ];
                let why = "The first stage takes all its inputs before the pipe.";
                let refused = respelled("P007", module, source, *at as usize, why, changes);
                return Err(refused.known());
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
            let marked = end > 0
                && marks(&args[..args[..end].iter().position(|t| t.1 == Comma).unwrap_or(end)]);
            let plain = &args[(2 * usize::from(marked)).min(end)..end];
            let spaced = *at != rest[n - 1].2;
            if (spaced || marked) && (plain.is_empty() || simple_arguments(plain, false)) {
                let from = rest[n - 1].2 as usize;
                let (to, open) = match plain.first() {
                    Some(first) => (first.0 as usize, "("),
                    None => (args[end].2 as usize, ""),
                };
                let changes = vec![(from..to, open.into())];
                let refused = respelled("P007", module, source, *at as usize, EXTRA, changes);
                return Err(refused.known());
            }
            if !simple_arguments(&args[..end], false) {
                return Err(error(module, *at, EXTRA));
            }
            n += end + 2;
        }
        stages.push(&rest[..n]);
        rest = &rest[n..];
    }
    if stages.is_empty() {
        return Err(error(
            module,
            marker,
            "Name the stages after |>, as in x |> first second.",
        ));
    }
    // Whether the list holds the parts of a page, only the types say. See `pipes::check_typed`.
    let listed = several(body, split) && !loops::is_form(stages[0], 0);
    if stages.len() < 2 && !single && !listed {
        let from = body[0].0 as usize;
        let to = body.last().expect("a stage").2 as usize;
        let inputs = &source[from..inputs.last().expect("an input").2 as usize];
        let word = &source[body[split + 1].0 as usize..to];
        let form = loops::called(source, stages[0], inputs);
        let changes = vec![(
            from..to,
            form.unwrap_or_else(|| format!("{word}({inputs})")),
        )];
        let why = "One stage is an ordinary call.";
        let refused = respelled("P007", module, source, marker as usize, why, changes);
        return Err(refused.known());
    }
    // Data is built by nesting. A chain holds at least one step.
    if stages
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
        let refused = respelled("P007", module, source, marker as usize, why, changes);
        return Err(refused.known());
    }

    // a,b |> f g(2) becomes f(a,b) |> g(2). The core inserts the previous value
    // before 2. Keep callee spans and the physical end of the row.
    let mut stages = stages.into_iter();
    if multiple {
        let first = stages.next().unwrap();
        let end = first.last().unwrap().2;
        out.extend_from_slice(first);
        out.push((end, LeftParen, end));
        out.extend_from_slice(inputs);
        out.push((end, RightParen, end));
    } else {
        grouped(out, inputs);
    }
    for stage in stages {
        let at = stage[0].0;
        out.push((at, Pipe, at));
        out.extend_from_slice(stage);
    }
    Ok(())
}
