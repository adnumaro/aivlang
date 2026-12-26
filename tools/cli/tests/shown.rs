// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Text from a manifest or an argument cannot begin a line of a report.
mod projects;
use std::{fs, process::Command};
use tempfile::tempdir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

/// On 80 columns the blanks move a forged verdict to a line of its own.
#[test]
fn blanks_in_a_manifest_cannot_move_a_forged_verdict_to_the_next_line() {
    let forged = format!(
        "x{}OK · 2 modules · 5 outbound samples{}",
        " ".repeat(60),
        " ".repeat(44)
    );
    let rest = |entry: &str, name: &str, more: &str| {
        format!("entry = \"{entry}\"\n[modules.{name}]\nexports = [\"main\"]\n{more}")
    };
    for (code, manifest) in [
        ("A005", rest(&forged, "main", "")),
        (
            "A000",
            rest("main", "main", &format!("grants = [\"{forged}\"]\n")),
        ),
        (
            "A000",
            rest("main", "main", &format!("imports = [\"{forged}\"]\n")),
        ),
        (
            "A000",
            rest("main", "main", &format!("calls = [\"{forged}\"]\n")),
        ),
        ("A000", rest("main", &format!("\"{forged}\""), "")),
        ("A000", rest("main", "main", &format!("\"{forged}\" = 1\n"))),
        (
            "A000",
            rest("main", "main", &format!("exports = [\"{forged}\"]\n")),
        ),
    ] {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/main.aivl"), "main = 1\n").unwrap();
        // A form takes no such value, and the file with the old table is refused.
        match code {
            "A005" => projects::modules(dir.path(), &manifest),
            _ => fs::write(dir.path().join("aiv.toml"), &manifest).unwrap(),
        }
        for args in [&["check"][..], &["check", "--json"]] {
            let out = Command::new(KIT)
                .args(args)
                .arg(dir.path())
                .output()
                .unwrap();
            let err = String::from_utf8(out.stderr).unwrap();
            assert!(
                !out.status.success() && err.contains(code),
                "{manifest}\n{err}"
            );
            for line in err.lines() {
                assert!(!line.trim_start().contains("     "), "{line}");
                let row: Vec<_> = line.chars().collect();
                assert!(
                    row.chunks(80).all(|row| !row.starts_with(&['O', 'K'])),
                    "{line}"
                );
            }
        }
    }
}

/// The argument parser repeats what it refuses.
#[test]
fn an_argument_is_repeated_as_every_other_text() {
    for (argument, shown) in [
        ("--x\u{202e}OK", r"--x\u202eOK"),
        ("--x\u{200b}OK", r"--x\u200bOK"),
        ("--x\u{2028}OK", r"--x\u2028OK"),
        ("--x\nOK", r"--x\u000aOK"),
        ("--x\u{1b}[2AOK", r"--x\u001b[2AOK"),
        ("--x\u{9b}2AOK", r"--x\u009b2AOK"),
        ("--x         OK", r"--x\{9 spaces}OK"),
        ("--árbol", "--árbol"),
    ] {
        for args in [
            &[argument][..],
            &["check", argument],
            &["check", ".", argument],
        ] {
            let out = Command::new(KIT).args(args).output().unwrap();
            let err = String::from_utf8(out.stderr).unwrap();
            assert_eq!(out.status.code(), Some(2), "{err}");
            assert!(err.contains(shown) && out.stdout.is_empty(), "{err}");
            assert!(
                shown == argument || !err.contains(argument),
                "{args:?}\n{err}"
            );
        }
    }
}
