//! Compile and package in an isolated directory. The build command never runs the program.
use crate::{
    Diagnostic, backend,
    project::{Checked, Entry},
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TX: &str = include_str!("../runtime/tx.gleam");
pub const JSON: &str = include_str!("../runtime/json.gleam");

pub const BUILTINS: &[(&str, &str)] = &[
    ("aiv/tx", TX),
    ("aiv/json", JSON),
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
    let out = Command::new(program)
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

pub fn compile(app: &Checked, dir: &Path) -> Result<PathBuf, Diagnostic> {
    let entry = app.modules[&app.entry].erlang_name();
    let wrapper = if app.mode != Entry::Console {
        let (mode, call) = if app.mode == Entry::Transaction {
            (
                "[\"--transaction\"]",
                include_str!("../runtime/transaction.hrl"),
            )
        } else {
            ("[]", "invoke(Input) -> '$entry':main(Input).")
        };
        include_str!("../runtime/worker.erl")
            .replace("$args", mode)
            .replace("$invoke", call)
            .replace("$entry", &entry)
    } else {
        format!(
            "-module(aiv_entry).\n-export([main/1]).\nmain([\"--transaction\"]) -> halt(64);\nmain(_) -> io:setopts([{{encoding,unicode}}]), '{entry}':main(), ok.\n"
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

pub fn run(app: &Checked) -> Result<(), Diagnostic> {
    let tmp = tempfile::tempdir()?;
    let program = compile(app, tmp.path())?;
    let mut command = Command::new("escript");
    command.arg(program);
    if app.mode == Entry::Transaction {
        command.arg("--transaction");
    }
    let status = command.status()?;
    if !status.success() {
        return Err(Diagnostic::project(
            "R001",
            format!("The program exited with {status}."),
        ));
    }
    Ok(())
}
