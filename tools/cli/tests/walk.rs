#![cfg(feature = "server")]
//! The walk goes through the pages of a site as each person does. The records of a service come
//! from its rule, and what a person reads of them from the functions of the host. Nothing here
//! opens a socket or a database.
mod projects;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

fn asked(root: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(KIT).args(args).current_dir(root).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
    (out.status.success(), text)
}

fn walked(root: &Path, more: &[&str]) -> Value {
    let out = Command::new(KIT).args(["walk", "--json"]).args(more).current_dir(root).output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"))
}

/// The code, the rule and the pages of each finding.
fn findings(report: &Value) -> Vec<(String, String)> {
    let all = report["findings"].as_array().unwrap().iter();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    all.map(|one| (text(&one["code"]), text(&one["message"]))).collect()
}

/// A site without a service. `pages` is the type, `view` its rows, `paths` the contract.
fn site(pages: &str, view: &str, paths: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/sitemap.aivl"), pages).unwrap();
    let frame = "frame title parts = Html(lang: \"en\", title, head: [], before: [], main: [html.h1([html.text(title)]), html.p([html.a(Home, [html.text(\"The start\")])]), ..parts], after: [])\n";
    fs::write(root.join("src/site.aivl"), format!("view page!Abort = case page\n{view}{frame}")).unwrap();
    projects::modules(root, "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view']\nimports=['aiv/html','sitemap']\ncalls=[]\ngrants=['Abort']\n");
    projects::fill(root, "pages/sitemap", &[&["view=site.view"], paths].concat());
    dir
}

const TASKS: &str = r#"view page!Abort,Read<task> = case page
  Home -> Ok(frame("Welcome", [html.p([html.a(Desk(Error(Nil)), [html.text("Your tasks")])])]))
  Desk(after) -> after |> task.list desk Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
desk page task.Listed = frame("Your tasks", [rows(page.items), more(page.next)])
rows items = case items
  [] -> html.p([html.text("There are no tasks yet.")])
  _ -> html.ul(map(items, row))
row found task.Found = html.li([html.a(One(found.key), [html.text(found.value.title)])])
more next = case next
  Ok(key) -> html.p([html.a(Desk(Ok(key)), [html.text("More")])])
  Error(Nil) -> html.p([html.text("These are all.")])
one found task.Found = frame(found.value.title, [html.p([html.text(noted(found.value.notes))]), html.p([html.text(stated(found.value.status))])])
stated status = case status
  Open -> "It is open."
  Done -> "It is done."
noted notes = case notes
  Ok(text) -> "Notes: " <> text
  Error(Nil) -> "The notes are for the owner."
enter = frame("Sign in", [html.p([html.text("This page is for people of the service.")])])
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1([html.text(title)]), html.p([html.a(Home, [html.text("The start")])]), ..parts], after: [])
"#;

/// The service that `aivk new` writes, with a list of its tasks and a page for each.
fn service() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(asked(dir.path(), &["new", "shop", "--web"]).0);
    let root = &dir.path().join("shop");
    fs::write(root.join("src/sitemap.aivl"), "Page = Home | Desk(after Result(String, Nil)) | One(key task.Key)\n").unwrap();
    fs::write(root.join("src/site.aivl"), TASKS).unwrap();
    projects::fill(root, "web/tasks", &["list=true"]);
    projects::fill(root, "modules/sitemap", &["exports=none", "imports=aiv/store/task"]);
    projects::fill(root, "modules/site", &["exports=view,enter", "imports=aiv/html,aiv/store/task,domain,sitemap", "grants=Abort,Read<task>"]);
    projects::fill(root, "pages/sitemap", &["view=site.view", "sign_in=site.enter", "Home.path=/", "Desk.path=/desk/", "Desk.state=after none", "One.path=/desk/{key}/"]);
    dir
}

#[test]
fn the_example_is_walked_through_without_a_finding() {
    let dir = projects::example("pages");
    let (good, text) = asked(dir.path(), &["walk"]);
    assert!(good, "{text}");
    assert_eq!(text, "OK · 5 pages of 5 kinds\n");
}

/// What one page alone cannot show, each once.
#[test]
fn two_pages_together_show_what_one_does_not() {
    let paths = ["Home.path=/", "Town.path=/towns/{name}/", "About.path=/about/"];
    let pages = "Page = Home | Town(name String) | About\n";
    let home = |more: &str| format!("  Home -> frame(\"Trips\", [html.p([html.a(Town(\"Lima\"), [html.text(\"Lima\")])]), html.p([html.a(Town(\"Cusco\"), [html.text(\"Cusco\")])]){more}])\n");
    let about = "  About -> frame(\"About\", [html.p([html.id(\"team\"), html.text(\"We.\")])])\n";
    let right = site(pages, &format!("{}  Town(name) -> frame(name, [])\n{about}", home(", html.p([html.a(html.at(About, \"team\"), [html.text(\"Us\")])])")), &paths);
    let report = walked(right.path(), &[]);
    assert_eq!((&report["ok"], &report["complete"], &report["pages"]), (&json!(true), &json!(true), &json!(4)), "{report}");
    for (more, town, about, code, says) in [
        ("", "frame(\"Town\", [html.text(name)])", about, "Y013", "/towns/Cusco/ and /towns/Lima/ have the title \"Town\", and so has every page of the kind Town."),
        ("", "frame(name, [])", "  About -> frame(\"Trips\", [])\n", "Y013", "/about/ and / have the title \"Trips\""),
        (", html.p([html.a(html.at(About, \"people\"), [html.text(\"Us\")])])", "frame(name, [])", about, "Y003", "The link leads to the part \"people\" of /about/, and that page has no part with this id."),
        ("", "case name\n    \"Lima\" -> frame(name, [])\n    _ -> panic as \"no town\"", about, "Y015", "The view stops in site.view"),
    ] {
        let dir = site(pages, &format!("{}  Town(name) -> {town}\n{about}", home(more)), &paths);
        let report = walked(dir.path(), &[]);
        let found = findings(&report);
        assert!(found.len() == 1 && found[0].0 == code && found[0].1.contains(says), "{report:#}");
    }
}

/// A link to a page that the view does not have, found on the way.
#[test]
fn a_link_that_leads_nowhere_is_a_finding() {
    let view = "  Home -> Ok(frame(\"Home\", [html.form(Find(\"\"), finding)]))\n  Find(\"\") -> Error(Nil)\n  Find(words) -> Ok(frame(words, []))\nfinding words = [html.input(words, \"Words\", []), html.submit([html.text(\"Find\")])]\n";
    let dir = site("Page = Home | Find(words String)\n", view, &["Home.path=/", "Find.path=/find/", "Find.state=words \"all\""]);
    let found = findings(&walked(dir.path(), &[]));
    assert!(found.len() == 1 && found[0].0 == "Y014" && found[0].1.starts_with("/ leads to /find/?words=, and somebody who has not signed in gets no page there"), "{found:?}");
}

/// The same with a link, on a site without a service: `aivk check` and `aivk judge` accept it.
#[test]
fn a_town_that_does_not_exist_is_found_on_the_way() {
    let view = "  Home -> Ok(frame(\"Home\", [html.p([html.a(Town(\"Atlantis\"), [html.text(\"Atlantis\")])])]))\n  Town(\"Lima\") -> Ok(frame(\"Lima\", []))\n  _ -> Error(Nil)\n";
    let dir = site("Page = Home | Town(name String)\n", view, &["Home.path=/", "Town.path=/towns/{name}/"]);
    for before in ["check", "judge"] {
        assert!(asked(dir.path(), &[before]).0);
    }
    let found = findings(&walked(dir.path(), &[]));
    assert!(found.len() == 1 && found[0].0 == "Y014" && found[0].1.starts_with("/ leads to /towns/Atlantis/"), "{found:?}");
}

/// Somebody who comes to such a page can only go back. It can depend on the person.
#[test]
fn a_page_without_a_way_out_is_a_finding() {
    let dir = site("Page = Home | About\n", "  Home -> frame(\"Home\", [html.p([html.a(About, [html.text(\"About\")])])])\n  About -> Html(lang: \"en\", title: \"About\", head: [], before: [], main: [html.h1([html.text(\"About\")]), html.p([html.a(About, [html.text(\"This page\")])])], after: [])\n", &["Home.path=/", "About.path=/about/"]);
    let found = findings(&walked(dir.path(), &[]));
    assert!(found.len() == 1 && found[0].0 == "Y017" && found[0].1.starts_with("/about/ has no link to another page, no form and no button for somebody who has not signed in"), "{found:?}");
}

/// One question for each item of a list is too much, and only a full service shows it.
#[test]
fn a_page_that_asks_too_often_is_a_finding() {
    let dir = service();
    let root = &dir.path().join("shop");
    let view = TASKS
        .replace("_ -> html.ul(map(items, row))", "_ -> html.ul([..map(items, asked), ..map(items, row), ..map(items, asked)])")
        .replace("row found task.Found", "asked found task.Found!Read<task> = case task.get(found.key)\n  Ok(own) -> html.li([html.text(\"Again \" <> own.value.title)])\n  Error(Nil) -> html.li([html.text(\"Gone\")])\nrow found task.Found");
    fs::write(root.join("src/site.aivl"), view).unwrap();
    let report = walked(root, &[]);
    let found = findings(&report);
    assert!(found.len() == 1 && found[0].0 == "Y015", "{report:#}");
    assert!(found[0].1.starts_with("The view asks the service more than 32 times for /desk/, so a member gets the page for a failure."), "{found:?}");
}

/// A list without an end takes nothing away from the other pages, and the walk says what it
/// left out. It never says that all is right then.
#[test]
fn a_limit_is_said_and_never_a_pass() {
    let view = "  Home -> frame(\"Home\", [html.p([html.a(Days(1), [html.text(\"Days\")])]), html.p([html.a(About, [html.text(\"About\")])])])\n  Days(from) -> frame(f\"Day $from:d\", [html.p([html.a(Days(from + 1), [html.text(\"The next day\")])])])\n  About -> frame(\"About\", [])\n";
    let dir = site("Page = Home | Days(from Int) | About\n", view, &["Home.path=/", "Days.path=/days/", "Days.state=from 1", "About.path=/about/"]);
    let (good, text) = asked(dir.path(), &["walk", "--limit", "30"]);
    assert!(good && !text.contains("OK"), "{text}");
    assert_eq!(text, "No finding in 30 pages of 3 kinds\nNot shown · 1 more address of Days past the limit of 30\n");
    let report = walked(dir.path(), &["--limit", "30"]);
    assert_eq!((&report["ok"], &report["complete"]), (&json!(true), &json!(false)));
    assert_eq!(report, walked(dir.path(), &["--limit", "30"]));
}

/// The form of a search goes out once as it stands and once for each other choice.
#[test]
fn a_search_shows_each_of_its_choices() {
    let view = "  Home -> frame(\"Home\", [html.form(Trips(sort: Date, open: False), choosing)])\n  Trips(sort, open) -> frame(title(sort, open), [])\nchoosing sort open = [html.select(sort, \"Sort\", [html.option(Date, \"Date\"), html.option(Price, \"Price\"), html.option(Name, \"Name\")], []), html.checkbox(open, \"Open\", []), html.submit([html.text(\"Show\")])]\ntitle sort open = case sort, open\n  Date, False -> \"By date\"\n  Date, True -> panic as \"open by date\"\n  Price, _ -> \"By price\"\n  Name, _ -> \"By name\"\n";
    let dir = site("Page = Home | Trips(sort Sort, open Bool)\nSort = Date | Price | Name\n", view, &["Home.path=/", "Trips.path=/trips/", "Trips.state=sort Date, open false"]);
    let report = walked(dir.path(), &[]);
    assert_eq!(report["pages"], 5, "{report:#}");
    let found = findings(&report);
    assert!(found.len() == 1 && found[0].1.contains("/trips/?open=true"), "{found:?}");
}

/// Each role gets what the form of access gives it, and nobody signs in or runs a database.
#[test]
fn each_person_walks_through_the_records_of_a_service() {
    let dir = service();
    let root = &dir.path().join("shop");
    let report = walked(root, &[]);
    assert_eq!((&report["ok"], &report["complete"]), (&json!(true), &json!(true)), "{report:#}");
    assert!(report["records"].as_u64().unwrap() > 20, "{report}");
    let count = |who: &str| report["people"][who].as_u64().unwrap();
    // Somebody who has not signed in sees the start and the page for signing in.
    assert_eq!(count("nobody"), 4);
    assert!(count("member") == count("owner") && count("editor") == count("owner") && count("owner") > 25, "{report}");

    // A fault that only a finished task has, and one that only a member sees.
    let site = root.join("src/site.aivl");
    for (from, to, says) in [
        ("\"It is done.\"", "panic as \"done\"", "The view stops in site.stated"),
        ("\"The notes are for the owner.\"", "panic as \"notes\"", "The view stops in site.noted"),
        ("  [] -> html.p([html.text(\"There are no tasks yet.\")])\n  _ -> html.ul", "  _ -> html.ul", "html.ul is empty"),
    ] {
        assert!(TASKS.contains(from));
        fs::write(&site, TASKS.replace(from, to)).unwrap();
        let found = findings(&walked(root, &[]));
        assert!(found.len() == 1 && found[0].1.contains(says), "{found:?}");
        if says.ends_with("noted") {
            assert!(found[0].1.contains("so a member gets the page for a failure"), "{found:?}");
        }
    }
    fs::write(&site, TASKS).unwrap();

    // With a public title everybody opens the page of each record, also the one of somebody
    // else, and nobody but the people of the service gets the list.
    projects::fill(root, "access/task", &["title=public"]);
    let stated = "stated status = case status\n  Open -> \"It is open.\"\n  Done -> \"It is done.\"\n";
    let shown = TASKS.replace(", html.p([html.text(stated(found.value.status))])", "").replace(stated, "");
    fs::write(&site, shown).unwrap();
    let report = walked(root, &[]);
    assert_eq!((&report["ok"], &report["complete"]), (&json!(true), &json!(true)), "{report:#}");
    let records = report["records"].as_u64().unwrap();
    assert_eq!(report["people"]["nobody"], 4 + records);
}

/// The walk names what no accepted record has, and a rule that accepts nothing.
#[test]
fn what_no_record_has_is_not_shown() {
    let dir = service();
    let root = &dir.path().join("shop");
    let rule = root.join("src/task.aivl");
    let old = fs::read_to_string(&rule).unwrap();
    let (_, rest) = old.split_once("\n\n").unwrap();
    fs::write(&rule, format!("main _ next Task _ =\n  next.title == \"\" -> Reject(\"empty\")\n  next.status == Done -> Reject(\"never\")\n  _ -> Commit\n\n{rest}")).unwrap();
    let report = walked(root, &[]);
    assert_eq!((&report["ok"], &report["complete"], &report["not_shown"]), (&json!(true), &json!(false), &json!(["no record with status Done"])), "{report:#}");
    fs::write(&rule, format!("main _ next Task _ =\n  next.title == \"a\" && next.title == \"b\" -> Commit\n  _ -> Reject(\"never\")\n\n{rest}")).unwrap();
    let report = walked(root, &[]);
    assert_eq!(report["complete"], false);
    assert_eq!(report["not_shown"][0], "One, to which no page leads", "{report:#}");
    assert_eq!(report["not_shown"][1], "no record at all, because the rule of the service accepted none");
}

#[test]
fn a_project_without_a_site_has_no_walk() {
    let dir = projects::example("hello");
    let (good, text) = asked(dir.path(), &["walk"]);
    assert!(!good && text.starts_with("Y010 · This project has no site"), "{text}");
}
