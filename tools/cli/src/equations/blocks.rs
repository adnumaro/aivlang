//! `let` below an arrow. Each binding has a row of its own and the last row is the
//! value. Zero-width braces make one expression of these rows, so every later pass sees
//! a result like any other.
use super::{Spanned, Token};

fn column(source: &str, at: u32) -> usize {
    let before = &source[..at as usize];
    before.len() - before.rfind('\n').map_or(0, |at| at + 1)
}

pub(super) fn lower(source: &str, tokens: Vec<Spanned>) -> Vec<Spanned> {
    use Token::*;
    // The first and the last token of each row.
    let mut rows = Vec::new();
    let mut start = 0;
    for line in tokens.split(|t| t.1 == NewLine) {
        if !line.is_empty() {
            rows.push((start, start + line.len() - 1));
        }
        start += line.len() + 1;
    }
    let mut open = vec![0; tokens.len()];
    let mut close = vec![0; tokens.len()];
    for (i, pair) in rows.windows(2).enumerate() {
        let [(first, arrow), (binding, _)] = *pair else {
            continue;
        };
        if tokens[arrow].1 != RArrow || tokens[binding].1 != Let {
            continue;
        }
        let inside = column(source, tokens[binding].0);
        let rows = &rows[i + 1..];
        let width = |row: &(usize, usize)| column(source, tokens[row.0].0);
        let end = rows.iter().position(|row| width(row) < inside);
        let rows = &rows[..end.unwrap_or(rows.len())];
        let value = rows
            .iter()
            .find(|row| width(row) == inside && tokens[row.0].1 != Let);
        let Some(value) = value.filter(|_| column(source, tokens[first].0) < inside) else {
            continue;
        };
        // A value that starts with a sign must not go on with the binding above it.
        open[arrow + 1] += 1;
        open[value.0] += 1;
        close[rows[rows.len() - 1].1] += 2;
    }
    let mut out = Vec::with_capacity(tokens.len());
    for (i, token) in tokens.into_iter().enumerate() {
        let (start, end) = (token.0, token.2);
        out.extend(std::iter::repeat_n((start, LeftBrace, start), open[i]));
        out.push(token);
        out.extend(std::iter::repeat_n((end, RightBrace, end), close[i]));
    }
    out
}
