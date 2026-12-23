//! Expose local contracts and available operations without sending function bodies to the agent.
use crate::equations::names;
use crate::{
    Diagnostic,
    effects::{Primitive, primitive},
    once,
    project::Checked,
    resources,
};
use aiv_core::{
    ast::{TypedModule, TypedRecordConstructor},
    parse::SpannedString,
    type_::printer::Printer,
};
use aiv_transition::show::{self, Foreign, Name, Shown};
use aiv_transition::shown;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub(crate) struct Signature {
    pub signature: String,
    pub effects: BTreeSet<String>,
}

#[derive(Serialize)]
struct PublicType {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    parameters: Vec<String>,
    #[serde(flatten)]
    definition: Definition,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Definition {
    Opaque(bool),
    Alias(String),
    Constructors(Vec<String>),
}

/// The effects that a module may use directly, each in quotes.
pub(crate) fn grants(policy: &crate::Policy) -> Shown {
    Shown::list(
        policy.grants.iter().map(|effect| Foreign(effect).into()),
        ", ",
    )
}

fn parameters(names: &[SpannedString]) -> Vec<String> {
    names.iter().map(|(_, name)| name.to_string()).collect()
}

// Print the checked annotations in their defining module. This preserves
// parameter names and aliases without copying comments or implementation text.
fn constructor_signature(variant: &TypedRecordConstructor) -> String {
    let mut text = variant.name.clone();
    if !variant.arguments.is_empty() {
        text.push('(');
        for (index, field) in variant.arguments.iter().enumerate() {
            if index != 0 {
                text.push_str(", ");
            }
            if let Some((_, label)) = &field.label {
                text.push_str(label);
                text.push_str(": ");
            }
            field.ast.print(&mut text);
        }
        text.push(')');
    }
    text.to_string()
}

fn collect_types(
    ast: &TypedModule,
    own: bool,
    bare: Option<&BTreeMap<String, String>>,
    canonical: bool,
    types: &mut BTreeMap<String, PublicType>,
) {
    for data in &ast.definitions.custom_types {
        if !data.publicity.is_public() {
            continue;
        }
        // A module looks inside its own types.
        let definition = if data.opaque && !own {
            Definition::Opaque(true)
        } else {
            Definition::Constructors(
                data.constructors
                    .iter()
                    .map(constructor_signature)
                    .map(|text| match bare {
                        Some(bare) => names::respell(&text, bare),
                        None => text,
                    })
                    // Aiv declares a field as `name Type`.
                    .map(|text| match canonical {
                        true => text.replace(": ", " "),
                        false => text,
                    })
                    .collect(),
            )
        };
        types.insert(
            format!("{}.{}", ast.name, data.name),
            PublicType {
                parameters: parameters(&data.parameters),
                definition,
            },
        );
    }
    for alias in &ast.definitions.type_aliases {
        if !alias.publicity.is_public() {
            continue;
        }
        let mut target = Default::default();
        alias.type_ast.print(&mut target);
        types.insert(
            format!("{}.{}", ast.name, alias.alias),
            PublicType {
                parameters: parameters(&alias.parameters),
                definition: Definition::Alias(target.to_string()),
            },
        );
    }
}

#[derive(Default)]
pub(crate) struct Interface {
    pub local: BTreeMap<String, Signature>,
    pub available: BTreeMap<String, Signature>,
    types: BTreeMap<String, PublicType>,
}

pub(crate) fn interface(
    app: &Checked,
    module: &str,
    include_types: bool,
) -> Result<Interface, Diagnostic> {
    let Some(policy) = app.policies.get(module) else {
        return Err(Diagnostic::project(
            "C001",
            format!("Module {module} does not exist."),
        ));
    };
    let mut local = BTreeMap::new();
    let mut available = BTreeMap::new();
    let mut types = BTreeMap::new();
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
        if [resources::PREFIX, once::PREFIX, crate::outbound::PREFIX]
            .iter()
            .any(|prefix| path.starts_with(prefix))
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
        if include_types {
            let bare = app.bare.get(dep);
            collect_types(ast, own, bare, app.canonical, &mut types);
        }
        for fun in &ast.definitions.functions {
            let Some((_, name)) = &fun.name else {
                continue;
            };
            if (!own || dep.starts_with(once::PREFIX)) && !fun.publicity.is_public() {
                continue;
            }
            // Trace sites are compiler-owned. The primitive cannot be called by hand.
            if dep == "aiv/observe" {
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
    Ok(Interface {
        local,
        available,
        types,
    })
}

pub fn show(
    app: &Checked,
    module: &str,
    include_types: bool,
    as_json: bool,
) -> Result<(), Diagnostic> {
    let Interface {
        local,
        available,
        types,
    } = interface(app, module, include_types)?;
    let available: BTreeMap<_, _> = available
        .into_iter()
        .map(|(key, value)| (crate::effects::public_name(&key).to_owned(), value))
        .collect();
    let policy = &app.policies[module];
    if as_json {
        let mut report = serde_json::json!({
            "ok": true, "module": module, "grants": policy.grants,
            "local": local, "available": available
        });
        if include_types {
            report["types"] = serde_json::json!(types);
        }
        show::json(&report);
    } else {
        show::say(shown![
            Name(module),
            " · direct grants ",
            "{",
            grants(policy),
            "}"
        ]);
        for (title, functions) in [
            ("Local functions", local),
            ("Available operations", available),
        ] {
            show::say(title.into());
            for (name, info) in functions {
                let row = info.effects.into_iter().collect::<Vec<_>>().join(", ");
                show::say(shown![
                    "  ",
                    Name(&name),
                    "  ",
                    Name(&info.signature),
                    " ! {",
                    Shown::list(
                        [Name(&row).into()].into_iter().filter(|_| !row.is_empty()),
                        ""
                    ),
                    "}"
                ]);
            }
        }
        if include_types {
            show::say("Public types".into());
            for (mut name, info) in types {
                if !info.parameters.is_empty() {
                    name.push_str(&format!("({})", info.parameters.join(", ")));
                }
                match info.definition {
                    Definition::Opaque(_) => show::say(shown!["  opaque ", Name(&name)]),
                    Definition::Alias(target) => {
                        show::say(shown!["  ", Name(&name), " = ", Name(&target)])
                    }
                    Definition::Constructors(variants) if app.canonical => {
                        let own = name.rsplit('.').next().unwrap_or(&name);
                        match variants.as_slice() {
                            [only]
                                if only.strip_prefix(own).is_some_and(|f| f.starts_with('(')) =>
                            {
                                let record = format!("{name}{}", &only[own.len()..]);
                                show::say(shown!["  ", Name(&record)]);
                            }
                            _ => {
                                let variants = variants.iter().map(|text| Name(text).into());
                                let variants = Shown::list(variants, " | ");
                                show::say(shown!["  ", Name(&name), " = ", variants]);
                            }
                        }
                    }
                    Definition::Constructors(variants) => {
                        show::say(shown![
                            "  ",
                            Name(&name),
                            " { ",
                            Name(&variants.join(" ")),
                            " }"
                        ]);
                    }
                }
            }
        }
    }
    Ok(())
}
