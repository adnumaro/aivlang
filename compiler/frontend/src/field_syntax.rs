// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Expand edition 3 reads into ordinary calls to the authorized JSON module.
//! Keep the receiver, keys and fallback at their original source positions.
use crate::Diagnostic;
use aiv_core::parse::{Token, lexer::Spanned};

fn error(module: &str, at: u32, message: &'static str) -> Diagnostic {
    crate::diagnostic("P004", module, at, message)
}

pub(crate) fn call(out: &mut Vec<Spanned>, start: u32, function: &str) {
    use Token::*;
    for token in [
        Name {
            name: "json".into(),
        },
        Dot,
        Name {
            name: function.into(),
        },
        LeftParen,
    ] {
        out.push((start, token, start));
    }
}

// The fallback is a literal, never a second expression or another field.
fn fallback(module: &str, args: &[Spanned]) -> Result<(&'static str, usize), Diagnostic> {
    use Token::*;
    match args {
        [_, (_, Int { .. }, _), (_, RightParen, _), ..] => Ok(("integer", 3)),
        [
            _,
            (_, Minus, sign),
            (number, Int { .. }, _),
            (_, RightParen, _),
            ..,
        ] if sign == number => Ok(("integer", 4)),
        [_, (_, String { .. }, _), (_, RightParen, _), ..] => Ok(("text", 3)),
        [_, (_, token, _), (_, RightParen, _), ..] if crate::boolean(token).is_some() => {
            Ok(("bool", 3))
        }
        [_, (_, UpName { name }, _), (_, RightParen, _), ..]
            if name == "True" || name == "False" =>
        {
            Ok(("bool", 3))
        }
        _ => Err(error(
            module,
            args[0].0,
            "Use one literal Int, String or Bool fallback.",
        )),
    }
}

// Consume a complete path before emitting calls. Each key adds one get,
// and only the final key may unwrap its result using a typed fallback.
fn read(module: &str, path: &[Spanned], out: &mut Vec<Spanned>) -> Result<usize, Diagnostic> {
    use Token::*;
    let start = path[0].0;
    let mut keys = Vec::new();
    let mut i = 1;
    while let Some(&(at, At, after)) = path.get(i) {
        let Some((key, Name { name }, end)) = path.get(i + 1) else {
            return Err(error(module, at, "Expected a field name after '@'."));
        };
        if path[i - 1].2 != at || after != *key {
            return Err(error(
                module,
                at,
                "Write the field without spaces, as in req@id.",
            ));
        }
        if keys.len() == 16 {
            return Err(error(module, at, "Use at most 16 fields in one path."));
        }
        keys.push((at, *key, name, *end));
        i += 2;
    }
    let mut close = i;
    if let Some(&(open, LeftParen, _)) = path.get(i) {
        if open != path[i - 1].2 {
            return Err(error(
                module,
                open,
                "Place the fallback directly after the field name.",
            ));
        }
        let (function, count) = fallback(module, &path[i..])?;
        call(out, start, function);
        close += count;
    }
    if let Some((at, At | Dot | LeftParen | Equal | Colon, _)) = path.get(close) {
        return Err(error(
            module,
            *at,
            "Use a field path with at most one final fallback.",
        ));
    }
    for _ in &keys {
        call(out, start, "get");
    }
    out.push(path[0].clone());
    for (at, key, name, end) in keys {
        out.extend([
            (at, Comma, key),
            (
                key,
                String {
                    value: name.clone(),
                },
                end,
            ),
            (end, RightParen, end),
        ]);
    }
    if close > i {
        out.push((path[i].0, Comma, path[i].2));
        let (at, token, end) = &path[i + 1];
        if let Some(name) = crate::boolean(token) {
            out.push((*at, UpName { name: name.into() }, *end));
            out.push(path[close - 1].clone());
        } else {
            out.extend_from_slice(&path[i + 1..close]);
        }
    }
    Ok(close)
}

pub(crate) fn lower(module: &str, tokens: Vec<Spanned>) -> Result<Vec<Spanned>, Diagnostic> {
    use Token::*;
    if !tokens.iter().any(|t| t.1 == At) {
        return Ok(tokens);
    }
    let mut out: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut rest = tokens.as_slice();
    while let Some((token, after)) = rest.split_first() {
        if let (_, Name { name }, _) = token
            && matches!(after.first(), Some((_, At, _)))
        {
            let previous = out.iter().rev().find(|t| t.1 != NewLine);
            if !aiv_transition::valid_name(name) || matches!(previous, Some((_, Dot | Let, _))) {
                return Err(error(
                    module,
                    token.0,
                    "Start a field read with a local variable.",
                ));
            }
            rest = &rest[read(module, rest, &mut out)?..];
        } else {
            // Leave unrelated attributes for the equation module's blanket ban.
            if token.1 == At
                && out
                    .last()
                    .is_some_and(|t| t.2 == token.0 && !matches!(t.1, NewLine | Equal))
            {
                return Err(error(
                    module,
                    token.0,
                    "Start a field read with a local variable.",
                ));
            }
            out.push(token.clone());
            rest = after;
        }
    }
    Ok(out)
}
