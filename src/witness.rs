//! Compare two checked Boolean operations over their entire finite domain.
//! The observer never launches either project's entry point or reads its build/.
//! --expect checks a reviewer-supplied delta. The reviewer must control the
//! file and choose a trusted baseline. Matching cannot establish authority or
//! detect incorrect baseline decisions on rows the reviewer left unchanged.
use crate::{Diagnostic, EXT, backend, compose, evidence, infra, project, runtime};
use aiv_core::ast::ArgNames;
use serde_json::json;
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

const MAX_ARITY: usize = 8;
const MAX_REVIEW_BYTES: u64 = 64 * 1024;
const OBSERVER: &str = include_str!("../runtime/witness.escript");

fn unsupported() -> Diagnostic {
    Diagnostic::project(
        "W001",
        "Choose a public, pure function with up to eight Bool parameters and a Bool result.",
    )
}

fn incomplete() -> Diagnostic {
    Diagnostic::project(
        "W003",
        "Incomplete Boolean observation. Check Erlang/OTP and ensure both functions terminate within the time and heap limits.",
    )
}

#[derive(PartialEq)]
struct Contract {
    manifest: String,
    product: Option<String>,
    decision: Option<String>,
    inputs: infra::Inputs,
    parameters: Vec<(String, Option<String>)>,
}

struct Snapshot {
    app: project::Checked,
    contract: Contract,
    base: String,
}

fn snapshot(
    path: &Path,
    operation: &str,
    module: &str,
    name: &str,
) -> Result<Snapshot, Diagnostic> {
    let manifest = project::config(path)?;
    let mut sources = project::load(path)?;
    let product = evidence::product(path)?;
    let decision = evidence::decision(path)?;
    let inputs = infra::inputs(path)?;
    let base = compose::input_base(
        EXT,
        &manifest,
        product.as_deref(),
        decision.as_deref(),
        &inputs,
        &sources,
    );
    let app = project::check_config(&manifest, &mut sources)?;
    infra::compile(&inputs, &app)?;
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
        || !fun.arguments.iter().all(|arg| arg.type_.is_bool())
    {
        return Err(unsupported());
    }
    let parameters = fun
        .arguments
        .iter()
        .map(|arg| {
            let name = match &arg.names {
                ArgNames::Named { name, .. }
                | ArgNames::NamedLabelled { name, .. }
                | ArgNames::Discard { name, .. }
                | ArgNames::LabelledDiscard { name, .. } => name,
            };
            (
                name.to_string(),
                arg.names.get_label().map(|(label, _)| label.to_string()),
            )
        })
        .collect();
    Ok(Snapshot {
        app,
        contract: Contract {
            manifest,
            product,
            decision,
            inputs,
            parameters,
        },
        base,
    })
}

// A fresh VM per checked package. The outer deadline also covers VM startup.
// Neither a partial reply nor host diagnostics can become an observed decision.
fn evaluate(app: &project::Checked, request: &[u8], cases: usize) -> Option<Vec<u8>> {
    let temp = tempfile::tempdir().ok()?;
    let dir = temp.path();
    runtime::compile(app, dir).ok()?;
    fs::write(dir.join("witness.escript"), OBSERVER).ok()?;
    fs::write(dir.join("request.json"), request).ok()?;
    let mut child = aivlang::beam_command("escript", &[])
        .current_dir(dir)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env_remove("ERL_LIBS")
        .arg("witness.escript")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() < Duration::from_secs(8) => {
                thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut replies = Vec::new();
    fs::File::open(dir.join("votes"))
        .ok()?
        .take(cases as u64 + 1)
        .read_to_end(&mut replies)
        .ok()?;
    (replies.len() == cases && replies.iter().all(|&b| b <= 1)).then_some(replies)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    baseline_base: String,
    operation: String,
    parameters: Vec<String>,
    allow: Vec<Vec<bool>>,
    deny: Vec<Vec<bool>>,
}

struct Expectation {
    sha256: String,
    // None means preserve the old result, never "don't care".
    rows: Vec<Option<bool>>,
}

fn invalid_review() -> Diagnostic {
    Diagnostic::project(
        "W004",
        "Expected a small JSON review with distinct complete Boolean rows and no extra fields.",
    )
}

impl Expectation {
    fn read(
        path: &Path,
        operation: &str,
        old: &Snapshot,
        cases: &[Vec<bool>],
    ) -> Result<Self, Diagnostic> {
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
                .eq(old.contract.parameters.iter().map(|(name, _)| name))
        {
            return Err(Diagnostic::project(
                "W005",
                "The review does not match the baseline ticket, operation or ordered parameters.",
            ));
        }
        let mut rows = vec![None; cases.len()];
        for (changes, target) in [(review.allow, true), (review.deny, false)] {
            for inputs in changes {
                let i = cases.binary_search(&inputs).map_err(|_| invalid_review())?;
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

    fn check_directions(&self, before: &[u8], cases: &[Vec<bool>]) -> Result<(), Diagnostic> {
        for (i, &target) in self.rows.iter().enumerate() {
            let old = before[i] == 1;
            if target == Some(old) {
                return Err(Diagnostic::project(
                    "W006",
                    format!(
                        "The baseline already returns {old} for inputs {:?}. Every requested change must flip the decision.",
                        cases[i]
                    ),
                ));
            }
        }
        Ok(())
    }

    fn check_changes(
        &self,
        before: &[u8],
        after: &[u8],
        cases: &[Vec<bool>],
        parameters: &[&String],
        bases: (&str, &str),
    ) -> Result<(), Diagnostic> {
        let (mut missing, mut unexpected) = (0, 0);
        let (mut first_missing, mut first_unexpected) = (None, None);
        for (i, &target) in self.rows.iter().enumerate() {
            let old = before[i] == 1;
            let expected = target.unwrap_or(old);
            let actual = after[i] == 1;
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

pub(crate) fn run(
    operation: &str,
    path: &Path,
    baseline: &Path,
    expect: Option<&Path>,
) -> Result<(), Diagnostic> {
    let (module, name) = operation.split_once('.').ok_or_else(unsupported)?;
    let old = snapshot(baseline, operation, module, name)?;
    let new = snapshot(path, operation, module, name)?;
    if old.contract != new.contract
        || old.app.mode != new.app.mode
        || old.app.vote_shape != new.app.vote_shape
        || old.app.gate.as_ref().map(|g| &g.digest) != new.app.gate.as_ref().map(|g| &g.digest)
    {
        return Err(Diagnostic::project(
            "W002",
            "Keep both project contracts, policies, parameter names, labels and order fixed.",
        ));
    }

    let parameters = old
        .contract
        .parameters
        .iter()
        .map(|(n, _)| n)
        .collect::<Vec<_>>();
    let arity = parameters.len();
    // Enumerate in parameter order, false before true. A nullary function
    // has one case, the empty argument list.
    let cases = (0..(1usize << arity))
        .map(|i| {
            (0..arity)
                .rev()
                .map(|bit| (i >> bit) & 1 == 1)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let review = expect
        .map(|file| Expectation::read(file, operation, &old, &cases))
        .transpose()?;
    // Neither application receives the review or expected results.
    let request = json!([backend::beam_name(module), name, cases]).to_string();
    let observe = |app| evaluate(app, request.as_bytes(), cases.len()).ok_or_else(incomplete);
    let before = observe(&old.app)?;
    if let Some(review) = &review {
        review.check_directions(&before, &cases)?;
    }
    let after = observe(&new.app)?;
    if let Some(review) = &review {
        review.check_changes(&before, &after, &cases, &parameters, (&old.base, &new.base))?;
    }
    let changes = |allowed: bool| {
        let mut count = 0;
        let mut first = None;
        for (i, (&a, &b)) in before.iter().zip(&after).enumerate() {
            if a != b && (b == 1) == allowed {
                count += 1;
                first.get_or_insert_with(|| json!({"inputs":cases[i],"before":a==1,"after":b==1}));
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
    writeln!(io::stdout().lock(), "{report}")?;
    Ok(())
}
