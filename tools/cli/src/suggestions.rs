//! A bounded, read-only repair for an observed first-draft mistake.
//! Use parser evidence, never string matching on translated diagnostics.
use crate::{Diagnostic, EXT, MANIFEST, project};
use aiv_core::parse::{Token, lexer::make_tokenizer};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

pub const MAX_GROUPS: usize = 16;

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

/// One replacement in a module, or in the manifest when no module is named.
#[derive(Clone, Debug)]
pub struct Edit {
    pub module: Option<String>,
    pub start: usize,
    pub from: String,
    pub to: String,
}

impl Edit {
    pub fn file(&self) -> String {
        match &self.module {
            Some(name) => format!("src/{name}.{EXT}"),
            None => MANIFEST.into(),
        }
    }

    pub fn json(&self) -> Value {
        json!({"file":self.file(), "start":self.start, "from":self.from, "to":self.to})
    }

    pub fn apply(&self, text: &mut String) {
        text.replace_range(self.start..self.start + self.from.len(), &self.to);
    }
}

/// Pair the grouping the parser diagnosed, or nothing for any other error.
pub fn group(error: &Diagnostic, source: &str) -> Option<[Edit; 2]> {
    let open = error.offset as usize;
    let close = error.grouping.then(|| closing_offset(source, open))??;
    Some(
        [(open, "(", "{"), (close, ")", "}")].map(|(start, from, to)| Edit {
            module: Some(error.module.clone()),
            start,
            from: from.into(),
            to: to.into(),
        }),
    )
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
        if edits.len() >= 2 * MAX_GROUPS {
            return Err(error);
        }
        let Some(source) = candidate.get_mut(&error.module) else {
            return Err(error);
        };
        let Some(pair) = group(&error, source) else {
            return Err(error);
        };
        for edit in pair {
            edit.apply(source);
            edits.push(edit.json());
        }
    }
}
