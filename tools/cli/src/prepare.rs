//! Resolve optional components from the checked program. Only the Kit owns
//! installers, paths and package pins. Never run a project installation hook.
use crate::{Diagnostic, database::Storage, external, project::Checked, runtime};
use serde_json::json;
use std::{fs, io, path::Path, process::Stdio};

const DRIVER: &str = "postgres";

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::project("X107", message)
}

fn directory(path: &Path) -> Result<bool, Diagnostic> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err(invalid(
            "Expected a real directory in the Kit installation.",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn verify(app: &Checked, bin: &Path, name: &str) -> Result<(), Diagnostic> {
    if name == DRIVER {
        return verify_driver(&bin.join("aiv-libs"));
    }
    let temp = tempfile::tempdir()?;
    external::link_at(app, temp.path(), &bin.join("aiv-beam"), &[name])
}

#[cfg(not(feature = "server"))]
fn verify_driver(_: &Path) -> Result<(), Diagnostic> {
    Err(crate::server_required())
}

#[cfg(feature = "server")]
fn verify_driver(driver: &Path) -> Result<(), Diagnostic> {
    let temp = tempfile::tempdir()?;
    fs::write(
        temp.path().join("bundle.escript"),
        include_bytes!("../../../runtime/beam/bundle.escript"),
    )?;
    let out = aivlang::beam_command("escript", &[])
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .current_dir(temp.path())
        .args(["bundle.escript", "--check-driver"])
        .arg(driver)
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() || out.stdout != b"OK\n" {
        return Err(invalid(
            "PostgreSQL driver verification failed. Check OTP and the Kit driver inventory.",
        ));
    }
    Ok(())
}

fn install(app: &Checked, bin: &Path, name: &str) -> Result<bool, Diagnostic> {
    let adapters = bin.join("aiv-beam");
    let relative = if name == DRIVER {
        Path::new("aiv-libs").to_path_buf()
    } else {
        Path::new("aiv-beam").join(name)
    };
    let dest = bin.join(&relative);
    // The operator's code path also takes precedence in driver_command.
    // Never install into it or approve an ambiguous set of search paths.
    if name == DRIVER
        && let Some(paths) = std::env::var_os("ERL_LIBS")
    {
        let paths = std::env::split_paths(&paths).collect::<Vec<_>>();
        if paths.len() != 1 || !paths[0].is_absolute() {
            return Err(invalid(
                "Unset ERL_LIBS or supply a single absolute driver directory.",
            ));
        }
        if paths[0] != dest {
            verify_driver(&paths[0])?;
            return Ok(false);
        }
    }
    if name != DRIVER {
        directory(&adapters)?;
    }
    if directory(&dest)? {
        verify(app, bin, name)?;
        return Ok(false);
    }

    // Serialize cold prepares across processes. Lock the existing Kit
    // directory so there is no stale lock file after interruption.
    let lock = fs::File::open(bin)?;
    lock.lock()?;
    if name != DRIVER {
        directory(&adapters)?;
    }
    if directory(&dest)? {
        verify(app, bin, name)?;
        return Ok(false);
    }

    // Both installers operate in a fresh tree with only compiler-owned inputs.
    // A package must pass its normal inventory check before it becomes visible.
    let mut staging = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging.permissions(fs::Permissions::from_mode(0o700));
    }
    let stage = staging.tempdir_in(bin)?;
    let root = stage.path();
    let mut cmd = aivlang::beam_command("sh", &["HEX_OFFLINE"]);
    cmd.current_dir(root)
        .env_remove("ERL_FLAGS")
        .env_remove("ERL_LIBS")
        .stdin(Stdio::null())
        .arg("install.sh");
    if name == DRIVER {
        #[cfg(not(feature = "server"))]
        return Err(crate::server_required());
        #[cfg(feature = "server")]
        {
            // Respect the operator's toolchain and offline registry. Never
            // resolve a project-relative path or inherit application secrets.
            for key in [
                "MIX_HOME",
                "MIX_ARCHIVES",
                "MIX_REBAR3",
                "HEX_HOME",
                "HEX_CACERTS_PATH",
            ] {
                if let Some(value) = std::env::var_os(key)
                    && Path::new(&value).is_absolute()
                {
                    cmd.env(key, value);
                }
            }
            let dir = root.join("packages/postgres");
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("mix.exs"), aiv_postgres::MIX)?;
            fs::write(dir.join("mix.lock"), aiv_postgres::LOCK)?;
            fs::write(root.join("install.sh"), aiv_postgres::INSTALL)?;
        }
    } else {
        fs::write(root.join("install.sh"), aiv_adapters::INSTALL)?;
        cmd.arg(name);
    }
    // Keep tool output (which may include local paths or proxy settings) out of
    // the machine-readable result. Never fall back to another package or origin.
    if !cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success()
    {
        return Err(invalid(format!(
            "Could not install {name}. Check the pinned download and required tools."
        )));
    }
    let staged_bin = root.join("bin");
    verify(app, &staged_bin, name)?;
    if name != DRIVER && !directory(&adapters)? {
        fs::create_dir(&adapters)?;
    }
    if directory(&dest)? {
        verify(app, bin, name)?;
        return Ok(false);
    }
    fs::rename(staged_bin.join(relative), dest)?;
    Ok(true)
}

pub(crate) fn javascript(plan: bool) -> Result<(), Diagnostic> {
    let report = if plan {
        json!({"ok":true, "plan":true, "kit":"javascript", "required":[], "installed":[]})
    } else if cfg!(feature = "javascript") {
        json!({"ok":true, "plan":false, "required":[], "installed":[]})
    } else {
        return Err(invalid("Use a Kit built with the javascript feature."));
    };
    println!("{report}");
    Ok(())
}

pub(crate) fn run(app: &Checked, infra: bool, plan: bool) -> Result<(), Diagnostic> {
    let mut required = external::required(app);
    if matches!(app.storage, Some(Storage::Transaction(..))) {
        required.push(DRIVER);
    }
    let server = infra || app.storage.is_some() || app.web.is_some();
    let native = crate::project::declares_machine(&app.policies);
    if native && (server || !app.transitions.is_empty()) {
        return Err(Diagnostic::project(
            "N001",
            "Machine programs require a standalone project without services or transitions.",
        ));
    }
    if plan {
        let kit = if native {
            "native"
        } else if server {
            "server"
        } else {
            "console"
        };
        println!(
            "{}",
            json!({"ok":true, "plan":true, "kit":kit, "required":required, "installed":[]})
        );
        return Ok(());
    }
    #[cfg(not(feature = "server"))]
    if server {
        return Err(crate::server_required());
    }
    let mut installed = Vec::new();
    if !required.is_empty() {
        let bin = runtime::kit_bin()?;
        if !directory(&bin)? {
            fs::create_dir_all(&bin)?;
            directory(&bin)?;
        }
        let bin = bin.canonicalize()?;
        for &name in &required {
            if install(app, &bin, name)? {
                installed.push(name);
            }
        }
    }
    println!(
        "{}",
        json!({"ok":true, "plan":plan, "required":required, "installed":installed})
    );
    Ok(())
}
