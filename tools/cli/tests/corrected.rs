//! A program whose correction the Kit knows for certain is accepted. `check` and `run` say
//! nothing about it, and `build` leaves the corrected text in the files.
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const MANIFEST: &str = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\"]\ngrants = [\"Print\"]\n";

fn kit(root: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    command.current_dir(root).args(args).output().unwrap()
}

fn project(main: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), MANIFEST).unwrap();
    fs::write(dir.path().join("src/main.aivl"), main).unwrap();
    dir
}

fn main(dir: &TempDir) -> String {
    fs::read_to_string(dir.path().join("src/main.aivl")).unwrap()
}

/// What a command prints. It has to pass and to say nothing beside it.
fn prints(dir: &TempDir, args: &[&str]) -> String {
    let out = kit(dir.path(), args);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?} {out:?}"
    );
    String::from_utf8(out.stdout).unwrap()
}

fn refusal(dir: &TempDir, command: &str) -> String {
    let out = kit(dir.path(), &[command]);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

/// A program as its author wrote it, the program that `build` leaves and what it prints.
const ACCEPTED: &[(&str, &str, &str)] = &[
    // A value takes no parentheses, and an equation with effects takes them.
    (
        "main!Print = print(ready())\nready = \"yes\"\n",
        "main!Print = print(ready)\nready = \"yes\"\n",
        "yes\n",
    ),
    (
        "main!Print =\n  let _ = greet\n  greet\ngreet!Print = print(\"hi\")\n",
        "main!Print =\n  let _ = greet()\n  greet()\ngreet!Print = print(\"hi\")\n",
        "hi\nhi\n",
    ),
    // One stage is an ordinary call.
    (
        "main!Print = \"yes\" |> print\n",
        "main!Print = print(\"yes\")\n",
        "yes\n",
    ),
];

#[test]
fn a_known_correction_is_accepted_and_left_by_build() {
    for (wrong, right, output) in ACCEPTED {
        let (dir, plain) = (project(wrong), project(right));
        assert_eq!(
            prints(&dir, &["check"]),
            prints(&plain, &["check"]),
            "{wrong}"
        );
        assert_eq!(prints(&dir, &["run"]), *output, "{wrong}");
        assert_eq!(main(&dir), *wrong, "only build writes");

        let changed = wrong
            .lines()
            .zip(right.lines())
            .filter(|(a, b)| a != b)
            .count();
        let lines = if changed == 1 { "line" } else { "lines" };
        let built = prints(&dir, &["build"]);
        let first = format!("Corrected src/main.aivl · {changed} {lines}\nBuilt · ");
        assert!(built.starts_with(&first), "{wrong}\n{built}");
        assert_eq!(main(&dir), *right);
        assert!(prints(&dir, &["build"]).starts_with("Built · "), "{right}");
        assert_eq!(main(&dir), *right);
    }
}

#[test]
fn a_refusal_that_stays_has_its_place_in_the_file() {
    // Both corrections change the length of their rows, one of them in the refused row.
    let source = "Item(title String, size Int)\nmain!Print = shown |> print\nshown = title(Item(title: \"a\", size: 1))\ntitle item Item = ready() <> item.titel\nready = \"yes\"\n";
    let dir = project(source);
    let said = refusal(&dir, "check");
    assert!(said.starts_with("T001 · "), "{said}");
    assert!(said.contains("src/main.aivl:4:35\n"), "{said}");
    assert!(
        said.contains("| title item Item = ready() <> item.titel\n"),
        "{said}"
    );
    for silent in ["One stage", "without effects", "Also replace"] {
        assert!(!said.contains(silent), "{said}");
    }
    // A failed build leaves the file alone.
    assert_eq!(refusal(&dir, "build"), said);
    assert_eq!(main(&dir), source);

    // The repair of the name is an edit of the file as it is, and of nothing else.
    let report = kit(dir.path(), &["repair"]);
    let report: Value = serde_json::from_slice(&report.stdout).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{report}");
    let at = source.find("titel").unwrap();
    let edit = json!([{"file":"src/main.aivl", "start":at, "from":"titel", "to":"title"}]);
    assert_eq!(found[0]["actions"][0]["edits"], edit, "{report}");
}
