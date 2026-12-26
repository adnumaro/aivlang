//! An Int where the checker wants a Float or a String. Neither loses anything, so the Kit
//! writes it in that type if only one text does. No other type becomes another one.
use super::{
    Spanned, Token,
    explain::{result, row},
    pipes, scan,
    words::respelled,
};
use crate::Diagnostic;
use std::ops::Range;

/// The value of an integer literal.
pub(super) fn literal(text: &str) -> Option<i128> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", text),
    };
    if !digits.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let digits = digits.replace('_', "").to_ascii_lowercase();
    let radix = [("0x", 16), ("0o", 8), ("0b", 2)];
    let (digits, radix) = radix
        .iter()
        .find_map(|(start, radix)| Some((digits.strip_prefix(start)?, *radix)))
        .unwrap_or((&digits, 10));
    i128::from_str_radix(&format!("{sign}{digits}"), radix).ok()
}

/// The literal of a Float with this value, unless a Float has to round it.
fn float(text: &str, narrow: bool) -> Option<String> {
    let value = literal(text)?;
    let held = match narrow {
        true => format!("{:.0}", value as f32),
        false => format!("{:.0}", value as f64),
    };
    let decimal = text.chars().all(|c| matches!(c, '-' | '_' | '0'..='9'));
    let digits = if decimal { text } else { &value.to_string() };
    (held == value.to_string()).then(|| format!("{digits}.0"))
}

/// `*` with a Float becomes `*.`.
fn pointed(token: &Token) -> Option<&'static str> {
    use Token::*;
    Some(match token {
        Plus => "+.",
        Minus => "-.",
        Star => "*.",
        Slash => "/.",
        Less => "<.",
        LessEqual => "<=.",
        Greater => ">.",
        GreaterEqual => ">=.",
        _ => return None,
    })
}

/// An operator for Int that has a Float beside it. A Float never becomes an Int, so only
/// the other operator fits.
pub(super) fn operator(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
) -> Option<Diagnostic> {
    let (start, sign, end) = tokens.iter().find(|t| t.0 as usize == at)?;
    let to = pointed(sign)?;
    let range = *start as usize..*end as usize;
    let why = format!(
        "{} takes two Int values, and {to} two Float values.",
        &source[range.clone()]
    );
    Some(respelled("T001", module, source, at, why, vec![(range, to.into())]).likely())
}

/// The refused expression in the type that the checker wants. `own` is its place, and
/// `narrow` tells that a Float has 32 bits.
pub(super) fn fitted(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    own: Range<usize>,
    (wanted, given): (&str, &str),
    narrow: bool,
) -> Option<Diagnostic> {
    let text = &source[own.clone()];
    let why = format!("Expected {wanted} and found {given}.");
    let written = |why: String, to| {
        respelled(
            "T001",
            module,
            source,
            own.start,
            why,
            vec![(own.clone(), to)],
        )
    };
    match (wanted, given) {
        ("Float", "Int") => Some(written(why, float(text, narrow)?).known()),
        ("Int", "Float") => beside(module, source, tokens, own, why, narrow),
        ("String", "Int") => {
            if let Some(value) = literal(text) {
                return Some(written(why, format!("\"{value}\"")).known());
            }
            let first = tokens.iter().position(|t| t.0 as usize == own.start)?;
            let name =
                matches!(&tokens[first], (_, Token::Name { .. }, end) if *end as usize == own.end);
            let before = &tokens[row(tokens, first)..first];
            // A guard has no templates.
            if before.iter().any(|t| t.1 == Token::If) {
                return None;
            }
            match name && !before.iter().any(|t| t.1 == Token::Pipe) {
                true => Some(written(why, format!("f\"${text}:d\"")).likely()),
                false => chain(module, source, tokens, own, first, why),
            }
        }
        _ => None,
    }
}

/// `2 * 1.5` needs another operator, and `2 == 1.5` another literal.
fn beside(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    own: Range<usize>,
    why: String,
    narrow: bool,
) -> Option<Diagnostic> {
    let next = tokens.iter().position(|t| t.0 as usize >= own.end)?;
    let before = tokens.iter().rposition(|t| t.2 as usize <= own.start);
    let binds = |i: usize| tokens[i].1.guard_precedence();
    // The one that binds more has the expression as its operand, and else the first one.
    let sign = match (before.filter(|i| binds(*i).is_some()), binds(next)) {
        (Some(i), after) if binds(i) >= after => i,
        (_, Some(_)) => next,
        _ => return None,
    };
    if pointed(&tokens[sign].1).is_some() {
        return operator(module, source, tokens, tokens[sign].0 as usize);
    }
    let left = sign.checked_sub(1).filter(|_| Some(sign) == before)?;
    let alone = left.checked_sub(1).is_none_or(|i| binds(i) <= binds(sign));
    let range = tokens[left].0 as usize..tokens[left].2 as usize;
    if !alone || !matches!(tokens[sign].1, Token::EqualEqual | Token::NotEqual) {
        return None;
    }
    let to = float(&source[range.clone()], narrow)?;
    Some(respelled("T001", module, source, own.start, why, vec![(range, to)]).known())
}

const TEMPLATE: &str = "|> f\"$0:d\"";

/// A String takes names, so any other expression goes into its template first:
/// `print(n + 1)` becomes `n + 1 |> f"$0:d" print`.
fn chain(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    own: Range<usize>,
    first: usize,
    why: String,
) -> Option<Diagnostic> {
    let body = result(tokens, first)?;
    if body.iter().any(|t| t.1 == Token::Pipe) {
        return None;
    }
    let range = body[0].0 as usize..body[body.len() - 1].2 as usize;
    let text = &source[own.clone()];
    let to = match range == own {
        true => format!("{text} {TEMPLATE}"),
        false => {
            // The calls around it are the stages after its template.
            let (before, after) = (&source[range.start..own.start], &source[own.end..range.end]);
            let stages = pipes::moved(&format!("{before}x(y){after}"))?;
            let stages = stages.strip_prefix("y |> x ")?;
            // The stage after a template takes nothing else.
            let calls = scan("", stages).ok()?;
            if matches!(calls.get(1), Some((_, Token::LeftParen, _))) {
                return None;
            }
            format!("{text} {TEMPLATE} {stages}")
        }
    };
    Some(respelled("T001", module, source, own.start, why, vec![(range, to)]).likely())
}

/// A stage that takes a String after one that gives an Int, or after an Int:
/// `x |> size print` becomes `size(x) |> f"$0:d" print`.
pub(super) fn stage(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    at: usize,
) -> Option<Diagnostic> {
    let body = result(tokens, tokens.iter().position(|t| t.0 as usize == at)?)?;
    let pipe = body.iter().position(|t| t.1 == Token::Pipe)?;
    let own = body.iter().position(|t| t.0 as usize == at)?;
    let slice = |from: usize, to: usize| &source[body[from].0 as usize..body[to].2 as usize];
    let input = slice(0, pipe.checked_sub(1)?);
    let to = match own.checked_sub(pipe + 1)? {
        0 => match &body[..pipe] {
            [(_, Token::Name { .. }, _)] => format!("f\"${input}:d\" |> "),
            [_] => format!("\"{}\" |> ", literal(input)?),
            several if several.iter().any(|t| t.1 == Token::Comma) => return None,
            _ => format!("{input} {TEMPLATE} "),
        },
        _ => {
            // Only one stage can go before the template, as a call.
            let one = body[pipe + 1..own]
                .windows(2)
                .all(|pair| pair[0].2 == pair[1].0);
            let first = slice(pipe + 1, own - 1);
            let call = match first.split_once('(') {
                Some((name, rest)) => format!("{name}({input}, {rest}"),
                None => format!("{first}({input})"),
            };
            one.then(|| format!("{call} {TEMPLATE} "))?
        }
    };
    let why = "This stage takes a String, and it gets an Int.";
    let range = body[0].0 as usize..at;
    Some(respelled("T001", module, source, at, why, vec![(range, to)]).likely())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_becomes_a_float_only_if_no_digit_changes() {
        let wide = |text| float(text, false);
        assert_eq!(wide("-1_000").as_deref(), Some("-1_000.0"));
        assert_eq!(wide("0x1F").as_deref(), Some("31.0"));
        assert_eq!(
            wide("9007199254740992").as_deref(),
            Some("9007199254740992.0")
        );
        assert_eq!(wide("9007199254740993"), None);
        assert_eq!(wide("n"), None);
        assert_eq!(float("16777216", true).as_deref(), Some("16777216.0"));
        assert_eq!(float("16777217", true), None);
        assert_eq!(wide(&i128::MAX.to_string()), None);
    }
}
