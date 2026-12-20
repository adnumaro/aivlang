use serde_json::Value;
use std::{fs, process::Command};

fn run(args: &[&str], body: &str, imports: &str, success: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), body).unwrap();
    fs::write(dir.path().join("aiv.toml"), format!(
        "entry='main'\n[modules.main]\nexports=['main']\nimports=[{imports}]\ngrants=['Print']\n"
    )).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(result.status.success(), success, "{result:?}");
    String::from_utf8(if success {
        result.stdout
    } else {
        result.stderr
    })
    .unwrap()
}

#[test]
fn immutable_maps_preserve_nested_values_and_old_versions() {
    let output = run(
        &["run"],
        r#"import aiv/dict
import aiv/console

fn checks() {
  let key = #(1, 2)
  let d = dict.insert(dict.new(), key, Error(Nil))
  let updated = dict.insert(d, key, Ok(9))
  let deleted = dict.delete(updated, key)
  dict.size(d) == 1 && dict.size(updated) == 1 && dict.size(deleted) == 0
  && dict.get(d, key) == Ok(Error(Nil)) && dict.get(updated, key) == Ok(Ok(9))
  && dict.get(deleted, key) == Error(Nil)
  && dict.delete(updated, #(2, 1)) == updated
}

pub command main() -> Nil ! {Print} {
  case checks() {
    True -> console.println("ok")
    False -> console.println("invalid")
  }
}"#,
        "'aiv/dict','aiv/console'",
        true,
    );
    assert_eq!(output.trim(), "ok");
}

#[test]
fn dictionary_import_does_not_grant_effects_or_expose_raw_entries() {
    let report: Value = serde_json::from_str(&run(
        &["context", "main", "--json", "--types"],
        "import aiv/dict\npub pure main() -> dict.Dict(Int, String) { dict.new() }",
        "'aiv/dict'",
        true,
    ))
    .unwrap();
    let api = report["available"].as_object().unwrap();
    assert_eq!(api.len(), 5);
    for f in ["new", "insert", "get", "delete", "size"] {
        assert_eq!(
            api[&format!("aiv/dict.{f}")]["effects"],
            serde_json::json!([])
        );
    }
}

#[test]
fn wrong_key_or_value_private_constructor_and_missing_permission_fail() {
    for expr in [
        r#"dict.get(dict.insert(dict.new(), 1, 2), "bad")"#,
        r#"dict.insert(dict.insert(dict.new(), 1, 2), 1, "bad")"#,
        "dict.put(1, Error(Nil), dict.new())",
        "dict.Dict()",
    ] {
        let src = format!("import aiv/dict\npub pure main() {{ {expr} }}");
        assert!(run(&["check"], &src, "'aiv/dict'", false).contains("T001"));
    }
    assert!(
        run(
            &["check"],
            "import aiv/dict\npub pure main() { dict.size(dict.new()) }",
            "",
            false
        )
        .contains("A002")
    );
}
