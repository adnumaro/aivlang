//! These tests need OTP. They run without the Gleam CLI.
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
const CLI: &str = env!("CARGO_BIN_EXE_aivk");

fn run(project: &Path) -> String {
    let output = Command::new(CLI).arg("run").arg(project).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn chapter_state_lives_only_in_the_current_execution() {
    let expected = "Chapter published: The Threshold\nThis revision has already been published.\n";
    for example in ["../../examples/chapters", "../../examples/publishing"] {
        for _ in 0..2 {
            assert_eq!(run(Path::new(example)), expected);
        }
    }
}

#[test]
fn packaged_program_is_self_contained_and_type_checked_before_writing() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("spaces and a Unicode character λ");
    assert!(
        Command::new(CLI)
            .arg("new")
            .arg(&path)
            .output()
            .unwrap()
            .status
            .success()
    );
    let build = || Command::new(CLI).arg("build").arg(&path).output().unwrap();
    let ok = build();
    assert!(ok.status.success(), "{ok:?}");
    assert!(!String::from_utf8_lossy(&ok.stdout).contains("Hello"));
    let file = path.join("build/main.escript");
    let bytes = fs::read(&file).unwrap();
    fs::write(
        path.join("src/main.aivl"),
        "pub pure main() -> String { 1 }",
    )
    .unwrap();
    assert!(!build().status.success());
    assert_eq!(bytes, fs::read(&file).unwrap());
    let program = Command::new("escript")
        .arg(file)
        .current_dir(temp.path())
        .output()
        .unwrap();
    assert!(program.status.success(), "{program:?}");
    assert_eq!(String::from_utf8(program.stdout).unwrap(), "Hello, Aiv!\n");
}

#[test]
fn clock_and_pipelines_on_beam() {
    let dir = tempdir().unwrap();
    let path = dir.path();
    fs::create_dir(path.join("src")).unwrap();
    fs::write(
        path.join("aiv.toml"),
        r#"entry = "example"
[modules.example]
imports = ["aiv/console", "aiv/clock"]
exports = ["main"]
grants = ["Clock","Print"]"#,
    )
    .unwrap();
    fs::write(
        path.join("src/example.aivl"),
        r#"import aiv/console
import aiv/clock
pub fn main() -> Nil ! {Clock, Print} {
  case clock.now() > 0 {
    True -> "ok"
    False -> "clock error"
  }
  |> console.println
}"#,
    )
    .unwrap();
    assert_eq!(run(path), "ok\n");
}
