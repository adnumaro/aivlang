//! A bounded, read-only repair for an observed first-draft mistake.
//! Use parser evidence, never string matching on translated diagnostics.
use crate::{Diagnostic, EXT, project};
use gleam_core::parse::{Token, lexer::make_tokenizer};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

const MAX_GROUPS: usize = 16;

// Only pair the opening '(' diagnosed by the parser. Skip balanced argument
// lists and tuples. A nested group needs its own diagnostic on the next pass.
fn closing_offset(source: &str, start: usize) -> Option<usize> {
    let line = source.get(start..)?.lines().next()?.strip_prefix('(')?;
    let mut operand = true;
    let mut binary = false;
    let mut nested = 0usize;
    for token in make_tokenizer(line) {
        let (offset, t, _) = token.ok()?;
        if nested > 0 {
            match t {
                Token::LeftParen => nested += 1,
                Token::RightParen => nested -= 1,
                _ => {}
            }
            continue;
        }
        match (operand, t) {
            (true, Token::Name { .. } | Token::UpName { .. } | Token::Int { .. } | Token::Hash) => {
                operand = false;
            }
            (_, Token::LeftParen) => {
                nested = 1;
                operand = false;
            }
            (
                false,
                Token::Minus
                | Token::Plus
                | Token::Star
                | Token::Slash
                | Token::Percent
                | Token::Less
                | Token::LessEqual
                | Token::Greater
                | Token::GreaterEqual
                | Token::EqualEqual
                | Token::NotEqual
                | Token::AmperAmper
                | Token::VbarVbar,
            ) => {
                binary = true;
                operand = true;
            }
            (false, Token::RightParen) if binary => return Some(start + 1 + offset as usize),
            _ => return None,
        }
    }
    None
}

pub fn show(root: &Path, sources: &BTreeMap<String, String>) -> Result<(), Diagnostic> {
    let mut candidate = sources.clone();
    let mut edits = Vec::new();
    loop {
        // Checking adds compiler modules to the map. Only carry application edits forward.
        let error = match project::check(root, &mut candidate.clone()) {
            Ok(_) => {
                println!(
                    "{}",
                    json!({"ok":true, "offsets":"utf8_bytes", "edits":edits})
                );
                return Ok(());
            }
            Err(error) => error,
        };
        if !error.grouping || edits.len() >= 2 * MAX_GROUPS {
            return Err(error);
        }
        let Some(source) = candidate.get_mut(&error.module) else {
            return Err(error);
        };
        let open = error.offset as usize;
        let Some(close) = closing_offset(source, open) else {
            return Err(error);
        };
        let file = format!("src/{}.{EXT}", error.module);
        for (start, from, to) in [(open, "(", "{"), (close, ")", "}")] {
            source.replace_range(start..start + 1, to);
            edits.push(json!({"file":file, "start":start, "from":from, "to":to}));
        }
    }
}
