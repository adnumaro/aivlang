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
imports = ["flow/model", "flow/vault"]
calls = []
exports = ["main"]
[modules."flow/model"]
imports = ["base", "flow/vault"]
calls = []
[modules."flow/vault"]
exports = ["issue"]
[modules.base]
imports = ["deep"]
[modules.deep]
"#,
    )
    .unwrap();
    for (module, source) in [
        // Main reaches this module only through two others.
        ("deep", "Private = Hidden(secret String)\nInternal(Int)\n"),
        ("base", "Identifier(Int)\n"),
        (
            "flow/model",
            "Entry(item) = Empty | Labelled(id Identifier, values List(item)) | Pair(left item, right #(String, item))\n",
        ),
        // Beside an equation, so only this module looks inside.
        (
            "flow/vault",
            "Token(item) = Secret(payload item, internal_id Int)\nissue item = Secret(payload: item, internal_id: 1)\n",
        ),
        (
            "main",
            "Chosen = Selected(Entry(Int))\nmain = \"body stays private\"\n",
        ),
    ] {
        fs::write(root.join(format!("src/{module}.aivl")), source).unwrap();
    }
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
fn type_only_module_exposes_fields_and_parameters() {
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
                    "Labelled(id Identifier, values List(item))",
                    "Pair(left item, right #(String, item))"
                ]
            },
            "flow/vault.Token": {"parameters": ["item"], "opaque": true}
        })
    );
}

// Only for old editions. The one syntax has no second name for a type.
#[test]
fn gone_type_aliases_name_their_target() {
    let dir = project();
    let path = dir.path().join("src/flow/model.aivl");
    let aliases = "pub type Transform(input, output) = fn(input) -> #(output, List(input))\npub type Title = String\n";
    fs::write(path, aliases).unwrap();
    let data = report(dir.path(), "flow/model");
    assert_eq!(
        data["types"]["flow/model.Title"],
        json!({"alias": "String"})
    );
    assert_eq!(
        data["types"]["flow/model.Transform"],
        json!({
            "parameters": ["input", "output"],
            "alias": "fn(input) -> #(output, List(input))"
        })
    );
}

#[test]
fn direct_types_survive_an_empty_call_list_without_leaking_transitive_definitions() {
    let dir = project();
    let data = report(dir.path(), "main");
    let types = &data["types"];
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
    // A module looks inside its own types.
    assert_eq!(
        types["main.Chosen"]["constructors"],
        json!(["Selected(Entry(Int))"])
    );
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
    assert!(after.contains("opaque flow/vault.Token(item)\n"));
    assert!(after.contains("flow/model.Entry(item) = Empty | Labelled("));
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
