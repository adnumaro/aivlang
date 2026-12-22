// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Expand compact Aiv expressions before import resolution and type checking.
//! All spans are byte offsets into the original equation source.

mod field_syntax;
mod object_syntax;
mod sigils;
mod string_syntax;

pub use string_syntax::{lower_template, template_input};

use aiv_core::parse::{Token, lexer::Spanned};
use aiv_transition::Diagnostic;
use std::collections::BTreeSet;

fn diagnostic(code: &str, module: &str, offset: u32, message: impl Into<aiv_transition::show::Message>) -> Diagnostic {
    Diagnostic {
        code: code.into(),
        module: module.into(),
        offset,
        message: message.into(),
    }
}

/// The variant checker needs to know whether a local Error would capture ~e.
#[derive(Debug)]
pub struct Lowered {
    pub tokens: Vec<Spanned>,
    pub error_sigil: bool,
}

/// Pass the original source and its equation tokens after layout and chain expansion.
/// The caller supplies approved imports and remains responsible for effect checking.
pub fn lower_expressions(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    imports: &BTreeSet<String>,
    decimals: bool,
) -> Result<Lowered, Diagnostic> {
    // Print sigils can introduce interpolation. Record the first JSON use
    // before expanding fields, but preserve syntax errors ahead of missing imports.
    let (tokens, error_sigil) = sigils::lower(module, source, tokens, imports)?;
    let tokens = string_syntax::lower(module, source, tokens, decimals)?;
    let compact = tokens
        .windows(2)
        .find(|pair| {
            matches!(
                (&pair[0].1, &pair[1].1),
                (Token::Hash, Token::LeftBrace) | (Token::Name { .. }, Token::At)
            )
        })
        .map(|pair| pair[0].0);
    let tokens = field_syntax::lower(module, tokens)?;
    if let Some((at, _, _)) = tokens.iter().find(|t| t.1 == Token::At) {
        return Err(diagnostic(
            "P003",
            module,
            *at,
            "Attributes are forbidden in equations.",
        ));
    }
    let tokens = object_syntax::lower(module, tokens)?;
    if let Some(at) = compact
        && !imports.contains("aiv/json")
    {
        return Err(diagnostic(
            "A002",
            module,
            at,
            "JSON syntax requires an approved aiv/json import.",
        ));
    }
    Ok(Lowered {
        tokens,
        error_sigil,
    })
}

/// Recognize a lowercase Boolean spelling. The caller checks local bindings.
pub fn boolean(token: &Token) -> Option<&'static str> {
    let Token::Name { name } = token else {
        return None;
    };
    match name.as_str() {
        "true" => Some("True"),
        "false" => Some("False"),
        _ => None,
    }
}

/// A continuation is deeper than its header. A closing delimiter may
/// align with the header. Keep the lexer newlines inside the expression so
/// grouped expressions retain the edition 2 call-versus-group distinction.
pub fn declarations<'a>(source: &str, tokens: &'a [Spanned]) -> Vec<&'a [Spanned]> {
    use Token::*;
    let mut groups = Vec::new();
    let mut first = 0;
    let mut end = 0;
    let mut indent = 0;
    for (i, (at, token, _)) in tokens.iter().enumerate() {
        if *token == NewLine {
            continue;
        }
        if i == 0 || tokens[i - 1].1 == NewLine {
            let prefix = &source[..*at as usize];
            let column = prefix
                .rsplit(['\n', '\r'])
                .next()
                .unwrap_or("")
                .trim_start_matches('\u{feff}')
                .len();
            let closer = matches!(token, RightBrace | RightParen | RightSquare | GtGt);
            if end == 0 || column < indent || column == indent && !closer {
                if end != 0 {
                    groups.push(&tokens[first..end]);
                }
                first = i;
                indent = column;
            }
        }
        end = i + 1;
    }
    if end != 0 {
        groups.push(&tokens[first..end]);
    }
    groups
}
