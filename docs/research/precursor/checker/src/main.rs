// Run before Gleam. Parse imports and resolve module aliases using
// the syntax tree from gleam-core.
use gleam_core::{ast::Definition, parse::parse_module, warning::WarningEmitter};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    imports: BTreeMap<String, Vec<String>>,
}

fn collect(dir: &Path, paths: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{} · {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            collect(&path, paths)?;
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "gleam") {
            paths.push(path);
        } else {
            return Err(format!(
                "A004 {} · Only .gleam source files are allowed in src",
                path.display()
            ));
        }
    }
    Ok(())
}

fn verify() -> Result<(), String> {
    let source = fs::read_to_string("architecture.toml").map_err(|e| e.to_string())?;
    let policy: Policy = toml::from_str(&source).map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    collect(Path::new("src"), &mut paths)?;
    paths.sort();
    let mut seen = BTreeSet::new();
    for path in paths {
        let relative = path
            .strip_prefix("src")
            .map_err(|e| e.to_string())?
            .with_extension("");
        let name = relative
            .to_str()
            .ok_or("Invalid module path")?
            .replace('\\', "/");
        let allowed = policy
            .imports
            .get(&name)
            .ok_or_else(|| format!("A001 {name} · Undeclared module"))?;
        seen.insert(name.clone());
        let src = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let filename = path.to_str().ok_or("Invalid path")?;
        let parsed = parse_module(filename.into(), &src, &WarningEmitter::null())
            .map_err(|e| format!("{filename} · Gleam syntax error {e:?}"))?;
        for item in &parsed.module.definitions {
            let def = &item.definition;
            let line = src[..def.location().start as usize].lines().count() + 1;
            match def {
                Definition::Import(import)
                    if !allowed.iter().any(|m| m == import.module.as_str()) =>
                {
                    let choices = if allowed.is_empty() {
                        "none".to_string()
                    } else {
                        allowed.join(", ")
                    };
                    return Err(format!("A002 {filename}:{line} · {name} → {} is forbidden. Allowed imports: {choices}", import.module));
                }
                Definition::Function(f)
                    if f.external_erlang.is_some() || f.external_javascript.is_some() =>
                {
                    return Err(format!(
                        "A003 {filename}:{line} · @external outside the trusted boundary"
                    ));
                }
                _ => {}
            }
        }
    }
    for (name, deps) in &policy.imports {
        for module in std::iter::once(name).chain(deps) {
            if !seen.contains(module) {
                return Err(format!("A005 {module} · Declared module is missing"));
            }
        }
    }
    println!("Valid architecture · {} modules", seen.len());
    Ok(())
}

fn main() -> ExitCode {
    match verify() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
