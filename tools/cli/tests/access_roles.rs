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

fn first(root: &Path) -> String {
    kit(root, &["check"], false).lines().next().unwrap().to_owned()
}

/// A page shows a person what they may read already, so it gives nobody a right and an operator
/// has nothing to activate. In a service with records the rule is part of the policy, and a
/// page is no part of the rule.
#[test]
fn a_page_changes_no_right() {
    let policy = |root: &Path| report(root)["access"]["policy"].clone();
    let tasks = projects::example("tasks");
    let without = policy(tasks.path());
    projects::fill(tasks.path(), "web/tasks", &["list=true"]);
    let listed = policy(tasks.path());
    projects::desk(tasks.path());
    assert_ne!(without, listed);
    assert_eq!(policy(tasks.path()), listed);

    let records = projects::example("records");
    let root = records.path();
    let view = "view page!Read<project> = case page\n  One(key) -> case project.get(key)\n    Ok(found) -> found |> one Ok\n    Error(Nil) -> Error(Nil)\none found project.Found =\n  version = found.version\n  frame(f\"$version:d\")\nenter = frame(\"Sign in\")\nframe title = Html(lang: \"en\", title, head: [], before: [], main: [html.h1([html.text(title)])], after: [])\n";
    fs::write(root.join("src/sitemap.aivl"), "Page = One(key project.Key)\n").unwrap();
    fs::write(root.join("src/site.aivl"), view).unwrap();
    projects::fill(root, "modules/sitemap", &["exports=none", "imports=aiv/store/project"]);
    projects::fill(root, "modules/site", &["exports=view,enter", "imports=aiv/html,sitemap", "grants=Read<project>", "calls=none"]);
    projects::fill(root, "pages/sitemap", &["view=site.view", "sign_in=site.enter", "One.path=/one/{key}/"]);
    let first = policy(root);
    projects::edit(root, "src/site.aivl", "\"Sign in\"", "\"Come in\"");
    projects::fill(root, "pages/sitemap", &["One.path=/plan/{key}/"]);
    assert_eq!(policy(root), first);
    projects::edit(root, "src/project.aivl", "project.quota >= 0", "project.quota > 0");
    assert_ne!(policy(root), first);
}

/// A field that not everybody has is a Result, so no view shows it without a word for the
/// others. In a service where nobody else reads a record every field is plain.
#[test]
fn a_view_gets_the_fields_of_the_form() {
    let dir = projects::example("tasks");
    let root = dir.path();
    projects::desk(root);
    kit(root, &["check"], true);
    let pages = &report(root)["pages"]["pages"];
    assert_eq!((&pages[0]["open_to"], &pages[0]["can_show"]), (&json!("everybody"), &Value::Null));
    assert_eq!(pages[2]["open_to"], "signed_in");
    let fields = json!({"effort":"member","notes":"owner","status":"member","title":"member"});
    assert_eq!(pages[2]["can_show"], fields);
    projects::edit(root, "src/site.aivl", "noted(found.value.notes)", "found.value.notes");
    assert_eq!(first(root), "T001 · Expected String and found Result(String, Nil).");
    projects::fill(root, "access/task", &["notes=member"]);
    kit(root, &["check"], true);
    // The form takes a field away, and the view that shows it says so.
    projects::fill(root, "access/task", &["title=editor"]);
    assert_eq!(first(root), "T001 · Expected String and found Result(String, Nil).");
    projects::fill(root, "web/tasks", &["owned=2"]);
    projects::fill(root, "access/task", &["title=owner", "notes=owner"]);
    kit(root, &["check"], true);
    projects::fill(root, "access/task", &["share.by=owner"]);
    assert_eq!(first(root), "T001 · Expected String and found Result(String, Nil).");
    // Without a list in the service there is none for a page.
    projects::fill(root, "access/task", &["share.by=none"]);
    projects::fill(root, "web/tasks", &["list=false", "owned=none"]);
    projects::fill(root, "access/task", &["title=member", "notes=member"]);
    assert!(first(root).starts_with("T00") && first(root).contains("list"), "{}", first(root));
}

#[test]
fn a_page_of_a_service_has_a_way_in_and_an_address_of_its_own() {
    let dir = projects::example("tasks");
    let root = dir.path();
    projects::desk(root);
    projects::fill(root, "pages/sitemap", &["sign_in=none"]);
    assert_eq!(
        first(root),
        "H006 · contracts/pages/sitemap.aivf · Tasks shows a record of the service, so somebody has to sign in first. Name the page that asks for it, as aivk form pages/sitemap sign_in=site.sign_in."
    );
    projects::fill(root, "pages/sitemap", &["sign_in=site.enter", "Tasks.path=/tasks/"]);
    assert_eq!(
        first(root),
        "H006 · contracts/pages/sitemap.aivf · Tasks.path · The service answers in JSON at /tasks. Begin with another word, or give the form web/tasks another name."
    );
    projects::fill(root, "pages/sitemap", &["Tasks.path=/desk/"]);
    fs::create_dir_all(root.join("static/tasks")).unwrap();
    fs::write(root.join("static/tasks/a.txt"), "").unwrap();
    assert_eq!(first(root), "H008 · \"static/tasks/a.txt\" · The addresses that begin with /tasks/ are for the service. Put the file in another folder.");
    fs::remove_dir_all(root.join("static")).unwrap();
    // Nobody is there yet whose record this page could show.
    projects::edit(root, "src/site.aivl", "enter = frame(\"Sign in\", [])", "enter!Read<task> = frame(\"Sign in\", [read(\"a\")])");
    assert!(first(root).starts_with("H011 · site.enter has the effect Read<task> (site.enter → site.read → aiv/store/task.get), and this page is for somebody of whom the service knows nothing."), "{}", first(root));
}
