//! Syntax extensions for the static profile. Gleam's lexer recognizes
//! comments and strings. Preserving byte offsets when lowering to Gleam
//! keeps diagnostic positions accurate across multiline contracts.
use crate::{Diagnostic, Effects, KNOWN, resources};
use aiv_core::parse::{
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
    if !KNOWN.contains(&name.as_str()) && name != "Http" {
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
            while !matches!(tokens.get(i), Some((_, RightBrace, _))) {
                let first = i;
                let effect = parse_effect(module, &tokens, &mut i)?;
                if let Some(duplicate) = row.replace(effect) {
                    return Err(err(
                        tokens[first].0,
                        format!("Duplicate effect {duplicate}."),
                    ));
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
            || (kind == "query" && row.iter().any(|e| e != "Read" && !e.starts_with("Read<")))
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

    #[test]
    fn named_effects_are_canonical_and_keep_body_offsets() {
        let src =
            "pub command save() ! { Read<chapters>, Write < // ⚠\n chapters >, Print, } { 1 < 2 }";
        let (lowered, rows) = lower("demo", src).unwrap();
        assert_eq!(lowered.len(), src.len());
        assert_eq!(lowered.find("1 < 2"), src.find("1 < 2"));
        assert_eq!(lowered.find('\n'), src.find('\n'));
        assert_eq!(
            rows["demo.save"],
            BTreeSet::from([
                "Read<chapters>".into(),
                "Write<chapters>".into(),
                "Print".into()
            ])
        );
    }

    #[test]
    fn named_read_contracts_preserve_query_and_pure_limits() {
        let src = "query read() ! {Read<chapters>, Read<memberships>} { Nil }\nquery old() { Nil }";
        let (_, rows) = lower("demo", src).unwrap();
        assert_eq!(rows["demo.read"].len(), 2);
        assert_eq!(rows["demo.old"], BTreeSet::from(["Read".into()]));
        for src in [
            "query read() ! {Read<chapters>, Write<chapters>} { Nil }",
            "pure read() ! {Read<chapters>} { Nil }",
        ] {
            assert_eq!(lower("demo", src).unwrap_err().code, "E205");
        }
    }

    #[test]
    fn invalid_named_effects_report_original_byte_positions() {
        for (row, offending) in [
            ("Read<chapters>, Read < chapters >", "Read <"),
            ("Read<Chapters>", "Chapters"),
            ("Write<chapters, Print", ","),
            ("Write<chapters/other>", "/"),
            ("Print<chapters>", "Print"),
            ("Bad<chapters>", "Bad"),
            ("Read<>", "<>"),
        ] {
            let src = format!("// ⚠\npub fn run() ! {{{row}}} {{ Nil }}");
            let err = lower("demo", &src).unwrap_err();
            assert_eq!(err.code, "P002", "{row}");
            assert_eq!(err.offset as usize, src.rfind(offending).unwrap(), "{row}");
        }
    }
}
