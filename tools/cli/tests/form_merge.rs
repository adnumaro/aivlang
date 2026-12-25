//! Two branches that change one form, in a real repository. Git cannot merge the
//! bytes of a form. `aivk form --merge` can, by hand and as the driver of git.
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FORM: &str = "contracts/outbound/gateway.aivf";

fn run(root: &Path, program: &str, args: &[&str]) -> (bool, String) {
    let mut command = Command::new(program);
    command.current_dir(root).args(args);
    // No setting of whoever runs the tests has a say.
    for (name, value) in [
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_SYSTEM", "/dev/null"),
        ("GIT_AUTHOR_NAME", "a"),
        ("GIT_AUTHOR_EMAIL", "a@example.test"),
        ("GIT_COMMITTER_NAME", "a"),
        ("GIT_COMMITTER_EMAIL", "a@example.test"),
        ("LC_ALL", "C"),
    ] {
        command.env(name, value);
    }
    let out = command.output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(text).unwrap())
}

#[track_caller]
fn good(root: &Path, program: &str, args: &[&str]) -> String {
    let (ok, said) = run(root, program, args);
    assert!(ok, "{args:?} {said}");
    said
}

/// The gateway example in a repository of its own.
fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let example = Path::new("../../examples/gateway");
    for folder in ["src", "contracts/modules", "contracts/outbound", "contracts/queue"] {
        fs::create_dir_all(root.join(folder)).unwrap();
        for entry in fs::read_dir(example.join(folder)).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), root.join(folder).join(entry.file_name())).unwrap();
        }
    }
    fs::copy(example.join("aiv.toml"), root.join("aiv.toml")).unwrap();
    good(root, "git", &["init", "-q", "-b", "main", "."]);
    commit(root);
    dir
}

#[track_caller]
fn commit(root: &Path) {
    good(root, "git", &["add", "-A"]);
    good(root, "git", &["commit", "-qm", "x"]);
}

/// Change the form on a branch of its own and on main, then merge the branch.
#[track_caller]
fn branches(root: &Path, other: &[&str], own: &[&str]) -> (bool, String) {
    good(root, "git", &["checkout", "-qb", "other"]);
    good(root, KIT, other);
    commit(root);
    good(root, "git", &["checkout", "-q", "main"]);
    good(root, KIT, own);
    commit(root);
    run(root, "git", &["merge", "-q", "--no-edit", "other"])
}

#[track_caller]
fn has(root: &Path, values: &[&str]) {
    let listed = good(root, KIT, &["form", "outbound/gateway"]);
    for value in values {
        let line = listed.lines().any(|line| line == *value);
        assert!(line, "{value}\n{listed}");
    }
}

const OTHER: [&str; 5] = [
    "form",
    "outbound/gateway",
    "port=9001",
    "keep+=x-lag",
    "search.refuse+=404",
];
const OWN: [&str; 5] = [
    "form",
    "outbound/gateway",
    "timeout_ms=5000",
    "keep+=etag",
    "charge.refuse+=409",
];
const BOTH: [&str; 5] = [
    "port=9001",
    "timeout_ms=5000",
    "keep=etag, request-id, x-lag",
    "search.refuse=404",
    "charge.refuse=400, 402, 409",
];

#[test]
fn one_command_settles_what_git_could_not() {
    let dir = project();
    let root = dir.path();
    let (merged, said) = branches(root, &OTHER, &OWN);
    assert!(!merged && said.contains("Cannot merge binary files"), "{said}");
    let said = good(root, KIT, &["form", "--merge"]);
    assert_eq!(said, format!("Merged. Now git add {FORM}\n"));
    has(root, &BOTH);
    good(root, "git", &["add", FORM]);
    good(root, "git", &["commit", "-qm", "merged"]);
    let said = good(root, KIT, &["form", "--merge"]);
    assert_eq!(said, "No form waits for a merge.\n");
}

#[test]
fn git_calls_the_command_once_a_clone_says_so() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join(".gitattributes"), "*.aivf merge=aiv\n").unwrap();
    commit(root);
    let driver = format!("'{KIT}' form --merge %O %A %B");
    good(root, "git", &["config", "merge.aiv.driver", &driver]);
    let (merged, said) = branches(root, &OTHER, &OWN);
    assert!(merged, "{said}");
    has(root, &BOTH);
    // A field that stays open makes the command fail, so git waits for somebody.
    good(root, "git", &["branch", "-qD", "other"]);
    let port = |port: &'static str| ["form", "outbound/gateway", port];
    let (merged, said) = branches(root, &port("port=9002"), &port("port=9003"));
    assert!(!merged && said.contains("Choose: aivk form outbound/gateway port=9003"), "{said}");
    let waits = good(root, "git", &["ls-files", "--unmerged"]);
    assert!(waits.contains(FORM), "{waits}");
    // Git still has both versions, so whoever comes later can read the choice again.
    let (ok, again) = run(root, KIT, &["form", "--merge"]);
    assert!(!ok && again.contains("Choose: aivk form outbound/gateway port=9003 or aivk form outbound/gateway port=9002"), "{again}");
}

/// Two values for one field are somebody's decision. The field is open until it is
/// taken, and the commands that take it are in the message.
#[test]
fn two_values_for_one_field_are_named_and_stay_open() {
    let dir = project();
    let root = dir.path();
    let (merged, _) = branches(
        root,
        &["form", "outbound/gateway", "port=9001", "charge.refuse-=402"],
        &["form", "outbound/gateway", "port=9002", "charge.refuse+=409"],
    );
    assert!(!merged);
    let (ok, said) = run(root, KIT, &["form", "--merge"]);
    assert!(!ok, "{said}");
    let port = "U016 · contracts/outbound/gateway.aivf · port · HEAD has 9002 and the other side has 9001. Both began with 8443. Choose: aivk form outbound/gateway port=9002 or aivk form outbound/gateway port=9001\n";
    assert!(said.starts_with(port), "{said}");
    // What each branch decided about an entry of a list holds.
    has(root, &["charge.refuse=400, 409"]);
    let (ok, said) = run(root, KIT, &["check"]);
    assert!(!ok && said.contains("port · Still open."), "{said}");
    good(
        root,
        KIT,
        &["form", "outbound/gateway", "port=9002"],
    );
    has(root, &["port=9002"]);
    good(root, KIT, &["check"]);
}

#[test]
fn a_form_that_one_side_removed_is_named() {
    let dir = project();
    let root = dir.path();
    good(root, "git", &["checkout", "-qb", "other"]);
    good(root, "git", &["rm", "-q", FORM]);
    commit(root);
    good(root, "git", &["checkout", "-q", "main"]);
    good(root, KIT, &["form", "outbound/gateway", "port=9002"]);
    commit(root);
    assert!(!run(root, "git", &["merge", "-q", "--no-edit", "other"]).0);
    let (ok, said) = run(root, KIT, &["form", "--merge"]);
    let why = format!(
        "U016 · {FORM} · The other side removed this form, and HEAD changed it. Choose: git rm {FORM} or git add {FORM}\n"
    );
    assert!(!ok && said == why, "{said}");
}

/// One entry of a list changes, and nobody has to type the others.
#[test]
fn a_list_changes_by_one_entry() {
    let dir = project();
    let root = dir.path();
    let form = |given: &str| run(root, KIT, &["form", "outbound/gateway", given]);
    assert!(form("charge.refuse+=409,422").0);
    has(root, &["charge.refuse=400, 402, 409, 422"]);
    // An entry that is there already is there once.
    assert!(form("charge.refuse+=409").0);
    assert!(form("charge.refuse-=400,422").0);
    has(root, &["charge.refuse=402, 409"]);
    let (ok, said) = form("charge.refuse-=400");
    let why = "charge.refuse · There is no entry 400. It has 402, 409.";
    assert!(!ok && said.contains(why), "{said}");
    assert!(form("keep-=request-id").0);
    has(root, &["keep=none"]);
    assert!(form("keep+=etag").0);
    has(root, &["keep=etag"]);
    // A pair goes by its first word.
    assert!(form("fixed+=x-one \"1\"").0);
    assert!(form("fixed-=gateway-version").0);
    has(root, &["fixed=x-one \"1\""]);
    let (ok, said) = form("port+=1");
    assert!(!ok && said.contains("one value and no list. Write port=VALUE."), "{said}");
    let (ok, said) = form("accept+=1");
    assert!(!ok && said.contains("There is no such field."), "{said}");
}

/// The form that git gets from its driver for three versions, each with these values.
#[track_caller]
fn driven(form: &str, versions: [&[&str]; 3]) -> (bool, String, String) {
    let dir = project();
    let root = dir.path();
    let file = root.join(format!("contracts/{form}.aivf"));
    let mut names = Vec::new();
    for (name, values) in ["base", "ours", "theirs"].into_iter().zip(versions) {
        let _ = fs::remove_file(&file);
        // Git gives an empty file for a form that both sides added.
        let bytes = match values {
            [] => Vec::new(),
            values => {
                good(root, KIT, &[&["form", form], values].concat());
                fs::read(&file).unwrap()
            }
        };
        fs::write(root.join(name), bytes).unwrap();
        names.push(name);
    }
    let (merged, said) = run(root, KIT, &[&["form", "--merge"], &names[..]].concat());
    (merged, said, good(root, KIT, &["form", "--file", "ours"]))
}

/// One branch took an operation away while the other gave it another function.
#[test]
fn a_removed_pair_does_not_come_back_without_a_word() {
    let base = ["create=p.create", "update=approve p.approve, edit p.edit"];
    let ours = ["create=p.create", "update=edit p.edit"];
    let theirs = ["create=p.create", "update=approve p.approve_all, edit p.edit"];
    let (merged, said, listed) = driven("records/tasks", [&base, &ours, &theirs]);
    assert!(!merged && said.contains("U016"), "{said}{listed}");
}

/// Both branches added the form, so neither value is older than the other.
#[test]
fn two_new_forms_with_two_values_wait_for_somebody() {
    let ours = ["create=p.create", "write=owner"];
    let theirs = ["create=p.create", "write=editor"];
    let (merged, said, listed) = driven("records/tasks", [&[], &ours, &theirs]);
    assert!(!merged && said.contains("write"), "{said}{listed}");
}

/// The value that somebody chose can be all that differs from the other side.
#[test]
fn a_second_merge_keeps_what_somebody_chose() {
    let dir = project();
    let root = dir.path();
    let port = |port: &'static str| ["form", "outbound/gateway", port];
    let merge = || run(root, KIT, &["form", "--merge"]);
    branches(root, &port("port=9001"), &port("port=9002"));
    // Until somebody chooses, each run names both values.
    for _ in 0..2 {
        let (ok, said) = merge();
        assert!(!ok && said.contains("HEAD has 9002 and the other side has 9001"), "{said}");
    }
    good(root, KIT, &port("port=9002"));
    let done = format!("Merged. Now git add {FORM}\n");
    assert_eq!(merge(), (true, done.clone()));
    has(root, &["port=9002"]);
    // The same merge again is another one, and nobody has chosen in it.
    good(root, "git", &["merge", "--abort"]);
    assert!(!run(root, "git", &["merge", "-q", "--no-edit", "other"]).0);
    assert!(!merge().0);
    good(root, KIT, &port("port=9001"));
    assert_eq!(merge(), (true, done));
    has(root, &["port=9001"]);
}

/// The driver of git leaves no note of its own. The form says what it did.
#[test]
fn a_choice_after_the_driver_stays() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join(".gitattributes"), "*.aivf merge=aiv\n").unwrap();
    commit(root);
    good(root, "git", &["config", "merge.aiv.driver", &format!("'{KIT}' form --merge %O %A %B")]);
    let other = ["form", "outbound/gateway", "port=9001", "keep+=etag"];
    let (merged, _) = branches(root, &other, &["form", "outbound/gateway", "port=9002"]);
    assert!(!merged);
    good(root, KIT, &["form", "outbound/gateway", "port=9002"]);
    good(root, KIT, &["form", "--merge"]);
    has(root, &["port=9002", "keep=request-id, etag"]);
}

/// A form that somebody changed before the command has not been merged.
#[test]
fn a_change_before_the_merge_does_not_hide_the_other_side() {
    let dir = project();
    let root = dir.path();
    branches(root, &OTHER, &OWN);
    good(root, KIT, &["form", "outbound/gateway", "max_bytes=2048"]);
    good(root, KIT, &["form", "--merge"]);
    has(root, &BOTH);
}

/// Git hands the files over, and each of them has to be a form of one name.
#[test]
fn the_driver_writes_nothing_for_files_that_are_no_versions_of_one_form() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join("text"), "a note\n").unwrap();
    fs::copy(root.join(FORM), root.join("own")).unwrap();
    fs::copy(root.join("contracts/modules/domain.aivf"), root.join("other")).unwrap();
    for files in [["own", "text", "own"], ["own", "own", "text"], ["text", "own", "own"], ["own", "own", "other"]] {
        let before = fs::read(root.join(files[1])).unwrap();
        let (ok, said) = run(root, KIT, &[&["form", "--merge"], &files[..]].concat());
        assert!(!ok && said.starts_with("U000"), "{files:?} {said}");
        assert_eq!(fs::read(root.join(files[1])).unwrap(), before, "{files:?}");
    }
}

/// No name and no link leads the command out of the project.
#[cfg(unix)]
#[test]
fn a_form_stays_in_its_folder() {
    use std::os::unix::fs::symlink;
    let dir = project();
    let root = dir.path();
    let outside = tempdir().unwrap();
    for name in ["../x", "web/../../x", "/web/x", "web/a b", "web/a\nb", "modules/a/../b", "modules//a"] {
        let (ok, said) = run(root, KIT, &["form", name, "list=false"]);
        assert!(!ok && said.starts_with("U013"), "{name:?} {said}");
    }
    symlink(outside.path(), root.join("contracts/web")).unwrap();
    let (ok, said) = run(root, KIT, &["form", "web/x", "list=false"]);
    assert!(!ok && said.contains("symbolic link"), "{said}");
    fs::remove_file(root.join("contracts/web")).unwrap();
    // The Kit writes a new file and gives it its name, so a link there leads nowhere.
    let victim = outside.path().join("victim");
    fs::write(&victim, "kept").unwrap();
    symlink(&victim, root.join(".aivk-unfinished")).unwrap();
    good(root, KIT, &["form", "web/x", "list=false"]);
    assert_eq!(fs::read_to_string(&victim).unwrap(), "kept");
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
}
