// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Standalone frontend tests run without an installed BEAM or C++ toolchain.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn kit(root: &Path, op: &str, project: &str, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aivc"))
        .args([op, project])
        .args(options)
        .arg(root)
        .output()
        .unwrap()
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::create_dir(p.join("src")).unwrap();
    fs::create_dir_all(p.join("contracts/transitions")).unwrap();
    fs::create_dir(p.join("contracts/modules")).unwrap();
    for file in [
        "aiv.toml",
        "contracts/modules/inventory.aivf",
        "contracts/modules/main.aivf",
        "contracts/transitions/inventory.aivf",
        "contracts/transitions/inventory.aivl",
    ] {
        let from = Path::new("../../examples/transfer").join(file);
        fs::copy(from, p.join(file)).unwrap();
    }
    dir
}

fn fail(result: Output, code: &str) {
    assert!(
        result.stdout.is_empty() && !result.status.success(),
        "{result:?}"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stderr).unwrap()["code"],
        code
    );
}

#[test]
fn separate_compilation_checks_the_selected_contract_without_loading_an_application() {
    let dir = fixture();
    let p = dir.path();
    let lesson = kit(p, "teach", "inventory.step", &[]);
    assert!(
        lesson.status.success()
            && String::from_utf8_lossy(&lesson.stdout).contains("signed 64-bit")
    );
    fail(kit(p, "cpp", "inventory.step", &[]), "IO01");
    fail(kit(p, "cpp", "main.main", &[]), "R010");
    fs::write(
        p.join("src/inventory.aivl"),
        include_str!("../../../examples/transfer/src/inventory.aivl"),
    )
    .unwrap();
    let checked = kit(p, "check", "inventory.step", &[]);
    assert!(checked.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&checked.stdout).unwrap()["target"],
        "checked-i64"
    );
    for options in [vec![], vec!["--compact"]] {
        let out = kit(p, "cpp", "inventory.step", &options);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("aiv_step("));
    }
    assert!(!p.join("build").exists());
}

/// This program reads the same form as the Kit, and refuses what is none.
#[test]
fn a_damaged_or_open_form_stops_every_command() {
    let dir = fixture();
    let p = dir.path();
    let form = p.join("contracts/transitions/inventory.aivf");
    let filled = fs::read(&form).unwrap();
    fs::write(&form, String::from_utf8_lossy(&filled).as_bytes()).unwrap();
    for command in ["teach", "check", "cpp"] {
        fail(kit(p, command, "inventory.step", &[]), "U000");
    }
    fs::write(&form, &filled).unwrap();
    fs::remove_file(p.join("contracts/transitions/inventory.aivl")).unwrap();
    fail(kit(p, "teach", "inventory.step", &[]), "U001");
    let table = "\n[transitions.\"inventory.step\"]\nbalances = [\"free\"]\ninputs = [\"qty\"]\n";
    let own = fs::read_to_string(p.join("aiv.toml")).unwrap();
    fs::write(p.join("aiv.toml"), own + table).unwrap();
    fail(kit(p, "teach", "inventory.step", &[]), "A000");
}

#[test]
fn invalid_sources_never_emit_a_partial_header() {
    let dir = fixture();
    let p = dir.path();
    for (body, code) in [
        (
            "move qty by action invalid 10 short 12\n1: free -> free",
            "R006",
        ),
        (
            "move qty by action invalid 10 short 12\n1: free -> held\nset revision = revision + 9223372036854775808",
            "N001",
        ),
        (
            "move qty by action invalid 10 short 12\n1: free -> held\nset held = 0",
            "R008",
        ),
    ] {
        fs::write(p.join("src/inventory.aivl"), body).unwrap();
        fail(kit(p, "cpp", "inventory.step", &[]), code);
        fail(kit(p, "cpp", "inventory.step", &["--compact"]), code);
    }
}

#[cfg(unix)]
#[test]
fn standalone_sources_cannot_be_redirected_through_symlinks() {
    use std::os::unix::fs::symlink;
    let dir = fixture();
    let p = dir.path();
    fs::write(
        p.join("other"),
        "move qty by action invalid 1 short 2\n1: free -> held",
    )
    .unwrap();
    symlink(p.join("other"), p.join("src/inventory.aivl")).unwrap();
    fail(kit(p, "cpp", "inventory.step", &[]), "IO01");
    fs::remove_dir_all(p.join("src")).unwrap();
    symlink(p, p.join("src")).unwrap();
    fail(kit(p, "cpp", "inventory.step", &[]), "A004");
}

/// The argument parser repeats what it refuses.
#[test]
fn an_argument_is_repeated_as_every_other_text() {
    let out = Command::new(env!("CARGO_BIN_EXE_aivc"))
        .args(["check", "--x\u{202e}\nOK"])
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains(r"--x\u202e\u000aOK"), "{err}");
}

#[test]
fn a_reader_that_has_gone_is_no_panic() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = Command::new(env!("CARGO_BIN_EXE_aivc"))
        .args(["teach", "inventory.step"])
        .arg(fixture().path())
        .stdout(writer)
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(141), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
