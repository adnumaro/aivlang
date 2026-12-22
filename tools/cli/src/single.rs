//! A bounded, stdin-only equation module under a fixed console policy.
use crate::{Diagnostic, equations, project, runtime};
use aiv_core::ast::Definition;
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::Stdio,
};

const LIMIT: usize = 64 * 1024;
const CONFIG: &str = r#"
edition = 4
entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Print"]
calls = []
"#;

// A project may use ordinary syntax and publish an upper bound larger than
// the effects it actually uses. The single-source profile restricts both.
fn require_profile(source: &str) -> Result<(), Diagnostic> {
    let manifest = aiv_transition::manifest(CONFIG)?;
    let policy = &manifest.modules["main"];
    let Some((module, rows)) = equations::parse("main", source, policy, None, true)? else {
        return Err(Diagnostic::at(
            if source.trim().is_empty() {
                "P003"
            } else {
                "P007"
            },
            "main",
            0,
            "Single input requires edition 4 equations. Start with main = 1.",
        ));
    };
    for def in &module.definitions {
        if let Definition::Function(fun) = &def.definition
            && let Some((span, name)) = &fun.name
            && let Some(effect) = rows[&format!("main.{name}")]
                .difference(&policy.grants)
                .next()
        {
            return Err(Diagnostic::at(
                "E301",
                "main",
                span.start,
                format!("Single input allows only Print. The equation {name} declares {effect}."),
            ));
        }
    }
    Ok(())
}

pub fn run(
    sources: &mut BTreeMap<String, String>,
    check: bool,
    json: bool,
) -> Result<(), Diagnostic> {
    sources.clear();
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(Diagnostic::project(
            "P003",
            format!("Single input exceeds {LIMIT} bytes."),
        ));
    }
    let source = String::from_utf8(bytes)
        .map_err(|_| Diagnostic::project("P003", "Single input must be UTF-8."))?;
    sources.insert("main".into(), source);
    require_profile(&sources["main"])?;
    let app = project::check_config(CONFIG, sources, &Default::default())?;
    if check {
        if json {
            println!(
                "{}",
                json!({"ok":true,"profile":"single","edition":4,"entry":app.entry,
                                 "modules":app.modules.len(),"effects":app.effects})
            );
        } else {
            println!("OK · single · edition 4 · main · Print ceiling");
        }
        return Ok(());
    }

    // Keep compiler artifacts and the BEAM working directory outside the
    // invoking project. The entry receives no additional input or arguments.
    let directory = tempfile::tempdir()?;
    let program = runtime::compile(&app, directory.path())?;
    let status = aivlang::beam_command("escript", &["AIV_TRACE"])
        .current_dir(directory.path())
        .arg(program.canonicalize()?)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(Diagnostic::project(
            "R001",
            format!("The program exited with {status}."),
        ));
    }
    Ok(())
}
