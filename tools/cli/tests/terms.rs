//! Private terms stay on the machine. Each place gets an invented term once
//! and must be refused there, without the term in the refusal.
#![cfg(feature = "server")]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
/// In two pieces, because the book holds this file too.
const TERM: &str = concat!("zor", "blat");
const NONE: &str = "set AIV_PRIVATE_TERMS=none.";

/// A list whose second line holds the term.
fn list(term: &str) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let file = dir.path().join("list.txt");
    fs::write(&file, format!("# invented\n{term}\n")).unwrap();
    (dir, file)
}

fn command(program: &str, terms: Option<&Path>) -> Command {
    let mut command = Command::new(program);
    command.env_remove("AIV_PRIVATE_TERMS").env("ERL_FLAGS", "+S 1:1 +A 1");
    if let Some(terms) = terms {
        command.env("AIV_PRIVATE_TERMS", terms);
    }
    command
}

fn kit(terms: Option<&Path>, root: &Path, args: &[&str]) -> Output {
    command(KIT, terms).args(args).current_dir(root).output().unwrap()
}

#[track_caller]
fn accepted(out: &Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// Refused with each of `parts`, and without the term.
#[track_caller]
fn refused(out: &Output, parts: &[&str]) {
    let text = String::from_utf8_lossy(&[&out.stdout[..], &out.stderr].concat()).into_owned();
    assert!(!out.status.success(), "{text}");
    for part in parts {
        assert!(text.contains(part), "no {part:?} in {text}");
    }
    assert!(!text.to_ascii_lowercase().contains(TERM), "{text}");
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            if entry.file_name() != "build" {
                copy(&entry.path(), &dest);
            }
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn example(name: &str) -> TempDir {
    let dir = tempdir().unwrap();
    copy(&Path::new("../../examples").join(name), dir.path());
    dir
}

fn append(file: &Path, text: &str) -> String {
    let before = fs::read_to_string(file).unwrap();
    fs::write(file, format!("{before}{text}\n")).unwrap();
    format!(":{} · line 2 of the list", before.lines().count() + 1)
}

#[test]
fn each_place_of_a_project_is_searched() {
    let upper = TERM.to_ascii_uppercase();
    // The case of the list does not count either.
    let (_keep, terms) = list(&upper.replacen('O', "o", 1));
    // The example, the planted file, its text, and the place that the refusal names.
    // A name is planted as a new file. A text is appended to the file.
    for (name, file, text, place) in [
        ("hello", format!("src/{TERM}.aivl"), None, "src/[hidden] · part 2 of the path itself · line 2 of the list"),
        ("hello", format!("src/my{upper}s/a.aivl"), None, "src/[hidden] · part 2 of the path itself · line 2 of the list"),
        ("hello", "src/main.aivl".into(), Some(format!("// {TERM}")), "src/main.aivl"),
        ("hello", "src/main.aivl".into(), Some(format!("// {upper}")), "src/main.aivl"),
        ("hello", "src/main.aivl".into(), Some(format!("// un{TERM}ed")), "src/main.aivl"),
        ("hello", "aiv.toml".into(), Some(format!("# {TERM}")), "aiv.toml"),
        ("entities", "infra/entities.aivl".into(), Some(format!("entity {upper}\n  id Id")), "infra/entities.aivl"),
        ("outbound", "samples/shop.toml".into(), Some(format!("# {TERM}")), "samples/shop.toml"),
    ] {
        let dir = example(name);
        let root = dir.path();
        accepted(&kit(Some(&terms), root, &["check"]));
        let file = root.join(file);
        let place = match text {
            Some(text) => format!("{place}{}", append(&file, &text)),
            None => {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(&file, "").unwrap();
                place.into()
            }
        };
        for args in [&["check"][..], &["check", "--json"], &["build"], &["bundle", "--out", "out"],
            &["deploy", "--postgres", "app", "--dry-run"], &["evidence"]] {
            refused(&kit(Some(&terms), root, args), &["P428", &place]);
        }
        assert!(!root.join("build").exists() && !root.join("out").exists());
    }
    // The contracts beside the manifest are optional, so no example holds both.
    for name in ["product.toml", "decision.json"] {
        let dir = example("hello");
        fs::write(dir.path().join(name), TERM).unwrap();
        refused(&kit(Some(&terms), dir.path(), &["check"]), &["P428", name, ":1 · line 2"]);
    }
}

#[test]
fn a_string_literal_cannot_reach_an_artifact() {
    let (_keep, terms) = list(TERM);
    let dir = example("hello");
    let root = dir.path();
    let source = fs::read_to_string(root.join("src/main.aivl")).unwrap();
    accepted(&kit(Some(&terms), root, &["build"]));
    let built = fs::read(root.join("build/main.escript")).unwrap();

    fs::write(root.join("src/main.aivl"), source.replace("\"Aiv\"", &format!("\"{TERM}\""))).unwrap();
    refused(&kit(Some(&terms), root, &["build"]), &["P428", "src/main.aivl:4 · line 2 of the list"]);
    assert_eq!(fs::read(root.join("build/main.escript")).unwrap(), built);
    // The same tree without a list builds, so the literal does reach the program.
    accepted(&kit(None, root, &["build"]));
    let run = Command::new("escript").arg("build/main.escript").current_dir(root).output().unwrap();
    assert_eq!(accepted(&run), format!("Hello, {TERM}!\n"));
}

/// The compiler joins names that the sources keep apart, so its output is searched too.
#[test]
fn a_term_that_only_the_output_holds_is_refused() {
    let (_keep, terms) = list("one_two");
    let dir = example("hello");
    let root = dir.path();
    fs::create_dir(root.join("src/one")).unwrap();
    fs::rename(root.join("src/main.aivl"), root.join("src/one/two.aivl")).unwrap();
    let manifest = fs::read_to_string(root.join("aiv.toml")).unwrap();
    fs::write(root.join("aiv.toml"), manifest.replace("\"main\"\n", "\"one/two\"\n").replace("[modules.main]", "[modules.\"one/two\"]")).unwrap();
    accepted(&kit(Some(&terms), root, &["check"]));
    refused(&kit(Some(&terms), root, &["build"]), &["P428", "build/[hidden] · part 2 of the path itself"]);
    assert_eq!(fs::read_dir(root.join("build")).unwrap().count(), 0);

    // A generated file, in the program and in a bundle.
    let (_keep, terms) = list("one@two");
    refused(&kit(Some(&terms), root, &["build"]), &["P428", "build/[hidden]"]);
    let (_keep, terms) = list("-module(aiv_entry)");
    for (name, args) in [("hello", &["build"][..]), ("tasks", &["bundle", "--out", "out"])] {
        let dir = example(name);
        refused(&kit(Some(&terms), dir.path(), args), &["P428", "build/aiv_entry.erl:"]);
        assert!(!dir.path().join("out").exists());
    }
    // Generated infrastructure.
    let (_keep, terms) = list("\"generator\"");
    let dir = example("entities");
    refused(&kit(Some(&terms), dir.path(), &["build"]), &["P428", "build/manifest.json"]);
    assert!(!dir.path().join("build/aiv_infra").exists());
}

#[test]
fn what_leaves_the_machine_needs_a_declaration() {
    let dir = example("tasks");
    let root = dir.path();
    let leaving = [&["bundle", "--out", "out"][..], &["deploy", "--postgres", "app", "--dry-run"],
        &["evidence"], &["check-private", "."]];
    for terms in [None, Some(Path::new(""))] {
        for args in leaving {
            refused(&kit(terms, root, args), &["P429", NONE]);
        }
        let out = kit(terms, root, &["check"]);
        assert!(accepted(&out).starts_with("OK") && out.stderr.is_empty());
    }
    assert!(!root.join("out").exists());
    let (_keep, terms) = list(TERM);
    for terms in [Path::new("none"), &terms] {
        for args in leaving {
            accepted(&kit(Some(terms), root, args));
        }
        fs::remove_dir_all(root.join("out")).unwrap();
    }
    // A retained record is only read, and nothing leaves.
    let out = kit(None, root, &["evidence", "--verify", "aiv.toml", "--sha256", "0"]);
    refused(&out, &["V002"]);
}

#[test]
fn a_list_that_protects_nothing_is_an_error() {
    let dir = example("hello");
    let root = dir.path();
    let (keep, terms) = list(TERM);
    for (bytes, part) in [
        (&b"# short\nabc\n"[..], "Line 2 of the list of private terms has fewer than 4 characters"),
        (b"# nothing\n\n", "holds no term"),
        (b"\xff\xfe\n", "not UTF-8"),
    ] {
        fs::write(&terms, bytes).unwrap();
        for args in [&["check"][..], &["check-private", "."]] {
            let out = kit(Some(&terms), root, args);
            refused(&out, &["P429", part]);
            assert!(!String::from_utf8_lossy(&out.stderr).contains("abc"));
        }
    }
    let missing = keep.path().join(TERM);
    refused(&kit(Some(&missing), root, &["check"]), &["P429", "cannot read the file"]);
    // An editor's mark, blanks and CRLF belong to no term.
    fs::write(&terms, format!("\u{feff}  {TERM}  \r\n")).unwrap();
    append(&root.join("aiv.toml"), &format!("# {TERM}"));
    refused(&kit(Some(&terms), root, &["check"]), &["P428", "line 1 of the list"]);

    // Inside the project, and elsewhere in the repository that holds it.
    let repository = tempdir().unwrap();
    let project = repository.path().join("app");
    copy(Path::new("../../examples/hello"), &project);
    let near = repository.path().join("list.txt");
    fs::write(&near, TERM).unwrap();
    accepted(&kit(Some(&near), &project, &["check"]));
    fs::create_dir(repository.path().join(".git")).unwrap();
    let inside = project.join("list.txt");
    fs::copy(&near, &inside).unwrap();
    for list in [&near, &inside] {
        for args in [&["check"][..], &["check-private", "aiv.toml"]] {
            refused(&kit(Some(list), &project, args), &["P429", "lies inside"]);
        }
    }
    fs::remove_dir(repository.path().join(".git")).unwrap();
    refused(&kit(Some(&inside), &project, &["check"]), &["P429", "lies inside"]);
}

#[test]
fn check_private_searches_any_file_and_directory() {
    let (_keep, terms) = list(TERM);
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("a/b")).unwrap();
    fs::write(root.join("a/b/c.bin"), b"\xff\x00one\ntwo").unwrap();
    let search = |args: &[&str]| kit(Some(&terms), root, &[&["check-private"], args].concat());
    assert_eq!(accepted(&search(&["."])), "OK · 1 file without private terms\n");
    fs::write(root.join("a/b/c.bin"), format!("\n\n{TERM}{TERM}\n{TERM}").as_bytes()).unwrap();
    let out = search(&["a/b/c.bin", "."]);
    refused(&out, &["in 4 places", "a/b/c.bin:3 · ", "a/b/c.bin:4 · "]);
    // Bytes that are no text hide nothing beside them.
    fs::write(root.join("a/b/c.bin"), [b"\xff\n\xc3", TERM.as_bytes(), b"\xe2\x82"].concat()).unwrap();
    refused(&search(&["a"]), &["a/b/c.bin:2 · "]);
    // The text of a private file, and each name once.
    fs::write(root.join("a/b/c.bin"), "").unwrap();
    fs::create_dir(root.join(TERM)).unwrap();
    fs::write(root.join(TERM).join("x"), TERM).unwrap();
    refused(&search(&["."]), &["in 2 places", "\n  [hidden] · part 1 ", "[hidden]/x:1 · "]);
    fs::write(root.join("a/b/c.bin"), format!("{TERM}\n").repeat(30)).unwrap();
    refused(&search(&["a"]), &["in 30 places", "and 10 more"]);
    refused(&search(&["absent"]), &["P429", "Could not search absent"]);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("b", root.join("a/link")).unwrap();
        fs::write(root.join("a/b/c.bin"), "").unwrap();
        refused(&search(&["a"]), &["P429", "a/link", "symbolic link"]);
    }
}

/// Each sentence about a limit in the book was tried here.
#[test]
fn an_encoded_term_is_not_found() {
    let (_keep, terms) = list(TERM);
    let dir = tempdir().unwrap();
    let (first, rest) = TERM.split_at(3);
    let wide: Vec<u8> = TERM.encode_utf16().flat_map(u16::to_le_bytes).collect();
    for (what, bytes) in [
        ("base64", b"em9yYmxhdA==".to_vec()),
        ("percent escapes", format!("%7A{}", &TERM[1..]).into()),
        ("HTML entities", format!("&#122;{}", &TERM[1..]).into()),
        ("a line break", format!("{first}\n{rest}").into()),
        ("markup", format!("{first}<wbr>{rest}").into()),
        ("a Cyrillic letter", TERM.replace('o', "\u{43e}").into()),
        ("UTF-16", wide),
        ("a source escape", format!("\\u{{7a}}{}", &TERM[1..]).into()),
    ] {
        fs::write(dir.path().join("text"), bytes).unwrap();
        let out = kit(Some(&terms), dir.path(), &["check-private", "."]);
        assert!(out.status.success(), "{what} is found now. Correct the limits in terms.md.");
    }
    let (_keep, terms) = list("caf\u{e9}s");
    for text in ["CAF\u{c9}S", "cafe\u{301}s"] {
        fs::write(dir.path().join("text"), text).unwrap();
        accepted(&kit(Some(&terms), dir.path(), &["check-private", "."]));
    }
}

/// A copy of this checkout with the Kit under test, in a repository of its own.
fn checkout() -> TempDir {
    let source = Path::new("../..");
    let files = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(source)
        .output()
        .unwrap();
    let dir = tempdir().unwrap();
    for name in accepted(&files).split('\0') {
        // A deleted file stays in the index until the next commit.
        if source.join(name).is_file() {
            let dest = dir.path().join(name);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(source.join(name), dest).unwrap();
        }
    }
    fs::create_dir(dir.path().join("bin")).unwrap();
    fs::copy(KIT, dir.path().join("bin/aivk")).unwrap();
    accepted(&Command::new("git").args(["init", "-q"]).current_dir(dir.path()).output().unwrap());
    dir
}

/// Needs what `just docs-check` needs: Node, Git and current tour evidence.
#[test]
fn the_book_and_the_site_ask_the_kit() {
    let dir = checkout();
    let root = dir.path();
    let (_keep, terms) = list(TERM);
    let node = |terms: Option<&Path>, args: &[&str]| command("node", terms).args(args).current_dir(root).output().unwrap();
    let docs = ["docs/research/portal/pack.mjs"];
    let site = ["pages/build.mjs"];
    let book = root.join("docs/research/Aiv.html");
    let index = root.join("pages/build/aivlang/index.html");

    // Neither generator writes before the operator has declared the terms.
    refused(&node(None, &docs), &["P429", NONE]);
    assert!(!book.exists());
    accepted(&node(Some(&terms), &docs));
    let written = fs::read(&book).unwrap();
    accepted(&node(Some(Path::new("none")), &docs));
    assert_eq!(fs::read(&book).unwrap(), written);
    refused(&node(None, &site), &["P429", NONE]);
    assert!(!index.exists());
    accepted(&node(Some(&terms), &site));
    accepted(&node(Some(&terms), &["pages/build.mjs", "--check"]));
    refused(&node(None, &["pages/build.mjs", "--check"]), &["P429", NONE]);
    // It only compares digests, so it needs no declaration.
    accepted(&node(None, &["docs/research/portal/pack.mjs", "--check"]));

    // The recorded failure: the name of a file in the source inventory.
    let named = root.join(format!("docs/research/precursor/{TERM}.gleam"));
    fs::write(&named, "").unwrap();
    refused(&node(Some(&terms), &docs), &["P428", "docs/research/precursor/[hidden] · part 4 of the path itself"]);
    fs::remove_file(named).unwrap();
    // A chapter.
    let chapter = root.join("docs/research/access.md");
    let before = fs::read_to_string(&chapter).unwrap();
    let place = append(&chapter, &format!("\nAbout {}.", TERM.to_ascii_uppercase()));
    assert!(place.starts_with(':'));
    let line = before.lines().count() + 2;
    refused(&node(Some(&terms), &docs), &["P428", &format!("docs/research/access.md:{line} · ")]);
    fs::write(&chapter, before).unwrap();
    assert_eq!(fs::read(&book).unwrap(), written);
    // A page of the site.
    let studies = root.join("pages/current.json");
    let before = fs::read_to_string(&studies).unwrap();
    let home = fs::read(&index).unwrap();
    fs::write(&studies, before.replacen("\"title\": \"", &format!("\"title\": \"{TERM} "), 1)).unwrap();
    refused(&node(Some(&terms), &site), &["P428", "pages/current.json:"]);
    fs::write(&studies, before).unwrap();
    assert_eq!(fs::read(&index).unwrap(), home);

    // Text that a generator puts together exists in no source.
    let (_keep, anchor) = list(&["source", "tests", "terms", "rs"].join("-"));
    refused(&node(Some(&anchor), &docs), &["P428", "Aiv.html:"]);
    refused(&node(Some(&anchor), &site), &["P428", "Aiv.html:"]);

    // Without the Kit nobody searched.
    fs::remove_file(root.join("bin/aivk")).unwrap();
    for args in [&docs[..], &site] {
        refused(&node(Some(Path::new("none")), args), &["just build"]);
    }
}
