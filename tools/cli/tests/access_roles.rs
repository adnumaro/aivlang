//! Who may read each field of a record, as its form says it. No network, no
//! driver and no credentials.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

mod projects;
use projects::KIT;

const FORM: &str = "contracts/access/task.aivf";

fn kit(root: &Path, args: &[&str], ok: bool) -> String {
    // The judge of a check needs Erlang.
    let out = Command::new(KIT)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    String::from_utf8(if ok { out.stdout } else { out.stderr }).unwrap()
}

const LISTED: &str = "tasks page task.Listed = \"Tasks\", [listed(page.items), more(page.next)] |> frame\nlisted items = case items\n  [] -> html.p(\"None yet.\")\n  _ -> items |> map(row) html.ul\n";

/// The site of `projects::desk` with a way on from each page and a sentence for an empty list, as the
/// judge of a check wants them.
fn linked(root: &Path) {
    let frame = "head: [], before: [], main: [html.h1(title), ..parts]";
    let links = "head: [], before: html.nav(\"Site\", [html.a(Home, \"The start\"), html.a(Tasks(Error(Nil)), \"Your tasks\")]), main: [html.h1(title), ..parts]";
    projects::edit(root, "src/site.aivl", frame, links);
    projects::edit(root, "src/site.aivl", "[html.ul(map(page.items, row)), more(page.next)] |> frame\n", LISTED.split_once("\"Tasks\", ").unwrap().1);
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
    assert!(kit(root, &["check"], false).starts_with("U017"));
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
    let view = "view!Read<project> page = case page\n  One(key) -> case project.get(key)\n    Ok(found) -> found |> one Ok\n    Error(Nil) -> Error(Nil)\none found project.Found =\n  version = found.version\n  frame(f\"$version:d\")\nenter _ = frame(\"Sign in\")\nframe title = Html(lang: \"en\", title, head: [], before: [], main: html.h1(title), after: [])\n";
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
    linked(root);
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
    assert_eq!(first(root), "T001 · html.a takes parts, and this is a Result. Match it with case, Ok(x) and Error(_).");
    projects::fill(root, "web/tasks", &["owned=2"]);
    projects::fill(root, "access/task", &["title=owner", "notes=owner"]);
    kit(root, &["check"], true);
    projects::fill(root, "access/task", &["share.by=owner", "about.whom=owner"]);
    assert_eq!(first(root), "T001 · html.a takes parts, and this is a Result. Match it with case, Ok(x) and Error(_).");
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
    projects::edit(root, "src/site.aivl", "enter _ = frame(\"Sign in\", [])", "enter!Read<task> _ = frame(\"Sign in\", [read(\"a\")])");
    assert!(first(root).starts_with("H011 · site.enter has the effect Read<task> (site.enter → site.read → aiv/store/task.get), and this page is for somebody of whom the service knows nothing."), "{}", first(root));
}

/// Somebody who has not signed in reads what is public in one record. So the view has to say
/// what they see in place of every other field.
#[test]
fn a_public_field_opens_the_pages_with_one_record() {
    let dir = projects::example("tasks");
    let root = dir.path();
    projects::public(root);
    linked(root);
    let pages = report(root)["pages"]["pages"].clone();
    let who = |at: usize| (pages[at]["page"].as_str().unwrap(), pages[at]["open_to"].as_str().unwrap());
    // A list is for a person, and the front page asks who is there.
    let all = [("Home", "everybody"), ("Tasks", "signed_in"), ("One", "everybody"), ("Many", "everybody")];
    assert_eq!([0, 1, 2, 3].map(who), all);
    assert_eq!(pages[2]["can_show"]["title"], "public");
    let text = kit(root, &["inspect"], true);
    assert!(text.contains("One /desk/{key}/ ! {Read<task>} · everybody · can show effort (member), notes (owner), status (member), title (public)\n"), "{text}");
    projects::edit(root, "src/site.aivl", "frame(found.value.title, ", "frame(found.value.effort, ");
    assert!(first(root).starts_with("T001 · Expected String and found Result("), "{}", first(root));
    projects::edit(root, "src/site.aivl", "frame(found.value.effort, ", "frame(found.value.title, ");
    // Without a list nobody has to sign in, and the page for it can be left out.
    projects::fill(root, "pages/sitemap", &["sign_in=none"]);
    assert!(first(root).starts_with("H006 · contracts/pages/sitemap.aivf · Tasks shows a record"), "{}", first(root));
    projects::edit(root, "src/site.aivl", "after |> task.list tasks Ok", "Ok(frame(\"Tasks\", [more(after)]))");
    projects::edit(root, "src/site.aivl", LISTED, "");
    projects::edit(root, "src/site.aivl", "row found task.Found = html.li(html.a(One(found.key), found.value.title))\n", "");
    kit(root, &["check"], true);
}

/// The Kit asks about an edit that shows something to more people, once and with the way back.
#[test]
fn a_page_that_opens_to_more_people_is_a_question() {
    let dir = projects::example("tasks");
    let root = dir.path();
    projects::desk(root);
    linked(root);
    let asked = |root: &Path| -> Vec<String> {
        let out = Command::new(KIT).env_clear().env("PATH", std::env::var_os("PATH").unwrap()).current_dir(root).arg("check").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stderr).unwrap();
        text.lines().map(str::to_owned).collect()
    };
    assert_eq!(asked(root), [""; 0]);
    projects::fill(root, "access/task", &["title=public"]);
    let field = "H013 · title in the form access/task is public now, also for somebody who has not signed in. At the last check it was for the role member. Many, One can show it to them. Is this intended? If it is, do nothing. If not: aivk form access/task title=member";
    let said: serde_json::Value = serde_json::from_str(&kit(root, &["check", "--json"], true)).unwrap();
    let notice = &said["notices"][0];
    assert_eq!((said["notices"].as_array().unwrap().len(), &notice["code"], &notice["before"]), (1, &json!("H013"), &json!("member")));
    assert_eq!((&notice["field"], &notice["pages"]), (&json!("access/task.title"), &json!(["One", "Many"])));
    assert_eq!(format!("H013 · {}", notice["message"].as_str().unwrap()), field);
    // It asked, so the next command does not.
    assert_eq!(asked(root), [""; 0]);
    projects::fill(root, "access/task", &["title=member"]);
    assert_eq!(asked(root), [""; 0]);
    projects::fill(root, "access/task", &["title=public"]);
    assert_eq!(asked(root), [field]);
    // A view that reads nothing shows what stands in the source.
    projects::edit(root, "src/site.aivl", "after |> task.list tasks Ok", "Ok(frame(\"Tasks\", [more(after)]))");
    projects::edit(root, "src/site.aivl", LISTED, "");
    projects::edit(root, "src/site.aivl", "row found task.Found = html.li(html.a(One(found.key), found.value.title))\n", "");
    assert_eq!(asked(root), ["H013 · Everybody can open Tasks now, because its view reads no record any more, and what stands in the source is for everybody. At the last check somebody had to sign in. Is this intended? If it is, do nothing. If not, undo that edit."]);
}

/// Only the host of the pages of a service knows who is there.
#[test]
fn only_a_page_of_a_service_asks_who_has_signed_in() {
    let dir = projects::example("tasks");
    let root = dir.path();
    projects::public(root);
    projects::fill(root, "modules/task", &["imports+=aiv/person", "grants=Person"]);
    fs::write(root.join("src/task.aivl"), "main!Person next Task = person.signed_in() || next.title != \"\"\n").unwrap();
    projects::fill(root, "modules/task", &["exports=main"]);
    fs::remove_file(root.join("contracts/queries/estimate.aivf")).unwrap();
    assert!(first(root).starts_with("A009 · main fits no host."), "{}", first(root));
    let site = tempfile::tempdir().unwrap();
    let root = site.path().join("site");
    kit(site.path(), &["new", "site"], true);
    fs::write(root.join("src/main.aivl"), "main!Person,Print = case person.signed_in()\n  True -> print(\"yes\")\n  False -> print(\"no\")\n").unwrap();
    projects::fill(&root, "modules/main", &["exports=main", "imports=aiv/console,aiv/person", "grants=Person,Print"]);
    assert_eq!(first(&root), "H011 · main.main has the effect Person (main.main → aiv/person.signed_in), and nobody opens a page there. Ask for it in the view of the pages.");
}
