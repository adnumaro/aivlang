//! The console profile consumes only the submitted bytes and a fixed policy.
mod projects;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

fn single(dir: &TempDir, flags: &[&str], source: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("single")
        .args(flags)
        .current_dir(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(source).unwrap();
    child.wait_with_output().unwrap()
}

fn reject(dir: &TempDir, source: &[u8], code: &str) -> Value {
    let out = single(dir, &["--check", "--json"], source);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{d}");
    assert_eq!(d["ok"], false);
    d
}

#[test]
fn single_runs_one_source_and_check_never_executes() {
    let dir = tempdir().unwrap();
    let source = r#"main!Print = "Aiv" |> greeting print
greeting name = f"Hello, $name!""#
        .as_bytes();
    let checked = single(&dir, &["--check", "--json"], source);
    assert!(checked.status.success(), "{checked:?}");
    let info: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(info["ok"], true);
    assert_eq!(info["profile"], "single");
    assert_eq!(info["modules"], 1);
    assert_eq!(
        info["effects"],
        json!({"main.main":["Print"],"main.greeting":[]})
    );
    let human = single(&dir, &["--check"], source);
    assert!(human.status.success() && String::from_utf8_lossy(&human.stdout).starts_with("OK"));
    assert!(!String::from_utf8_lossy(&human.stdout).contains("Hello"));
    let run = single(&dir, &[], source);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(run.stdout, b"Hello, Aiv!\n");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn single_input_keeps_the_console_ceiling() {
    let dir = tempdir().unwrap();
    let source = b"main!Print = print(ready)\nready = \"All aboard\"\n";
    let flags = ["--check", "--json"];
    // The Kit corrects what it knows here too.
    let old = b"main!Print = ~p(ready())\nready = \"All aboard\"\n";
    assert!(single(&dir, &flags, old).status.success());
    assert_eq!(single(&dir, &[], old).stdout, b"All aboard\n");
    let checked = single(&dir, &flags, source);
    assert!(checked.status.success(), "{checked:?}");
    let info: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(
        info["effects"],
        json!({"main.main":["Print"], "main.ready":[]})
    );
    let output = single(&dir, &[], source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"All aboard\n");
    for (source, code) in [
        ("main = clock.now", "A002"),
        ("main!Clock = clock.now", "E301"),
        ("main = ready()\nready!Print = print(\"no\")", "E201"),
        ("main = todo", "P003"),
        ("main = True\nf x:: = x", "P003"),
    ] {
        let out = single(&dir, &flags, source.as_bytes());
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        let diag: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(diag["code"], code, "{source} {diag}");
        assert_eq!(diag["file"], "<stdin>");
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn single_never_adopts_project_authority_or_sibling_code() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/helper.aivl"), "value = 7").unwrap();
    projects::modules(&dir.path(), &"entry='main'\n[modules.main]\nexports=['main']\nimports=['helper','aiv/clock']\ncalls=['any']\ngrants=['Clock']\n[modules.helper]\nexports=['value']\n");
    for (source, code) in [
        ("main = helper.value()", "T001"),
        ("main = clock.now()", "A002"),
        ("main!Clock = clock.now()", "E301"),
        ("main = Nil\nunused!Abort = panic", "E301"),
        ("main!Abort = 1", "E301"),
        ("main = print(\"no\")", "E201"),
        ("main = other()\nother!Print = print(\"no\")", "E201"),
        ("main = panic", "E301"),
        ("main = 1 } fn helper() { 2", "P007"),
        ("helper = 42", "A006"),
        ("main x = x", "A009"),
        ("", "P003"),
    ] {
        reject(&dir, source.as_bytes(), code);
    }
    // The Kit drops an effect that a private function names and does not have. It reads the
    // header of another language, whose effect stands behind the parentheses.
    for source in [
        "main = 42",
        "main = Nil\nunused!Write = Nil",
        "import aiv/console\npub command main() ! {Print} { console.println(\"yes\") }",
    ] {
        let out = single(&dir, &["--check"], source.as_bytes());
        assert!(out.status.success(), "{out:?}");
    }
    assert!(!dir.path().join("build").exists());
}

#[test]
fn stdin_limits_and_diagnostics_are_deterministic() {
    let dir = tempdir().unwrap();
    reject(&dir, &[255, b'!'], "IO03");
    let mut input = b"main = 1".to_vec();
    input.resize(64 * 1024, b' ');
    assert!(single(&dir, &["--check"], &input).status.success());
    input.push(b' ');
    reject(&dir, &input, "IO03");
    let d = reject(&dir, "main = x\nx = #(\"ñλ\", 1 + True)".as_bytes(), "T001");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 17);
    let human = single(&dir, &["--check"], b"main = 1 + True");
    assert!(!human.status.success());
    assert!(String::from_utf8_lossy(&human.stderr).contains("T001"));
    assert!(!single(&dir, &["--json"], b"").status.success());
}
