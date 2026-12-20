//! Compare two checked Boolean operations over their entire finite domain.
//! The observer never launches either project's entry point or reads its build/.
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

pub(crate) fn run(operation: &str, path: &Path, baseline: &Path) -> Result<(), Diagnostic> {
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
    let request = json!([backend::beam_name(module), name, cases]).to_string();
    let observe = |app| evaluate(app, request.as_bytes(), cases.len()).ok_or_else(incomplete);
    let before = observe(&old.app)?;
    let after = observe(&new.app)?;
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
    let report = json!({
        "ok":true, "scope":"compiled_boolean_operation", "exhaustive":true,
        "operation":operation, "parameters":parameters, "cases":cases.len(), "changed":opened+closed,
        "newly_allowed":opened, "newly_denied":closed,
        "first_newly_allowed":first_opened, "first_newly_denied":first_closed,
        "baseline_base":old.base, "current_base":new.base,
        "unverified":["product_approval","callers","deployed_behavior"]
    });
    writeln!(io::stdout().lock(), "{report}")?;
    Ok(())
}
