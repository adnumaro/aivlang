//! Experimental whole-project emitter for purpose-built, pure clients.
//! All source modules that others can use are distributed, including private helpers in those
//! files.
//! Never build a client by stripping effects or access checks from a service.
use crate::{Diagnostic, backend, loops, project, runtime, terms};
use aiv_javascript as javascript;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Diagnostic>;

pub(super) fn build(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<PathBuf> {
    let app = project::check_client(root, sources)?;
    // The forms that this build reads are the ones that somebody has to have approved.
    app.contracts.granted()?;
    let dir = root.join("build");
    let dest = dir.join("js");
    if dir.is_symlink() || dest.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "Generated output cannot be a symbolic link.",
        ));
    }
    fs::create_dir_all(&dir)?;
    let stage = tempfile::tempdir_in(&dir)?;
    let next = stage.path().join("next");
    let previous = stage.path().join("previous");
    fs::create_dir(&next)?;
    fs::write(next.join(javascript::RUNTIME), javascript::PRELUDE)?;
    fs::write(next.join("LICENCE"), javascript::LICENCE)?;
    let mut keeps = false;
    let mut computes = false;
    for (name, module) in app.modules.iter().filter(|(name, _)| app.ships(name)) {
        let kept = backend::values(module, &app.effects);
        keeps |= !kept.is_empty();
        let output = javascript::emit(&loops::direct(module), &sources[name], &kept);
        let output = output.map_err(|error| {
            let why = "This integer exceeds JavaScript's safe precision.";
            let error = Diagnostic::at("J002", name, error.offset, why);
            app.corrections.refused(error, sources)
        })?;
        computes |= output.contains(javascript::NUMBER);
        let path = next.join(format!("{name}.mjs"));
        fs::create_dir_all(path.parent().expect("module has an output directory"))?;
        fs::write(path, output)?;
    }
    if keeps {
        fs::write(next.join(javascript::VALUE), javascript::VALUES)?;
    }
    if computes {
        fs::write(next.join(javascript::NUMBER), javascript::NUMBERS)?;
    }
    app.corrections.write(root)?;
    terms::directory(&next, "build/js")?;
    fs::write(next.join(MARKER), inventory(&next)?)?;
    let replace = dest.try_exists()?;
    if replace {
        let marker = dest.join(MARKER);
        if !dest.is_dir()
            || marker.is_symlink()
            || !marker.is_file()
            || fs::read_to_string(marker)? != inventory(&dest)?
        {
            return Err(unmanaged());
        }
        fs::rename(&dest, &previous)?;
    }
    if let Err(error) = fs::rename(&next, &dest) {
        if replace && fs::rename(&previous, &dest).is_err() {
            return Err(Diagnostic::project(
                "B003",
                format!(
                    "Recover previous JavaScript output in {}",
                    stage.keep().display()
                ),
            ));
        }
        return Err(error.into());
    }
    Ok(dest)
}

const MARKER: &str = ".aiv-js";

fn unmanaged() -> Diagnostic {
    Diagnostic::project(
        "B003",
        "Refusing to overwrite unmanaged or edited build/js output.",
    )
}

// Replace the entire module graph on a successful rebuild, including removal
// of stale modules. Never recursively delete a directory with untracked files.
fn inventory(dir: &Path) -> Result<String> {
    fn scan(dir: &Path, root: bool) -> Result<serde_json::Value> {
        let mut files = serde_json::Map::new();
        for item in fs::read_dir(dir)? {
            let item = item?;
            let name = item.file_name().into_string().map_err(|_| unmanaged())?;
            if root && name == MARKER {
                continue;
            }
            let kind = item.file_type()?;
            let digest = if kind.is_file() {
                serde_json::Value::String(runtime::shape_id(&fs::read_to_string(item.path())?))
            } else if kind.is_dir() {
                scan(&item.path(), false)?
            } else {
                return Err(unmanaged());
            };
            files.insert(name, digest);
        }
        Ok(serde_json::Value::Object(files))
    }
    Ok(scan(dir, true)?.to_string())
}
