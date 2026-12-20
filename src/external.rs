//! The Kit fixes the origin, boundary types and exact release of each adapter.
//! An application may change the advisory decision only. No package scripts,
//! application-supplied paths or package names enter the compiler command line.
use crate::{
    Diagnostic,
    project::{Checked, Entry},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

struct Adapter {
    module: &'static str,
    package: &'static str,
    version: &'static str,
    checksum: &'static str,
}

const ADAPTERS: &[Adapter] = &[
    Adapter {
        module: "aiv/external/decimal",
        package: "decimal",
        version: "3.2.1",
        checksum: "d965b1477e3265351fa10f545c318b057254873bee9b86b26e9ed5c474483c75",
    },
    Adapter {
        module: "aiv/external/gleam_string",
        package: "gleam_stdlib",
        version: "0.65.0",
        checksum: "7c69c71d8c493ae11a5184828a77110eb05a7786ebf8b25b36a72f879c3ee107",
    },
];

fn selected(app: &Checked) -> impl Iterator<Item = &'static Adapter> + '_ {
    ADAPTERS
        .iter()
        .filter(|a| app.builtins.contains_key(a.module))
}

/// Collect resolved calls from every application body. Public operations can
/// be invoked outside main. Keep private helpers too, even if a later compiler
/// pass removes them. A reference does not imply the call runs.
pub(crate) fn required(app: &Checked) -> Vec<&'static str> {
    if selected(app).next().is_none() {
        return Vec::new();
    }
    let calls = app
        .modules
        .values()
        .flat_map(|module| module.definitions.functions.iter())
        .flat_map(crate::describe::calls);
    let mut packages = BTreeSet::new();
    for target in calls {
        if let Some((module, _)) = target.split_once('.')
            && let Some(adapter) = ADAPTERS.iter().find(|a| a.module == module)
        {
            packages.insert(adapter.package);
        }
    }
    packages.into_iter().collect()
}

pub(crate) fn validate(app: &Checked, policy: &str) -> Result<Vec<Value>, Diagnostic> {
    for name in app
        .builtins
        .keys()
        .filter(|n| n.starts_with("aiv/external/"))
    {
        if app.mode != Entry::Console
            || !app.canonical
            || app.gate.is_some()
            || !ADAPTERS.iter().any(|a| a.module == name)
        {
            return Err(Diagnostic::project(
                "X105",
                "Only approved external adapters in edition 4 console programs are supported.",
            ));
        }
        if app
            .policies
            .values()
            .any(|p| p.imports.contains(name) && !p.grants.contains("External"))
        {
            return Err(Diagnostic::project(
                "X105",
                "Importing an adapter requires an External grant in that module.",
            ));
        }
    }
    selected(app)
        .map(|a| {
            let mut row = crate::hex_policy::check(a.package, a.version, a.checksum, policy)?;
            row["module"] = json!(a.module);
            row["sha256"] = json!(a.checksum);
            Ok(row)
        })
        .collect()
}

pub(crate) fn report(app: &Checked, info: &mut Value) {
    if !app.external.is_empty() {
        info["external"] = json!(app.external);
    }
}

pub(crate) fn link(app: &Checked, dir: &Path) -> Result<(), Diagnostic> {
    if app.external.is_empty() && selected(app).next().is_none() {
        return Ok(());
    }
    let root = crate::runtime::kit_bin()?.join("aiv-beam");
    link_at(app, dir, &root, &required(app))
}

/// Verify staged packages with the same linker used by a normal build.
/// Decisions still cover every authorized adapter, including unused imports.
pub(crate) fn link_at(
    app: &Checked,
    dir: &Path,
    root: &Path,
    packages: &[&str],
) -> Result<(), Diagnostic> {
    if selected(app).count() != app.external.len()
        || selected(app).zip(&app.external).any(|(a, row)| {
            row["name"] != a.package
                || row["module"] != a.module
                || row["version"] != a.version
                || row["sha256"] != a.checksum
        })
        || packages
            .iter()
            .any(|name| !selected(app).any(|a| a.package == *name))
    {
        return Err(Diagnostic::project(
            "X105",
            "Missing external package decision.",
        ));
    }
    if packages.is_empty() {
        return Ok(());
    }
    let missing = || {
        Diagnostic::project(
            "X106",
            "External libraries missing or invalid. Run aivk prepare PROJECT for missing adapters. Repair damaged packages in the trusted Kit.",
        )
    };
    for package in packages {
        let dir = root.join(package);
        if !dir.join("ebin").is_dir() || !dir.join("SHA256SUMS").is_file() {
            return Err(missing());
        }
    }
    std::fs::write(
        dir.join("aiv_bridge.erl"),
        include_str!("../runtime/beam/aiv_bridge.erl"),
    )?;
    std::fs::write(
        dir.join("link.escript"),
        include_str!("../runtime/beam/link.escript"),
    )?;
    let mut args = vec![
        "link.escript".into(),
        root.to_str().ok_or_else(missing)?.into(),
    ];
    args.extend(packages.iter().map(|name| (*name).to_owned()));
    crate::runtime::tool(app, "escript", dir, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn checked(module: &str) -> Checked {
        let config = r#"
edition = 4
entry = "main"
[external]
policy = "skip"
[modules.main]
exports = ["main"]
[modules.api]
exports = ["convert"]
imports = ["aiv/external/decimal", "aiv/external/gleam_string"]
grants = ["External"]
"#;
        let mut sources = BTreeMap::from([
            ("main".into(), "main = 0\n".into()),
            ("api".into(), module.into()),
        ]);
        crate::project::check_config(config, &mut sources).unwrap()
    }

    #[test]
    fn resolved_calls_include_public_operations_outside_main_and_private_helpers() {
        let api = "convert value!External = helper(value)\nhelper value!External = gleam_string.reverse(value)\n";
        assert_eq!(required(&checked(api)), ["gleam_stdlib"]);
        let extra = format!("{api}unused value!External = decimal.add(value, value)\n");
        assert_eq!(required(&checked(&extra)), ["decimal", "gleam_stdlib"]);
        let decimal = "convert value!External = decimal.add(value, value)\n";
        assert_eq!(required(&checked(decimal)), ["decimal"]);
    }

    #[test]
    fn empty_link_plan_still_requires_matching_decisions_for_every_import() {
        let mut app = checked("convert value!External = value\n");
        assert!(required(&app).is_empty());
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        link_at(&app, dir, dir, &[]).unwrap();
        assert_eq!(
            link_at(&app, dir, dir, &["other"]).unwrap_err().code,
            "X105"
        );
        app.external.swap(0, 1);
        assert_eq!(link(&app, dir).unwrap_err().code, "X105");
        app.external.swap(0, 1);
        app.external[0]["version"] = json!("0.0.0");
        assert_eq!(link(&app, dir).unwrap_err().code, "X105");
        app.external.clear();
        assert_eq!(link(&app, dir).unwrap_err().code, "X105");
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
    }
}
