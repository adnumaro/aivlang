//! Syntax extensions for the static profile. Gleam's lexer recognizes
//! comments and strings. Preserving byte offsets when lowering to Gleam
//! keeps diagnostic positions accurate across multiline contracts.
use crate::{Diagnostic, Effects, KNOWN};
use gleam_core::parse::{
    Token,
    lexer::{Spanned, make_tokenizer},
};
use std::collections::{BTreeMap, BTreeSet};

fn mask(text: &mut [u8]) {
    for ch in text {
        if !matches!(*ch, b'\n' | b'\r') {
            *ch = b' ';
        }
    }
}

pub fn lower(module: &str, source: &str) -> Result<(String, Effects), Diagnostic> {
    use Token::*;
    let err = |off, msg: std::string::String| Diagnostic::at("P002", module, off, msg);
    let mut tokens = Vec::<Spanned>::new();
    for token in make_tokenizer(source) {
        let (start, t, end) = token.map_err(|e| {
            Diagnostic::at(
                "P001",
                module,
                e.location.start,
                format!("Invalid token in source ({:?})", e.error),
            )
        })?;
        match t {
            CommentNormal | CommentModule | CommentDoc { .. } | NewLine => continue,
            At => {
                return Err(Diagnostic::at(
                    "A003",
                    module,
                    start,
                    "Only the core may use Gleam attributes, including @external.",
                ));
            }
            _ => tokens.push((start, t, end)),
        }
    }

    let mut output = source.as_bytes().to_vec();
    let mut effects = BTreeMap::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let (start, t, end) = &tokens[i];
        i += 1;
        match t {
            LeftBrace => {
                depth += 1;
                continue;
            }
            RightBrace => {
                depth = depth.saturating_sub(1);
                continue;
            }
            _ if depth != 0 => continue,
            _ => {}
        }
        let kind = match t {
            Fn => "fn",
            Name { name } if matches!(name.as_str(), "pure" | "query" | "command") => name.as_str(),
            _ => continue,
        };
        let Some((_, Name { name }, _)) = tokens.get(i) else {
            continue;
        };
        if !matches!(tokens.get(i + 1), Some((_, LeftParen, _))) {
            continue;
        }
        if kind != "fn" {
            let keyword = &mut output[*start as usize..*end as usize];
            mask(keyword);
            keyword[..2].copy_from_slice(b"fn");
        }

        // The first brace opens the contract or, without '!', the function body.
        while i < tokens.len() && !matches!(tokens[i].1, LeftBrace | Bang) {
            i += 1;
        }
        let mut row = BTreeSet::new();
        if let Some((bang, Bang, _)) = tokens.get(i) {
            i += 1;
            if !matches!(tokens.get(i), Some((_, LeftBrace, _))) {
                return Err(err(*bang, "Expected ! {Effect, ...}.".into()));
            }
            i += 1;
            loop {
                match tokens.get(i) {
                    Some((_, RightBrace, _)) => break,
                    Some((pos, UpName { name: effect }, _)) => {
                        if !KNOWN.contains(&effect.as_str()) {
                            return Err(err(
                                *pos,
                                format!(
                                    "Unknown effect {effect}. Valid effects: {}",
                                    KNOWN.join(", ")
                                ),
                            ));
                        }
                        if !row.insert(effect.to_string()) {
                            return Err(err(*pos, format!("Duplicate effect {effect}.")));
                        }
                        i += 1;
                    }
                    other => {
                        return Err(err(
                            other.map(|v| v.0).unwrap_or(*bang),
                            "Expected an effect or '}'.".into(),
                        ));
                    }
                }
                match tokens.get(i) {
                    Some((_, Comma, _)) => i += 1,
                    Some((_, RightBrace, _)) => break,
                    other => {
                        return Err(err(
                            other.map(|v| v.0).unwrap_or(*bang),
                            "Expected ',' or '}'.".into(),
                        ));
                    }
                }
            }
            mask(&mut output[*bang as usize..tokens[i].2 as usize]);
            i += 1;
            if !matches!(tokens.get(i), Some((_, LeftBrace, _))) {
                return Err(err(
                    *bang,
                    "Missing function body after the effect contract.".into(),
                ));
            }
        } else {
            match kind {
                "pure" => {}
                "query" => {
                    row.insert("Read".into());
                }
                "command" => {
                    return Err(err(
                        *start,
                        "A command must declare its effects with ! {…}.".into(),
                    ));
                }
                _ => continue,
            }
        }
        if (kind == "pure" && !row.is_empty())
            || (kind == "query" && row.iter().any(|e| e != "Read"))
        {
            return Err(Diagnostic::at(
                "E205",
                module,
                *start,
                format!("{kind} does not allow these effects."),
            ));
        }
        if effects.insert(format!("{module}.{name}"), row).is_some() {
            return Err(err(*start, format!("Duplicate contract for {name}.")));
        }
    }
    Ok((
        std::string::String::from_utf8(output).expect("replacement preserves whole UTF-8 tokens"),
        effects,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_coordinates_and_strings() {
        let src = "// warning ⚠ ! {Bad}\npub command run() -> String ! {\n Print, Read,\n} { \"! {Bogus} @external\" }";
        let (lowered, rows) = lower("a", src).unwrap();
        assert_eq!(lowered.len(), src.len());
        assert_eq!(lowered.find("\"!"), src.find("\"!"));
        assert_eq!(lowered.lines().count(), src.lines().count());
        assert_eq!(
            rows["a.run"],
            BTreeSet::from(["Read".into(), "Print".into()])
        );
        assert!(lowered.contains("pub fn"));
    }

    #[test]
    fn negation_and_function_types_are_not_contracts() {
        let src = "pub pure flip(b: Bool) { !b }\nfn call(f: fn(Int) -> Int) { f(1) }";
        let (lowered, rows) = lower("demo", src).unwrap();
        assert!(lowered.contains("!b"));
        assert!(rows["demo.flip"].is_empty());
        assert_eq!(rows.len(), 1);
    }
}
