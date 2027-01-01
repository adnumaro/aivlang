#![cfg(all(feature = "server", unix))]
//! What a program tells somebody about a field that they may not read. `aivk walk` runs it in
//! stores that differ in that field (runtime/beam/twice.hrl). Each leak is planted into an example,
//! and the walk has to name it with everybody who learns something. An honest program that looks
//! like a leak gets no line. No test opens a socket or a database.
mod leaks;
mod projects;
use leaks::*;
use projects::{KIT, edit, fill};
use serde_json::json;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const SITE: &str = "src/site.aivl";
const NOTES: &str = "Members and editors of a task learn notes, which only its owner may read: ";
const CART: &str = "Y041 · Editors and the owner of the shop learn lines of a cart, which only its owner may read: order.place writes it into lines and total of an order.";
const ORDER: &str = "Y043 · An erasure leaves lines of a cart, which is about its owner: order.place writes it into lines and total of an order.";
const NOTED: &str = "[noted(found.value.notes), ..open(found)]";
const TOLD: &str = "\ntold notes = case notes\n  Ok(\"\") -> \"none\"\n  Ok(text) -> text\n  Error(Nil) -> \"hidden\"\n";

/// Another button beside the one that finishes a task.
fn button(root: &Path, does: &str, words: &str) {
    edit(root, SITE, FINISH, &format!("html.button({does}, \"{words}\"), {FINISH}"));
}

/// The rule of a task refuses for one more reason, and the page shows its words.
fn refuses(root: &Path, when: &str) {
    edit(root, "src/task.aivl", "  _ -> Commit\n", &format!("  {when}\n  _ -> Commit\n"));
    edit(root, SITE, "  _ -> html.refused(\"You may not do that.\")", "  Ok(text) -> html.refused(text)\n  _ -> html.refused(\"You may not do that.\")");
}

/// Tasks that change by operations of the program, of which `seen` is one more.
fn operated(root: &Path, seen: &str) {
    edit(root, "src/asks.aivl", "Finish(key task.Key, status Status)", "Finish(key task.Key) | Seen(key task.Key)");
    add(root, "src/domain.aivl", "\nEdit(title String, effort Int)\n");
    add(root, "src/task.aivl", &format!("\nedit old Task input Edit = Task(..old, title: input.title, effort: input.effort)\nfinish old Task = Task(..old, status: Done)\nseen old Task = {seen}\n"));
    edit(root, SITE, FINISH, "html.button(Finish(found.key), \"Finish this task\"), html.button(Seen(found.key), \"Mark as seen\")]");
    edit(root, SITE, "Finish(key: found.key, status: Done), \"Finish it\"", "Finish(found.key), \"Finish it\"");
    edit(root, SITE, "  Finish(..) -> html.done(page, \"Finished.\")", "  Finish(..) -> html.done(page, \"Finished.\")\n  Seen(..) -> html.done(page, \"Seen.\")");
    fill(root, "modules/task", &["exports=edit,estimate,finish,main,seen"]);
    fill(root, "web/tasks", &["update=edit task.edit, finish task.finish, seen task.seen"]);
    fill(root, "acts/asks", &["Change.does=task.edit", "Finish.does=task.finish", "Seen.does=task.seen"]);
}

/// What the shop tells was looked at by hand: an order is what its cart was, and the staff reads
/// it. It is about nobody, so it stays when whoever ordered is erased. Nothing in a run says whether a
/// program means what it tells, so the walk accepts it.
#[test]
fn the_examples_tell_what_they_are_meant_to() {
    for (name, wanted) in [("desk", &[][..]), ("tasks", &[]), ("blog", &[]), ("wiki", &[]), ("shop", &[CART, ORDER])] {
        let dir = projects::example(name);
        let report = report(dir.path(), None);
        assert_eq!((sentences(&report), &report["ok"]), (wanted.iter().map(|text| text.to_string()).collect(), &json!(true)), "{name}");
        // Their contracts say it already.
        assert_eq!(report["changed"], json!([]), "{name}");
    }
}

/// A form or a button that carries the field, a record chosen by it, a button that is there for
/// one text, and every address of another site that a page can hold.
#[test]
fn a_page_that_hands_a_field_on_is_told_with_everybody_who_learns_it() {
    let dir = desk();
    let root = dir.path();
    // Two acts one after the other: the first one keeps it with the owner, and the second one not.
    edit(root, "src/domain.aivl", "notes String)", "notes String, memo String)");
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), memo Result(String, Nil))");
    edit(root, "src/asks.aivl", "Finish(key task.Key, status Status)", "Finish(key task.Key, status Status) | Keep(key task.Key, memo String)");
    edit(root, SITE, "notes: _), adding)", "notes: _, memo: _), adding)");
    edit(root, SITE, "adding title effort _ notes = [", "adding title effort _ notes memo = [ui.input(memo, \"Memo\", []), ");
    edit(root, SITE, "  Finish(..) -> html.done(page, \"Finished.\")", "  Finish(..) -> html.done(page, \"Finished.\")\n  Keep(..) -> html.done(page, \"Kept.\")");
    fill(root, "acts/asks", &["Keep.does=task.change"]);
    fill(root, "pages/sitemap", &["img=https://pix.example,https://two.example"]);
    let change = |title: &str, effort: &str| format!("Change(key: found.key, title: {title}, effort: {effort})");
    button(root, "Keep(key: found.key, memo: told(found.value.notes))", "Keep a memo");
    button(root, &change("told(found.value.memo)", "found.value.effort"), "Publish the memo");
    button(root, &change("told(found.value.notes)", "found.value.effort"), "Mark as seen");
    button(root, &change("found.value.title", "hours(found.value.notes)"), "Plan it");
    edit(root, SITE, &format!("one found task.Found = found.value.title, {NOTED} |> frame"), "one found task.Found =\n  notes = found.value.notes\n  whole = found.value.title, [noted(notes), pixel(notes), switched(notes), looked(notes), led(notes), closing(found), ..open(found)] |> frame\n  Html(..whole, head: shared(notes))");
    edit(root, SITE, "[rows(page.items), more(page.next), ", "[rows(page.items), more(page.next), tidied(page.items), picked(page.items), ");
    let asked = |name: &str, site: &str, part: &str| format!("\n{name} notes = case html.url(\"https://{site}.example/p?n=\" <> told(notes))\n  Ok(address) -> {part}\n  Error(Nil) -> html.p(\"no address\")\n");
    add(root, SITE, &[
        TOLD,
        "\nhours notes = case notes\n  Ok(\"urgent\") -> 1\n  _ -> 8\n",
        &asked("pixel", "pix", "html.img(address, Decoration, [])"),
        &asked("looked", "look", "html.p(html.a(address, \"Look it up\"))"),
        "\nswitched notes = case notes\n  Ok(\"secret\") -> html.img(\"https://two.example/a.png\", Decoration, [])\n  _ -> html.img(\"https://two.example/b.png\", Decoration, [])\n",
        "\nled notes = case html.url(whose(notes) <> \"/p\")\n  Ok(address) -> html.p(html.a(address, \"Ask them\"))\n  Error(Nil) -> html.p(\"no address\")\nwhose notes = case notes\n  Ok(\"secret\") -> \"https://a.example\"\n  _ -> \"https://b.example\"\n",
        "\nshared notes = case html.url(\"https://card.example/p?n=\" <> told(notes))\n  Ok(address) -> [html.preview(address, Alt(\"The task\"))]\n  Error(Nil) -> []\n",
        "\nclosing found task.Found = case found.value.notes\n  Ok(\"paid\") -> html.button(Finish(key: found.key, status: Done), \"Close it\")\n  _ -> html.p(\"Not paid yet.\")\n",
        "\ntidied items = case items\n  [first, second, ..] -> html.button(Change(key: second.key, title: first.value.title, effort: second.value.effort), \"Tidy up\")\n  _ -> html.p(\"Nothing to tidy up.\")\n",
        "\npicked items = case items\n  [first, second, ..] -> html.button(Finish(key: chosen(first, second), status: Done), \"Pick one\")\n  _ -> html.p(\"Nothing to pick.\")\n",
        "\nchosen first task.Found second task.Found =\n  first.value.notes == Ok(\"secret\") -> first.key\n  _ -> second.key\n",
    ].concat());
    let site = |site: &str, how: &str| format!("\"https://{site}.example\" learns notes of a task, which only its owner may read: the page One puts it into {how}.");
    let mut wanted = vec![
        format!("Y040 · {}", site("pix", "the address of a picture, for which a browser asks by itself")),
        format!("Y040 · {}", site("two", "the address of a picture, for which a browser asks by itself")),
        format!("Y041 · {}", site("card", "the address of its preview, for which a program asks that shows a link to the page")),
        format!("Y041 · {}", site("look", "a link to that site")),
        "Y041 · Several sites, such as \"https://a.example\", learn notes of a task, which only its owner may read: the page One puts it into a link to them.".into(),
        format!("Y041 · {NOTES}the button \"Close it\" is there only for some values of it."),
        format!("Y041 · {NOTES}the button \"Mark as seen\" writes it into title."),
        format!("Y041 · {NOTES}the button \"Plan it\" writes it into effort."),
        "Y041 · Members and editors of a task learn memo, which only its owner may read: the button \"Publish the memo\" writes it into title.".into(),
        "Y041 · Members and editors of a task, and members and editors of another task without a role on this one, learn notes, which only its owner may read: it decides which task the button \"Pick one\" changes.".into(),
        "Y041 · Members and editors of another task without a role on this one learn title of a task, which only its members, editors and owner may read: the button \"Tidy up\" writes it into title of another task.".into(),
        // A member of the first task who owns the second one can press it.
        "Y043 · An erasure leaves title of a task, which is about its owner: the button \"Tidy up\" writes it into title of another task.".into(),
    ];
    wanted.sort();
    let mut found = told(root);
    found.sort();
    assert_eq!(found, wanted);
}

/// A part of a page that the comparison does not know can hold an address too.
#[test]
fn an_address_in_a_part_that_nobody_knows_is_a_link() {
    let dir = desk();
    let root = dir.path();
    edit(root, SITE, NOTED, "[noted(found.value.notes), looked(found.value.notes), ..open(found)]");
    add(root, SITE, &format!("{TOLD}\nlooked notes = case html.url(\"https://look.example/p?n=\" <> told(notes))\n  Ok(address) -> html.p(html.a(address, \"Look it up\"))\n  Error(Nil) -> html.p(\"no address\")\n"));
    let tools = faulty(&root.join("tools"), &[("twice_nodes({anchor, ", "twice_nodes({unknown, ")], "");
    let report = report(root, Some(&tools));
    assert_eq!(sentences(&report), ["Y041 · \"https://look.example\" learns notes of a task, which only its owner may read: the page One puts it into a link to that site."]);
}

/// Pages that are made side by side leave behind what they would have left one after the other. If
/// each of them has stopped there, all of them come again one by one, and the walk says the same.
#[test]
fn pages_side_by_side_say_what_they_say_one_by_one() {
    let walked = |faults: &[(&str, &str)]| {
        let dir = desk();
        let root = dir.path();
        button(root, "Change(key: found.key, title: told(found.value.notes), effort: found.value.effort)", "Mark as seen");
        edit(root, SITE, FINISH, "ending(found)]");
        edit(root, SITE, "html.button(Finish(key: found.key, status: Done), \"Finish it\")", "ending(found)");
        add(root, SITE, &format!("{TOLD}\nending found task.Found =\n  found.value.effort > 8 -> html.p(\"Too long to finish it here.\")\n  _ -> html.button(Finish(key: found.key, status: Done), \"Finish this task\")\n"));
        report(root, Some(&faulty(&root.join("tools"), faults, "")))
    };
    let beside = walked(&[]);
    assert_eq!(walked(&[("Answer = walk_made(Address, Records, Person),", "Answer = {failed, Address, <<>>, [<<\"time\">>]},")]), beside);
    let found = sentences(&beside);
    assert!(found.len() == 2 && found[0].starts_with("Y018 · No page offers ") && found[1].starts_with("Y041 · "), "{found:?}");
}

/// An operation of the program that is stopped beside nine others has enough time alone. Taken for
/// a refusal it would hide that the service does what no page offers.
#[test]
fn an_operation_that_stops_beside_others_runs_again_alone() {
    let walked = |faults: &[(&str, &str)], more: &str| {
        let dir = desk();
        let root = dir.path();
        operated(root, "Task(..old, effort: old.effort + 1)");
        edit(root, SITE, "html.button(Seen(found.key), \"Mark as seen\")]", "seeing(found)]");
        add(root, SITE, "\nseeing found task.Found =\n  found.value.effort > 8 -> html.p(\"Too long to see it here.\")\n  _ -> html.button(Seen(found.key), \"Mark as seen\")\n");
        report(root, Some(&faulty(&root.join("tools"), faults, more)))
    };
    let alone = walked(&[], "");
    let stopped = walked(
        &[("    Result = people_alone(fun() ->", "    Result = first({Kind, Name, maps:with([<<\"key\">>, <<\"role\">>], Ctx)}, fun() ->")],
        "\nfirst(Own, Run) ->\n    case persistent_term:get({first, Own}, new) of\n        new -> persistent_term:put({first, Own}, seen), failed;\n        seen -> people_alone(Run)\n    end.\n",
    );
    assert_eq!(stopped, alone);
    let found = sentences(&alone);
    assert!(found.len() == 1 && found[0].starts_with("Y018 · No page offers ") && found[0].contains(" Seen with effort "), "{found:?}");
}

/// A loop that never comes to its end stops after a second. The comparison does not wait for it in
/// each of its stores, so the walk ends, names the page and says what it has not seen.
#[test]
fn an_operation_that_never_ends_does_not_hold_the_walk() {
    let dir = desk();
    let root = dir.path();
    operated(root, "Task(..old, effort: until(old.effort))");
    add(root, "src/task.aivl", "\nuntil n Int =\n  n <= 8 -> n\n  _ -> until(n + 1)\n");
    let start = std::time::Instant::now();
    let report = report(root, None);
    assert!(start.elapsed().as_secs() < 100, "{:?}", start.elapsed());
    assert!(sentences(&report)[0].starts_with("Y015 · The view takes more than a second for /desk/r0"), "{report}");
    assert!(report["not_shown"][0].as_str().unwrap().starts_with("who learns a field or what keeps a copy of it where something had no time left"), "{report}");
}

/// The same for the rule, which the walk asks for every record that it makes. Whoever checks the
/// program hears which function it is.
#[test]
fn a_rule_that_never_ends_does_not_hold_a_check() {
    let dir = desk();
    let root = dir.path();
    edit(root, "src/task.aivl", "next.effort <= 0", "until(next.effort) <= 0");
    add(root, "src/task.aivl", "\nuntil n Int =\n  n <= 1 -> n\n  _ -> until(n + 1)\n");
    let start = std::time::Instant::now();
    let out = Command::new(KIT).args(["check", "--json"]).current_dir(root).output().unwrap();
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings = info["judged"]["findings"].as_array().unwrap();
    let named = |one: &&serde_json::Value| one["message"].as_str().unwrap().starts_with("task.main did not come to its end in a second, three times in a row.");
    assert!(!out.status.success() && findings.iter().filter(named).count() == 1, "{info:#}");
    // Who learns a field stays as the contracts have it, because nobody knows.
    let report = report(root, None);
    assert!(sentences(&report).iter().any(|one| one.starts_with("Y015 · task.main did not")) && report["changed"] == json!([]), "{report}");
}

/// What is wrong on a page does not hold a program back. Whoever sends it out reads the first finding
/// of each kind and how many there are, and a program gets all of them. A class counts on a page only
/// if that page loads its stylesheet, so a check and this walk have to know the stylesheets too.
#[test]
fn a_program_that_goes_out_says_what_is_wrong_on_its_pages() {
    let dir = desk();
    let root = dir.path();
    unloaded(root);
    let out = tempfile::tempdir().unwrap();
    let (good, said) = bundle(root, &out.path().join("text"), None);
    assert!(good && said.lines().filter(|line| line.starts_with("H009 · ")).count() == 1, "{said}");
    assert!(said.contains("\n2 findings on the pages of this program · H009 2 · aivk walk shows all of them.\n"), "{said}");
    let mut kit = aivlang::beam_command(KIT, &[]);
    let told = kit.arg("bundle").arg(root).arg("--json").arg("--out").arg(out.path().join("json")).env("AIV_PRIVATE_TERMS", "none").output().unwrap();
    let info: serde_json::Value = serde_json::from_slice(&told.stdout).unwrap_or_else(|_| panic!("{told:?}"));
    let found = info["findings"].as_array().unwrap();
    assert!(told.status.success() && info["ok"] == true && found.len() == 2 && found.iter().all(|one| one["code"] == "H009"), "{info:#}");
    // The author hears of it before.
    let checked = Command::new(KIT).args(["check", "--json"]).current_dir(root).output().unwrap();
    let info: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert!(!checked.status.success() && info["judged"]["findings"].as_array().unwrap().iter().filter(|one| one["code"] == "H009").count() == 2, "{info:#}");
}

/// A menu and a dialog open without an act, so what somebody presses is the button in them, and
/// the line has its words and not those of the button that opens them.
#[test]
fn a_button_in_a_menu_is_told_with_its_own_words() {
    let dir = desk();
    let root = dir.path();
    let change = |title: &str, effort: &str, words: &str| format!("html.button(Change(key: found.key, title: {title}, effort: {effort}), \"{words}\")");
    let marked = change("told(found.value.notes)", "found.value.effort", "Mark as seen");
    let planned = change("found.value.title", "hours(found.value.notes)", "Plan it");
    edit(root, SITE, "\"Change it\"), finishing(found)]", &format!("\"Change it\"), {marked}, finishing(found)]"));
    edit(root, SITE, "[warning, html.close(\"Not yet\"), finish]", &format!("[warning, html.close(\"Not yet\"), finish, {planned}]"));
    add(root, SITE, &format!("{TOLD}\nhours notes = case notes\n  Ok(\"urgent\") -> 1\n  _ -> 8\n"));
    let mut found = told(root);
    found.sort();
    assert_eq!(found, [format!("Y041 · {NOTES}the button \"Mark as seen\" writes it into title."), format!("Y041 · {NOTES}the button \"Plan it\" writes it into effort.")]);
}

/// The desk with one more part on the page of a task, and the functions of that part.
fn with_part(part: &str, more: &str) -> TempDir {
    let dir = desk();
    edit(dir.path(), SITE, FINISH, &format!("{part}, {FINISH}"));
    let used = if format!("{part}{more}").contains("told(") { TOLD } else { "" };
    add(dir.path(), SITE, &format!("{used}\n{more}\n"));
    dir
}

/// A button that is out of use for most notes is there only for the others, in all three ways to
/// send an act. The second choice of a form is always there and does not stand for the first one.
#[test]
fn a_button_out_of_use_counts_as_none() {
    let inside = "[html.disabled(notes != Ok(\"paid\")), html.text(\"Close it\")]";
    for (part, more) in [
        ("closing(found.key, found.value.notes)", format!("closing key notes = html.button(Finish(key, status: Done), {inside})")),
        ("html.form(Finish(key: found.key, status: Done), closing(found.value.notes))", format!("closing _ _ notes = [html.submit({inside})]")),
        ("html.form(Finish(key: found.key, status: _), closing(found.value.notes))", format!("closing _ status notes = [html.choose(status, Done, {inside}), html.choose(status, Open, \"Keep it open\")]")),
    ] {
        let dir = with_part(part, &more);
        assert_eq!(told(dir.path()), [format!("Y041 · {NOTES}the button \"Close it\" is there only for some values of it.")], "{more}");
    }
}

/// A button with an icon alone has the words of its label. While it is out of use, nobody sends
/// what it would write.
#[test]
fn a_button_with_an_icon_is_told_by_its_label() {
    let form = |effort: &str| format!("html.div([html.id(\"marks\"), html.form(Change(key: found.key, title: told(found.value.notes), effort: {effort}), marking)])");
    for off in ["False", "True"] {
        let inside = format!("[html.disabled({off}), html.label(\"Mark as seen\"), html.svg(16, 16, Decoration, [html.shape(\"M3 9h10\")])]");
        for (part, more) in [
            ("marking(found)".to_owned(), format!("marking found task.Found = html.button(Change(key: found.key, title: told(found.value.notes), effort: found.value.effort), {inside})")),
            (form("found.value.effort"), format!("marking _ _ _ = [html.submit({inside})]")),
            (form("_"), format!("marking _ _ effort = [html.choose(effort, 5, {inside})]")),
        ] {
            let dir = with_part(&part, &more);
            let wanted: Vec<_> = (off == "False").then(|| format!("Y041 · {NOTES}the button \"Mark as seen\" writes it into title.")).into_iter().collect();
            assert_eq!(told(dir.path()), wanted, "{more}");
        }
    }
}

/// The value of a choice comes from the notes, for a field that is always there and for one that can
/// be missing.
#[test]
fn a_choice_that_carries_the_field_is_told() {
    let form = |asks: &str| format!("html.div([html.id(\"marks\"), html.form({asks}, choosing(urgent(found.value.notes)))])");
    let more = |urgent: &str, other: &str, row: &str| format!("urgent notes = case notes\n  Ok(\"urgent\") -> {urgent}\n  _ -> {other}\nchoosing {row}, \"Take it\")]");
    let wanted = |into: &str| [format!("Y041 · {NOTES}the button \"Take it\" writes it into {into}.")];
    let dir = with_part(&form("Change(key: found.key, title: found.value.title, effort: _)"), &more("1", "8", "_ _ effort hours = [html.choose(effort, hours"));
    assert_eq!(told(dir.path()), wanted("effort"));

    let dir = with_part(&form("Keep(key: found.key, mark: _)"), &more("Done", "Open", "_ mark status = [html.choose(mark, Open, \"Mark it open\"), html.choose(mark, Done, \"Mark it done\"), html.choose(mark, status"));
    let root = dir.path();
    edit(root, "src/domain.aivl", "notes String)", "notes String, mark Result(Status, Nil))");
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), mark Result(Status, Nil))");
    edit(root, "src/asks.aivl", "Finish(key task.Key, status Status)", "Finish(key task.Key, status Status) | Keep(key task.Key, mark Result(Status, Nil))");
    edit(root, SITE, "notes: _), adding)", "notes: _, mark: Error(Nil)), adding)");
    edit(root, SITE, "adding title effort _ notes = [", "adding title effort _ notes _ = [");
    edit(root, SITE, "  Finish(..) -> html.done(page, \"Finished.\")", "  Finish(..) -> html.done(page, \"Finished.\")\n  Keep(..) -> html.done(page, \"Kept.\")");
    fill(root, "acts/asks", &["Keep.does=task.change"]);
    fill(root, "access/task", &["mark=member"]);
    assert_eq!(told(root), wanted("mark"));
}

/// Whoever chooses sees the words of a choice and not its value. So a choice in a list and one in a group
/// carry a field as a button does. The place of a choice says nothing: a value that every store offers, or a
/// list that is only shorter, is no copy.
#[test]
fn the_value_of_a_choice_is_told() {
    let form = "html.div([html.id(\"marks\"), html.form(Change(key: found.key, title: _, effort: found.value.effort), choosing(found))])";
    let more = |rows: &str| format!("choosing _ title _ found task.Found = [{rows}, html.submit(\"Set it\")]\nwords found task.Found = told(found.value.notes)\n");
    let wanted = [format!("Y041 · {NOTES}the button \"Set it\" writes it into title.")];
    for rows in [
        "ui.select(title, \"Which one\", [html.option(\"Other\", \"Other\"), html.option(words(found), \"Keep it\")], [])",
        "ui.radios(title, \"Which one\", [html.choice(\"Other\", \"Other\"), html.choice(words(found), \"Keep it\")], [])",
    ] {
        let report = report(with_part(form, &more(rows)).path(), None);
        assert_eq!(sentences(&report), wanted, "{rows}");
        let message = report["notices"][0]["message"].as_str().unwrap();
        assert!(message.contains(" · when they choose \"Keep it\""), "{message}");
    }
    let short = format!("{}several notes = case notes\n  Ok(\"paid\") -> [html.option(\"Two\", \"Two\"), html.option(\"Three\", \"Three\")]\n  _ -> [html.option(\"One\", \"One\"), html.option(\"Two\", \"Two\"), html.option(\"Three\", \"Three\")]\n", more("ui.select(title, \"Which one\", several(found.value.notes), [])"));
    for quiet in [
        &*more("ui.select(title, \"Which one\", [html.option(\"One\", \"One\"), html.option(\"Two\", \"Two\")], [])"),
        &more("ui.radios(title, \"Which one\", [html.choice(\"One\", \"One\"), html.choice(\"Two\", \"Two\")], [])"),
        // Whoever reads the new title could read the old one too.
        &more("ui.select(title, \"Which one\", [html.option(\"Other\", \"Other\"), html.option(\"The \" <> found.value.title, \"Keep it\")], [])"),
        &short,
    ] {
        assert_eq!(told(with_part(form, quiet).path()), [""; 0], "{quiet}");
    }
}

/// Add tags that a member can read and a button that sets them.
fn tagging(form: &str, more: &str, fields: &str) -> TempDir {
    let dir = with_part(form, more);
    let root = dir.path();
    edit(root, "src/domain.aivl", "notes String)", "notes String, tags List(String))");
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), tags List(String))");
    edit(root, "src/asks.aivl", "Finish(key task.Key, status Status)", &format!("Finish(key task.Key, status Status) | Tag(key task.Key, {fields})"));
    edit(root, SITE, "notes: _), adding)", "notes: _, tags: []), adding)");
    edit(root, SITE, "adding title effort _ notes = [", "adding title effort _ notes _ = [");
    edit(root, SITE, "  Finish(..) -> html.done(page, \"Finished.\")", "  Finish(..) -> html.done(page, \"Finished.\")\n  Tag(..) -> html.done(page, \"Tagged.\")");
    fill(root, "acts/asks", &["Tag.does=task.change"]);
    fill(root, "access/task", &["tags=member"]);
    dir
}

/// A checked box submits a list with one item. The words of the box stay the same even when the
/// value of that item changes. Members can already read the title, but only the owner reads notes.
#[test]
fn a_checkbox_choice_reports_the_value_that_only_the_owner_could_read() {
    let form = "html.div([html.id(\"marks\"), html.form(Tag(key: found.key, tags: _), tagging(found))])";
    for (value, restricted) in [("told(found.value.notes)", true), ("found.value.title", false)] {
        let more = format!(
            "tagging _ tags found task.Found = [ui.checkboxes(tags, \"Tags\", [html.choice(\"Other\", \"Other\"), html.choice({value}, \"Keep it\")], []), html.submit(\"Set tags\")]"
        );
        let dir = tagging(form, &more, "tags List(String)");
        let result = report(dir.path(), None);
        assert_eq!(result["ok"], true, "{result}");
        if restricted {
            assert_eq!(sentences(&result), [format!("Y041 · {NOTES}the button \"Set tags\" writes it into tags.")]);
            let message = result["notices"][0]["message"].as_str().unwrap();
            assert!(message.contains(" · when they choose \"Keep it\""), "{message}");
        } else {
            assert_eq!(sentences(&result), [""; 0], "{result}");
        }
    }
}

/// Only the inner group offers the value from notes. It can change the tags but never the title.
#[test]
fn a_choice_belongs_to_the_nearest_group() {
    let dir = tagging(
        r#"html.div([html.id("marks"), html.form(Tag(key: found.key, title: _, tags: _), tagging(found))])"#,
        r#"tagging _ title tags found task.Found =
  inner = ui.checkboxes(tags, "Tags", [html.choice("Other", "Other"), html.choice(told(found.value.notes), "Keep it")], [])
  outer = html.radios(title, "Title", [html.label_for(title, []), html.choice("One", "One"), inner, html.choice("Two", "Two")], [])
  [outer, html.submit("Set both")]"#,
        "title String, tags List(String)",
    );
    let result = report(dir.path(), None);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(sentences(&result), [format!("Y041 · {NOTES}the button \"Set both\" writes it into tags.")], "{result}");
}

/// Such a value stays after an erasure too, if it is about somebody and the field in which it is stored is
/// about nobody.
#[test]
fn the_value_of_a_choice_stays_after_an_erasure() {
    for (value, stays) in [("phoned(found.value.phone)", true), ("\"called\"", false)] {
        let dir = projects::example("practice");
        let root = dir.path();
        fs::write(root.join("src/asks.aivl"), "Act = Mark(key bill.Key, remark Result(String, Nil))\n").unwrap();
        edit(root, SITE, "One(found.key), f\"Bill $place:d, $rest\" |> html.a html.li", "html.li([html.a(One(found.key), f\"Bill $place:d, $rest\"), html.form(Mark(key: found.key, remark: _), marking(found))])");
        add(root, SITE, &format!("\nmarking _ remark found bill.Found = [ui.select(remark, \"Remark\", [html.option(\"none\", \"None\"), html.option({value}, \"The phone\")], []), html.submit(\"Mark it\")]\nphoned phone = case phone\n  Ok(Ok(text)) -> text\n  _ -> \"nothing\"\ndone _ _ page = html.done(page, \"Marked.\")\nrefused _ _ _ = html.refused(\"You may not do that.\")\nsay trouble _ = case trouble\n  Empty -> \"Fill this in.\"\n  NoNumber -> \"Write a number.\"\n  NoDay -> \"Write a day.\"\n  NoChoice -> \"Choose one.\"\n  Stale -> \"Look again.\"\n  SentBefore -> \"Sent before.\"\n  Unknown -> \"Nobody knows.\"\n"));
        fill(root, "modules/asks", &["exports=none", "imports=aiv/store/bill"]);
        fill(root, "modules/site", &["exports+=done,refused,say", "imports+=asks"]);
        fill(root, "access/bill", &["remark.about=nobody"]);
        fill(root, "acts/asks", &["done=site.done", "refused=site.refused", "say=site.say", "Mark.does=bill.change"]);
        fill(root, "web/diaries", &["update=none"]);
        let said = told(root);
        let kept = "Y043 · An erasure leaves phone of a bill, which is about its owner: the button \"Mark it\" writes it into remark of a bill.";
        assert_eq!(said.iter().any(|one| one == kept), stays, "{said:#?}");
    }
}

/// The walk compares two pages of each shape, and the first tasks are all short ones. A form is in
/// each page, so only its button tells the pages apart on which somebody can send it.
#[test]
fn a_form_is_compared_where_its_button_works() {
    let part = "html.div([html.id(\"marks\"), html.form(Change(key: found.key, title: told(found.value.notes), effort: found.value.effort), marking(found.value.effort))])";
    let dir = with_part(part, "marking _ _ _ hours = [html.submit([html.disabled(hours < 9), html.text(\"Mark as seen\")])]");
    assert_eq!(told(dir.path()), [format!("Y041 · {NOTES}the button \"Mark as seen\" writes it into title.")]);
}

/// A browser asks for the picture in a button too, also while the button is out of use.
#[test]
fn a_picture_in_a_button_tells_its_site() {
    for off in ["False", "True"] {
        let dir = with_part("badge(found.key, found.value.notes)", &format!("badge key notes = case html.url(\"https://map.example/at?place=\" <> told(notes))\n  Ok(address) -> html.button(Finish(key, status: Done), [html.disabled({off}), html.img(address, Alt(\"Close it\"), [])])\n  Error(Nil) -> html.p(\"no address\")"));
        fill(dir.path(), "pages/sitemap", &["img=https://map.example"]);
        let mut found = told(dir.path());
        found.sort();
        // Only the page of an open task has the button, so the site learns that too.
        let open = MAP.replace("notes", "status").replace("its owner", "its members, editors and owner");
        assert_eq!(found, [format!("Y040 · {MAP}"), format!("Y040 · {open}")], "{off}");
    }
}

/// The parts of a field hold pictures and links as any other part does: the label, the hint, the
/// error and each choice. The error of a field is not on the page before somebody sends the form.
#[test]
fn what_the_parts_of_a_field_hold_tells_its_site() {
    let form = "html.div([html.id(\"marks\"), html.form(Finish(key: found.key, status: _), marking(found.value.notes))])";
    let parts = [
        "html.label_for(status, seen(notes))",
        "html.hint_for(status, [seen(notes)])",
        "html.error_for(status, seen(notes))",
        "html.choice(Done, [seen(notes), html.text(\"Done\")])",
    ];
    for part in parts {
        let more = format!(
            "marking _ status notes = [html.radios(status, \"What is it\", [{part}, html.choice(Open, \"Open\")], html.hint(\"Ask the owner\")), html.submit(\"Set it\")]\nseen notes = case html.url(\"https://map.example/at?place=\" <> told(notes))\n  Ok(address) -> html.img(address, Decoration, [])\n  Error(Nil) -> html.text(\"-\")"
        );
        let dir = with_part(form, &more);
        fill(dir.path(), "pages/sitemap", &["img=https://map.example"]);
        let found = told(dir.path());
        assert!(found.contains(&format!("Y040 · {MAP}")), "{part}\n{found:#?}");
        // The same address as a link, which a person follows.
        if part.starts_with("html.hint_for") {
            let dir = with_part(form, &more.replace("html.img(address, Decoration, [])", "html.a(address, \"Look\")"));
            let link = "Y041 · \"https://map.example\" learns notes of a task, which only its owner may read: the page One puts it into a link to that site.";
            let found = told(dir.path());
            assert!(found.iter().any(|one| one == link), "{found:#?}");
        }
    }
}

/// Of two controls of aiv/ui, the finding names the one that carries the field, by its place in the
/// source of the program.
#[test]
fn a_control_of_the_base_is_told_with_its_own_place() {
    let form = |name: &str, notes: &str| format!("html.div([html.id(\"{name}\"), html.form(Finish(key: found.key, status: _), {name}(sent({notes})))])");
    let forms = [form("first", "Error(Nil)"), form("second", "found.value.notes")].join(", ");
    let row = |name: &str, to: &str| format!("  {name} = ui.radios(status, \"What is it\", html.choice(Done, html.img({to}, Alt(\"Done\"), [])), [])\n");
    let more = format!(
        "first _ status to =\n{}  [one, html.submit(\"Set the first\")]\nsecond _ status to =\n{}  [two, html.submit(\"Set the second\")]\nsent notes = case html.url(\"https://map.example/at?place=\" <> told(notes))\n  Ok(address) -> address\n  Error(Nil) -> html.fragment(\"none\")",
        row("one", "to"),
        row("two", "to")
    );
    let dir = with_part(&forms, &more);
    fill(dir.path(), "pages/sitemap", &["img=https://map.example"]);
    let report = report(dir.path(), None);
    let all = report["notices"].as_array().unwrap();
    let one = all.iter().find(|one| one["message"].as_str().unwrap().starts_with(MAP)).unwrap_or_else(|| panic!("{report:#}"));
    let source = fs::read_to_string(dir.path().join(SITE)).unwrap();
    let line = 1 + source.lines().position(|line| line.starts_with("  two = ")).unwrap();
    assert_eq!((&one["file"], &one["line"]), (&json!(SITE), &json!(line)), "{one:#}");
}

/// A rule tells whoever sees the task that it refuses, and whoever asks what its words say. The
/// yes or no and the amount are two things, and somebody can want only one of them.
#[test]
fn a_rule_tells_by_what_it_refuses_and_by_its_words() {
    let decides = format!("Y041 · {NOTES}it decides whether the rule of task refuses.");
    let words = "Y041 · Editors of a task learn notes, which only its owner may read: the rule of task says it in the answer to whoever asks.".to_owned();
    let guess = "Y041 · Editors of a task learn notes, which only its owner may read: it decides whether the rule of task refuses.".to_owned();
    let dir = desk();
    edit(dir.path(), "src/task.aivl", "Ok(old) -> old.status == Open", "Ok(old) -> old.status == Open && old.notes == \"paid\"");
    assert_eq!(told(dir.path()), [decides.clone()]);
    for (when, wanted) in [
        ("next.effort > 40 -> Reject(\"too long for \" <> next.notes)", vec![words.clone()]),
        ("next.status == Done && next.notes != \"\" -> Reject(\"waits for \" <> next.notes)", vec![words, decides]),
        ("next.title == next.notes -> Reject(\"same\")", vec![guess]),
    ] {
        let dir = edited();
        refuses(dir.path(), when);
        assert_eq!(told(dir.path()), wanted, "{when}");
    }
}

/// An operation reads whole records, also what the person may not read of them.
#[test]
fn an_operation_tells_what_it_copies_and_what_it_refuses() {
    let dir = desk();
    operated(dir.path(), "Task(..old, title: old.notes)");
    assert_eq!(told(dir.path()), [format!("Y041 · {NOTES}task.seen writes it into title.")]);
    let dir = edited();
    operated(dir.path(), "case old.notes\n  \"\" -> Error(\"empty\")\n  _ -> Ok(Task(..old, effort: old.effort + 1))");
    assert_eq!(told(dir.path()), ["Y041 · Editors of a task learn notes, which only its owner may read: it decides whether task.seen refuses."]);
}

/// Three ways of the cost of a product, which only the staff may read, beside a name that
/// everybody reads and that may go into the address of a picture.
#[test]
fn a_shop_tells_what_a_product_costs() {
    let dir = projects::example("shop");
    let root = dir.path();
    fill(root, "pages/sitemap", &["img=https://pix.example"]);
    edit(root, "src/order.aivl", "Ok(Product(name, price, sale: Selling, ..)) -> Bought(product: line.product, name, count: line.count, price)", "Ok(Product(name, cost, sale: Selling, ..)) -> Bought(product: line.product, name, count: line.count, price: cost + 1)");
    edit(root, "src/cart.aivl", "  _ -> Ok(Cart(", "  product.cost > product.price -> Error(\"no_profit\")\n  _ -> Ok(Cart(");
    edit(root, SITE, "found.value.name, [price, taking(found.key), form] |> frame", "set = html.button(Reprice(key: found.key, price: priced(found.value.cost), sale: found.value.sale), \"Price from cost\")\n  found.value.name, [shown(found.value.name), price, taking(found.key), form, set] |> frame");
    add(root, SITE, "\npriced cost = case cost\n  Ok(amount) -> amount + 10\n  Error(Nil) -> 1\nshown name = case html.url(\"https://pix.example/p?n=\" <> name)\n  Ok(address) -> html.img(address, Decoration, [])\n  Error(Nil) -> html.p(\"no picture\")\n");
    let cost = |who: &str, how: &str| format!("Y041 · {who} cost of a product, which only editors and the owner of the shop may read: {how}.");
    let mut found = told(root);
    found.sort();
    assert_eq!(found, [
        CART.into(),
        cost("Everybody learns", "the button \"Price from cost\" writes it into price"),
        cost("Everybody who has signed in learns", "it decides whether cart.put refuses a change of a cart"),
        cost("The owner of the order, and editors and the owner of another shop, learn", "order.place writes it into lines and total of an order"),
        ORDER.into(),
    ]);
    // Whoever orders hears that something is sold at a loss, because then there is no order.
    let dir = projects::example("shop");
    edit(dir.path(), "src/order.aivl", "Ok(Product(name, price, sale: Selling, ..)) -> Bought(product: line.product, name, count: line.count, price)", "Ok(Product(name, price, cost, sale: Selling, ..)) -> Bought(product: line.product, name, count: line.count, price: fair(price, cost))");
    add(dir.path(), "src/order.aivl", "fair price cost =\n  cost > price -> 0\n  _ -> price\n");
    assert_eq!(told(dir.path()), [CART.into(), cost("Everybody who has signed in learns", "it decides whether order.place refuses an order"), ORDER.into()]);
}

/// The title of a draft goes into a field that everybody reads, and a service without pages.
#[test]
fn a_draft_and_a_service_without_pages_tell_too() {
    let dir = projects::example("blog");
    let root = dir.path();
    edit(root, "src/asks.aivl", "Hide(key post.Key, status Status)", "Hide(key post.Key, status Status) | Call(key blog.Key, name String)");
    edit(root, SITE, "  Hide(..) -> html.done(page, \"Only the authors see it now.\")", "  Hide(..) -> html.done(page, \"Only the authors see it now.\")\n  Call(..) -> html.done(page, \"The blog has a new name.\")");
    edit(root, SITE, "one found post.Found comments =", "one!Read<blog> found post.Found comments =");
    edit(root, SITE, "said(comments), say] |> frame", "said(comments), say, called(blog.get(place), found.value.title)] |> frame");
    add(root, SITE, "\ncalled above title = case above\n  Ok(blog.Found(key, ..)) -> html.button(Call(key, name: title), \"Name the blog after it\")\n  Error(Nil) -> html.p(\"No blog.\")\n");
    fill(root, "acts/asks", &["Call.does=blog.change"]);
    assert_eq!(told(root), ["Y041 · Everybody learns title of a post, which only members, editors and the owner of the blog may read until everybody may see it: the button \"Name the blog after it\" writes it into name of a blog."]);
    let dir = projects::example("tasks");
    edit(dir.path(), "src/task.aivl", "next == Task(..old, status: Done)", "old.notes == \"paid\"");
    assert_eq!(told(dir.path()), [format!("Y041 · {NOTES}it decides whether the rule of task refuses.")]);
}

/// A form publishes a record by its state, and only some people may read the state. A visitor who sees
/// the record knows that it is published, because the form wants that, so nobody is at fault. What a
/// visitor may not read of a published record stays a secret.
#[test]
fn a_state_that_publishes_a_record_is_no_fault() {
    // The pages of the first program have other faults, which are not looked at here.
    let learned = |root: &Path| told(root).into_iter().filter(|one| one.starts_with("Y04")).collect::<Vec<_>>();
    let dir = projects::example("tasks");
    projects::published(dir.path());
    assert_eq!(learned(dir.path()), [""; 0]);

    let dir = projects::example("blog");
    let root = dir.path();
    fill(root, "access/post", &["status=member"]);
    for (from, to) in [
        ("  Draft -> \", a draft\"\n  Published -> \"\"", "  Ok(Draft) -> \", a draft\"\n  _ -> \"\""),
        ("  Draft -> html.button(Publish(", "  Ok(Draft) -> html.button(Publish("),
        ("  Published -> html.button(Hide(", "  Ok(Published) -> html.button(Hide("),
        ("\"Take it back\")\n", "\"Take it back\")\n  Error(Nil) -> html.text(\"\")\n"),
    ] {
        edit(root, SITE, from, to);
    }
    assert_eq!(learned(root), [""; 0]);
}

/// Many fields and many texts, of which only the last one matters.
#[test]
fn the_tenth_text_among_sixteen_fields_is_found() {
    let own = "Y041 · Members and editors of a task learn x05, which only its owner may read: ";
    let dir = wide();
    edit(dir.path(), SITE, FINISH, &change("marked(found.value.x05)"));
    add(dir.path(), SITE, &tenth("marked", &|text| format!("Ok(\"{text}\")"), "\"Marked\"", "\"Not marked\""));
    assert_eq!(told(dir.path()), [format!("{own}the button \"Mark it\" writes it into title.")]);
    let dir = wide();
    edit(dir.path(), "src/task.aivl", "Ok(old) -> old.status == Open", "Ok(old) -> old.status == Open && letter(old.x05)");
    add(dir.path(), "src/task.aivl", &tenth("letter", &|text| format!("\"{text}\""), "True", "False"));
    assert_eq!(told(dir.path()), [format!("{own}it decides whether the rule of task refuses.")]);
}

/// Known limits. If one of them gets a line some day, the guide has to change with it.
#[test]
fn a_text_that_no_record_has_and_two_fields_at_once_go_by() {
    let dir = desk();
    button(dir.path(), "Change(key: found.key, title: found.value.title, effort: hours(found.value.notes))", "Plan it");
    add(dir.path(), SITE, "\nhours notes = case notes\n  Ok(text) -> long(text.matches(text, \"^PO-[0-9]{6}$\"))\n  _ -> 8\nlong fits = case fits\n  True -> 1\n  False -> 8\n");
    fill(dir.path(), "modules/site", &["imports=aiv/html,aiv/store/task,aiv/text,asks,domain,sitemap"]);
    assert_eq!(told(dir.path()), [""; 0]);
    let dir = wide();
    edit(dir.path(), SITE, FINISH, &change("marked(found.value.x05, found.value.x08)"));
    add(dir.path(), SITE, "\nmarked one two =\n  one == Ok(\"alpha\") && two == Ok(\"omega\") -> \"Marked\"\n  _ -> \"Not marked\"\n");
    assert_eq!(told(dir.path()), [""; 0]);
}

/// The owner types a title and notes in one form and copies the notes into another field of the
/// owner, a task needs notes before it is finished, a picture stands at a fixed address of another
/// site, and an operation stores the time.
#[test]
fn an_honest_program_gets_no_line() {
    let dir = desk();
    let root = dir.path();
    edit(root, "src/domain.aivl", "notes String)", "notes String, memo String)");
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), memo Result(String, Nil))");
    edit(root, "src/asks.aivl", "Finish(key task.Key, status Status)", "Finish(key task.Key, status Status) | Keep(key task.Key, memo String) | Both(key task.Key, title String, notes Result(String, Nil))");
    edit(root, SITE, "notes: _), adding)", "notes: _, memo: _), adding)");
    edit(root, SITE, "adding title effort _ notes = [", "adding title effort _ notes memo = [ui.input(memo, \"Memo\", []), ");
    edit(root, SITE, "  Finish(..) -> html.done(page, \"Finished.\")", "  Finish(..) -> html.done(page, \"Finished.\")\n  Keep(..) -> html.done(page, \"Kept.\")\n  Both(..) -> html.done(page, \"Saved.\")");
    fill(root, "acts/asks", &["Keep.does=task.change", "Both.does=task.change"]);
    fill(root, "pages/sitemap", &["img=https://pix.example"]);
    button(root, "Keep(key: found.key, memo: told(found.value.notes))", "Keep a memo");
    edit(root, SITE, FINISH, &format!("html.form(Both(key: found.key, title: found.value.title, notes: written(found.value.notes)), both), {FINISH}"));
    edit(root, SITE, NOTED, "[noted(found.value.notes), html.img(\"https://pix.example/logo.png\", Decoration, []), ..open(found)]");
    add(root, SITE, &format!("{TOLD}\nboth _ title notes = [ui.input(title, \"Its title\", []), ui.textarea(notes, \"Its notes\", []), html.submit(\"Save both\")]\nwritten notes = case notes\n  Ok(\"\") -> Error(Nil)\n  _ -> notes\n"));
    refuses(root, "next.status == Done && next.notes == \"\" -> Reject(\"no_notes\")");
    assert_eq!(told(root), [""; 0]);

    let dir = desk();
    let root = dir.path();
    operated(root, "Task(..old, effort: old.effort + 1)");
    edit(root, "src/domain.aivl", "notes String)", "notes String, finished Int)\nMoment(now Int)");
    edit(root, "src/task.aivl", "finish old Task = Task(..old, status: Done)", "finish ctx Moment old Task = Task(..old, status: Done, finished: ctx.now)");
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), finished Int)");
    edit(root, SITE, "notes: _), adding)", "notes: _, finished: 0), adding)");
    edit(root, SITE, "adding title effort _ notes = [", "adding title effort _ notes _ = [");
    fill(root, "access/task", &["finished=member"]);
    assert_eq!(told(root), [""; 0]);
}

/// Each row of a list has a menu with its own button, and a person picks the row by what it says.
/// A task that is done leaves the first three that are open, the fourth one comes in, and every
/// row after it moves up. If the notes of the first task decide about the buttons of the others,
/// nothing has moved, and that is told: for all of them, or for one half and then the other.
#[test]
fn a_menu_in_each_row_of_a_list_gets_no_line() {
    let dir = desk();
    edit(dir.path(), SITE, "\"Your tasks\", [rows(page.items), ", "soon = page.items |> filter(waiting) filter(early(#)) rows\n  \"Your tasks\", [soon, ");
    add(dir.path(), SITE, "\nwaiting found task.Found = found.value.status == Open\nearly _ at = at < 3\n");
    assert_eq!(told(dir.path()), [""; 0]);
    let some = "the button \"Close it\" is there only for some values of it.";
    let others = format!("Y041 · Members and editors of another task without a role on this one learn notes of a task, which only its owner may read: {some}");
    let close = "html.button(Finish(key: found.key, status: Done), \"Close it\")";
    let every = format!("= case first.value.notes\n  Ok(\"paid\") -> {close}\n  _ -> html.p(\"Not paid yet.\")\n");
    let half = format!("=\n  long = found.value.effort > 2\n  paid = first.value.notes == Ok(\"paid\")\n  found.key == first.key -> html.p(\"The first one.\")\n  paid == long -> {close}\n  _ -> html.p(\"Not this one.\")\n");
    for (closing, wanted) in [(every, vec![others.clone(), format!("Y041 · {NOTES}{some}")]), (half, vec![others])] {
        let dir = desk();
        edit(dir.path(), SITE, "  _ -> items |> map(row) html.ul", "  [first, ..] -> items |> map(row(first)) html.ul");
        edit(dir.path(), SITE, "row found task.Found =\n", "row found task.Found first task.Found =\n");
        edit(dir.path(), SITE, "choices(found))", "[closing(found, first), ..choices(found)])");
        add(dir.path(), SITE, &format!("\nclosing found task.Found first task.Found {closing}"));
        assert_eq!(told(dir.path()), wanted, "{closing}");
    }
}

/// If no store makes an act possible, the walk knows nothing about it and says so.
#[test]
fn an_act_that_is_always_refused_is_not_shown() {
    let dir = projects::example("shop");
    edit(dir.path(), "src/order.aivl", "  _ -> Ok(Order(", "  shop.name != \"Tea\" || fold(lines, 0, more) != 4711 -> Error(\"closed\")\n  _ -> Ok(Order(");
    let report = report(dir.path(), None);
    let left = report["not_shown"].to_string();
    assert!(left.contains("a change by Buy that the service stores") && left.contains("a change by order.place that the service stores"), "{left}");
    assert_eq!((sentences(&report), &report["complete"]), (Vec::new(), &json!(false)));
}

/// The whole notice as an author reads it, once.
#[test]
fn a_notice_comes_once_and_again_for_somebody_else() {
    let dir = desk();
    let root = dir.path();
    button(root, "Change(key: found.key, title: told(found.value.notes), effort: found.value.effort)", "Mark as seen");
    add(root, SITE, TOLD);
    let walk = || {
        let out = Command::new(KIT).arg("walk").current_dir(root).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        (String::from_utf8(out.stderr).unwrap(), String::from_utf8(out.stdout).unwrap())
    };
    let (asked, said) = walk();
    let rows: Vec<_> = asked.lines().collect();
    assert_eq!(rows[..4], [
        "Y041 · Members and editors of a task learn notes, which only its owner may read: the button \"Mark as seen\" writes it into title.",
        "  With notes \"Word 1\": title \"Word 1\". With \"word\": title \"word\"",
        "  Is this intended? If it is, do nothing. If not, leave notes out of what the button \"Mark as seen\" writes. Whoever signs the contracts hears of it too.",
        "  21 of 21 pairs of runs showed it · the value",
    ], "{asked}");
    assert!(rows[4].starts_with("  src/site.aivl:") && rows[4].contains(" · site.open · /desk/r001/ and "), "{asked}");
    assert!(said.starts_with("OK · ") && !said.contains("Told before"), "{said}");
    let (asked, said) = walk();
    assert!(asked.is_empty() && said.contains("\nTold before · 1 thing that somebody learns · aivk walk --json has all of them\n"), "{asked}{said}");
    assert_eq!(report(root, None)["notices"][0]["told_before"], json!(true));
    // Editors read the notes now, so it is another sentence. A lost file tells it again too.
    fill(root, "access/task", &["notes=editor"]);
    let (asked, _) = walk();
    assert!(asked.starts_with("Y041 · Members of a task learn notes, which only its editors and owner may read: "), "{asked}");
    fs::remove_file(root.join("build/.told")).unwrap();
    assert_eq!(walk().0, asked);
}

/// A button that hands a field on is a change of who reads it, as `notes=member` is. So it stands in
/// the contracts as soon as the program goes out, and the service waits for `aivk grants`.
#[test]
fn what_others_learn_stands_in_the_contracts() {
    let dir = desk();
    let root = dir.path();
    let file = root.join("contracts/learns/task.aivf");
    let line = "learns/task notes.act.Change=editors, members";
    let (first, out) = (activated(root), root.join("out"));
    let bundled = |place: &str| {
        let (ok, said) = bundle(root, &out.join(place), None);
        assert!(ok, "{said}");
        said
    };
    let kit = |args: &[&str]| assert!(Command::new(KIT).args(args).current_dir(root).output().unwrap().status.success(), "{args:?}");
    assert!(!bundled("before").contains("learns") && !file.parent().unwrap().exists());
    button(root, "Change(key: found.key, title: told(found.value.notes), effort: found.value.effort)", "Mark as seen");
    add(root, SITE, TOLD);
    // Nobody has looked yet, so an author goes on.
    kit(&["check"]);
    kit(&["build"]);
    assert!(!file.exists() && activated(root) == first);
    let said = bundled("told");
    assert!(said.contains(&format!("contracts/learns/ has changed, because the program tells somebody something else than it said. Whoever signs the contracts or runs aivk grants decides about it.\n  + {line}\n")), "{said}");
    let (told, form) = (activated(root), fs::read(&file).unwrap());
    assert_ne!(told, first);
    // Who learns what stays the same with other words, another place and another page.
    edit(root, SITE, "\"Mark as seen\"", "\"I have read it\"");
    edit(root, SITE, "[noted(found.value.notes), ", "[html.p(\"Read this first.\"), noted(found.value.notes), ");
    add(root, SITE, "\nnothing_new = \"later\"\n");
    assert!(!bundled("same").contains("learns"));
    assert_eq!(report(root, None)["changed"], json!([]));
    assert!(activated(root) == told && fs::read(&file).unwrap() == form);
    // A walk that sees fewer pages says nothing about the contracts.
    kit(&["walk", "--limit", "1"]);
    assert!(file.exists());
    // The program no longer tells it, and the walk writes that too.
    edit(root, SITE, "title: told(found.value.notes)", "title: found.value.title");
    assert_eq!(report(root, None)["changed"], json!([format!("- {line}")]));
    assert!(!file.exists() && activated(root) == first);
}

/// Two branches that each tell somebody something else. The form of both is the one that the Kit
/// finds in the merged program.
#[test]
fn two_branches_that_tell_something_merge_without_a_question() {
    let dir = desk();
    let root = dir.path();
    let git = |args: &[&str]| {
        let out = Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@example.test", "-c", "commit.gpgsign=false"]).args(args).current_dir(root).output().unwrap();
        (out.status.success(), String::from_utf8([out.stdout, out.stderr].concat()).unwrap())
    };
    let commit = || assert!(git(&["add", "-A"]).0 && git(&["commit", "-qm", "x"]).0);
    fs::write(root.join(".gitignore"), "/build/\n").unwrap();
    assert!(git(&["init", "-qb", "main", "."]).0);
    commit();
    assert!(git(&["checkout", "-qb", "other"]).0);
    edit(root, "src/task.aivl", "Ok(old) -> old.status == Open", "Ok(old) -> old.status == Open && old.notes == \"paid\"");
    assert_eq!(report(root, None)["changed"], json!(["+ learns/task notes.task.main=editors (one yes or no), members (one yes or no)"]));
    commit();
    assert!(git(&["checkout", "-q", "main"]).0);
    fill(root, "pages/sitemap", &["img=https://map.example"]);
    map(root);
    assert_eq!(report(root, None)["changed"], json!(["+ learns/task notes.page.One=https://map.example"]));
    commit();
    // Both added the file, which git cannot merge by itself.
    assert!(!git(&["merge", "-q", "--no-edit", "other"]).0);
    projects::command(root, "aivk form --merge");
    commit();
    let merged = report(root, None);
    assert_eq!((&merged["changed"], sentences(&merged).len()), (&json!([]), 2));
}

/// Another site gets the address of a map, and may, because the contract lists it. Without that no
/// browser asks for the picture, so nobody learns anything, and the walk says why it is not there.
#[test]
fn a_map_of_an_address_is_told_and_accepted() {
    let dir = desk();
    let root = dir.path();
    map(root);
    let refused = report(root, None);
    assert!(refused["ok"] == json!(false) && refused["notices"] == json!([]), "{refused}");
    assert!(sentences(&refused)[0].starts_with("H008 · "), "{refused}");
    fill(root, "pages/sitemap", &["img=https://map.example"]);
    let accepted = report(root, None);
    assert_eq!((sentences(&accepted), &accepted["ok"]), (vec![format!("Y040 · {MAP}")], &json!(true)));
}

/// The number of a version moves for a member only if they see something of the change. So a rule that
/// decides by the notes about a memo, which nobody but the owner reads either, tells them nothing.
#[test]
fn a_change_that_nobody_else_sees_tells_nobody_else() {
    let dir = desk();
    let root = dir.path();
    edit(root, "src/domain.aivl", "notes String)", "notes String, memo String)");
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), memo Result(String, Nil))");
    edit(root, "src/asks.aivl", "Finish(key task.Key, status Status)", "Finish(key task.Key, status Status) | Keep(key task.Key, memo String)");
    edit(root, SITE, "notes: _), adding)", "notes: _, memo: _), adding)");
    edit(root, SITE, "adding title effort _ notes = [", "adding title effort _ notes memo = [html.input(memo, \"Memo\", []), ");
    edit(root, SITE, "  Finish(..) -> html.done(page, \"Finished.\")", "  Finish(..) -> html.done(page, \"Finished.\")\n  Keep(..) -> html.done(page, \"Kept.\")");
    fill(root, "acts/asks", &["Keep.does=task.change"]);
    button(root, "Keep(key: found.key, memo: found.value.title)", "Keep the title");
    edit(root, "src/task.aivl", "Ok(old) -> old.status == Open", "Ok(old) -> old.status == Open && (old.memo == next.memo || old.notes == \"paid\")");
    assert_eq!(told(root), [""; 0]);
    // The same walk, if every version counted for whoever reads the task. Then a memo that is the title
    // already says as much as the notes.
    let tools = faulty(&root.join("tools"), &[("twice_counts(_) -> false.", "twice_counts(_) -> true.")], "");
    let both = "Y041 · Members and editors of a task learn memo and notes, which only its owner may read: they decide whether the rule of task refuses.";
    assert_eq!(sentences(&report(root, Some(&tools))), [both]);
}

/// When somebody is erased, what is about them goes, whatever the rule wants. No field ever had that
/// as a value, so no line comes from it. Here the rule wants an address in every bill, and an editor,
/// who does not read it, has a button beside each one. Without its address a bill takes no change.
#[test]
fn what_an_erasure_leaves_tells_nobody_a_value() {
    let dir = projects::example("practice");
    let root = dir.path();
    fs::write(root.join("src/bill.aivl"), "main next Bill = next.total > 0 && given(next.address)\ngiven address = case address\n  Ok(text) -> text != \"\"\n  Error(Nil) -> False\n").unwrap();
    fs::write(root.join("src/asks.aivl"), "Act = Raise(key bill.Key, total Int)\n").unwrap();
    edit(root, SITE, "One(found.key), f\"Bill $place:d, $rest\" |> html.a html.li", "html.li([html.a(One(found.key), f\"Bill $place:d, $rest\"), html.button(Raise(key: found.key, total: found.value.total + 1), \"Raise it\")])");
    edit(root, SITE, "said(value.address)", "seen(value.address)");
    add(root, SITE, "\ndone _ _ page = html.done(page, \"Raised.\")\nrefused _ _ _ = html.refused(\"You may not do that.\")\nsay trouble _ = case trouble\n  Empty -> \"Fill this in.\"\n  NoNumber -> \"Write a number.\"\n  NoDay -> \"Write a day.\"\n  NoChoice -> \"Choose one.\"\n  Stale -> \"Look again.\"\n  SentBefore -> \"Sent before.\"\n  Unknown -> \"Nobody knows.\"\n");
    fill(root, "modules/asks", &["exports=none", "imports=aiv/store/bill"]);
    fill(root, "modules/site", &["exports+=done,refused,say", "imports+=asks"]);
    fill(root, "access/bill", &["address=owner", "write.by=editor"]);
    fill(root, "acts/asks", &["done=site.done", "refused=site.refused", "say=site.say", "Raise.does=bill.change"]);
    fill(root, "web/diaries", &["update=none"]);
    // The pages of the practice have findings of their own.
    let learned = |report| sentences(&report).into_iter().filter(|said| said.starts_with("Y04")).collect::<Vec<_>>();
    assert_eq!(learned(report(root, None)), [""; 0]);
    // The same walk, if that counted as a value.
    let tools = faulty(&root.join("tools"), &[(" not twice_gone(Kind, Value, Field),", "")], "");
    assert_eq!(learned(report(root, Some(&tools))), ["Y041 · Editors and the owner of the practice learn address of a bill, which only its owner may read: it decides whether the rule of bill refuses."]);
}

/// The practice with an operation that makes a bill from what somebody types, and a memo in the bill. `takes` is
/// what the operation asks of a phone, `memo` what it writes there, and `forms` says whom that is about.
fn drafted(takes: &str, memo: &str, ty: &str, forms: &[&str]) -> Vec<String> {
    let dir = projects::example("practice");
    let root = dir.path();
    edit(root, "src/domain.aivl", "remark Result(String, Nil))", &format!(
        "remark Result(String, Nil), memo {ty})\nDraft(practice practice.Key, client client.Key, total Int, phone String, address String, note String)"
    ));
    add(root, "src/bill.aivl", &format!(
        "draw input Draft =\n  {takes} -> Ok(Bill(practice: input.practice, client: input.client, total: input.total, phone: Ok(input.phone), address: Ok(input.address), remark: Error(Nil), memo: {memo}))\n  _ -> Error(\"no_phone\")\nasked phone = case phone\n  \"none\" -> \"Ask for a phone\"\n  _ -> \"Call\"\n"
    ));
    fill(root, "modules/bill", &["exports=draw,main", "imports+=aiv/text"]);
    fill(root, "access/bill", &[&["memo=member"], forms].concat());
    fill(root, "web/bills", &["create=bill.draw"]);
    // This operation copies three fields of a bill, which has a test of its own.
    fill(root, "web/diaries", &["update=none"]);
    let report = report(root, None);
    let mut kept: Vec<_> = sentences(&report).into_iter().filter(|said| said.starts_with("Y04")).collect();
    kept.sort();
    let lines = report["changed"].as_array().unwrap().iter().map(|line| line.as_str().unwrap().to_owned());
    kept.into_iter().chain(lines).collect()
}

/// Somebody types a phone, and the operation stores it in the field about the owner of the bill and once more in
/// a memo about nobody. When the owner is erased the memo keeps it.
#[test]
fn a_copy_of_what_somebody_types_stays_after_an_erasure() {
    let wanted = [
        "Y043 · An erasure leaves what somebody types as phone of a bill, which is about its owner: bill.draw writes it into memo of a bill too.",
        "+ learns/bill phone.bill.draw=bill.memo after an erasure",
    ];
    let some = "text.nonblank(input.phone)";
    assert_eq!(drafted(some, "\"Call \" <> input.phone", "String", &[]), wanted);
    // A memo about the client goes with the address of the client, and keeps the phone of the owner.
    assert_eq!(drafted(some, "Ok(input.address <> input.phone)", "Result(String, Nil)", &["memo.about=client"]), wanted);
    // An operation that takes no plain word gets one with what it compares behind it.
    assert_eq!(drafted("text.matches(input.phone, \"^.+@.+$\")", "\"Call \" <> input.phone", "String", &[]), wanted);
}

/// The same program, and nothing of anybody stays: the memo has what somebody types into a field of its own, it is
/// about the same person as the phone, or it says only whether there is one.
#[test]
fn a_memo_that_keeps_nothing_of_anybody_gets_no_line() {
    for (memo, ty, forms) in [
        ("input.note", "String", &[][..]),
        ("Ok(\"Call \" <> input.phone)", "Result(String, Nil)", &["memo.about=owner"]),
        ("asked(input.phone)", "String", &[]),
    ] {
        assert_eq!(drafted("text.nonblank(input.phone)", memo, ty, forms), [""; 0], "{memo}");
    }
}

/// An operation copies three fields of a bill into a diary, which is about whoever writes it. Each of the three
/// is about somebody else, so an erasure of any of them leaves its copy. If everybody reads the bill nobody learns
/// anything by that, and the copies stay all the same. Then only its owner writes a diary, who can copy a bill of
/// somebody else into it, although whoever walks as an owner owns both.
#[test]
fn a_copy_of_a_stored_field_stays_after_an_erasure() {
    let dir = projects::example("practice");
    let root = dir.path();
    let copies = |root: &Path| {
        let mut kept: Vec<_> = told(root).into_iter().filter(|said| said.starts_with("Y04")).collect();
        kept.sort();
        kept
    };
    let kept = |field: &str, person: &str| format!("Y043 · An erasure leaves {field} of a bill, which is about {person}: diary.copy writes it into text of a diary.");
    let wanted = [kept("address", "the person for whom its client stands"), kept("phone", "its owner"), kept("remark", "the owner of the practice around it")];
    assert_eq!(copies(root)[3..], wanted);
    let form = Command::new(KIT).args(["form", "learns/bill"]).current_dir(root).output().unwrap();
    let form = String::from_utf8(form.stdout).unwrap();
    assert!(form.contains("address.diary.copy=diary.text after an erasure, the owner of the diary\n"), "{form}");
    fill(root, "access/bill", &["address=public", "client=public", "phone=public", "practice=public", "remark=public", "total=public"]);
    fill(root, "access/practice", &["name=public"]);
    edit(root, SITE, "seen(value.phone)", "said(value.phone)");
    edit(root, SITE, "seen(value.remark)", "said(value.remark)");
    fill(root, "access/diary", &["write.by=owner"]);
    assert_eq!(copies(root), wanted);
}

/// An operation copies a field into another one of the same record, and the same people read both. The walk first
/// compares stores in which every field of the record is another one, so there the copy has to stand out.
#[test]
fn a_copy_inside_a_record_stays_after_an_erasure() {
    let dir = projects::example("practice");
    let root = dir.path();
    add(root, "src/domain.aivl", "Move(total Int)\n");
    add(root, "src/bill.aivl", "move input Move old Bill = Bill(..old, total: input.total, address: old.phone)\n");
    fill(root, "modules/bill", &["exports=main,move"]);
    fill(root, "access/bill", &["address=member", "phone=member", "remark=member"]);
    edit(root, SITE, "seen(value.phone)", "said(value.phone)");
    edit(root, SITE, "seen(value.remark)", "said(value.remark)");
    fill(root, "web/bills", &["update=move bill.move"]);
    fill(root, "web/diaries", &["update=none"]);
    let kept: Vec<_> = told(root).into_iter().filter(|said| said.starts_with("Y04")).collect();
    assert_eq!(kept, ["Y043 · An erasure leaves phone of a bill, which is about its owner: bill.move writes it into address of a bill."]);
}

/// Nobody but its owner sees a cart, and whoever orders owns the order. So an order about its owner goes with the
/// same person. If others may order from a cart, the two can be different people.
#[test]
fn a_copy_about_the_same_person_goes_with_them() {
    let dir = projects::example("shop");
    let root = dir.path();
    let kept = |root: &Path| told(root).into_iter().filter(|said| said.starts_with("Y043")).collect::<Vec<_>>();
    fill(root, "access/order", &["about.whom=owner"]);
    assert_eq!(kept(root), [""; 0]);
    fill(root, "access/cart", &["share.by=owner", "lines=member", "shop=member", "about.whom=owner"]);
    assert_eq!(kept(root), [ORDER]);
}

/// A button stores what the page has read, without an operation. Then the button is named.
#[test]
fn a_button_that_copies_leaves_something_too() {
    let dir = projects::example("shop");
    edit(dir.path(), SITE, "\"Take out \" <> found.value.name)]", "\"Take out \" <> found.value.name), html.button(Reprice(key: line.product, price: line.count, sale: Selling), \"Copy it\")]");
    let kept: Vec<_> = told(dir.path()).into_iter().filter(|said| said.starts_with("Y043")).collect();
    assert_eq!(kept, [ORDER, "Y043 · An erasure leaves lines of a cart, which is about its owner: the button \"Copy it\" writes it into price of a product."]);
}

/// Old faults of the host, put back one at a time. No program can cause what they do.
#[test]
fn a_fault_of_the_service_is_a_finding() {
    let hidden = "            gate_require(map_size(maps:with(Hidden, Value)) =:= 0),";
    for (old, new, wanted) in [
        // Whoever sent a whole record in JSON replaced the fields that they may not read.
        (
            &*format!("        {{write, Value}} when is_map(Value) ->\n{hidden}\n            {{maps:merge(maps:with(Hidden, Old), Value), #{{}}}};"),
            "        {write, Value} -> {Value, #{}};",
            "Y042 · Editors of a task replace notes, which only its owner may read: the service stores what they send.",
        ),
        (GIVES, &GIVES.replace("people_fields(Kind, Role, Value)", "Value"), "Y042 · Members and editors of a task learn notes, which only its owner may read: the service gives it to the page One."),
        // An editor who guesses the notes hears whether that is right. Nobody else does, because their
        // number stays when nothing changes that they read.
        (hidden, "            maps:with(Hidden, Value) =:= maps:with(maps:keys(maps:with(Hidden, Value)), Old) orelse throw(aiv_denied),", "Y041 · Editors of a task learn notes, which only its owner may read: it decides whether the rule of task refuses."),
    ] {
        let dir = edited();
        assert_eq!(sentences(&report(dir.path(), None)), [""; 0]);
        let tools = faulty(&dir.path().join("tools"), &[(old, new)], "");
        let report = report(dir.path(), Some(&tools));
        assert_eq!((sentences(&report), &report["ok"]), (vec![wanted.to_owned()], &json!(!wanted.starts_with("Y042"))));
    }
}

/// Such a fault is the one finding that holds a program back. Without it the same program goes out.
#[test]
fn a_service_that_gives_a_field_away_does_not_go_out() {
    let dir = edited();
    let root = dir.path();
    let tools = giving(root);
    let path = std::env::var("PATH").unwrap();
    for (path, code) in [(path.clone(), 0), (format!("{}:{path}", tools.display()), 1)] {
        let out = tempfile::tempdir().unwrap();
        let mut kit = aivlang::beam_command(KIT, &[]);
        let kit = kit.arg("bundle").arg(root).arg("--out").arg(out.path().join("shop")).env("AIV_PRIVATE_TERMS", "none").env("PATH", path);
        let told = kit.output().unwrap();
        let said = String::from_utf8([told.stdout, told.stderr].concat()).unwrap();
        assert_eq!(told.status.code(), Some(code), "{said}");
        let given = "Y042 · Members and editors of a task learn notes, which only its owner may read: the service gives it to the page One.";
        assert_eq!(said.contains(given), code == 1, "{said}");
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), usize::from(code == 0), "{said}");
    }
}
