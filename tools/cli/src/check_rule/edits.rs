//! Every difference from the approved source, as an edit that can be undone on
//! its own. The comparison only decides how finely the check can look. It never
//! drops a difference: text that cannot be put back alone is put back with more.
use aiv_core::{
    ast::{
        BinOp, TypedClauseGuard, TypedExpr, TypedModule,
        visit::{self, Visit},
    },
    parse::{
        Token,
        lexer::{Spanned, make_equation_tokenizer},
    },
    type_::Type,
};
use aiv_frontend::declarations;
use src_span::SrcSpan;
use std::{collections::BTreeMap, ops::Range, sync::Arc};

/// Above this the comparison of one declaration stops looking for its parts.
const MAX_CELLS: usize = 4_000_000;
const MAX_LINES: usize = 4096;

/// Replace these bytes in the new source of one module.
#[derive(Clone)]
pub(super) struct Splice {
    pub module: String,
    pub bytes: Range<usize>,
    pub text: String,
}

pub(super) struct Change {
    /// changed, removed or added for a difference. row or alternative for a
    /// part of new text that can be taken away on its own.
    pub kind: &'static str,
    pub module: String,
    /// Where it starts in the new source.
    pub at: usize,
    pub approved: String,
    pub here: String,
    /// Empty only for an added declaration, which has no approved text.
    pub undo: Vec<Splice>,
    /// The bytes of the new source that the approved one lacks.
    pub fresh: Range<usize>,
    /// Its declaration and its line there. Parts that cannot go back alone go
    /// back with the rest of their line, then of their declaration.
    pub scope: (usize, usize),
}

type Sources = BTreeMap<String, String>;

/// One entry for each part that differs. Comments, blank lines and the order
/// of declarations do not count.
pub(super) fn changes(old: &Sources, new: &Sources) -> Vec<Change> {
    let mut found = Vec::new();
    for (module, source) in new {
        match old.get(module) {
            Some(approved) => within_module(&mut found, module, approved, source),
            None => found.push(Change {
                kind: "added",
                module: module.clone(),
                at: 0,
                approved: String::new(),
                here: source.clone(),
                undo: Vec::new(),
                fresh: 0..source.len(),
                scope: (usize::MAX, 0),
            }),
        }
    }
    for (module, approved) in old {
        if !new.contains_key(module) {
            found.push(Change {
                kind: "removed",
                module: module.clone(),
                at: 0,
                approved: approved.clone(),
                here: String::new(),
                undo: Vec::new(),
                fresh: 0..0,
                scope: (usize::MAX, 0),
            });
        }
    }
    found
}

fn lex(source: &str) -> Option<Vec<Spanned>> {
    let tokens = make_equation_tokenizer(source).collect::<Result<Vec<_>, _>>();
    let mut kept: Vec<Spanned> = Vec::new();
    for token in tokens.ok()? {
        use Token::*;
        match token.1 {
            CommentNormal | CommentModule | CommentDoc { .. } => {}
            NewLine if kept.last().is_none_or(|last| last.1 == NewLine) => {}
            _ => kept.push(token),
        }
    }
    Some(kept)
}

/// The text of each token and, for the first one of a line, its column.
/// Layout decides where a declaration and a row end.
fn keys(source: &str, tokens: &[Spanned]) -> Vec<(String, Option<usize>)> {
    let key = |(i, (start, token, end)): (usize, &Spanned)| {
        let (start, end) = (*start as usize, *end as usize);
        if *token == Token::NewLine {
            return ("\n".to_string(), None);
        }
        let first = i == 0 || tokens[i - 1].1 == Token::NewLine;
        let column = || source[..start].rsplit('\n').next().unwrap_or("").len();
        (source[start..end].to_string(), first.then(column))
    };
    tokens.iter().enumerate().map(key).collect()
}

/// Two tokens that start a line are the same only at the same column.
fn same(a: &(String, Option<usize>), n: &(String, Option<usize>)) -> bool {
    a.0 == n.0 && (a.1.is_none() || n.1.is_none() || a.1 == n.1)
}

/// One source with its tokens and the range of one declaration.
#[derive(Clone)]
struct Side<'a> {
    source: &'a str,
    tokens: &'a [Spanned],
    keys: &'a [(String, Option<usize>)],
    range: Range<usize>,
}

impl<'a> Side<'a> {
    /// The text of some tokens, or nothing for none.
    fn stretch(&self, tokens: &Range<usize>) -> &'a str {
        match tokens.is_empty() {
            true => "",
            false => &self.source[self.bytes(tokens.clone())],
        }
    }

    fn bytes(&self, tokens: Range<usize>) -> Range<usize> {
        self.tokens[tokens.start].0 as usize..self.tokens[tokens.end - 1].2 as usize
    }

    fn text(&self) -> &str {
        &self.source[self.bytes(self.range.clone())]
    }

    /// From the end of the token before these to the start of the one after.
    fn gap(&self, run: &Range<usize>) -> Range<usize> {
        let whole = self.bytes(self.range.clone());
        let start = if run.start == self.range.start {
            whole.start
        } else {
            self.tokens[run.start - 1].2 as usize
        };
        let end = if run.end == self.range.end {
            whole.end
        } else {
            self.tokens[run.end].0 as usize
        };
        start..end
    }

    /// The token ranges of its lines. Only the last one lacks a line end.
    fn lines(&self) -> Vec<Range<usize>> {
        let mut result = Vec::new();
        let mut start = self.range.start;
        for i in self.range.clone() {
            if self.tokens[i].1 == Token::NewLine {
                result.push(start..i + 1);
                start = i + 1;
            }
        }
        if start < self.range.end {
            result.push(start..self.range.end);
        }
        result
    }

    fn ends(&self, line: &Range<usize>) -> bool {
        self.tokens[line.end - 1].1 == Token::NewLine
    }

    /// The tokens of a line without its line end.
    fn words(&self, line: &Range<usize>) -> Range<usize> {
        let end = line.end - self.ends(line) as usize;
        self.bytes(line.start..end.max(line.start + 1))
    }

    /// A line with the layout before it.
    fn laid_out(&self, line: &Range<usize>) -> Range<usize> {
        let start = if line.start == self.range.start {
            self.tokens[line.start].0 as usize
        } else {
            self.tokens[line.start - 1].2 as usize
        };
        start..self.tokens[line.end - 1].2 as usize
    }
}

/// The declarations of one module by name, each with its range of tokens.
fn named(source: &str, tokens: &[Spanned]) -> Option<Vec<(String, Range<usize>)>> {
    let mut result: Vec<(String, Range<usize>)> = Vec::new();
    let mut next = 0;
    for group in declarations(source, tokens) {
        let first = (next..tokens.len()).find(|i| std::ptr::eq(&tokens[*i], &group[0]))?;
        next = first + group.len();
        let mut words = Vec::new();
        for (start, token, end) in group {
            let word = &source[*start as usize..*end as usize];
            if *token == Token::NewLine {
                continue;
            }
            words.push(word);
            let prefix = matches!(word, "pure" | "query" | "command");
            if matches!(token, Token::Name { .. } | Token::UpName { .. }) && !prefix {
                break;
            }
        }
        let name = words.join(" ");
        if result.iter().any(|(known, _)| *known == name) {
            return None;
        }
        result.push((name, first..next));
    }
    Some(result)
}

fn within_module(found: &mut Vec<Change>, module: &str, old: &str, new: &str) {
    let whole = |found: &mut Vec<Change>| {
        found.push(Change {
            kind: "changed",
            module: module.to_string(),
            at: 0,
            approved: old.to_string(),
            here: new.to_string(),
            undo: vec![Splice {
                module: module.to_string(),
                bytes: 0..new.len(),
                text: old.to_string(),
            }],
            fresh: 0..new.len(),
            scope: (0, 0),
        });
    };
    let (Some(a), Some(n)) = (lex(old), lex(new)) else {
        if old != new {
            whole(found);
        }
        return;
    };
    let (keys_a, keys_n) = (keys(old, &a), keys(new, &n));
    if keys_a == keys_n {
        return;
    }
    let mut declaration = 0;
    let (Some(before), Some(now)) = (named(old, &a), named(new, &n)) else {
        return whole(found);
    };
    let side = |source, tokens, keys, range: &Range<usize>| Side {
        source,
        tokens,
        keys,
        range: range.clone(),
    };
    for (name, range) in &now {
        let here = side(new, &n, &keys_n, range);
        declaration += 1;
        match before.iter().find(|(known, _)| known == name) {
            Some((_, approved)) => {
                let approved = side(old, &a, &keys_a, approved);
                within_declaration(found, module, declaration, approved, here)
            }
            None => found.push(Change {
                kind: "added",
                module: module.to_string(),
                at: here.bytes(range.clone()).start,
                approved: String::new(),
                here: here.text().to_string(),
                undo: Vec::new(),
                fresh: here.bytes(range.clone()),
                scope: (declaration, 0),
            }),
        }
    }
    for (name, range) in &before {
        if !now.iter().any(|(known, _)| known == name) {
            let text = side(old, &a, &keys_a, range).text().to_string();
            found.push(Change {
                kind: "removed",
                module: module.to_string(),
                at: new.len(),
                undo: vec![Splice {
                    module: module.to_string(),
                    bytes: new.len()..new.len(),
                    text: format!("\n{text}\n"),
                }],
                approved: text,
                here: String::new(),
                fresh: new.len()..new.len(),
                scope: (declaration + 1 + found.len(), 0),
            });
        }
    }
}

/// The length of the longest run of tokens that two stretches share, in order.
fn shared(old: &Side, a: &Range<usize>, new: &Side, n: &Range<usize>) -> usize {
    let mut row = vec![0usize; n.len() + 1];
    for i in a.clone().rev() {
        let mut diagonal = 0;
        for j in n.clone().rev() {
            let at = j - n.start;
            let below = row[at];
            row[at] = if same(&old.keys[i], &new.keys[j]) {
                diagonal + 1
            } else {
                below.max(row[at + 1])
            };
            diagonal = below;
        }
    }
    row[0]
}

/// Pair the lines that are mostly the same and look for the changed tokens
/// inside each pair. A row is the unit of a decision, so a new row and a lost
/// one are each a change of their own.
fn within_declaration(found: &mut Vec<Change>, module: &str, scope: usize, old: Side, new: Side) {
    let equal = |a: &Range<usize>, n: &Range<usize>| {
        a.len() == n.len() && a.clone().zip(n.clone()).all(|(i, j)| same(&old.keys[i], &new.keys[j]))
    };
    if equal(&old.range, &new.range) {
        return;
    }
    let (before, now) = (old.lines(), new.lines());
    let head = before.iter().zip(&now).take_while(|(a, n)| equal(a, n)).count();
    let tail = before[head..].iter().rev().zip(now[head..].iter().rev());
    let tail = tail.take_while(|(a, n)| equal(a, n)).count();
    let (a, n) = (&before[head..before.len() - tail], &now[head..now.len() - tail]);
    let change = |kind, at, approved: &str, here: &str, bytes: Range<usize>, text: String, fresh, line| Change {
        kind,
        module: module.to_string(),
        at,
        approved: approved.to_string(),
        here: here.to_string(),
        undo: vec![Splice {
            module: module.to_string(),
            bytes,
            text,
        }],
        fresh,
        scope: (scope, line),
    };
    let tokens = old.range.len().saturating_mul(new.range.len());
    if a.len().saturating_mul(n.len()) > MAX_LINES || tokens > MAX_CELLS {
        let (bytes, text) = (new.bytes(new.range.clone()), old.text().to_string());
        let whole = change("changed", bytes.start, old.text(), new.text(), bytes.clone(), text, bytes, 0);
        return found.push(whole);
    }

    // The cheapest way to turn the approved lines into the new ones. A pair
    // costs the tokens that differ and needs half of the longer line in common.
    let width = n.len() + 1;
    let common: Vec<usize> = (0..a.len() * n.len())
        .map(|at| shared(&old, &a[at / n.len()], &new, &n[at % n.len()]))
        .collect();
    let pair = |i: usize, j: usize| {
        let both = common[i * n.len() + j];
        (2 * both >= a[i].len().max(n[j].len())).then(|| a[i].len() + n[j].len() - 2 * both)
    };
    let mut cost = vec![0usize; (a.len() + 1) * width];
    for i in (0..=a.len()).rev() {
        for j in (0..=n.len()).rev() {
            let mut best = usize::MAX;
            if i < a.len() {
                best = best.min(a[i].len() + cost[(i + 1) * width + j]);
            }
            if j < n.len() {
                best = best.min(n[j].len() + cost[i * width + j + 1]);
            }
            if i < a.len() && j < n.len() {
                if let Some(pair) = pair(i, j) {
                    best = best.min(pair + cost[(i + 1) * width + j + 1]);
                }
            }
            if i < a.len() || j < n.len() {
                cost[i * width + j] = best;
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut line = 0;
    while i < a.len() || j < n.len() {
        line += 1;
        let here = cost[i * width + j];
        let paired = (i < a.len() && j < n.len())
            .then(|| pair(i, j))
            .flatten()
            .filter(|pair| pair + cost[(i + 1) * width + j + 1] == here);
        if paired.is_some() {
            within_line(found, &change, line, &old, &a[i], &new, &n[j]);
            (i, j) = (i + 1, j + 1);
        } else if j < n.len() && n[j].len() + cost[i * width + j + 1] == here {
            // A new line. Taking it away also takes the line end before the last line.
            let mut bytes = new.laid_out(&n[j]);
            if !new.ends(&n[j]) && n[j].start > new.range.start {
                bytes.start = new.tokens[n[j].start - 1].0 as usize;
            }
            let words = new.words(&n[j]);
            let text = &new.source[words.clone()];
            found.push(change("changed", words.start, "", text, bytes, String::new(), words, line));
            j += 1;
        } else {
            // A lost line goes back before the new line that follows it.
            let laid_out = &old.source[old.laid_out(&a[i])];
            let (at, text) = match n.get(j) {
                Some(next) if old.ends(&a[i]) => (new.laid_out(next).start, laid_out.to_string()),
                Some(next) => (new.laid_out(next).start, format!("{laid_out}\n")),
                None => {
                    let indent = old.laid_out(&a[i]).start..old.words(&a[i]).end;
                    let end = new.bytes(new.range.clone()).end;
                    (end, format!("\n{}", &old.source[indent]))
                }
            };
            let words = &old.source[old.words(&a[i])];
            found.push(change("changed", at, words, "", at..at, text, at..at, line));
            i += 1;
        }
    }
}

/// One change for each stretch of tokens that two paired lines do not share.
fn within_line(
    found: &mut Vec<Change>,
    change: &impl Fn(&'static str, usize, &str, &str, Range<usize>, String, Range<usize>, usize) -> Change,
    line: usize,
    old: &Side,
    a: &Range<usize>,
    new: &Side,
    n: &Range<usize>,
) {
    let width = n.len() + 1;
    let mut common = vec![0u32; (a.len() + 1) * width];
    let equal = |i: usize, j: usize| same(&old.keys[a.start + i], &new.keys[n.start + j]);
    for i in (0..a.len()).rev() {
        for j in (0..n.len()).rev() {
            common[i * width + j] = if equal(i, j) {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < n.len() {
        if i < a.len() && j < n.len() && equal(i, j) {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let start = (i, j);
        while (i < a.len() || j < n.len()) && !(i < a.len() && j < n.len() && equal(i, j)) {
            if j == n.len() || i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1]
            {
                i += 1;
            } else {
                j += 1;
            }
        }
        let (approved, here) = (a.start + start.0..a.start + i, n.start + start.1..n.start + j);
        let gap = new.gap(&here);
        let fresh = match here.is_empty() {
            true => gap.start..gap.start,
            false => new.bytes(here.clone()),
        };
        let back = old.source[old.gap(&approved)].to_string();
        let (was, is) = (old.stretch(&approved), new.stretch(&here));
        found.push(change("changed", fresh.start, was, is, gap, back, fresh, line));
    }
}

fn overlaps(part: &Range<usize>, fresh: &[Range<usize>]) -> bool {
    fresh
        .iter()
        .any(|range| part.start < range.end && range.start < part.end)
}

/// Each whole line of new text below the first line of its declaration, with
/// the edit that takes it away. In Aiv a row is one way to decide.
pub(super) fn rows(module: &str, source: &str, fresh: &[Range<usize>]) -> Vec<Change> {
    let mut result = Vec::new();
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let end = start + line.len();
        let text = line.trim();
        let from = start + (line.len() - line.trim_start().len());
        let part = from..from + text.len();
        let inside = fresh
            .iter()
            .any(|range| range.start <= part.start && part.end <= range.end);
        if !text.is_empty() && from > start && inside {
            result.push(Change {
                kind: "row",
                module: module.to_string(),
                at: from,
                approved: String::new(),
                here: text.to_string(),
                undo: vec![Splice {
                    module: module.to_string(),
                    bytes: start..end,
                    text: String::new(),
                }],
                fresh: part,
                scope: (usize::MAX, 0),
            });
        }
        start = end;
    }
    result
}

struct Alternatives<'a> {
    source: &'a str,
    found: Vec<(SrcSpan, u32)>,
    /// Each comparison with the end of its left operand.
    compared: Vec<(SrcSpan, u32)>,
}

impl Alternatives<'_> {
    fn note(&mut self, operator: &BinOp, location: &SrcSpan, start: u32, left: SrcSpan) {
        let written = self.source.get(start as usize..start as usize + 2) == Some("||");
        if *operator == BinOp::Or && written && location.start < start && start + 2 < location.end {
            self.found.push((*location, start));
        }
        use BinOp::*;
        let compares = matches!(
            operator,
            Eq | NotEq | LtInt | LtEqInt | LtFloat | LtEqFloat | GtEqInt | GtInt | GtEqFloat | GtFloat
        );
        if compares && left.start == location.start && left.end <= start {
            self.compared.push((*location, left.end));
        }
    }
}

impl<'ast> Visit<'ast> for Alternatives<'_> {
    fn visit_typed_expr_bin_op(
        &mut self,
        location: &'ast SrcSpan,
        type_: &'ast Arc<Type>,
        operator: &'ast BinOp,
        operator_start: &'ast u32,
        left: &'ast TypedExpr,
        right: &'ast TypedExpr,
    ) {
        self.note(operator, location, *operator_start, left.location());
        visit::visit_typed_expr_bin_op(self, location, type_, operator, operator_start, left, right);
    }

    fn visit_typed_clause_guard_bin_op(
        &mut self,
        left: &'ast TypedClauseGuard,
        right: &'ast TypedClauseGuard,
        operator: &'ast BinOp,
        operator_start: &'ast u32,
        location: &'ast SrcSpan,
    ) {
        self.note(operator, location, *operator_start, left.location());
        visit::visit_typed_clause_guard_bin_op(self, left, right, operator, operator_start, location);
    }
}

/// Each side of a || that holds new text, with the edit that leaves only the
/// other side. An alternative is the other way to decide. Then each new
/// comparison, with the two edits that take its decision away.
pub(super) fn alternatives(
    module: &str,
    source: &str,
    tree: &TypedModule,
    fresh: &[Range<usize>],
) -> Vec<Change> {
    let mut seen = Alternatives {
        source,
        found: Vec::new(),
        compared: Vec::new(),
    };
    seen.visit_typed_module(tree);
    let mut result = Vec::new();
    for (location, operator) in seen.found {
        let (start, end) = (location.start as usize, location.end as usize);
        let operator = operator as usize;
        let sides = [(start..operator, operator + 2..end), (operator + 2..end, start..operator)];
        for (dropped, kept) in sides {
            let (Some(text), Some(other)) = (source.get(dropped.clone()), source.get(kept)) else {
                continue;
            };
            if !overlaps(&dropped, fresh) {
                continue;
            }
            let from = dropped.start + (text.len() - text.trim_start().len());
            result.push(Change {
                kind: "alternative",
                module: module.to_string(),
                at: from,
                approved: String::new(),
                here: text.trim().to_string(),
                undo: vec![Splice {
                    module: module.to_string(),
                    bytes: start..end,
                    text: other.trim().to_string(),
                }],
                fresh: from..from + text.trim().len(),
                scope: (usize::MAX, 0),
            });
        }
    }
    // A new comparison must be shown to matter. Comparing its left side with
    // itself makes it always hold or never hold and keeps the types.
    for (location, left) in seen.compared {
        let whole = location.start as usize..location.end as usize;
        let (Some(text), Some(side)) = (source.get(whole.clone()), source.get(whole.start..left as usize)) else {
            continue;
        };
        if !overlaps(&whole, fresh) {
            continue;
        }
        for (kind, operator) in [("always", "=="), ("never", "!=")] {
            result.push(Change {
                kind,
                module: module.to_string(),
                at: whole.start,
                approved: String::new(),
                here: text.to_string(),
                undo: vec![Splice {
                    module: module.to_string(),
                    bytes: whole.clone(),
                    text: format!("({side} {operator} {side})"),
                }],
                fresh: whole.clone(),
                scope: (usize::MAX, 0),
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(text: &str) -> Sources {
        BTreeMap::from([("rule".to_string(), text.to_string())])
    }

    fn undone(new: &str, change: &Change) -> String {
        let mut text = new.to_string();
        for splice in &change.undo {
            text.replace_range(splice.bytes.clone(), &splice.text);
        }
        text
    }

    const APPROVED: &str = "main a b =\n  a == 1 && b == 2 -> True\n  _ -> False\n\nother x = x\n";

    #[test]
    fn comments_blank_lines_and_order_are_not_changes() {
        let moved = "other x = x\n\n\nmain a b =\n  a == 1 && b == 2 -> True\n  _ -> False\n";
        assert!(changes(&sources(APPROVED), &sources(moved)).is_empty());
        assert!(changes(&sources(APPROVED), &sources(APPROVED)).is_empty());
    }

    #[test]
    fn each_part_of_an_edit_goes_back_alone() {
        let new = APPROVED.replace("a == 1", "a == 7").replace("b == 2", "b >= 2");
        let found = changes(&sources(APPROVED), &sources(&new));
        let texts: Vec<_> = found.iter().map(|c| (&*c.approved, &*c.here)).collect();
        assert_eq!(texts, [("1", "7"), ("==", ">=")]);
        assert_eq!(undone(&new, &found[0]), APPROVED.replace("b == 2", "b >= 2"));
        assert_eq!(undone(&new, &found[1]), APPROVED.replace("a == 1", "a == 7"));
    }

    #[test]
    fn a_new_row_an_indent_and_a_lost_declaration_are_changes() {
        let row = APPROVED.replace("  _ ->", "  b == 9 -> True\n  _ ->");
        let found = changes(&sources(APPROVED), &sources(&row));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].kind, found[0].approved.as_str()), ("changed", ""));
        assert_eq!(undone(&row, &found[0]), APPROVED);
        let lines = rows("rule", &row, &[found[0].fresh.clone()]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].here, "b == 9 -> True");
        assert_eq!(undone(&row, &lines[0]), APPROVED);

        let deeper = APPROVED.replace("  _ ->", "    _ ->");
        assert_eq!(changes(&sources(APPROVED), &sources(&deeper)).len(), 1);

        // A new row and a lost condition in the next row are two changes.
        let both = APPROVED.replace("  a == 1 && b", "  a == 9 -> True\n  b");
        let found = changes(&sources(APPROVED), &sources(&both));
        let texts: Vec<_> = found.iter().map(|c| (&*c.approved, &*c.here)).collect();
        assert_eq!(texts, [("", "a == 9 -> True"), ("a == 1 &&", "")]);
        assert_eq!(undone(&both, &found[0]), APPROVED.replace("a == 1 && b", "b"));
        assert_eq!(undone(&both, &found[1]), APPROVED.replace("  a == 1", "  a == 9 -> True\n  a == 1"));

        let shorter = APPROVED.replace("\nother x = x\n", "");
        let found = changes(&sources(APPROVED), &sources(&shorter));
        assert_eq!((found[0].kind, found[0].approved.as_str()), ("removed", "other x = x"));
        let added = changes(&sources(&shorter), &sources(APPROVED));
        assert_eq!((added[0].kind, added[0].here.as_str()), ("added", "other x = x"));
        assert!(added[0].undo.is_empty());
    }
}
