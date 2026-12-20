// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! A restricted, typed expression parser with the core's guard precedence.
//! Terms consist only of checked field names and decimal integers. Emission
//! uses the selected operator spelling and explicit groups at every reduction.
use super::{Diagnostic, Expr, Line, Token};
pub(super) use Kind::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Boolean,
    Integer,
}

struct Term {
    kind: Kind,
    text: Expr,
    height: usize,
}

// Both source nesting and emitted group nesting need a bound. A flat chain
// of left-associative operators would otherwise create a deeply nested tree.
const MAX_DEPTH: usize = 32;

impl Line<'_> {
    pub(super) fn expression(&mut self, kind: Kind) -> Result<Expr, Diagnostic> {
        let start = self.tokens;
        let term = self.parse(0, 0)?;
        if term.kind != kind {
            let at = start.first().map_or(self.end, |s| s.0);
            let message = if kind == Integer {
                "Expected an integer expression."
            } else {
                "A stop condition must be Boolean. Compare the fields explicitly."
            };
            return Err(Diagnostic::at("R004", self.module, at, message));
        }
        Ok(term.text)
    }

    fn parse(&mut self, min: u8, depth: usize) -> Result<Term, Diagnostic> {
        if depth > MAX_DEPTH {
            return Err(self.error("R004", "Reduce expression nesting."));
        }
        let mut left = match self.peek() {
            Some(Token::Name { name }) => {
                if !self
                    .schema
                    .fields()
                    .chain(&self.schema.inputs)
                    .any(|s| s == name.as_str())
                {
                    return Err(self.error(
                        "R003",
                        format!(
                            "Unknown field {name}. Use a declared balance, metadata field or input."
                        ),
                    ));
                }
                let text = Expr::Field(name.to_string());
                self.tokens = &self.tokens[1..];
                Term {
                    kind: Integer,
                    text,
                    height: 0,
                }
            }
            Some(Token::Int { .. }) => Term {
                kind: Integer,
                text: Expr::Literal(self.number(false)?),
                height: 0,
            },
            Some(Token::LeftParen) => {
                self.tokens = &self.tokens[1..];
                let inner = self.parse(0, depth + 1)?;
                self.expect(Token::RightParen)?;
                inner
            }
            Some(Token::Minus) => {
                let at = self.tokens[0].0;
                self.tokens = &self.tokens[1..];
                let operand = self.parse(8, depth + 1)?;
                if operand.kind != Integer {
                    return Err(Diagnostic::at(
                        "R004",
                        self.module,
                        at,
                        "Negate an integer expression.",
                    ));
                }
                if operand.height >= MAX_DEPTH {
                    return Err(Diagnostic::at(
                        "R004",
                        self.module,
                        at,
                        "Reduce expression nesting.",
                    ));
                }
                Term {
                    kind: Integer,
                    text: Expr::Binary(
                        "-",
                        Box::new(Expr::Literal("0".to_owned())),
                        Box::new(operand.text),
                    ),
                    height: operand.height + 1,
                }
            }
            _ => {
                return Err(self.error(
                    "R004",
                    "Expected a field, decimal integer or parenthesized expression.",
                ));
            }
        };
        while let Some((at, op, _)) = self.tokens.first() {
            let Some(prec) = op.guard_precedence() else {
                break;
            };
            if prec < min {
                break;
            }
            let (symbol, inputs, output) = match op {
                Token::Plus => ("+", Integer, Integer),
                Token::Minus => ("-", Integer, Integer),
                Token::Star => ("*", Integer, Integer),
                Token::Percent => ("%", Integer, Integer),
                Token::Less => ("<", Integer, Boolean),
                Token::Greater => (">", Integer, Boolean),
                Token::LessEqual => ("<=", Integer, Boolean),
                Token::GreaterEqual => (">=", Integer, Boolean),
                Token::EqualEqual => ("==", left.kind, Boolean),
                Token::NotEqual => ("!=", left.kind, Boolean),
                Token::AmperAmper => ("&&", Boolean, Boolean),
                Token::VbarVbar => ("||", Boolean, Boolean),
                _ => return Err(self.error("R004", "Use +, -, *, %, comparisons, && or ||.")),
            };
            self.tokens = &self.tokens[1..];
            let right = self.parse(prec + 1, depth + 1)?;
            if left.kind != inputs || right.kind != inputs {
                return Err(Diagnostic::at(
                    "R004",
                    self.module,
                    *at,
                    format!("Incompatible operand types for {symbol}."),
                ));
            }
            if *op == Token::Percent && !matches!(&right.text, Expr::Literal(n) if n!="0") {
                return Err(Diagnostic::at(
                    "R005",
                    self.module,
                    *at,
                    "Use a positive decimal literal after %.",
                ));
            }
            let height = 1 + left.height.max(right.height);
            if height > MAX_DEPTH {
                return Err(Diagnostic::at(
                    "R004",
                    self.module,
                    *at,
                    "Reduce expression nesting.",
                ));
            }
            left = Term {
                kind: output,
                text: Expr::Binary(symbol, Box::new(left.text), Box::new(right.text)),
                height,
            };
        }
        Ok(left)
    }
}
