//! These tests need OTP. They run without the Gleam CLI.
mod projects;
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
    fs::write(path.join("src/main.aivl"), "main!Print = print(True)").unwrap();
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
    projects::modules(&path, &r#"entry = "example"
[modules.example]
imports = ["aiv/console", "aiv/clock"]
exports = ["main"]
grants = ["Clock","Print"]"#);
    fs::write(
        path.join("src/example.aivl"),
        r#"main!Clock,Print = clock.now() > 0 |> status print
status running = case running
  True -> "ok"
  False -> "clock error""#,
    )
    .unwrap();
    assert_eq!(run(path), "ok\n");
}

/// A project of one module that prints, and its output.
fn printed(source: &str) -> String {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    projects::write(
        dir.path(),
        "aiv.toml",
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\"]\ngrants = [\"Print\"]\n",
    );
    projects::write(dir.path(), "src/main.aivl", source);
    run(dir.path())
}

/// Names that Erlang reserves or defines itself, and text that looks like its escapes.
#[test]
fn names_and_strings_of_a_source_stay_what_they_are_in_erlang() {
    let source = r#"P(x Int, y String)
main!Print =
  _ = P(x: 1, y: "real") |> get(2) print
  _ = print(f("a", "b", "c", "d", "e", "f"))
  print("~p ~\" \\u{41} \\x{41} \u{41} ' ${x} %% <<\"")
get p P n = element(n, p) <> p.y <> size(3) <> is_atom("k") <> module_info("i")
element n Int p P = p.y <> "-"
size n Int = "s"
is_atom s = s
module_info s = s
f receive div maybe query self end = receive <> div <> maybe <> query <> self <> end
"#;
    assert_eq!(
        printed(source),
        "real-realski\nabcdef\n~p ~\" \\u{41} \\x{41} A ' ${x} %% <<\"\n"
    );
}

/// The guide of the kernel says that a division by zero gives zero. The rows of a decision
/// do that. In the condition of a `case` the row fails instead, also with a `!` before it.
#[test]
#[ignore = "audit: DIVISION BY ZERO IN A CASE CONDITION"]
fn a_division_by_zero_gives_zero_in_the_condition_of_a_case() {
    let source = "Plan = Free | Paid(seats Int, tables Int)
main!Print = print(rows(9, 0) <> \" \" <> arms(Paid(seats: 9, tables: 0)))
rows seats tables =
  seats / tables > 4 -> \"refused\"
  !(seats / tables > 4) -> \"accepted\"
  _ -> \"neither\"
arms plan = case plan
  Paid(seats, tables) if seats / tables > 4 -> \"refused\"
  Paid(seats, tables) if !(seats / tables > 4) -> \"accepted\"
  _ -> \"neither\"
";
    assert_eq!(printed(source), "accepted accepted\n");
}

/// An atom of Erlang has at most 255 characters.
#[test]
#[ignore = "audit: LONG NAMES REACH ERLC"]
fn a_name_too_long_for_erlang_builds_or_is_refused_in_the_source() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let name = "a".repeat(256);
    projects::write(
        dir.path(),
        "aiv.toml",
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\"]\ngrants = [\"Print\"]\n",
    );
    let source = format!("main!Print = print({name}(\"x\"))\n{name} s = s <> \"b\"\n");
    projects::write(dir.path(), "src/main.aivl", &source);
    let out = Command::new(CLI).arg("build").arg(dir.path()).output();
    let said = String::from_utf8(out.unwrap().stderr).unwrap();
    assert!(!said.contains("erlc"), "{said}");
}
