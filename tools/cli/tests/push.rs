//! A push sends commits and names, and not the working tree. Each place gets an
//! invented term once. The hook runs under a real push to a repository on disk.
#![cfg(unix)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const TERM: &str = concat!("zor", "blat");
const SCRIPT: &str = "../../tools/pre-push.sh";

struct Repository {
    dir: TempDir,
}

impl Repository {
    /// A checkout with the hook and the Kit, and a remote that has its first commit.
    fn new() -> Self {
        let it = Self { dir: tempdir().unwrap() };
        for name in ["work", "remote", "lists"] {
            fs::create_dir(it.at(name)).unwrap();
        }
        fs::write(it.at("lists/list.txt"), TERM).unwrap();
        it.git(&["init", "-q", "--bare", "../remote"]);
        it.git(&["init", "-q", "-b", "main"]);
        it.git(&["remote", "add", "origin", "../remote"]);
        fs::create_dir(it.at("work/bin")).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_aivk"), it.at("work/bin/aivk")).unwrap();
        it.commit(".gitignore", "/bin/\n", "Start");
        it.git(&["push", "-q", "origin", "main"]);
        fs::create_dir_all(it.at("work/.git/hooks")).unwrap();
        fs::copy(SCRIPT, it.at("work/.git/hooks/pre-push")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(it.at("work/.git/hooks/pre-push"), fs::Permissions::from_mode(0o755)).unwrap();
        it
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command.args(args).current_dir(self.at("work"))
            .env("AIV_PRIVATE_TERMS", self.at("lists/list.txt"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null");
        for role in ["AUTHOR", "COMMITTER"] {
            command.env(format!("GIT_{role}_NAME"), "Ada").env(format!("GIT_{role}_EMAIL"), "ada@example.org");
        }
        command
    }

    #[track_caller]
    fn git(&self, args: &[&str]) {
        let out = self.command("git", args).output().unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
    }

    #[track_caller]
    fn commit(&self, file: &str, text: impl AsRef<[u8]>, message: &str) {
        let path = self.at("work").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// A new branch at the commit that the remote has.
    #[track_caller]
    fn branch(&self, name: &str) {
        self.git(&["checkout", "-q", "--detach", "origin/main"]);
        self.git(&["checkout", "-q", "-B", name]);
    }

    fn push(&self, refs: &[&str]) -> Output {
        let out = self.command("git", &[&["push", "origin"], refs].concat()).output().unwrap();
        self.clean();
        out
    }

    /// The recipe `just push-check UPSTREAM`.
    fn check(&self, upstream: &str) -> Output {
        let script = fs::canonicalize(SCRIPT).unwrap();
        let out = self.command("sh", &[script.to_str().unwrap(), "--against", upstream]).output().unwrap();
        self.clean();
        out
    }

    /// Nothing that was unpacked for a search stays.
    #[track_caller]
    fn clean(&self) {
        let left = fs::read_dir(self.at("work/.git")).unwrap()
            .filter(|item| item.as_ref().unwrap().file_name().to_string_lossy().contains("push."))
            .count();
        assert_eq!(left, 0);
    }
}

#[track_caller]
fn accepted(out: &Output) {
    let text = String::from_utf8_lossy(&[&out.stdout[..], &out.stderr].concat()).into_owned();
    assert!(out.status.success() && text.contains("Push searched · OK"), "{text}");
}

#[track_caller]
fn refused(out: &Output, part: &str) {
    let text = String::from_utf8_lossy(&[&out.stdout[..], &out.stderr].concat()).into_owned();
    assert!(!out.status.success() && text.contains("The push is refused."), "{text}");
    assert!(text.contains(part), "no {part:?} in {text}");
    assert!(!text.to_ascii_lowercase().contains(TERM), "{text}");
}

/// Refused by the hook and by the recipe, at the same place.
#[track_caller]
fn both(it: &Repository, branch: &str, part: &str) {
    refused(&it.push(&[branch]), part);
    refused(&it.check("origin/main"), part);
}

#[test]
fn a_term_anywhere_in_what_a_push_sends_is_refused() {
    let it = Repository::new();
    it.branch("clean");
    it.commit("notes/a.txt", "one", "Add a note");
    it.commit("notes/a.txt", "two", "Change the note");
    accepted(&it.check("origin/main"));
    accepted(&it.push(&["clean"]));

    it.branch("message");
    it.commit("a", "", &format!("Ask {TERM}"));
    both(&it, "message", "/commit:");

    it.branch("removed");
    it.commit("a", format!("one\n{}\n", TERM.to_uppercase()), "Add");
    it.commit("a", "one", "Clean");
    both(&it, "removed", "/files/a:2 · ");

    it.branch("renamed");
    it.commit(&format!("src/{TERM}.txt"), "", "Add");
    it.git(&["mv", &format!("src/{TERM}.txt"), "src/other.txt"]);
    it.git(&["commit", "-q", "-m", "Rename"]);
    both(&it, "renamed", "/files/src/[hidden] · ");

    let name = format!("fix/{TERM}");
    it.branch(&name);
    it.commit("a", "", "Add");
    both(&it, &name, "refs:1 · ");

    it.branch("author");
    fs::write(it.at("work/a"), "").unwrap();
    it.git(&["add", "a"]);
    it.git(&["-c", "user.name=x", "commit", "-q", "-m", "Add", "--author", &format!("{TERM} <a@example.org>")]);
    both(&it, "author", "/commit:");

    // Bytes that Git calls binary, and a link that nobody can follow.
    it.branch("binary");
    it.commit("a", [b"\0\xff", TERM.as_bytes()].concat(), "Add");
    both(&it, "binary", "/files/a:1 · ");
    it.branch("link");
    std::os::unix::fs::symlink(TERM, it.at("work/a")).unwrap();
    it.git(&["add", "a"]);
    it.git(&["commit", "-q", "-m", "Add"]);
    both(&it, "link", "/files/a:1 · ");

    // Git would write this file in another encoding.
    it.branch("encoded");
    it.commit(".gitattributes", "a working-tree-encoding=UTF-16LE\n", "Encode");
    let wide: Vec<u8> = TERM.encode_utf16().flat_map(u16::to_le_bytes).collect();
    it.commit("a", wide, "Add");
    both(&it, "encoded", "/files/a:1 · ");

    // Text that only the merge itself adds.
    it.branch("side");
    it.commit("side", "", "Side");
    it.branch("merge");
    it.commit("a", "", "Add");
    it.git(&["merge", "-q", "--no-ff", "--no-commit", "side"]);
    it.commit("side", TERM, "Merge");
    it.commit("side", "", "Clean");
    both(&it, "merge", "/files/side:1 · ");
}

#[test]
fn a_tag_is_searched_with_its_message() {
    let it = Repository::new();
    it.branch("clean");
    it.commit("a", "", "Add");
    it.git(&["tag", "light"]);
    accepted(&it.push(&["light"]));
    it.git(&["tag", "-a", "noted", "-m", &format!("For {TERM}")]);
    refused(&it.push(&["noted"]), "tags:");
    refused(&it.check("origin/main"), "tags:");
    // A tag of a tag sends both messages.
    it.git(&["tag", "-a", "outer", "-m", "Clean", "noted"]);
    refused(&it.push(&["outer"]), "tags:");
    it.git(&["tag", "-d", "noted", "outer"]);
    it.git(&["tag", TERM]);
    refused(&it.push(&[TERM]), "refs:1 · ");
    refused(&it.check("origin/main"), "refs:");
}

#[test]
fn only_what_a_push_sends_is_searched() {
    let it = Repository::new();
    // The working tree can hide a name that the commit has.
    it.branch("committed");
    it.commit("a", TERM, "Add");
    fs::write(it.at("work/a"), "").unwrap();
    both(&it, "committed", "/files/a:1 · ");
    it.git(&["checkout", "-q", "--force", "a"]);
    // A name that is on this disk only.
    it.branch("untracked");
    it.commit("b", "", "Add");
    fs::write(it.at("work/c"), TERM).unwrap();
    accepted(&it.push(&["untracked"]));
    fs::remove_file(it.at("work/c")).unwrap();
    // The remote has the name already. The commit that removes it can be pushed.
    it.branch("old");
    it.commit("a", TERM, "Add");
    it.git(&["push", "-q", "--no-verify", "origin", "old"]);
    it.git(&["rm", "-q", "a"]);
    it.git(&["commit", "-q", "-m", "Remove"]);
    accepted(&it.push(&["old"]));
    // The next one that still holds it cannot.
    it.commit("a", TERM, "Add again");
    refused(&it.push(&["old"]), "/files/a:1 · ");
    // A deletion sends nothing.
    let out = it.push(&["--delete", "untracked"]);
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn a_push_without_a_search_is_refused() {
    let it = Repository::new();
    it.branch("clean");
    it.commit("a", "", "Add");
    let push = |terms: &Path| {
        let out = it.command("git", &["push", "origin", "clean"]).env("AIV_PRIVATE_TERMS", terms).output().unwrap();
        it.clean();
        out
    };
    refused(&push(Path::new("")), "P429");
    refused(&push(Path::new("none")), "cannot be none");
    refused(&push(&it.at("lists/absent")), "P429");
    let inside = it.at("work/bin/list.txt");
    fs::write(&inside, TERM).unwrap();
    refused(&push(&inside), "a checkout of its repository");
    refused(&it.check("absent"), "that the remote already has");
    // A program that approves without a search, and no program.
    fs::write(it.at("work/bin/aivk"), "#!/bin/sh\necho 'OK · no private terms declared'\n").unwrap();
    refused(&it.push(&["clean"]), "did not search");
    fs::remove_file(it.at("work/bin/aivk")).unwrap();
    refused(&it.push(&["clean"]), "just build");
    // A relative path, and a worktree without a Kit of its own.
    fs::copy(env!("CARGO_BIN_EXE_aivk"), it.at("work/bin/aivk")).unwrap();
    it.git(&["worktree", "add", "-q", "--detach", "../linked", "clean"]);
    let linked = it.command("git", &["push", "origin", "HEAD:refs/heads/linked"])
        .current_dir(it.at("linked")).env("AIV_PRIVATE_TERMS", "../lists/list.txt").output().unwrap();
    accepted(&linked);
    accepted(&push(Path::new("../lists/list.txt")));
}

/// Tools that rewrite a history leave replacements behind. Git reads through them and
/// sends the original.
#[test]
#[ignore = "audit: C5 a replaced commit is not searched"]
fn a_replaced_commit_is_searched_as_it_is_sent() {
    let it = Repository::new();
    it.branch("replaced");
    it.commit("a", TERM, "Add");
    it.git(&["tag", "original"]);
    it.branch("rewritten");
    it.commit("a", "clean", "Add");
    it.git(&["replace", "original", "rewritten"]);
    let out = it.push(&["replaced"]);
    let mut sent = it.command("git", &["--no-replace-objects", "--git-dir", "../remote", "cat-file", "-p", "replaced:a"]);
    let sent = sent.output().unwrap();
    assert_ne!(sent.stdout, TERM.as_bytes(), "{out:?}");
    refused(&out, "/files/a:1 · ");
}

/// A form is no text for Git and for an editor. Its values are.
#[test]
fn a_term_in_a_form_is_refused() {
    let it = Repository::new();
    it.branch("form");
    let project = it.at("work");
    fs::write(project.join("aiv.toml"), "entry = \"main\"\n").unwrap();
    let mut kit = it.command(env!("CARGO_BIN_EXE_aivk"), &["form", "outbound/gateway"]);
    let out = kit.arg(format!("host={TERM}.example.test")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    it.git(&["add", "-A"]);
    it.git(&["commit", "-q", "-m", "Add"]);
    both(&it, "form", "contracts/outbound/gateway.aivf:");
}
