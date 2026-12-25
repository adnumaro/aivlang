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

/// One line in the names of the source, and nothing about Erlang.
#[test]
fn a_program_that_fails_says_what_failed_and_ends_with_1() {
    let head = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\", \"sea/tide\"]\ngrants = [\"Print\"]\n[modules.\"sea/tide\"]\nexports = [\"rise\", \"high\", \"stop\"]\ngrants = [\"Abort\"]\n";
    let tide = "rise x =\n  y = x *. 10.0\n  y >. 1.0 -> \"high\"\n  _ -> \"low\"\nhigh = rise(1.0e308)\nstop n Int!Abort = case n\n  0 -> \"calm\"\n  1 -> panic\n  _ -> panic as \"No tide in 京都\"\n";
    for (last, said) in [
        ("tide.rise(1.0e308)", "sea/tide.rise failed because a Float got too large."),
        ("tide.high", "sea/tide.high failed because a Float got too large."),
        ("tide.stop(1)", "sea/tide.stop stopped with panic in src/sea/tide.aivl, line 8."),
        ("tide.stop(2)", "sea/tide.stop stopped with panic in src/sea/tide.aivl, line 9: No tide in 京都"),
    ] {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/sea")).unwrap();
        projects::write(dir.path(), "aiv.toml", head);
        projects::write(dir.path(), "src/sea/tide.aivl", tide);
        let main = format!("main!Print,Abort =\n  _ = print(\"first\")\n  print({last})\n");
        projects::write(dir.path(), "src/main.aivl", &main);
        let out = Command::new(CLI).arg("build").arg(dir.path()).output();
        assert!(out.as_ref().unwrap().status.success(), "{out:?}");
        let mut run = Command::new("escript");
        let out = run.arg(dir.path().join("build/main.escript")).output();
        let out = out.unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{said}\n"));
        assert_eq!(out.stdout, b"first\n");
        assert_eq!(out.status.code(), Some(1));
    }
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
