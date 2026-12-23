//! Equation-only layout for exhaustive matches. Insert balanced, zero-width
//! delimiters at token boundaries. The normal parser owns patterns and types.
use crate::Diagnostic;
use aiv_core::parse::{Token, lexer::Spanned};

struct Frame {
    header: usize,
    arm: usize,
    started: bool,
    depth: usize,
}

// A header ends at a newline. A real opening brace at the same delimiter
// depth always wins, including the brace of an existing one-line match.
#[derive(Default)]
struct Line {
    header: bool,
    arrows: usize,
    arrow: usize,
    brace_before_arrow: bool,
    min_close: Option<usize>,
    depth: usize,
}

fn inspect(line: &[Spanned], start: usize) -> Line {
    use Token::*;
    let mut row = Line {
        depth: start,
        ..Line::default()
    };
    for (i, (_, token, _)) in line.iter().enumerate() {
        if row.depth == start {
            match token {
                Case if i + 1 < line.len()
                    && (i == 0 || matches!(line[i - 1].1, Equal | RArrow)) =>
                {
                    row.header = true
                }
                LeftBrace => {
                    row.header = false;
                    row.brace_before_arrow |= row.arrows == 0;
                }
                RArrow => {
                    row.arrows += 1;
                    row.arrow = i;
                }
                _ => {}
            }
        }
        match token {
            LeftBrace | LeftParen | LeftSquare | LtLt => row.depth += 1,
            RightBrace | RightParen | RightSquare | GtGt => {
                row.min_close = Some(row.min_close.unwrap_or(row.depth).min(row.depth));
                row.depth = row.depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    row.header &= row.depth == start;
    row
}

fn indent(source: &str, at: u32) -> &str {
    source[..at as usize]
        .rsplit(['\r', '\n'])
        .next()
        .unwrap_or("")
        .trim_start_matches('\u{feff}')
}

pub(crate) fn lower(
    module: &str,
    source: &str,
    tokens: Vec<Spanned>,
) -> Result<Vec<Spanned>, Diagnostic> {
    use Token::*;
    if !tokens.iter().any(|t| t.1 == Case) {
        return Ok(tokens);
    }
    let error = |at, message| Diagnostic::at("P006", module, at, message);
    let mut stack: Vec<Frame> = vec![];
    let mut depth = 0;
    let mut out = Vec::with_capacity(tokens.len());
    let mut last = 0;
    let mut end = 0;
    // Leave trailing newlines pending until any matches ending on the last
    // real token are closed. This preserves declaration and edit boundaries.
    while let Some(offset) = tokens[last..].iter().position(|t| t.1 != NewLine) {
        let start = last + offset;
        let len = tokens[start..]
            .iter()
            .position(|t| t.1 == NewLine)
            .unwrap_or(tokens.len() - start);
        // The end of a block below an arrow. It closes every match inside it.
        let closing = tokens[start..start + len].iter().rev();
        let closing = closing.take_while(|(at, token, end)| at == end && *token == RightBrace);
        let closing = closing.count();
        // The value of such a block opens a group of its own.
        let opening = tokens[start..start + len].iter();
        let opening = opening.take_while(|(at, token, end)| at == end && *token == LeftBrace);
        let opening = opening.count();
        let line = &tokens[start + opening..start + len - closing];
        let len = line.len();
        let at = line[0].0;
        let row = inspect(line, depth + opening);
        let prefix = indent(source, at);
        let column = prefix.len();
        let spaces = prefix.bytes().all(|c| c == b' ');
        // A tab must never close a match by appearing to have width one.
        if !spaces && stack.last().is_some_and(|f| f.depth == depth) {
            return Err(error(at, "Indent case rows with spaces."));
        }
        while stack
            .last()
            .is_some_and(|f| depth == f.depth && column <= f.header)
        {
            out.extend([(end, RightParen, end), (end, RightBrace, end)]);
            stack.pop();
        }
        if let Some(frame) = stack.last()
            && row.min_close.is_some_and(|n| n <= frame.depth)
        {
            return Err(error(
                at,
                "A delimiter cannot close a layout arm. Dedent first.",
            ));
        }
        let start = start + opening;
        if opening > 0 {
            out.extend_from_slice(&tokens[last..start]);
            last = start;
            depth += opening;
        }
        let mut from = last;
        if let Some(frame) = stack.last_mut().filter(|f| depth == f.depth) {
            if column < frame.arm
                || (column == frame.arm && row.arrows != 1)
                || (column > frame.arm && row.arrows != 0)
            {
                return Err(error(
                    at,
                    "Align case arms. Use one pattern -> result per row and indent continued results.",
                ));
            }
            // An expression cannot eat the next pattern, or hide another arm
            // after a closing delimiter partway through a continuation.
            if column == frame.arm {
                if frame.started {
                    out.push((end, RightParen, end));
                }
                frame.started = true;
                from = start + row.arrow + 1;
                out.extend_from_slice(&tokens[last..from]);
                let position = line[row.arrow].2;
                out.push((position, LeftParen, position));
            }
        }
        out.extend_from_slice(&tokens[from..start + len]);
        last = start + len + closing;
        end = line[len - 1].2;
        depth = row.depth;
        for _ in 0..closing {
            while stack.last().is_some_and(|f| f.depth == depth) {
                out.extend([(end, RightParen, end), (end, RightBrace, end)]);
                stack.pop();
            }
            out.push((end, RightBrace, end));
            depth -= 1;
        }

        if row.header
            && let Some(next) = tokens[last..].split(|t| t.1 == NewLine).find(|line| !line.is_empty())
            // A continued subject or a real brace belongs to the old grammar.
            && matches!(inspect(next, depth), Line { arrows: 1.., brace_before_arrow: false, .. })
        {
            if !spaces {
                return Err(error(at, "Indent case rows with spaces."));
            }
            let arm = indent(source, next[0].0).len();
            if arm <= column {
                return Err(error(
                    next[0].0,
                    "Indent the first arm deeper than the case header.",
                ));
            }
            out.push((end, LeftBrace, end));
            // In 'f = let x = case ...' the next binding or final value
            // lives between the function and arm columns. On a standalone
            // 'let x = case ...' line its column already supplies the base.
            let inline_binding = matches!(line[0].1, Name { .. })
                && line.windows(2).any(|p| p[0].1 == Equal && p[1].1 == Let);
            stack.push(Frame {
                header: if inline_binding { arm - 1 } else { column },
                started: false,
                arm,
                depth,
            });
        }
    }
    if stack.last().is_some_and(|f| f.depth != depth) {
        return Err(error(end, "Close the expression in the final case arm."));
    }
    for _ in stack {
        out.extend([(end, RightParen, end), (end, RightBrace, end)]);
    }
    out.extend_from_slice(&tokens[last..]);
    Ok(out)
}
