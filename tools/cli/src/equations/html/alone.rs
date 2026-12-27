//! An argument that takes a list of parts takes one part, or one text, by itself. The checker
//! of the core marks each such value. Here the list that a list alone would write is refused
//! with the part in its place, and then every mark becomes the list, so that no later pass
//! and no target sees another tree than for a list that the source writes.
use super::{MODULE, TEXT};
use crate::{
    Diagnostic,
    effects::function_name,
    equations::{Token, canonical::ungroup, names::arguments, scan, words::respelled},
    loops,
    repair::Why,
};
use aiv_core::{
    ast::{
        PIPE_VARIABLE, TypedExpr, TypedModule,
        visit::{self, Visit},
    },
    type_::{LISTED_PART, ONE_PART, call_around, collapse_links},
};
use std::ops::Range;

pub(super) const WHY: &str = "One part, or one text, stands without a list.";

/// The value inside a mark.
fn marked<'a>(expr: &'a TypedExpr, mark: (&str, &str)) -> Option<&'a TypedExpr> {
    let TypedExpr::Call { fun, arguments, .. } = expr else {
        return None;
    };
    let TypedExpr::ModuleSelect {
        module_name, label, ..
    } = &**fun
    else {
        return None;
    };
    let own = module_name == mark.0 && label == mark.1;
    own.then(|| arguments.first().map(|arg| &arg.value))?
}

/// The one part that stands where a list goes, or any other value as it is.
pub(in crate::equations) fn inside(expr: &TypedExpr) -> &TypedExpr {
    marked(expr, ONE_PART).unwrap_or(expr)
}

struct Lists<'a> {
    source: &'a str,
    found: Vec<(Range<usize>, String)>,
}

impl Lists<'_> {
    /// The part of `[part]` and the text of `[html.text(text)]`.
    fn lone(&mut self, list: &TypedExpr) {
        let TypedExpr::List {
            location,
            elements,
            tail: None,
            ..
        } = ungroup(list)
        else {
            return;
        };
        let span = location.start as usize..location.end as usize;
        let Some(written) = self.source.get(span.clone()) else {
            return;
        };
        let inner = written
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'));
        let (Some(inner), [one]) = (inner, elements.as_slice()) else {
            return;
        };
        let inner = inner.trim();
        let text = made(one).then(|| only_argument(inner)).flatten();
        self.found.push((span, text.unwrap_or(inner).to_owned()));
    }

    /// `html.text(text)` that stands alone.
    fn text(&mut self, one: &TypedExpr) {
        let span = one.location().start as usize..one.location().end as usize;
        let written = self.source.get(span.clone()).filter(|_| made(one));
        if let Some(text) = written.and_then(only_argument) {
            self.found.push((span, text.to_owned()));
        }
    }

    /// `html.text` as a stage before one that takes a list of parts.
    fn stage(&mut self, before: &TypedExpr) {
        let TypedExpr::Call { fun, .. } = before else {
            return;
        };
        let (start, end) = (fun.location().start as usize, fun.location().end as usize);
        let rest = self.source.get(end..).unwrap_or_default();
        if made(before) && self.source[start..].starts_with("html.") {
            let gap = rest.len() - rest.trim_start_matches(' ').len();
            self.found.push((start..end + gap, String::new()));
        }
    }
}

/// Whether the source builds this part with `html.text`.
fn made(one: &TypedExpr) -> bool {
    matches!(ungroup(one), TypedExpr::Call { fun, .. }
        if !fun.location().is_empty() && function_name(fun).as_deref() == Some(TEXT))
}

/// What stands between the parentheses of a call with one argument.
fn only_argument(call: &str) -> Option<&str> {
    let tokens = scan("", call).ok()?;
    let open = tokens.iter().position(|t| t.1 == Token::LeftParen)?;
    let [only] = &arguments(&tokens, open)?[..] else {
        return None;
    };
    (only.end + 1 == tokens.len())
        .then(|| &call[tokens[only.start].0 as usize..tokens[only.end - 1].2 as usize])
}

impl<'ast> Visit<'ast> for Lists<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let Some(list) = marked(expr, LISTED_PART) {
            self.lone(list);
        }
        if let Some(one) = marked(expr, ONE_PART) {
            self.text(one);
        }
        if let TypedExpr::Pipeline {
            first_value,
            assignments,
            finally,
            ..
        } = expr
        {
            let stage = assignments
                .first()
                .map_or(&**finally, |(stage, _)| &*stage.value);
            if let TypedExpr::Call { arguments, .. } = stage
                && let Some(first) = arguments.first()
                && let Some(TypedExpr::Var { name, .. }) = marked(&first.value, LISTED_PART)
                && name == PIPE_VARIABLE
            {
                self.lone(&first_value.value);
            }
            let stages = assignments.iter().map(|(stage, _)| &*stage.value);
            let stages: Vec<_> = stages.chain([&**finally]).collect();
            for pair in stages.windows(2) {
                if let TypedExpr::Call { arguments, .. } = pair[1]
                    && let Some(first) = arguments.first()
                    && marked(&first.value, ONE_PART).is_some()
                {
                    self.stage(pair[0]);
                }
            }
        }
        visit::visit_typed_expr(self, expr);
    }
}

/// Refuse a list around one part.
pub(crate) fn check(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    let mut lists = Lists {
        source,
        found: Vec::new(),
    };
    lists.visit_typed_module(ast);
    let mut found = lists.found;
    // What is inside another one comes up again in the next round.
    found.sort_by_key(|(span, _)| (span.start, std::cmp::Reverse(span.end)));
    let mut end = 0;
    found.retain(|(span, _)| {
        let apart = span.start >= end;
        end = end.max(span.end);
        apart
    });
    let Some(at) = found.first().map(|(span, _)| span.start) else {
        return Ok(());
    };
    Err(respelled("P007", module, source, at, WHY, found)
        .known()
        .reasoned(&Why::fixed(WHY)))
}

/// Write the list of each value that stands alone, and each chain as the calls that it stands
/// for. So the checks of a page find a class, an address and an act wherever it is written.
pub(crate) fn settle(module: &mut TypedModule) {
    let functions = module.definitions.functions.iter_mut();
    let statements = functions.flat_map(|fun| fun.body.iter_mut());
    statements.flat_map(loops::statement_parts).for_each(listed);
}

/// The value of the stage before, in this one.
fn received(stage: &mut TypedExpr) -> Option<&mut TypedExpr> {
    match stage {
        TypedExpr::Var { name, .. } if name == PIPE_VARIABLE => Some(stage),
        TypedExpr::Call { arguments, .. } => received(&mut arguments.first_mut()?.value),
        TypedExpr::List { elements, .. } => received(elements.first_mut()?),
        _ => None,
    }
}

/// `f(x)` for `x |> f`. The other arguments of a stage are names and literals, so the order in
/// which a program computes its values stays the same.
fn nested(expr: &mut TypedExpr) {
    let TypedExpr::Pipeline {
        first_value,
        assignments,
        finally,
        ..
    } = expr
    else {
        return;
    };
    let mut value = ungroup(&first_value.value).clone();
    let stages = assignments.iter().map(|(stage, _)| &*stage.value);
    for stage in stages.chain([&**finally]) {
        let mut stage = stage.clone();
        let Some(place) = received(&mut stage) else {
            return;
        };
        *place = value;
        value = stage;
    }
    *expr = value;
}

fn listed(expr: &mut TypedExpr) {
    loops::parts(expr).into_iter().for_each(listed);
    nested(expr);
    if let Some(list) = marked(expr, LISTED_PART) {
        *expr = list.clone();
        return;
    }
    let Some(value) = marked(expr, ONE_PART).cloned() else {
        return;
    };
    let list = expr.type_();
    let given = collapse_links(value.type_());
    let part = collapse_links(list.clone()).list_type();
    let Some(part) = part.filter(|_| !given.is_list()) else {
        *expr = value;
        return;
    };
    let one = match given.is_string() {
        true => call_around(value, part, (MODULE, "text")),
        false => value,
    };
    *expr = TypedExpr::List {
        location: one.location(),
        type_: list,
        elements: vec![one],
        tail: None,
    };
}
