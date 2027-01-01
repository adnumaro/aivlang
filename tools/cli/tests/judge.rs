//! `aivk judge`: what it refuses in a page, where it says that the defect is, and what it
//! leaves alone. `just judge-check` compares its tree with the one of a browser.
mod projects;
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

fn project(source: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    projects::modules(
        dir.path(),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console']\ngrants=['Print']\n",
    );
    dir
}

fn judge(root: &Path, args: &[&str]) -> Output {
    Command::new(KIT)
        .arg("judge")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn report(root: &Path, args: &[&str]) -> Value {
    let out = judge(root, &[args, &["--json"]].concat());
    serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"))
}

const OUTSIDE: &str = "head: [], before: [], after: []";

/// Each page has what is wrong in its main element, and the sentence for it.
const DEFECTS: &[(&str, &str, &[&str])] = &[
    (
        "Y002 no-h1",
        r#"html.p("a")"#,
        &["The page has no html.h1. Put one in main: that says what the page is about."],
    ),
    (
        "Y002 second-h1",
        r#"html.h1("A"), html.h1("B")"#,
        &[
            "html.h1 \"B\" is the second html.h1, after \"A\". One says what the page is about. Write html.h2 here.",
        ],
    ),
    (
        "Y002 skipped-heading",
        r#"html.h1("A"), html.h3("B")"#,
        &[
            "html.h3 \"B\" comes after html.h1 \"A\", so a level is missing between them. Write html.h2 here.",
        ],
    ),
    (
        "Y002 empty-heading",
        r#"html.h1("A"), html.h2(" ")"#,
        &["html.h2 has no text, and a screen reader stops at it. Give it a text or take it out."],
    ),
    (
        "Y002 empty-heading",
        r#"html.h1(" "), html.h2("B")"#,
        &["html.h1 has no text, and a screen reader stops at it. Give it a text or take it out."],
    ),
    (
        "Y003 empty-link",
        r#"html.h1("A"), html.a("https://b.example", [])"#,
        &[
            "The link to \"https://b.example\" has no text, so a screen reader reads its address. Put html.text in html.a, or an html.img whose Alt says where it leads.",
        ],
    ),
    (
        "Y003 empty-link",
        r#"html.h1("A"), html.a("https://b.example", html.article(html.h2("B")))"#,
        &[
            "The link to \"https://b.example\" has no name, because browsers leave out the text of an html.article, html.figure or html.header inside a link. Put html.a inside that part, around the words that name it, such as its heading.",
        ],
    ),
    (
        "Y003 same-link-text",
        r#"html.h1("A"), html.a("https://b.example", "Edit"), html.a("https://c.example", " Edit"), html.a("https://d.example", "Edit")"#,
        &[
            "Two links say \"Edit\" and lead to \"https://b.example\" and \"https://c.example\". In a list of links nobody can tell them apart. Put in each text what the link is about, such as the name of the item.",
        ],
    ),
    (
        "Y003 fragment",
        r#"html.h1([html.id("top part"), "A"]), html.a(html.fragment("tóp"), ["B"])"#,
        &[
            "The link \"B\" leads to \"#t%C3%B3p\", and no part of the page has that id. Put html.id(\"tóp\") in the list of the part that it means.",
        ],
    ),
    (
        "Y004 blank-alt",
        r#"html.h1("A"), html.img("https://x.example/b.png", Alt(same(" ")), [])"#,
        &[
            "The Alt of the image \"https://x.example/b.png\" is blank. Say what the image shows, or write Decoration if it adds nothing.",
        ],
    ),
    (
        "Y005 same-id",
        r#"html.h1([html.id("a"), "A"]), html.p([html.id("a"), "B"])"#,
        &[
            "html.id(\"a\") stands on two parts, an html.h1 and this html.p. A link to it finds only the first. Give each its own id, from its data if a list builds them.",
        ],
    ),
    (
        "Y006 no-heads",
        r#"html.h1("A"), html.table(html.tbody(html.tr(html.td("1"))))"#,
        &[
            "html.table has no html.th, so nothing says what a cell means, and a browser can read it as no table. Put a row of html.th in html.thead, or make the first cell of each row html.th.",
        ],
    ),
    (
        "Y006 uneven-rows",
        r#"html.h1("A"), html.table([html.thead(html.tr([html.th("B"), html.th("C")])), html.tbody(html.tr(html.td("1")))])"#,
        &[
            "The number of columns in this html.tr is 1 and in the first one of the table 2, so cells stand under the wrong column. Give each row 2. An empty cell is html.td([]).",
        ],
    ),
    (
        // Its first cell holds the first column of the last row too.
        "Y006 uneven-rows",
        r#"html.h1("A"), html.table([html.thead(html.tr([html.th("B"), html.th([html.colspan(2), "C"])])), html.tbody([html.tr([html.th([html.rowspan(2), "D"]), html.td("1"), html.td("2")]), html.tr([html.td("3"), html.td("4"), html.td("5")])])])"#,
        &[
            "The number of columns in this html.tr is 4 and in the first one of the table 3, so cells stand under the wrong column. Give each row 3. An empty cell is html.td([]).",
        ],
    ),
    (
        "Y006 heads-in-body",
        r#"html.h1("A"), html.table(html.tbody([html.tr(html.th("B")), html.tr(html.td("1"))]))"#,
        &[
            "Every cell of this html.tr is html.th, and the row stands in html.tbody. Put it in html.thead if it names the columns, or write html.td for what is data.",
        ],
    ),
    (
        "Y006 empty-th",
        r#"html.h1("A"), html.table([html.thead(html.tr([html.th([]), html.th("B")])), html.tbody(html.tr([html.th("C"), html.td("1")]))])"#,
        &[
            "This html.th has no text, so it names nothing. Write html.td([]) for a corner without a name.",
        ],
    ),
    (
        "Y006 empty-table",
        r#"html.h1("A"), html.table([html.thead(html.tr(html.th("B"))), html.tbody([])])"#,
        &[
            "html.table has no row of data, so nobody can tell whether there is nothing or something is missing. When there are no rows, write a sentence in its place, as html.p(\"No results\").",
        ],
    ),
    (
        "Y006 table-order",
        r#"html.h1("A"), html.table([html.tbody(html.tr([html.th("B"), html.td("1")])), html.caption("C")])"#,
        &[
            "html.caption stands after html.tbody, so what a person hears first depends on the browser. html.table takes html.caption, html.thead, html.tbody and html.tfoot in this order.",
        ],
    ),
    (
        "Y006 second-group",
        r#"html.h1("A"), html.table([html.caption("B"), html.caption("C"), html.tbody(html.tr([html.th("B"), html.td("1")]))])"#,
        &["html.table has a second html.caption, and it takes one. Put what is in both in one."],
    ),
    (
        "Y007 same-landmark",
        r#"html.h1("A"), html.nav("Main", "B"), html.nav(" Main", "C"), html.nav("Other", "D")"#,
        &[
            "The page has two html.nav with the name \"Main\", and a person who jumps from one to the next cannot tell them apart. Give each a name of its own.",
        ],
    ),
    (
        "Y007 same-landmark",
        r#"html.h1("A"), html.aside("Related", "B"), html.section(html.aside("Related", "C"))"#,
        &[
            "The page has two html.aside with the name \"Related\", and a person who jumps from one to the next cannot tell them apart. Give each a name of its own.",
        ],
    ),
    (
        "Y007 blank-name",
        r#"html.h1("A"), html.nav(same(" "), ["B"])"#,
        &[
            "The name of this html.nav is blank, so a person who jumps to it does not hear what it is. Give it a name, as in html.nav(\"Contents\", [...]).",
        ],
    ),
    // Without a name it is no landmark here, and a zero width space is no word.
    (
        "Y007 blank-name",
        r#"html.h1("A"), html.section(html.aside(same("\u{200B}"), ["B"]))"#,
        &[
            "The name of this html.aside is blank, so a person who jumps to it does not hear what it is. Give it a name, as in html.aside(\"Contents\", [...]).",
        ],
    ),
    (
        "Y008 empty-list",
        r#"html.h1("A"), html.ul([])"#,
        &[
            "html.ul is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p(\"No results\").",
        ],
    ),
    (
        "Y008 no-term",
        r#"html.h1("A"), html.dl(html.dd("B"))"#,
        &[
            "html.dd \"B\" has no html.dt before it, so it describes nothing. Put html.dt with the term before it.",
        ],
    ),
    (
        "Y008 no-description",
        r#"html.h1("A"), html.dl([html.dt("B"), html.dd("b"), html.dt("C")])"#,
        &["html.dt \"C\" has no html.dd after it. Put html.dd with what the term means after it."],
    ),
    (
        "Y008 second-caption",
        r#"html.h1("A"), html.figure([html.figcaption("B"), html.figcaption("C")])"#,
        &["html.figcaption \"C\" is the second one of its html.figure. Put both texts in one."],
    ),
    (
        "Y011 empty-summary",
        r#"html.h1("A"), html.details(html.summary(html.strong([])), html.p("B"))"#,
        &["This html.summary has no text, so nobody hears what it opens. Put html.text into it."],
    ),
    (
        "Y011 other-words",
        r#"html.h1("A"), html.popover(html.summary([html.label("Delete all"), html.text("Keep all")]), html.p("B"))"#,
        &[
            "This button shows \"Keep all\" and a person who hears it gets \"Delete all\". Put every word that it shows into html.label, and add what is missing, as in html.label(\"Rename Boat\") for \"Rename\".",
        ],
    ),
    (
        "Y011 empty-label",
        r#"html.h1("A"), html.progress(same(" "), 1, 2)"#,
        &[
            "This html.progress has no words, so nobody knows what it is so much of. Give it a name, as in html.progress(\"Berths taken\", 62, 100).",
        ],
    ),
    (
        "Y004 blank-alt",
        r#"html.h1("A"), html.svg(1, 1, Alt(same(" ")), html.shape("M1 1"))"#,
        &[
            "The Alt of this html.svg is blank. Say what the drawing shows, or write Decoration if it adds nothing.",
        ],
    ),
    (
        "Y007 blank-name",
        r#"html.h1("A"), html.group(same(" "), html.p("B"))"#,
        &[
            "The name of this html.group is blank, so nobody hears what belongs together. Give it a name, as in html.group(\"Days\", [...]).",
        ],
    ),
    (
        "Y003 empty-link",
        r#"html.h1("A"), html.a("https://b.example", html.svg(1, 1, Decoration, html.shape("M1 1")))"#,
        &[
            "The link to \"https://b.example\" has no text, so a screen reader reads its address. Put html.text in html.a, or an html.img whose Alt says where it leads.",
        ],
    ),
    (
        "Y011 empty-summary",
        r#"html.h1("A"), html.popover(html.summary(html.strong([])), html.p("B"))"#,
        &["This html.summary has no text, so nobody hears what it opens. Put html.text into it."],
    ),
    (
        "Y011 empty-close",
        r#"html.h1("A"), html.popover(html.summary("B"), html.close(html.strong([])))"#,
        &["This html.close has no text, so nobody hears what it does. Put html.text into it."],
    ),
    (
        "Y003 same-button-text",
        r#"html.h1("A"), html.popover(html.summary("More"), html.p("B")), html.popover(html.summary("More"), html.p("C"))"#,
        &[
            "Two buttons say \"More\" and open different things. In a list of buttons nobody can tell them apart. Put in each text what it is about, such as the name of the item.",
        ],
    ),
    (
        "Y005 same-box",
        r#"html.h1("A"), html.popover(html.summary("More"), html.p("B")), html.popover(html.summary("More"), html.p("B"))"#,
        &[
            "Two html.popover of this page hold the same, so the button of the second one opens the first. Write it once, or put an html.id in the list of each.",
        ],
    ),
    (
        "Y008 empty-box",
        r#"html.h1("A"), html.popover(html.summary("B"), [])"#,
        &[
            "This html.popover is empty, so its button opens nothing. Put into its list what it shows, or leave it out when there is nothing.",
        ],
    ),
    (
        "Y012 no-close",
        r#"html.h1("A"), html.dialog(html.summary("B"), [html.p("C"), html.popover(html.summary("D"), html.close("E"))])"#,
        &[
            "This html.dialog has no html.close, so somebody without a keyboard may not get out of it. Put html.close(\"...\") in its list.",
        ],
    ),
    (
        "Y001 language",
        r#"html.h1([html.lang("english"), "A"])"#,
        &[
            "html.lang(\"english\") names no language. Write the code of the language of this part, such as \"en\" or \"pt-BR\".",
        ],
    ),
];

#[test]
fn each_defect_is_refused_with_its_repair() {
    // A blank text for a person does not compile where it stands in the source.
    let mut source = String::from("main!Print = \"\" |> print\nsame text = text\n");
    for (at, (_, main, _)) in DEFECTS.iter().enumerate() {
        source +=
            &format!("page{at} = Html(lang: \"en\", title: \"T\", main: [{main}], {OUTSIDE})\n");
    }
    for (name, lang, title) in [("tongue", "jp", "T"), ("blank", "en", " ")] {
        source += &format!(
            "{name} = Html(lang: \"{lang}\", title: \"{title}\", main: html.h1(\"A\"), {OUTSIDE})\n"
        );
    }
    source += "heads = Html(lang: \"en\", title: \"T\", head: [], before: [html.header(\"a\"), html.header(\"b\")], main: html.h1(\"A\"), after: [])\n";
    let dir = project(&source);
    let report = report(dir.path(), &[]);
    assert_eq!(report["ok"], false);
    let findings = report["findings"].as_array().unwrap();
    let said = |page: &str| -> Vec<(String, String)> {
        let own = findings
            .iter()
            .filter(|one| one["pages"].as_array().unwrap().contains(&page.into()));
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        own.map(|one| {
            (
                format!("{} {}", text(&one["code"]), text(&one["rule"])),
                text(&one["message"]),
            )
        })
        .collect()
    };
    for (at, (rule, main, messages)) in DEFECTS.iter().enumerate() {
        let expected: Vec<_> = messages
            .iter()
            .map(|message| (rule.to_string(), message.to_string()))
            .collect();
        assert_eq!(said(&format!("main.page{at}")), expected, "{main}");
    }
    let one = |page| said(page).into_iter().next().unwrap();
    assert_eq!(one("main.tongue"), ("Y001 language".into(), "lang: of Html is \"jp\" and names no language. Write the code of the language of the page, such as \"en\" or \"pt-BR\".".into()));
    assert_eq!(one("main.blank"), ("Y001 title".into(), "The page has a blank title. Say in title: of Html what this page has that the others have not.".into()));
    assert_eq!(one("main.heads"), ("Y007 same-landmark".into(), "The page has a second html.header, and a person who jumps from one to the next cannot tell them apart. Put both in one, or this one in the html.article or html.section that it belongs to.".into()));
    assert_eq!(findings.len(), DEFECTS.len() + 3);
}

/// Pages that look like a defect and are none.
#[test]
fn what_a_person_can_use_is_accepted() {
    let mut source = String::from(
        "main!Print = \"\" |> print\nmenu name = html.summary(\"More about \" <> name), html.a(html.path([\"people\", name]), \"Open\") |> html.popover\nrow id = [html.id(id), html.a(\"https://ana.example\", \"Ana\")] |> html.li\nplain text = html.li([text])\nto name = html.li(html.a(html.path([\"people\", name]), [name]))\n",
    );
    let clean = [
        // A card whose link holds a heading, and two links with one text and one address.
        r#"html.a("https://b.example", [html.h2("B"), html.p("C")]), html.a("https://c.example", "C"), html.a("https://c.example", "C")"#,
        r##"html.a(html.fragment(""), ["Start"]), html.a(html.fragment("top"), ["Up"]), html.p([html.id("a b"), html.a(html.fragment("a b"), ["Here"])])"##,
        r#"html.table([html.thead(html.tr([html.td([]), html.th("B")])), html.tbody(html.tr([html.th("C"), html.td("1")])), html.tbody(html.tr([html.th("D"), html.td([])])), html.tfoot(html.tr([html.th("Sum"), html.td("1")]))])"#,
        r#"html.article([html.header(html.h2("B")), html.footer("C")]), html.article([html.header(html.h2("D")), html.aside("G", "E"), html.aside("H", "F")])"#,
        r#"html.a("https://b.example", html.img("https://x.example/b.png", Alt("B"), [])), html.img("https://x.example/c.png", Decoration, [])"#,
        r#"html.h2("B"), html.h3("C"), html.h2("D"), html.dl([html.dt("E"), html.dt("F"), html.dd("G"), html.dd("H")])"#,
        // Cells over several columns and rows, and one that goes past the end of its group.
        r#"html.table([html.thead([html.tr([html.th([html.rowspan(2), "B"]), html.th([html.colspan(2), "C"])]), html.tr([html.th("D"), html.th("E")])]), html.tbody([html.tr([html.th("F"), html.td([html.colspan(2), html.rowspan(9), "1"])]), html.tr(html.th("G"))]), html.tbody(html.tr([html.th("H"), html.td("2"), html.td("3")]))])"#,
        r#"html.details(html.summary("B"), [html.id("b"), html.p("C")]), html.details(html.summary("D"), [html.id("d"), html.a("https://e.example", "E")])"#,
        // A sign with words for it, a short text with the whole one, and an icon with either.
        r#"html.a("https://b.example", [html.label("Monday 5 January"), html.text("Mon 5")]), html.a("https://c.example", html.svg(1, 1, Alt("Find"), html.shape("M1 1"))), html.popover(html.summary([html.label("One more"), html.text("+")]), html.p("B")), html.popover(html.summary([html.label("One less"), html.svg(1, 1, Decoration, html.shape("M1 1"))]), html.p("C"))"#,
        // Nobody meets the links of two popovers in one list, and a row with one needs no id.
        r#"html.ul([html.li(menu("b")), html.li(menu("c"))]), html.dialog(html.summary("D"), [html.close("No"), html.p("E")])"#,
        // Only one of these holds a link, or their ids or their links tell them apart.
        r#"html.ul([plain("b"), plain("c")]), html.ul([row("d"), row("e")]), html.ol([to("f"), to("g")])"#,
    ];
    for (at, main) in clean.iter().enumerate() {
        source += &format!(
            "page{at} = Html(lang: \"en\", title: \"T\", head: [], before: html.header(\"a\"), main: [html.h1(\"A\"), {main}], after: html.footer(\"z\"))\n"
        );
    }
    let dir = project(&source);
    let report = report(dir.path(), &[]);
    assert_eq!(report["findings"], serde_json::json!([]));
    let out = judge(dir.path(), &[]);
    assert_eq!(
        (out.status.code(), &*String::from_utf8_lossy(&out.stdout)),
        (Some(0), "OK · 11 pages\n")
    );
}

fn said(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// The place is the call in the file, also where the Kit corrects the source, and a defect of
/// a layout counts once.
#[test]
fn a_finding_names_the_call_and_the_function() {
    let source = "main!Print = \"\" |> print
one = page(html.p(\"a\"))
two = [html.p(\"b\"), html.h1(\"B\")] |> page
page parts = Html(lang: \"en\", title: \"T\", head: [], before: [html.nav(\"Site\", \"c\"), menu(\"d\")], main: parts, after: [])
menu name = html.nav(\"Site\", [name])
";
    let dir = project(source);
    let text = said(&judge(dir.path(), &[]));
    assert_eq!(text, "Y002 · The page has no html.h1. Put one in main: that says what the page is about.
  src/main.aivl:4:14 · main.page · main.one
  | page parts = Html(lang: \"en\", title: \"T\", head: [], before: [html.nav(\"Sit
  |              ^
Y007 · The page has two html.nav with the name \"Site\", and a person who jumps from one to the next cannot tell them apart. Give each a name of its own.
  src/main.aivl:5:13 · main.menu · main.one and 1 more
  | menu name = html.nav(\"Site\", [name])
  |             ^
2 findings in 2 pages
");
    let report = report(dir.path(), &["--page", "main.two"]);
    assert_eq!(report["pages"], serde_json::json!(["main.two"]));
    assert_eq!(report["findings"].as_array().unwrap().len(), 1);
    assert_eq!(report["findings"][0]["function"], "main.menu");
    assert_eq!(
        (
            &report["findings"][0]["line"],
            &report["findings"][0]["column"]
        ),
        (&5.into(), &13.into())
    );
    // Nothing was written.
    assert_eq!(
        fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
        source
    );
}

#[test]
fn a_page_that_nobody_judged_is_no_success() {
    let page = |name: &str| {
        format!("Html(lang: \"en\", title: \"T\", main: html.h1([{name}]), {OUTSIDE})")
    };
    let dir = project("main!Print = \"\" |> print\n");
    let text = said(&judge(dir.path(), &[]));
    assert!(
        text.starts_with("Y010 · No equation without parameters gives an Html"),
        "{text}"
    );
    let dir = project(&format!(
        "main!Print = \"\" |> print\ntown name = {}\nplace name = {}\nlima = town(\"Lima\")\n",
        page("name"),
        page("name")
    ));
    let text = said(&judge(dir.path(), &[]));
    assert_eq!(
        text,
        "Y010 · main.place gives an Html, and no page that was judged comes from it. Call it with example values in an equation without parameters.\n1 finding in 1 page\n"
    );
    let out = judge(dir.path(), &["--page", "main.lima"]);
    assert!(out.status.success(), "{out:?}");
    let text = said(&judge(dir.path(), &["--page", "main.town"]));
    assert!(
        text.starts_with("Y010 · main.town is no equation without parameters"),
        "{text}"
    );
}

#[test]
fn the_tree_says_what_a_person_gets() {
    let main = r#"html.h1("Fares"), html.p(["From ", html.strong("Lima"), ". ", html.a("https://rules.example", "The rules"), "."]), html.ul([html.li("Cash"), html.li([html.h2("Card"), html.p("Say \"yes\"")])]), html.table([html.caption("Prices"), html.thead(html.tr([html.th("To"), html.th("Euros")])), html.tbody(html.tr([html.th(html.a("https://quito.example", "Quito")), html.td("30")]))]), html.a("https://help.example", [html.h2("Help"), html.p("Ask us")]), html.img("https://x.example/a.png", Alt("A map"), []), html.img("https://x.example/b.png", Decoration, []), html.details(html.summary([html.strong("Who"), " pays?"]), html.p(["You, until ", html.time(Day(year: 2027, month: 1, day: 4), ["Monday"]), "."])), html.table(html.tbody(html.tr([html.th([html.rowspan(2), "Bus"]), html.td(html.colspan(3))]))), html.div(html.div("End")), html.hr"#;
    let dir = project(&format!(
        "main!Print = \"\" |> print\npage = Html(lang: \"en\", title: \"Fares\", head: [], before: [], main: [{main}], after: html.footer(\"2026\"))\n"
    ));
    projects::fill(dir.path(), "modules/main", &["imports+=aiv/day"]);
    let out = judge(dir.path(), &["--tree"]);
    let tree = "page Fares
 language en
 main
  heading 1 Fares
  text From Lima.
  link The rules
   to https://rules.example
  text .
  listitem
   text Cash
  listitem
   heading 2 Card
   text Say \"yes\"
  table Prices
   row
    columnheader To
    columnheader Euros
   row
    rowheader Quito
     link Quito
      to https://quito.example
    cell 30
  link Help Ask us
   to https://help.example
   heading 2 Help
  image A map
  group
   summary Who pays?
   text You, until Monday.
  table
   row
    rowheader Bus
     rows 2
    cell
     columns 3
  text End
  separator
 contentinfo
  text 2026";
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{tree}\nOK · 1 page\n")
    );
    assert_eq!(report(dir.path(), &["--tree"])["trees"]["main.page"], tree);
}

const SITE: &str = r#"view!Clock which = case which
  Home -> frame("Home", [now()])
  Prices -> frame("Prices", html.p("90 euros"))
  Tasks(sort, page) -> frame(f"Tasks, page $page:d", html.h3([sorted(sort)]))
  Town("Atlantis") -> Error(Nil)
  Town(name) -> frame(name, html.img("https://x.example/a.png", Alt(name), []))
  Member(..) -> frame("Member", [])
now!Clock =
  time = clock.now()
  html.text(f"$time:d")
sorted sort = case sort
  Due -> "By date"
  Price -> "By price"
towns = [Town("São Paulo")]
lost = whole("Nothing here", html.h2([]))
frame title parts = whole(title, parts) |> Ok
whole title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1([title]), ..parts], after: [])
"#;

fn built(types: &str, source: &str, form: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/sitemap.aivl"), types).unwrap();
    fs::write(root.join("src/site.aivl"), source).unwrap();
    projects::modules(
        root,
        "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view','towns','lost']\nimports=['aiv/html','aiv/clock','sitemap']\ncalls=[]\ngrants=['Clock']\n",
    );
    projects::fill(root, "pages/sitemap", form);
    dir
}

/// A choice names its own field and needs distinct words only in its own group.
/// A Boolean inside the group has a label and a hidden input of its own.
#[test]
fn each_group_has_only_its_own_choices() {
    let types = "Page = Trips(cabin Cabin, extras List(Extra), bus Bool)\nCabin = Small | Large\nExtra = Food | Bike\n";
    let form = ["view=site.view", "Trips.path=/", "Trips.state=cabin Small, extras none, bus false"];
    let source = r#"view page = case page
  Trips(cabin, extras, bus) -> frame(html.form(Trips(cabin, extras, bus), searching))
frame form = Html(lang: "en", title: "Trips", head: [], before: [], main: [html.h1("Trips"), form], after: [])
searching cabin extras bus =
  more = ui.checkboxes(extras, "With", [html.choice(Food, "Small"), html.choice(Bike, "Bike")], [])
  tick = ui.checkbox(bus, "Large", [])
  room = html.radios(cabin, "Cabin", [html.label_for(cabin, []), html.div([more, tick]), html.p(html.choice(Small, "Small")), html.choice(Large, "Large")], [])
  [room, html.submit("Show")]
towns = [Trips(cabin: Small, extras: [], bus: False)]
lost = frame(html.p("Lost"))
"#;
    let inspect = |source: &str| report(built(types, source, &form).path(), &["--page", "/"]);
    for correct in [source.to_owned(), source.replace("[more, tick]", "[tick, more]")] {
        let report = inspect(&correct);
        assert_eq!(report["ok"], true, "{report:#}");
    }
    let outer = r#", html.p(html.choice(Small, "Small")), html.choice(Large, "Large")"#;
    let inner = r#"html.choice(Food, "Small"), html.choice(Bike, "Bike")"#;
    for (from, to, rule, group) in [
        (outer, "", "no-choices", "Cabin"),
        (inner, "", "no-choices", "With"),
        (r#"Large, "Large""#, r#"Large, "Small""#, "same-choice", "Cabin"),
        (r#"Bike, "Bike""#, r#"Bike, "Small""#, "same-choice", "With"),
    ] {
        let report = inspect(&source.replace(from, to));
        let findings = report["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "{report:#}");
        assert_eq!(findings[0]["code"], "Y011", "{report:#}");
        assert_eq!(findings[0]["rule"], rule, "{report:#}");
        assert!(findings[0]["message"].as_str().unwrap().contains(&format!("\"{group}\"")), "{report:#}");
    }
}

/// A site with a page of each kind: one that reads the clock, one without fields, one with a
/// state, and two with a field in the path, of which only one has values.
fn site(form: &[&str]) -> TempDir {
    let types = "Page = Home | Prices | Tasks(sort Sort, page Int) | Town(name String) | Member(team Int)\nSort = Due | Price\n";
    let paths = [
        "view=site.view",
        "Home.path=/",
        "Prices.path=/prices/",
        "Tasks.path=/tasks/",
        "Tasks.state=sort Due, page 1",
        "Town.path=/towns/{name}/",
        "Member.path=/teams/{team}/",
        "img=https://x.example",
    ];
    built(types, SITE, &[&paths, form].concat())
}

/// A script must not take it for a success. With a sample there is a page to judge.
#[test]
fn a_page_with_an_effect_is_judged_by_its_sample() {
    let way = "the data comes from an effect: Clock. Put what builds the page into a function without effects that takes the data, and call it with sample values in an equation without parameters, as sample = tasks([Task(\"Paint\")])";
    let source = |more: &str| {
        format!(
            "view!Clock which = case which\n  Home -> now()\nnow!Clock = clock.now() |> page\npage time Int = Html(lang: \"en\", title: \"Now\", head: [], before: [], main: html.h1(f\"$time:d\"), after: [])\ntowns = []\nlost = \"\"\n{more}"
        )
    };
    let form = ["view=site.view", "Home.path=/"];
    let dir = built("Page = Home\n", &source(""), &form);
    let text = said(&judge(dir.path(), &[]));
    assert_eq!(
        text,
        format!(
            "Y010 · Nothing of this site was judged.\nHome · Not judged, because {way}.\n1 finding in 0 pages · 1 not judged\n"
        )
    );
    let all = report(dir.path(), &[]);
    assert_eq!(all["ok"], false);
    assert_eq!(
        all["not_judged"],
        serde_json::json!([{"pages":["Home"], "why":way}])
    );

    let dir = built("Page = Home\n", &source("sample = page(7)\n"), &form);
    let out = judge(dir.path(), &[]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text,
        format!("Home · Not judged, because {way}.\nOK · 1 page · 1 not judged\n")
    );
    let line = text.lines().next().unwrap();
    let count = tiktoken_rs::o200k_base_singleton().encode_ordinary(line);
    println!("not judged o200k_base {}", count.len());
    let sample = report(dir.path(), &["--tree"]);
    assert_eq!(
        sample["trees"]["site.sample"],
        "page Now\n language en\n main\n  heading 1 7"
    );
    let one = report(dir.path(), &["--page", "site.sample"]);
    assert_eq!(one["pages"], serde_json::json!(["site.sample"]));

    // A defect of the function is found in its sample, and no real data is needed.
    let blank = source("sample = page(7)\n").replace("title: \"Now\"", "title: \"\"");
    let text = said(&judge(built("Page = Home\n", &blank, &form).path(), &[]));
    assert!(
        text.starts_with("Y001 · The page has a blank title.")
            && text.contains(" · site.page · site.sample\n"),
        "{text}"
    );
}

/// The pages of a site at their addresses. A page that nobody can compute is named with the
/// reason, and does not count as a defect.
#[test]
fn a_site_is_judged_page_by_page() {
    let dir = site(&["write=site.towns", "missing=site.lost"]);
    let text = said(&judge(dir.path(), &[]));
    assert_eq!(text, "Y002 · html.h3 \"By date\" comes after html.h1 \"Tasks, page 1\", so a level is missing between them. Write html.h2 here.
  src/site.aivl:4:54 · site.view · /tasks/
  |   Tasks(sort, page) -> frame(f\"Tasks, page $page:d\", html.h3([sorted(sort)
  |                                                      ^
Y002 · html.h2 has no text, and a screen reader stops at it. Give it a text or take it out.
  src/site.aivl:15:30 · site.lost · 404.html
  | lost = whole(\"Nothing here\", html.h2([]))
  |                              ^
Home · Not judged, because the data comes from an effect: Clock. Put what builds the page into a function without effects that takes the data, and call it with sample values in an equation without parameters, as sample = tasks([Task(\"Paint\")]).
Member · Not judged, because the address has a field, and site.towns has no value for it. Add one there, or judge one address with --page.
2 findings in 4 pages · 2 not judged
");
    let all = report(dir.path(), &["--tree"]);
    assert_eq!(
        all["pages"],
        serde_json::json!([
            "/prices/",
            "/tasks/",
            "/towns/S%C3%A3o%20Paulo/",
            "404.html"
        ])
    );
    let tree = "page São Paulo\n language en\n address /towns/S%C3%A3o%20Paulo/\n main\n  heading 1 São Paulo\n  image São Paulo";
    assert_eq!(all["trees"]["/towns/S%C3%A3o%20Paulo/"], tree);
}

/// The source does not have the address of such an image, and the finished page does. No browser
/// shows it, because the host allows it none of that site.
#[test]
fn an_image_from_data_needs_a_site_that_the_contract_lists() {
    let source = r#"view which = case which
  Town(name) -> Html(lang: "en", title: name, head: icon(name), before: [], main: [html.h1(name), photo(name)], after: [])
photo name = case html.url("https://x.example/a.png?name=" <> name)
  Ok(address) -> html.img(address, Alt(name), [])
  Error(Nil) -> html.p("No image")
icon name = case html.url("https://y.example/" <> name)
  Ok(address) -> html.icon(address)
  Error(Nil) -> html.description(name)
towns = [Town("Lima"), Town("Quito")]
lost = photo("Lima")
"#;
    let form = ["view=site.view", "write=site.towns", "Town.path=/towns/{name}/"];
    let dir = built("Page = Town(name String)\n", source, &form);
    let text = said(&judge(dir.path(), &[]));
    for (address, site, place) in [
        ("x.example/a.png?name=Lima", "x.example", "4:18 · site.photo"),
        ("y.example/Lima", "y.example", "2:17 · site.view"),
    ] {
        let says = format!("H008 · \"https://{address}\" is an image of another site, and a page shows only those of the sites that its contract lists. Put the file in static/ and write its address there, or list that site: aivk form pages/sitemap img+=https://{site}\n  src/site.aivl:{place} · /towns/Lima/ and 1 more\n");
        assert!(text.contains(&says), "{text}");
    }
    projects::fill(dir.path(), "pages/sitemap", &["img=https://x.example, https://y.example"]);
    let out = judge(dir.path(), &[]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "OK · 2 pages\n");
}

#[test]
fn one_address_is_judged_also_without_a_file() {
    let dir = site(&["write=site.towns", "missing=site.lost"]);
    for address in ["/teams/7/", "/prices/"] {
        let out = judge(dir.path(), &["--page", address]);
        let text = String::from_utf8(out.stdout).unwrap();
        assert_eq!((out.status.code(), &*text), (Some(0), "OK · 1 page\n"));
    }
    let tree = report(
        dir.path(),
        &["--tree", "--page", "/tasks/?sort=price&page=2"],
    );
    assert_eq!(
        tree["trees"]["/tasks/?sort=price&page=2"],
        "page Tasks, page 2\n language en\n address /tasks/?sort=price&page=2\n main\n  heading 1 Tasks, page 2\n  heading 3 By price"
    );
    for (address, why) in [
        (
            "/",
            "/ cannot be judged, because the data comes from an effect: Clock. Put what builds the page into a function without effects that takes the data, and call it with sample values in an equation without parameters, as sample = tasks([Task(\"Paint\")]).",
        ),
        (
            "/towns/Atlantis/",
            "/towns/Atlantis/ cannot be judged, because site.view gives an Error there.",
        ),
        (
            "/nowhere/",
            "/nowhere/ leads to no page of this site. aivk inspect lists the address of each page.",
        ),
        (
            "prices",
            "prices is no equation without parameters and effects that gives an Html or a case, and an address of this site starts with /. aivk judge without --page finds all of them.",
        ),
    ] {
        let text = said(&judge(dir.path(), &["--page", address]));
        assert_eq!(text, format!("Y010 · {why}\n"));
    }
    let text = said(&judge(dir.path(), &["--page", "404.html"]));
    assert!(text.ends_with("1 finding in 1 page\n"), "{text}");
    let text = said(&judge(site(&[]).path(), &["--page", "404.html"]));
    assert_eq!(
        text,
        "Y010 · This site names no page for an address that leads to none. Name one with aivk form pages/sitemap missing=MODULE.VALUE.\n"
    );
}

/// The answer that a model reads after each build, and the tree of each page beside its HTML.
#[test]
fn the_answers_are_short() {
    let dir = projects::example("pages");
    let count = |text: &str| {
        tiktoken_rs::o200k_base_singleton()
            .encode_ordinary(text)
            .len()
    };
    let built = Command::new(KIT).arg("build").arg(dir.path()).output();
    assert!(built.as_ref().unwrap().status.success(), "{built:?}");
    let report = report(dir.path(), &["--tree"]);
    for page in ["/", "/blog/how-we-count-berths/", "/wiki/lighthouses/"] {
        let file = dir.path().join(format!("build/main{page}index.html"));
        let html = fs::read_to_string(file).unwrap();
        let tree = report["trees"][page].as_str().unwrap();
        println!(
            "{page} o200k_base {} for the HTML, {} for the tree",
            count(&html),
            count(tree)
        );
        assert!(count(tree) < count(&html), "{page}");
    }
    let out = judge(dir.path(), &[]);
    println!(
        "clean o200k_base {}",
        count(&String::from_utf8_lossy(&out.stdout))
    );
    assert!(out.status.success(), "{out:?}");
    for (file, from, to) in [
        (
            "landing",
            "html.h2(\"Three steps\")",
            "html.h4(\"Three steps\")",
        ),
        (
            "article",
            "[html.id(id), html.text(title)] |> html.h2",
            "html.h2(html.id(id))",
        ),
        ("wiki", "html.td(f\"$year:d\"), ", ""),
    ] {
        let dir = projects::example("pages");
        projects::edit(dir.path(), &format!("src/{file}.aivl"), from, to);
        // The cases of the example notice some of these too.
        fs::remove_file(dir.path().join("src/cases.aivl")).unwrap();
        fs::remove_file(dir.path().join("contracts/modules/cases.aivf")).unwrap();
        let text = said(&judge(dir.path(), &[]));
        println!("{file} o200k_base {}\n{text}", count(&text));
        assert!(
            text.contains(&format!("  src/{file}.aivl:"))
                && text.ends_with("1 finding in 5 pages\n"),
            "{text}"
        );
    }
}

/// A view that never ends and one that takes all the memory are findings, and the other pages
/// are judged as before.
#[test]
fn a_page_that_never_ends_is_a_finding() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/sitemap.aivl"), "Page = Home | Slow | Large\n").unwrap();
    let view = "view page = case page\n  Home -> frame(\"Home\")\n  Slow -> 0 |> forever frame\n  Large -> 0,[] |> more frame\nforever n =\n  n < 0 -> \"never\"\n  _ -> forever(n + 1)\nmore n all =\n  n < 0 -> last(all)\n  _ -> more(n + 1, [n, ..all])\nlast all = case all\n  [] -> \"none\"\n  _ -> \"some\"\nsample = 0 |> forever frame\nframe title = Html(lang: \"en\", title, head: [], before: [], main: html.h1(title), after: [])\n";
    fs::write(root.join("src/site.aivl"), view).unwrap();
    projects::modules(root, "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view','sample']\nimports=['aiv/html','sitemap']\ncalls=[]\n");
    projects::fill(root, "pages/sitemap", &["view=site.view", "Home.path=/", "Slow.path=/slow/", "Large.path=/large/"]);
    let out = judge(root, &[]);
    let text = said(&out);
    assert!(!out.status.success());
    for line in ["Y015 · The view takes more than a second for /slow/.", "Y015 · The view needs too much memory for /large/.", "Y015 · The view takes more than a second for site.sample.", "\n3 findings in 4 pages\n"] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    let one = judge(root, &["--page", "/slow/"]);
    assert!(!one.status.success() && said(&one).contains("1 finding in 1 page"), "{one:?}");
}

/// A site whose front page has this in its main element, and a page that needs the clock.
fn clocked(front: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/sitemap.aivl"), "Page = Home | Now\n").unwrap();
    let view = format!("view!Clock page = case page\n  Home -> frame([{front}])\n  Now -> clock.now() |> told\ntold time = frame(html.h1(f\"$time:d\"))\nframe main = Html(lang: \"en\", title: \"T\", {OUTSIDE}, main)\n");
    fs::write(root.join("src/main.aivl"), view).unwrap();
    projects::modules(root, "entry='main'\n[modules.sitemap]\nexports=[]\n[modules.main]\nexports=['view']\nimports=['aiv/html','aiv/clock','sitemap']\ncalls=[]\ngrants=['Clock']\n");
    projects::fill(root, "pages/sitemap", &["view=main.view", "Home.path=/", "Now.path=/now/"]);
    dir
}

/// `aivk check` with a cache in this folder.
fn check(root: &Path, args: &[&str], cache: &Path) -> (bool, String, String) {
    let mut kit = Command::new(KIT);
    let out = kit.arg("check").arg(root).args(args).env("XDG_CACHE_HOME", cache).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.success(), text(out.stdout), text(out.stderr))
}

/// The author asks for no judge. A page that needs a request is named and fails nothing.
#[test]
fn a_check_judges_the_pages_of_a_site() {
    let cache = tempfile::tempdir().unwrap();
    let dir = clocked("html.p(\"a\")");
    let root = dir.path();
    for _ in 0..2 {
        let (ok, said, why) = check(root, &[], cache.path());
        assert!(!ok && !said.contains("OK") && why.contains("Y002 · The page has no html.h1.") && why.contains("src/main.aivl:"), "{said}{why}");
        assert!(why.ends_with("1 finding in 1 page · 1 not judged\n"), "{why}");
    }
    let (ok, said, _) = check(root, &["--json"], cache.path());
    let info: Value = serde_json::from_str(&said).unwrap();
    assert!(!ok && info["ok"] == false && info["judged"]["findings"][0]["code"] == "Y002", "{info:#}");

    let dir = clocked("html.h1(\"A\")");
    let (ok, said, why) = check(dir.path(), &[], cache.path());
    assert!(ok && said.starts_with("OK · 2 modules") && said.contains("\nJudged · 1 page\nNow · Not judged, because "), "{said}{why}");
}

/// Pages that a check has found right are not judged again. What says so lies in the account of
/// whoever checks, where nobody else can write, and never in the project.
#[test]
fn a_check_judges_again_what_has_changed() {
    let cache = tempfile::tempdir().unwrap();
    let own = cache.path().join("aivk");
    let dir = clocked("html.h1(\"A\")");
    let root = dir.path();
    let kept = || fs::read_dir(&own).map_or(0, |all| all.count());
    let says = |text: &str| {
        let (ok, said, why) = check(root, &[], cache.path());
        assert!(ok && said.contains(text), "{said}{why}");
    };
    says("Judged · 1 page\n");
    assert_eq!(kept(), 1);
    assert!(!root.join("build/.judged").exists());
    // The second one reads the answer of the first.
    let file = fs::read_dir(&own).unwrap().next().unwrap().unwrap().path();
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\"cases\":0", "\"cases\":1").replace("[\"/\"]", "[\"/\",\"x\"]")).unwrap();
    says("Judged · 1 page · 1 case\n");
    // A file that is no answer says nothing.
    fs::write(&file, "{}").unwrap();
    says("Judged · 1 page\n");
    fs::create_dir(root.join("static")).unwrap();
    for (count, css) in [".a { color: red }", ".b { color: red }"].into_iter().enumerate() {
        fs::write(root.join("static/site.css"), css).unwrap();
        says("Judged · 1 page\n");
        assert_eq!(kept(), count + 2);
    }
    projects::fill(root, "pages/sitemap", &["Now.path=/later/"]);
    says("Judged · 1 page\n");
    assert_eq!(kept(), 4);
    // Nobody trusts a folder that others can open.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
        projects::fill(root, "pages/sitemap", &["Now.path=/sooner/"]);
        says("Judged · 1 page\n");
        assert_eq!(kept(), 4);
        fs::set_permissions(&own, fs::Permissions::from_mode(0o700)).unwrap();
    }
    projects::edit(root, "src/main.aivl", "html.h1(\"A\")", "html.p(\"A\")");
    assert!(!check(root, &[], cache.path()).0 && kept() == 4);
}
