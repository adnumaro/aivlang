//! Generate small, versioned instructions from the compiler that will check
//! the submission. Do not copy project comments, examples or answers into a card.
use crate::{Diagnostic, context, gleam, operation, project};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const BOOTSTRAP: &str = "Keep policy and tests fixed. Run `aivk teach MODULE.FUNCTION` for rules. Pipe the body to `aivk fill MODULE.FUNCTION` before editing. Use `aivk teach --error CODE` for failures. Test behavior.\n";

pub fn intro() -> String {
    format!(
        r#"# Aiv Kit {VERSION}

Aiv uses Gleam expressions in src/*.aivl. Declare imports, exports and grants in aiv.toml. Export main() for a console, pure main(json.Value) -> json.Value for a worker or pure main(json.Value, json.Value) -> tx.Decision for a transaction. Keep policy changes separate from implementation.

```gleam
pure double(n: Int) -> Int {{ n * 2 }}
pub pure main() -> Int {{ double(3) }}
```

Return the last expression. Use let for bindings, #(...) for tuples, case for branches and {{...}} for groups. Keep functions first order. Public functions need an effect contract. A pure function cannot print, abort or write through helpers. A command declares effects with ! {{Print}} and requires a grant for direct printing.

Run aivk inspect --json to find operations. Use aivk teach MODULE.FUNCTION for a scoped card, including experimental transition modules. Use aivk context MODULE --types for more signatures. Validate with aivk check --json. A passing check cannot establish a product requirement.
"#
    )
}

pub fn card(
    root: &Path,
    op: &str,
    is_gleam: bool,
    sources: &mut BTreeMap<String, String>,
) -> Result<String, Diagnostic> {
    let (app, config) = if is_gleam {
        *sources = project::load_sources(root, gleam::EXT)?;
        let config = gleam::config(root)?;
        (gleam::check_config(&config, &mut sources.clone())?, config)
    } else {
        let config = project::config(root)?;
        if let Some(schema) = project::contract(&config, op)?.1 {
            return Ok(schema.lesson(op));
        }
        *sources = project::load(root)?;
        (
            project::check_config(&config, &mut sources.clone())?,
            config,
        )
    };
    checked_card(&app, op, &config, is_gleam, sources)
}

pub(crate) fn checked_card(
    app: &project::Checked,
    op: &str,
    config: &str,
    is_gleam: bool,
    sources: &BTreeMap<String, String>,
) -> Result<String, Diagnostic> {
    let (module, name) = op.split_once('.').ok_or_else(|| {
        Diagnostic::project("C002", "Choose a public operation as module.function.")
    })?;
    if let Some(schema) = app.transitions.get(op) {
        return Ok(schema.lesson(op));
    }
    let braces = "Group with braces, never parentheses.";
    let (language, grouping) = if is_gleam {
        ("Gleam with Aiv policy".to_string(), braces)
    } else {
        let edition = project::contract(config, op)?.0;
        (
            format!("Aiv edition {edition}"),
            if edition == 2 {
                "Parentheses can group expressions."
            } else {
                braces
            },
        )
    };
    let source = sources
        .get(module)
        .ok_or_else(|| Diagnostic::project("C002", "Unknown application module."))?;
    let signature = operation::signature(app, module, name, source)?;
    let row = &app.effects[op];
    let mut text = format!(
        "# {language} · Kit {VERSION} · {op}\n{signature}\nReturn only the body. Use Gleam expressions. {grouping} Use let for bindings, #(a, b) for tuples and case n {{ 0 -> 1 _ -> n }} for branches. Last expression returns. No closures or new imports.\n"
    );
    if row.is_empty() {
        text.push_str("Pure. No I/O, panic or assert.\n");
    } else {
        writeln!(
            text,
            "Effects: {}. Preserve reachable effects.",
            row.iter().cloned().collect::<Vec<_>>().join(", ")
        )
        .unwrap();
        let empty = Default::default();
        let reachable = app.reachable.get(op).unwrap_or(&empty);
        if reachable != row {
            let actual = if reachable.is_empty() {
                "(none)".to_owned()
            } else {
                reachable.iter().cloned().collect::<Vec<_>>().join(", ")
            };
            writeln!(text, "Reachable: {actual}").unwrap();
        }
    }
    for import in &app.modules[module].definitions.imports {
        let Some(alias) = import.used_name() else {
            continue;
        };
        match import.module.as_str() {
            "aiv/tx" => writeln!(text, "Return {alias}.Commit or {alias}.Reject(reason). The host checks expected revision and can apply only the original intent.").unwrap(),
            "aiv/json" => writeln!(text, "Missing fields return null. Check {alias}.kind(v) for string, number, boolean, array, object or null. int also accepts decimal strings.").unwrap(),
            _ => {}
        }
    }
    let interface = context::interface(app, module, false)?;
    let mut first = true;
    for (symbol, info) in &interface.available {
        let Some((dep, function)) = symbol.split_once('.') else {
            continue;
        };
        let Some(import) = app.modules[module]
            .definitions
            .imports
            .iter()
            .find(|i| i.module == dep)
        else {
            continue;
        };
        let spelling = import
            .unqualified_values
            .iter()
            .find(|v| v.name == function)
            .map(|v| v.used_name().to_string())
            .or_else(|| import.used_name().map(|name| format!("{name}.{function}")));
        if let Some(spelling) = spelling
            && info.effects.is_subset(row)
        {
            if dep == "aiv/json" {
                // Use the spelling in scope once. Retain the checked type and
                // argument order, including unqualified or renamed imports.
                let signature = info.signature.strip_prefix("fn").unwrap_or(&info.signature);
                writeln!(text, "{spelling}{signature}").unwrap();
                continue;
            }
            if first {
                text.push_str(
                    "Allowed IDs below. Use the actual imported name or alias for calls.\n",
                );
                first = false;
            }
            write!(text, "{symbol} {}", info.signature).unwrap();
            if symbol.rsplit('/').next() != Some(spelling.as_str()) {
                write!(text, " as {spelling}").unwrap();
            }
            text.push('\n');
            if symbol == "aiv/flow.run" {
                text.push_str("Supply four named pure application functions as key, gate, change and render.\n");
            }
        }
    }
    Ok(text)
}

pub fn repair(code: &str) -> Result<String, Diagnostic> {
    let help = match code {
        "A000" | "A001" | "A004" | "A005" => {
            "Check edition, source names and manifest declarations. Aiv uses .aivl and checked Gleam uses .gleam."
        }
        "A002" | "A010" | "E301" => {
            "Use an allowed operation from aivk context MODULE. Keep grants and call restrictions fixed."
        }
        "A003" => {
            "Application attributes and direct foreign calls are unavailable. Use an approved interface."
        }
        "A006" | "A009" => {
            "Match public functions to exports. Use public main() or a pure worker with one JSON parameter. A transaction takes JSON intent and state and returns aiv/tx.Decision."
        }
        "A007" => {
            "Break the import cycle. Move shared values into a dependency that imports neither caller."
        }
        "A008" | "E206" => {
            "Use the declared resource name consistently. Keep raw and conditional stores separate."
        }
        "B001" | "B002" | "B003" => {
            "Check the Erlang toolchain and a writable, non-symlink build directory."
        }
        "C001" | "C002" => {
            "Use aivk inspect --json to identify a public application function. Use its full module path."
        }
        "C003" => {
            "Provide every parameter type and the return type explicitly. Inferred holes cannot fix an editing boundary."
        }
        "C004" => {
            "Supply just the nonempty body on stdin. Leave the declaration, enclosing braces and neighboring functions alone."
        }
        "C005" => {
            "Restore reachable effects, including delegated writes. Test the actual outcome. A matching effect set alone cannot prove execution."
        }
        "C008" => {
            "Keep all public types fixed. A new recursive call can narrow an inferred type in an untouched function."
        }
        "C006" => {
            "Get fresh tickets for this project. Recheck the intended edits against the new base."
        }
        "C007" => {
            "Submit exactly one body per authorized operation. Keep the ticket base fixed and omit extra fields."
        }
        "N001" => {
            "Use decimal constants up to 9223372036854775807 or choose BEAM for larger integers."
        }
        "N002" => "Check that clang++ can compile C++23 and that the output path is writable.",
        "N003" => {
            "Supply one row per line with whitespace between all fields. Use signed 64-bit integers."
        }
        "N004" => {
            "Inspect the failing input. Native execution rejects overflowing intermediates. Use BEAM for unrestricted integers."
        }
        "P001" => {
            "Check delimiters. Use #(a, b) for tuples, {a + b} for grouping and f(x) for calls. Try aivk suggest on an Aiv project."
        }
        "P002" | "E202" | "E205" => {
            "Match the approved public contract. Use pub pure for no effects. Queries cannot write. Declare command effects after ! in braces."
        }
        "T001" | "T002" => {
            "Compare argument order and result types with the checked interface. Verify every case branch returns the same type."
        }
        "E201" | "E204" => {
            "Follow the diagnostic call path to the disallowed effect. Keep the contract fixed and choose an approved operation."
        }
        "E203" | "E207" => {
            "Use direct calls. Only flow.run accepts four named, pure application steps. Check their helpers for effects."
        }
        "IO01" | "IO02" => {
            "Check the path and permissions. Create projects only in a new directory."
        }
        "R001" => "Inspect the runtime exit and the failing input before retrying.",
        "R011" => {
            "Policy fixes the quantity, selector and routes. Use move invalid CODE short CODE with no route lines."
        }
        "R010" => {
            "Use a dedicated module with one export, edition 2 and a valid transition schema. Ask the owner to resolve invalid policy."
        }
        "R002" | "R009" => {
            "Use one clause per line. Write optional stop CODE if CONDITION (use && and ||), one move and optional set FIELD = EXPRESSION clauses. Use move invalid CODE short CODE if policy fixes the routes. Otherwise use move AMOUNT by SELECTOR invalid CODE short CODE followed by VALUE: SOURCE -> DESTINATION routes."
        }
        "R003" | "R004" => {
            "Use only the named fields and supported operators. Conditions are Boolean. Amount, selector and assignments are Int."
        }
        "R005" => "Use positive decimal error codes. Use a positive literal divisor after %.",
        "R006" | "R007" => {
            "Write VALUE: SOURCE -> DESTINATION. Use each numeric label once and two distinct balance names."
        }
        "R008" => "Set each metadata field at most once. Only move may change balances.",
        _ => {
            return Err(Diagnostic::project(
                "C001",
                "Unknown diagnostic. Use the code from aivk check --json.",
            ));
        }
    };
    Ok(format!("Aiv Kit {VERSION} · {code}\n{help}\n"))
}
