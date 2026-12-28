//! What an operator reads of the activations of a service whose people stand in a file.
use super::*;

/// The history, if it has no damage.
#[track_caller]
pub(super) fn history(f: &Fixture, project: &Path) -> String {
    let out = f.cli(project, "grants").arg("--history").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Another file is an activation too. The history has its digest and nobody who stands in it.
#[test]
fn the_history_names_the_file_of_the_people_and_nobody_in_it() {
    let mut f = Fixture::new();
    let file = |f: &Fixture| fingerprint(&fs::read(f.root.path().join("directory")).unwrap());
    let (project, policy) = tasks_with(&f, |_| {});
    let first = file(&f);
    f.directory(&policy, 0, &["cam"], false);
    f.activate(&project, 1);
    let second = file(&f);
    f.activate(&project, 2);
    let said = history(&f, &project);
    assert!(said.starts_with("1 · 20") && said.contains(" UTC · No approval was asked for.\n  + access/task\n"), "{said}");
    assert!(said.contains(&format!("\n  The file of the people has the SHA-256 {first}\n2 · ")), "{said}");
    assert!(said.contains(&format!("\n  The same forms.\n  The file of the people has the SHA-256 {second}\n3 · ")), "{said}");
    assert!(said.contains("\n  The same forms.\nA form that needs no activation"), "{said}");
    for name in ["alice", "bob", "reader", "eve", "cam", &digest(&f.owner)] {
        assert!(!said.contains(name), "{name}");
    }
    f.rotate_and_audit(&project, 0);
    assert_eq!(history(&f, &project), said);
    // A row with another number does not open, and stops the change of the keys.
    f.admin.batch_execute(&format!("UPDATE aiv_tx_{}.activations SET epoch = 7 WHERE epoch = 3", f.ns)).unwrap();
    let old = std::mem::replace(&mut f.key, secret());
    let mut again = f.cli(&project, "migrate");
    again.args(["--leaked", "--from"]).arg(f.root.path().join("previous.toml"));
    let out = again.env("AIV_OLD_EDITORIAL_KEY", &old).output().unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && why.contains("P405") && why.contains("activations WHERE epoch='7'"), "{why}");
    f.key = old;
    let out = f.cli(&project, "grants").arg("--history").output().unwrap();
    let (said, why) = (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap());
    assert!(said.contains("\n3 · No row is there. Somebody has removed it.\n7 · This row does not open."), "{said}");
    assert!(!out.status.success() && why.contains("epoch='3'") && why.contains("epoch='7'"), "{why}");
}
