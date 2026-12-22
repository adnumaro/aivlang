// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Equation sigils expand before import resolution and type checking.
//! Only the compiler generates the zero-width trace callee and site literal.
use crate::{Diagnostic, declarations};
use aiv_core::parse::{Token, lexer::Spanned};
use std::collections::BTreeSet;

fn error(module: &str, at: u32, message: impl Into<aiv_transition::show::Message>) -> Diagnostic {
    crate::diagnostic("P005", module, at, message)
}

pub(crate) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
    imports: &BTreeSet<String>,
) -> Result<(Vec<Spanned>, bool), Diagnostic> {
    use Token::*;
    if !tokens.iter().any(|t| t.1 == Tilde) {
        return Ok((tokens, false));
    }
    let mut owners = declarations(source, &tokens).into_iter().peekable();
    let mut owner = None;
    let mut error_sigil = false;
    let mut out = Vec::with_capacity(tokens.len());
    let mut iter = tokens.iter();
    while let Some(t) = iter.next() {
        let &(at, Tilde, after) = t else {
            out.push(t.clone());
            continue;
        };
        while let Some(line) = owners.next_if(|line| line[0].0 <= at) {
            owner = match &line[0].1 {
                Name { name } => Some(name),
                _ => None,
            };
        }
        let Some(function) = owner else {
            return Err(error(module, at, "Use a sigil in an equation body."));
        };
        let invalid = || {
            error(
                module,
                at,
                "Expected ~p, ~t or ~e followed immediately by its argument.",
            )
        };
        let Some((start, Name { name }, end)) = iter.next() else {
            return Err(invalid());
        };
        let replacement = match name.as_str() {
            "print" => Some("p"),
            "trace" => Some("t"),
            "error" => Some("e"),
            _ => None,
        };
        if let Some(short) = replacement {
            return Err(error(
                module,
                at,
                format!("Replace ~{name} with ~{short}. Keep the argument unchanged."),
            ));
        }
        let Some(arg) = iter.next() else {
            return Err(invalid());
        };
        if name == "e" && arg.1 == Colon {
            return Err(error(
                module,
                at,
                "Construct the payload inside ~e(...). Use ~e(Missing), ~e(domain.Missing) or ~e(domain.Invalid(\"name\")).",
            ));
        }
        if *start != after || *end != arg.0 || !matches!(arg.1, String { .. } | LeftParen) {
            return Err(invalid());
        }
        let symbol = |name: &str| (at, Name { name: name.into() }, at);
        match name.as_str() {
            "p" | "t" => {
                let (path, target) = if name == "p" {
                    ("aiv/console", "println")
                } else {
                    ("aiv/observe", "tap")
                };
                if !imports.contains(path) {
                    return Err(crate::diagnostic(
                        "A002",
                        module,
                        at,
                        format!("~{name} requires an approved {path} import."),
                    ));
                }
                out.extend([symbol(&path[4..]), (at, Dot, at), symbol(target)]);
            }
            "e" => {
                error_sigil = true;
                out.push((
                    at,
                    UpName {
                        name: "Error".into(),
                    },
                    *end,
                ));
            }
            _ => return Err(invalid()),
        }
        match &arg.1 {
            LeftParen => {
                out.push(arg.clone());
                if name == "t" {
                    let value = format!("{module}.{function}@{at}").into();
                    out.extend([(at, String { value }, at), (at, Comma, at)]);
                }
            }
            String { value } => {
                out.push((at, LeftParen, at));
                match name.as_str() {
                    // Reuse the checked f-string expansion and its original offsets.
                    "p" => out.push((*end - 1, Name { name: "f".into() }, *end)),
                    "e" => {
                        if !aiv_transition::valid_name(value) || value.contains('/') {
                            return Err(error(
                                module,
                                arg.0,
                                "Use a lowercase error code such as missing_id, or ~e(reason).",
                            ));
                        }
                    }
                    _ => {
                        return Err(error(
                            module,
                            at,
                            "Use ~t(expression). The compiler supplies the site.",
                        ));
                    }
                }
                out.push(arg.clone());
                out.push((arg.2, RightParen, arg.2));
            }
            _ => unreachable!(),
        }
    }
    Ok((out, error_sigil))
}
