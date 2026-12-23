//! A protected program may propose one bound reply or deny access. Check
//! the entire application, including unused helpers and generic wrappers.
use crate::{Diagnostic, Effects};
use aiv_core::{
    ast::{TypedFunction, TypedModule},
    type_::Type,
};
use std::collections::BTreeMap;

pub(super) const MODULE: &str = "aiv/privacy";

fn nominal(ty: &Type, expected: &str) -> bool {
    ty.named_type_information()
        .is_some_and(|(path, name, args)| path == MODULE && name == expected && args.is_empty())
}

pub(super) fn check(
    entry: &str,
    main: Option<&TypedFunction>,
    modules: &BTreeMap<String, TypedModule>,
    effects: &Effects,
    contracts: &Effects,
) -> Result<(), Diagnostic> {
    // Effects include transitive edges and the public contract. Also check
    // private declarations even when their bodies use fewer effects.
    for (module, ast) in modules {
        for fun in &ast.definitions.functions {
            let (span, name) = fun.name.as_ref().expect("checked function name");
            let key = format!("{module}.{name}");
            if let Some(effect) = effects[&key]
                .iter()
                .chain(contracts.get(&key).into_iter().flatten())
                .next()
            {
                return Err(Diagnostic::at(
                    "P410",
                    module,
                    span.start,
                    format!(
                        "Protected programs require pure functions. Remove {effect} from {key}."
                    ),
                ));
            }
        }
    }
    if let Some(main) = main
        && let [viewer, email] = main.arguments.as_slice()
        && nominal(&viewer.type_, "Principal")
        && nominal(&email.type_, "Email")
        && nominal(&main.return_type, "Reply")
    {
        return Ok(());
    }
    Err(Diagnostic::at(
        "P410",
        entry,
        main.map_or(0, |f| f.location.start),
        "Importing aiv/privacy requires a public main viewer Principal email Email that is pure and returns a Reply.",
    ))
}
