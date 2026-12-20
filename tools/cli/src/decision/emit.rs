//! Factor a total table, independent of selector order and spelling. Try each
//! remaining input as the next split. Equivalent subtables share a result.
//! Minimize bytes among these candidates, with lexical ties for reproducibility.
use super::contract::{Input, Plan};
use aiv_core::{ast::TypedModule, type_::printer::NameContextInformation};
use std::collections::BTreeMap;

const YES: &str = "True";
const NO: &str = "False";

// Exhaustiveness matters more than a short negative test. Adding even one
// constructor must force review before the predicate can compile again.
fn variants(input: &Input, selected: &[usize], scope: Option<&TypedModule>) -> String {
    let owner = input.ty.split_once('.').map_or("domain", |(path, _)| path);
    selected
        .iter()
        .map(|&i| {
            let name = input.values[i].as_str().expect("checked constructor");
            let Some(ast) = scope else {
                return format!("domain.{name}");
            };
            match ast.names.named_constructor(&owner.into(), &name.into()) {
                NameContextInformation::Qualified(alias, variant) => format!("{alias}.{variant}"),
                NameContextInformation::Unqualified(variant) => variant.to_owned(),
                NameContextInformation::Unimported(_, _) if ast.name == owner => name.to_owned(),
                // Equation modules infer permitted imports from their qualified uses.
                NameContextInformation::Unimported(_, _) => {
                    format!("{}.{name}", owner.rsplit('/').next().unwrap())
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn ungroup(text: &str) -> &str {
    text.strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(text)
}

fn bool_parameter(inputs: &[Input], result: &str) -> bool {
    inputs.iter().any(|i| i.ty == "Bool" && i.name == result)
}

fn matching(name: &str, arms: impl Iterator<Item = (String, String)>, layout: bool) -> String {
    let mut text = if layout {
        format!("case {name}")
    } else {
        format!("(case {name} {{")
    };
    for (pattern, result) in arms {
        if layout {
            text.push_str(&format!("\n  {pattern} -> "));
            text.push_str(&result.replace('\n', "\n  "));
        } else {
            text.push_str(&format!(" {pattern} -> {result}"));
        }
    }
    if !layout {
        text.push_str(" })");
    }
    text
}

fn branch(name: &str, low: &str, high: &str, layout: bool) -> String {
    match (low, high) {
        (NO, YES) => name.into(),
        (YES, NO) => format!("!{name}"),
        (NO, _) => format!("({name} && {high})"),
        (_, NO) => format!("(!{name} && {low})"),
        (YES, _) => format!("(!{name} || {high})"),
        (_, YES) => format!("({name} || {low})"),
        _ if layout => format!("({name} && {high} || !{name} && {low})"),
        _ => format!("(case {name} {{ False -> {low} True -> {high} }})"),
    }
}

type Memo = BTreeMap<(u16, Vec<bool>), String>;

fn solve(
    inputs: &[Input],
    scope: Option<&TypedModule>,
    mask: u16,
    bits: &[bool],
    layout: bool,
    cache: &mut Memo,
) -> String {
    if bits.iter().all(|v| *v == bits[0]) {
        return if bits[0] { YES } else { NO }.into();
    }
    let key = (mask, bits.to_vec());
    if let Some(text) = cache.get(&key) {
        return text.clone();
    }
    let mut best: Option<String> = None;
    let mut stride = bits.len();
    // An aligned match is a complete expression. Split enums first so it
    // can never occur inside a Boolean operator or a parenthesized operand.
    let match_first = layout
        && inputs
            .iter()
            .enumerate()
            .any(|(i, input)| mask & (1 << i) != 0 && input.ty != "Bool");
    for (i, input) in inputs.iter().enumerate() {
        let flag = 1 << i;
        if mask & flag == 0 {
            continue;
        }
        let width = input.values.len();
        stride /= width;
        if match_first && input.ty == "Bool" {
            continue;
        }
        let mut groups = BTreeMap::<Vec<bool>, Vec<usize>>::new();
        for j in 0..width {
            let branch = bits
                .chunks_exact(stride * width)
                .flat_map(|chunk| chunk[j * stride..(j + 1) * stride].iter().copied())
                .collect::<Vec<_>>();
            groups.entry(branch).or_default().push(j);
        }
        let next = mask ^ flag;
        if groups.len() == 1 {
            // The input is irrelevant on this subdomain. Never emit a test for it.
            best = Some(solve(
                inputs,
                scope,
                next,
                groups.first_key_value().unwrap().0,
                layout,
                cache,
            ));
            break;
        }
        let text = if input.ty == "Bool" {
            let mut sides = [String::new(), String::new()];
            for (subset, selected) in &groups {
                sides[selected[0]] = solve(inputs, scope, next, subset, layout, cache);
            }
            branch(&input.name, &sides[0], &sides[1], layout)
        } else {
            let mut arms = groups
                .iter()
                .map(|(subset, selected)| {
                    let pattern = variants(input, selected, scope);
                    let result = solve(inputs, scope, next, subset, layout, cache);
                    let result = if layout {
                        ungroup(&result).to_owned()
                    } else {
                        result
                    };
                    (pattern, result)
                })
                .collect::<Vec<_>>();
            // A match returning only bare parameters can otherwise generalize
            // them all to the same type variable. One typed arm constrains all.
            if layout
                && scope.is_some()
                && arms.iter().all(|(_, text)| bool_parameter(inputs, text))
            {
                arms[0].1.push_str(" == True");
            }
            matching(&input.name, arms.into_iter(), layout)
        };
        if best
            .as_ref()
            .is_none_or(|old| (text.len(), &text) < (old.len(), old))
        {
            best = Some(text);
        }
    }
    let text = best.expect("nonconstant finite table has a split");
    cache.insert(key, text.clone());
    text
}

pub(super) fn body(plan: &Plan, scope: Option<&TypedModule>, edition: u8) -> String {
    let layout = edition == 4;
    let mask = (1 << plan.inputs.len()) - 1;
    let text = solve(
        &plan.inputs,
        scope,
        mask,
        &plan.answers,
        layout,
        &mut BTreeMap::new(),
    );
    let mut body = ungroup(&text).to_owned();
    // A bare parameter as the entire result would infer an identity function
    // over an unconstrained type if the original header had no annotations.
    if scope.is_some() && bool_parameter(&plan.inputs, &body) {
        body.push_str(" == True");
    }
    // An irrelevant dimension may acquire a meaningful value later. Keep
    // the compiler's exhaustiveness check even when factoring removed it.
    let mut stride = 1;
    for input in plan.inputs.iter().rev() {
        let width = input.values.len();
        if (input.ty != "Bool" || scope.is_some())
            && plan
                .answers
                .chunks_exact(stride * width)
                .all(|chunk| chunk.chunks_exact(stride).all(|c| c == &chunk[..stride]))
        {
            // Existing equations may infer Bool exclusively from their old
            // body. Removing the last use must not generalize the signature.
            let all = if input.ty == "Bool" {
                "False | True".to_owned()
            } else {
                variants(input, &(0..width).collect::<Vec<_>>(), scope)
            };
            body = ungroup(&matching(&input.name, std::iter::once((all, body)), layout)).to_owned();
        }
        stride *= width;
    }
    if edition == 1 {
        // The legacy expression emitter uses parentheses only for grouping.
        body = body.replace('(', "{ ").replace(')', " }");
    }
    body
}
