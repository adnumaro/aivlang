//! Compile a typed ledger selector into a supervised local inbox consumer.
//! The dispatcher is packaged separately from every application executable.
use crate::{Diagnostic, database, delivery::selector, outbound, project::Checked};
mod followers;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(flatten)]
    pub(crate) db: database::Target,
    /// Top-level enum field and tag. Omit for an approved [access] publication.
    #[arg(long)]
    on: Option<String>,
    /// Install an isolated inbox as the deployment owner for this existing login.
    #[arg(long, value_name="ROLE", conflicts_with_all=["stage_only", "cancel"])]
    install: Option<String>,
    /// Let a new queue for an external call also send the commits that already exist
    /// and still wait. Only for a ledger from which no queue has sent them.
    #[arg(long, requires = "install")]
    include_history: bool,
    /// Manage subscriptions or deliver approved publications to follower inboxes.
    #[arg(long, value_enum, conflicts_with_all=["on","install","cancel","status","stage_only","workers","limit"])]
    followers: Option<followers::Action>,
    /// Dedicated PostgreSQL receiver login for --followers install.
    #[arg(long, requires = "followers", value_name = "ROLE")]
    receiver: Option<String>,
    /// Stage eligible work without delivering it.
    #[arg(long, conflicts_with = "cancel")]
    stage_only: bool,
    /// Compare the ledger, attempts and inbox without staging or delivering work.
    #[arg(long, conflicts_with_all = ["install","cancel","stage_only","workers","limit"])]
    status: bool,
    /// Cancel one ticket that was not sent, or close one that a person has settled.
    #[arg(long, value_name = "TICKET")]
    cancel: Option<String>,
    /// Maximum concurrent workers in this invocation.
    #[arg(long, default_value_t=2, value_parser=clap::value_parser!(u8).range(1..=4))]
    workers: u8,
    /// Maximum staged queue depth and work budget per invocation.
    #[arg(long, default_value_t=64, value_parser=clap::value_parser!(u16).range(1..=4096))]
    limit: u16,
}

pub(crate) fn run(app: &Checked, opts: &Args) -> Result<(), Diagnostic> {
    let report = execute(app, opts)?;
    println!("{report}");
    Ok(())
}

pub(crate) fn observe(
    app: &Checked,
    db: database::Target,
    on: Option<String>,
) -> Result<serde_json::Value, Diagnostic> {
    execute(
        app,
        &Args {
            db,
            on,
            install: None,
            include_history: false,
            followers: None,
            receiver: None,
            stage_only: false,
            status: true,
            cancel: None,
            workers: 0,
            limit: 0,
        },
    )
}

fn execute(app: &Checked, opts: &Args) -> Result<serde_json::Value, Diagnostic> {
    use crate::{project::Entry, runtime};
    use std::{fs, process::Stdio};
    let on = if let Some(delivery) = &app.dispatch {
        if opts.on.as_ref().is_some_and(|on| *on != delivery.on) || opts.followers.is_some() {
            return Err(Diagnostic::project(
                "Q501",
                "Omit --on and --followers. This project declares its selector and destination in [dispatch].",
            ));
        }
        delivery.on.clone()
    } else if let Some(gate) = &app.gate {
        let declared = gate
            .policy
            .publish
            .as_ref()
            .map(|field| format!("{field}=Published"));
        let Some(approved) =
            declared.filter(|expected| opts.on.as_ref().is_none_or(|s| s == expected))
        else {
            return Err(Diagnostic::project(
                "Q501",
                "Protected dispatch only supports the approved [access] publication. Declare publish and omit --on.",
            ));
        };
        approved
    } else {
        opts.on.clone().unwrap_or_default()
    };
    if opts.include_history && app.dispatch.is_none() {
        return Err(Diagnostic::project(
            "Q501",
            "Use --include-history only with [dispatch]. A local inbox always covers the whole history.",
        ));
    }
    if app.mode != Entry::Transaction || app.vote_shape.is_none() || selector(app, &on).is_none() {
        return Err(Diagnostic::project(
            "Q501",
            "Use a typed transaction and --on field=Tag with a top-level enum in the proposed record.",
        ));
    }
    let (seal, service) = database::contract(app)?;
    let name = |s: &str| {
        s.len() <= 41
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    };
    if !name(&opts.db.postgres)
        || opts
            .install
            .as_deref()
            .or(opts.receiver.as_deref())
            .is_some_and(|role| {
                !name(role)
                    || role.starts_with("pg_")
                    || matches!(
                        role,
                        "public" | "postgres" | "current_user" | "session_user"
                    )
                    || role == service
            })
        || matches!(
            seal.key_env.as_str(),
            "AIV_DISPATCH_KEY" | "AIV_DISPATCH_DATABASE_URL"
        )
        || opts
            .cancel
            .as_ref()
            .is_some_and(|id| id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(Diagnostic::project(
            "Q501",
            "Use a lowercase namespace, an independent sender login, separate key references and a 64-digit hexadecimal ticket for cancellation.",
        ));
    }

    if let Some(action) = opts.followers {
        return followers::execute(app, opts, action, &on, &seal.key_env);
    }

    // Only the trusted host runs with keys. No user-authored function or source
    // file is part of this executable, including during installation. A delivery
    // to an approved call needs the pure program that builds the request, reads
    // the outcome and votes on the conclusion. The host asks a separate process
    // for each of those and gives it no key, address or credential.
    let temporary = private_directory()?;
    let external = app.dispatch.as_ref().filter(|_| {
        opts.install.is_none() && !opts.status && !opts.stage_only && opts.cancel.is_none()
    });
    let mut file = temporary.path().join("dispatch.escript");
    fs::write(
        &file,
        format!(
            "{}\n{}\naiv_shape() -> <<\"{}\">>.\n{}\n",
            include_str!("../../../runtime/beam/dispatch.escript"),
            aiv_server::DISPATCH_POOL,
            runtime::storage_shape(app),
            runtime::storage_host(app)?
        ),
    )?;
    let mut inputs = vec![seal.key_env.as_str(), "AIV_DISPATCH_KEY"];
    if let Some(delivery) = external {
        // Only this pass sends. Refuse it while a recorded reply disagrees with
        // the declaration. Installation, status, staging and cancellation go on.
        crate::samples::check(&opts.db.path, app)?;
        let secrets: Vec<_> = outbound::secrets(&app.outbound).into_iter().collect();
        outbound::present(&secrets)?;
        inputs.extend(secrets);
        inputs.push(outbound::CA_FILE);
        file = runtime::compile_with_admin(
            app,
            temporary.path(),
            &crate::delivery::host(app, delivery),
        )?;
    }
    let (on, destination) = match &app.dispatch {
        Some(delivery) => crate::delivery::selection(delivery),
        None => (on, "inbox".into()),
    };
    let mut args = vec![opts.db.postgres.clone(), on, destination];
    if let Some(role) = &opts.install {
        inputs.push("AIV_ADMIN_DATABASE_URL");
        // An inbox is a local marker and may cover the past. An external call
        // could repeat what an earlier queue already sent.
        let history = if app.dispatch.is_none() || opts.include_history {
            "all"
        } else {
            "new"
        };
        args.extend(["install".into(), role.clone(), history.into()]);
    } else {
        inputs.extend(["AIV_DATABASE_URL", "AIV_DISPATCH_DATABASE_URL"]);
        if opts.status {
            args.push("status".into());
        } else if let Some(ticket) = &opts.cancel {
            args.extend(["cancel".into(), ticket.clone()]);
        } else {
            args.extend([
                if opts.stage_only { "stage" } else { "deliver" }.into(),
                opts.limit.to_string(),
                opts.workers.to_string(),
            ]);
        }
    }
    let error = || {
        Diagnostic::project(
            "Q502",
            "Dispatch did not confirm completion. Check ledger and inbox bindings, separate logins, database availability, keys and, for a guarded service, that its grants are enabled. Retry with the original selector and dispatch key.",
        )
    };
    let output = crate::runtime::service_command(&inputs)
        .arg(&file)
        .args(external.map(|_| "--dispatch"))
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| error())?;
    if !output.status.success() {
        let found: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        return Err(match &found["refused"] {
            serde_json::Value::String(module) => refusal(module),
            serde_json::Value::Object(open) => forgotten(open),
            _ => error(),
        });
    }
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| error())?;
    if report["ok"] != true {
        return Err(error());
    }
    Ok(report)
}

/// Other users of the machine have no business in the host's directory.
fn private_directory() -> std::io::Result<tempfile::TempDir> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
    }
    #[cfg(not(unix))]
    tempfile::tempdir()
}

/// The queue will not run a module.
fn refusal(found: &str) -> Diagnostic {
    Diagnostic::project(
        "Q501",
        format!(
            "{} Its source passed every check, so the compiler is at fault. Report it with the source of that module. Nothing was claimed or sent.",
            outbound::refused(found, "cannot run in the queue")
        ),
    )
}

/// A new queue has new tickets, so it knows nothing of what is still open.
fn forgotten(found: &serde_json::Map<String, serde_json::Value>) -> Diagnostic {
    use std::fmt::Write;
    let open = found["open"].as_u64().unwrap_or(0);
    let mut text = format!(
        "The new queue would forget {open} open deliver{}. Nothing was installed or removed.",
        if open == 1 { "y" } else { "ies" }
    );
    let mut advice = std::collections::BTreeSet::new();
    let listed = found["deliveries"].as_array().into_iter().flatten();
    let mut shown = 0;
    for delivery in listed {
        shown += 1;
        let state = delivery["state"].as_str().unwrap_or("open");
        let ticket = delivery["ticket"].as_str();
        let key = match delivery["key"].as_str() {
            Some(key) => format!("{key:?}"),
            // Its ticket was made with another dispatch key or record type.
            None => "A record that this key cannot name".into(),
        };
        write!(text, "\n  {key} is {state}").unwrap();
        if let Some(ticket) = ticket {
            write!(text, ", ticket {ticket}").unwrap();
        }
        advice.insert(match (state, ticket) {
            ("waiting", _) => {
                "waiting: run aivk dispatch with the project that installed the queue. If no queue has sent from this ledger, add --include-history. If one has and is gone, ask the provider and take the decision back."
            }
            ("removed", _) => {
                "removed: the record asks for a call that this project does not have. Send or settle it with the project that installed the queue."
            }
            ("escalated", _) => {
                "escalated: ask the provider and settle the record. Then close it with --cancel TICKET and the project that installed the queue."
            }
            (_, Some(_)) => {
                "unknown or sending: run aivk dispatch with the project that installed the queue. A lookup or the deadline ends it."
            }
            (_, None) => {
                "unknown without a ticket: the queue that sent it is gone. Ask the provider and settle the record. If the record has to stay as it is, add --include-history."
            }
        });
    }
    if open > shown {
        write!(text, "\n  and {} more", open - shown).unwrap();
    }
    for line in advice {
        write!(text, "\n{line}").unwrap();
    }
    Diagnostic::project("Q504", text)
}
