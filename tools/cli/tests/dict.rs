mod projects;
use serde_json::Value;
use std::{fs, process::Command};

fn run(args: &[&str], body: &str, imports: &str, success: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), body).unwrap();
    projects::modules(&dir.path(), &format!(
        "entry='main'\n[modules.main]\nexports=['main']\nimports=[{imports}]\ngrants=['Print']\n"
    ));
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
        r#"main!Print = case checks
  True -> print("ok")
  False -> print("invalid")
checks =
  key = #(1, 2)
  d = dict.insert(dict.new, key, Error(Nil))
  updated = dict.insert(d, key, Ok(9))
  deleted = dict.delete(updated, key)
  dict.size(d) == 1 && dict.size(updated) == 1 && dict.size(deleted) == 0 && dict.get(d, key) == Ok(Error(Nil)) && dict.get(updated, key) == Ok(Ok(9)) && dict.get(deleted, key) == Error(Nil) && dict.delete(updated, #(2, 1)) == updated"#,
        "'aiv/dict','aiv/console'",
        true,
    );
    assert_eq!(output.trim(), "ok");
}

#[test]
fn dictionary_import_does_not_grant_effects_or_expose_raw_entries() {
    let report: Value = serde_json::from_str(&run(
        &["context", "main", "--json", "--types"],
        "main = dict.new, 1, \"a\" |> dict.insert dict.delete(1)",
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
        r#"dict.new, 1, 2 |> dict.insert dict.get("bad")"#,
        r#"dict.new, 1, 2 |> dict.insert dict.insert(1, "bad")"#,
        "dict.put(1, Error(Nil), dict.new)",
        "Dict",
    ] {
        let src = format!("main = {expr}");
        let refusal = run(&["check"], &src, "'aiv/dict'", false);
        assert!(refusal.starts_with("T001"), "{refusal}");
    }
    let refusal = run(&["check"], "main = dict.size(dict.new)", "", false);
    assert!(
        refusal.starts_with("T001 · main does not import aiv/dict.\n") && refusal.contains("aivk form modules/main imports+=aiv/dict\n"),
        "{refusal}"
    );
}
