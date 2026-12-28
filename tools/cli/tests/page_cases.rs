//! A case of a page: which lines hold, what `aivk judge` says about one that does not, and
//! what no line can do by mistake.
mod projects;
use serde_json::Value;
use std::{
    fmt::Write,
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

fn kit(root: &Path, args: &[&str]) -> Output {
    let (command, rest) = args.split_first().unwrap();
    let mut kit = Command::new(KIT);
    kit.arg(command).arg(root).args(rest).output().unwrap()
}

/// A page of a harbour, with whatever a line can be about, and these cases.
fn harbour(cases: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let source = format!(
        r#"main!Print = harbour |> html.render print
harbour = "Harbour", [boats, prices, terms, cards, words, open] |> frame
frame title main = Html(lang: "en", title, head: [], before: html.nav("Site", html.a("https://a.example", "Start")), main: [html.h1(title), ..main], after: [])
boats =
  quay = [html.text("Quay"), html.ul(html.li("Crane, done"))] |> html.li
  [boat("Boat", ", done"), boat("Boat house", ""), quay] |> html.ul
boat name state = [html.a("https://b.example", name), html.text(state)] |> html.li
prices =
  head = [html.th("Berth"), html.th("Euros")] |> html.tr html.thead
  rows = [price("North", "4.50"), price("South", "14"), price("South", "20")] |> html.tbody
  [html.caption("Prices"), head, rows] |> html.table
price berth euros = [html.th(berth), html.td(euros)] |> html.tr
terms = [html.dt("Tide"), html.dd("High at noon"), html.dt("Wind"), html.dd("None")] |> html.dl
cards = [html.h2("Lighthouse"), html.p("Open at -4 degrees")] |> html.article html.div
words = [html.text("This berth is "), html.strong("taken"), html.text(", see "), html.a("https://b.example/all", "all berths"), html.text(" here.")] |> html.p
open = html.details(html.summary("Who pays?"), html.p("You pay. You pay twice."))
{cases}"#
    );
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    projects::modules(
        dir.path(),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console']\ngrants=['Print']\n",
    );
    dir
}

/// Lines, and nothing if they hold, or the beginning of what the Kit says.
const LINES: &[(&[&str], &str)] = &[
    // A role with the whole name, and a role alone for any part with it.
    (&["heading 1 Harbour"], ""),
    (&["heading 1 Harb"], "Nobody hears \"heading 1 Harb\"."),
    (
        &["heading 2 Harbour"],
        "Nobody hears \"heading 2 Harbour\".",
    ),
    (&["table"], ""),
    (
        &["page Harbour", " language en", " main", "  table Prices"],
        "",
    ),
    // A line stands inside another one however deep.
    (&["page Harbour", " table Prices", "  cell 14"], ""),
    (
        &["navigation Site", " table Prices"],
        "Nobody hears \"table Prices\" inside \"navigation Site\".",
    ),
    // Whole words, in whatever element, also over a link in a sentence.
    (&["text taken"], ""),
    (&["text This berth is taken, see all berths here."], ""),
    (&["text berth"], ""),
    (
        &["text ber"],
        "Nobody hears \"text ber\", and nothing like it.",
    ),
    (&["text Prices"], ""),
    (
        &["text Harbour Boat"],
        "Nobody hears \"text Harbour Boat\".",
    ),
    // A number is no part of another one.
    (&["text 4.50"], ""),
    (&["text 4"], "Nobody hears \"text 4\", and nothing like it."),
    (
        &["text 50"],
        "Nobody hears \"text 50\", and nothing like it.",
    ),
    (&["text -4"], ""),
    (&["cell 4.5"], "Nobody hears \"cell 4.5\"."),
    (&["no text 4"], ""),
    // The order in which a person hears them, with others between.
    (&["heading 1 Harbour", "cell 4.50", "cell 20"], ""),
    (
        &["cell 20", "cell 4.50"],
        "A person hears \"cell 4.50\", but not after \"cell 20\".",
    ),
    (&["text taken", "text here"], ""),
    (
        &["text here", "text taken"],
        "A person hears \"text taken\", but not after \"text here\".",
    ),
    // What stands inside a part does not come after it.
    (
        &["table Prices", "cell 14"],
        "A person hears \"cell 14\", but not after \"table Prices\".",
    ),
    (
        &["heading 1 Harbour", "text Harbour"],
        "A person hears \"text Harbour\", but not after",
    ),
    // The same line twice needs two of them.
    (&["rowheader South", "rowheader South"], ""),
    (
        &["rowheader North", "rowheader North"],
        "A person hears \"rowheader North\", but not after \"rowheader North\".",
    ),
    (&["text You pay", "text You pay"], ""),
    (
        &["text You pay", "text You pay", "text You pay"],
        "A person hears \"text You pay\", but not after",
    ),
    (
        &["separator"],
        "Nobody hears \"separator\", and nothing like it.",
    ),
    // `no` is about the whole part, wherever it stands.
    (
        &["no text Prices", "heading 1 Harbour"],
        "A person hears \"text Prices\", and the case says that nobody does.",
    ),
    (
        &["cell 20", "no text Prices"],
        "A person hears \"text Prices\", and the case says that nobody does.",
    ),
    (
        &["no cell 14", "cell 20"],
        "A person hears \"cell 14\", and the case says that nobody does.",
    ),
    (&["no button", "no text Crane house"], ""),
    (&["no table", " text Tide"], ""),
    (
        &["no table", " text South"],
        "A person hears \"table\", and the case says that nobody does.",
    ),
    // Not only one of the parts that a line can mean.
    (
        &["row", " no text South"],
        "A person hears \"text South\" inside \"row\", and the case says that nobody does.",
    ),
    (&["row", " rowheader South", " no text North"], ""),
    // An item is the innermost part of a list or a table with these words.
    (&["item Boat", " link Boat", " text done"], ""),
    (&["item Boat house", " no text done"], ""),
    (&["item Crane", " text done"], ""),
    (&["item Quay", " listitem", "  text Crane"], ""),
    (&["item North", " cell 4.50"], ""),
    (
        &["item North", " cell 14"],
        "Nobody hears \"cell 14\" inside \"item North\".",
    ),
    (&["item Tide", " text noon", " no text None"], ""),
    (&["item Lighthouse", " text Open"], ""),
    (&["item Ferry"], "Nobody hears \"item Ferry\"."),
    // Whoever says something about an item has to mean one.
    (&["item South"], ""),
    (
        &["item South", " cell 20"],
        "\"item South\" means more than one part",
    ),
    (&["no item South", " cell 30"], ""),
];

fn listed(lines: &[&str]) -> String {
    let all: Vec<_> = lines.iter().map(|line| format!("{line:?}")).collect();
    format!("[{}]", all.join(", "))
}

fn findings(root: &Path) -> Vec<Value> {
    let out = kit(root, &["judge", "--json"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"));
    report["findings"].as_array().unwrap().clone()
}

#[test]
fn a_line_holds_only_for_what_a_person_hears() {
    let mut cases = String::new();
    for (at, (lines, _)) in LINES.iter().enumerate() {
        writeln!(cases, "case{at} = html.expect(harbour, {})", listed(lines)).unwrap();
    }
    let found = findings(harbour(&cases).path());
    let said = |at: usize| {
        let name = format!("main.case{at}");
        let own = found.iter().find(|one| one["function"] == *name);
        own.map_or("", |one| one["message"].as_str().unwrap())
    };
    let mut wrong = Vec::new();
    for (at, (lines, expected)) in LINES.iter().enumerate() {
        let said = said(at);
        if said.is_empty() != expected.is_empty() || !said.starts_with(expected) {
            wrong.push(format!("{lines:?}\n  expected {expected}\n  said {said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let failed = LINES.iter().filter(|(_, expected)| !expected.is_empty());
    assert_eq!(found.len(), failed.count(), "{found:?}");
    assert!(
        found
            .iter()
            .all(|one| one["code"] == "Y019" && one["rule"] == "failed-case")
    );
}

/// Lines that say nothing about any page. In the source the Kit refuses them, and a line that
/// is built makes its case fail, also behind `no`.
const UNFIT: &[(&[&str], &str)] = &[
    (&[], "This case has no line"),
    (
        &["buton Save"],
        "\"buton Save\" begins with no word for a part of a page.",
    ),
    (
        &["no buton Save"],
        "\"no buton Save\" begins with no word for a part of a page.",
    ),
    (
        &["strong taken"],
        "\"strong taken\" begins with no word for a part of a page.",
    ),
    (
        &["Harbour"],
        "\"Harbour\" begins with no word for a part of a page.",
    ),
    (&[""], "\"\" begins with no word for a part of a page."),
    (&["no"], "\"no\" begins with no word for a part of a page."),
    (&["text"], "\"text\" has no words."),
    (&["no text "], "\"no text\" has no words."),
    (
        &["heading Harbour"],
        "A heading has its level, as in \"heading 1 Harbour\".",
    ),
    (&["no form Rename"], "Nobody hears a name for form"),
    (&["no row South"], "Nobody hears a name for row"),
    (&[" table"], "\"table\" has more than one space more"),
    (
        &["table", "  cell 14"],
        "\"cell 14\" has more than one space more",
    ),
    (
        &["text taken", " no link"],
        "\"no link\" stands inside a line with text",
    ),
];

#[test]
fn a_line_that_no_page_can_have_never_passes() {
    let mut cases = String::from("same line = line\n");
    for (at, (lines, _)) in UNFIT.iter().enumerate() {
        let built = format!("map({}, same)", listed(lines));
        let built = if lines.is_empty() { "none" } else { &built };
        writeln!(cases, "case{at} = html.expect(harbour, {built})").unwrap();
    }
    cases += "none = filter([\"table\"], never)\nnever _ = False\n";
    let found = findings(harbour(&cases).path());
    assert_eq!(found.len(), UNFIT.len(), "{found:?}");
    for (at, (lines, expected)) in UNFIT.iter().enumerate() {
        let name = format!("main.case{at}");
        let own = found.iter().find(|one| one["function"] == *name).unwrap();
        let said = own["message"].as_str().unwrap();
        assert!(said.starts_with(expected), "{lines:?}: {said}");

        let written = harbour(&format!("own = html.expect(harbour, {})\n", listed(lines)));
        let out = kit(written.path(), &["check"]);
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(
            text.starts_with(&format!("T001 · {expected}")),
            "{lines:?}: {text}"
        );
        assert!(!out.status.success());
    }
}

/// The words, the place of the line and what is heard instead, as an author reads them.
#[test]
fn a_case_that_fails_says_what_is_heard() {
    let dir = harbour(
        "good = html.expect(harbour, [\"table Prices\"])\nbad = html.expect(harbour, [\"item North\", \" cell 5\"])\n",
    );
    let out = kit(dir.path(), &["judge"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        text,
        "Y019 · Nobody hears \"cell 5\" inside \"item North\". What a person hears there:
  cell 4.50
  src/main.aivl:18:43 · main.bad
  | bad = html.expect(harbour, [\"item North\", \" cell 5\"])
  |                                           ^
1 finding in 1 page · 2 cases
"
    );
    let out = kit(dir.path(), &["judge", "--page", "main.good", "--tree"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("page Harbour\n language en\n"), "{text}");
    assert!(text.ends_with("\nOK · 0 pages · 1 case\n"), "{text}");
}

/// The page of a case is a page like the others, and a case that nobody holds is no success.
#[test]
fn every_case_is_held_and_its_page_judged() {
    let dir = harbour("bare = html.expect(frame(\"\", []), [\"main\"])\n");
    let out = kit(dir.path(), &["judge"]);
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(
        text.starts_with("Y001 · The page has a blank title."),
        "{text}"
    );
    for case in [
        "about title = html.expect(frame(title, []), [\"main\"])\n",
        "about!Print = html.expect(frame(print(\"A\"), []), [\"main\"])\n",
    ] {
        let out = kit(harbour(case).path(), &["judge"]);
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(
            text.starts_with("Y010 · main.about gives a case, and nobody holds it."),
            "{text}"
        );
    }
}

/// `examples/desk` with the equations of its two views replaced, from `desk` to `open`.
fn desk(views: Option<&str>, change: &[(&str, &str)]) -> TempDir {
    let dir = projects::example("desk");
    let file = dir.path().join("src/site.aivl");
    let mut source = fs::read_to_string(&file).unwrap();
    if let Some(views) = views {
        let (before, rest) = source.split_once("\ndesk page").unwrap();
        let (_, after) = rest.split_once("\nadding ").unwrap();
        source = format!("{before}\n{views}\nadding {after}");
    }
    for (from, to) in change {
        assert!(source.contains(from), "{from}");
        source = source.replacen(from, to, 1);
    }
    fs::write(file, source).unwrap();
    dir
}

/// The two views of the desk in three other ways: a table, cards with the form before them, and
/// a list of terms. Each has other elements, another order and other names.
const REWRITTEN: [&str; 3] = [
    r#"desk page task.Listed = "Your tasks", [table(page.items), forward(page.next), fresh] |> frame
fresh = html.form(Add(title: _, effort: 1, status: Open, notes: _), adding)
table all = case all
  [] -> "You have no tasks yet." |> html.em html.p
  _ -> [heads, html.tbody(map(all, line))] |> html.table
heads = [html.th("Task"), html.th("State"), html.th("More")] |> html.tr html.thead
line own task.Found =
  th = One(own.key), own.value.title |> html.a html.th
  [th, html.td(state(own.value.status)), html.td(menu(own))] |> html.tr
menu own task.Found =
  close = html.close("Shut")
  more = case own.value.status
    Open -> [html.ul([html.li(html.a(One(own.key), "Change it")), html.li(asking(own))]), close]
    Done -> [html.p(html.a(One(own.key), "Read it"))]
  html.popover(html.summary([html.text("More "), html.span("about " <> own.value.title)]), more)
asking own task.Found =
  finish = html.button(Finish(key: own.key, status: Done), "Finish it")
  footer = [html.close("Not yet"), finish] |> html.footer
  text = [html.text("After that "), html.strong("nobody can change " <> own.value.title), html.text(".")] |> html.p
  html.summary("Finish this task"), [text, footer] |> html.dialog
state now = case now
  Open -> "to do"
  Done -> "done"
forward next = case next
  Ok(after) ->
    a = after |> Ok Desk html.a("More tasks")
    html.nav("Pages", a)
  Error(Nil) -> html.div([])
one own task.Found =
  section = [html.h2("Notes"), remarks(own.value.notes)] |> html.section
  own.value.title, [html.div(acting(own)), section] |> frame
remarks notes = case notes
  Ok("") -> html.p("None.")
  Ok(text) -> html.pre(text)
  Error(Nil) -> [html.text("Only the owner reads "), html.strong("the notes"), html.text(".")] |> html.p
acting own task.Found = case own.value.status
  Open -> [asking(own), html.form(Change(key: own.key, title: own.value.title, effort: own.value.effort), changing)]
  Done ->
    p = [html.strong("This task is done"), html.text(", so nobody can change it.")] |> html.p
    [p]
"#,
    r#"desk page =
  section = [html.h2("Add one"), html.form(Add(title: _, effort: 1, status: Open, notes: _), adding)] |> html.section
  "Your tasks", [section, ..cards(page)] |> frame
cards page task.Listed = case page.items, page.next
  [], _ ->
    blockquote = "You have no tasks yet." |> html.p html.blockquote
    [blockquote]
  items, Ok(after) ->
    footer = Desk(Ok(after)), [html.span("More "), html.text("tasks")] |> html.a html.footer
    [html.div(map(items, card)), footer]
  items, Error(Nil) -> map(items, card)
card it task.Found =
  h2 = One(it.key), it.value.title |> html.a html.h2
  [h2, ..mark(it.value.status), menu(it)] |> html.article
menu it task.Found = html.popover(html.summary("More about " <> it.value.title), more(it))
more it task.Found = case it.value.status
  Open -> [html.p(html.a(One(it.key), "Change it")), sure(it)]
  Done -> [html.p(html.a(One(it.key), "Read it"))]
sure it task.Found =
  finish = Finish(key: it.key, status: Done), [html.strong("Finish"), html.text(" it")] |> html.button
  html.summary([html.strong("Finish"), html.text(" this task")]), [html.h2("Sure?"), html.p("Then nobody can change " <> it.value.title), html.close("Not yet"), finish] |> html.dialog
mark status = case status
  Open -> []
  Done ->
    p = [html.text("It is "), html.em("done"), html.text(".")] |> html.p
    [p]
one it task.Found =
  p = it.value.notes |> told html.p
  aside = html.aside("Notes", p)
  it.value.title, [aside, ..steps(it)] |> frame
told notes = case notes
  Ok(text) -> text
  Error(Nil) -> "Only the owner reads the notes."
steps it task.Found = case it.value.status
  Done -> [html.p("This task is done, so nobody can change it.")]
  Open ->
    details = html.details(html.summary("Change it"), html.form(Change(key: it.key, title: it.value.title, effort: it.value.effort), changing))
    [details, sure(it)]
"#,
    r#"desk page task.Listed =
  parts = page.next, [terms(page.items), html.form(Add(title: _, effort: 1, status: Open, notes: _), adding)] |> both
  frame("Your tasks", parts)
both next parts = case next
  Ok(after) ->
    p = after |> Ok Desk html.a("More tasks") html.p
    [p, ..parts]
  Error(Nil) -> parts
terms tasks = case tasks
  [] -> html.div("You have no tasks yet.")
  _ -> tasks |> pairs html.dl
pairs tasks = case tasks
  [] -> []
  [each, ..rest] -> [name(each), html.dd(stage(each.value.status)), html.dd(menu(each)), ..pairs(rest)]
menu each task.Found =
  more = case each.value.status
    Open -> [html.a(One(each.key), "Change it"), last(each)]
    Done -> [html.a(One(each.key), "Read it")]
  html.popover(html.summary("More about " <> each.value.title), more)
last each task.Found =
  finish = html.button(Finish(key: each.key, status: Done), "Finish it")
  html.summary("Finish this task"), [html.p("After that nobody can change " <> each.value.title), html.close("Not yet"), finish] |> html.dialog
name each task.Found = One(each.key), each.value.title |> html.a html.dt
stage status = case status
  Open -> "Still open"
  Done -> "Already done"
one each task.Found =
  dl = [html.dt("Notes"), html.dd(words(each.value.notes))] |> html.dl
  each.value.title, [dl, ..rest(each)] |> frame
words notes = case notes
  Ok(text) -> text
  Error(Nil) -> "Only the owner reads the notes."
rest each task.Found = case each.value.status
  Open -> [html.form(Change(key: each.key, title: each.value.title, effort: each.value.effort), changing), html.hr, last(each)]
  Done -> [html.p("This task is done, so nobody can change it.")]
"#,
];

type Change = &'static [(&'static str, &'static str)];

/// Faults that the fixed rules let through. Each has the cases that fail and what the last one
/// says.
const FAULTS: &[(Change, &[&str], &str)] = &[
    // A view that throws its content away.
    (
        &[(
            "  _ -> items |> map(row) html.ul",
            "  _ -> html.p(\"Here are your tasks.\")",
        )],
        &[
            "done_task_can_only_be_read",
            "last_page_leads_nowhere",
            "list_names_each_task",
            "open_task_has_a_menu",
        ],
        "Nobody hears \"item Boat\", and nothing like it.",
    ),
    (
        &[
            (", ..parts]", ", ..first(parts)]"),
            (
                "\nlost =",
                "\nfirst parts = case parts\n  [one, .._] -> [one]\n  [] -> []\nlost =",
            ),
        ],
        &[
            "list_leads_to_the_next_page",
            "list_takes_a_new_task",
            "member_finishes_a_task",
            "no_hours_come_back_with_what_was_typed",
            "no_title_is_asked_for",
            "nobody_changes_a_finished_task",
            "owner_changes_a_task",
            "owner_finishes_a_task",
        ],
        "Nobody hears \"button Finish this task\". What a person hears there:\nbutton Sign in\nbutton Sign out",
    ),
    // A button that is gone for a member, who may use it.
    (
        &[
            (
                "  Open ->\n    change",
                "  Open if found.value.notes != Error(Nil) ->\n    change",
            ),
            (
                "  Done -> [html.p(\"This task is done",
                "  _ -> [html.p(\"This task is done",
            ),
        ],
        &["member_finishes_a_task"],
        "Nobody hears \"dialog Finish this task\", and nothing like it.",
    ),
    // The wrong words, and the right ones at another field, after a refusal.
    (
        &[(
            "\"effort\", \"At least one hour.\"",
            "\"effort\", \"Fill this in.\"",
        )],
        &["no_hours_come_back_with_what_was_typed"],
        "Nobody hears \"text At least one hour.\" inside \"textbox Hours\". What a person hears there:\nrequired\nwrong\nvalue 0\ntext Fill this in.",
    ),
    (
        &[(
            "\"effort\", \"At least one hour.\"",
            "\"title\", \"At least one hour.\"",
        )],
        &["no_hours_come_back_with_what_was_typed"],
        "Nobody hears \"wrong\" inside \"textbox Hours\". What a person hears there:\nrequired\nvalue 0",
    ),
    // The form of a task without the title that the task has.
    (
        &[(
            "title: found.value.title, effort: found.value.effort",
            "title: _, effort: found.value.effort",
        )],
        &["owner_changes_a_task"],
        "Nobody hears \"value Boat\" inside \"form\", \"textbox Title\". What a person hears there:\nrequired",
    ),
];

/// An act that changes nothing cannot stand in a button, and a case may still ask what a person
/// hears if somebody typed something wrong into its form.
#[test]
fn a_case_names_an_act_and_offers_none() {
    let dir = desk(
        None,
        &[
            (
                "  Finish(..) -> html.done(page, \"Finished.\")",
                "  Finish(..) -> html.done(page, \"Finished.\")\n  Find(_) -> html.go(Home)",
            ),
            ("tasks |> frame Ok", "home |> frame Ok"),
            (
                "\ndesk page",
                "\nhome = html.form(Find(number: _), finding)\nfinding number = [html.number(number, \"Number\", []), html.submit(\"Find\")]\nstart = frame(\"A desk with tasks\", home)\ndesk page",
            ),
        ],
    );
    let asks = dir.path().join("src/asks.aivl");
    let act = fs::read_to_string(&asks).unwrap().trim_end().to_owned();
    fs::write(asks, act + " | Find(number Int)\n").unwrap();
    fs::write(dir.path().join("src/finds.aivl"), "no_number =\n  why = html.wrong(\"number\", site.say(NoNumber, Home))\n  html.expect(html.after_refused(site.start, Find(0), why), [\"textbox Number\", \" wrong\", \" text Write a whole number.\"])\n").unwrap();
    projects::fill(dir.path(), "modules/site", &["exports+=start"]);
    projects::fill(
        dir.path(),
        "modules/finds",
        &[
            "exports=none",
            "imports=aiv/html,asks,site,sitemap",
            "calls=site.say,site.start",
        ],
    );
    let out = kit(dir.path(), &["judge", "--page", "finds.no_number"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text,
        "OK · 0 pages · 1 case\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cases_outlive_a_rewritten_view() {
    for views in REWRITTEN {
        let out = kit(desk(Some(views), &[]).path(), &["judge"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            text.ends_with("OK · 7 pages · 18 cases · 2 not judged\n"),
            "{text}"
        );
    }
}

#[test]
fn cases_notice_what_the_fixed_rules_let_through() {
    for (change, cases, said) in FAULTS {
        let mut found = findings(desk(None, change).path());
        assert!(found.iter().all(|one| one["code"] == "Y019"), "{found:?}");
        found.sort_by_key(|one| one["function"].to_string());
        let names: Vec<_> = found
            .iter()
            .map(|one| one["function"].as_str().unwrap()["cases.".len()..].to_owned())
            .collect();
        assert_eq!(names, *cases);
        assert_eq!(found.last().unwrap()["message"], *said);
    }
}
