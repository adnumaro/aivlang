//! Who may read each field of a record, as its form says it. No network, no
//! driver and no credentials.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

mod projects;
use projects::KIT;

const FORM: &str = "contracts/access/task.aivf";

fn kit(root: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(KIT)
        .env_clear()
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    String::from_utf8(if ok { out.stdout } else { out.stderr }).unwrap()
}

fn report(root: &Path) -> Value {
    serde_json::from_str(&kit(root, &["inspect", "--json"], true)).unwrap()
}

/// The report of the example with some values of one form changed.
fn changed(form: &str, values: &[&str]) -> Value {
    let dir = projects::example("tasks");
    projects::fill(dir.path(), form, values);
    report(dir.path())
}

fn refused(form: &str, values: &[&str], code: &str) {
    let dir = projects::example("tasks");
    projects::fill(dir.path(), form, values);
    let issue: Value =
        serde_json::from_str(&kit(dir.path(), &["check", "--json"], false)).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
}

/// One policy has one form, so nobody has to compare two spellings of it.
#[test]
fn a_field_that_nobody_mentions_is_the_owners() {
    let dir = projects::example("tasks");
    let root = dir.path();
    let filled = fs::read(root.join(FORM)).unwrap();
    assert_eq!(report(root)["access"]["read"]["notes"], "owner");
    projects::fill(root, "access/task", &["notes=owner"]);
    assert_eq!(fs::read(root.join(FORM)).unwrap(), filled);
    // The form still shows the field to whoever looks at it.
    let listed = kit(root, &["form", "access/task"], true);
    assert!(listed.contains("\nnotes=owner"), "{listed}");
    projects::fill(root, "access/task", &["title=owner"]);
    let hidden = report(root);
    assert_eq!(hidden["access"]["read"]["title"], "owner");
    projects::fill(root, "access/task", &["title=member"]);
    assert_eq!(fs::read(root.join(FORM)).unwrap(), filled);
}

#[test]
fn a_reader_and_a_text_that_sql_shows_are_separate_decisions() {
    let first = report(projects::example("tasks").path());
    assert_eq!(first["storage"]["sql_plaintext"], json!([]));
    let shown = changed("access/task", &["sql.plaintext=notes, title, status"]);
    assert_eq!(shown["access"]["read"], first["access"]["read"]);
    assert_eq!(shown["web"], first["web"]);
    assert_ne!(shown["access"]["policy"], first["access"]["policy"]);
    assert_eq!(
        shown["storage"]["sql_plaintext"],
        json!(["title", "status", "notes"])
    );
    let stricter = changed("access/task", &["title=editor"]);
    assert_eq!(stricter["storage"], first["storage"]);
    assert_eq!(stricter["transaction"], first["transaction"]);
    assert_ne!(stricter["access"]["policy"], first["access"]["policy"]);
}

#[test]
fn a_wrong_role_or_field_never_reaches_the_form() {
    let dir = projects::example("tasks");
    let root = dir.path();
    let filled = fs::read(root.join(FORM)).unwrap();
    for bad in [
        "title=private_marker",
        "title=member, editor",
        "title=*",
        "visitor=private_marker",
        "private_marker=member",
        "sql.plaintext=title, title",
        "publish.minimum=0",
        "publish.minimum=2",
    ] {
        let mut kit = Command::new(KIT);
        kit.current_dir(root).args(["form", "access/task", bad]);
        let out = kit.output().unwrap();
        assert!(!out.status.success(), "{bad}");
        assert_eq!(fs::read(root.join(FORM)).unwrap(), filled, "{bad}");
    }
}

/// What an operation reads cannot make up for an approval that is missing.
#[test]
fn a_query_reads_only_what_a_member_may() {
    refused("access/task", &["status=editor"], "H002");
    refused("access/task", &["status=owner", "effort=owner"], "H002");
    refused("access/task", &["sql.plaintext=private_marker"], "P420");
}

#[test]
fn a_ticket_follows_the_policy_and_not_the_way_to_it() {
    let dir = projects::example("tasks");
    let root = dir.path();
    projects::fill(root, "web/tasks", &["list=true", "owned=2"]);
    let ticket = || -> Value {
        serde_json::from_str(&kit(root, &["ticket", "task.estimate"], true)).unwrap()
    };
    let first = ticket();
    projects::fill(root, "access/task", &["title=editor"]);
    let stricter = ticket();
    assert_ne!(stricter["base"], first["base"]);
    assert_eq!(stricter["markdown"], first["markdown"]);
    projects::fill(root, "access/task", &["title=member"]);
    assert_eq!(ticket(), first);
    projects::fill(root, "access/task", &["sql.plaintext=notes"]);
    assert!(kit(root, &["check"], false).starts_with("H001"));
}

/// The command of the lesson says the policy of the example with a publication.
#[test]
fn the_access_lesson_fills_a_form_that_checks() {
    let dir = projects::example("review");
    let root = dir.path();
    let lesson = kit(root, &["teach", "--access"], true);
    let command = lesson.lines().find(|line| line.contains("publish.field=")).unwrap();
    let form = root.join("contracts/access/document.aivf");
    let filled = fs::read(&form).unwrap();
    fs::remove_file(&form).unwrap();
    projects::command(root, &command.replace("access/page", "access/document"));
    assert_eq!(fs::read(form).unwrap(), filled);
    kit(root, &["check"], true);
}
