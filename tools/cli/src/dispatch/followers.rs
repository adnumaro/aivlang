//! Optional protected-publication inbox. Keep user modules and bearer tokens
//! out of the database host. Only this Kit-owned policy is linked.
use super::Args;
use crate::{Diagnostic, backend, project, project::Checked, runtime};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::Stdio;

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
pub(super) enum Action {
    Install,
    Follow,
    Unfollow,
    Status,
    Deliver,
    Receipt,
}

const POLICY: &str = r#"main = classify(0, -1, 1, False)

classify joined departed revision delivered = case joined < revision && (departed < 0 || departed >= revision)
  False -> "excluded"
  True -> case delivered
    True -> "sent"
    False -> case departed < 0
      True -> "pending"
      False -> "withdrawn"
"#;

fn policy() -> Result<String, Diagnostic> {
    let checked = project::check_config(
        "entry='notification'\n[modules.notification]\nexports=['main','classify']\n",
        &mut BTreeMap::from([("notification".to_owned(), POLICY.to_owned())]),
        &Default::default(),
    )?;
    Ok(backend::generate(
        &checked.modules["notification"],
        &checked.effects,
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscription {
    chapter: String,
    recipient: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    chapter: String,
    token: String,
}

fn request(action: Action) -> Result<String, Diagnostic> {
    let invalid = || {
        Diagnostic::project(
            "Q501",
            "Provide a chapter and a lowercase 64-digit hexadecimal recipient (token for receipt) as a JSON object on stdin.",
        )
    };
    let hex = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(1025)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() > 1024 {
        return Err(invalid());
    }
    let (chapter, recipient) = if action == Action::Receipt {
        let Lookup { chapter, token } = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if !hex(&token) {
            return Err(invalid());
        }
        (chapter, runtime::shape_id(&token))
    } else {
        let Subscription { chapter, recipient } =
            serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        (chapter, recipient)
    };
    if !hex(&recipient)
        || !(1..=128).contains(&chapter.len())
        || !chapter
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
    {
        return Err(invalid());
    }
    Ok(format!("{chapter}\n{recipient}\n"))
}

pub(super) fn execute(
    app: &Checked,
    opts: &Args,
    action: Action,
    on: &str,
    ledger_key: &str,
) -> Result<serde_json::Value, Diagnostic> {
    use clap::ValueEnum;
    let field = on.split_once('=').unwrap().0;
    if !app
        .gate
        .as_ref()
        .is_some_and(|gate| gate.can_read("member", field))
        || !app.shards().is_empty()
        || opts.receiver.is_some() != (action == Action::Install)
        || matches!(
            ledger_key,
            "AIV_FOLLOWERS_KEY" | "AIV_FOLLOWERS_DATABASE_URL"
        )
    {
        return Err(Diagnostic::project(
            "Q501",
            "Use a single protected ledger with a member-readable publication field and independent keys. Supply --receiver only for --followers install.",
        ));
    }
    let mut inputs = vec![ledger_key, "AIV_FOLLOWERS_KEY"];
    let mut payload = String::new();
    if matches!(action, Action::Follow | Action::Unfollow | Action::Receipt) {
        payload = request(action)?;
    }
    let temp = tempfile::tempdir()?;
    if matches!(action, Action::Install | Action::Follow | Action::Unfollow) {
        inputs.push("AIV_ADMIN_DATABASE_URL");
    } else {
        inputs.extend(["AIV_DATABASE_URL", "AIV_FOLLOWERS_DATABASE_URL"]);
        std::fs::write(temp.path().join("aivapp@@notification.erl"), policy()?)?;
    }
    let host = temp.path().join("followers.escript");
    std::fs::write(
        &host,
        format!(
            "{}\n{}\naiv_shape() -> <<\"{}\">>.\n{}\n",
            aiv_server::FOLLOWERS,
            aiv_server::FOLLOWERS_SCHEMA,
            runtime::storage_shape(app),
            runtime::storage_host(app)?
        ),
    )?;

    let error = || {
        Diagnostic::project(
            "Q502",
            "Follower operation unconfirmed. Verify the ledger, receiver, credentials and bindings before retrying.",
        )
    };
    let mut child = runtime::service_command(&inputs)
        .arg(&host)
        .arg(&opts.db.postgres)
        .arg(on)
        .arg(action.to_possible_value().unwrap().get_name())
        .args(&opts.receiver)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| error())?;
    let submitted = child.stdin.take().unwrap().write_all(payload.as_bytes());
    let output = child.wait_with_output().map_err(|_| error())?;
    if submitted.is_err() || !output.status.success() {
        return Err(crate::database::stopped(output.status, error));
    }
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| error())?;
    if reply["ok"] != true {
        return Err(error());
    }
    Ok(reply)
}
