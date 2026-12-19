//! Expose local contracts and available operations without sending function bodies to the agent.
use crate::{
    Diagnostic,
    effects::{Primitive, primitive},
    once,
    project::Checked,
    resources,
};
use gleam_core::type_::printer::Printer;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
struct Signature {
    signature: String,
    effects: BTreeSet<String>,
}

pub fn show(app: &Checked, module: &str, as_json: bool) -> Result<(), Diagnostic> {
    let Some(policy) = app.policies.get(module) else {
        return Err(Diagnostic::project(
            "C001",
            format!("Module {module} does not exist."),
        ));
    };
    let mut local = BTreeMap::new();
    let mut available = BTreeMap::new();
    // Gleam abbreviates unimported types to the final path segment. An alias
    // in the caller can already occupy that name. Keep the full path until
    // the caller actually imports the store and chooses a local name.
    let mut names = app
        .modules
        .get(module)
        .unwrap_or_else(|| &app.builtins[module])
        .names
        .clone();
    for path in app.builtins.keys() {
        if (path.starts_with(resources::PREFIX) || path.starts_with(once::PREFIX))
            && !names.is_imported(path)
        {
            names.imported_module(
                path.as_str().into(),
                path.as_str().into(),
                Default::default(),
            );
        }
    }
    for dep in std::iter::once(module).chain(policy.imports.iter().map(String::as_str)) {
        let own = dep == module;
        let ast = app
            .modules
            .get(dep)
            .or_else(|| app.builtins.get(dep))
            .expect("import already validated");
        for fun in &ast.definitions.functions {
            let Some((_, name)) = &fun.name else {
                continue;
            };
            if (!own || dep.starts_with(once::PREFIX)) && !fun.publicity.is_public() {
                continue;
            }
            let key = format!("{dep}.{name}");
            let effects = if let Some(operation) = primitive(&key) {
                match operation {
                    Primitive::Pure => BTreeSet::new(),
                    Primitive::Effect(effect) if policy.grants.contains(&effect) => {
                        BTreeSet::from([effect])
                    }
                    Primitive::Effect(_) => continue,
                }
            } else {
                if !own
                    && policy
                        .calls
                        .as_ref()
                        .is_some_and(|allowed| !allowed.contains(&key))
                {
                    continue;
                }
                app.effects[&key].clone()
            };
            let Some(value) = ast.type_info.values.get(name) else {
                continue;
            };
            let signature = Printer::new(&names).print_type(&value.type_).to_string();
            let symbol = Signature { signature, effects };
            if own {
                local.insert(key, symbol);
            } else {
                available.insert(key, symbol);
            }
        }
    }
    if as_json {
        println!(
            "{}",
            serde_json::json!({"ok":true,"module":module,"grants":policy.grants,"local":local,"available":available})
        );
    } else {
        println!("{module} · direct grants {:?}", policy.grants);
        for (title, functions) in [
            ("Local functions", local),
            ("Available operations", available),
        ] {
            println!("{title}");
            for (name, info) in functions {
                let row = info.effects.into_iter().collect::<Vec<_>>().join(", ");
                println!("  {name}  {} ! {{{row}}}", info.signature);
            }
        }
    }
    Ok(())
}
