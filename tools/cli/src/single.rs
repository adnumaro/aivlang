//! A bounded, stdin-only equation module under a fixed console policy.
use crate::{Diagnostic, equations, project, runtime};
use aiv_core::ast::Definition;
use aiv_transition::{show, shown};
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::Stdio,
};

const LIMIT: usize = 64 * 1024;
const CONFIG: &str = r#"
entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Print"]
calls = []
"#;

// A project may use ordinary syntax and publish an upper bound larger than
// the effects it actually uses. The single-source profile restricts both.
fn require_profile(source: &str, config: &str, edition: u8) -> Result<(), Diagnostic> {
    let manifest = aiv_transition::manifest(config)?;
    let policy = &manifest.modules["main"];
    // The only approved import declares no types.
    let names = equations::names::Index::default();
    let Some((module, rows)) = equations::parse("main", source, policy, None, edition, &names)?
    else {
        return Err(Diagnostic::at(
            if source.trim().is_empty() {
                "P003"
            } else {
                "P007"
            },
            "main",
            0,
            format!("Single input requires edition {edition} equations. Start with main = 1."),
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
    edition: u8,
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
    let config = format!("edition = {edition}{CONFIG}");
    if let Err(error) = require_profile(&sources["main"], &config, edition) {
        // The project check knows the finished line of a refused spelling.
        let finished = project::check_config(&config, &mut sources.clone(), &Default::default());
        return Err(match finished {
            Err(finished) if finished.code == error.code => finished,
            _ => error,
        });
    }
    let app = project::check_config(&config, sources, &Default::default())?;
    if check {
        if json {
            show::json(
                &json!({"ok":true,"profile":"single","edition":edition,"entry":app.entry,
                                 "modules":app.modules.len(),"effects":app.effects}),
            );
        } else {
            show::say(shown![
                "OK · single · edition ",
                edition,
                " · main · Print ceiling"
            ]);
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
