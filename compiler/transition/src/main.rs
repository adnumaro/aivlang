// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! A standalone compiler for one manifest-bound transition.
//! It has no access to the application runtime, FFI or a project's build scripts.
use aiv_transition::{Diagnostic, configuration, form::lower::Forms, manifest, show};
use clap::{Args, Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Parser)]
#[command(
    name = "aivc",
    version,
    about = "Experimental native compiler for one Aiv integer transition (checked i64)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Action,
}
#[derive(Args)]
struct Target {
    /// Qualified name of the transition fixed by aiv.toml.
    operation: String,
    #[arg(default_value = ".")]
    project: PathBuf,
}
#[derive(Subcommand)]
enum Action {
    /// Describe the transition grammar, field order and native limits.
    Teach(Target),
    /// Validate one transition and its checked-i64 target, without compiling the rest of the app.
    Check(Target),
    /// Compare a proposed body on stdin to a transition on disk. A bounded search cannot prove equivalence.
    Witness {
        #[command(flatten)]
        target: Target,
        #[arg(long, default_value_t=4096, value_parser=clap::value_parser!(u32).range(1..=65536))]
        limit: u32,
    },
    /// Write a self-contained header for Clang to stdout.
    Cpp {
        #[command(flatten)]
        target: Target,
        /// Keep a shared transfer block, even for small route tables.
        #[arg(long)]
        compact: bool,
    },
    /// Compile a standalone row processor with clang++ (never overwrite a file).
    Build {
        #[command(flatten)]
        target: Target,
        #[arg(short, long)]
        output: PathBuf,
    },
}

fn file(path: &Path) -> Result<String, Diagnostic> {
    if path.is_symlink() || !path.is_file() {
        return Err(Diagnostic::project(
            "IO01",
            format!("Expected a regular file at {}.", path.display()),
        ));
    }
    fs::read_to_string(path).map_err(|e| Diagnostic::project("IO01", e.to_string()))
}

fn build(header: &str, output: &Path) -> Result<(), Diagnostic> {
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let io = |e: std::io::Error| Diagnostic::project("IO01", e.to_string());
    let tmp = tempfile::tempdir().map_err(io)?;
    fs::write(tmp.path().join("step.hpp"), header).map_err(io)?;
    fs::write(tmp.path().join("main.cpp"), include_str!("runner.cpp")).map_err(io)?;
    let target = tempfile::Builder::new()
        .prefix(".aivc-")
        .tempfile_in(dir)
        .map_err(io)?
        .into_temp_path();
    let status = Command::new("clang++")
        .args(["-std=c++23", "-O3", "-DNDEBUG"])
        .arg(tmp.path().join("main.cpp"))
        .arg("-o")
        .arg(&target)
        .status()
        .map_err(|e| Diagnostic::project("N002", format!("Could not launch clang++ · {e}")))?;
    if !status.success() {
        return Err(Diagnostic::project("N002", "The native toolchain failed."));
    }
    target.persist_noclobber(output).map_err(|e| io(e.error))?;
    Ok(())
}

fn execute(cmd: Action) -> Result<(), Diagnostic> {
    let target = match &cmd {
        Action::Teach(t)
        | Action::Check(t)
        | Action::Witness { target: t, .. }
        | Action::Cpp { target: t, .. }
        | Action::Build { target: t, .. } => t,
    };
    let root = &target.project;
    let own = file(&root.join("aiv.toml"))?;
    configuration(&own)?;
    // A service outside the program is nothing that a transition can reach.
    let tables = Forms::read(root)?.tables();
    let tables = tables.map_err(|wrong| wrong.into_iter().next().expect("something is wrong"))?;
    let config = manifest(&format!("{own}\n{tables}"))?;
    let op = &target.operation;
    let schema = config.transitions.get(op).ok_or_else(|| {
        Diagnostic::project("R010", "Select a declared transition as module.function.")
    })?;
    let (module, name) = op.split_once('.').expect("validated transition");
    if matches!(cmd, Action::Teach(_)) {
        show::page(&schema.lesson(op));
        show::say(
            "Native only · signed 64-bit inputs and intermediate values. Reject overflow. Row order is balances, metadata, inputs. Output replaces inputs with status."
                .into(),
        );
        return Ok(());
    }
    let mut path = root.to_owned();
    for segment in std::iter::once("src").chain(module.split('/')) {
        path.push(segment);
        if path.is_symlink() {
            return Err(Diagnostic::project(
                "A004",
                "Symbolic links are forbidden in transition paths.",
            ));
        }
    }
    path.set_extension("aivl");
    let body = file(&path)?;
    if let Action::Witness { limit, .. } = &cmd {
        let next = std::io::read_to_string(std::io::stdin().lock())
            .map_err(|e| Diagnostic::project("IO01", e.to_string()))?;
        show::json(&serde_json::json!(schema.witness(module, name, &body, &next, *limit as usize)?));
        return Ok(());
    }
    let header = if matches!(cmd, Action::Cpp { compact: true, .. }) {
        schema.cpp_compact(module, name, &body)?
    } else {
        schema.cpp(module, name, &body)?
    };
    match &cmd {
        Action::Teach(_) | Action::Witness { .. } => unreachable!(),
        Action::Check(_) => {
            show::json(&serde_json::json!({"ok":true,"target":"checked-i64","operation":op}));
        }
        Action::Cpp { .. } => show::exact(&header),
        Action::Build { output, .. } => build(&header, output)?,
    }
    Ok(())
}

fn main() -> ExitCode {
    if let Err(d) = execute(show::arguments::<Cli>(std::env::args_os().collect()).0.cmd) {
        show::json_error(
            &serde_json::json!({"ok":false,"code":d.code,"message":d.message,"module":d.module,"byte":d.offset}),
        );
        return show::ended(false);
    }
    show::ended(true)
}
