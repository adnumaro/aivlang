// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Edition 3 f-strings. Only variable names cross from text into expressions.
use crate::Diagnostic;
use aiv_core::parse::{
    Token,
    lexer::{Spanned, string_to_keyword},
};

pub(crate) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
) -> Result<Vec<Spanned>, Diagnostic> {
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        if let (_, Token::String { .. }, end) = &token
            && let Some(&(start, Token::Name { ref name }, quote)) = out.last()
            && name == "f"
            && quote == token.0
        {
            out.pop();
            interpolate(module, source, start, *end, &mut out)?;
        } else {
            out.push(token);
        }
    }
    Ok(out)
}

fn interpolate(
    module: &str,
    source: &str,
    start: u32,
    end: u32,
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    // The lexer already checked quoting and escapes. Split the raw bytes so that
    // Unicode escapes stay literal and each name retains its exact source span.
    let mut begin = start as usize + 2;
    let close = end as usize - 1;
    let literal = |a: usize, b: usize| {
        let value = source[a..b].replace("$$", "$").into();
        (a as u32, Token::String { value }, b as u32)
    };
    let mut parts = Vec::new();
    let mut cursor = begin;
    while let Some(offset) = source[cursor..close].find('$') {
        let dollar = cursor + offset;
        let first = dollar + 1;
        let rest = &source[first..close];
        if rest.starts_with('$') {
            cursor = first + 1;
            continue;
        }
        let length = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        let name = &rest[..length];
        if !aiv_transition::valid_name(name) || string_to_keyword(name).is_some() {
            return Err(crate::diagnostic(
                "P004",
                module,
                dollar as u32,
                "Use $lower_name for a String variable or $$ for a literal dollar.",
            ));
        }
        // Keep the first empty literal. Even f"$x" must constrain x to String.
        if begin != dollar || parts.is_empty() {
            parts.push(literal(begin, dollar));
        }
        cursor = first + length;
        parts.push((
            first as u32,
            Token::Name { name: name.into() },
            cursor as u32,
        ));
        begin = cursor;
    }
    if begin < close || parts.is_empty() {
        parts.push(literal(begin, close));
    }
    // A block cannot be misread as a call on a preceding same-line statement.
    out.push((start, Token::LeftBrace, start + 2));
    concatenate(&parts, out);
    out.push((end - 1, Token::RightBrace, end));
    Ok(())
}

// Keep the expression tree shallow for a long series of adjacent placeholders.
fn concatenate(parts: &[Spanned], out: &mut Vec<Spanned>) {
    if let [part] = parts {
        out.push(part.clone());
        return;
    }
    let (left, right) = parts.split_at(parts.len() / 2);
    let start = left[0].0;
    let at = right[0].0;
    let end = parts[parts.len() - 1].2;
    out.push((start, Token::LeftParen, start));
    concatenate(left, out);
    out.push((at, Token::Concatenate, at));
    concatenate(right, out);
    out.push((end, Token::RightParen, end));
}
