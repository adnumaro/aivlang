//! A bounded review hint over two fully checked snapshots. This cannot
//! narrow the tests, authorize an edit, or establish semantic equivalence.
use aiv_transition::show::{self, Name};
use aiv_transition::shown;
use crate::{Diagnostic, effects::function_name, infra, project};
use aiv_core::{
    ast::{
        AssignmentKind, TypedAssignment, TypedExpr, TypedFunction,
        visit::{self, Visit},
    },
    type_::printer::Printer,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
};

const MAX_NAMES: usize = 32;
const MAX_NAME_BYTES: usize = 96;
type Names = BTreeSet<String>;

struct Snapshot {
    manifest: String,
    product: Option<String>,
    decision: Option<String>,
    infrastructure: infra::Inputs,
    sources: BTreeMap<String, String>,
    app: project::Checked,
}

impl Snapshot {
    fn read(path: &Path) -> Result<Self, Diagnostic> {
        let manifest = project::config(path)?;
        let mut sources = project::load(path)?;
        let beside = project::Beside::read(path)?;
        let app = project::check_config(&manifest, &mut sources, &beside)?;
        let product = crate::evidence::product(path)?;
        Ok(Self {
            manifest,
            product,
            decision: crate::evidence::decision(path)?,
            infrastructure: beside.infra,
            sources,
            app,
        })
    }

    fn count(&self) -> usize {
        self.app
            .modules
            .values()
            .map(|m| m.definitions.functions.len())
            .sum()
    }
}

#[derive(Default, PartialEq)]
struct References {
    targets: Names,
    trace_sites: Vec<u32>,
}

impl<'ast> Visit<'ast> for References {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        // Inspect every resolved function reference. This includes named
        // callbacks and calls inside an immediate protocol.inspect closure.
        if let Some(target) = function_name(expr) {
            if matches!(target.as_str(), "aiv/observe.tap" | "aiv/observe.trace") {
                // A preceding edit can move a compiler-generated trace ID.
                self.trace_sites.push(expr.location().start);
            }
            self.targets.insert(target);
        }
        // These two children are omitted by the generic core visitor.
        if let TypedExpr::PositionalAccess { record, .. } = expr {
            self.visit_typed_expr(record);
        } else {
            visit::visit_typed_expr(self, expr);
        }
    }

    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        if let AssignmentKind::Assert {
            message: Some(message),
            ..
        } = &assignment.kind
        {
            self.visit_typed_expr(message);
        }
        visit::visit_typed_assignment(self, assignment);
    }
}

// Keep every byte outside the editable spans, including imports, types,
// constants, effects, and declaration order. Do not recover spans with a
// textual search. Transition offsets belong to a generated module.
fn bodies<'a>(source: &'a str, functions: &[&TypedFunction]) -> Option<Vec<(&'a str, &'a str)>> {
    let mut result = Vec::new();
    let mut cursor = 0;
    for fun in functions {
        let open = fun.body_start? as usize;
        let end = fun.end_position as usize;
        let start = fun.location.start as usize;
        if start < cursor || open <= start || open + 1 >= end {
            return None;
        }
        match source.as_bytes().get(open)? {
            b'=' => {}
            b'{' if source.as_bytes().get(end - 1) == Some(&b'}') => {}
            _ => return None,
        }
        result.push((source.get(cursor..=open)?, source.get(open + 1..end)?));
        cursor = end;
    }
    result.push((source.get(cursor..)?, ""));
    Some(result)
}

#[derive(Default)]
struct Review {
    roots: Names,
    callers: Names,
}

fn compare(old: &Snapshot, new: &Snapshot) -> Result<Review, &'static str> {
    if old.manifest != new.manifest {
        return Err("manifest");
    }
    if old.product != new.product {
        return Err("product");
    }
    if old.decision != new.decision {
        return Err("decision");
    }
    if old.infrastructure != new.infrastructure {
        return Err("infrastructure");
    }
    if old.sources == new.sources {
        return Ok(Review::default());
    }
    if !old.app.transitions.is_empty() {
        return Err("generated");
    }
    if old.app.effects != new.app.effects
        || old.app.reachable != new.app.reachable
        || old.app.mode != new.app.mode
        || old.app.vote_shape != new.app.vote_shape
        || old.app.rows.as_ref().map(|r| &r.digest) != new.app.rows.as_ref().map(|r| &r.digest)
    {
        return Err("interface");
    }
    let mut review = Review::default();
    let mut reverse = BTreeMap::<String, Names>::new();
    let mut known = Names::new();
    for (module, left) in &old.app.modules {
        let right = new.app.modules.get(module).ok_or("modules")?;
        let mut before = left.definitions.functions.iter().collect::<Vec<_>>();
        let mut after = right.definitions.functions.iter().collect::<Vec<_>>();
        before.sort_by_key(|fun| fun.location.start);
        after.sort_by_key(|fun| fun.location.start);
        let a = bodies(&old.sources[module], &before).ok_or("spans")?;
        let b = bodies(&new.sources[module], &after).ok_or("spans")?;
        if !a.iter().map(|v| v.0).eq(b.iter().map(|v| v.0)) {
            return Err("declarations");
        }
        for (i, (f, g)) in before.iter().zip(&after).enumerate() {
            let name = &f.name.as_ref().ok_or("declarations")?.1;
            if name != &g.name.as_ref().ok_or("declarations")?.1 {
                return Err("declarations");
            }
            let key = format!("{module}.{name}");
            known.insert(key.clone());
            let signature = |fun: &TypedFunction, mut printer: Printer<'_>| {
                fun.arguments
                    .iter()
                    .map(|arg| &arg.type_)
                    .chain([&fun.return_type])
                    .map(|t| printer.print_type(t).to_string())
                    .collect::<Vec<_>>()
            };
            if signature(f, Printer::new(&left.names)) != signature(g, Printer::new(&right.names)) {
                return Err("interface");
            }
            let mut original = References::default();
            original.visit_typed_function(f);
            let mut revised = References::default();
            revised.visit_typed_function(g);
            if a[i].1 != b[i].1 || original != revised {
                review.roots.insert(key.clone());
            }
            for target in original.targets.union(&revised.targets) {
                if !target.starts_with("aiv/") {
                    reverse
                        .entry(target.clone())
                        .or_default()
                        .insert(key.clone());
                }
            }
        }
    }
    if old.app.modules.len() != new.app.modules.len()
        || review.roots.is_empty()
        || reverse.keys().any(|key| !known.contains(key))
    {
        return Err("incomplete");
    }
    let mut queue = review.roots.iter().cloned().collect::<VecDeque<_>>();
    while let Some(key) = queue.pop_front() {
        for caller in reverse.get(&key).into_iter().flatten() {
            if !review.roots.contains(caller) && review.callers.insert(caller.clone()) {
                queue.push_back(caller.clone());
            }
        }
    }
    if review.roots.len() + review.callers.len() > MAX_NAMES
        || review
            .roots
            .iter()
            .chain(&review.callers)
            .any(|s| s.len() > MAX_NAME_BYTES)
    {
        return Err("limit");
    }
    Ok(review)
}

pub fn run(path: &Path, baseline: &Path, json: bool) -> Result<(), Diagnostic> {
    // Broad compiler diagnostics may contain source lines or manifest values.
    // Keep this command's output safe to forward as a short review hint.
    let old = Snapshot::read(baseline).map_err(|_| {
        Diagnostic::project(
            "D005",
            "Cannot validate the baseline. Check the original project and specification locally.",
        )
    })?;
    let new = Snapshot::read(path).map_err(|_| {
        Diagnostic::project(
            "D005",
            "Cannot validate the project. Check its sources and specification locally.",
        )
    })?;
    let total = new.count();
    let (scope, reason, review) = match compare(&old, &new) {
        Ok(r) if r.roots.is_empty() => ("unchanged", "identical_inputs", r),
        Ok(r) => ("callers", "functions", r),
        Err(reason) => ("full", reason, Review::default()),
    };
    let selected = if scope == "full" {
        total
    } else {
        review.roots.len() + review.callers.len()
    };
    if json {
        show::json(&json!({
                "ok":true, "scope":scope, "reason":reason, "selected":selected, "total":total,
                "roots":review.roots, "callers":review.callers, "verification":"full",
            }));
    } else {
        show::say(shown![Name(scope), " ", selected, "/", total, " ", Name(reason), " · verify all"]);
        for root in review.roots {
            show::say(shown!["* ", Name(&root)]);
        }
        for caller in review.callers {
            show::say(shown!["+ ", Name(&caller)]);
        }
    }
    Ok(())
}
