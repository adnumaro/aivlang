//! The reader of a pipe can stop early, as in `aivk build | head -1`. The Kit then ends
//! without a panic, leaves whole files and still asks what nobody could hear.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const POLICY: &str = r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/observe", "note"]
grants = ["Print", "Trace"]
[modules.note]
exports = ["text"]
"#;

fn write(dir: &TempDir, file: &str, text: &str) {
    fs::write(dir.path().join(file), text).unwrap();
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
