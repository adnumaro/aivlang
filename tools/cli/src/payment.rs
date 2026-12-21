//! Bind the operations that settle an uncertain external effect. The program
//! decides every transition. The packaged host commits the intent, calls the
//! provider with no transaction open and commits what the program concluded.
use crate::{Diagnostic, backend, operation::InterfaceType as Ty, outbound, project::Checked};
#[cfg(feature = "server")]
use crate::{database, runtime};
use aiv_core::{ast::TypedFunction, type_::PRELUDE_MODULE_NAME};
use aiv_transition::Payment;
use std::collections::BTreeMap;

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::project("N201", message)
}

fn prelude(ty: &Ty, expected: &str) -> bool {
    matches!(ty, Ty::Named(_, module, name, args)
        if module == PRELUDE_MODULE_NAME && name == expected && args.is_empty())
}

fn find<'a>(app: &'a Checked, key: &str) -> Option<&'a TypedFunction> {
    let (module, name) = key.split_once('.')?;
    app.policies
        .get(module)
        .filter(|policy| policy.exports.contains(name))?;
    crate::describe::find(app, key).ok()
}

/// The record needs a deadline that the host stamps and a visible stage.
fn record(app: &Checked, ty: &Ty) -> bool {
    let Ty::Named(_, module, name, _) = ty else {
        return false;
    };
    let types = |module: &str, name: &str| {
        app.modules.get(module).and_then(|m| {
            m.definitions
                .custom_types
                .iter()
                .find(|t| t.name.as_str() == name)
        })
    };
    let field = |wanted: &str| {
        types(module, name)?
            .constructors
            .first()?
            .arguments
            .iter()
            .find_map(|a| {
                a.label
                    .as_ref()
                    .is_some_and(|(_, label)| label == wanted)
                    .then(|| Ty::of(&a.type_, &mut BTreeMap::new()))
            })
    };
    field("expires").is_some_and(|t| prelude(&t, "Int"))
        && field("stage").is_some_and(|t| {
            matches!(&t, Ty::Named(_, m, n, _) if types(m, n)
                .is_some_and(|t| t.constructors.iter().all(|c| c.arguments.is_empty())))
        })
}

pub fn check(app: &Checked, payment: &Payment) -> Result<(), Diagnostic> {
    if app.vote_shape.is_none() || app.gate.is_some() || !app.canonical {
        return Err(invalid(
            "[payment] requires an edition 4 typed transaction without [access] or [web]. An operator runs it with aivk pay.",
        ));
    }
    if !(1..=2_592_000).contains(&payment.key_seconds) {
        return Err(invalid(
            "Set payment.key_seconds from 1 to 2592000. Never exceed the time that the provider honors a key.",
        ));
    }
    let main = crate::describe::find(app, &format!("{}.main", app.entry))?;
    let of = |f: &TypedFunction| -> (Vec<Ty>, Ty) {
        let mut vars = BTreeMap::new();
        let args = f
            .arguments
            .iter()
            .map(|a| Ty::of(&a.type_, &mut vars))
            .collect();
        (args, Ty::of(&f.return_type, &mut vars))
    };
    let state = of(main).0.swap_remove(1);
    if !record(app, &state) {
        return Err(invalid(
            "The payment record needs stage with a fieldless enum type and expires: Int.",
        ));
    }
    for (role, key, inputs, calls) in [
        ("charge", &payment.charge, &["String"][..], true),
        ("lookup", &payment.lookup, &["String"], true),
        ("event", &payment.event, &["String", "String"], false),
        ("review", &payment.review, &["Int"], false),
    ] {
        let expected = || {
            let effect = if calls {
                " with only Http effects"
            } else {
                ", pure"
            };
            invalid(format!(
                "payment.{role} must name an exported operation ({}, T) -> T{effect}. T is the record of {}.main.",
                inputs.join(", "),
                app.entry
            ))
        };
        let (args, result) = of(find(app, key).ok_or_else(expected)?);
        let effects = &app.effects[key];
        let valid = result == state
            && args.split_last().is_some_and(|(last, first)| {
                *last == state
                    && first.len() == inputs.len()
                    && first.iter().zip(inputs).all(|(ty, name)| prelude(ty, name))
            })
            && effects.is_empty() != calls
            && effects.iter().all(|e| outbound::scope(e).is_some());
        if !valid {
            return Err(expected());
        }
    }
    Ok(())
}

/// The host calls these four functions and no other application code.
#[cfg(feature = "server")]
pub fn host(payment: &Payment) -> String {
    let clause = |role: &str, key: &str, args: &str| {
        let (module, name) = key.split_once('.').expect("checked operation");
        format!(
            "payment_call({role},[{args}]) -> '{}':'{name}'({args})",
            backend::beam_name(module)
        )
    };
    format!(
        "{}\n{};\n{};\n{};\n{}.\npayment_policy() -> {{{},\"{}\"}}.\n",
        [aiv_http::WEB_CODEC, aiv_server::PAYMENT].join("\n"),
        clause("charge", &payment.charge, "A,B"),
        clause("lookup", &payment.lookup, "A,B"),
        clause("event", &payment.event, "A,B,C"),
        clause("review", &payment.review, "A,B"),
        payment.key_seconds,
        payment.webhook_env
    )
}

#[cfg(feature = "server")]
#[derive(clap::ValueEnum, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Commit one intent per stdin line and call the provider once for each new one.
    Submit,
    /// Look up every open payment. Escalate it for review after its key expires.
    Reconcile,
    /// Apply signed provider events from stdin, one JSON line each.
    Events,
    /// Print the stage of every payment without calling the provider.
    Status,
}

#[cfg(feature = "server")]
#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(value_enum)]
    step: Step,
    #[command(flatten)]
    pub(crate) db: database::Target,
}

#[cfg(feature = "server")]
pub(crate) fn run(app: &Checked, args: &Args) -> Result<(), Diagnostic> {
    let Some(payment) = &app.payment else {
        return Err(invalid("Declare [payment] in aiv.toml."));
    };
    let step = match args.step {
        Step::Submit => "submit",
        Step::Reconcile => "reconcile",
        Step::Events => "events",
        Step::Status => "status",
    };
    let (seal, _) = database::contract(app)?;
    let mut inputs = vec![seal.key_env.as_str(), "AIV_DATABASE_URL"];
    // Each step receives only the credential that it uses.
    match args.step {
        Step::Submit | Step::Reconcile => {
            inputs.extend(outbound::secrets(&app.outbound));
        }
        Step::Events => inputs.push(&payment.webhook_env),
        Step::Status => (),
    }
    outbound::present(&inputs)?;
    inputs.push(outbound::CA_FILE);
    let dir = tempfile::tempdir()?;
    let program = runtime::compile_with_admin(app, dir.path(), &host(payment))?;
    let status = runtime::service_command(&inputs)
        .arg(program)
        .args(["--payment", step, &args.db.postgres])
        .status()?;
    if !status.success() {
        return Err(Diagnostic::project(
            "N202",
            "The payment host stopped before confirming every line. Run aivk pay reconcile before submitting again.",
        ));
    }
    Ok(())
}
