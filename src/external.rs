//! The Kit fixes the origin, boundary types and exact release of each adapter.
//! An application may change the advisory decision only. No package scripts,
//! application-supplied paths or package names enter the compiler command line.
use crate::{
    Diagnostic,
    project::{Checked, Entry},
};
use serde_json::{Value, json};
use std::path::Path;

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
    let packages: Vec<_> = selected(app).collect();
    if packages.len() != app.external.len() {
        return Err(Diagnostic::project(
            "X105",
            "Missing external package decision.",
        ));
    }
    if packages.is_empty() {
        return Ok(());
    }
    let root = crate::runtime::kit_bin()?.join("aiv-beam");
    let missing = || {
        Diagnostic::project(
            "X106",
            "External libraries missing or invalid. Install the pinned adapter set with just beam-libs in the trusted Kit.",
        )
    };
    for a in &packages {
        let dir = root.join(a.package);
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
    args.extend(packages.iter().map(|a| a.package.to_owned()));
    crate::runtime::tool(app, "escript", dir, &args)
}
