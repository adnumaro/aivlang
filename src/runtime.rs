//! Compile and package in an isolated directory. The build command never runs the program.
use crate::{
    Diagnostic, backend,
    project::{Checked, Entry},
};
use std::fs;
use std::path::{Path, PathBuf};

pub const TX: &str = include_str!("../runtime/tx.gleam");
pub const JSON: &str = include_str!("../runtime/json.gleam");

pub const BUILTINS: &[(&str, &str)] = &[
    ("aiv/privacy", include_str!("../runtime/privacy.gleam")),
    ("aiv/tx", TX),
    ("aiv/json", JSON),
    (
        "aiv/text",
        r#"@external(erlang, "aiv_json", "size")
pub fn length(s: String) -> Int
@external(erlang, "aiv_json", "trim")
pub fn trim(s: String) -> String
@external(erlang, "aiv_json", "matches")
pub fn matches(s: String, regex: String) -> Bool
"#,
    ),
    (
        "aiv/list",
        "@external(erlang, \"erlang\", \"length\")\npub fn length(items: List(a)) -> Int\n",
    ),
    (
        "aiv/console",
        "@external(erlang, \"aiv_rt\", \"println\")\npub fn println(message: String) -> Nil\n",
    ),
    (
        "aiv/observe",
        "@external(erlang, \"aiv_rt\", \"tap\")\npub fn tap(site: String, value: a) -> a\n",
    ),
    (
        "aiv/clock",
        "@external(erlang, \"aiv_rt\", \"now\")\npub fn now() -> Int\n",
    ),
    (
        "aiv/store",
        "@external(erlang, \"aiv_rt\", \"get_value\")\npub fn get(key: String) -> Result(String, Nil)\n@external(erlang, \"aiv_rt\", \"put_value\")\npub fn put(key: String, value: String) -> Nil\n",
    ),
];

fn tool(program: &str, dir: &Path, args: &[String]) -> Result<(), Diagnostic> {
    let out = aivlang::beam_command(program, &[])
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| {
            Diagnostic::project(
                "B001",
                format!("Could not run {program}. Check that Erlang/OTP is on PATH. {e}"),
            )
        })?;
    if !out.status.success() {
        return Err(Diagnostic::project(
            "B002",
            format!(
                "{program} · {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        ));
    }
    Ok(())
}

pub(crate) fn storage_shape(app: &Checked) -> String {
    if app.mode == Entry::Private {
        // Never allow an unrestricted transaction reader to open this history.
        shape_id("aiv/privacy.Email owner-only v1")
    } else {
        app.vote_shape
            .as_deref()
            .map(shape_id)
            .unwrap_or_else(|| "raw".into())
    }
}

fn storage_host(app: &Checked) -> Result<String, Diagnostic> {
    let (seal, role) = crate::database::contract(app)?;
    let policy = crate::database::policy_template(role, app.mode == Entry::Private)?;
    Ok(format!(
        "{policy}\naiv_storage() -> {{<<\"{}\">>,<<\"{}\">>,\"{}\",<<\"{role}\">>}}.\n{}\n{}\n{}",
        seal.cipher,
        seal.key_id,
        seal.key_env,
        include_str!("../runtime/postgres.hrl"),
        include_str!("../runtime/seal.hrl"),
        include_str!("../runtime/maintenance.hrl")
    ))
}

pub fn compile(app: &Checked, dir: &Path) -> Result<PathBuf, Diagnostic> {
    let entry = app.modules[&app.entry].erlang_name();
    let wrapper = if app.mode == Entry::Private {
        let service = include_str!("../runtime/privacy.erl").replace("$entry", &entry);
        format!(
            "{service}\naiv_shape() -> <<\"{}\">>.\n{}\n{}",
            storage_shape(app),
            include_str!("../runtime/contact_store.hrl"),
            storage_host(app)?
        )
    } else if app.mode != Entry::Console {
        let typed;
        let (mode, call) = if let Some(schema) = &app.vote_shape {
            let id = shape_id(schema);
            typed = format!(
                "{}\naiv_schema() -> {schema}.\naiv_shape() -> <<\"{id}\">>.\n",
                include_str!("../runtime/typed.hrl")
            );
            ("[\"--transaction\"]", typed.as_str())
        } else if app.mode == Entry::Transaction {
            (
                "[\"--transaction\"]",
                concat!(
                    include_str!("../runtime/transaction.hrl"),
                    "\naiv_shape() -> <<\"raw\">>.\n"
                ),
            )
        } else {
            ("[]", "invoke(Input) -> '$entry':main(Input).")
        };
        let worker = include_str!("../runtime/worker.erl")
            .replace("$args", mode)
            .replace("$invoke", call)
            .replace("$entry", &entry);
        if app.mode == Entry::Transaction {
            // Only a checked pure transaction may opt into hosting its own ledger.
            let storage = storage_host(app)?;
            let fallback = "main(_) -> halt(64).";
            let (head, tail) = worker.split_once(fallback).expect("worker main fallback");
            format!(
                "{head}main([\"--ledger\" | Args]) -> ledger(files, Args);\n\
                 main([\"--postgres\" | Args]) -> ledger(postgres, Args);\n\
                 main([\"--verify\",Name]) -> seal_verify(Name);\n\
                 main([\"--key-check\",Name]) -> seal_check(Name);\n\
                 main([\"--migrate\",Name,Cipher,Id,Env]) -> seal_migrate(Name,Cipher,Id,Env);\n\
                 main([\"--import-v1\",Name]) -> seal_import(Name);\n\
                 {fallback}{tail}\n{}\n{storage}",
                include_str!("../runtime/ledger.hrl")
            )
        } else {
            worker
        }
    } else {
        format!(
            "-module(aiv_entry).\n-export([main/1]).\nmain([\"--transaction\"]) -> halt(64);\nmain([\"--ledger\"|_]) -> halt(64);\nmain([\"--postgres\"|_]) -> halt(64);\nmain(_) -> io:setopts([{{encoding,unicode}}]), '{entry}':main(), ok.\n"
        )
    };
    fs::write(dir.join("aiv_entry.erl"), wrapper)?;
    // Every application module is a root. External harnesses may call its
    // public operations even when main does not. The packager links builtins
    // separately, using the imports left after Erlang code generation.
    let mut files = vec!["+deterministic".into(), "aiv_entry.erl".into()];
    for module in app.modules.values() {
        let file = format!("{}.erl", module.erlang_name());
        fs::write(dir.join(&file), backend::generate(module))?;
        files.push(file);
    }
    tool("erlc", dir, &files)?;
    for module in app.builtins.values() {
        let file = format!("{}.erl", module.erlang_name());
        fs::write(dir.join(file), backend::generate(module))?;
    }
    fs::write(
        dir.join("aiv_rt.erl"),
        include_str!("../runtime/aiv_rt.erl"),
    )?;
    fs::write(
        dir.join("aiv_json.erl"),
        include_str!("../runtime/aiv_json.erl"),
    )?;
    fs::write(
        dir.join("package.escript"),
        include_str!("../runtime/package.escript"),
    )?;
    tool("escript", dir, &["package.escript".into()])?;
    Ok(dir.join("program.escript"))
}

pub fn build(root: &Path, app: &Checked) -> Result<PathBuf, Diagnostic> {
    let out = root.join("build");
    if out.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "build/ cannot be a symbolic link.",
        ));
    }
    fs::create_dir_all(&out)?;
    let staging = tempfile::tempdir_in(&out)?;
    let program = compile(app, staging.path())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
    }
    let dest = out.join(format!("{}.escript", app.entry.replace('/', "_")));
    fs::rename(program, &dest)?;
    Ok(dest)
}

pub fn run(app: &Checked, namespace: Option<&str>, provision: bool) -> Result<(), Diagnostic> {
    let protected = app.mode == Entry::Private;
    if namespace.is_some() != protected || (provision && !protected) {
        return Err(Diagnostic::project(
            "P410",
            "Use --postgres NAME only with an encrypted protected email entry. No plaintext fallback is available.",
        ));
    }
    let tmp = tempfile::tempdir()?;
    let program = compile(app, tmp.path())?;
    let inputs = if protected {
        let key = crate::database::contract(app)?.0.key_env.as_str();
        if provision {
            vec![key, "AIV_ADMIN_DATABASE_URL"]
        } else {
            vec![key, "AIV_IDENTITY_FILE", "AIV_DATABASE_URL"]
        }
    } else {
        vec!["AIV_TRACE"]
    };
    let mut command = aivlang::beam_command("escript", &inputs);
    command.arg(program);
    if let Some(ns) = namespace {
        command.args([
            if provision {
                "--provision"
            } else {
                "--protected"
            },
            ns,
        ]);
    }
    if app.mode == Entry::Transaction {
        command.arg("--transaction");
    }
    let status = command.status()?;
    if protected && !status.success() {
        let message = if provision {
            "Provisioning did not confirm a commit. Check the owner connection, key, revision and input. Retry the same envelope."
        } else {
            "The protected reader is unavailable. Check the token directory permissions, service login and storage contract."
        };
        return Err(Diagnostic::project("P411", message));
    }
    if !status.success() {
        return Err(Diagnostic::project(
            "R001",
            format!("The program exited with {status}."),
        ));
    }
    Ok(())
}

pub(crate) fn shape_id(schema: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(schema.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn serve(
    program: &Path,
    namespace: &str,
    port: u16,
    key_env: &str,
) -> Result<(), Diagnostic> {
    if std::env::var_os("AIV_DATABASE_URL").is_none() {
        return Err(Diagnostic::project(
            "I004",
            "Set AIV_DATABASE_URL for a loopback PostgreSQL database.",
        ));
    }
    let mut cmd = aivlang::beam_command("escript", &["AIV_TRACE", "AIV_DATABASE_URL", key_env]);
    cmd.arg(program)
        .args(["--postgres", namespace, "--port", &port.to_string()]);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(cmd.exec().into())
    }
    #[cfg(not(unix))]
    {
        let status = cmd.status()?;
        if status.success() {
            Ok(())
        } else {
            Err(Diagnostic::project(
                "R001",
                format!("Service exited with {status}."),
            ))
        }
    }
}
