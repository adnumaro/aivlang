//! Build from checked sources in a fresh directory. Only the verified archive
//! crosses the boundary into the output directory.
use crate::{Diagnostic, database, infra, pages, project::Checked, runtime, terms};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

const APP: &str = "app.escript";

/// Whether this program can become a bundle in this directory.
pub(crate) fn fits(app: &Checked, plans: &infra::Bundle, out: &Path) -> Result<(), Diagnostic> {
    if !pages::sited(app) {
        database::contract(app)?;
    }
    if !plans.files.is_empty() {
        return Err(Diagnostic::project(
            "P401",
            "Bundle a service or a site without separate infrastructure plans.",
        ));
    }
    if out.file_name().is_none() || out.is_symlink() || out.try_exists()? {
        return Err(Diagnostic::project(
            "B003",
            "Choose a new directory for --out. Existing paths will not be replaced.",
        ));
    }
    Ok(())
}

pub(crate) fn build(
    root: &Path,
    app: &Checked,
    plans: &infra::Bundle,
    out: &Path,
) -> Result<PathBuf, Diagnostic> {
    fits(app, plans, out)?;
    app.corrections.write(root)?;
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
    match pages::sited(app) {
        true => runtime::site(app, dir)?,
        false => runtime::compile(app, dir)?,
    };
    let archive = link(dir)?;
    terms::output(dir, Path::new(APP))?;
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
pub(crate) fn link(dir: &Path) -> Result<PathBuf, Diagnostic> {
    fs::write(
        dir.join("bundle.escript"),
        include_str!("../../../runtime/beam/bundle.escript"),
    )?;
    fs::write(
        dir.join("aiv_bundle.erl"),
        include_str!("../../../runtime/beam/aiv_bundle.erl"),
    )?;
    let pack = runtime::service_command(&[])
        .current_dir(dir)
        .env("ERL_FLAGS", "+S 2:2 +A 1")
        .arg("bundle.escript")
        .stdin(Stdio::null())
        .output()?;
    if !pack.status.success() {
        return Err(Diagnostic::project(
            "B002",
            "Could not package the service. Check the Aiv modules and OTP installation.",
        ));
    }

    // Exercise the same entry point as the deployment host, without even the
    // generated files in its working directory. No project code or DB runs.
    let clean = dir.join("empty");
    fs::create_dir(&clean)?;
    let probe = runtime::service_command(&[])
        .current_dir(clean)
        .env("ERL_FLAGS", "+S 2:2 +A 1")
        .args(["../app.escript", "--check"])
        .stdin(Stdio::null())
        .output()?;
    if !probe.status.success() || probe.stdout != b"OK\n" {
        return Err(Diagnostic::project(
            "B002",
            "Could not load the service under this OTP installation.",
        ));
    }

    let archive = dir.join(APP);
    #[cfg(unix)]
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o755))?;
    Ok(archive)
}
