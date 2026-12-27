//! Compare two checked Boolean decisions over their entire finite domain.
//! The observer never launches either project's entry point or reads its build/.
//! --expect checks a reviewer-supplied delta. The reviewer must control the
//! file and choose a trusted baseline. Matching cannot establish authority or
//! detect incorrect baseline decisions on rows the reviewer left unchanged.
use aiv_transition::show;
use crate::{Diagnostic, EXT, backend, compose, evidence, operation::Sources, project, runtime};
use aiv_core::{
    ast::{ArgNames, TypedFunction},
    strings::to_snake_case,
    type_::{Type, collapse_links},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::Path,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

const MAX_ARITY: usize = 8;
const MAX_CASES: usize = 256;
const MAX_REVIEW_BYTES: u64 = 64 * 1024;
const OBSERVER: &str = aiv_runtime::OBSERVER;

fn unsupported() -> Diagnostic {
    Diagnostic::project(
        "W001",
        "Choose a public, pure Bool decision with up to eight Bool or public fieldless enum parameters, distinct BEAM tags and at most 256 input tuples.",
    )
}

fn incomplete() -> Diagnostic {
    Diagnostic::project(
        "W003",
        "Incomplete Boolean observation. Check Erlang/OTP and ensure both functions terminate within the time and heap limits.",
    )
}

#[derive(PartialEq)]
struct Parameter {
    name: String,
    label: Option<String>,
    ty: String,
    values: Vec<Value>,
}

fn parameters(app: &project::Checked, fun: &TypedFunction) -> Result<Vec<Parameter>, Diagnostic> {
    let mut seen = BTreeSet::new();
    let mut tags = BTreeSet::from(["false".to_string(), "true".to_string()]);
    let mut count = 1;
    let mut parameters = Vec::new();
    for arg in &fun.arguments {
        let name = match &arg.names {
            ArgNames::Named { name, .. }
            | ArgNames::NamedLabelled { name, .. }
            | ArgNames::Discard { name, .. }
            | ArgNames::LabelledDiscard { name, .. } => name,
        };
        let (ty, values) = if arg.type_.is_bool() {
            (
                "Bool".to_string(),
                vec![Value::Bool(false), Value::Bool(true)],
            )
        } else {
            // Resolve aliases and inference links before looking up the defining
            // module. The same constructor spelling cannot prove type identity.
            let ty = collapse_links(arg.type_.clone());
            let Type::Named {
                package,
                module,
                name,
                arguments,
                ..
            } = ty.as_ref()
            else {
                return Err(unsupported());
            };
            let data = app
                .modules
                .get(module.as_str())
                .filter(|m| m.type_info.package == *package && arguments.is_empty())
                .and_then(|m| m.definitions.custom_types.iter().find(|t| t.name == *name))
                .filter(|t| {
                    t.publicity.is_public()
                        && !t.opaque
                        && t.parameters.is_empty()
                        && !t.constructors.is_empty()
                        && t.constructors.len() <= MAX_CASES
                })
                .ok_or_else(unsupported)?;
            let ty = format!("{module}.{name}");
            let first = seen.insert(ty.clone());
            let mut values = Vec::new();
            for c in &data.constructors {
                let tag = to_snake_case(&c.name);
                // A repeated parameter of the same type reuses its tags.
                if !c.arguments.is_empty()
                    || tag.len() > 255
                    || (first && !tags.insert(tag.to_string()))
                {
                    return Err(unsupported());
                }
                values.push(Value::String(c.name.to_string()));
            }
            (ty, values)
        };
        count *= values.len();
        if count > MAX_CASES {
            return Err(unsupported());
        }
        parameters.push(Parameter {
            name: name.to_string(),
            label: arg.names.get_label().map(|(label, _)| label.to_string()),
            ty,
            values,
        });
    }
    Ok(parameters)
}

type Rows = Vec<Vec<Value>>;

// Extend each prefix in declaration order. The rightmost parameter
// varies fastest and a nullary function retains the single empty row.
fn enumerate(parameters: &[Parameter]) -> Rows {
    let mut rows = vec![vec![]];
    for parameter in parameters {
        let mut next = Vec::with_capacity(rows.len() * parameter.values.len());
        for prefix in rows {
            for value in &parameter.values {
                let mut row = prefix.clone();
                row.push(value.clone());
                next.push(row);
            }
        }
        rows = next;
    }
    rows
}

#[derive(PartialEq)]
struct Contract {
    manifest: String,
    product: Option<String>,
    decision: Option<String>,
    beside: project::Beside,
    parameters: Vec<Parameter>,
}

struct Snapshot {
    app: project::Checked,
    contract: Contract,
    base: String,
    rows: Rows,
    request: String,
}

impl Snapshot {
    fn answers(&self) -> Result<Vec<bool>, Diagnostic> {
        evaluate(&self.app, self.request.as_bytes(), self.rows.len()).ok_or_else(incomplete)
    }
}

fn snapshot(path: &Path, operation: &str) -> Result<Snapshot, Diagnostic> {
    let (module, name) = operation.split_once('.').ok_or_else(unsupported)?;
    let manifest = project::config(path)?;
    let mut sources = project::load(path)?;
    let product = evidence::product(path)?;
    let decision = evidence::decision(path)?;
    let beside = project::Beside::read(path)?;
    let base = compose::input_base(
        EXT,
        &manifest,
        product.as_deref(),
        decision.as_deref(),
        &beside.infra,
        &sources,
    );
    let app = project::check_config(&manifest, &mut sources, &beside)?;
    let fun = app
        .modules
        .get(module)
        .and_then(|ast| {
            ast.definitions.functions.iter().find(|f| {
                f.publicity.is_public() && f.name.as_ref().is_some_and(|(_, n)| n == name)
            })
        })
        .ok_or_else(unsupported)?;
    if !app.effects.get(operation).is_some_and(|row| row.is_empty())
        || !fun.return_type.is_bool()
        || fun.arguments.len() > MAX_ARITY
    {
        return Err(unsupported());
    }
    let parameters = parameters(&app, fun)?;
    let rows = enumerate(&parameters);
    // Only compiler-derived values reach the VM, never reviewer input.
    let mut arguments = rows.clone();
    for value in arguments.iter_mut().flatten() {
        if let Value::String(name) = value {
            *name = to_snake_case(name).to_string();
        }
    }
    let target = aiv_core::erlang::escape_erlang_existing_name(name);
    let request = json!([backend::beam_name(module), target, arguments]).to_string();
    Ok(Snapshot {
        app,
        contract: Contract {
            manifest,
            product,
            decision,
            beside,
            parameters,
        },
        base,
        rows,
        request,
    })
}

// A fresh VM per checked package. The outer deadline also covers VM startup.
// Neither a partial reply nor host diagnostics can become an observed decision.
fn evaluate(app: &project::Checked, request: &[u8], cases: usize) -> Option<Vec<bool>> {
    let temp = tempfile::tempdir().ok()?;
    let dir = temp.path();
    runtime::compile(app, dir).ok()?;
    observe_in(dir, OBSERVER, request, Duration::from_secs(8))?;
    let mut replies = Vec::new();
    fs::File::open(dir.join("votes"))
        .ok()?
        .take(cases as u64 + 1)
        .read_to_end(&mut replies)
        .ok()?;
    (replies.len() == cases && replies.iter().all(|&b| b <= 1))
        .then(|| replies.into_iter().map(|b| b == 1).collect())
}

/// Run one observer over the program already compiled in this directory.
pub(crate) fn observe_in(
    dir: &Path,
    observer: &str,
    request: &[u8],
    limit: Duration,
) -> Option<()> {
    fs::write(dir.join("observer.escript"), observer).ok()?;
    fs::write(dir.join("request.json"), request).ok()?;
    let mut child = aivlang::beam_command("escript", &[])
        .current_dir(dir)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env_remove("ERL_LIBS")
        .arg("observer.escript")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success().then_some(()),
            Ok(None) if start.elapsed() < limit => {
                thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    baseline_base: String,
    operation: String,
    parameters: Vec<String>,
    allow: Rows,
    deny: Rows,
}

struct Expectation {
    sha256: String,
    // None means preserve the old result, never "don't care".
    rows: Vec<Option<bool>>,
}

fn invalid_review() -> Diagnostic {
    Diagnostic::project(
        "W004",
        "Expected a small JSON review with distinct complete rows of booleans or exact constructor names and no extra fields.",
    )
}

impl Expectation {
    fn read(path: &Path, operation: &str, old: &Snapshot) -> Result<Self, Diagnostic> {
        let meta = path.symlink_metadata().map_err(|_| invalid_review())?;
        if !meta.is_file() || meta.len() > MAX_REVIEW_BYTES {
            return Err(invalid_review());
        }
        let mut text = String::new();
        fs::File::open(path)
            .map_err(|_| invalid_review())?
            .take(MAX_REVIEW_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|_| invalid_review())?;
        // Serde also accepts positional arrays for structs. Require a named
        // object and deserialize it directly to reject duplicate keys.
        if text.len() as u64 > MAX_REVIEW_BYTES || !text.trim_start().starts_with('{') {
            return Err(invalid_review());
        }
        let review: Review = serde_json::from_str(&text).map_err(|_| invalid_review())?;
        if review.baseline_base != old.base
            || review.operation != operation
            || !review
                .parameters
                .iter()
                .eq(old.contract.parameters.iter().map(|p| &p.name))
        {
            return Err(Diagnostic::project(
                "W005",
                "The review does not match the baseline ticket, operation or ordered parameters.",
            ));
        }
        let mut rows = vec![None; old.rows.len()];
        for (changes, target) in [(review.allow, true), (review.deny, false)] {
            for inputs in changes {
                // Enum declaration order need not be lexical. Exact membership
                // checks width and JSON types as well as constructor names.
                let i = old
                    .rows
                    .iter()
                    .position(|row| row == &inputs)
                    .ok_or_else(invalid_review)?;
                if rows[i].replace(target).is_some() {
                    return Err(invalid_review());
                }
            }
        }
        Ok(Self {
            sha256: runtime::shape_id(&text),
            rows,
        })
    }

    fn check_directions(&self, before: &[bool], cases: &[Vec<Value>]) -> Result<(), Diagnostic> {
        for (i, &target) in self.rows.iter().enumerate() {
            let old = before[i];
            if target == Some(old) {
                return Err(Diagnostic::project(
                    "W006",
                    format!(
                        "The baseline already returns {old} for inputs [{}]. Every requested change must flip the decision.",
                        cases[i]
                            .iter()
                            .map(Value::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ));
            }
        }
        Ok(())
    }

    fn check_changes(
        &self,
        before: &[bool],
        after: &[bool],
        cases: &[Vec<Value>],
        parameters: &[&String],
        bases: (&str, &str),
    ) -> Result<(), Diagnostic> {
        let (mut missing, mut unexpected) = (0, 0);
        let (mut first_missing, mut first_unexpected) = (None, None);
        for (i, &target) in self.rows.iter().enumerate() {
            let old = before[i];
            let expected = target.unwrap_or(old);
            let actual = after[i];
            if actual != expected {
                let example = || json!({"inputs":cases[i], "before":old, "expected":expected, "after":actual});
                if target.is_some() {
                    missing += 1;
                    first_missing.get_or_insert_with(example);
                } else {
                    unexpected += 1;
                    first_unexpected.get_or_insert_with(example);
                }
            }
        }
        if missing + unexpected != 0 {
            let mut error = Diagnostic::project(
                "W007",
                format!(
                    "Decision changes differ from the review. Missing {missing}, unexpected {unexpected}."
                ),
            );
            error.details = Some(Box::new(json!({
                "expect_sha256":self.sha256, "parameters":parameters, "cases":cases.len(),
                "baseline_base":bases.0, "current_base":bases.1,
                "missing":missing, "unexpected":unexpected,
                "first_missing":first_missing, "first_unexpected":first_unexpected
            })));
            return Err(error);
        }
        Ok(())
    }
}

pub(crate) fn observe(path: &Path, operation: &str) -> Result<(Rows, Vec<bool>), Diagnostic> {
    let app = snapshot(path, operation)?;
    let answers = app.answers()?;
    Ok((app.rows, answers))
}

pub(crate) struct Target {
    pub base: String,
    pub sha256: String,
    pub names: Vec<String>,
    pub types: Vec<String>,
    pub values: Vec<Vec<Value>>,
    pub rows: Rows,
    pub answers: Vec<bool>,
    pub changed: usize,
}

// Complete the requested table using only the pinned baseline and review.
pub(crate) fn target(path: &Path, operation: &str, review: &Path) -> Result<Target, Diagnostic> {
    let old = snapshot(path, operation)?;
    let expected = Expectation::read(review, operation, &old)?;
    let mut answers = old.answers()?;
    expected.check_directions(&answers, &old.rows)?;
    let mut changed = 0;
    for (answer, change) in answers.iter_mut().zip(expected.rows) {
        if let Some(value) = change {
            *answer = value;
            changed += 1;
        }
    }
    let mut target = Target {
        base: old.base,
        sha256: expected.sha256,
        names: Vec::new(),
        types: Vec::new(),
        values: Vec::new(),
        rows: old.rows,
        answers,
        changed,
    };
    for p in old.contract.parameters {
        target.names.push(p.name);
        target.types.push(p.ty);
        target.values.push(p.values);
    }
    Ok(target)
}

pub(crate) fn run(
    operation: &str,
    path: &Path,
    baseline: &Path,
    expect: Option<&Path>,
    sources: &mut Sources,
) -> Result<(), Diagnostic> {
    let old = snapshot(baseline, operation)?;
    // From here a place belongs to this project.
    *sources = project::load(path)?;
    let new = snapshot(path, operation)?;
    if old.contract != new.contract
        || old.app.mode != new.app.mode
        || old.app.vote_shape != new.app.vote_shape
        || old.app.gate.as_ref().map(|g| &g.digest) != new.app.gate.as_ref().map(|g| &g.digest)
        || old.app.rows.as_ref().map(|r| &r.digest) != new.app.rows.as_ref().map(|r| &r.digest)
    {
        return Err(Diagnostic::project(
            "W002",
            "Keep both project contracts, policies, parameter names, labels, types, constructor lists and order fixed.",
        ));
    }

    let parameters = old
        .contract
        .parameters
        .iter()
        .map(|p| &p.name)
        .collect::<Vec<_>>();
    let cases = &old.rows;
    let review = expect
        .map(|file| Expectation::read(file, operation, &old))
        .transpose()?;
    let before = old.answers()?;
    if let Some(review) = &review {
        review.check_directions(&before, cases)?;
    }
    let after = new.answers()?;
    if let Some(review) = &review {
        review.check_changes(&before, &after, cases, &parameters, (&old.base, &new.base))?;
    }
    let changes = |allowed: bool| {
        let mut count = 0;
        let mut first = None;
        for (i, (&a, &b)) in before.iter().zip(&after).enumerate() {
            if a != b && b == allowed {
                count += 1;
                first.get_or_insert_with(|| json!({"inputs":cases[i],"before":a,"after":b}));
            }
        }
        (count, first)
    };
    let (opened, first_opened) = changes(true);
    let (closed, first_closed) = changes(false);
    let mut report = json!({
        "ok":true, "scope":"compiled_boolean_operation", "exhaustive":true,
        "operation":operation, "parameters":parameters, "cases":cases.len(), "changed":opened+closed,
        "newly_allowed":opened, "newly_denied":closed,
        "first_newly_allowed":first_opened, "first_newly_denied":first_closed,
        "baseline_base":old.base, "current_base":new.base,
        "unverified":["product_approval","callers","deployed_behavior"]
    });
    if let Some(review) = review {
        report["expectation"] = json!({"status":"match","sha256":review.sha256});
    }
    show::json(&report);
    Ok(())
}
