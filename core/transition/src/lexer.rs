// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Small, line-oriented lexer. Columns in diagnostics use byte offsets into the original file.
use super::Diagnostic;

pub(super) type Spanned = (u32, Token, u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token {
    Name { name: String },
    Int { value: String },
    If,
    Colon,
    LeftParen,
    RightParen,
    RArrow,
    Equal,
    VbarVbar,
    AmperAmper,
    EqualEqual,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Plus,
    Minus,
    Star,
    Percent,
    Slash,
}

impl Token {
    pub fn guard_precedence(&self) -> Option<u8> {
        use Token::*;
        Some(match self {
            VbarVbar => 1,
            AmperAmper => 2,
            EqualEqual | NotEqual => 3,
            Less | LessEqual | Greater | GreaterEqual => 4,
            Plus | Minus => 6,
            Star | Percent | Slash => 7,
            _ => return None,
        })
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use Token::*;
        match self {
            Name { name } => out.write_str(name),
            If => out.write_str("if"),
            RightParen => out.write_str(")"),
            Colon => out.write_str(":"),
            RArrow => out.write_str("->"),
            Equal => out.write_str("="),
            other => write!(out, "{other:?}"),
        }
    }
}

// Keep the portable vocabulary usable in both target languages.
pub(super) fn reserved(s: &str) -> bool {
    matches!(
        s,
        "as" | "assert"
            | "auto"
            | "case"
            | "const"
            | "delegate"
            | "derive"
            | "echo"
            | "else"
            | "fn"
            | "if"
            | "implement"
            | "import"
            | "let"
            | "macro"
            | "opaque"
            | "panic"
            | "pub"
            | "test"
            | "todo"
            | "type"
            | "use"
    )
}

pub(super) fn scan(module: &str, text: &str, offset: u32) -> Result<Vec<Spanned>, Diagnostic> {
    use Token::*;
    let src = text.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < src.len() {
        let start = i;
        let head = src[i];
        i += 1;
        let token = match (head, src.get(i).copied()) {
            (b' ' | b'\t', _) => continue,
            (b'a'..=b'z', _) => {
                while i < src.len()
                    && (src[i].is_ascii_lowercase() || src[i].is_ascii_digit() || src[i] == b'_')
                {
                    i += 1;
                }
                match &text[start..i] {
                    "if" => If,
                    w => Name { name: w.to_owned() },
                }
            }
            (b'0'..=b'9', _) => {
                while i < src.len() && src[i].is_ascii_digit() {
                    i += 1;
                }
                if src
                    .get(i)
                    .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
                {
                    return Err(Diagnostic::at(
                        "R005",
                        module,
                        offset + start as u32,
                        "Separate decimal literals from names.",
                    ));
                }
                Int {
                    value: text[start..i].to_owned(),
                }
            }
            (b'-', Some(b'>')) => {
                i += 1;
                RArrow
            }
            (b'&', Some(b'&')) => {
                i += 1;
                AmperAmper
            }
            (b'|', Some(b'|')) => {
                i += 1;
                VbarVbar
            }
            (b'=', Some(b'=')) => {
                i += 1;
                EqualEqual
            }
            (b'!', Some(b'=')) => {
                i += 1;
                NotEqual
            }
            (b'<', Some(b'=')) => {
                i += 1;
                LessEqual
            }
            (b'>', Some(b'=')) => {
                i += 1;
                GreaterEqual
            }
            (b'(', _) => LeftParen,
            (b')', _) => RightParen,
            (b':', _) => Colon,
            (b'=', _) => Equal,
            (b'-', _) => Minus,
            (b'+', _) => Plus,
            (b'*', _) => Star,
            (b'%', _) => Percent,
            (b'/', _) => Slash,
            (b'<', _) => Less,
            (b'>', _) => Greater,
            _ => {
                return Err(Diagnostic::at(
                    "R002",
                    module,
                    offset + start as u32,
                    "Invalid token. Write one transition clause per line.",
                ));
            }
        };
        tokens.push((offset + start as u32, token, offset + i as u32));
    }
    Ok(tokens)
}
