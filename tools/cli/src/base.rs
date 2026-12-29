//! `aiv/ui`, the module of the Kit that is written in Aiv. It goes through the passes for the
//! source of an application, under a contract that stands here, and from then on it is a module
//! of the Kit like the others.
use crate::{Diagnostic, Policy, equations};
use aiv_core::{
    ast::UntypedModule,
    parse::{Token, lexer::make_open_equation_tokenizer},
};
use std::collections::BTreeMap;

pub(crate) const MODULE: &str = "aiv/ui";
pub(crate) const SOURCE: &str = aiv_standard::UI;

/// What a program can call. Every other equation of the module is its own.
pub(crate) const EXPORTS: &[&str] = &[
    "checkbox",
    "checkboxes",
    "date",
    "input",
    "number",
    "password",
    "radios",
    "select",
    "textarea",
];

/// It builds parts of a page. It has no grant, and `aiv/html` has no effect to give.
fn policy() -> Policy {
    Policy {
        imports: [equations::html::MODULE.to_owned()].into(),
        exports: EXPORTS.iter().map(|name| (*name).to_owned()).collect(),
        ..Policy::default()
    }
}

pub(crate) fn parse() -> Result<UntypedModule, Diagnostic> {
    let sources = BTreeMap::from([(MODULE.to_owned(), SOURCE.to_owned())]);
    let policies = BTreeMap::from([(MODULE.to_owned(), policy())]);
    let names = equations::names::Index::build(&sources, &policies, &BTreeMap::new(), &[])?;
    let parsed = equations::parse(MODULE, SOURCE, &policies[MODULE], None, &names)?;
    Ok(parsed.expect("a module with equations").0)
}

/// `aiv/html` brings this module along, because it gives nothing that a program could not
/// write with `aiv/html`.
pub(crate) fn bring(policies: &mut BTreeMap<String, Policy>, sources: &BTreeMap<String, String>) {
    for (name, policy) in policies {
        if policy.imports.contains(equations::html::MODULE)
            && sources.get(name).is_some_and(|source| calls(source))
        {
            policy.imports.insert(MODULE.to_owned());
        }
    }
}

/// A source calls a module by the last part of its name. So no module of a project can stand in
/// the place of this one.
pub(crate) fn taken(name: &str) -> Result<(), Diagnostic> {
    match name.rsplit('/').next() == Some("ui") {
        false => Ok(()),
        true => Err(Diagnostic::project(
            "A004",
            format!(
                "A source calls aiv/ui of the Kit ui, so the project cannot have the module {name}. Give src/{name}.{} and its form another name.",
                crate::EXT
            ),
        )),
    }
}

fn calls(source: &str) -> bool {
    let tokens: Vec<_> = make_open_equation_tokenizer(source)
        .map_while(Result::ok)
        .collect();
    tokens.windows(3).any(|window| {
        matches!(window, [(_, Token::Name { name: from }, _), (_, Token::Dot, _), (_, Token::Name { name }, _)]
            if from == "ui" && EXPORTS.contains(&name.as_str()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Whatever stands in this file is in every program with pages, so nothing else may come in.
    #[test]
    fn it_calls_nothing_but_aiv_html_and_has_no_effect() {
        let ast = parse().unwrap();
        let known = [equations::html::MODULE, crate::loops::MODULE];
        for (module, _) in ast.dependencies(aiv_core::build::Target::Erlang) {
            assert!(known.contains(&module.as_str()), "{module}");
        }
        let public = |item: &aiv_core::ast::TargetedDefinition| match &item.definition {
            aiv_core::ast::Definition::Function(fun) if fun.publicity.is_public() => {
                Some(fun.name.as_ref()?.1.to_string())
            }
            _ => None,
        };
        let exports: BTreeSet<_> = ast.definitions.iter().filter_map(public).collect();
        assert_eq!(exports, policy().exports);
        // As a module of a project without a grant it passes the check of the effects.
        let mut sources = BTreeMap::from([
            ("fields".to_owned(), SOURCE.to_owned()),
            ("main".to_owned(), "main = 1\n".to_owned()),
        ]);
        let names = Vec::from_iter(policy().exports);
        let config = format!(
            "entry='main'\n[modules.main]\nexports=['main']\n[modules.fields]\nexports={names:?}\nimports=['aiv/html']\n"
        );
        let app = crate::project::check_config(&config, &mut sources, &Default::default()).unwrap();
        assert!(app.effects.values().all(BTreeSet::is_empty));
        assert!(app.effects.len() > names.len());
    }
}
