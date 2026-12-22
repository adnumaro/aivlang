//! Private edition 3 variants. Only the header and separators change.
//! The core checks type names, arities, constructor calls and exhaustiveness.
use crate::Diagnostic;
use aiv_core::parse::{Token, lexer::Spanned};

fn error(module: &str, at: u32, message: &str) -> Diagnostic {
    Diagnostic::at("P003", module, at, message)
}

// Parse a nonempty field list. Each field is a closed type such as Int,
// json.Value or List(String). Nested type arguments have the same grammar.
// Edition 5 also accepts a name before each type of the outer list.
fn fields(module: &str, line: &[Spanned], mut i: usize, named: bool) -> Result<usize, Diagnostic> {
    use Token::*;
    let mut depth = 1;
    let mut expect_type = true;
    while let Some((at, token, _)) = line.get(i) {
        i += 1;
        if *token == NewLine {
            continue;
        }
        if expect_type {
            match token {
                Name { .. }
                    if named && depth == 1 && matches!(line.get(i), Some((_, Colon, _))) =>
                {
                    i += 1;
                    continue;
                }
                UpName { .. } => (),
                Name { .. } if matches!(line[i..], [(_, Dot, _), (_, UpName { .. }, _), ..]) => {
                    i += 2;
                }
                _ => return Err(error(module, *at, "Expected a variant field type.")),
            }
            expect_type = false;
            if matches!(line.get(i), Some((_, LeftParen, _))) {
                depth += 1;
                i += 1;
                expect_type = true;
            }
        } else {
            match token {
                Comma => expect_type = true,
                RightParen => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(i);
                    }
                }
                _ => return Err(error(module, *at, "Expected ',' or ')' after a type.")),
            }
        }
    }
    Err(error(
        module,
        line[i - 1].2,
        "Expected ')' after variant fields.",
    ))
}

pub(crate) fn lower(
    module: &str,
    line: &[Spanned],
    out: &mut Vec<Spanned>,
    error_sigil: bool,
    named: bool,
) -> Result<(), Diagnostic> {
    use Token::*;
    let [(start, UpName { .. }, _), (eq, Equal, eq_end), ..] = line else {
        return Err(error(
            module,
            line.first().map_or(0, |t| t.0),
            "Expected Type = Constructor | Other(Type).",
        ));
    };
    out.push((*start, Type, *start));
    out.push(line[0].clone());
    out.push((*eq, LeftBrace, *eq_end));

    let mut i = 2;
    loop {
        // A continuation can start with a bar or directly with a constructor.
        let first = i == 2;
        let continued = matches!(line.get(i), Some((_, NewLine, _)));
        while matches!(line.get(i), Some((_, NewLine, _))) {
            i += 1;
        }
        if (!first || continued) && matches!(line.get(i), Some((_, Vbar, _))) {
            i += 1;
            while matches!(line.get(i), Some((_, NewLine, _))) {
                i += 1;
            }
        } else if !first && !continued {
            return Err(error(
                module,
                line[i].0,
                "Separate variant constructors with '|'.",
            ));
        }
        let Some((at, UpName { name }, _)) = line.get(i) else {
            return Err(error(
                module,
                line.get(i).map_or(line[i - 1].2, |t| t.0),
                "Expected a variant constructor.",
            ));
        };
        if named && matches!(name.as_str(), "Ok" | "Error") {
            return Err(error(
                module,
                *at,
                "A private Ok or Error would hide the outcome of a Result. Choose another name.",
            ));
        }
        if error_sigil && name == "Error" {
            return Err(error(
                module,
                *at,
                "A local Error constructor conflicts with ~e.",
            ));
        }
        if matches!(name.as_str(), "True" | "False") {
            return Err(error(module, *at, "Boolean constructors are reserved."));
        }
        let begin = i;
        i += 1;
        if matches!(line.get(i), Some((_, LeftParen, _))) {
            i = fields(module, line, i + 1, named)?;
        }
        out.extend_from_slice(&line[begin..i]);
        if i == line.len() {
            let end = line[i - 1].2;
            out.push((end, RightBrace, end));
            return Ok(());
        }
    }
}
