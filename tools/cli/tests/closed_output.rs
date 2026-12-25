//! The reader of a pipe can stop early, as in `aivk build | head -1`. The Kit then ends
//! without a panic, leaves whole files and still asks what nobody could hear. A program that
//! the Kit built ends as quietly. The test with a service is in access_postgres.rs.
mod projects;
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const POLICY: &str = r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/observe", "note"]
calls = ["any"]
grants = ["Print", "Trace"]
[modules.note]
exports = ["text"]
"#;

fn write(dir: &TempDir, file: &str, text: &str) {
    projects::write(dir.path(), file, text);
}

fn read(dir: &TempDir, file: &str) -> String {
    fs::read_to_string(dir.path().join(file)).unwrap()
}

/// A project that was built. Then its author gave an effect to `mark` and wrote both files in
/// a form that a build corrects.
fn edited() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    write(&dir, "aiv.toml", POLICY);
    let main = "main!Print,Trace = \"x\" |> mark note.text print\nmark t = t\n";
    write(&dir, "src/main.aivl", main);
    write(&dir, "src/note.aivl", "text t = t <> \"?\"\n");
    assert!(kit(dir.path(), &["build"]).status().unwrap().success());
    let main = main.replace("mark t = t", "mark t = trace(t)");
    write(&dir, "src/main.aivl", &main);
    write(&dir, "src/note.aivl", "text(t) = t + \"!\"\n");
    dir
}

fn kit(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(KIT);
    command.args(args).current_dir(root).stdin(Stdio::null());
    command.stdout(Stdio::null()).stderr(Stdio::null());
    command.env("AIV_PRIVATE_TERMS", "none");
    command
}

/// A pipe whose reader has already gone.
fn closed() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}

/// Whether the next check asks about the effect.
fn asks(dir: &TempDir) -> bool {
    let out = kit(dir.path(), &["check", "--json"])
        .stdout(Stdio::piped())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    report.get("notices").is_some()
}

#[test]
fn a_command_whose_reader_has_gone_ends_with_141_and_no_panic() {
    let dir = edited();
    for args in [
        &["check"][..],
        &["check", "--json"],
        &["build"],
        &["teach"],
        &["evidence"],
    ] {
        let mut command = kit(dir.path(), args);
        let out = command.stdout(closed()).stderr(Stdio::piped()).output();
        let out = out.unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(141), "{args:?} {said}");
        assert!(!said.contains("panicked"), "{args:?} {said}");
    }
}

#[test]
fn a_build_whose_reader_has_gone_finishes_every_file() {
    let dir = edited();
    let program = dir.path().join("build/main.escript");
    let old = fs::read(&program).unwrap();
    let mut command = kit(dir.path(), &["build"]);
    let out = command.stdout(closed()).stderr(Stdio::piped()).output();
    let out = out.unwrap();
    assert_eq!(out.status.code(), Some(141), "{out:?}");
    // The question goes to the other output, which is open.
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with("E208 · main.mark has the effect Trace"),
        "{said}"
    );
    assert!(read(&dir, "src/main.aivl").contains("mark t!Trace = trace(t)\n"));
    assert_eq!(read(&dir, "src/note.aivl"), "text t = t <> \"!\"\n");
    assert_ne!(fs::read(&program).unwrap(), old);
    let mut left: Vec<_> = fs::read_dir(dir.path().join("build"))
        .unwrap()
        .map(|file| file.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, [".checked", "main.escript"]);
    let ran = kit(dir.path(), &["run"]).stdout(Stdio::piped()).output();
    assert_eq!(ran.unwrap().stdout, b"x!\n");
}

#[test]
fn a_question_that_nobody_could_hear_is_asked_again() {
    let mut commands = vec![
        (&["check"][..], false),
        (&["check", "--json"], true),
        (&["build"], false),
        (&["run"], false),
    ];
    if cfg!(feature = "server") {
        commands.push((&["bundle", ".", "--out", "out"], false));
    }
    for (args, json) in commands {
        let dir = edited();
        let files = ["src/main.aivl", "src/note.aivl"].map(|file| read(&dir, file));
        let program = fs::read(dir.path().join("build/main.escript")).unwrap();
        let mut command = kit(dir.path(), args);
        // Only JSON has the question on the standard output.
        let out = match json {
            true => command.stdout(closed()).stderr(Stdio::piped()).output(),
            false => command.stderr(closed()).stdout(Stdio::piped()).output(),
        };
        let out = out.unwrap();
        assert_eq!(out.status.code(), Some(141), "{args:?} {out:?}");
        // The program did not start, and nothing changed.
        assert!(!out.stdout.starts_with(b"x"), "{args:?} {out:?}");
        assert_eq!(
            ["src/main.aivl", "src/note.aivl"].map(|file| read(&dir, file)),
            files,
            "{args:?}"
        );
        assert_eq!(
            fs::read(dir.path().join("build/main.escript")).unwrap(),
            program
        );
        assert!(!dir.path().join("out").exists());
        assert!(asks(&dir), "{args:?}");
        assert!(!asks(&dir), "{args:?}");
    }
}

#[test]
fn a_refusal_keeps_its_status() {
    let dir = edited();
    write(&dir, "src/main.aivl", "main = nope\n");
    for command in ["check", "build", "run"] {
        let mut command = kit(dir.path(), &[command]);
        let status = command.stdout(closed()).stderr(closed()).status().unwrap();
        assert_eq!(status.code(), Some(1));
    }
}

/// Like a full disk. The limit is on the size of a file, and the signal for it is ignored.
#[cfg(unix)]
#[test]
fn another_write_error_has_a_message() {
    let dir = edited();
    let out = Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$0\" teach > full"])
        .arg(KIT)
        .current_dir(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.starts_with("IO01 · The output could not be written. "),
        "{said}"
    );
}

/// A built program. Without `reads` its reader has gone, and otherwise it goes after that
/// many bytes. The answer is the status and what the program said on the other output.
fn unread(command: &mut Command, input: &[u8], reads: usize) -> (Option<i32>, String) {
    let (mut reader, writer) = std::io::pipe().unwrap();
    if reads == 0 {
        drop(reader);
        reader = std::io::pipe().unwrap().0;
    }
    command.stdin(Stdio::piped()).stdout(writer);
    let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
    // The command keeps a copy of the writer, which is no reader.
    child.stdin.take().unwrap().write_all(input).unwrap();
    if reads > 0 {
        reader.read_exact(&mut vec![0; reads]).unwrap();
    }
    drop(reader);
    let out = child.wait_with_output().unwrap();
    (out.status.code(), String::from_utf8(out.stderr).unwrap())
}

/// A project of one module, built, and its program.
fn program(policy: &str, main: &str) -> (TempDir, Command) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let modules = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
    write(&dir, "aiv.toml", &format!("{modules}{policy}"));
    write(&dir, "src/main.aivl", main);
    assert!(kit(dir.path(), &["build"]).status().unwrap().success());
    let mut run = Command::new("escript");
    run.arg(dir.path().join("build/main.escript"));
    (dir, run)
}

const PRINTS: &str = "imports = [\"aiv/console\"]\ngrants = [\"Print\"]\n";
const QUIET: (Option<i32>, String) = (Some(141), String::new());

#[test]
fn a_console_program_ends_quietly_when_nobody_reads_it() {
    let three = "main!Print =\n  _ = print(\"a\")\n  _ = print(\"b\")\n  print(\"c\")\n";
    // This one never ends by itself.
    let endless = "main!Print = tick(1)\ntick n!Print =\n  _ = print(\"a\")\n  tick(n + 1)\n";
    for (main, reads) in [(three, 0), (endless, 0), (endless, 2)] {
        let (dir, mut run) = program(PRINTS, main);
        assert_eq!(unread(&mut run, b"", reads), QUIET, "{main}{reads}");
        // The Kit adds nothing to it.
        assert_eq!(unread(&mut kit(dir.path(), &["run"]), b"", reads), QUIET);
    }
    let dir = tempfile::tempdir().unwrap();
    let mut single = kit(dir.path(), &["single"]);
    assert_eq!(unread(&mut single, three.as_bytes(), 0), QUIET);
    // With a reader, nothing changes.
    let (_dir, mut run) = program(PRINTS, three);
    let out = run.output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    assert_eq!(out.stdout, b"a\nb\nc\n");
}

#[test]
fn a_worker_ends_quietly_when_nobody_reads_it() {
    let (dir, mut run) = program("imports = [\"aiv/json\"]\n", "main v Value = v\n");
    let line = b"{\"a\":1}\n";
    assert_eq!(unread(&mut run, line, 0), QUIET);
    assert_eq!(unread(&mut kit(dir.path(), &["run"]), line, 0), QUIET);
}

/// Like a full disk, as above.
#[cfg(unix)]
#[test]
fn a_program_says_why_its_output_could_not_be_written() {
    let (dir, _) = program(PRINTS, "main!Print = print(\"a\")\n");
    let out = Command::new("sh")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 0; exec escript build/main.escript > full",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(said, "The output could not be written: efbig\n");
}

/// Only the entry of a console program or of a worker ends it. Anywhere else the text is
/// lost, and whoever printed goes on.
#[test]
fn a_print_ends_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = include_str!("../../../runtime/beam/aiv_rt.erl");
    write(&dir, "aiv_rt.erl", runtime);
    let probe = include_str!("fixtures/unread.escript");
    write(&dir, "unread.escript", probe);
    let mut run = Command::new("escript");
    let run = run.arg("unread.escript").current_dir(dir.path());
    let (status, said) = unread(run, b"", 0);
    assert_eq!(status, Some(0), "{said}");
    assert_eq!(read(&dir, "answer"), "went on");
}
