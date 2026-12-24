//! Compile the Kit's pure decisions for the browser. The host owns the
//! network, timer and DOM. No user project or web manifest enters this pass.
use super::invalid;
use crate::{Diagnostic, Policy, backend, effects, equations};
use aiv_core::{
    ast::{Publicity, TypedModule},
    build::{Target, package_compiler::StdlibPackage},
    codegen::TypeScriptDeclarations,
    javascript::{self, ModuleConfig},
};
use camino::Utf8Path;
use std::collections::{BTreeMap, BTreeSet};

const SOURCE: &str = include_str!("../../../../../packages/ui/src/live.aivl");
const MODULE: &str = "aiv/live";
const OPERATIONS: [&str; 5] = ["snapshot", "retry", "state", "restore", "autosave"];

pub(crate) fn browser_policy() -> Result<String, Diagnostic> {
    compile(SOURCE)
}

fn checked(source: &str) -> Result<TypedModule, Diagnostic> {
    let policy = Policy {
        exports: BTreeSet::from(OPERATIONS.map(String::from)),
        ..Policy::default()
    };
    let names = equations::names::Index::default();
    let (parsed, contracts) = equations::parse(MODULE, source, &policy, None, &names)?
        .ok_or_else(|| invalid("Expected Aiv UI policy equations."))?;
    let (mut modules, _) = backend::infer(
        &[MODULE.into()],
        BTreeMap::from([(MODULE.into(), parsed)]),
        &BTreeMap::from([(MODULE.into(), source.into())]),
        aiv_core::build::Target::Erlang,
        None,
    )?;
    let (rows, ..) = effects::analyze(
        &modules,
        &BTreeMap::from([(MODULE.into(), policy)]),
        &contracts,
        &BTreeSet::new(),
    )?;
    let module = modules
        .remove(MODULE)
        .ok_or_else(|| invalid("Missing Aiv UI policy."))?;
    equations::canonical::typed(MODULE, source, &module)?;
    equations::endless::check(MODULE, source, &module, &rows)?;
    if module.definitions_len() != OPERATIONS.len()
        || module.definitions.functions.len() != OPERATIONS.len()
        || rows.values().any(|row| !row.is_empty())
    {
        return Err(invalid(
            "The browser policy requires exactly five pure decisions.",
        ));
    }
    Ok(module)
}

fn compile(source: &str) -> Result<String, Diagnostic> {
    let mut module = checked(source)?;
    for function in &mut module.definitions.functions {
        let bad = || invalid("Unexpected browser policy signature or dependency.");
        let name = function.name.as_ref().ok_or_else(bad)?.1.as_str();
        let result = &function.return_type;
        let (browser, parameters): (&str, &[&str]) = match name {
            "snapshot" if result.is_int() => ("aivSnapshot", &["dirty", "newer", "writable"]),
            "retry" if result.is_int() => ("aivRetry", &["failures"]),
            "autosave" if result.is_int() => (
                "aivAutosave",
                &["enabled", "connected", "dirty", "review", "busy"],
            ),
            "state" if result.is_string() => (
                "aivState",
                &["connected", "dirty", "review", "restored", "writable"],
            ),
            "restore" if result.is_bool() => {
                ("aivRestore", &["writable", "edited", "valid", "newer"])
            }
            _ => return Err(bad()),
        };
        let args = &function.arguments;
        let names = args
            .iter()
            .map(|arg| arg.get_variable_name().map(|n| n.as_str()));
        let types_match = if name == "retry" {
            args.iter().all(|arg| arg.type_.is_int())
        } else {
            args.iter().all(|arg| arg.type_.is_bool())
        };
        if !names.eq(parameters.iter().copied().map(Some))
            || !types_match
            || !function.implementations.supports(Target::JavaScript)
            || !crate::describe::calls(function).is_empty()
        {
            return Err(bad());
        }
        // No operation calls another. Only their declarations need the
        // browser names, all local to the enclosing ES module.
        function.name.as_mut().ok_or_else(bad)?.1 = browser.into();
        function.publicity = Publicity::Private;
    }
    let (js, _) = javascript::module(ModuleConfig {
        module: &module,
        line_numbers: &module.type_info.line_numbers,
        src: &source.into(),
        typescript: TypeScriptDeclarations::None,
        source_map: false,
        stdlib_package: StdlibPackage::Missing,
        path: &module.type_info.src_path,
        project_root: Utf8Path::new(""),
        kept: &Default::default(),
    });
    if js
        .lines()
        .any(|line| line.starts_with("import ") || line.starts_with("export "))
    {
        return Err(invalid("The browser policy must be self-contained."));
    }
    Ok(js)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_contract() {
        let js = browser_policy().unwrap();
        assert_eq!(js, browser_policy().unwrap());
        assert_eq!(js.matches("function ").count(), 5);
        for signature in [
            "function aivSnapshot(dirty, newer, writable)",
            "function aivRetry(failures)",
            "function aivAutosave(enabled, connected, dirty, review, busy)",
            "function aivState(connected, dirty, review, restored, writable)",
            "function aivRestore(writable, edited, valid, newer)",
        ] {
            assert!(js.contains(signature), "{signature}");
        }
        for host in [
            "import ",
            "export ",
            "eval(",
            "require(",
            "document.",
            "window.",
            "fetch(",
            "sourceMappingURL",
        ] {
            assert!(!js.contains(host), "{host}");
        }
        let changed = compile(&SOURCE.replace("0 -> 250", "0 -> 275")).unwrap();
        assert_eq!(changed, js.replace("return 250;", "return 275;"));
        assert_ne!(changed, js);
    }

    #[test]
    fn rejects_drift_and_runtime_dependencies() {
        for source in [
            SOURCE.replace("snapshot dirty newer", "snapshot newer dirty"),
            SOURCE.replace("retry failures", "retry failures!Print"),
            SOURCE.replace("0 -> 250", "0 -> retry(1)"),
            SOURCE.replace("0 -> 250", "0 -> False"),
            SOURCE.replace("writable && !edited && valid && !newer", "1"),
            format!("{SOURCE}\nextra x Int = x\n"),
        ] {
            assert!(compile(&source).is_err(), "{source}");
        }
        // Integer division needs a helper imported by the JavaScript backend.
        let division = SOURCE.replace("0 -> 250", "0 -> failures / failures");
        let err = compile(&division).unwrap_err();
        assert_eq!(&*err.message, "The browser policy must be self-contained.");
    }

    #[test]
    fn decisions_match_the_aiv_oracle() {
        // Exercise all combinations on the Kit's BEAM target without a web host.
        let oracle = r#"
main!Print =
  retry(0) != 250 || retry(1) != 500 || retry(2) != 1000 -> print("early retry")
  retry(3) != 2000 || retry(4) != 4000 || retry(1000) != 4000 -> print("late retry")
  _ -> check(0)

check row!Print =
  a = row >= 16
  b = row % 16 >= 8
  c = row % 8 >= 4
  d = row % 4 >= 2
  e = row % 2 == 1
  row == 32 -> print("ok")
  snapshot(c, d, e) != expected_action(row % 8) -> print("snapshot")
  state(a, b, c, d, e) != expected_state(a, b, c, d, e) -> print("state")
  restore(b, c, d, e) != (row % 16 == 10) -> print("restore")
  autosave(a, b, c, d, e) != expected_delay(row) -> print("autosave")
  _ -> check(row + 1)

expected_delay mask =
  mask == 28 -> 850
  _ -> 0

expected_action mask =
  mask % 2 == 0 -> 3
  mask == 7 -> 2
  mask == 3 -> 1
  _ -> 0

expected_state connected dirty review restored writable =
  !connected -> "offline"
  !writable -> "online"
  review -> "review"
  restored -> "restored"
  dirty -> "pending"
  _ -> "online"
"#;
        let config = r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Print"]
"#;
        let mut sources = BTreeMap::from([("main".into(), format!("{SOURCE}\n{oracle}"))]);
        let app = crate::project::check_config(config, &mut sources, &Default::default()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let program = crate::runtime::compile(&app, dir.path()).unwrap();
        let output = aivlang::beam_command("escript", &[])
            .current_dir(dir.path())
            .env_remove("ERL_LIBS")
            .env("ERL_FLAGS", "+S 1:1 +A 1 -no_dot_erlang")
            .arg(program)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"ok\n", "{output:?}");
    }
}
