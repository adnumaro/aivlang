//! Check the typed text API against decoded UTF-8 input on BEAM.
use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

#[test]
fn text_bytes_counts_utf8_without_normalizing_or_counting_scalars() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=4\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n",
    )
    .unwrap();
    let file = root.join("src/main.aivl");
    let source = r#"main row =
  let s = row@value("")
  #{bytes:text.bytes(s),scalars:text.length(s)}
"#;
    fs::write(&file, source).unwrap();
    let kit = || {
        let mut command = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[]);
        command.current_dir(root).env("ERL_FLAGS", "+S 1:1 +A 1");
        command
    };
    for (topic, include, exclude) in [
        ("--text=bytes", "text.bytes", "text.length"),
        ("--text=length", "text.length", "text.bytes"),
    ] {
        let lesson = kit().args(["teach", topic]).output().unwrap();
        assert!(lesson.status.success(), "{lesson:?}");
        let tip = String::from_utf8(lesson.stdout).unwrap();
        assert!(tip.contains(include) && !tip.contains(exclude), "{tip}");
    }
    let query = kit()
        .args([
            "discover",
            "main.main",
            "--args",
            "String",
            "--to",
            "Int",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(query.status.success(), "{query:?}");
    let menu: Value = serde_json::from_slice(&query.stdout).unwrap();
    assert!(
        menu["functions"].as_array().unwrap().contains(&json!({
            "operation":"aiv/text.bytes","signature":"text.bytes(String)->Int"
        })),
        "{menu}"
    );

    // The final three strings have the same scalar count on both sides of 4 KiB.
    let prefix = "a".repeat(4094);
    let cases = [
        ("".to_owned(), 0, 0),
        ("Aiv".to_owned(), 3, 3),
        ("🦀".to_owned(), 4, 1),
        ("é".to_owned(), 2, 1),
        ("e\u{301}".to_owned(), 3, 2),
        (format!("{prefix}a"), 4095, 4095),
        (format!("{prefix}é"), 4096, 4095),
        (format!("{prefix}界"), 4097, 4095),
    ];
    let mut child = kit()
        .arg("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (text, _, _) in &cases {
        writeln!(input, "{}", json!({"value":text})).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows = String::from_utf8(output.stdout).unwrap();
    assert_eq!(rows.lines().count(), cases.len());
    for (line, (_, bytes, scalars)) in rows.lines().zip(cases) {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(row, json!({"bytes":bytes, "scalars":scalars}));
    }

    fs::write(file, source.replace("text.bytes(s)", "text.bytes(1)")).unwrap();
    let invalid = kit().args(["check", "--json"]).output().unwrap();
    assert!(!invalid.status.success(), "{invalid:?}");
    let error: Value = serde_json::from_slice(&invalid.stderr).unwrap();
    assert_eq!(error["code"], "T001", "{error}");
}
