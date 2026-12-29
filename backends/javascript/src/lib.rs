//! Emit one checked Aiv module and link its imports to the shared Gleam prelude.
//! The caller owns validation of the whole client, file layout and publication.
use aiv_core::{
    ast::TypedModule,
    build::package_compiler::StdlibPackage,
    codegen::TypeScriptDeclarations,
    javascript::{self, ModuleConfig},
    type_::Warning,
};
use camino::Utf8Path;
use std::collections::HashSet;

pub use aiv_core::javascript::PRELUDE;

/// Ship this notice alongside the unchanged prelude.
pub const LICENCE: &str = concat!(
    "aiv-runtime.mjs · JavaScript prelude from Gleam 1.19.2\n",
    "Copyright 2020 The Gleam contributors · Apache License 2.0\n",
    "https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e\n\n",
    "Aiv packaging changes\n",
    "The Kit distributes the unchanged prelude under the aiv-runtime.mjs name\n",
    "and redirects generated static imports to that file.\n\n",
    include_str!("../../../compiler/LICENCE")
);

/// Original source byte position of a literal that would lose precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsafeInteger {
    pub offset: u32,
}

/// Emit a module checked for the JavaScript target, preserving source locations.
/// `kept` names the functions without parameters whose value is computed once.
pub fn emit(
    module: &TypedModule,
    source: &str,
    kept: &HashSet<String>,
) -> Result<String, UnsafeInteger> {
    for warning in &module.type_info.warnings {
        if let Warning::JavaScriptIntUnsafe { location }
        | Warning::JavaScriptBitArrayUnsafeInt { location, .. } = warning
        {
            return Err(UnsafeInteger {
                offset: location.start,
            });
        }
    }
    let source = source.into();
    let (output, _) = javascript::module_with_erlang_numbers(ModuleConfig {
        module,
        line_numbers: &module.type_info.line_numbers,
        src: &source,
        typescript: TypeScriptDeclarations::None,
        source_map: false,
        stdlib_package: StdlibPackage::Missing,
        path: &module.type_info.src_path,
        project_root: Utf8Path::new(""),
        kept,
    });

    let root = root(&module.name);
    let mut linked = link_runtime(&module.name, &output);
    let numbers = ["int", "finite", "divide", "holds", "equal"];
    let used: Vec<_> = numbers
        .iter()
        .filter(|name| output.contains(&format!("$${name}(")))
        .map(|name| format!("{name} as $${name}"))
        .collect();
    if !used.is_empty() {
        let used = used.join(", ");
        linked = format!("import {{ {used} }} from \"{root}{NUMBER}\";\n{linked}");
    }
    if !kept.is_empty() {
        linked = format!("import {{ once as $$once }} from \"{root}{VALUE}\";\n{linked}");
    }
    Ok(linked)
}

/// A hyphen keeps the runtime filename distinct from all Aiv module names.
pub const RUNTIME: &str = "aiv-runtime.mjs";

/// A module that keeps a value imports this file.
pub const VALUE: &str = "aiv-value.mjs";
pub const VALUES: &str = include_str!("value.mjs");

/// A module that computes with numbers or compares structures can import this file.
pub const NUMBER: &str = "aiv-number.mjs";
pub const NUMBERS: &str = include_str!("number.mjs");

fn root(name: &str) -> String {
    match name.matches('/').count() {
        0 => "./".to_owned(),
        depth => "../".repeat(depth),
    }
}

// The core emits one contiguous block of static imports before any code.
// Each declaration ends in a semicolon and newline, even if its bindings
// span several lines. Link only the prelude at the project root.
fn link_runtime(name: &str, mut code: &str) -> String {
    let prefix = root(name);
    let specifier = format!(" from \"{prefix}gleam.mjs\"");
    let mut linked = String::with_capacity(code.len());
    while code.starts_with("import ")
        && let Some((declaration, rest)) = code.split_once(";\n")
    {
        if let Some(bindings) = declaration.strip_suffix(&specifier) {
            linked.push_str(bindings);
            linked.push_str(&format!(" from \"{prefix}{RUNTIME}\""));
        } else {
            linked.push_str(declaration);
        }
        linked.push_str(";\n");
        code = rest;
    }
    linked.push_str(code);
    linked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_only_static_imports_of_the_root_prelude() {
        let code = concat!(
            "import {\n  a,\n  b\n} from \"../../gleam.mjs\";\n",
            "import * as other from \"./gleam.mjs\";\n",
            "export const message = ' from \"../../gleam.mjs\"';\n",
        );
        assert_eq!(
            link_runtime("one/two/app", code),
            code.replacen("../../gleam.mjs", "../../aiv-runtime.mjs", 1)
        );
        assert_eq!(link_runtime("app", ""), "");
    }

    #[test]
    fn keep_application_imports_and_prelude_notice_separate() {
        let code =
            "import * as m from \"./aiv_runtime.mjs\";\nimport { x } from \"./gleam.mjs\";\n";
        assert_eq!(
            link_runtime("app", code),
            code.replace("gleam.mjs", RUNTIME)
        );
        assert!(LICENCE.contains("The Gleam contributors"));
        assert!(LICENCE.ends_with(include_str!("../../../compiler/LICENCE")));
        assert_eq!(PRELUDE, aiv_core::javascript::PRELUDE);
    }
}
