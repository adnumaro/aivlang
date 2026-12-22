//! A name in a pattern is new. It never compares with a value of the module, so a
//! pattern that repeats such a name is refused and a guard can name the value.
use super::{Diagnostic, Spanned, Token, declarations, scan};
use aiv_core::ast::{
    BoundVariableName, TypedClause, TypedModule,
    visit::{self, Visit},
};
use aiv_transition::show::Message;
use std::collections::{BTreeMap, BTreeSet};

type Text = std::string::String;

/// The equations of these lines that are values: no parameter and no effect.
pub(super) fn values<'a>(lines: &[&'a [Spanned]]) -> BTreeSet<&'a str> {
    let value = |line: &&'a [Spanned]| match line {
        [(_, Token::Name { name }, _), (_, Token::Equal, _), ..] => Some(name.as_str()),
        _ => None,
    };
    lines.iter().filter_map(value).collect()
}

/// What the guards of a module can name besides local values.
pub(super) struct Scope<'a> {
    values: BTreeSet<&'a str>,
    /// The names in each equation. A value can call the equation that compares with it.
    names: BTreeMap<&'a str, BTreeSet<&'a str>>,
    imports: BTreeSet<&'a str>,
}

impl<'a> Scope<'a> {
    pub(super) fn new(lines: &[&'a [Spanned]], imports: &'a BTreeSet<Text>) -> Self {
        let name = |t: &'a Spanned| match &t.1 {
            Token::Name { name } => Some(name.as_str()),
            _ => None,
        };
        let names = lines.iter().filter_map(|line| {
            let (first, rest) = line.split_first()?;
            Some((name(first)?, rest.iter().filter_map(name).collect()))
        });
        let last = |path: &'a Text| path.rsplit('/').next().unwrap_or(path);
        Self {
            values: values(lines),
            names: names.collect(),
            imports: imports.iter().map(last).collect(),
        }
    }

    /// Whether this value needs `equation` first.
    fn needs(&self, value: &str, equation: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut next = vec![value];
        while let Some(name) = next.pop() {
            if name == equation {
                return true;
            }
            if let Some((name, names)) = self.names.get_key_value(name)
                && seen.insert(*name)
            {
                next.extend(names);
            }
        }
        false
    }
}

/// The core compares a guard with local names only. Bind each value that a guard names
/// before the equation starts. It has no effects and never waits for this equation.
pub(super) fn guards(
    equation: &str,
    header: &[Spanned],
    body: &[Spanned],
    scope: &Scope,
) -> Option<Vec<Spanned>> {
    use Token::*;
    if !body.iter().any(|t| t.1 == If) {
        return None;
    }
    let mut bound: BTreeSet<&str> = header
        .iter()
        .filter_map(|t| match &t.1 {
            Name { name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    // Names of a pattern stand between the start of a row and its guard or arrow.
    let mut depth = 0usize;
    let mut pattern = false;
    for (i, (_, token, _)) in body.iter().enumerate() {
        match token {
            LeftBrace | LeftParen | LeftSquare => depth += 1,
            RightBrace | RightParen | RightSquare => depth = depth.saturating_sub(1),
            If | RArrow => pattern = false,
            _ => {}
        }
        let starts = i == 0 || matches!(body[i - 1].1, NewLine | LeftBrace);
        pattern |= starts && depth > 0;
        if let Name { name } = token
            && (pattern || i > 0 && body[i - 1].1 == Let)
        {
            bound.insert(name);
        }
    }
    let at = body[0].0;
    let mut hidden: BTreeMap<Vec<Text>, Token> = BTreeMap::new();
    let mut prefix = Vec::new();
    let mut out: Vec<Spanned> = Vec::with_capacity(body.len());
    let mut guard = false;
    let mut i = 0;
    while i < body.len() {
        let (start, token, end) = &body[i];
        guard = match token {
            If => true,
            RArrow => false,
            _ => guard,
        };
        let free = !matches!(i.checked_sub(1).map(|i| &body[i].1), Some(Dot | At));
        let found = match &body[i..] {
            [
                (_, Name { name: module }, _),
                (_, Dot, _),
                (_, Name { name }, end),
                next,
                ..,
            ] if scope.imports.contains(module.as_str())
                && !bound.contains(module.as_str())
                && !matches!(next.1, LeftParen | Dot) =>
            {
                Some((vec![module.to_string(), name.to_string()], *end))
            }
            [(_, Name { name }, _), next, ..]
                if scope.values.contains(name.as_str())
                    && !bound.contains(name.as_str())
                    && !scope.needs(name, equation)
                    && !matches!(next.1, LeftParen | Dot | Colon) =>
            {
                Some((vec![name.to_string()], *end))
            }
            _ => None,
        };
        let Some((path, end)) = found.filter(|_| guard && free) else {
            out.push(body[i].clone());
            i += 1;
            continue;
        };
        let next = hidden.len();
        let token = hidden.entry(path.clone()).or_insert_with(|| {
            // No source can write a name that starts with an underscore as a value.
            let token = Name {
                name: format!("_aiv_guard_{next}").into(),
            };
            // The emitters tell two bindings apart by their place, so each needs its own.
            prefix.extend([(at, Let, at), (*start, token.clone(), end), (at, Equal, at)]);
            for (k, part) in path.iter().enumerate() {
                if k > 0 {
                    prefix.push((at, Dot, at));
                }
                let name = part.as_str().into();
                prefix.push((at, Name { name }, at));
            }
            prefix.push((at, NewLine, at));
            token
        });
        out.push((*start, token.clone(), end));
        i += 2 * path.len() - 1;
    }
    (!prefix.is_empty()).then(|| {
        prefix.extend(out);
        prefix
    })
}

struct Bound<'a> {
    values: &'a BTreeSet<&'a str>,
    found: Vec<(u32, Text, bool)>,
}

impl<'ast> Visit<'ast> for Bound<'_> {
    fn visit_typed_clause(&mut self, clause: &'ast TypedClause) {
        for bound in clause.pattern.iter().flat_map(|p| p.bound_variables()) {
            let name = bound.name().to_string();
            if self.values.contains(name.as_str()) {
                let short = matches!(bound.name, BoundVariableName::ShorthandLabel { .. });
                self.found.push((bound.location.start, name, short));
            }
        }
        visit::visit_typed_clause(self, clause);
    }
}

/// Refuse a pattern that repeats the name of a value. Only the author knows whether it
/// should compare or bind, so show both rows.
pub(super) fn check(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    use Token::*;
    let functions = &ast.definitions.functions;
    let name =
        |fun: &'_ aiv_core::ast::TypedFunction| fun.name.as_ref().map(|(_, n)| n.to_string());
    let declared: BTreeSet<Text> = functions.iter().filter_map(name).collect();
    let values = functions.iter().filter(|fun| fun.arguments.is_empty());
    let values: Vec<Text> = values.filter_map(name).collect();
    let mut bound = Bound {
        values: &values.iter().map(Text::as_str).collect(),
        found: vec![],
    };
    bound.visit_typed_module(ast);
    bound.found.sort();
    let Some((at, value, _)) = bound.found.first() else {
        return Ok(());
    };
    let tokens = scan(module, source)?;
    let lines = declarations(source, &tokens);
    // An equation with effects gives another value at each call.
    let pure = self::values(&lines).contains(value.as_str());
    let place = |at: u32| {
        let same = |t: &Spanned| t.0 <= at && at < t.2 && matches!(t.1, Name { .. });
        tokens.iter().position(same)
    };
    let row = |i: usize| {
        let start = tokens[..i]
            .iter()
            .rposition(|t| t.1 == NewLine)
            .map_or(0, |i| i + 1);
        let end = tokens[i..].iter().position(|t| t.1 == NewLine);
        start..end.map_or(tokens.len(), |end| i + end)
    };
    let rows = |i: usize| -> Option<(Text, Text)> {
        let row = row(i);
        let arrow = row.clone().find(|i| tokens[*i].1 == RArrow)?;
        let guard = (row.start..arrow).find(|i| tokens[*i].1 == If);
        let taken: BTreeSet<&str> = tokens[row.clone()]
            .iter()
            .filter_map(|t| match &t.1 {
                Name { name } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let free = |name: &str| !declared.contains(name) && !taken.contains(name);
        // `id: admin` compares the field, so its own name serves.
        let label = match i.checked_sub(2).map(|start| &tokens[start..i]) {
            Some([(_, Name { name: label }, _), (_, Colon, _)]) => Some((label.as_str(), i - 2)),
            _ => None,
        };
        let short = bound
            .found
            .iter()
            .any(|(at, _, short)| *short && *at == tokens[i].0);
        let fresh = ["value", "found", "other"]
            .into_iter()
            .find(|name| free(name))?;
        let (from, written, fresh) = match label {
            Some((label, start)) if !declared.contains(label) => (start, label.to_owned(), label),
            Some((label, start)) => (start, format!("{label}: {fresh}"), fresh),
            None if short => (i, format!("{value}: {fresh}"), fresh),
            None => (i, fresh.to_owned(), fresh),
        };
        let text = |range: std::ops::Range<usize>| {
            &source[tokens[range.start].0 as usize..tokens[range.end - 1].2 as usize]
        };
        let head = &source[tokens[row.start].0 as usize..tokens[from].0 as usize];
        let rest = &source[tokens[i].2 as usize..tokens[guard.unwrap_or(arrow) - 1].2 as usize];
        let pattern = format!("{head}{written}{rest}");
        let result = arrow..row.end;
        let compared = match guard {
            Some(guard) => {
                let either = tokens[guard..arrow].iter().any(|t| t.1 == VbarVbar);
                let rest = text(guard + 1..arrow);
                match either {
                    true => format!("{fresh} == {value} && ({rest})"),
                    false => format!("{fresh} == {value} && {rest}"),
                }
            }
            None => format!("{fresh} == {value}"),
        };
        // In the second reading every use of the name means the new one.
        let renamed = |range: std::ops::Range<usize>| {
            let mut out = Text::new();
            let mut cursor = tokens[range.start].0 as usize;
            for t in &tokens[range.clone()] {
                if matches!(&t.1, Name { name } if name == value) {
                    out += &source[cursor..t.0 as usize];
                    out += fresh;
                    cursor = t.2 as usize;
                }
            }
            out + &source[cursor..tokens[range.end - 1].2 as usize]
        };
        let kept = guard.map_or(Text::new(), |guard| format!(" {}", renamed(guard..arrow)));
        Some((
            format!("{pattern} if {compared} {}", text(result.clone())),
            format!("{pattern}{kept} {}", renamed(result)),
        ))
    };
    let why = format!(
        "{value} is a value of {module}. A pattern does not compare with it: here {value} is a new name that takes anything."
    );
    let shown = place(*at)
        .and_then(rows)
        .and_then(|(compare, bind)| Some((Message::row(&compare)?, Message::row(&bind)?)));
    let message: Message = match shown {
        Some((compare, bind)) => {
            let compare = match pure {
                true => Message::from("  To compare, write ").more(compare),
                false => format!(
                    "  To compare, bind the result of {value}() with let above the case and name that in a guard."
                )
                .into(),
            };
            let bind = Message::from("  To take anything, write ").more(bind);
            Message::from(why).and(compare).and(bind)
        }
        None => {
            format!("{why} Compare in a guard, as in id if id == {value}, or choose another name.")
                .into()
        }
    };
    Err(Diagnostic::at("P012", module, *at, message))
}
