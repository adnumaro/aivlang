//! Source-only check for the stock Gleam subset. The build remains Gleam's.
//! Only the exact library files below may contain trusted foreign code.
use aiv_transition::show;
use crate::{Diagnostic, Effects, KNOWN, MANIFEST, Policy, backend, project, runtime};
use aiv_core::{
    ast::UntypedModule,
    parse::{Token, lexer::make_tokenizer},
};
use serde::Deserialize;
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    entry: String,
    modules: BTreeMap<String, toml::Table>,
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

pub fn check_config(
    config: &str,
    sources: &mut BTreeMap<String, String>,
) -> Result<project::Checked, Diagnostic> {
    let sidecar: Sidecar = toml::from_str(config).map_err(invalid)?;
    let mut contracts = Effects::new();
    let mut policies = BTreeMap::new();
    for (name, mut table) in sidecar.modules {
        let rows: BTreeMap<String, Vec<String>> = table
            .remove("effects")
            .map(|value| value.try_into())
            .transpose()
            .map_err(invalid)?
            .unwrap_or_default();
        let policy: Policy = table.try_into().map_err(invalid)?;
        for (function, row) in rows {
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
        for export in &policy.exports {
            if !contracts.contains_key(&format!("{name}.{export}")) {
                return Err(Diagnostic::project(
                    "E202",
                    format!(
                        "Declare {export} in [modules.{name}.effects]. Use [] for a pure function."
                    ),
                ));
            }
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
    project::check_modules(
        sidecar.entry,
        policies,
        sources,
        project::Profile::Gleam(contracts),
    )
}
