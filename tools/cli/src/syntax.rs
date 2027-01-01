//! The effect names of a header.
use crate::{Diagnostic, KNOWN, resources};
use aiv_core::parse::{Token, lexer::Spanned};

/// Whether the language has an effect with this name.
pub(crate) fn effect(name: &str) -> bool {
    KNOWN.contains(&name) || name == "Http"
}

// Whitespace and comments have already been filtered out. Use the same
// canonical spelling for a scope in a contract and in the project policy.
pub(crate) fn parse_effect(
    module: &str,
    tokens: &[Spanned],
    i: &mut usize,
) -> Result<String, Diagnostic> {
    let err = |off, msg: String| Diagnostic::at("P002", module, off, msg);
    let offset = |index: usize| {
        tokens
            .get(index)
            .map_or_else(|| tokens.last().map_or(0, |t| t.2), |t| t.0)
    };
    let Some((pos, Token::UpName { name }, _)) = tokens.get(*i) else {
        return Err(err(offset(*i), "Expected an effect or '}'.".into()));
    };
    if !effect(name) {
        return Err(err(
            *pos,
            format!("Unknown effect {name}. Valid effects: {}", KNOWN.join(", ")),
        ));
    }
    *i += 1;
    if !matches!(tokens.get(*i), Some((_, Token::Less, _))) && name != "Http" {
        return Ok(name.to_string());
    }
    if !matches!(name.as_str(), "Read" | "Write" | "Http") {
        return Err(err(
            *pos,
            format!("{name} cannot have a resource. Only Read, Write and Http can."),
        ));
    }
    let scope = match tokens.get(*i + 1) {
        Some((_, Token::Name { name }, _)) if resources::valid_name(name.as_str()) => name,
        _ => {
            return Err(err(
                offset(*i + 1),
                format!("Expected a resource name such as {name}<chapters>."),
            ));
        }
    };
    if !matches!(tokens.get(*i + 2), Some((_, Token::Greater, _))) {
        return Err(err(
            offset(*i + 2),
            format!("Expected '>' after resource {scope}."),
        ));
    }
    *i += 3;
    Ok(format!("{name}<{scope}>"))
}
