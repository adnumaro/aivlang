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
harbour = frame("Harbour", [boats, prices, terms, cards, words, open])
frame title main = Html(lang: "en", title:, head: [], before: [html.nav("Site", [html.a("https://a.example", [html.text("Start")])])], main: [html.h1([html.text(title)]), ..main], after: [])
boats = html.ul([boat("Boat", ", done"), boat("Boat house", ""), html.li([html.text("Quay"), html.ul([html.li([html.text("Crane, done")])])])])
boat name state = html.li([html.a("https://b.example", [html.text(name)]), html.text(state)])
prices = html.table([html.caption([html.text("Prices")]), html.thead([html.tr([html.th([html.text("Berth")]), html.th([html.text("Euros")])])]), html.tbody([price("North", "4.50"), price("South", "14"), price("South", "20")])])
price berth euros = html.tr([html.th([html.text(berth)]), html.td([html.text(euros)])])
terms = html.dl([html.dt([html.text("Tide")]), html.dd([html.text("High at noon")]), html.dt([html.text("Wind")]), html.dd([html.text("None")])])
cards = html.div([html.article([html.h2([html.text("Lighthouse")]), html.p([html.text("Open at -4 degrees")])])])
words = html.p([html.text("This berth is "), html.strong([html.text("taken")]), html.text(", see "), html.a("https://b.example/all", [html.text("all berths")]), html.text(" here.")])
open = html.details(html.summary([html.text("Who pays?")]), [html.p([html.text("You pay. You pay twice.")])])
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
        "Nobody hears \"table Prices\" inside \"navigation Site\", and nothing like it.",
    ),
    // Whole words, in whatever element, also over a link in a sentence.
    (&["text taken"], ""),
    (&["text This berth is taken, see all berths here."], ""),
    (&["text berth"], ""),
    (&["text ber"], "Nobody hears \"text ber\"."),
    (&["text Prices"], ""),
    (
        &["text Harbour Boat"],
        "Nobody hears \"text Harbour Boat\".",
    ),
    // A number is no part of another one.
    (&["text 4.50"], ""),
    (&["text 4"], "Nobody hears \"text 4\"."),
    (&["text 50"], "Nobody hears \"text 50\"."),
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
  src/main.aivl:13:43 · main.bad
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
