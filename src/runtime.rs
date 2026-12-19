//! Compile and package in an isolated directory. The build command never runs the program.
use crate::{Diagnostic, backend, project::Checked};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BUILTINS: &[(&str, &str)] = &[
    (
        "aiv/console",
        "@external(erlang, \"aiv_rt\", \"println\")\npub fn println(message: String) -> Nil\n",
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
    let mut files = vec!["aiv_rt.erl".into(), "aiv_entry.erl".into()];
    fs::write(
        dir.join("aiv_rt.erl"),
        include_str!("../runtime/aiv_rt.erl"),
    )?;
    fs::write(
        dir.join("aiv_entry.erl"),
        format!(
            "-module(aiv_entry).\n-export([main/1]).\nmain(_) -> io:setopts([{{encoding,unicode}}]), '{entry}':main(), ok.\n"
        ),
    )?;
    for module in app.builtins.values().chain(app.modules.values()) {
        let file = format!("{}.erl", module.erlang_name());
        fs::write(dir.join(&file), backend::generate(module))?;
        files.push(file);
    }
    tool("erlc", dir, &files)?;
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
    let status = Command::new("escript").arg(program).status()?;
    if !status.success() {
        return Err(Diagnostic::project(
            "R001",
            format!("The program exited with {status}."),
        ));
    }
    Ok(())
}
