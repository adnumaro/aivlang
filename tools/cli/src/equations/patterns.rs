//! A name in a pattern is new. It never compares with a value that has this name, so a
//! pattern that repeats a name in scope is refused. A guard can name the value.
use super::{
    Diagnostic, Spanned, Token, declarations, scan,
    words::{reading, respelled},
};
use crate::repair::Evidence;
use aiv_core::{
    ast::{
        BoundVariableName, TypedArg, TypedAssignment, TypedClause, TypedFunction, TypedModule,
        TypedStatement,
        visit::{self, Visit},
    },
    type_::{Type, collapse_links},
};
use src_span::SrcSpan;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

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

/// For each token of a body, whether it is a name that a parameter, a pattern or a binding
/// above it gives a value. The label of a field is no name.
fn local(header: &[Spanned], body: &[Spanned]) -> Vec<bool> {
    use Token::*;
    /// The names between two braces. A pattern binds for its own row.
    #[derive(Default)]
    struct Block<'a> {
        lets: Vec<&'a str>,
        row: Vec<&'a str>,
        /// The binding whose value is still open.
        open: Option<&'a str>,
        brackets: usize,
    }
    let mut blocks = vec![Block::default()];
    // `p shop.Order` names a module and no parameter.
    let ends = header.iter().skip(1).map(|t| t.1 == Dot).chain([false]);
    let named = header.iter().zip(ends).filter(|(_, module)| !module);
    blocks[0].lets.extend(named.filter_map(|(t, _)| match &t.1 {
        Name { name } => Some(name.as_str()),
        _ => None,
    }));
    let mut pattern = false;
    let mut found = Vec::with_capacity(body.len());
    for (i, (_, token, _)) in body.iter().enumerate() {
        let depth = blocks.len();
        let block = blocks.last_mut().expect("the equation itself");
        let starts = i == 0 || matches!(body[i - 1].1, NewLine | LeftBrace);
        if starts && block.brackets == 0 {
            // A row without an arrow is a binding or a value.
            let mut row = body[i..].iter().take_while(|t| t.1 != NewLine);
            pattern = depth > 1 && *token != Let && row.any(|t| t.1 == RArrow);
            if pattern {
                block.row.clear();
            }
        }
        let mut known = false;
        match token {
            LeftBrace => blocks.push(Block::default()),
            RightBrace if depth > 1 => {
                blocks.pop();
            }
            LeftParen | LeftSquare => block.brackets += 1,
            RightParen | RightSquare => block.brackets = block.brackets.saturating_sub(1),
            If | RArrow => pattern = false,
            // The value of a binding cannot name what it binds.
            NewLine if block.brackets == 0 => block.lets.extend(block.open.take()),
            Name { name } if i > 0 && body[i - 1].1 == Let => {
                block.open = Some(name);
            }
            Name { name } if pattern => {
                let label = matches!(body.get(i + 1), Some((_, Colon, _)));
                if !label && !matches!(i.checked_sub(1).map(|i| &body[i].1), Some(Dot)) {
                    block.row.push(name);
                }
            }
            Name { name } => {
                let name = name.as_str();
                known = blocks
                    .iter()
                    .any(|block| block.lets.contains(&name) || block.row.contains(&name));
            }
            _ => {}
        }
        found.push(known);
    }
    found
}

/// How the names of the bindings below start.
pub(crate) const GUARD: &str = "_aiv_guard_";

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
    let bound = local(header, body);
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
                && !bound[i]
                && !matches!(next.1, LeftParen | Dot) =>
            {
                Some((vec![module.to_string(), name.to_string()], *end))
            }
            [(_, Name { name }, _), next, ..]
                if scope.values.contains(name.as_str())
                    && !bound[i]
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
                name: format!("{GUARD}{next}").into(),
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

/// A name that a pattern repeats, with every local name that is in scope there.
struct Repeated {
    at: u32,
    name: Text,
    short: bool,
    /// No value has both types, so its author cannot mean a comparison.
    apart: bool,
    scope: Vec<Text>,
}

/// Whether no value has both types.
fn apart(one: &Arc<Type>, other: &Arc<Type>) -> bool {
    let (one, other) = (collapse_links(one.clone()), collapse_links(other.clone()));
    match (&*one, &*other) {
        (
            Type::Named {
                module,
                name,
                arguments,
                ..
            },
            Type::Named {
                module: from,
                name: also,
                arguments: others,
                ..
            },
        ) => {
            let mut pairs = arguments.iter().zip(others);
            (module, name) != (from, also) || pairs.any(|(one, other)| apart(one, other))
        }
        // `Ok(r)` holds a part of `r`, and nothing is a part of itself.
        (Type::Var { .. }, _) => one != other && holds(&other, &one),
        (_, Type::Var { .. }) => holds(&one, &other),
        (Type::Tuple { elements }, Type::Tuple { elements: others }) => {
            let mut pairs = elements.iter().zip(others);
            elements.len() != others.len() || pairs.any(|(one, other)| apart(one, other))
        }
        (Type::Fn { .. }, Type::Fn { .. }) => false,
        _ => true,
    }
}

fn holds(whole: &Arc<Type>, part: &Arc<Type>) -> bool {
    let whole = collapse_links(whole.clone());
    let inside = match &*whole {
        Type::Named { arguments, .. } => arguments,
        Type::Tuple { elements } => elements,
        _ => return whole == *part,
    };
    inside.iter().any(|inner| holds(inner, part))
}

struct Bound<'a> {
    values: &'a BTreeMap<Text, Arc<Type>>,
    scope: Vec<(Text, Arc<Type>)>,
    found: Vec<Repeated>,
}

impl<'ast> Visit<'ast> for Bound<'_> {
    fn visit_typed_function(&mut self, fun: &'ast TypedFunction) {
        let named =
            |arg: &TypedArg| Some((arg.get_variable_name()?.to_string(), arg.type_.clone()));
        self.scope = fun.arguments.iter().filter_map(named).collect();
        visit::visit_typed_function(self, fun);
    }

    fn visit_typed_expr_block(&mut self, at: &'ast SrcSpan, statements: &'ast [TypedStatement]) {
        let outer = self.scope.len();
        visit::visit_typed_expr_block(self, at, statements);
        self.scope.truncate(outer);
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        // The value cannot name what it is about to bind.
        self.visit_typed_expr(&assignment.value);
        let bound = assignment.pattern.bound_variables().into_iter();
        let names = bound.map(|bound| (bound.name().to_string(), bound.type_));
        self.scope.extend(names);
    }

    fn visit_typed_clause(&mut self, clause: &'ast TypedClause) {
        let outer = self.scope.len();
        let mut names = Vec::new();
        for bound in clause.pattern.iter().flat_map(|p| p.bound_variables()) {
            let name = bound.name().to_string();
            let own = self.scope.iter().rev().find(|(own, _)| *own == name);
            let known = own.map(|(_, ty)| ty).or_else(|| self.values.get(&name));
            if let Some(ty) = known {
                self.found.push(Repeated {
                    at: bound.location.start,
                    name: name.clone(),
                    short: matches!(bound.name, BoundVariableName::ShorthandLabel { .. }),
                    apart: apart(ty, &bound.type_),
                    scope: self.scope.iter().map(|(name, _)| name.clone()).collect(),
                });
            }
            names.push((name, bound.type_));
        }
        self.scope.extend(names);
        visit::visit_typed_clause(self, clause);
        self.scope.truncate(outer);
    }
}

/// The two programs that a repeated name can mean.
struct Readings {
    compare: Text,
    bind: Text,
    row: std::ops::Range<usize>,
    /// The new name, and each place below the row that means it.
    fresh: Text,
    below: Vec<std::ops::Range<usize>>,
}

/// Refuse a pattern that repeats a name in scope. Only the author knows whether it
/// should compare or bind, so show both rows.
pub(super) fn check(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    use Token::*;
    let functions = &ast.definitions.functions;
    let name = |fun: &'_ TypedFunction| fun.name.as_ref().map(|(_, n)| n.to_string());
    let declared: BTreeSet<Text> = functions.iter().filter_map(name).collect();
    let values = functions.iter().filter(|fun| fun.arguments.is_empty());
    let values: BTreeMap<_, _> = values
        .filter_map(|fun| Some((name(fun)?, fun.return_type.clone())))
        .collect();
    let mut bound = Bound {
        values: &values,
        scope: vec![],
        found: vec![],
    };
    bound.visit_typed_module(ast);
    bound.found.sort_by_key(|repeated| repeated.at);
    let Some(Repeated {
        at,
        name: value,
        scope,
        apart,
        ..
    }) = bound.found.first()
    else {
        return Ok(());
    };
    let local = scope.contains(value);
    let tokens = scan(module, source)?;
    let lines = declarations(source, &tokens);
    // An equation with effects gives another value at each call.
    let pure = local || self::values(&lines).contains(value.as_str());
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
    // The rows below this one that belong to its result.
    let column = |i: usize| {
        let at = tokens[i].0 as usize;
        at - source[..at].rfind('\n').map_or(0, |at| at + 1)
    };
    let below = |row: &std::ops::Range<usize>| {
        let mut end = row.end;
        while end + 1 < tokens.len()
            && (tokens[end + 1].1 == NewLine || column(end + 1) > column(row.start))
        {
            let next = tokens[end + 1..].iter().position(|t| t.1 == NewLine);
            end = next.map_or(tokens.len(), |next| end + 1 + next);
        }
        row.end..end
    };
    let rows = |i: usize| -> Option<Readings> {
        let row = row(i);
        let below = below(&row);
        let arrow = row.clone().find(|i| tokens[*i].1 == RArrow)?;
        let guard = (row.start..arrow).find(|i| tokens[*i].1 == If);
        let taken: BTreeSet<&str> = tokens[row.start..below.end]
            .iter()
            .filter_map(|t| match &t.1 {
                Name { name } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let named = |name: &str| declared.contains(name) || scope.iter().any(|own| own == name);
        let free = |name: &str| !named(name) && !taken.contains(name);
        // The label itself is one use of the word.
        let alone = |label: &str| {
            let same = |t: &&Spanned| matches!(&t.1, Name { name } if name == label);
            tokens[row.start..below.end].iter().filter(same).count() == 1
        };
        // `id: admin` compares the field, so its own name serves.
        let label = match i.checked_sub(2).map(|start| &tokens[start..i]) {
            Some([(_, Name { name: label }, _), (_, Colon, _)]) => Some((label.as_str(), i - 2)),
            _ => None,
        };
        let short = bound
            .found
            .iter()
            .any(|repeated| repeated.short && repeated.at == tokens[i].0);
        let fresh = ["value", "found", "other"]
            .into_iter()
            .find(|name| free(name))?;
        let (from, written, fresh) = match label {
            Some((label, start)) if !named(label) && alone(label) => {
                (start, label.to_owned(), label)
            }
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
        let uses = tokens[below].iter();
        let uses = uses.filter(|t| matches!(&t.1, Name { name } if name == value));
        Some(Readings {
            compare: format!("{pattern} if {compared} {}", text(result.clone())),
            bind: format!("{pattern}{kept} {}", renamed(result)),
            row: tokens[row.start].0 as usize..tokens[row.end - 1].2 as usize,
            fresh: fresh.to_owned(),
            below: uses.map(|t| t.0 as usize..t.2 as usize).collect(),
        })
    };
    let owner = match local {
        true => "already has a value here".to_owned(),
        false => format!("is a value of {module}"),
    };
    let readings = place(*at).and_then(rows);
    if *apart {
        let why = format!("{value} {owner}. Choose another name for the new one.");
        let Some(rows) = readings else {
            return Err(Diagnostic::at("P012", module, *at, why));
        };
        let below = rows.below.iter();
        let below = below.map(|at| (at.clone(), rows.fresh.clone()));
        let changes = std::iter::once((rows.row, rows.bind))
            .chain(below)
            .collect();
        let at = *at as usize;
        return Err(respelled("P012", module, source, at, why, changes).proposes(&rows.fresh));
    }
    let why = format!(
        "{value} {owner}. A pattern does not compare with it: here {value} is a new name that takes anything."
    );
    let Some(rows) = readings else {
        let message =
            format!("{why} Compare in a guard, as in id if id == {value}, or choose another name.");
        return Err(Diagnostic::at("P012", module, *at, message));
    };
    let Readings {
        compare,
        bind,
        row,
        fresh,
        below,
    } = rows;
    let (changes, otherwise) = match pure {
        true => (
            vec![vec![(row.clone(), compare)]],
            format!(
                "name both in a condition, as in {fresh} == {value}. Here a guard does not take it."
            ),
        ),
        false => (
            vec![],
            format!(
                "bind the result of {value}() to a name above the case and use that name in a guard."
            ),
        ),
    };
    let compare = reading(module, source, "To compare", changes, otherwise);
    let note =
        (!below.is_empty()).then(|| format!("and {fresh} for {value} in the rows below it."));
    let changes = std::iter::once((row, bind))
        .chain(below.into_iter().map(|at| (at, fresh.clone())))
        .collect();
    let otherwise = "choose a name that nothing else has.";
    let mut bind = reading(module, source, "To take anything", vec![changes], otherwise);
    bind.note = note;
    let asks = Diagnostic::at("P012", module, *at, why);
    Err(asks.because(Evidence::Readings(vec![compare, bind])))
}
