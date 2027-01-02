//! What an operator reads of the activations of a service whose people stand in a file.
use super::*;

/// The history, if it has no damage.
#[track_caller]
pub(super) fn history(f: &Fixture, project: &Path) -> String {
    let out = f.cli(project, "grants").arg("--history").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// What the operator reads before an activation, without the last line, which has the number for it.
#[track_caller]
fn preview(f: &Fixture, project: &Path, file: bool, expect: u8) -> Vec<String> {
    let mut command = f.cli(project, "grants");
    if file {
        command.env("AIV_IDENTITY_FILE", f.root.path().join("directory"));
    }
    let out = command.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let mut said: Vec<_> = String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect();
    let last = said.pop().unwrap();
    assert!(last.starts_with("Nothing has changed yet.") && last.ends_with(&format!(" --expect {expect}")), "{last}");
    said
}

/// Another file is an activation too. The history has its digest and nobody who stands in it.
#[test]
fn the_history_names_the_file_of_the_people_and_nobody_in_it() {
    let mut f = Fixture::new();
    let file = |f: &Fixture| fingerprint(&fs::read(f.root.path().join("directory")).unwrap());
    let (project, policy) = tasks_with(&f, |_| {});
    let first = file(&f);
    f.directory(&policy, 0, &["cam"], false);
    let second = file(&f);
    // The operator hears of it before, and also that the file is not here.
    let same = |epoch: u8| format!("The forms are those of activation {epoch}.");
    let absent = "The file of the people cannot be read here or does not fit these forms. An activation needs one that does, and this does not say whether it is another one.";
    assert_eq!(preview(&f, &project, true, 1), [same(1), format!("The file of the people has the SHA-256 {second}")]);
    assert_eq!(preview(&f, &project, false, 1), [same(1), absent.into()]);
    f.activate(&project, 1);
    assert_eq!(preview(&f, &project, true, 2), [same(2)]);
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
    // Other forms need a file with their policy.
    projects::fill(&project, "access/task", &["notes=member"]);
    assert_eq!(preview(&f, &project, true, 3), ["What changes in the forms since activation 3:", "  + access/task notes=member", absent]);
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
    // The row before has the same forms and the same file, but nobody knows what the last one had.
    let lost = "Nobody can say here what changes, because the row with the lines of activation 3 is gone or does not open. aivk grants --history names it.";
    assert_eq!(preview(&f, &project, true, 3), [lost]);
    // With the row back in its place somebody closes the service. The lines compare with the forms of before.
    f.admin.batch_execute(&format!("UPDATE aiv_tx_{}.activations SET epoch = 3 WHERE epoch = 7", f.ns)).unwrap();
    output(f.grants(&project, 3).arg("--disable"), true);
    let closed = "The service is closed. This compares with the forms that were active before.";
    assert_eq!(preview(&f, &project, true, 4), [closed, "What changes in the forms since activation 3:", "  + access/task notes=member", absent]);
}
