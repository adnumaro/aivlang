//! Experimental whole-project emitter for purpose-built, pure edition 4 clients.
//! All source modules are distributed, including private helpers in those files.
//! Never build a client by stripping effects or access checks from a service.
use crate::{Diagnostic, infra, project, runtime};
use aiv_core::{
    build::{Target, package_compiler::StdlibPackage},
    codegen::TypeScriptDeclarations,
    javascript::{self, ModuleConfig},
    type_::Warning,
};
use aiv_transition::Manifest;
use camino::Utf8Path;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Diagnostic>;

// A hyphen cannot occur in an Aiv module name.
const RUNTIME: &str = "aiv-runtime.mjs";

// The core emits one contiguous block of static imports before any code.
// Each declaration ends in a semicolon and newline, even if its bindings
// span several lines. Link only the prelude at the project root.
fn link_runtime(name: &str, mut code: &str) -> String {
    let depth = name.matches('/').count();
    let prefix = if depth == 0 {
        "./".to_owned()
    } else {
        "../".repeat(depth)
    };
    let specifier = format!(" from \"{prefix}gleam.mjs\"");
    let mut linked = String::with_capacity(code.len());
    while code.starts_with("import ")
        && let Some((declaration, rest)) = code.split_once(";\n")
    {
        if let Some(bindings) = declaration.strip_suffix(&specifier) {
            linked.push_str(bindings);
            linked.push_str(&format!(" from \"{prefix}{RUNTIME}\""));
        } else {
            linked.push_str(declaration);
        }
        linked.push_str(";\n");
        code = rest;
    }
    linked.push_str(code);
    linked
}

// Check the declared boundary before resolving any external dependency.
pub(crate) fn validate(spec: &Manifest) -> Result<()> {
    if spec.edition != Some(4)
        || spec.access.is_some()
        || spec.web.is_some()
        || spec.postgres.is_some()
        || spec.encryption.is_some()
        || spec.external.is_some()
        || !spec.transitions.is_empty()
    {
        return Err(Diagnostic::project(
            "J001",
            "JavaScript requires a standalone edition 4 client. Keep services, transitions and external adapters in a separate project.",
        ));
    }
    for (name, policy) in &spec.modules {
        if !policy.grants.is_empty() || policy.imports.iter().any(|i| i.starts_with("aiv/")) {
            return Err(Diagnostic::project(
                "J001",
                format!(
                    "Client module {name} must use only pure project modules without grants or aiv/ imports."
                ),
            ));
        }
    }
    Ok(())
}

pub(super) fn build(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<PathBuf> {
    if !infra::inputs(root)?.is_empty() {
        return Err(Diagnostic::project(
            "J001",
            "Keep infrastructure plans out of the JavaScript client.",
        ));
    }
    let app = project::check_target(&project::config(root)?, sources, Target::JavaScript)?;
    if app.mode != project::Entry::Console
        || !app.builtins.is_empty()
        || app.effects.values().any(|row| !row.is_empty())
    {
        return Err(Diagnostic::project(
            "J001",
            "Export main() and keep every client function pure.",
        ));
    }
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
    fs::write(next.join(RUNTIME), javascript::PRELUDE)?;
    fs::write(
        next.join("LICENCE"),
        concat!(
            "aiv-runtime.mjs · JavaScript prelude from Gleam 1.19.2\n",
            "Copyright 2020 The Gleam contributors · Apache License 2.0\n",
            "https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e\n\n",
            "Aiv packaging changes\n",
            "The Kit distributes the unchanged prelude under the aiv-runtime.mjs name\n",
            "and redirects generated static imports to that file.\n\n",
            include_str!("../core/LICENCE")
        ),
    )?;
    for (name, module) in &app.modules {
        // The core warns about known precision losses. Never silently change
        // these values when sharing one source with another target.
        for warning in &module.type_info.warnings {
            if let Warning::JavaScriptIntUnsafe { location }
            | Warning::JavaScriptBitArrayUnsafeInt { location, .. } = warning
            {
                return Err(Diagnostic::at(
                    "J002",
                    name,
                    location.start,
                    "This integer exceeds JavaScript's safe precision.",
                ));
            }
        }
        let source = sources[name].as_str().into();
        let (output, _) = javascript::module(ModuleConfig {
            module,
            line_numbers: &module.type_info.line_numbers,
            src: &source,
            typescript: TypeScriptDeclarations::None,
            source_map: false,
            stdlib_package: StdlibPackage::Missing,
            path: &module.type_info.src_path,
            project_root: Utf8Path::new(""),
        });
        let path = next.join(format!("{name}.mjs"));
        fs::create_dir_all(path.parent().expect("module has an output directory"))?;
        fs::write(path, link_runtime(name, &output))?;
    }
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
