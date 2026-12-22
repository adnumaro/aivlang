// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Lower edition 3 object literals to ordinary typed calls. Retain the
//! original string spelling for code generation and compare decoded keys.
use crate::{Diagnostic, field_syntax::call};
use aiv_core::{
    parse::{Token, lexer::Spanned, parse_aiv_tokens},
    strings::convert_string_escape_chars,
};
use std::collections::BTreeSet;

const MAX_OBJECTS: usize = 16;
const MAX_DELIMITERS: usize = 64;

fn error(module: &str, at: u32, message: &'static str) -> Diagnostic {
    crate::diagnostic("P004", module, at, message)
}

fn starts_object(tokens: &[Spanned]) -> bool {
    matches!(tokens, [(_, Token::Hash, _), (_, Token::LeftBrace, _), ..])
}

struct Objects<'a> {
    module: &'a str,
    input: &'a [Spanned],
    i: usize,
    out: Vec<Spanned>,
}

impl Objects<'_> {
    fn error(&self, at: u32, message: &'static str) -> Diagnostic {
        error(self.module, at, message)
    }

    fn next_code(&mut self) -> Result<&Spanned, Diagnostic> {
        while matches!(self.input.get(self.i), Some((_, Token::NewLine, _))) {
            // Equation bindings and decision rows must each fit one physical
            // line, including breaks next to object keys and separators.
            self.out.push(self.input[self.i].clone());
            self.i += 1;
        }
        self.input.get(self.i).ok_or_else(|| {
            self.error(
                self.input[self.i - 1].2,
                "Expected '}' to close the object.",
            )
        })
    }

    fn object(&mut self, depth: usize, surrounding: usize) -> Result<(), Diagnostic> {
        use Token::*;
        let (at, _, hash_end) = self.input[self.i];
        let (brace, _, opened) = self.input[self.i + 1];
        if hash_end != brace {
            return Err(self.error(at, "Start an object with '#{' without a space."));
        }
        if depth == MAX_OBJECTS {
            return Err(self.error(at, "Use at most 16 nested objects."));
        }
        self.i += 2;
        call(&mut self.out, at, "obj");
        self.out.push((brace, LeftSquare, opened));
        let mut keys = BTreeSet::new();
        loop {
            let (start, key, end) = self.next_code()?.clone();
            let spelling = match key {
                RightBrace => {
                    self.out
                        .extend([(start, RightSquare, start), (start, RightParen, end)]);
                    self.i += 1;
                    return Ok(());
                }
                Name { name } => name,
                String { value } => value,
                _ => {
                    return Err(self.error(start, "Expected a name or quoted object key."));
                }
            };
            if !keys.insert(convert_string_escape_chars(&spelling)) {
                return Err(self.error(start, "Duplicate object key."));
            }
            self.i += 1;
            let (colon, token, after) = self.next_code()?.clone();
            if token != Colon {
                return Err(self.error(colon, "Expected ':' after the object key."));
            }
            self.i += 1;
            self.out.extend([
                (start, Hash, start),
                (start, LeftParen, start),
                (start, String { value: spelling }, end),
                (colon, Comma, after),
            ]);
            self.value(depth + 1, surrounding)?;
            let (at, token, end) = self.next_code()?.clone();
            self.out.push((at, RightParen, at));
            if token == Comma {
                self.out.push((at, Comma, end));
                self.i += 1;
            }
        }
    }

    // A case can have several subjects before the opening brace. Its commas
    // are not field separators. Let the core validate the subject list.
    fn field_boundary(&self) -> bool {
        use Token::*;
        let mut next = self.input[self.i + 1..]
            .iter()
            .map(|t| &t.1)
            .filter(|t| **t != NewLine);
        match next.next() {
            None | Some(RightBrace) => true,
            Some(Name { .. } | String { .. }) => matches!(next.next(), Some(Colon)),
            _ => false,
        }
    }

    // Only the object's own comma or '}' can end this expression. Balanced
    // delimiters keep the inserted group and tuple out of reach of source text.
    fn value(&mut self, depth: usize, surrounding: usize) -> Result<(), Diagnostic> {
        use Token::*;
        let start = self.next_code()?.0;
        let first = self.i;
        call(&mut self.out, start, "value");
        self.out.push((start, LeftParen, start));
        let mut stack = Vec::new();
        let mut has_case = false;
        while let Some((at, token, end)) = self.input.get(self.i) {
            if starts_object(&self.input[self.i..]) {
                self.object(depth, surrounding + stack.len())?;
                continue;
            }
            match token {
                Case if stack.is_empty() => has_case = true,
                Comma if stack.is_empty() && (!has_case || self.field_boundary()) => break,
                RightBrace if stack.is_empty() => break,
                Colon if stack.is_empty() => {
                    return Err(self.error(*at, "Separate fields with a comma."));
                }
                LeftParen => stack.push(RightParen),
                LeftBrace => stack.push(RightBrace),
                LeftSquare => stack.push(RightSquare),
                LtLt => stack.push(GtGt),
                RightParen | RightSquare | RightBrace | GtGt => {
                    if stack.pop().as_ref() != Some(token) {
                        return Err(self.error(*at, "Mismatched delimiter in an object value."));
                    }
                }
                At | Import | Pub | Const | Type => {
                    return Err(self.error(*at, "Expected one expression per object field."));
                }
                _ => (),
            }
            if surrounding + stack.len() > MAX_DELIMITERS {
                return Err(self.error(*at, "Too many nested delimiters in an object."));
            }
            self.out.push((*at, token.clone(), *end));
            self.i += 1;
        }
        if self.i == first {
            return Err(self.error(start, "Expected an object field value."));
        }
        let end = self.input[self.i - 1].2;
        self.out
            .extend([(end, RightParen, end), (end, RightParen, end)]);
        Ok(())
    }
}

// Use the core expression grammar once per outer literal. In particular,
// adjacent expressions must fail here, before equation diagnostics take over.
fn validate(module: &str, object: &[Spanned]) -> Result<(), Diagnostic> {
    use Token::*;
    let at = object[0].0;
    let end = object.last().unwrap().2;
    let mut probe = vec![
        (at, Fn, at),
        (
            at,
            Name {
                name: "object".into(),
            },
            at,
        ),
        (at, LeftParen, at),
        (at, RightParen, at),
        (at, LeftBrace, at),
    ];
    probe.extend_from_slice(object);
    probe.push((end, RightBrace, end));
    parse_aiv_tokens(probe).map_err(|e| {
        error(
            module,
            e.location.start,
            "Expected one expression per object field.",
        )
    })?;
    Ok(())
}

pub(crate) fn lower(module: &str, tokens: Vec<Spanned>) -> Result<Vec<Spanned>, Diagnostic> {
    if !tokens.windows(2).any(starts_object) {
        return Ok(tokens);
    }
    let mut parser = Objects {
        module,
        input: &tokens,
        i: 0,
        out: Vec::with_capacity(tokens.len()),
    };
    while parser.i < tokens.len() {
        if starts_object(&tokens[parser.i..]) {
            let start = parser.out.len();
            parser.object(0, 0)?;
            validate(module, &parser.out[start..])?;
        } else {
            parser.out.push(tokens[parser.i].clone());
            parser.i += 1;
        }
    }
    Ok(parser.out)
}
