//! Read the body of a refused equation the way its author meant it, and write it in the
//! rows of Aiv. This runs after a refusal only. The caller parses the result again
//! and drops it if anything is still wrong.
use super::{Spanned, Token, declarations, scan};
use aiv_core::parse::lexer::string_to_keyword;
use std::ops::Range;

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

fn ends(token: &Token) -> bool {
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

fn starts(token: &Token) -> bool {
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

    fn body(&self, range: Range<usize>) -> Option<Body> {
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
        if range.is_empty() {
            return None;
        }
        // The last expression is the result, so `return` says nothing.
        if word(&self.tokens[range.start]) == "return" && range.len() > 1 {
            range = self.trim(range.start + 1..range.end);
        }
        match &self.tokens[range.start].1 {
            Let => self.bindings(range),
            // `y = x + 1` beside the header or an arrow.
            Name { .. } | DiscardName { .. }
                if matches!(self.tokens.get(range.start + 1), Some((_, Equal, _)))
                    && !self.compares(range.start + 1) =>
            {
                self.bindings(range)
            }
            If => self.choice(range),
            Case => self.case(range),
            Name { name }
                if matches!(name.as_str(), "match" | "switch")
                    && self.seam(range.start, range.start + 1) =>
            {
                self.case(range)
            }
            _ if self
                .find(range.clone(), |i| self.tokens[i].1 == RArrow)
                .is_some() =>
            {
                self.rows(range)
            }
            _ => self.expression(range).map(Body::Expression),
        }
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

    /// `x = 1 -> "a"` compares. It binds nothing.
    fn compares(&self, equal: usize) -> bool {
        use Token::*;
        let next = self.find(equal..self.tokens.len(), |i| {
            matches!(self.tokens[i].1, NewLine | RArrow) || word(&self.tokens[i]) == "then"
        });
        next.is_some_and(|i| self.tokens[i].1 != NewLine)
    }

    fn bindings(&self, range: Range<usize>) -> Option<Body> {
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
        let value = self.body(equal + 1..end)?;
        let (mut bindings, last) = match self.body(end..range.end)? {
            Body::Bindings(bindings, last) => (bindings, last),
            last => (vec![], Box::new(last)),
        };
        bindings.insert(0, (name, value));
        Some(Body::Bindings(bindings, last))
    }

    /// `if a then b else c`, or with braces.
    fn choice(&self, range: Range<usize>) -> Option<Body> {
        use Token::*;
        let then = self.find(range.start + 1..range.end, |i| {
            word(&self.tokens[i]) == "then" || self.tokens[i].1 == LeftBrace
        })?;
        let condition = self.expression(range.start + 1..then)?;
        let from = then + usize::from(self.tokens[then].1 != LeftBrace);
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
        let other = other?;
        let mut rows = vec![(Some(condition), self.body(from..other)?)];
        match self.body(other + 1..range.end)? {
            Body::Conditions(more) => rows.extend(more),
            last => rows.push((None, last)),
        }
        Some(Body::Conditions(rows))
    }

    fn case(&self, range: Range<usize>) -> Option<Body> {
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
            found.push((pattern, self.body(result)?));
        }
        Some(Body::Case(subject, found))
    }

    /// A pattern with its guard.
    fn pattern(&self, range: Range<usize>) -> Option<Text> {
        let mut range = self.trim(range);
        if !range.is_empty() && self.tokens[range.start].1 == Token::Vbar {
            range = self.trim(range.start + 1..range.end);
        }
        match self.find(range.clone(), |i| self.tokens[i].1 == Token::If) {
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

    fn rows(&self, range: Range<usize>) -> Option<Body> {
        use Token::*;
        let whole = range.clone();
        let mut items = self.items(range)?;
        // A binding between two conditions serves the rows below it only.
        let binding = |i: usize| {
            let (head, row) = &items[i];
            head.is_none() && self.tokens[self.trim(row.clone()).start].1 == Let
        };
        let binding = (1..items.len()).find(|i| binding(*i));
        let below = binding.map(|i| items[i].1.start);
        items.truncate(binding.unwrap_or(items.len()));
        let below = match below {
            Some(start) => Some(self.body(start..whole.end)?),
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
            for (head, result) in items {
                arms.push((self.pattern(head?)?, self.body(result)?));
            }
            return Some(Body::Case((*only).to_owned(), arms));
        }
        let mut rows = Vec::new();
        for (i, (head, result)) in items.into_iter().enumerate() {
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
            let mut condition = match head.filter(|_| !fallback) {
                Some(head) => Some(self.expression(head)?),
                None => None,
            };
            let mut body = self.body(result)?;
            // `a -> b -> c` can only mean that both must hold.
            if let (Some(outer), Body::Conditions(inner)) = (&mut condition, &mut body)
                && let [(Some(also), only), (None, Body::Expression(rest))] = inner.as_mut_slice()
                && rest == OPEN
            {
                let grouped = |text: &str| match text.contains("||") {
                    true => format!("({text})"),
                    false => text.to_owned(),
                };
                *outer = format!("{} && {}", grouped(outer), grouped(also));
                body = std::mem::replace(only, Body::Expression(Text::new()));
            }
            rows.push((condition, body));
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

/// Whether the rows of an equation say what its author wrote, only in another layout. The
/// words and signs are the same and every row that stood apart still does. With one level of
/// rows nothing but the layout decides where a row belongs.
pub(super) fn same(from: &str, to: &str) -> bool {
    use Token::*;
    let (Ok(mut from), Ok(to)) = (scan("", from), scan("", to)) else {
        return false;
    };
    let start = from.iter().position(|t| t.1 != NewLine);
    from.drain(..start.unwrap_or(0));
    let count = |select: fn(&Token) -> bool| to.iter().filter(|t| select(&t.1)).count();
    let cases = count(|t| *t == Case);
    if cases > 1 || cases == 1 && count(|t| *t == Equal) > 0 {
        return false;
    }
    if cases == 0 && from.iter().any(|t| t.1 == If) {
        let one_row = !from.iter().any(|t| t.1 == NewLine);
        return one_row && choice(&from) == choice(&to);
    }
    // Braces around the whole body say nothing.
    while let [(_, LeftBrace, _), .., (_, RightBrace, _)] = from.as_slice() {
        let mut depth = 0;
        let close = from.iter().position(|t| {
            depth += i32::from(t.1 == LeftBrace) - i32::from(t.1 == RightBrace);
            depth == 0
        });
        if close != Some(from.len() - 1) {
            break;
        }
        from = from[1..from.len() - 1].to_vec();
    }
    let (from, to) = (plain(&from), plain(&to));
    let mut from = from.iter().peekable();
    for token in to {
        match from.next_if(|next| **next == token) {
            Some(_) => {}
            None if token == NewLine => {}
            None => return false,
        }
    }
    from.next().is_none()
}

/// The conditions and results of `if a then b else c`, or of the rows that say the same.
fn choice(tokens: &[Spanned]) -> Vec<Token> {
    use Token::*;
    let mut objects = Vec::new();
    let mut found: Vec<Token> = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let kept = match &token.1 {
            LeftBrace => {
                objects.push(i > 0 && tokens[i - 1].1 == Hash);
                objects.last() == Some(&true)
            }
            RightBrace => objects.pop() == Some(true),
            NewLine | If | Else | RArrow => false,
            DiscardName { .. } => !matches!(tokens.get(i + 1), Some((_, RArrow, _))),
            _ => word(token) != "then",
        };
        if kept {
            found.push(token.1.clone());
        }
    }
    found
}

/// The words and signs that decide what an equation does, and a `NewLine` where one row ends
/// and another starts.
fn plain(tokens: &[Spanned]) -> Vec<Token> {
    use Token::*;
    let next = |i: usize| tokens[i + 1..].iter().find(|t| t.1 != NewLine);
    let mut found: Vec<Token> = Vec::new();
    let mut depth = 0usize;
    // A chain writes its pipe once, and its stages take no empty parentheses.
    let mut piped = false;
    let mut skip = 0;
    for (i, token) in tokens.iter().enumerate() {
        if i < skip {
            continue;
        }
        let closes = |t: &Token| matches!(t, RightParen | RightSquare | RightBrace);
        match &token.1 {
            LeftParen if piped && depth == 0 && next(i).is_some_and(|t| t.1 == RightParen) => {
                skip = i + 2;
                continue;
            }
            LeftParen | LeftSquare | LeftBrace => depth += 1,
            token if closes(token) => depth = depth.saturating_sub(1),
            _ => {}
        }
        let kept = match &token.1 {
            NewLine => {
                let apart = depth == 0 && next(i).is_some_and(|t| !continues(t));
                let apart = apart && found.last().is_some_and(ends);
                piped &= !apart;
                apart
            }
            Let => false,
            Comma => next(i).is_some_and(|t| !closes(&t.1)) || !found.last().is_some_and(ends),
            Pipe if depth == 0 => !std::mem::replace(&mut piped, true),
            Equal | RArrow if depth == 0 => {
                piped = false;
                true
            }
            _ => true,
        };
        if kept {
            found.push(token.1.clone());
        }
    }
    found
}

/// The equation that holds this offset, in the rows of Aiv.
pub(super) fn rewrite(source: &str, at: usize) -> Option<(Range<usize>, Text)> {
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
    let reader = Reader {
        source,
        tokens: line,
        partner,
        parameters: parameters.collect(),
    };
    let body = reader.body(equal + 1..line.len())?;
    let range = line[equal].2 as usize..line[line.len() - 1].2 as usize;
    let text = equation(body)?;
    (source[range.clone()] != *text).then_some((range, text))
}
