//! Direct AArch64 code generation for the checked, first-order Aiv subset.
//! The assembler and static linker run only on the build machine.
mod emit;

use crate::{
    Diagnostic, Policy,
    project::{self, Checked, Entry, Profile},
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Diagnostic>;

fn runtime() -> Result<Checked> {
    let mut sources = BTreeMap::new();
    let mut policies = BTreeMap::new();
    for (name, body, imports) in [
        ("mem", include_str!("../../runtime/arm64/mem.aivl"), ""),
        (
            "codec",
            include_str!("../../runtime/arm64/codec.aivl"),
            "mem",
        ),
        (
            "compare",
            include_str!("../../runtime/arm64/compare.aivl"),
            "codec",
        ),
        (
            "pattern",
            include_str!("../../runtime/arm64/pattern.aivl"),
            "codec mem",
        ),
    ] {
        let mut policy = Policy::default();
        policy.imports.insert("aiv/internal/machine".into());
        policy
            .imports
            .extend(imports.split_whitespace().map(str::to_owned));
        // These private modules are embedded in the Kit. Their equations
        // are checked in a separate project, outside the user's namespace.
        for line in body
            .lines()
            .filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase()))
        {
            let item = line.split_whitespace().next().unwrap();
            policy.exports.insert(item.to_owned());
        }
        policies.insert(name.to_owned(), policy);
        sources.insert(name.to_owned(), body.to_owned());
    }
    project::check_modules_inner(
        "mem".into(),
        policies,
        &mut sources,
        Profile::Aiv(4, Default::default(), false),
        true,
    )
    .map_err(|e| {
        let line = sources
            .get(&e.module)
            .and_then(|s| s.get(..e.offset as usize))
            .map_or(0, |s| s.bytes().filter(|b| *b == 10).count() + 1);
        Diagnostic::project(
            "N002",
            format!(
                "Embedded Aiv runtime {}:{line} · {} · {}",
                e.module, e.code, e.message
            ),
        )
    })
}

fn invoke(mut command: Command, dir: &Path) -> Result<()> {
    let program = command.get_program().to_string_lossy().to_string();
    let out = command
        .current_dir(dir)
        .output()
        .map_err(|e| Diagnostic::project("N004", format!("{program}: {e}")))?;
    if !out.status.success() {
        return Err(Diagnostic::project(
            "N004",
            format!("{program}: {}", String::from_utf8_lossy(&out.stderr)),
        ));
    }
    Ok(())
}

fn linker() -> Command {
    if let Some(path) = std::env::var_os("AIV_LD_LLD") {
        return Command::new(path);
    }
    // A standard Rust distribution also supplies an LLD driver.
    if let Ok(out) = Command::new("rustc")
        .args(["--print", "target-libdir"])
        .output()
        && out.status.success()
        && let Some(base) = Path::new(String::from_utf8_lossy(&out.stdout).trim()).parent()
        && base.join("bin/rust-lld").is_file()
    {
        let mut cmd = Command::new(base.join("bin/rust-lld"));
        cmd.args(["-flavor", "gnu"]);
        return cmd;
    }
    Command::new("ld.lld")
}

pub(super) fn build(root: &Path, app: &Checked) -> Result<PathBuf> {
    if !app.canonical
        || app.mode != Entry::Console
        || !app.transitions.is_empty()
        || app.gate.is_some()
        || app.web.is_some()
        || !app.external.is_empty()
    {
        return Err(Diagnostic::project(
            "N001",
            "Freestanding ARM64 requires a standalone Edition 4 project with main().",
        ));
    }
    let lib = runtime()?;
    let assembly = emit::program(app, &lib)?;
    let dir = root.join("build");
    if dir.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "build/ cannot be a symbolic link.",
        ));
    }
    fs::create_dir_all(&dir)?;
    let tmp = tempfile::tempdir_in(&dir)?;
    let work = tmp.path();
    fs::write(work.join("program.s"), assembly)?;
    let mut assembler =
        Command::new(std::env::var_os("AIV_CLANG").unwrap_or_else(|| "clang".into()));
    assembler.args([
        "--target=aarch64-linux-gnu",
        "-c",
        "program.s",
        "-o",
        "program.o",
    ]);
    invoke(assembler, work)?;
    let mut ld = linker();
    ld.args([
        "-m",
        "aarch64elf",
        "-static",
        "--no-undefined",
        "--gc-sections",
        "--fatal-warnings",
        "-z",
        "noexecstack",
        "-e",
        "_start",
        "-o",
        "program",
        "program.o",
    ]);
    invoke(ld, work)?;
    let stem = app.entry.replace('/', "_");
    let dest = dir.join(format!("{stem}.elf"));
    fs::rename(work.join("program.s"), dir.join(format!("{stem}.s")))?;
    fs::rename(work.join("program"), &dest)?;
    Ok(dest)
}
