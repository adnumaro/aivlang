//! Edition 5 reserves only the words that its equations use. The other words of the
//! core are names like any other, and a refusal says which word is taken.
use super::{Diagnostic, Spanned, Token, declarations, words::respelled};
use aiv_core::parse::lexer::string_to_keyword;

fn keyword(source: &str, (start, token, end): &Spanned) -> Option<std::string::String> {
    let text = source.get(*start as usize..*end as usize)?;
    (string_to_keyword(text).as_ref() == Some(token)).then(|| text.to_owned())
}

/// Turn each word without a meaning here into a name. A key of an object or a field of
/// JSON belongs to somebody else, so there every word is free.
pub(super) fn free(source: &str, tokens: &mut [Spanned]) {
    use Token::*;
    let mut braces = Vec::new();
    for i in 0..tokens.len() {
        match &tokens[i].1 {
            LeftBrace => braces.push(i > 0 && tokens[i - 1].1 == Hash),
            LeftParen | LeftSquare => braces.push(false),
            RightBrace | RightParen | RightSquare => {
                braces.pop();
            }
            _ => {}
        }
        let Some(name) = keyword(source, &tokens[i]) else {
            continue;
        };
        let before = tokens[..i].iter().rev().find(|t| t.1 != NewLine);
        let before = before.map(|t| &t.1);
        let unused = matches!(
            tokens[i].1,
            Auto | Delegate | Derive | Echo | Else | Implement | Macro | Test
        );
        let key = braces.last() == Some(&true)
            && matches!(before, Some(LeftBrace | Comma))
            && matches!(tokens.get(i + 1), Some((_, Colon, _)));
        if unused || key || before == Some(&At) {
            tokens[i].1 = Name { name: name.into() };
        }
    }
}

/// Refuse a word that the author used as a name, with every use renamed.
pub(super) fn refuse(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    use Token::*;
    let mut changes = Vec::new();
    let mut first: Option<(u32, std::string::String)> = None;
    for line in declarations(source, tokens) {
        let kind = matches!(line[0].1, UpName { .. } | Pub | Opaque)
            || matches!(line, [(_, Type, _), (_, UpName { .. }, _), ..]);
        let equal = line.iter().position(|t| t.1 == Equal).unwrap_or(line.len());
        for (i, token) in line.iter().enumerate() {
            let Some(name) = keyword(source, token) else {
                continue;
            };
            // Gleam writes todo where Edition 5 writes a hole.
            if token.1 == Todo && i > equal && !matches!(line[i - 1].1, Let | Dot) {
                first.get_or_insert_with(|| (token.0, "A missing expression is a hole.".into()));
                changes.push((token.0 as usize..token.2 as usize, "?".into()));
                continue;
            }
            let before = i.checked_sub(1).map(|i| &line[i].1);
            let after = line.get(i + 1).map(|t| &t.1);
            let named = matches!(before, Some(Let | Dot))
                || matches!(before, Some(LeftParen | Comma))
                    && matches!(after, Some(Colon | UpName { .. }))
                || kind && matches!(before, Some(LeftParen | Comma)) && after != Some(&LeftParen);
            // These words mean nothing inside an equation.
            let alien = matches!(token.1, Type | Use | Const | Opaque | Assert | Import | Pub);
            let taken = match i {
                0 => !kind && alien && matches!(after, Some(Equal | Bang | Name { .. })),
                _ if kind => named,
                _ => named || alien || i < equal && !(token.1 == Fn && after == Some(&LeftParen)),
            };
            // `pub f x = x` starts an equation. The pass for types drops the word.
            let head = i == 0 && token.1 == Pub;
            if taken && !head {
                first.get_or_insert_with(|| {
                    (
                        token.0,
                        format!("{name} is a reserved word, so it is no name."),
                    )
                });
                changes.push((token.0 as usize..token.2 as usize, format!("{name}_")));
            }
        }
    }
    match first {
        Some((at, why)) => Err(respelled(
            "P003",
            module,
            source,
            at as usize,
            &why,
            changes,
        )),
        None => Ok(()),
    }
}
