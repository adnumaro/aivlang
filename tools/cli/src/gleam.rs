//! Source-only check for the stock Gleam subset. The build remains Gleam's.
//! Only the exact library files below may contain trusted foreign code.
use aiv_transition::{Manifest, show};
use crate::{Diagnostic, Effects, KNOWN, MANIFEST, backend, project, runtime};
use aiv_core::{
    ast::UntypedModule,
    parse::{Token, lexer::make_tokenizer},
};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

pub const EXT: &str = "gleam";

const LIBRARIES: &[(&str, &str)] = &[
    ("aiv/flow", project::FLOW),
    ("aiv/dict", project::DICT),
    ("aiv/tx", runtime::TX),
    ("aiv/json", runtime::JSON),
];

pub fn supported(name: &str) -> bool {
    LIBRARIES.iter().any(|(library, _)| *library == name)
}

fn invalid(reason: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::project("A000", show::Message::framed("aiv.toml · ".into(), &reason.to_string()))
}

pub fn parse(name: &str, src: &str) -> Result<UntypedModule, Diagnostic> {
    // Reject attributes, including target selection and foreign functions.
    // The ordinary parser reports lexical errors in the unchanged text.
    for (at, token, _) in make_tokenizer(src).map_while(Result::ok) {
        if token == Token::At {
            return Err(Diagnostic::at(
                "A003",
                name,
                at,
                "Gleam application attributes are outside this profile.",
            ));
        }
    }
    backend::parse(name, src)
}

pub fn check(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<(), Diagnostic> {
    *sources = project::load_sources(root, EXT)?;
    let app = check_config(&config(root)?, sources)?;
    show::json(&json!({
            "ok": true, "entry": app.entry, "modules": app.modules.len(), "effects": app.effects,
        }));
    Ok(())
}

pub fn config(root: &Path) -> Result<String, Diagnostic> {
    if root.join(MANIFEST).is_symlink() {
        return Err(invalid("The sidecar cannot be a symbolic link."));
    }
    project::config(root)
}

/// The settings and the forms of a program in Gleam, and the effects that its forms name
/// for each function. One reader has the rest, so aiv.toml means the same for both.
fn read(config: &str) -> Result<(Manifest, BTreeMap<String, Rows>), Diagnostic> {
    let mut effects = BTreeMap::new();
    let Ok(mut tables) = config.parse::<toml::Table>() else {
        return Ok((aiv_transition::manifest(config)?, effects));
    };
    let known = ["entry", "encryption", "postgres", "ui", "modules"];
    if let Some(other) = tables.keys().find(|name| !known.contains(&name.as_str())) {
        return Err(invalid(format!(
            "A program in Gleam has the forms of its modules, with exports, imports, calls, grants and effects, and those in contracts/visible/. This project says more, for {other}."
        )));
    }
    let modules = tables.get_mut("modules").and_then(|own| own.as_table_mut());
    for (name, own) in modules.into_iter().flatten() {
        let rows = own.as_table_mut().and_then(|own| own.remove("effects"));
        let rows = rows.map(|rows| rows.try_into()).transpose().map_err(invalid)?;
        effects.insert(name.to_owned(), rows.unwrap_or_default());
    }
    let config = toml::to_string(&tables).map_err(invalid)?;
    Ok((aiv_transition::manifest(&config)?, effects))
}

/// The effects of the functions of one module.
type Rows = BTreeMap<String, Vec<String>>;

pub fn check_config(
    config: &str,
    sources: &mut BTreeMap<String, String>,
) -> Result<project::Checked, Diagnostic> {
    let (manifest, mut effects) = read(config)?;
    let mut contracts = Effects::new();
    let mut policies = BTreeMap::new();
    for (name, policy) in manifest.modules {
        for (function, row) in effects.remove(&name).unwrap_or_default() {
            let key = format!("{name}.{function}");
            if !policy.exports.contains(&function) {
                return Err(invalid(format!("Unexpected contract for {key}.")));
            }
            let effects = contracts.entry(key.clone()).or_default();
            for effect in row {
                if !KNOWN.contains(&effect.as_str()) || !effects.insert(effect.clone()) {
                    return Err(invalid(format!(
                        "Unknown or duplicate effect in {key} · {effect}"
                    )));
                }
            }
        }
        // A function whose form names no effect is pure, and the check holds it to that.
        for export in &policy.exports {
            contracts.entry(format!("{name}.{export}")).or_default();
        }
        for dep in &policy.imports {
            if dep.starts_with("aiv/") && !supported(dep) {
                return Err(invalid(format!("Unsupported Gleam library · {dep}")));
            }
        }
        if policy
            .grants
            .iter()
            .any(|grant| !KNOWN.contains(&grant.as_str()))
        {
            return Err(Diagnostic::project(
                "A008",
                format!("Unknown Gleam capability in {name}."),
            ));
        }
        policies.insert(name, policy);
    }

    // Validate even unused copies. The shared checker installs its own trusted
    // copies, so requiring exact bytes prevents checks against different code.
    let imported = |name: &str| policies.values().any(|p| p.imports.contains(name));
    let flow = sources.contains_key("aiv/flow") || imported("aiv/flow");
    for &(name, expected) in LIBRARIES {
        let required = imported(name) || (flow && name == "aiv/dict");
        match sources.remove(name) {
            Some(src) if src == expected => (),
            None if !required => (),
            _ => {
                return Err(Diagnostic::project(
                    "A004",
                    format!("Expected an exact library copy at src/{name}.gleam."),
                ));
            }
        }
    }
    let mut app = project::check_modules(
        manifest.entry,
        policies,
        sources,
        project::Profile::Gleam(contracts),
    )?;
    // The Kit runs no program in Gleam, so one without storage says nothing about it.
    if manifest.encryption.is_some() || manifest.postgres.is_some() {
        app.storage = crate::database::storage(&app.mode, manifest.encryption, manifest.postgres, false)?;
    }
    app.manifest_hash = runtime::shape_id(config);
    Ok(app)
}
