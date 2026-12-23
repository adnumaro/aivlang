//! Exercise string interpolation through checked projects and BEAM.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

fn project(source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n",
    )
    .unwrap();
    dir
}

fn cli(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.current_dir(dir.path()).env("ERL_FLAGS", "+S 1");
    cmd
}

fn reject(source: &str, code: &str) -> Value {
    let out = cli(&project(source))
        .args(["check", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "{source:?} {out:?}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{source:?} {d}");
    d
}

fn run(source: &str, expected: &str) {
    let dir = project(source);
    let out = cli(&dir).arg("run").output().unwrap();
    assert!(out.status.success(), "{source:?} {out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
}

#[test]
fn variables_are_strings_and_add_no_calls_or_effects() {
    let source = r#"main!Print = "Aiv" |> greeting print
greeting name = f"Hello, $name!""#;
    let dir = project(source);
    let out = cli(&dir)
        .args(["describe", "main.greeting", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["inferred"]["params"], json!(["name String"]));
    assert_eq!(report["inferred"]["returns"], "String");
    assert_eq!(report["inferred"]["effects"], json!([]));
    assert_eq!(report["inferred"]["calls"], json!([]));
    run(source, "Hello, Aiv!\n");
    reject(&source.replace("main!Print", "main"), "E201");
}

#[test]
fn unicode_dollars_escapes_and_adjacent_names_survive_execution() {
    run(
        r#"main!Print = "海", "ñ" |> join print
join first_name second2 =
  let pair = f"$first_name$second2"
  f"λ \"$pair\" \\ $$ $$$first_name \u{24}second2\n// $second2!""#,
        "λ \"海ñ\" \\ $ $海 $second2\n// ñ!\n",
    );
}

#[test]
fn guards_concatenate_inlined_prefixes_as_utf8() {
    run(
        r#"main!Print = "Ωx" |> label print
label input = case input
  "Ω" as prefix <> tail if prefix <> tail == input && tail <> prefix == "xΩ" -> prefix
  _ -> "miss""#,
        "Ω\n",
    );
}

#[test]
fn punctuation_after_a_name_is_text_and_many_names_stay_shallow() {
    run(
        r#"main!Print = "Ada" |> label print
label name = f"$name().$name!""#,
        "Ada().Ada!\n",
    );
    let source = format!(
        "main = label(\"x\")\nlabel name = f\"{}\"",
        "$name".repeat(4096)
    );
    let dir = project(&source);
    let out = cli(&dir).arg("check").output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn formatted_values_group_and_plain_strings_keep_their_bytes() {
    run(
        r#"main!Print = "A" |> test_value print
test_value x =
  f"[$x]" == "[" <> x <> "]" && f"$x$$y" == x <> "$y" -> "ok"
  _ -> "bad""#,
        "ok\n",
    );
    for plain in [r#"f"ok""#, r#"f"""#] {
        reject(&format!("main = {plain}"), "P007");
    }
    run(
        "main!Print =\n  let name = \"there\"\n  print(f\"Hi $name\")",
        "Hi there\n",
    );
    run(
        "main!Print =\n  let f = \"ok\"\n  print(f <> \"$missing\")",
        "ok$missing\n",
    );
    // A space parts the letter from the string, so nothing interpolates.
    reject(
        "main!Print =\n  let f = \"ok\"\n  print(f \"$missing\")",
        "P003",
    );
}

#[test]
fn a_function_named_f_takes_an_ordinary_string() {
    run(
        "main!Print = \"$name\" |> f print\nf value = value",
        "$name\n",
    );
}

// Only for old editions. Every module of the one syntax holds equations.
#[test]
fn gone_a_module_with_blocks_keeps_its_own_string_syntax() {
    run(
        r#"import aiv/console
pub command main() ! {Print} { console.println(f("$name")) }
pure f(value) { value }"#,
        "$name\n",
    );
    reject(r#"pub pure main() { f"$" }"#, "T001");
}

#[test]
fn malformed_placeholders_report_the_dollar_in_original_columns() {
    for invalid in [
        "$",
        "$1",
        "$_value",
        "$A",
        "$badName",
        "$let",
        "$panic",
        "$ñ",
        "$()",
        "${value}",
        "${console.println(1)}",
        "$ x",
    ] {
        let prefix = r#"render name = f"ñ😀 \"\u{41} $$ $name "#;
        let source = format!("main = render(\"ok\")\r\n{prefix}{invalid}\"");
        let d = reject(&source, "P004");
        assert_eq!(d["line"], 2);
        assert_eq!(d["column"], prefix.chars().count() + 1);
    }
    reject("main = two(\"a\")\ntwo x = f\"$x\nline\"", "P003");
    reject("main = two(\"a\")\ntwo x = f\"$x\" // comment", "P007");
}

#[test]
fn checked_names_keep_their_columns_even_after_escapes() {
    for text in ["$", r#"λ\u{1f642} \" $$$$ $"#] {
        // An Int only lacks its format, so the diagnostic points at the dollar.
        for (value, ty, name) in [("True", "Bool", 1), ("1", "Int", 0)] {
            let prefix = format!("show n {ty} = f\"{text}");
            let source = format!("main = show({value})\r\n{prefix}n\"");
            let d = reject(&source, "T001");
            assert_eq!(d["line"], 2);
            assert_eq!(d["column"], prefix.chars().count() + name);
        }
    }
    let prefix = r#"main = f"λ\t$$ $"#;
    let d = reject(&format!("{prefix}unknown!\""), "T001");
    assert_eq!(d["column"], prefix.chars().count() + 1);
}
