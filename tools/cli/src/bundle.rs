//! Build from checked sources in a fresh directory. Only the verified archive
//! crosses the boundary into the output directory.
use crate::{Diagnostic, database, infra, project::Checked, runtime};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

const APP: &str = "app.escript";

pub(crate) fn build(
    app: &Checked,
    plans: &infra::Bundle,
    out: &Path,
) -> Result<PathBuf, Diagnostic> {
    database::contract(app)?;
    if !plans.files.is_empty() {
        return Err(Diagnostic::project(
            "P401",
            "Bundle a PostgreSQL entry without separate infrastructure plans.",
        ));
    }
    if out.file_name().is_none() || out.is_symlink() || out.try_exists()? {
        return Err(Diagnostic::project(
            "B003",
            "Choose a new directory for --out. Existing paths will not be replaced.",
        ));
    }
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut staging = tempfile::Builder::new();
    #[cfg(unix)]
    staging.permissions(fs::Permissions::from_mode(0o700));
    let stage = staging.tempdir_in(parent)?;
    let dir = stage.path();
    runtime::compile(app, dir)?;
    let archive = link(app, dir)?;
    // Reserve the directory exclusively, even if a concurrent build won
    // the race after the original check. Never overwrite an existing file.
    fs::create_dir(out)?;
    let dest = out.join(APP);
    if let Err(error) = fs::hard_link(archive, &dest) {
        let _ = fs::remove_dir(out);
        return Err(error.into());
    }
    Ok(dest)
}

/// Link the program once, before credentials or deployment files exist.
pub(crate) fn link(app: &Checked, dir: &Path) -> Result<PathBuf, Diagnostic> {
    fs::write(
        dir.join("bundle.escript"),
        include_str!("../../../runtime/beam/bundle.escript"),
    )?;
    fs::write(
        dir.join("aiv_bundle.erl"),
        include_str!("../../../runtime/beam/aiv_bundle.erl"),
    )?;
    // The checked service determines the driver. An installed Postgrex tree
    // and the builder's library path have no role in an embedded service.
    let embedded = runtime::embedded_postgres(app);
    let mut command = if embedded {
        let mut cmd = aivlang::beam_command("escript", &[]);
        cmd.env_remove("ERL_LIBS");
        cmd
    } else {
        runtime::driver_command(&[])
    };
    let pack = command
        .current_dir(dir)
        .env("ERL_FLAGS", "+S 2:2 +A 1")
        .arg("bundle.escript")
        .args(embedded.then_some("--embedded-postgres"))
        .stdin(Stdio::null())
        .output()?;
    if !pack.status.success() {
        return Err(Diagnostic::project(
            "B002",
            if embedded {
                "Could not package the embedded PostgreSQL service. Check the Aiv modules and OTP installation."
            } else {
                "Could not package Postgrex. Run aivk prepare PROJECT or check the builder's ERL_LIBS."
            },
        ));
    }

    // Exercise the same entry point as the deployment host, without even the
    // generated files in its working directory. No project code or DB runs.
    let clean = dir.join("empty");
    fs::create_dir(&clean)?;
    let probe = aivlang::beam_command("escript", &[])
        .current_dir(clean)
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 2:2 +A 1")
        .args(["../app.escript", "--check"])
        .stdin(Stdio::null())
        .output()?;
    if !probe.status.success() || probe.stdout != b"OK\n" {
        return Err(Diagnostic::project(
            "B002",
            if embedded {
                "Could not load the embedded PostgreSQL service under this OTP installation."
            } else {
                "Could not start the bundled Postgrex driver under this OTP installation."
            },
        ));
    }

    let archive = dir.join(APP);
    #[cfg(unix)]
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o755))?;
    Ok(archive)
}
