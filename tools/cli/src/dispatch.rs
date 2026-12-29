//! Compile a typed ledger selector into a supervised local inbox consumer.
//! The dispatcher is packaged separately from every application executable.
use crate::{Diagnostic, database, delivery::selector, outbound, project::Checked};
use aiv_transition::{
    show::{self, Foreign, Message, Name, Shown},
    shown,
};
mod followers;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(flatten)]
    pub(crate) db: database::Target,
    /// Top-level enum field and tag. Omit for an approved publication.
    #[arg(long)]
    on: Option<String>,
    /// Install an isolated inbox as the deployment owner for this existing login.
    #[arg(long, value_name="ROLE", conflicts_with_all=["stage_only", "cancel"])]
    install: Option<String>,
    /// Let a new queue for an external call also send the commits that already exist
    /// and still wait. What the installed queue sent or an operator closed stays closed.
    #[arg(long, requires = "install")]
    include_history: bool,
    /// Replace a queue whose dispatch key is lost. Each delivery that cannot be read
    /// without it goes to the review and stays there until --cancel. None is sent.
    #[arg(long, requires = "install")]
    unread_to_review: bool,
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
    /// This covers the answers that a review has shown. "unseen" counts the others.
    #[arg(long, value_name = "TICKET")]
    cancel: Option<String>,
    /// Maximum concurrent workers in this invocation.
    #[arg(long, default_value_t=2, value_parser=clap::value_parser!(u8).range(1..=4))]
    workers: u8,
    /// Maximum staged queue depth and work budget per invocation.
    #[arg(long, default_value_t=64, value_parser=clap::value_parser!(u16).range(1..=4096))]
    limit: u16,
}

impl Args {
    /// Whether this pass sends. Every other mode looks at the queue, prepares
    /// it or takes a ticket out of it.
    pub(crate) fn delivers(&self) -> bool {
        self.install.is_none() && !self.status && !self.stage_only && self.cancel.is_none()
    }
}

pub(crate) fn run(app: &Checked, opts: &Args) -> Result<(), Diagnostic> {
    let report = execute(app, opts)?;
    show::json(&report);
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
            unread_to_review: false,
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
                "Omit --on and --followers. The form in contracts/queue/ says what this project sends and where.",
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
                "Protected dispatch only supports the approved publication. Name its field, as aivk form access/RECORD publish.field=FIELD, and omit --on.",
            ));
        };
        approved
    } else {
        opts.on.clone().unwrap_or_default()
    };
    if (opts.include_history || opts.unread_to_review) && app.dispatch.is_none() {
        return Err(Diagnostic::project(
            "Q501",
            "Use --include-history and --unread-to-review only with a form in contracts/queue/. A local inbox always covers the whole history.",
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
            "AIV_DISPATCH_KEY" | "AIV_DISPATCH_PREVIOUS_KEY" | "AIV_DISPATCH_DATABASE_URL"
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
    let external = app.dispatch.as_ref().filter(|_| opts.delivers());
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
        app.contracts.release()?;
        let secrets = outbound::credentials(app);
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
        inputs.extend(["AIV_ADMIN_DATABASE_URL", "AIV_DISPATCH_PREVIOUS_KEY"]);
        // An inbox is a local marker and may cover the past. An external call
        // could repeat what an earlier queue already sent.
        let history = if app.dispatch.is_none() || opts.include_history {
            "all"
        } else {
            "new"
        };
        let unread = if opts.unread_to_review {
            "review"
        } else {
            "stop"
        };
        args.extend([
            "install".into(),
            role.clone(),
            history.into(),
            unread.into(),
        ]);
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
            serde_json::Value::Object(lost) if lost.contains_key("unstored") => unstored(lost),
            serde_json::Value::Object(open) => forgotten(open),
            _ => database::stopped(output.status, error),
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

/// The provider answered, and the database refused to keep it. The host had the
/// only copy, so what it said goes to the person who started the pass.
fn unstored(found: &serde_json::Map<String, serde_json::Value>) -> Diagnostic {
    let mut lines = vec![Shown::from(
        "An answer was received and not stored. The database refused it for half a minute, or the queue has another dispatch key by now.",
    )];
    for delivery in found["deliveries"].as_array().into_iter().flatten() {
        let (key, ticket) = (delivery["key"].as_str(), delivery["ticket"].as_str());
        for answer in delivery["answers"].as_array().into_iter().flatten() {
            lines.push(shown![
                Foreign(key.unwrap_or_default()),
                ", ticket ",
                Name(ticket.unwrap_or_default()),
                ": ",
                Foreign(answer.to_string().as_str())
            ]);
        }
    }
    lines.push(Shown::from(
        "This is the only copy. Keep it. A later review may name the delivery without its answer. Settle the record with this one, then close the delivery with --cancel TICKET. Nothing is sent again.",
    ));
    Diagnostic::project("Q505", Message::lines(&lines))
}

/// A new queue has new tickets, so it knows nothing of what is still open.
fn forgotten(found: &serde_json::Map<String, serde_json::Value>) -> Diagnostic {
    let count = |why: &str| found.get(why).and_then(serde_json::Value::as_u64);
    let unread = count("unread").or(count("nameless"));
    let open = unread.or(count("open")).unwrap_or(0);
    let deliveries = if open == 1 {
        " delivery"
    } else {
        " deliveries"
    };
    let verb = if unread.is_some() {
        "cannot read "
    } else {
        "would forget "
    };
    let mut lines = vec![shown![
        "The new queue ",
        verb,
        open,
        deliveries,
        ". Nothing was installed or removed."
    ]];
    let mut advice = std::collections::BTreeSet::new();
    let listed = found["deliveries"].as_array().into_iter().flatten();
    for delivery in listed {
        let ticket = delivery["ticket"].as_str();
        let key = match delivery["key"].as_str() {
            Some(key) => Foreign(key).into(),
            // Its queue has another dispatch key, and the ledger another storage key.
            None => Shown::from("A record that this key cannot name"),
        };
        let (state, close) = match (delivery["state"].as_str(), ticket) {
            (Some("waiting"), _) => (
                "waiting",
                "waiting: run aivk dispatch with the project that installed the queue. If no queue has sent from this ledger, add --include-history. If one has and is gone, ask the provider and take the decision back.",
            ),
            (Some("removed"), _) => (
                "removed",
                "removed: the record asks for a call that this project does not have. Send or settle it with the project that installed the queue.",
            ),
            (Some("unread"), _) if count("nameless").is_some() => (
                "unread",
                "unread: the installed queue has another dispatch key, and its storage key has changed too. Give the former key as AIV_DISPATCH_PREVIOUS_KEY. Without it nobody can say which records these are.",
            ),
            (Some("unread"), _) => (
                "unread",
                "unread: the installed queue has another dispatch key, so nobody can tell here whether it sent or closed this. Give that key as AIV_DISPATCH_PREVIOUS_KEY. If it is lost, add --unread-to-review. Then none of these is sent, and each one stays in the review until a person closes it.",
            ),
            (Some("escalated"), _) => (
                "escalated",
                "escalated: ask the provider and settle the record. Then close it with --cancel TICKET and the project that installed the queue.",
            ),
            (Some("sending"), _) => (
                "sending",
                "sending: a host may be sending it at this moment, so nobody can close it yet. Its lease ends 40 seconds after the time limit of the call at the latest. Then run aivk dispatch with the project that installed the queue, or close it with --cancel TICKET.",
            ),
            (_, Some(_)) => ("unknown", UNKNOWN),
            (_, None) => (
                "unknown",
                "unknown without a ticket: the queue that sent it is gone. Ask the provider and settle the record. If the record has to stay as it is, add --include-history.",
            ),
        };
        lines.push(match ticket {
            Some(ticket) => shown![key, " is ", state, ", ticket ", Name(ticket)],
            None => shown![key, " is ", state],
        });
        advice.insert(close);
    }
    let shown = lines.len() as u64 - 1;
    if open > shown {
        lines.push(shown!["and ", open - shown, " more"]);
    }
    lines.extend(advice.into_iter().map(Shown::from));
    Diagnostic::project("Q504", Message::lines(&lines))
}

const UNKNOWN: &str = "unknown: run aivk dispatch with the project that installed the queue. A lookup or the deadline ends it. Or ask the provider, settle the record and close it with --cancel TICKET.";
