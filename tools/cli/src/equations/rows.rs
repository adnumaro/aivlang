//! Read the body of a refused equation the way its author meant it, and write it in the
//! rows of Aiv. This runs after a refusal only. The caller parses the result again
//! and drops it if anything is still wrong.
use super::{Spanned, Token, declarations, scan};
use aiv_core::parse::lexer::string_to_keyword;
use std::{collections::BTreeSet, ops::Range};

type Text = std::string::String;

/// What the author must decide.
const OPEN: &str = "?";

enum Body {
    Expression(Text),
    Bindings(Vec<(Text, Body)>, Box<Body>),
    /// Each condition and its result. The last one has no condition.
    Conditions(Vec<(Option<Text>, Body)>),
    Case(Text, Vec<(Text, Body)>),
}

struct Reader<'a> {
    source: &'a str,
    tokens: &'a [Spanned],
    /// The closing delimiter of each opening one.
    partner: Vec<Option<usize>>,
    /// The parameters of the equation.
    parameters: Vec<&'a str>,
}

fn word<'a>(token: &'a Spanned) -> &'a str {
    match &token.1 {
        Token::Name { name } => name,
        _ => "",
    }
}

pub(super) fn ends(token: &Token) -> bool {
    use Token::*;
    matches!(
        token,
        Name { .. }
            | UpName { .. }
            | DiscardName { .. }
            | Int { .. }
            | Float { .. }
            | String { .. }
            | RightParen
            | RightSquare
            | RightBrace
            | Todo
    )
}

pub(super) fn starts(token: &Token) -> bool {
    use Token::*;
    matches!(
        token,
        Name { .. }
            | UpName { .. }
            | DiscardName { .. }
            | Int { .. }
            | Float { .. }
            | String { .. }
            | LeftParen
            | LeftSquare
            | Hash
            | Bang
            | Case
            | If
            | Let
            | Todo
    )
}

/// A row that starts with one of these continues the row above it.
fn continues(token: &Spanned) -> bool {
    use Token::*;
    matches!(
        token.1,
        Pipe | Concatenate
            | Plus
            | Star
            | Slash
            | Percent
            | AmperAmper
            | VbarVbar
            | EqualEqual
            | NotEqual
            | Less
            | LessEqual
            | Greater
            | GreaterEqual
            | RArrow
            | RightParen
            | RightSquare
            | RightBrace
            | Comma
            | Dot
            | Else
    ) || matches!(word(token), "or" | "and" | "then")
}

impl<'a> Reader<'a> {
    fn trim(&self, mut range: Range<usize>) -> Range<usize> {
        while range.start < range.end && self.tokens[range.start].1 == Token::NewLine {
            range.start += 1;
        }
        while range.start < range.end && self.tokens[range.end - 1].1 == Token::NewLine {
            range.end -= 1;
        }
        range
    }

    /// The next token at the same depth.
    fn step(&self, i: usize) -> usize {
        self.partner[i].map_or(i + 1, |close| close + 1)
    }

    /// The first token at the depth of the range that `select` accepts.
    fn find(&self, range: Range<usize>, select: impl Fn(usize) -> bool) -> Option<usize> {
        let mut i = range.start;
        while i < range.end {
            if select(i) {
                return Some(i);
            }
            i = self.step(i);
        }
        None
    }

    fn first_in_row(&self, i: usize) -> bool {
        i == 0 || self.tokens[i - 1].1 == Token::NewLine
    }

    fn column(&self, i: usize) -> usize {
        let before = &self.source[..self.tokens[i].0 as usize];
        before.rsplit(['\n', '\r']).next().map_or(0, str::len)
    }

    /// Two values side by side have no meaning, so one row ends between them.
    fn seam(&self, start: usize, i: usize) -> bool {
        use Token::*;
        if i <= start {
            return false;
        }
        let (before, token) = (&self.tokens[i - 1], &self.tokens[i]);
        let touching = before.2 == token.0;
        let glued = touching && matches!(token.1, LeftParen | LeftSquare | String { .. });
        let operator = |t: &Spanned| matches!(word(t), "or" | "and" | "not" | "then");
        ends(&before.1) && starts(&token.1) && !glued && !operator(before) && !operator(token)
    }

    /// One expression on one row.
    fn expression(&self, range: Range<usize>) -> Option<Text> {
        use Token::*;
        let range = self.trim(range);
        if range.is_empty() {
            return None;
        }
        let mut piped = false;
        let mut i = range.start;
        while i < range.end {
            match self.tokens[i].1 {
                Equal if self.compares(i) => {}
                RArrow | Let | If | Else | Case | Equal => return None,
                Pipe => piped = true,
                _ if !piped && self.seam(range.start, i) => return None,
                _ => {}
            }
            i = self.step(i);
        }
        let mut out = Text::new();
        // The braces of a record in another language, as in Order { id: "a" }.
        let mut records: Vec<usize> = Vec::new();
        let mut pipes = 0;
        // The kind of each open delimiter. An object needs a comma after each field.
        let mut open: Vec<bool> = Vec::new();
        let mut previous: Option<usize> = None;
        let mut skip = range.start;
        // Where the operand of a `not` ends, if it needs parentheses.
        let mut negated: Vec<usize> = Vec::new();
        let last = range.end;
        for i in range {
            let token = &self.tokens[i];
            if token.1 == NewLine || i < skip {
                continue;
            }
            while negated.last() == Some(&i) {
                negated.pop();
                out.push(')');
            }
            // A stage without extra arguments needs no parentheses.
            if pipes > 0 && open.is_empty() && self.partner[i] == Some(i + 1) {
                skip = i + 2;
                continue;
            }
            let before = previous.map(|p| &self.tokens[p]);
            let record = match (token.1 == LeftBrace && self.record(i), records.last()) {
                (true, _) => Some('('),
                (_, Some(end)) if *end == i => Some(')'),
                _ => None,
            };
            if let Some(sign) = record {
                match sign {
                    '(' => records.push(self.partner[i]?),
                    _ => _ = records.pop(),
                }
                if sign == ')' && out.ends_with(',') {
                    out.pop();
                }
                out.push(sign);
                // What follows an opening parenthesis has no space before it.
                previous = (sign == ')').then_some(i);
                continue;
            }
            // `store::find` is `store.find`, and `Stage::Paid` is `Paid`.
            if token.1 == Colon && matches!(self.tokens.get(i + 1), Some((_, Colon, _))) {
                match (before.map(|t| &t.1), self.tokens.get(i + 2).map(|t| &t.1)) {
                    (Some(Name { .. }), Some(Name { .. } | UpName { .. })) => out.push('.'),
                    (Some(UpName { name }), Some(UpName { .. })) => {
                        out.truncate(out.len() - name.len());
                    }
                    _ => return None,
                }
                skip = i + 2;
                previous = None;
                continue;
            }
            let closing = matches!(token.1, RightParen | RightSquare | RightBrace);
            let broken = previous.is_some_and(|p| self.tokens[p..i].iter().any(|t| t.1 == NewLine));
            if closing && out.ends_with(',') {
                out.pop();
            }
            if token.1 == Pipe && open.is_empty() {
                pipes += 1;
                if pipes > 1 {
                    continue;
                }
            }
            if let Some(before) = before {
                let field = open.last() == Some(&true)
                    && broken
                    && ends(&before.1)
                    && matches!(self.tokens.get(i + 1), Some((_, Colon, _)));
                if field {
                    out.push(',');
                }
                let opened = matches!(before.1, LeftParen | LeftSquare | LeftBrace);
                let space = match broken {
                    true => !(opened || closing || matches!(token.1, Comma | Dot)),
                    false => before.2 < token.0 && !(closing && out.ends_with(['(', '[', '{'])),
                };
                if space && !out.ends_with(' ') && !field {
                    out.push(' ');
                }
            }
            match token.1 {
                LeftBrace => open.push(before.is_some_and(|t| t.1 == Hash)),
                LeftParen | LeftSquare => open.push(false),
                RightParen | RightSquare | RightBrace => {
                    open.pop();
                }
                _ => {}
            }
            let operand = before.is_some_and(|t| ends(&t.1));
            if token.1 == Equal && open.is_empty() && self.compares(i) {
                out.push_str("==");
                previous = Some(i);
                continue;
            }
            match word(token) {
                "or" if operand => out.push_str("||"),
                "and" if operand => out.push_str("&&"),
                "not" if !operand => {
                    // `not x == 1` denies the comparison, and `!x == 1` would deny x.
                    let end = self
                        .find(i + 1..last, |i| {
                            let t = &self.tokens[i];
                            matches!(
                                t.1,
                                AmperAmper
                                    | VbarVbar
                                    | Comma
                                    | RightParen
                                    | RightSquare
                                    | RightBrace
                            ) || matches!(word(t), "and" | "or")
                        })
                        .unwrap_or(last);
                    let wide = self
                        .find(i + 1..end, |i| {
                            continues(&self.tokens[i]) && !matches!(self.tokens[i].1, Dot)
                                || self.tokens[i].1 == Minus
                        })
                        .is_some();
                    out.push('!');
                    if wide {
                        out.push('(');
                        negated.push(end);
                    }
                    // The operand follows without a space.
                    previous = None;
                    continue;
                }
                _ => out.push_str(&self.source[token.0 as usize..token.2 as usize]),
            }
            previous = Some(i);
        }
        out.extend(negated.iter().map(|_| ')'));
        Some(out)
    }

    /// The same range without the braces around all of it.
    fn unbraced(&self, range: Range<usize>) -> Range<usize> {
        use Token::*;
        let mut range = self.trim(range);
        let object = |i: usize| i > 0 && self.tokens[i - 1].1 == Hash;
        while !range.is_empty()
            && self.tokens[range.start].1 == LeftBrace
            && !object(range.start)
            && self.partner[range.start] == Some(range.end - 1)
        {
            range = self.trim(range.start + 1..range.end - 1);
        }
        range
    }

    /// `last` tells that the equation ends with this value.
    fn body(&self, range: Range<usize>, last: bool) -> Option<Body> {
        use Token::*;
        let mut range = self.unbraced(range);
        if range.is_empty() {
            return None;
        }
        // The equation gives its last value, so `return` says nothing there. Before that it
        // would leave out the rest.
        if word(&self.tokens[range.start]) == "return" && range.len() > 1 {
            if !last {
                return None;
            }
            range = self.trim(range.start + 1..range.end);
        }
        match &self.tokens[range.start].1 {
            Let => self.bindings(range, last),
            // `y = x + 1` beside the header or an arrow.
            Name { .. } | DiscardName { .. }
                if matches!(self.tokens.get(range.start + 1), Some((_, Equal, _)))
                    && !self.compares(range.start + 1) =>
            {
                self.bindings(range, last)
            }
            // `if x > 1 -> "a"` is a row with a word too much.
            If if self.row_arrow(range.clone()) => self.rows(range, last),
            If => self.choice(range, last, last),
            Case => self.case(range, last),
            Name { name }
                if matches!(name.as_str(), "match" | "switch")
                    && self.seam(range.start, range.start + 1) =>
            {
                self.case(range, last)
            }
            _ if self
                .find(range.clone(), |i| self.tokens[i].1 == RArrow)
                .is_some() =>
            {
                self.rows(range, last)
            }
            _ => match self.ternary(range.clone(), last) {
                Some(body) => Some(body),
                None => self.expression(range).map(Body::Expression),
            },
        }
    }

    /// Whether the first row has an arrow after its `if`, and no `then`.
    fn row_arrow(&self, range: Range<usize>) -> bool {
        use Token::*;
        let end = self.find(range, |i| {
            matches!(self.tokens[i].1, RArrow | NewLine | LeftBrace)
                || word(&self.tokens[i]) == "then"
        });
        end.is_some_and(|i| self.tokens[i].1 == RArrow)
    }

    /// `a ? b : c`. A `?` after a value is no hole.
    fn ternary(&self, range: Range<usize>, last: bool) -> Option<Body> {
        use Token::*;
        let sign = self.find(range.clone(), |i| self.tokens[i].1 == Todo)?;
        let value = sign > range.start && ends(&self.tokens[sign - 1].1);
        let other = self.find(sign + 1..range.end, |i| self.tokens[i].1 == Colon)?;
        let condition = self.expression(range.start..sign).filter(|_| value)?;
        let first = self.expression(sign + 1..other)?;
        let mut rows = vec![(Some(condition), Body::Expression(first))];
        match self.body(other + 1..range.end, last)? {
            Body::Conditions(more) => rows.extend(more),
            last => rows.push((None, last)),
        }
        Some(Body::Conditions(rows))
    }

    /// Whether this brace opens the fields of a constructor.
    fn record(&self, open: usize) -> bool {
        use Token::*;
        let named = open > 0 && matches!(self.tokens[open - 1].1, UpName { .. });
        let inside = self.tokens.get(open + 1..open + 3);
        let field = matches!(
            inside,
            Some([(_, Name { .. }, _), (_, Colon | Comma | RightBrace, _)])
        );
        named && field && self.partner[open].is_some()
    }

    /// `x = 1 -> "a"` compares. It binds nothing. In `x = f(1) [x] Error(Nil) -> []` another
    /// value starts before the arrow, which belongs to the next row of a case around this one.
    fn compares(&self, equal: usize) -> bool {
        use Token::*;
        let arrow = |i: usize| self.tokens[i].1 == RArrow || word(&self.tokens[i]) == "then";
        // After a name it can be an argument, as in `x = f y -> "a"`.
        let value = |i: usize| {
            self.seam(equal + 1, i) && !matches!(self.tokens[i - 1].1, Name { .. })
        };
        let next = self.find(equal..self.tokens.len(), |i| {
            self.tokens[i].1 == NewLine || arrow(i) || value(i)
        });
        next.is_some_and(arrow)
    }

    fn bindings(&self, range: Range<usize>, last: bool) -> Option<Body> {
        use Token::*;
        let start = range.start;
        let equal = self.find(start..range.end, |i| self.tokens[i].1 == Equal)?;
        let first = start + usize::from(self.tokens[start].1 == Let);
        // The type of a binding is inferred.
        let name = match &self.tokens[first..equal] {
            [(_, Name { name }, _), (_, Colon | UpName { .. }, _), ..] => name.to_string(),
            _ => self.expression(first..equal)?,
        };
        let column = match self.first_in_row(start) {
            true => self.column(start),
            false => usize::MAX,
        };
        let end = self.find(equal + 1..range.end, |i| {
            let next = self.trim(i..range.end);
            let filled = !self.trim(equal + 1..i).is_empty();
            self.tokens[i].1 == NewLine
                && filled
                && !next.is_empty()
                && !continues(&self.tokens[next.start])
                && self.column(next.start) <= column
        })?;
        let value = self.body(equal + 1..end, false)?;
        let (mut bindings, last) = match self.body(end..range.end, last)? {
            Body::Bindings(bindings, last) => (bindings, last),
            last => (vec![], Box::new(last)),
        };
        bindings.insert(0, (name, value));
        Some(Body::Bindings(bindings, last))
    }

    /// `if a then b else c`, or with braces. `leaves` tells that every branch before this one
    /// ends with a `return`, so the rest of the body can stand for the `else`.
    fn choice(&self, range: Range<usize>, last: bool, leaves: bool) -> Option<Body> {
        use Token::*;
        let then = self.find(range.start + 1..range.end, |i| {
            matches!(word(&self.tokens[i]), "then" | "return")
                || self.tokens[i].1 == LeftBrace
                || self.starts_block(i)
        })?;
        let condition = self.expression(range.start + 1..then)?;
        let from = then + usize::from(word(&self.tokens[then]) == "then");
        let mut nested = 0;
        let mut other = None;
        let mut i = from;
        while i < range.end {
            match self.tokens[i].1 {
                If => nested += 1,
                Else if nested == 0 => {
                    other = Some(i);
                    break;
                }
                // `else if` continues the same choice.
                Else if !matches!(self.tokens.get(i + 1), Some((_, If, _))) => nested -= 1,
                Else => nested -= 1,
                _ => {}
            }
            i = self.step(i);
        }
        let end = match other {
            Some(other) => other,
            None => self.block(from..range.end)?,
        };
        let leaves = leaves && self.returns(from..end);
        let mut rows = vec![(Some(condition), self.body(from..end, last)?)];
        let rest = match other {
            // Only an `else` can take this value, or it would get lost.
            None if !leaves => return None,
            None => self.trim(end..range.end),
            Some(other) => other + 1..range.end,
        };
        let more = match self.tokens.get(rest.start).map(|t| &t.1) {
            Some(If) if !rest.is_empty() && !self.row_arrow(rest.clone()) => {
                self.choice(rest, last, leaves)?
            }
            _ => self.body(rest, last)?,
        };
        match more {
            Body::Conditions(more) => rows.extend(more),
            last => rows.push((None, last)),
        }
        Some(Body::Conditions(rows))
    }

    /// Whether the rows below this one hold the result of its `if`, without a word before them.
    fn starts_block(&self, i: usize) -> bool {
        let next = self.tokens[i..].iter().find(|t| t.1 != Token::NewLine);
        self.tokens[i].1 == Token::NewLine
            && next.is_some_and(|t| !continues(t) && t.1 != Token::LeftBrace)
    }

    /// The end of the block that starts here: its brace, or its first row without one.
    fn block(&self, range: Range<usize>) -> Option<usize> {
        if self.tokens[range.start].1 == Token::LeftBrace {
            return Some(self.partner[range.start]? + 1);
        }
        self.find(self.trim(range.clone()), |i| {
            let next = self.trim(i..range.end);
            self.tokens[i].1 == Token::NewLine
                && !next.is_empty()
                && !continues(&self.tokens[next.start])
        })
    }

    /// Whether the last row of a block starts with `return` and a value.
    fn returns(&self, range: Range<usize>) -> bool {
        let range = self.unbraced(range);
        let mut last = range.start;
        let mut i = range.start;
        while i < range.end {
            let token = &self.tokens[i];
            if self.first_in_row(i) && token.1 != Token::NewLine && !continues(token) {
                last = i;
            }
            i = self.step(i);
        }
        // Alone in its row it gives no value.
        let value = (last + 1..range.end).next().map(|i| &self.tokens[i].1);
        word(&self.tokens[last]) == "return" && value.is_some_and(|t| *t != Token::NewLine)
    }

    fn case(&self, range: Range<usize>, last: bool) -> Option<Body> {
        use Token::*;
        let start = range.start + 1;
        let end = self.find(start..range.end, |i| {
            matches!(self.tokens[i].1, NewLine)
                || self.tokens[i].1 == LeftBrace && self.tokens[i - 1].1 != Hash
                || matches!(word(&self.tokens[i]), "with" | "of")
                || self.seam(start, i)
        })?;
        let subject = self.expression(start..end)?;
        let mut arms = match self.tokens[end].1 {
            LeftBrace => end + 1..self.partner[end]?,
            Name { .. } if matches!(word(&self.tokens[end]), "with" | "of") => end + 1..range.end,
            _ => end..range.end,
        };
        // Nothing can follow the closing brace of a complete body.
        if self.tokens[end].1 == LeftBrace && !self.trim(arms.end + 1..range.end).is_empty() {
            return None;
        }
        arms = self.trim(arms);
        let mut found = Vec::new();
        for (pattern, result) in self.items(arms)? {
            let pattern = pattern?;
            let pattern = self.pattern(pattern)?;
            found.push((pattern, self.body(result, last)?));
        }
        Some(Body::Case(subject, found))
    }

    /// A pattern with its guard.
    fn pattern(&self, range: Range<usize>) -> Option<Text> {
        let mut range = self.trim(range);
        if !range.is_empty() && self.tokens[range.start].1 == Token::Vbar {
            range = self.trim(range.start + 1..range.end);
        }
        let guard = |i: usize| self.tokens[i].1 == Token::If || word(&self.tokens[i]) == "when";
        match self.find(range.clone(), guard) {
            Some(guard) => Some(format!(
                "{} if {}",
                self.expression(range.start..guard)?,
                self.expression(guard + 1..range.end)?
            )),
            None => self.expression(range),
        }
    }

    /// Split rows into what stands before the first arrow and what follows it.
    #[allow(clippy::type_complexity)]
    fn items(&self, range: Range<usize>) -> Option<Vec<(Option<Range<usize>>, Range<usize>)>> {
        use Token::*;
        let range = self.trim(range);
        let mut rows = Vec::new();
        let mut i = range.start;
        while i < range.end {
            let next = self.step(i);
            if i > range.start
                && self.first_in_row(i)
                && self.tokens[i].1 != NewLine
                && !continues(&self.tokens[i])
            {
                rows.push(i);
            }
            i = next;
        }
        let column = rows.iter().map(|i| self.column(*i)).min();
        // A first row that stands on its own sets the column.
        let column = match self.first_in_row(range.start) {
            true => Some(self.column(range.start)),
            false => column,
        };
        let mut cuts = vec![range.start];
        cuts.extend(rows.into_iter().filter(|i| Some(self.column(*i)) <= column));
        cuts.push(range.end);
        let mut items = Vec::new();
        for pair in cuts.windows(2) {
            let mut start = pair[0];
            loop {
                let row = self.trim(start..pair[1]);
                if row.is_empty() {
                    break;
                }
                let Some(arrow) = self.find(row.clone(), |i| self.tokens[i].1 == RArrow) else {
                    items.push((None, row));
                    break;
                };
                // Another row can follow on the same line.
                let later = self.find(arrow + 1..row.end, |i| self.tokens[i].1 == RArrow);
                let mut piped = false;
                let mut inner = false;
                let cut = later.and_then(|later| {
                    let mut i = arrow + 1;
                    while i < later {
                        piped |= self.tokens[i].1 == Pipe;
                        inner |= matches!(self.tokens[i].1, Case | If | NewLine);
                        let fallback =
                            matches!(self.tokens[i].1, DiscardName { .. }) && i + 1 == later;
                        // `a,b |> f` gives two inputs to one chain.
                        let input = || (i..later).any(|i| self.tokens[i].1 == Pipe);
                        let comma = self.tokens[i].1 == Comma && !input();
                        if !inner
                            && i > arrow + 1
                            && (comma || fallback || !piped && self.seam(arrow + 1, i))
                        {
                            return Some(i);
                        }
                        i = self.step(i);
                    }
                    None
                });
                // Stages stand side by side, so nothing tells where the next row starts.
                if later.is_some() && cut.is_none() && piped && !inner {
                    return None;
                }
                let mut end = self.trim(arrow + 1..cut.unwrap_or(row.end)).end;
                // A comma after each row, as in the match of another language.
                if end > arrow + 1 && self.tokens[end - 1].1 == Comma {
                    end -= 1;
                }
                items.push((Some(row.start..arrow), arrow + 1..end));
                match cut {
                    Some(cut) => start = cut + usize::from(self.tokens[cut].1 == Comma),
                    None => break,
                }
            }
        }
        Some(items)
    }

    fn rows(&self, range: Range<usize>, result: bool) -> Option<Body> {
        use Token::*;
        let whole = range.clone();
        let mut items = self.items(range)?;
        for (head, _) in &mut items {
            let Some(head) = head else { continue };
            // `if x > 1 -> "a"`, or `else if`.
            let starts = |i: usize| self.tokens[head.start..head.end].get(i).map(|t| &t.1);
            head.start += match (starts(0), starts(1)) {
                (Some(Else), Some(If)) => 2,
                (Some(If), _) => 1,
                _ => 0,
            };
        }
        // A binding between two conditions serves the rows below it only.
        let binding = |i: usize| {
            let (head, row) = &items[i];
            head.is_none() && self.tokens[self.trim(row.clone()).start].1 == Let
        };
        let binding = (1..items.len()).find(|i| binding(*i));
        let below = binding.map(|i| items[i].1.start);
        items.truncate(binding.unwrap_or(items.len()));
        let below = match below {
            Some(start) => Some(self.body(start..whole.end, result)?),
            None => None,
        };
        let last = items.len().checked_sub(1)?;
        // `[] -> …` and `Ok(x) -> …` are patterns. They lack their case.
        let pattern = |range: &Range<usize>| match &self.tokens[self.trim(range.clone())] {
            [(_, LeftSquare, _), ..] => true,
            [(_, UpName { name }, _), ..] => {
                !matches!(name.as_str(), "True" | "False")
                    && self
                        .find(range.clone(), |i| continues(&self.tokens[i]))
                        .is_none()
            }
            _ => false,
        };
        if items
            .iter()
            .any(|(head, _)| head.as_ref().is_some_and(pattern))
        {
            let [only] = self.parameters.as_slice() else {
                return None;
            };
            let mut arms = Vec::new();
            for (head, row) in items {
                arms.push((self.pattern(head?)?, self.body(row, result)?));
            }
            return Some(Body::Case((*only).to_owned(), arms));
        }
        let mut rows = Vec::new();
        for (i, (head, row)) in items.into_iter().enumerate() {
            let fallback = match &head {
                Some(head) => {
                    let head = &self.tokens[self.trim(head.clone())];
                    matches!(head, [(_, DiscardName { name }, _)] if name == "_")
                }
                None => true,
            };
            if fallback && (i != last || below.is_some()) {
                return None;
            }
            let condition = match head.filter(|_| !fallback) {
                Some(head) => Some(self.expression(head)?),
                None => None,
            };
            rows.push((condition, self.body(row, result)?));
        }
        if let Some(below) = below {
            rows.push((None, below));
        } else if rows
            .last()
            .is_some_and(|(condition, _)| condition.is_some())
        {
            // Only the author knows what the other cases mean.
            rows.push((None, Body::Expression(OPEN.into())));
        }
        (rows.len() > 1).then_some(Body::Conditions(rows))
    }
}

/// Conditions cannot stand inside a row, so ask each one with a case.
fn nested(mut rows: Vec<(Option<Text>, Body)>) -> Body {
    match rows.remove(0) {
        (None, last) => last,
        (Some(condition), result) => Body::Case(
            condition,
            vec![("True".into(), result), ("False".into(), nested(rows))],
        ),
    }
}

/// The text after `->`, for a row at this indentation.
fn result(body: Body, indent: usize) -> Option<Text> {
    match body {
        Body::Expression(text) => Some(format!(" {text}")),
        Body::Case(subject, arms) => Some(format!(" case {subject}{}", arms_at(arms, indent + 2)?)),
        Body::Conditions(rows) => result(nested(rows), indent),
        // Each binding below the arrow, and the value in the last row.
        Body::Bindings(bindings, last) => {
            let inside = indent + 2;
            let mut out = Text::new();
            for (name, value) in bindings {
                if matches!(value, Body::Bindings(..)) {
                    return None;
                }
                out += &format!("\n{}{name} ={}", " ".repeat(inside), result(value, inside)?);
            }
            let last = result(*last, inside)?;
            (!last.starts_with('\n'))
                .then(|| out + &format!("\n{}{}", " ".repeat(inside), last.trim_start()))
        }
    }
}

fn arms_at(arms: Vec<(Text, Body)>, indent: usize) -> Option<Text> {
    let mut out = Text::new();
    for (pattern, body) in arms {
        let body = result(body, indent)?;
        out += &format!("\n{}{pattern} ->{body}", " ".repeat(indent));
    }
    Some(out)
}

fn conditions(rows: Vec<(Option<Text>, Body)>) -> Option<Text> {
    let mut out = Text::new();
    for (condition, body) in rows {
        match (condition, body) {
            // The last row can hold the next decision.
            (None, Body::Conditions(more)) => out += &conditions(more)?,
            (condition, body) => {
                let condition = condition.unwrap_or_else(|| "_".into());
                out += &format!("\n  {condition} ->{}", result(body, 2)?);
            }
        }
    }
    Some(out)
}

fn equation(body: Body) -> Option<Text> {
    Some(match body {
        Body::Expression(text) => format!(" {text}"),
        Body::Case(subject, arms) => format!(" case {subject}{}", arms_at(arms, 2)?),
        Body::Conditions(rows) => conditions(rows)?,
        Body::Bindings(bindings, last) => {
            let mut out = Text::new();
            for (name, value) in bindings {
                out += &format!("\n  {name} ={}", result(value, 2)?);
            }
            out + &match *last {
                Body::Conditions(rows) => conditions(rows)?,
                last => format!("\n {}", result(last, 2)?),
            }
        }
    })
}

/// `r@last(null)` is `r@last`, and `r@moves([])` lists the items of `r@moves`.
pub(super) fn fallback(source: &str, at: usize) -> Option<(Range<usize>, Text)> {
    use Token::*;
    let tokens = scan("", source).ok()?;
    let open = tokens
        .iter()
        .position(|t| t.0 as usize == at && t.1 == LeftParen)?;
    // The path before the fallback, as in r@last@moves.
    let mut start = open.checked_sub(1)?;
    while start >= 2 && tokens[start - 1].1 == At {
        start -= 2;
    }
    let path = &source[tokens[start].0 as usize..tokens[open].0 as usize];
    let (close, text) = match &tokens[open + 1..] {
        [null, (_, RightParen, close), ..] if word(null) == "null" => (*close, path.to_owned()),
        [
            (_, LeftSquare, _),
            (_, RightSquare, _),
            (_, RightParen, close),
            ..,
        ] => (*close, format!("json.items({path})")),
        _ => return None,
    };
    Some((tokens[start].0 as usize..close as usize, text))
}

/// Whether the rows of an equation say what its author wrote, in another layout or with the
/// words of another language. Both have the same normal form, and every row that stood apart
/// still does. A name in `own` is a name of this module and no such word.
fn same(from: &str, to: &str, own: &BTreeSet<&str>) -> bool {
    use Token::*;
    let (Ok(written), Ok(to)) = (scan("", from), scan("", to)) else {
        return false;
    };
    let start = written.iter().position(|t| t.1 != NewLine).unwrap_or(0);
    let written = &written[start..];
    let choices = Plain::new(written, own, false).choices();
    // A decision inside a row becomes a case, which its author did not write.
    let cases = |tokens: &[Spanned]| tokens.iter().filter(|t| t.1 == Case).count();
    let answers = |t: &Spanned| matches!(&t.1, UpName { name } if name == "True");
    let inside = !choices && to.iter().any(answers) && !written.iter().any(answers);
    let (plain, closed) = Plain::new(written, own, choices).with(inside).read();
    let (mut found, _) = Plain::new(&to, own, choices).with(inside).read();
    // Without braces only the indentation says which case a row belongs to, or whether it
    // follows a name for a value.
    let open = !choices && closed < cases(&to);
    let mixed = choices && written.iter().any(|t| t.1 == RArrow);
    let nested = inside || mixed || open && (cases(&to) > 1 || found.contains(&Equal));
    if nested && !stepped(from, written) {
        return false;
    }
    // Rows with patterns lack the case on the only parameter.
    if let ([Case, Name { name }, ..], false) = (found.as_slice(), plain.first() == Some(&Case))
        && own.contains(name.as_str())
    {
        found.drain(..2);
    }
    let (mut plain, mut found) = (plain.iter().peekable(), found.iter().peekable());
    let rest = |t: &Token| matches!(t, DiscardName { name } if name == "_");
    // The last row can lack its `_ ->`. It has to stand under the others then, and a
    // comparison there can be a condition without its result.
    let compares = |t: &&Token| {
        let signs = matches!(t, EqualEqual | NotEqual | Less | LessEqual | Bang);
        signs || matches!(t, Greater | GreaterEqual | AmperAmper | VbarVbar)
    };
    let (mut row, mut bare) = (false, false);
    while let Some(token) = found.next() {
        match plain.next_if(|next| *next == token) {
            Some(_) => {}
            None if *token == NewLine => {}
            None if row && rest(token) && found.next_if_eq(&&RArrow).is_some() => {
                let last = || found.clone().take_while(|t| **t != NewLine);
                if last().any(|t| compares(&t)) && !last().any(|t| *t == RArrow) {
                    return false;
                }
                bare = true;
            }
            None => return false,
        }
        row = *token == NewLine;
    }
    plain.next().is_none() && (!bare || stepped(from, written))
}

/// Whether each row goes deeper than the one above it or back to the column of an earlier one,
/// so that its indentation says for certain what it belongs to.
fn stepped(source: &str, tokens: &[Spanned]) -> bool {
    use Token::*;
    // The rows between two delimiters have their own steps.
    let mut blocks: Vec<Vec<usize>> = vec![Vec::new()];
    for token in tokens {
        let row = source[..token.0 as usize].rsplit_once('\n');
        let row = row.map(|(_, row)| row).filter(|row| row.trim().is_empty());
        if let (Some(row), Some(open)) = (row, blocks.last_mut())
            && token.1 != NewLine
            && !continues(token)
        {
            let above = open.len();
            open.retain(|column| *column <= row.len());
            if open.last() != Some(&row.len()) {
                if open.len() < above || row.contains('\t') {
                    return false;
                }
                open.push(row.len());
            }
        }
        match token.1 {
            LeftParen | LeftSquare | LeftBrace => blocks.push(Vec::new()),
            RightParen | RightSquare | RightBrace => _ = blocks.pop(),
            _ => {}
        }
    }
    true
}

/// The words and signs that decide what an equation does, as Aiv writes them, and a
/// `NewLine` where one row ends and another starts.
struct Plain<'a> {
    tokens: &'a [Spanned],
    own: &'a BTreeSet<&'a str>,
    /// The author chooses with `if`, so every `case` on a condition says the same.
    choices: bool,
    /// The same without an `if`, for a decision inside a row.
    inside: bool,
    found: Vec<Token>,
    /// What closes each open delimiter. Braces that only hold rows close with nothing.
    open: Vec<Close>,
    /// An `if` before its result.
    asks: bool,
    /// The branch of an `if` ends here, and the next row can stand for its `else`.
    left: bool,
}

#[derive(PartialEq)]
enum Close {
    With(Token),
    /// The parentheses of `!(x == 1)`.
    Group,
    Rows,
    /// The rows of an `if`.
    Branch,
}

impl<'a> Plain<'a> {
    fn new(tokens: &'a [Spanned], own: &'a BTreeSet<&'a str>, choices: bool) -> Self {
        let (found, open) = (Vec::new(), Vec::new());
        Self {
            tokens,
            own,
            choices,
            inside: false,
            found,
            open,
            asks: false,
            left: false,
        }
    }

    fn with(self, inside: bool) -> Self {
        Self { inside, ..self }
    }

    /// The next token on this row or a later one.
    fn next(&self, i: usize) -> Option<usize> {
        let rest = self.tokens.get(i + 1..)?;
        Some(i + 1 + rest.iter().position(|t| t.1 != Token::NewLine)?)
    }

    fn is(&self, i: Option<usize>, token: &Token) -> bool {
        i.and_then(|i| self.tokens.get(i))
            .is_some_and(|t| t.1 == *token)
    }

    /// The word of another language here, unless it is a name of this module.
    fn word(&self, i: usize) -> &'a str {
        let word = word(&self.tokens[i]);
        if self.own.contains(word) { "" } else { word }
    }

    fn top(&self) -> bool {
        let rows = |close| matches!(close, &Close::Rows | &Close::Branch);
        self.open.iter().all(rows)
    }

    /// Whether an expression starts here.
    fn fresh(&self) -> bool {
        use Token::*;
        matches!(self.found.last(), None | Some(NewLine | Equal | RArrow))
    }

    fn operand(&self) -> bool {
        self.found.last().is_some_and(ends)
    }

    /// Whether this row goes on to a sign that ends a condition.
    fn condition(&self, i: usize) -> bool {
        use Token::*;
        let mut depth = 0usize;
        for (i, token) in self.tokens.iter().enumerate().skip(i) {
            match &token.1 {
                LeftParen | LeftSquare | LeftBrace => depth += 1,
                RightParen | RightSquare | RightBrace if depth == 0 => return false,
                RightParen | RightSquare | RightBrace => depth -= 1,
                NewLine if depth == 0 => return false,
                RArrow | Todo if depth == 0 => return true,
                Name { .. } if depth == 0 && self.word(i) == "then" => return true,
                _ => {}
            }
        }
        false
    }

    /// Whether a chain starts before the next arrow, as in `a, b |> f`.
    fn fed(&self, i: usize) -> bool {
        use Token::*;
        let row = self.tokens[i..].iter();
        let mut row = row.take_while(|t| !matches!(t.1, RArrow | NewLine));
        row.any(|t| t.1 == Pipe)
    }

    /// Whether the author chooses with `if` or with `a ? b : c`.
    fn choices(&self) -> bool {
        use Token::*;
        let start = |i: usize| {
            let before = self.tokens[..i].iter().rfind(|t| t.1 != NewLine);
            let row = i > 0 && self.tokens[i - 1].1 == NewLine;
            row || before.is_none_or(|t| matches!(t.1, Equal | RArrow | Else | LeftBrace))
                || before.is_some_and(|t| word(t) == "then")
        };
        let ternary = |i: usize| i > 0 && ends(&self.tokens[i - 1].1) && self.condition(i);
        let mut all = self.tokens.iter().enumerate();
        all.any(|(i, t)| t.1 == If && start(i) || t.1 == Todo && ternary(i))
    }

    /// The normal form, and how many cases hold their rows in braces.
    fn read(mut self) -> (Vec<Token>, usize) {
        use Token::*;
        let fallback = || DiscardName { name: "_".into() };
        let mut closed = 0;
        let mut skip = 0;
        // A chain writes its pipe once, and its stages take no empty parentheses.
        let mut piped = false;
        // A `case` before its rows, and an `else` before its `if`.
        let (mut subject, mut again) = (false, false);
        for i in 0..self.tokens.len() {
            if i < skip {
                continue;
            }
            let next = self.next(i);
            let top = self.top();
            let closes =
                |i: usize| matches!(self.tokens[i].1, RightParen | RightSquare | RightBrace);
            // A condition of the author stands in a case that the Kit wrote.
            let answer = |i: usize| {
                let yes = match &self.tokens[i].1 {
                    UpName { name } if name == "True" => true,
                    UpName { name } if name == "False" => false,
                    _ => return None,
                };
                let row = self.choices || self.inside;
                (row && self.is(Some(i + 1), &RArrow)).then_some(yes)
            };
            let kept = match &self.tokens[i].1 {
                NewLine if self.asks && top => {
                    // The condition ends with its row, unless a brace or a word follows.
                    let ends = next.is_some_and(|i| {
                        !continues(&self.tokens[i]) && self.tokens[i].1 != LeftBrace
                    });
                    self.asks = !ends;
                    self.left = next.is_some_and(|i| ends && self.word(i) == "return");
                    ends.then_some(RArrow)
                }
                NewLine => {
                    let apart =
                        top && next.is_some_and(|i| {
                            !continues(&self.tokens[i]) && answer(i) != Some(true)
                        }) && self.operand();
                    piped &= !apart;
                    if apart && std::mem::take(&mut self.left) {
                        // What follows is the next condition, or what the other cases give.
                        again = self.is(next, &If);
                        if !again && !next.is_some_and(|i| self.condition(i)) {
                            self.found.extend([fallback(), RArrow]);
                        }
                        continue;
                    }
                    apart.then_some(NewLine)
                }
                Let => None,
                LeftBrace => {
                    let before = i.checked_sub(1).map(|i| &self.tokens[i].1);
                    let inside = self.tokens.get(i + 1..i + 3);
                    let field = matches!(
                        inside,
                        Some([(_, Name { .. }, _), (_, Colon | Comma | RightBrace, _)])
                    );
                    match before {
                        Some(Hash) => {
                            self.open.push(Close::With(RightBrace));
                            Some(LeftBrace)
                        }
                        Some(UpName { .. }) if field => {
                            self.open.push(Close::With(RightParen));
                            Some(LeftParen)
                        }
                        _ if self.asks && top => {
                            self.asks = false;
                            self.open.push(Close::Branch);
                            Some(RArrow)
                        }
                        _ if top && (subject || self.fresh()) => {
                            closed += usize::from(subject);
                            subject = false;
                            self.open.push(Close::Rows);
                            None
                        }
                        _ => {
                            self.open.push(Close::With(RightBrace));
                            Some(LeftBrace)
                        }
                    }
                }
                LeftParen if piped && top && self.is(next, &RightParen) => {
                    skip = i + 2;
                    continue;
                }
                LeftParen if self.found.last() == Some(&Bang) => {
                    self.open.push(Close::Group);
                    None
                }
                LeftParen => {
                    self.open.push(Close::With(RightParen));
                    Some(LeftParen)
                }
                LeftSquare => {
                    self.open.push(Close::With(RightSquare));
                    Some(LeftSquare)
                }
                RightParen | RightSquare | RightBrace => match self.open.pop() {
                    Some(Close::With(token)) => Some(token),
                    Some(Close::Branch) => {
                        self.left = true;
                        None
                    }
                    _ => None,
                },
                Comma => {
                    // A comma can also end a row, as in the match of another language.
                    let row = self.found.iter().rev().take_while(|t| **t != NewLine);
                    let block = i > 0 && self.tokens[i - 1].1 == RightBrace;
                    let result = top && (block || row.into_iter().any(|t| *t == RArrow));
                    let ends_row = next.is_none_or(|i| self.condition(i) && !self.fed(i));
                    let last = next.is_none_or(closes) && self.operand();
                    (!last && !(result && ends_row)).then_some(Comma)
                }
                Pipe if top => (!std::mem::replace(&mut piped, true)).then_some(Pipe),
                Equal if top => {
                    piped = false;
                    let bound = i.checked_sub(2).is_some_and(|i| self.tokens[i].1 == Let);
                    let compares = !bound && (self.asks || self.condition(i));
                    Some(if compares { EqualEqual } else { Equal })
                }
                RArrow if top => {
                    (piped, subject, self.asks) = (false, false, false);
                    Some(RArrow)
                }
                // `a ? b : c`
                Todo if self.choices && top && self.operand() => Some(RArrow),
                // `Stage::Paid` is `Paid`, and `store::find` is `store.find`.
                Colon if self.is(Some(i + 1), &Colon) => {
                    skip = i + 2;
                    match self.found.last() {
                        Some(UpName { .. }) => {
                            self.found.pop();
                            None
                        }
                        _ => Some(Dot),
                    }
                }
                Colon if self.choices && top => match self.condition(i) {
                    true => None,
                    false => {
                        self.found.push(fallback());
                        Some(RArrow)
                    }
                },
                If if self.fresh() || again => {
                    (self.asks, again) = (true, false);
                    None
                }
                // `match xs with`, and `| [] -> 0` in the rows below it.
                Vbar if matches!(self.found.last(), Some(NewLine)) => None,
                Else => {
                    self.left = false;
                    let block = next.filter(|i| self.tokens[*i].1 == LeftBrace);
                    let inner = block.and_then(|block| self.next(block));
                    if self.is(next, &If) {
                        again = true;
                    } else if self.is(inner, &If) {
                        again = true;
                        self.open.push(Close::Rows);
                        skip = inner.unwrap_or(skip);
                    } else {
                        self.found.push(fallback());
                        if !self.is(next, &RArrow) {
                            self.found.push(RArrow);
                        }
                    }
                    None
                }
                Case => {
                    subject = true;
                    (!self.choices && !(self.inside && self.asked(i))).then_some(Case)
                }
                UpName { .. } if answer(i).is_some() => (answer(i) == Some(false)).then(fallback),
                token @ Name { .. } => match self.word(i) {
                    "and" if self.operand() => Some(AmperAmper),
                    "or" if self.operand() => Some(VbarVbar),
                    "rem" if self.operand() => Some(Percent),
                    "not" if !self.operand() => Some(Bang),
                    "then" if self.asks => {
                        self.asks = false;
                        Some(RArrow)
                    }
                    "when" if top && self.operand() && self.condition(i) => Some(If),
                    "match" | "switch" if self.fresh() && self.seam(i) => {
                        subject = true;
                        Some(Case)
                    }
                    "with" | "of" if top && subject => {
                        subject = false;
                        None
                    }
                    // The reader takes it only from the last value of an equation.
                    "return" if self.asks && top => {
                        self.asks = false;
                        self.left = true;
                        Some(RArrow)
                    }
                    "return" if self.fresh() && self.seam(i) => {
                        let before = self.tokens[..i].iter().rfind(|t| t.1 != NewLine);
                        self.left |= before.is_some_and(|t| word(t) == "then");
                        None
                    }
                    _ => Some(token.clone()),
                },
                token => Some(token.clone()),
            };
            self.found.extend(kept);
        }
        (self.found, closed)
    }

    /// Whether a word stands before a value and calls nothing.
    fn seam(&self, i: usize) -> bool {
        let next = self.tokens.get(i + 1);
        next.is_some_and(|t| starts(&t.1) && (t.1 != Token::LeftParen || t.0 > self.tokens[i].2))
    }

    /// Whether the rows of this case answer with True or False.
    fn asked(&self, i: usize) -> bool {
        let row = self.tokens[i..].iter().position(|t| t.1 == Token::NewLine);
        let first = row.and_then(|row| self.next(i + row));
        first.is_some_and(|i| matches!(&self.tokens[i].1, Token::UpName { name } if name == "True"))
    }
}

/// The equation that holds this offset, in the rows of Aiv.
/// It also tells whether they say the same for certain.
pub(super) fn rewrite(source: &str, at: usize) -> Option<(Range<usize>, Text, bool)> {
    use Token::*;
    let tokens = scan("", source).ok()?;
    let lines = declarations(source, &tokens);
    let line = lines.iter().rev().find(|line| line[0].0 as usize <= at)?;
    let equal = line.iter().position(|t| t.1 == Equal)?;
    if !matches!(line[0].1, Name { .. }) && string_to_keyword(word(&line[0])).is_none() {
        return None;
    }
    let mut partner = vec![None; line.len()];
    let mut stack = Vec::new();
    for (i, token) in line.iter().enumerate() {
        match token.1 {
            LeftParen | LeftSquare | LeftBrace => stack.push(i),
            RightParen | RightSquare | RightBrace => partner[stack.pop()?] = Some(i),
            _ => {}
        }
    }
    if !stack.is_empty() {
        return None;
    }
    let header = line[1..equal].iter().take_while(|t| t.1 != Bang);
    let parameters = header.filter_map(|t| match &t.1 {
        Name { name } => Some(name.as_str()),
        _ => None,
    });
    let parameters: Vec<&str> = parameters.collect();
    let reader_parameters = parameters.clone();
    let reader = Reader {
        source,
        tokens: line,
        partner,
        parameters,
    };
    let body = reader.body(equal + 1..line.len(), true)?;
    let range = line[equal].2 as usize..line[line.len() - 1].2 as usize;
    let text = equation(body)?;
    let names = lines.iter().filter_map(|line| match &line[0].1 {
        Name { name } => Some(name.as_str()),
        _ => None,
    });
    let mut own: BTreeSet<&str> = names.collect();
    own.extend(&reader_parameters);
    let bound = line.windows(2).filter(|pair| pair[0].1 == Let);
    own.extend(bound.map(|pair| word(&pair[1])));
    // `Stage::Paid` is `Paid` only if this module declares it so.
    let kind = |t: &Spanned| matches!(t.1, UpName { .. });
    let paths = line.windows(4).filter(|path| {
        kind(&path[0]) && path[1].1 == Colon && path[2].1 == Colon && kind(&path[3])
    });
    let declared = |path: &[Spanned]| {
        let mut kinds = lines.iter().filter(|line| line[0].1 == path[0].1);
        kinds.any(|line| line.iter().any(|t| t.1 == path[3].1))
    };
    let sure = paths.into_iter().all(declared) && same(&source[range.clone()], &text, &own);
    (source[range.clone()] != *text).then_some((range, text, sure))
}
