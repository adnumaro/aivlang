//! Public type context must be useful even when a module exports no functions.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/flow")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        r#"entry = "main"
[modules.main]
imports = ["flow/model"]
calls = []
exports = ["main"]
[modules."flow/model"]
imports = ["base"]
[modules.base]
"#,
    )
    .unwrap();
    fs::write(
        root.join("src/base.aivl"),
        "pub type Identifier { Identifier(Int) }",
    )
    .unwrap();
    fs::write(
        root.join("src/flow/model.aivl"),
        r#"import base
pub type Entry(item) {
  Empty
  Labelled(id: base.Identifier, values: List(item))
  Pair(item, #(String, item))
}
pub type Transform(input, output) = fn(input) -> #(output, List(input))
pub type Title = String
pub opaque type Token(item) { Secret(payload: item, internal_id: Int) }
type Private { Hidden(secret: String) }
type Internal = Int
"#,
    )
    .unwrap();
    fs::write(
        root.join("src/main.aivl"),
        r#"import flow/model as graph
pub type Entry { Selected(graph.Entry(Int)) }
pub pure main() { "body stays private" }
"#,
    )
    .unwrap();
    dir
}

fn context(root: &Path, module: &str, flags: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["context", module])
        .arg(root)
        .args(flags)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn report(root: &Path, module: &str) -> Value {
    serde_json::from_str(&context(root, module, &["--types", "--json"])).unwrap()
}

#[test]
fn type_only_module_exposes_fields_parameters_and_aliases() {
    let dir = project();
    let data = report(dir.path(), "flow/model");
    assert_eq!(data["local"], json!({}));
    assert_eq!(data["available"], json!({}));
    assert_eq!(
        data["types"],
        json!({
            "base.Identifier": {"constructors": ["Identifier(Int)"]},
            "flow/model.Entry": {
                "parameters": ["item"],
                "constructors": [
                    "Empty",
                    "Labelled(id: base.Identifier, values: List(item))",
                    "Pair(item, #(String, item))"
                ]
            },
            "flow/model.Title": {"alias": "String"},
            "flow/model.Token": {"parameters": ["item"], "opaque": true},
            "flow/model.Transform": {
                "parameters": ["input", "output"],
                "alias": "fn(input) -> #(output, List(input))"
            }
        })
    );
}

#[test]
fn direct_types_survive_an_empty_call_list_without_leaking_transitive_definitions() {
    let dir = project();
    let data = report(dir.path(), "main");
    let types = &data["types"];
    assert_eq!(
        types["main.Entry"]["constructors"],
        json!(["Selected(graph.Entry(Int))"])
    );
    assert!(types.get("flow/model.Entry").is_some());
    assert!(types.get("base.Identifier").is_none());
    assert!(data["available"].as_object().unwrap().is_empty());
    for flags in [&["--types"][..], &["--types", "--json"][..]] {
        let output = context(dir.path(), "main", flags);
        for secret in [
            "Private",
            "Hidden",
            "Internal",
            "Secret",
            "payload",
            "internal_id",
            "body stays private",
        ] {
            assert!(!output.contains(secret), "{output}");
        }
    }
}

#[test]
fn context_without_types_keeps_both_output_formats_unchanged() {
    let dir = project();
    let root = dir.path();
    assert_eq!(
        context(root, "flow/model", &["--json"]),
        "{\"available\":{},\"grants\":[],\"local\":{},\"module\":\"flow/model\",\"ok\":true}\n"
    );
    let before = context(root, "flow/model", &[]);
    assert_eq!(
        before,
        "flow/model · direct grants {}\nLocal functions\nAvailable operations\n"
    );
    let after = context(root, "flow/model", &["--types"]);
    assert!(after.starts_with(&format!("{before}Public types\n")));
    assert!(after.contains("opaque flow/model.Token(item)\n"));
    assert!(after.contains("flow/model.Title = String\n"));
    assert!(after.contains("flow/model.Entry(item) { Empty Labelled("));
}

#[test]
fn generated_library_types_reveal_failures_without_receipt_internals() {
    let data = report(Path::new("../../examples/intent"), "narrative/publish");
    let types = &data["types"];
    for opaque in ["aiv/once/chapters.Request", "aiv/once/chapters.Receipt"] {
        assert_eq!(types[opaque], json!({"opaque": true}));
    }
    let failures = &types["aiv/once/chapters.Failure"]["constructors"];
    assert!(failures.as_array().unwrap().contains(&json!("Mismatch")));
    assert_eq!(data["available"].as_object().unwrap().len(), 1);
}
