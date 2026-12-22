// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Shared interpolation scanner. Only explicitly opted-in Edition 5 pipes
//! can additionally reference numbered inputs and their tuple elements.
use crate::Diagnostic;
use aiv_core::parse::{
    Token,
    lexer::{Spanned, string_to_keyword},
};

pub(crate) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    decimals: bool,
) -> Result<Vec<Spanned>, Diagnostic> {
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        if let (_, Token::String { .. }, end) = &token
            && let Some(&(start, Token::Name { ref name }, quote)) = out.last()
            && name == "f"
            && quote == token.0
        {
            out.pop();
            interpolate(module, source, start, *end, None, decimals, &mut out)?;
        } else {
            out.push(token);
        }
    }
    Ok(out)
}

/// An underscore-prefixed source identifier is a discard, never a Name.
/// These bindings therefore cannot capture a user's variable or placeholder.
pub fn template_input(index: usize) -> Token {
    Token::Name {
        name: format!("_aiv_input_{index}").into(),
    }
}

/// The caller binds the inputs in order and supplies the original quote span.
pub fn lower_template(
    module: &str,
    source: &str,
    quote: u32,
    end: u32,
    inputs: usize,
    out: &mut Vec<Spanned>,
) -> Result<(), Diagnostic> {
    let mut used = vec![false; inputs];
    interpolate(module, source, quote - 1, end, Some(&mut used), true, out)?;
    if let Some(index) = used.iter().position(|used| !used) {
        return Err(crate::diagnostic(
            "P007",
            module,
            quote,
            format!(
                "Template input ${index} is unused. Reference every input or remove the extra expression."
            ),
        ));
    }
    Ok(())
}

fn slot(
    module: &str,
    source: &str,
    dollar: usize,
    close: usize,
    used: &mut [bool],
) -> Result<(Vec<Spanned>, usize), Diagnostic> {
    use Token::*;
    use aiv_core::ast::{TEMPLATE_DECIMAL, TEMPLATE_SLOT};
    let at = dollar as u32;
    let invalid = |message| crate::diagnostic("P004", module, at, message);
    let bytes = &source.as_bytes()[..close];
    let name_byte = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
    let mut cursor = dollar + 1;
    let mut path = Vec::new();
    let mut projections = 0;
    loop {
        let start = cursor;
        while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            cursor += 1;
        }
        let digits = &source[start..cursor];
        let Ok(index) = digits.parse::<u64>() else {
            return Err(invalid(
                "Use zero-based decimal indices that fit in 64 bits.",
            ));
        };
        if (digits.len() > 1 && digits.starts_with('0')) || bytes.get(cursor).is_some_and(name_byte)
        {
            return Err(invalid(
                "Use $0 or $1.1 with zero-based indices and no leading zeros.",
            ));
        }
        let Ok(position) = usize::try_from(index) else {
            return Err(invalid("Template index out of range for this target."));
        };
        if start == dollar + 1 {
            let Some(flag) = used.get_mut(position) else {
                return Err(invalid(
                    "Template input index out of range. Number the inputs from $0.",
                ));
            };
            *flag = true;
            path.push((at, template_input(position), cursor as u32));
        } else {
            projections += 1;
            if projections > 16 {
                return Err(invalid(
                    "Use at most 16 tuple projections in one template position.",
                ));
            }
            path.push(((start - 1) as u32, Dot, start as u32));
            path.push((
                start as u32,
                Int {
                    value: digits.into(),
                    int_value: index.into(),
                },
                cursor as u32,
            ));
        }
        if bytes.get(cursor) != Some(&b'.') {
            break;
        }
        if !bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit) {
            if bytes.get(cursor + 1).is_some_and(name_byte)
                || (matches!(bytes.get(cursor + 1), Some(b'-' | b'+'))
                    && bytes.get(cursor + 2).is_some_and(u8::is_ascii_digit))
                || (bytes.get(cursor + 1) == Some(&b'.')
                    && bytes.get(cursor + 2).is_some_and(name_byte))
            {
                return Err(invalid(
                    "Only tuple indices may follow a slot, as in $1.1. Escape a literal period as \\u{2e}.",
                ));
            }
            break;
        }
        cursor += 1;
    }
    // A colon before a letter introduces a format. Trailing punctuation
    // (including a colon before a space) remains part of the literal.
    let format = if bytes.get(cursor) == Some(&b':')
        && bytes.get(cursor + 1).is_some_and(u8::is_ascii_alphabetic)
    {
        if bytes.get(cursor + 1) != Some(&b'd') || bytes.get(cursor + 2).is_some_and(name_byte) {
            return Err(invalid(
                "Only :d is supported for Int. Escape a literal colon as \\u{3a}.",
            ));
        }
        cursor += 2;
        TEMPLATE_DECIMAL
    } else {
        TEMPLATE_SLOT
    };
    let mut value = vec![
        (
            at,
            Name {
                name: format.into(),
            },
            at,
        ),
        (at, LeftParen, at),
    ];
    value.extend(path);
    value.push((cursor as u32, RightParen, cursor as u32));
    Ok((value, cursor))
}

fn interpolate(
    module: &str,
    source: &str,
    start: u32,
    end: u32,
    mut slots: Option<&mut [bool]>,
    // Whether `$n:d` writes an Int. Before, the colon was text.
    decimals: bool,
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
        // Keep the first empty literal. Even f"$x" must constrain x to String.
        if begin != dollar || parts.is_empty() {
            parts.push(vec![literal(begin, dollar)]);
        }
        if let Some(used) = slots.as_deref_mut()
            && rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
        {
            let (value, after) = slot(module, source, dollar, close, used)?;
            parts.push(value);
            cursor = after;
            begin = after;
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
                if slots.is_some() {
                    "Use $name or $0 for a String, $name:d or $0:d for an Int and $$ for a dollar."
                } else if decimals {
                    "Use $name for a String, $name:d for an Int and $$ for a dollar."
                } else {
                    "Use $lower_name for a String variable or $$ for a literal dollar."
                },
            ));
        }
        cursor = first + length;
        let value = (
            first as u32,
            Token::Name { name: name.into() },
            cursor as u32,
        );
        // `$host:port` has text after its colon. Only `:d` alone is a format.
        let format = source[cursor..close].strip_prefix(":d");
        let ends = |rest: &str| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if decimals && format.is_some_and(ends) {
            cursor += 2;
            let at = dollar as u32;
            let decimal = Token::Name {
                name: aiv_core::ast::TEMPLATE_DECIMAL.into(),
            };
            let end = cursor as u32;
            parts.push(vec![
                (at, decimal, at),
                (at, Token::LeftParen, at),
                value,
                (end, Token::RightParen, end),
            ]);
        } else {
            parts.push(vec![value]);
        }
        begin = cursor;
    }
    if begin < close || parts.is_empty() {
        parts.push(vec![literal(begin, close)]);
    }
    // A block cannot be misread as a call on a preceding same-line statement.
    out.push((start, Token::LeftBrace, start + 2));
    concatenate(&parts, out);
    out.push((end - 1, Token::RightBrace, end));
    Ok(())
}

// Keep the expression tree shallow for a long series of adjacent placeholders.
fn concatenate(parts: &[Vec<Spanned>], out: &mut Vec<Spanned>) {
    if let [part] = parts {
        out.extend_from_slice(part);
        return;
    }
    let (left, right) = parts.split_at(parts.len() / 2);
    let start = left[0][0].0;
    let at = right[0][0].0;
    let end = parts[parts.len() - 1].last().unwrap().2;
    out.push((start, Token::LeftParen, start));
    concatenate(left, out);
    out.push((at, Token::Concatenate, at));
    concatenate(right, out);
    out.push((end, Token::RightParen, end));
}
