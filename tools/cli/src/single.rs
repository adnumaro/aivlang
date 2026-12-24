//! A bounded, stdin-only equation module under a fixed console policy.
use crate::{Diagnostic, effects::UNNAMED, equations, project, runtime};
use aiv_core::ast::Definition;
use aiv_transition::show;
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::Stdio,
};

const LIMIT: usize = 64 * 1024;
const CONFIG: &str = r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Print"]
calls = []
"#;

// A project may use ordinary syntax and publish an upper bound larger than
// the effects it actually uses. The single-source profile restricts both.
// This gives what breaks the profile, and fails if the source is no Aiv.
fn outside_profile(source: &str) -> Result<Option<Diagnostic>, Diagnostic> {
    let manifest = aiv_transition::manifest(CONFIG)?;
    let policy = &manifest.modules["main"];
    // The only approved import declares no types.
    let names = equations::names::Index::default();
    let Some((module, rows)) = equations::parse("main", source, policy, None, &names)? else {
        return Ok(Some(Diagnostic::at(
            if source.trim().is_empty() {
                "P003"
            } else {
                "P007"
            },
            "main",
            0,
            "Single input holds equations. Start with main = 1.",
        )));
    };
    for def in &module.definitions {
        if let Definition::Function(fun) = &def.definition
            && let Some((span, name)) = &fun.name
            && let Some(effect) = rows[&format!("main.{name}")]
                .difference(&policy.grants)
                .next()
        {
            return Ok(Some(Diagnostic::at(
                "E301",
                "main",
                span.start,
                format!("Single input allows only Print. The equation {name} declares {effect}."),
            )));
        }
    }
    Ok(None)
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
    let mut corrected = sources.clone();
    let checked = project::check_config(CONFIG, &mut corrected, &Default::default());
    let read = if checked.is_ok() { &corrected } else { &*sources };
    // The profile goes before a type error, and a source that is no Aiv before both.
    if let Ok(Some(error)) = outside_profile(&read["main"]) {
        return Err(match &checked {
            Ok(app) => app.corrections.on_disk(error),
            Err(_) => error,
        });
    }
    let app = checked?;
    // No build writes the headers of a program from stdin.
    let unnamed = &app.corrections.unnamed;
    if !(check && json) {
        for own in unnamed {
            show::refusal(UNNAMED, &own.message(false).into(), None);
        }
    }
    if check {
        if json {
            let mut info = json!({"ok":true,"profile":"single","entry":app.entry,
                                 "modules":app.modules.len(),"effects":app.effects});
            if !unnamed.is_empty() {
                let notices: Vec<_> = unnamed.iter().map(|own| own.report(false)).collect();
                info["notices"] = json!(notices);
            }
            show::json(&info);
        } else {
            show::say("OK · single · main · Print ceiling".into());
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
