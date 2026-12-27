//! An element with several parts of its own gets a row and a name. Inside another element its
//! brackets would close at the end of that row, together with all the others. So does any
//! element of a row that opens too many brackets at once, or closes too many at its end. What a
//! program does stays the same: the new row stands before the one that it comes from, in the
//! same equation and in the same row of a `case`.
use crate::{
    effects::{function_name, is_constructor},
    equations::{
        Spanned, Token,
        closers::{closes, closing},
        declaration, html, pipes, scan,
    },
    repair::{Edit, Why},
};
use aiv_core::ast::{
    TypedExpr, TypedModule,
    visit::{self, Visit},
};
use std::{collections::BTreeSet, ops::Range};

const WHY: &str = "A part that holds several parts, or that nests deep, has a row and a name.";
/// How many brackets a row of a view has open at once, and how many it closes at its end.
const DEEP: usize = 3;
const ENDS: usize = 2;
/// Words that are no keywords, and that a row still cannot have as its name.
const REFUSED: [&str; 5] = ["print", "trace", "else", "true", "false"];

/// Where the source writes a list with several parts, and where it names a function with an
/// effect.
struct Found<'a> {
    source: &'a str,
    effectful: &'a dyn Fn(&str) -> bool,
    lists: BTreeSet<usize>,
    /// The calls that give a part or a list of parts.
    calls: BTreeSet<usize>,
    effects: BTreeSet<usize>,
}

impl<'ast> Visit<'ast> for Found<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        let at = expr.location().start as usize;
        if let TypedExpr::List {
            elements,
            tail,
            type_,
            ..
        } = expr
            && elements.len() + usize::from(tail.is_some()) > 1
            && self.source[at..].starts_with('[')
            && html::is_list_of_parts(type_)
        {
            let _ = self.lists.insert(at);
        }
        if let TypedExpr::Call { fun, type_, .. } = expr
            && !is_constructor(fun)
            && html::gives_parts(type_)
        {
            let _ = self.calls.insert(fun.location().start as usize);
        }
        if function_name(expr).is_some_and(|name| (self.effectful)(&name)) {
            let _ = self.effects.insert(at);
        }
        visit::visit_typed_expr(self, expr);
    }
}

/// An element inside a row: the call with the list, and the calls around it that take nothing
/// else.
struct Element {
    whole: Range<usize>,
    inputs: Range<usize>,
    list: Range<usize>,
    /// From the inner one to the outer one.
    functions: Vec<Range<usize>>,
}

struct Row<'a> {
    found: &'a Found<'a>,
    source: &'a str,
    tokens: Vec<Spanned>,
    /// The names of the functions of the module, and those that this equation uses.
    shared: &'a BTreeSet<String>,
    taken: &'a mut BTreeSet<String>,
    rows: Vec<(String, String)>,
    /// What has a row of its own by now.
    out: Vec<Range<usize>>,
    kept: Vec<usize>,
}

impl Row<'_> {
    fn text(&self, own: &Range<usize>) -> &str {
        &self.source[self.at(own.start)..self.tokens[own.end - 1].2 as usize]
    }

    fn at(&self, i: usize) -> usize {
        self.tokens[i].0 as usize
    }

    fn closes(&self, open: usize) -> Option<usize> {
        let mut depth = 0usize;
        (open..self.tokens.len()).find(|i| {
            match &self.tokens[*i].1 {
                token if closing(token).is_some() => depth += 1,
                token if closes(token) => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0
        })
    }

    /// The function before this parenthesis, with its module.
    fn called(&self, open: usize) -> Option<Range<usize>> {
        let name = open.checked_sub(1)?;
        let called = matches!(self.tokens[name].1, Token::Name { .. })
            && self.tokens[name].2 == self.tokens[open].0
            && self.tokens[open].1 == Token::LeftParen;
        let module = name >= 2
            && self.tokens[name - 1].1 == Token::Dot
            && matches!(self.tokens[name - 2].1, Token::Name { .. });
        called.then(|| if module { name - 2..open } else { name..open })
    }

    /// The elements of these tokens that stand in no other one.
    fn elements(&self, own: Range<usize>) -> Vec<Element> {
        let mut open = Vec::new();
        let mut all: Vec<Element> = Vec::new();
        for i in own.clone() {
            let token = &self.tokens[i].1;
            if *token == Token::LeftSquare
                && self.found.lists.contains(&self.at(i))
                && let Some(call) = open.last().copied()
                && let Some(function) = self.called(call)
                && let (Some(list), Some(end)) = (self.closes(i), self.closes(call))
                && list + 1 == end
                && function.start >= own.start
            {
                let mut element = Element {
                    whole: function.start..end + 1,
                    inputs: call + 1..end,
                    list: i..end,
                    functions: vec![function],
                };
                // `html.li(html.div([a, b]))` goes as one.
                for around in open.iter().rev().skip(1) {
                    let Some(function) = self.called(*around) else {
                        break;
                    };
                    if around + 1 != element.whole.start
                        || self.closes(*around) != Some(element.whole.end)
                        || function.start < own.start
                    {
                        break;
                    }
                    element.whole = function.start..element.whole.end + 1;
                    element.functions.push(function);
                }
                all.push(element);
            }
            match token {
                token if closing(token).is_some() => open.push(i),
                token if closes(token) => drop(open.pop()),
                _ => {}
            }
        }
        let inside = |one: &Element, other: &Element| {
            other.whole.start <= one.whole.start
                && one.whole.end <= other.whole.end
                && one.whole != other.whole
        };
        let outer: Vec<bool> = all
            .iter()
            .map(|one| !all.iter().any(|other| inside(one, other)))
            .collect();
        let mut outer = outer.into_iter();
        all.retain(|_| outer.next().expect("one answer for each"));
        all
    }

    /// The outermost elements of a row where its brackets pile up.
    fn deep(&self, own: Range<usize>) -> Vec<Range<usize>> {
        let mut open = 0usize;
        let mut depths = Vec::new();
        for (_, token, _) in &self.tokens[own.clone()] {
            open += usize::from(closing(token).is_some());
            depths.push(open);
            open -= usize::from(closes(token)).min(open);
        }
        let last = self.tokens[own.clone()].iter().rev();
        let ends = match own.end == self.tokens.len() {
            true => last.take_while(|(_, token, _)| closes(token)).count(),
            // The function follows these values.
            false => 0,
        };
        // The stages of a chain are no parts of its values.
        let chain = (own.clone()).zip(&depths);
        let chain = chain
            .clone()
            .find(|(i, depth)| **depth == 0 && self.tokens[*i].1 == Token::Pipe);
        let values = own.start..chain.map_or(own.end, |(i, _)| i);
        let mut found = Vec::new();
        let mut i = values.start;
        while i < values.end {
            let call = self.called(i).filter(|name| {
                self.found.calls.contains(&self.at(name.start)) && name.start >= values.start
            });
            let Some((name, end)) = call.zip(self.closes(i)) else {
                i += 1;
                continue;
            };
            if name.start == own.start && end + 1 == own.end {
                i += 1;
                continue;
            }
            let inside = &depths[i - own.start..=end - own.start];
            let nests = inside.iter().any(|depth| *depth > DEEP);
            // Without another call inside, a row of its own takes no bracket away.
            let holds = (i + 1..end).any(|i| self.tokens[i].1 == Token::LeftParen);
            if holds && (nests || ends > ENDS && end + ends >= own.end) {
                found.push(name.start..end + 1);
            }
            i = end + 1;
        }
        found
    }

    /// Whether a row before this one computes the same. Then nothing with an effect stands left
    /// of an element that has one.
    fn goes_first(&mut self, span: &Range<usize>) -> bool {
        let effects = &self.found.effects;
        let before = effects.range(self.at(0)..span.start);
        let mut before = before.filter(|at| !self.out.iter().any(|out| out.contains(at)));
        let right = effects.range(span.clone()).next().is_none() || before.next().is_none();
        if !right {
            self.kept.push(span.start);
        }
        right
    }

    /// The text of these tokens, with a name for each element that gets a row.
    fn flat(&mut self, own: Range<usize>) -> String {
        let mut text = String::new();
        let mut at = self.at(own.start);
        for element in self.elements(own.clone()) {
            let span = self.at(element.whole.start)..self.tokens[element.whole.end - 1].2 as usize;
            if !self.goes_first(&span) {
                continue;
            }
            let inputs = self.flat(element.inputs.clone());
            let functions = element.functions.iter().map(|own| self.text(own));
            let stages = functions.collect::<Vec<_>>().join(" ");
            let name = self.name(element.list.clone(), &element.functions);
            text.push_str(&self.source[at..span.start]);
            text.push_str(&name);
            self.rows.push((name, format!("{inputs} |> {stages}")));
            at = span.end;
            self.out.push(span);
        }
        // The new text has other brackets, so the next check looks at what is left.
        let deep = match self.rows.is_empty() {
            true => self.deep(own.clone()),
            false => Vec::new(),
        };
        for call in deep {
            let span = self.at(call.start)..self.tokens[call.end - 1].2 as usize;
            if !self.goes_first(&span) {
                continue;
            }
            let open = (call.start..call.end).find(|i| self.tokens[*i].1 == Token::LeftParen);
            let function = call.start..open.expect("a call");
            let name = self.name(call.start..call.start + 2, &[function]);
            text.push_str(&self.source[at..span.start]);
            text.push_str(&name);
            let call = &self.source[span.clone()];
            let row = pipes::chained(call).unwrap_or_else(|| call.to_owned());
            self.rows.push((name, row));
            at = span.end;
            self.out.push(span);
        }
        text.push_str(&self.source[at..self.tokens[own.end - 1].2 as usize]);
        text
    }

    /// The class of the element, or the name of its function. A number only if both are taken.
    fn name(&mut self, list: Range<usize>, functions: &[Range<usize>]) -> String {
        let list = &self.tokens[list.start + 1..list.end - 1];
        let class = |i: usize| match &list[i..] {
            [
                (_, Token::Name { name: html }, _),
                (_, Token::Dot, _),
                (_, Token::Name { name }, _),
                (_, Token::LeftParen, _),
                rest @ ..,
            ] if html == "html" && name == "class" => match rest {
                [
                    (_, Token::String { value }, _),
                    (_, Token::RightParen, _),
                    ..,
                ] => Some(Some(value.replace("-", "_").to_string())),
                _ => Some(None),
            },
            _ => None,
        };
        let mut depth = 0usize;
        let mut classes = Vec::new();
        for (i, (_, token, _)) in list.iter().enumerate() {
            if depth == 0 {
                classes.extend(class(i));
            }
            match token {
                token if closing(token).is_some() => depth += 1,
                token if closes(token) => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        let class = match classes.as_slice() {
            [Some(one)] => Some(one.clone()),
            _ => None,
        };
        let last = |own: &Range<usize>| self.text(&(own.end - 1..own.end)).to_owned();
        let mut names: Vec<String> = class.into_iter().collect();
        names.extend(functions.iter().rev().map(last));
        names.retain(|name| {
            let tokens = scan("", name).unwrap_or_default();
            let words: Vec<_> = tokens.iter().filter(|token| token.0 < token.2).collect();
            matches!(words.as_slice(), [(_, Token::Name { .. }, _)]) && name.is_ascii()
        });
        let is_free = |name: &String| !self.taken.contains(name) && !self.shared.contains(name);
        let free = names.iter().find(|name| is_free(name)).cloned();
        let name = free.unwrap_or_else(|| {
            let first = names.first().map_or("part", String::as_str);
            let mut all = (2..).map(|n| format!("{first}{n}"));
            all.find(is_free).expect("a free number")
        });
        let _ = self.taken.insert(name.clone());
        name
    }
}

/// The new rows of a module as edits, from the last one, and the places of the elements that
/// stay where they are.
pub(crate) fn rows(
    module: &str,
    source: &str,
    ast: &TypedModule,
    effectful: &dyn Fn(&str) -> bool,
) -> (Vec<Edit>, Vec<usize>) {
    // Most rows have nothing to do, and their types take long to read.
    let mut lines: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let row = start..start + line.trim_end_matches('\n').len();
        if piles_up(&source[row.clone()]) {
            let home = lines.last().map(|(home, _)| home.clone());
            let home = home
                .filter(|home| home.contains(&start))
                .unwrap_or_else(|| {
                    let last = lines.last().map_or(0, |(home, _)| home.end);
                    let home = declaration(&source[last..], start - last);
                    home.start + last..home.end + last
                });
            lines.push((home, row));
        }
        start += line.len();
    }
    let mut found = Found {
        source,
        effectful,
        lists: BTreeSet::new(),
        calls: BTreeSet::new(),
        effects: BTreeSet::new(),
    };
    for fun in &ast.definitions.functions {
        let at = fun.location.start as usize;
        let home = lines.partition_point(|(home, _)| home.end <= at);
        if lines.get(home).is_some_and(|(home, _)| home.contains(&at)) {
            found.visit_typed_function(fun);
        }
    }
    let functions = ast.definitions.functions.iter();
    let functions = functions.filter_map(|fun| Some(fun.name.as_ref()?.1.to_string()));
    let shared: BTreeSet<String> = functions.chain(REFUSED.map(str::to_owned)).collect();
    let (mut edits, mut kept) = (Vec::new(), Vec::new());
    let (mut last, mut taken) = (0..0, BTreeSet::new());
    for (home, Range { start, end }) in lines {
        if last != home {
            taken = names(&source[home.clone()]).into_iter().collect();
            last = home;
        }
        let line = &source[start..end];
        let Ok(tokens) = scan("", line) else { continue };
        let place = |at: u32| at + start as u32;
        let tokens = tokens.into_iter().filter(|token| token.0 < token.2);
        let tokens: Vec<_> = tokens
            .map(|(a, token, b)| (place(a), token, place(b)))
            .collect();
        let indent = line.len() - line.trim_start_matches(' ').len();
        // An arrow of the header belongs to a type.
        let sign = match indent {
            0 => Token::Equal,
            _ if outside(&tokens, &Token::RArrow).is_some() => Token::RArrow,
            _ => Token::Equal,
        };
        let from = outside(&tokens, &sign).map_or(0, |i| i + 1);
        let lazy = |token: &Spanned| matches!(token.1, Token::AmperAmper | Token::VbarVbar);
        let mut row = Row {
            found: &found,
            source,
            shared: &shared,
            taken: &mut taken,
            rows: Vec::new(),
            out: Vec::new(),
            kept: Vec::new(),
            tokens,
        };
        let own = from..row.tokens.len();
        if own.is_empty() {
            continue;
        }
        // What a case asks, and what comes after && or ||, is not always computed first.
        if row.tokens[from].1 == Token::Case || row.tokens.iter().any(lazy) {
            kept.extend(
                row.elements(own)
                    .iter()
                    .map(|element| row.at(element.whole.start)),
            );
            continue;
        }
        let text = row.flat(own);
        kept.append(&mut row.kept);
        if row.rows.is_empty() {
            continue;
        }
        let before = &source[start..row.at(from)];
        let (first, depth) = match (indent, &sign) {
            (0, _) => (format!("{}\n", before.trim_end()), 2),
            (_, Token::RArrow) => (format!("{}\n", before.trim_end()), indent + 2),
            _ => (String::new(), indent),
        };
        let space = " ".repeat(depth);
        let new = row
            .rows
            .iter()
            .map(|(name, text)| format!("{space}{name} = {text}\n"));
        let new: String = new.collect();
        let last = match first.is_empty() {
            true => before.to_owned(),
            false => space,
        };
        edits.push(Edit {
            module: module.into(),
            start,
            from: line.into(),
            to: format!("{first}{new}{last}{text}"),
            why: Some(Why::fixed(WHY)),
        });
    }
    edits.reverse();
    (edits, kept)
}

/// Whether a row can have an element for a row of its own. This reads only its brackets.
fn piles_up(row: &str) -> bool {
    let (mut open, mut deepest, mut ends, mut before) = (Vec::new(), 0, 0, b' ');
    let (mut quoted, mut escaped) = (false, false);
    for c in row.bytes() {
        if quoted {
            quoted = escaped || c != b'"';
            escaped = !escaped && c == b'\\';
            continue;
        }
        ends = if matches!(c, b')' | b']' | b'}') {
            ends + 1
        } else {
            0
        };
        match c {
            b'"' => quoted = true,
            b'(' | b'[' | b'{' => {
                // A list that is a value of a call, and not the one of a field.
                if c == b'[' && open.last() == Some(&b'(') && before != b':' {
                    return true;
                }
                open.push(c);
                deepest = deepest.max(open.len());
            }
            b')' | b']' | b'}' => drop(open.pop()),
            _ => {}
        }
        if c != b' ' {
            before = c;
        }
    }
    deepest > DEEP || ends > ENDS
}

/// The first place of a sign outside all brackets.
fn outside(tokens: &[Spanned], sign: &Token) -> Option<usize> {
    let mut depth = 0usize;
    tokens.iter().position(|(_, token, _)| {
        match token {
            token if closing(token).is_some() => depth += 1,
            token if closes(token) => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && token == sign
    })
}

/// Every name in an equation that stands for a value.
fn names(source: &str) -> Vec<String> {
    let tokens = scan("", source).unwrap_or_default();
    let tokens: Vec<_> = tokens
        .into_iter()
        .filter(|token| token.0 < token.2)
        .collect();
    let word = |i: usize| match &tokens[i].1 {
        Token::Name { name } => {
            let field = i > 0 && tokens[i - 1].1 == Token::Dot;
            let label = tokens.get(i + 1).is_some_and(|next| next.1 == Token::Colon);
            (!field && !label).then(|| name.to_string())
        }
        _ => None,
    };
    (0..tokens.len()).filter_map(word).collect()
}
