//! Private terms stay on the machine. Each place gets an invented term once
//! and must be refused there, without the term in the refusal.
#![cfg(feature = "server")]
mod projects;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
/// In two pieces, because the book holds this file too.
const TERM: &str = concat!("zor", "blat");
const NONE: &str = "Stop and ask the operator for the list.";

/// How many files a build left. The Kit keeps its record of the last check there too.
fn left(root: &Path) -> usize {
    let Ok(files) = fs::read_dir(root.join("build")) else {
        return 0;
    };
    let names = files.map(|file| file.unwrap().file_name());
    names.filter(|name| name != ".checked").count()
}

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
        ("gateway", "contracts/outbound/gateway.aivl".into(), Some(format!("Spare({TERM} Int)")), "contracts/outbound/gateway.aivl"),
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
        for args in [&["check"][..], &["check", "--json"], &["build"], &["generate"], &["bundle", "--out", "out"],
            &["deploy", "--postgres", "app", "--dry-run"], &["evidence"]] {
            refused(&kit(Some(&terms), root, args), &["P428", &place]);
        }
        assert!(left(root) == 0 && !root.join("out").exists());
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
    refused(&kit(Some(&terms), root, &["build"]), &["P428", "src/main.aivl:1 · line 2 of the list"]);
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
    fs::write(root.join("aiv.toml"), "entry = \"one/two\"\n").unwrap();
    fs::remove_file(root.join("contracts/modules/main.aivf")).unwrap();
    let values = ["exports=main", "imports=aiv/console", "grants=Print"];
    projects::fill(root, "modules/one/two", &values);
    accepted(&kit(Some(&terms), root, &["check"]));
    refused(&kit(Some(&terms), root, &["build"]), &["P428", "build/[hidden] · part 2 of the path itself"]);
    assert_eq!(left(root), 0);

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
    refused(&kit(Some(&terms), dir.path(), &["build"]), &["P428", "build/aiv_infra/manifest.json"]);
    // The name of the directory and of the file make one path.
    let (_keep, terms) = list("infra/manifest");
    refused(&kit(Some(&terms), dir.path(), &["build"]), &["P428", "build/[hidden]/[hidden] · part 2"]);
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
        (b"first\rsecond\r", "Line 1 of the list of private terms holds a carriage return"),
        (b"# first\rsecond", "Line 1 of the list of private terms holds a carriage return"),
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
    #[cfg(unix)]
    refused(&kit(Some(Path::new("/dev/null")), root, &["check"]), &["P429", "not name a regular file"]);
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
        fs::remove_file(root.join("a/link")).unwrap();
        // The refusals that searched nothing hide a name too.
        std::os::unix::fs::symlink("b", root.join(format!("a/{TERM}"))).unwrap();
        refused(&search(&["a"]), &["P429", "Could not search a/[hidden] · Only"]);
        fs::remove_file(root.join(format!("a/{TERM}"))).unwrap();
        refused(&search(&[&format!("a/{TERM}/x")]), &["P429", "Could not search a/[hidden]/x · "]);

        // What cannot be read is not empty.
        use std::os::unix::fs::PermissionsExt;
        for name in ["a/b/c.bin", "a/b"] {
            let path = root.join(name);
            let before = fs::metadata(&path).unwrap().permissions();
            fs::set_permissions(&path, fs::Permissions::from_mode(0)).unwrap();
            let readable = fs::read(&path).is_ok() || fs::read_dir(&path).is_ok();
            let out = search(&["a"]);
            fs::set_permissions(&path, before).unwrap();
            // Root reads everything.
            if !readable {
                refused(&out, &["P429", &format!("Could not search {name} · permission denied")]);
            }
        }
    }
    let (_keep, terms) = list("one/two");
    fs::create_dir_all(root.join("d/zone/twofold")).unwrap();
    fs::write(root.join("d/zone/twofold/x"), "").unwrap();
    let out = kit(Some(&terms), root, &["check-private", "d"]);
    refused(&out, &["P428", "in 1 place", "d/[hidden]/[hidden] · part 2"]);
    assert!(!String::from_utf8_lossy(&out.stderr).contains("zone"));
    // A file in place of a project is no project without files.
    refused(&kit(Some(&terms), root, &["check", "a/b/c.bin"]), &["P429", "Could not search aiv.toml"]);
}

/// A page escapes these characters, and some generators leave the quotes.
#[test]
fn a_term_is_found_in_its_escaped_form() {
    let (_keep, terms) = list("Zor & \"Blat\" <it's>");
    let dir = tempdir().unwrap();
    for text in ["Zor & \"Blat\" <it's>", "zor &amp; &quot;blat&quot; &lt;it&#39;s&gt;", "\nZOR &amp; \"Blat\" &lt;it's&gt;",
        // Both forms on one line are one place.
        "Zor & \"Blat\" <it's> zor &amp; \"blat\" &lt;it's&gt;"] {
        fs::write(dir.path().join("page"), text).unwrap();
        let out = kit(Some(&terms), dir.path(), &["check-private", "."]);
        refused(&out, &["P428", "in 1 place", "page:"]);
    }
    fs::write(dir.path().join("page"), "zor &amp;amp; blat").unwrap();
    accepted(&kit(Some(&terms), dir.path(), &["check-private", "."]));
}

/// The list may be in no checkout of the repository, whichever one is searched.
#[test]
fn a_list_in_any_checkout_of_the_repository_is_refused() {
    let dir = tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let git = |cwd: &Path, args: &[&str]| {
        accepted(&Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@example.org"])
            .args(args).current_dir(cwd).output().unwrap());
    };
    for name in ["main", "main/nested", "other"] {
        fs::create_dir(at(name)).unwrap();
        fs::write(at(name).join("file"), "").unwrap();
        git(&at(name), &["init", "-q"]);
        git(&at(name), &["add", "file"]);
        git(&at(name), &["commit", "-qm", "one"]);
    }
    for name in ["linked", "main/inner"] {
        git(&at("main"), &["worktree", "add", "-q", "--detach", at(name).to_str().unwrap()]);
    }
    let checkouts = ["main", "linked", "main/inner"];
    for place in ["main", "main/.git", "linked", "main/inner"] {
        let terms = at(place).join("list.txt");
        fs::write(&terms, TERM).unwrap();
        for tree in checkouts {
            refused(&kit(Some(&terms), &at(tree), &["check-private", "file"]), &["P429", "a checkout of its repository"]);
        }
        fs::remove_file(terms).unwrap();
    }
    // A repository inside another one is protected by both.
    fs::write(at("main/list.txt"), TERM).unwrap();
    refused(&kit(Some(&at("main/list.txt")), &at("main/nested"), &["check-private", "file"]), &["P429"]);
    // A repository without a checkout of its own.
    git(&at("main"), &["clone", "-q", "--bare", ".", at("bare").to_str().unwrap()]);
    git(&at("bare"), &["worktree", "add", "-q", "--detach", at("only").to_str().unwrap()]);
    fs::write(at("bare/list.txt"), TERM).unwrap();
    refused(&kit(Some(&at("bare/list.txt")), &at("only"), &["check-private", "file"]), &["P429"]);
    // Another repository is another place. A worktree that is gone is none.
    fs::write(at("other/list.txt"), TERM).unwrap();
    fs::remove_dir_all(at("linked")).unwrap();
    accepted(&kit(Some(&at("other/list.txt")), &at("main"), &["check-private", "file"]));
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
    // A term of two words, and what a person reads as the same two words.
    let (_keep, terms) = list("Zor Blat");
    for (what, text) in [
        ("two halves that a program joins", "\"zor \" <> \"blat\""),
        ("a soft hyphen", "zo\u{ad}r blat"),
        ("a zero-width space", "zo\u{200b}r blat"),
        ("a no-break space", "zor\u{a0}blat"),
        ("two spaces", "zor  blat"),
        ("a hyphen", "zor-blat"),
    ] {
        fs::write(dir.path().join("text"), text).unwrap();
        let out = kit(Some(&terms), dir.path(), &["check-private", "."]);
        assert!(out.status.success(), "{what} is found now. Correct the limits in terms.md.");
    }
    // Each line of the list is one term, with all that stands on it.
    for line in [format!("{TERM} # a client"), format!("{TERM}, other")] {
        let (_keep, terms) = list(&line);
        fs::write(dir.path().join("text"), TERM).unwrap();
        accepted(&kit(Some(&terms), dir.path(), &["check-private", "."]));
    }
    // The directory of a project is not part of it.
    let (_keep, terms) = list(TERM);
    let root = dir.path().join(TERM);
    copy(Path::new("../../examples/hello"), &root);
    accepted(&kit(Some(&terms), &root, &["check"]));
    let (_keep, terms) = list("caf\u{e9}s");
    for text in ["CAF\u{c9}S", "cafe\u{301}s"] {
        fs::write(dir.path().join("text"), text).unwrap();
        accepted(&kit(Some(&terms), dir.path(), &["check-private", "."]));
    }
}

const DOCS: [&str; 1] = ["docs/research/portal/pack.mjs"];
const SITE: [&str; 1] = ["pages/build.mjs"];
const SITE_CHECK: [&str; 2] = [SITE[0], "--check"];

/// A copy of the selected files (all by default) with the Kit under test.
fn checkout(paths: &[&str]) -> TempDir {
    let source = Path::new("../..");
    let files = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--"])
        .args(paths)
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

/// A declaration or source refusal must precede rendering. Include only the
/// generators, their startup inputs and the files whose contents we change.
#[test]
fn the_book_and_site_refuse_before_writing() {
    let dir = checkout(&[
        "Cargo.toml",
        "CHANGELOG.md",
        "docs/research/current.md",
        "docs/research/access.md",
        "docs/research/portal/*.mjs",
        "docs/research/tour/*.mjs",
        "docs/guide/pages/introduction.md",
        "pages/*.mjs",
        "pages/aiv-integrated.svg",
        "pages/site.css",
    ]);
    let root = dir.path();
    let (_keep, terms) = list(TERM);
    let node = |terms: Option<&Path>, args: &[&str]| command("node", terms).args(args).current_dir(root).output().unwrap();
    let book = root.join("docs/research/Aiv.html");
    let index = root.join("pages/build/aivlang/index.html");

    refused(&node(None, &DOCS), &["P429", NONE]);
    assert!(!book.exists());
    for args in [&SITE[..], &SITE_CHECK] {
        refused(&node(Some(Path::new("none")), args), &["cannot be none"]);
    }
    refused(&node(None, &SITE), &["P429", NONE]);
    assert!(!index.exists());

    let previous = b"previous edition";
    fs::create_dir_all(index.parent().unwrap()).unwrap();
    fs::write(&book, previous).unwrap();
    fs::write(&index, previous).unwrap();
    refused(&node(None, &SITE_CHECK), &["P429", NONE]);
    // The recorded failure: the name of a file in the source inventory.
    let named = root.join(format!("docs/research/precursor/{TERM}.gleam"));
    fs::create_dir_all(named.parent().unwrap()).unwrap();
    fs::write(&named, "").unwrap();
    refused(&node(Some(&terms), &DOCS), &["P428", "docs/research/precursor/[hidden] · part 4 of the path itself"]);
    // Another guard reads the text of the sources and names the file. It comes later.
    fs::write(&named, ["pass", "word = 'not-a-real-one'"].concat()).unwrap();
    refused(&node(Some(&terms), &DOCS), &["P428", "[hidden]"]);
    fs::remove_file(named).unwrap();
    // A chapter.
    let chapter = root.join("docs/research/access.md");
    let before = fs::read_to_string(&chapter).unwrap();
    append(&chapter, &format!("\nAbout {}.", TERM.to_ascii_uppercase()));
    let line = before.lines().count() + 2;
    refused(&node(Some(&terms), &DOCS), &["P428", &format!("docs/research/access.md:{line} · ")]);
    fs::write(&chapter, before).unwrap();
    assert_eq!(fs::read(&book).unwrap(), previous);
    // A stylesheet of the site.
    let style = root.join("pages/site.css");
    let before = fs::read_to_string(&style).unwrap();
    append(&style, &format!("\n/* {TERM} */"));
    refused(&node(Some(&terms), &SITE), &["P428", "pages/site.css:"]);
    fs::write(&style, before).unwrap();
    assert_eq!(fs::read(&index).unwrap(), previous);
    // A page of the documentation, which the site includes.
    let guide = root.join("docs/guide/pages/introduction.md");
    let before = fs::read_to_string(&guide).unwrap();
    append(&guide, &format!("\nAbout {TERM}."));
    refused(&node(Some(&terms), &SITE), &["P428", "docs/guide/pages/introduction.md:"]);
    fs::write(&guide, before).unwrap();

    // Without the Kit nobody searched.
    fs::remove_file(root.join("bin/aivk")).unwrap();
    for args in [&DOCS[..], &SITE] {
        refused(&node(Some(&terms), args), &["just build"]);
    }
    assert_eq!(fs::read(book).unwrap(), previous);
    assert_eq!(fs::read(index).unwrap(), previous);
}

/// Needs what `just docs-check` needs: Node, Git and current tour evidence.
#[test]
fn the_book_and_the_site_ask_the_kit() {
    let dir = checkout(&[]);
    let root = dir.path();
    let (_keep, terms) = list(TERM);
    let node = |terms: Option<&Path>, args: &[&str]| command("node", terms).args(args).current_dir(root).output().unwrap();
    let book = root.join("docs/research/Aiv.html");
    let index = root.join("pages/build/aivlang/index.html");

    // Pages builds without the offline documents or their digests.
    let offline = ["Aiv.html", "Aiv.sha256", "Aiv-tour.html", "Aiv-tour.sha256"];
    for name in offline {
        let file = root.join("docs/research").join(name);
        if file.exists() {
            fs::remove_file(file).unwrap();
        }
    }
    accepted(&node(Some(&terms), &SITE));
    let site = index.parent().unwrap();
    let manifest = fs::read_to_string(site.join("SHA256SUMS")).unwrap();
    for name in offline {
        assert!(!site.join(name).exists() && !manifest.contains(name));
    }
    // An unsearched local book is marked as such and cannot change the site.
    const LOUD: &str = "NOT SEARCHED for private terms";
    let check = [DOCS[0], "--check"];
    assert!(accepted(&node(Some(Path::new("none")), &DOCS)).contains(LOUD));
    assert!(accepted(&node(None, &check)).contains(LOUD));
    accepted(&node(Some(&terms), &SITE_CHECK));

    // The Kit runs in other directories than the one where the caller wrote the path.
    let beside = tempdir().unwrap();
    let stage = tempdir().unwrap();
    let relative = |term: &str| {
        fs::write(beside.path().join("list.txt"), term).unwrap();
        let out = command("node", Some(Path::new("list.txt"))).arg(root.join(DOCS[0]))
            .current_dir(beside.path()).env("TMPDIR", stage.path()).output().unwrap();
        // The copy that the Kit searched is gone, including after a refusal.
        assert_eq!(fs::read_dir(stage.path()).unwrap().count(), 0);
        out
    };
    assert!(!accepted(&relative(TERM)).contains(LOUD));
    assert!(!accepted(&node(None, &check)).contains(LOUD));
    // Only a chapter that is not frozen shows the current version above its title.
    let text = fs::read_to_string(&book).unwrap();
    let above = |id: &str| text.split_once(&format!("<article id=\"{id}\" data-live")).unwrap().1.split_once("</span>").unwrap().0.contains(" Aiv ");
    assert!(above("evidence") && !above("contracts"));
    // The offline chapter expands GitHub's disclosure and links to the embedded policies.
    let setup = text.split_once("<article id=\"setup\"").unwrap().1.split_once("</article>").unwrap().0;
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    let title = readme.lines().next().unwrap().strip_prefix("# ").unwrap();
    assert!(setup.contains("<h1 id=\"setup-") && setup.contains(&format!(">{title}</h1>")));
    assert!(!setup.contains("pages/aiv-integrated.svg"));
    assert!(!setup.contains("&lt;details&gt;") && !setup.contains("&lt;summary&gt;"));
    assert!(setup.contains("id=\"setup-run-a-postgresql-service\""));
    for policy in ["CODE_OF_CONDUCT", "SECURITY"] {
        assert!(setup.contains(&format!("href=\"#source-{policy}-md\"")));
        assert!(text.contains(&format!("data-path=\"{policy}.md\"")));
    }
    accepted(&node(Some(&terms), &SITE_CHECK));
    assert!(root.join("pages/build/aivlang/docs/introduction.html").is_file());

    // Text that a generator puts together exists in no source.
    let anchor = ["source", "tests", "terms", "rs"].join("-");
    let (_keep, site_list) = list("<title>Introduction · Aiv</title>");
    let previous = b"previous edition";
    fs::write(&index, previous).unwrap();
    refused(&node(Some(&site_list), &SITE), &["P428", "docs/introduction.html:"]);
    assert_eq!(fs::read(index).unwrap(), previous);

    // Check both generated pages in one search. Make an accidental rewrite
    // visible even if the generator would have written identical bytes.
    let outputs = offline.map(|name| root.join("docs/research").join(name));
    for path in &outputs {
        fs::write(path, previous).unwrap();
    }
    let style = fs::read_to_string(root.join("docs/research/portal/tour.css")).unwrap();
    let tour = format!("<style>body{{margin:0}}{}", style.lines().next().unwrap());
    refused(&relative(&format!("{anchor}\n{tour}")), &["P428", "Aiv.html:", "Aiv-tour.html:"]);
    for path in &outputs {
        assert_eq!(fs::read(path).unwrap(), previous);
    }
}

/// A line of some megabytes, a name that is no UTF-8 and a zero byte hide nothing.
#[test]
fn a_long_line_and_an_odd_name_are_searched() {
    let (_keep, terms) = list(TERM);
    let dir = tempdir().unwrap();
    let search = || kit(Some(&terms), dir.path(), &["check-private", "."]);
    fs::write(dir.path().join("long"), format!("{}{TERM}", "x\0".repeat(2 << 20))).unwrap();
    refused(&search(), &["P428", "in 1 place", "long:1 · "]);
    fs::remove_file(dir.path().join("long")).unwrap();
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStringExt;
        let name = [b"\xff", TERM.as_bytes()].concat();
        fs::write(dir.path().join(std::ffi::OsString::from_vec(name)), "").unwrap();
        refused(&search(), &["P428", "of the path itself"]);
    }
}
