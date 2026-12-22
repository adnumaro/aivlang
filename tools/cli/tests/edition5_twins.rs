//! An Edition 5 project can do everything that its Edition 4 twin can. Each kind of
//! project answers every offline command alike, apart from the identities that hash
//! the source. No socket or database.
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::{TempDir, tempdir};

fn kit(dir: &Path, args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir)
        .args(args)
        .env_remove("AIV_DATABASE_URL")
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Digests cover the source text, so they differ between two spellings.
fn plain(text: &str) -> String {
    let hex = |c: char| c.is_ascii_hexdigit();
    let mut out = String::new();
    for word in text.split_inclusive(|c| !hex(c)) {
        let run = word.trim_end_matches(|c| !hex(c));
        out += if run.len() == 64 { "DIGEST" } else { run };
        out += &word[run.len()..];
    }
    out
}

#[track_caller]
fn alike(dir: &Path, commands: &[&[&str]]) {
    for args in commands {
        let run = |edition: &str| plain(&kit(&dir.join(edition), args, ""));
        assert_eq!(run("four"), run("five"), "{args:?}");
    }
}

fn starters(flag: &str) -> TempDir {
    let dir = tempdir().unwrap();
    for (name, edition) in [("four", "4"), ("five", "5")] {
        kit(dir.path(), &["new", name, flag, "--edition", edition], "");
    }
    dir
}

const SERVICE: &[&[&str]] = &[
    &["check", "--json"],
    &["prepare", "--plan"],
    &["inspect", "--json"],
    &["inspect", "--web"],
    &["inspect", "--crypto"],
    &["deploy", "--postgres", "twin", "--dry-run"],
];

#[test]
fn a_web_service_has_an_equal_twin() {
    alike(starters("--web").path(), SERVICE);
}

#[test]
fn a_record_service_has_an_equal_twin() {
    alike(starters("--records").path(), SERVICE);
}

#[test]
fn a_rendered_editor_has_an_equal_twin() {
    alike(starters("--ui").path(), SERVICE);
}

#[test]
fn a_transaction_with_dispatch_has_an_equal_twin() {
    let dir = tempdir().unwrap();
    let example = Path::new("../../examples/payments");
    let fixture = Path::new("tests/fixtures/edition5");
    for (name, sources) in [("four", &example.join("src")), ("five", &fixture.into())] {
        let root = dir.path().join(name);
        for folder in ["src", "samples"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let config = fs::read_to_string(example.join("aiv.toml")).unwrap();
        let edition = if name == "five" {
            "edition = 5"
        } else {
            "edition = 4"
        };
        let config = config.replacen("edition = 4", edition, 1);
        fs::write(root.join("aiv.toml"), config).unwrap();
        for (from, to) in [
            (example.join("src/domain.aivl"), "src/domain.aivl"),
            (example.join("samples/gateway.toml"), "samples/gateway.toml"),
            (sources.join("adapter.aivl"), "src/adapter.aivl"),
            (sources.join("payment.aivl"), "src/payment.aivl"),
        ] {
            fs::copy(from, root.join(to)).unwrap();
        }
    }
    alike(
        dir.path(),
        &[
            &["check", "--json"],
            &["prepare", "--plan"],
            &["inspect", "--json"],
            &["inspect", "--crypto"],
            &["deploy", "--postgres", "twin", "--dry-run"],
        ],
    );
}

#[test]
#[cfg(feature = "server")]
fn a_bundle_starts_alike() {
    for flag in ["--web", "--records"] {
        let dir = starters(flag);
        let start = |name: &str| {
            let root = dir.path().join(name);
            kit(&root, &["bundle", "--out", "dist"], "");
            let app = Command::new("escript")
                .arg(root.join("dist/app.escript"))
                .arg("--check")
                .output()
                .unwrap();
            assert!(app.status.success(), "{app:?}");
            plain(&String::from_utf8(app.stdout).unwrap())
        };
        assert_eq!(start("four"), start("five"), "{flag}");
    }
}

#[test]
fn a_single_program_has_an_equal_twin() {
    let dir = tempdir().unwrap();
    let four = "Shape = Dot | Line(Int)\nmain!Print = ~p(name(Line(size())))\nsize = 2\nname s = case s\n  Dot -> \"dot\"\n  Line(n) if n > 1 -> \"long\"\n  _ -> \"short\"\n";
    let five = four.replace("~p(name(Line(size())))", "size |> Line name print");
    for (edition, source) in [("4", four), ("5", &five)] {
        let args = ["single", "--edition", edition];
        assert_eq!(kit(dir.path(), &args, source), "long\n");
        let check = [&args[..], &["--check", "--json"]].concat();
        let report = kit(dir.path(), &check, source);
        assert!(
            report.contains(&format!("\"edition\":{edition}")),
            "{report}"
        );
    }
}
