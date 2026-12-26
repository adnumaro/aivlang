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
        r#"html.p(["a"])"#,
        &["The page has no html.h1. Put one in main: that says what the page is about."],
    ),
    (
        "Y002 second-h1",
        r#"html.h1(["A"]), html.h1(["B"])"#,
        &[
            "html.h1 \"B\" is the second html.h1, after \"A\". One says what the page is about. Write html.h2 here.",
        ],
    ),
    (
        "Y002 skipped-heading",
        r#"html.h1(["A"]), html.h3(["B"])"#,
        &[
            "html.h3 \"B\" comes after html.h1 \"A\", so a level is missing between them. Write html.h2 here.",
        ],
    ),
    (
        "Y002 empty-heading",
        r#"html.h1(["A"]), html.h2([" "])"#,
        &["html.h2 has no text, and a screen reader stops at it. Give it a text or take it out."],
    ),
    (
        "Y003 empty-link",
        r#"html.h1(["A"]), html.a(html.path(["b"]), [])"#,
        &[
            "The link to \"/b\" has no text, so a screen reader reads its address. Put html.text in html.a, or an html.img whose Alt says where it leads.",
        ],
    ),
    (
        "Y003 empty-link",
        r#"html.h1(["A"]), html.a(html.path(["b"]), [html.article([html.h2(["B"])])])"#,
        &[
            "The link to \"/b\" has no name, because browsers leave out the text of an html.article, html.figure or html.header inside a link. Put html.a inside that part, around the words that name it, such as its heading.",
        ],
    ),
    (
        "Y003 same-link-text",
        r#"html.h1(["A"]), html.a(html.path(["b"]), ["Edit"]), html.a(html.path(["c"]), [" Edit"]), html.a(html.path(["d"]), ["Edit"])"#,
        &[
            "Two links say \"Edit\" and lead to \"/b\" and \"/c\". In a list of links nobody can tell them apart. Put in each text what the link is about, such as the name of the item.",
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
        r#"html.h1(["A"]), html.img(html.path(["b.png"]), Alt(" "), [])"#,
        &[
            "The Alt of the image \"/b.png\" is blank. Say what the image shows, or write Decoration if it adds nothing.",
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
        r#"html.h1(["A"]), html.table([html.tbody([html.tr([html.td(["1"])])])])"#,
        &[
            "html.table has no html.th, so nothing says what a cell means, and a browser can read it as no table. Put a row of html.th in html.thead, or make the first cell of each row html.th.",
        ],
    ),
    (
        "Y006 uneven-rows",
        r#"html.h1(["A"]), html.table([html.thead([html.tr([html.th(["B"]), html.th(["C"])])]), html.tbody([html.tr([html.td(["1"])])])])"#,
        &[
            "The number of cells in this html.tr is 1 and in the first one of the table 2, so cells stand under the wrong column. Give each row 2. An empty cell is html.td([]).",
        ],
    ),
    (
        "Y006 heads-in-body",
        r#"html.h1(["A"]), html.table([html.tbody([html.tr([html.th(["B"])]), html.tr([html.td(["1"])])])])"#,
        &[
            "Every cell of this html.tr is html.th, and the row stands in html.tbody. Put it in html.thead if it names the columns, or write html.td for what is data.",
        ],
    ),
    (
        "Y006 empty-th",
        r#"html.h1(["A"]), html.table([html.thead([html.tr([html.th([]), html.th(["B"])])]), html.tbody([html.tr([html.th(["C"]), html.td(["1"])])])])"#,
        &[
            "This html.th has no text, so it names nothing. Write html.td([]) for a corner without a name.",
        ],
    ),
    (
        "Y006 empty-table",
        r#"html.h1(["A"]), html.table([html.thead([html.tr([html.th(["B"])])]), html.tbody([])])"#,
        &[
            "html.table has no row of data, so nobody can tell whether there is nothing or something is missing. When there are no rows, write a sentence in its place, as html.p([html.text(\"No results\")]).",
        ],
    ),
    (
        "Y006 table-order",
        r#"html.h1(["A"]), html.table([html.tbody([html.tr([html.th(["B"]), html.td(["1"])])]), html.caption(["C"])])"#,
        &[
            "html.caption stands after html.tbody, so what a person hears first depends on the browser. html.table takes html.caption, html.thead, html.tbody and html.tfoot in this order.",
        ],
    ),
    (
        "Y006 second-group",
        r#"html.h1(["A"]), html.table([html.caption(["B"]), html.caption(["C"]), html.tbody([html.tr([html.th(["B"]), html.td(["1"])])])])"#,
        &["html.table has a second html.caption, and it takes one. Put what is in both in one."],
    ),
    (
        "Y007 same-landmark",
        r#"html.h1(["A"]), html.nav(["B"]), html.nav(["C"])"#,
        &[
            "The page has a second html.nav, and a person who jumps from one to the next cannot tell them apart. Keep html.nav for the menu of the site, and write html.section with a heading for the other links.",
        ],
    ),
    (
        "Y007 same-landmark",
        r#"html.h1(["A"]), html.aside(["B"]), html.section([html.aside(["C"])]), html.aside(["D"])"#,
        &[
            "The page has a second html.aside, and a person who jumps from one to the next cannot tell them apart. Put both in one, or write html.section with a heading for this one.",
        ],
    ),
    (
        "Y008 empty-list",
        r#"html.h1(["A"]), html.ul([])"#,
        &[
            "html.ul is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p([html.text(\"No results\")]).",
        ],
    ),
    (
        "Y008 no-term",
        r#"html.h1(["A"]), html.dl([html.dd(["B"])])"#,
        &[
            "html.dd \"B\" has no html.dt before it, so it describes nothing. Put html.dt with the term before it.",
        ],
    ),
    (
        "Y008 no-description",
        r#"html.h1(["A"]), html.dl([html.dt(["B"]), html.dd(["b"]), html.dt(["C"])])"#,
        &["html.dt \"C\" has no html.dd after it. Put html.dd with what the term means after it."],
    ),
    (
        "Y008 caption-alone",
        r#"html.h1(["A"]), html.figcaption(["B"])"#,
        &[
            "html.figcaption \"B\" stands in no html.figure, so it describes nothing. Put it right inside html.figure with what it describes, or write html.p.",
        ],
    ),
    (
        "Y008 second-caption",
        r#"html.h1(["A"]), html.figure([html.figcaption(["B"]), html.figcaption(["C"])])"#,
        &["html.figcaption \"C\" is the second one of its html.figure. Put both texts in one."],
    ),
    (
        "Y001 language",
        r#"html.h1([html.lang("english"), "A"])"#,
        &[
            "html.lang(\"english\") names no language. Write the code of the language of this part, such as \"en\" or \"pt-BR\".",
        ],
    ),
    (
        "Y009 no-identity",
        r#"html.h1(["A"]), html.ul([item("a"), item("b")])"#,
        &[
            "Nothing tells the html.li of this list apart, because their links lead to the same places. When the page changes, a person who was in one of them loses the place. Give each an id from its data, as html.id(f\"item-$id:d\").",
        ],
    ),
];

const ITEM: &str = "item name = html.li([html.a(html.path([\"ana\"]), [\"Ana\"]), name])\n";

#[test]
fn each_defect_is_refused_with_its_repair() {
    let mut source = format!("main!Print = \"\" |> print\n{ITEM}");
    for (at, (_, main, _)) in DEFECTS.iter().enumerate() {
        source +=
            &format!("page{at} = Html(lang: \"en\", title: \"T\", main: [{main}], {OUTSIDE})\n");
    }
    for (name, lang, title) in [("tongue", "jp", "T"), ("blank", "en", " ")] {
        source += &format!(
            "{name} = Html(lang: \"{lang}\", title: \"{title}\", main: [html.h1([\"A\"])], {OUTSIDE})\n"
        );
    }
    source += "heads = Html(lang: \"en\", title: \"T\", head: [], before: [html.header([\"a\"]), html.header([\"b\"])], main: [html.h1([\"A\"])], after: [])\n";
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
        "main!Print = \"\" |> print\nrow id = html.li([html.id(id), html.a(html.path([\"ana\"]), [\"Ana\"])])\nplain text = html.li([text])\nto name = html.li([html.a(html.path([name]), [name])])\n",
    );
    let clean = [
        // A card whose link holds a heading, and two links with one text and one address.
        r#"html.a(html.path(["b"]), [html.h2(["B"]), html.p(["C"])]), html.a(html.path(["c"]), ["C"]), html.a(html.path(["c"]), ["C"])"#,
        r##"html.a(html.fragment(""), ["Start"]), html.a(html.fragment("top"), ["Up"]), html.p([html.id("a b"), html.a(html.fragment("a b"), ["Here"])])"##,
        r#"html.table([html.thead([html.tr([html.td([]), html.th(["B"])])]), html.tbody([html.tr([html.th(["C"]), html.td(["1"])])]), html.tbody([html.tr([html.th(["D"]), html.td([])])]), html.tfoot([html.tr([html.th(["Sum"]), html.td(["1"])])])])"#,
        r#"html.article([html.header([html.h2(["B"])]), html.footer(["C"])]), html.article([html.header([html.h2(["D"])]), html.aside(["E"]), html.aside(["F"])])"#,
        r#"html.a(html.path(["b"]), [html.img(html.path(["b.png"]), Alt("B"), [])]), html.img(html.path(["c.png"]), Decoration, [])"#,
        r#"html.h2(["B"]), html.h3(["C"]), html.h2(["D"]), html.dl([html.dt(["E"]), html.dt(["F"]), html.dd(["G"]), html.dd(["H"])])"#,
        // Only one of these holds a link, or their ids or their links tell them apart.
        r#"html.ul([plain("b"), plain("c")]), html.ul([row("d"), row("e")]), html.ol([to("f"), to("g")])"#,
    ];
    for (at, main) in clean.iter().enumerate() {
        source += &format!(
            "page{at} = Html(lang: \"en\", title: \"T\", head: [], before: [html.header([\"a\"])], main: [html.h1([\"A\"]), {main}], after: [html.footer([\"z\"])])\n"
        );
    }
    let dir = project(&source);
    let report = report(dir.path(), &[]);
    assert_eq!(report["findings"], serde_json::json!([]));
    let out = judge(dir.path(), &[]);
    assert_eq!(
        (out.status.code(), &*String::from_utf8_lossy(&out.stdout)),
        (Some(0), "OK · 7 pages\n")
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
one = page([html.p([\"a\"])])
two = page([html.p([\"b\"]), html.h1([\"B\"])])
page parts = Html(lang: \"en\", title: \"T\", head: [], before: [html.nav([\"c\"]), menu(\"d\")], main: parts, after: [])
menu name = html.nav([name])
";
    let dir = project(source);
    let text = said(&judge(dir.path(), &[]));
    assert_eq!(text, "Y002 · The page has no html.h1. Put one in main: that says what the page is about.
  src/main.aivl:4:14 · main.page
  | page parts = Html(lang: \"en\", title: \"T\", head: [], before: [html.nav([\"c\"
  |              ^
Y007 · The page has a second html.nav, and a person who jumps from one to the next cannot tell them apart. Keep html.nav for the menu of the site, and write html.section with a heading for the other links.
  src/main.aivl:5:13 · main.menu · 2 pages
  | menu name = html.nav([name])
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
        format!("Html(lang: \"en\", title: \"T\", main: [html.h1([{name}])], {OUTSIDE})")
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
    let main = r#"html.h1(["Fares"]), html.p(["From ", html.strong(["Lima"]), ". ", html.a(html.path(["rules"]), ["The rules"]), "."]), html.ul([html.li(["Cash"]), html.li([html.h2(["Card"]), html.p(["Say \"yes\""])])]), html.table([html.caption(["Prices"]), html.thead([html.tr([html.th(["To"]), html.th(["Euros"])])]), html.tbody([html.tr([html.th([html.a(html.path(["quito"]), ["Quito"])]), html.td(["30"])])])]), html.a(html.path(["help"]), [html.h2(["Help"]), html.p(["Ask us"])]), html.img(html.path(["a.png"]), Alt("A map"), []), html.img(html.path(["b.png"]), Decoration, []), html.div([html.div(["End"])]), html.hr"#;
    let dir = project(&format!(
        "main!Print = \"\" |> print\npage = Html(lang: \"en\", title: \"Fares\", head: [], before: [], main: [{main}], after: [html.footer([\"2026\"])])\n"
    ));
    let out = judge(dir.path(), &["--tree"]);
    let tree = "page \"Fares\" en
 main
  heading 1 \"Fares\"
  \"From Lima.\" link \"The rules\" /rules \".\"
  - \"Cash\"
  - heading 2 \"Card\"
    \"Say \\\"yes\\\"\"
  table \"Prices\"
   columns \"To\" | \"Euros\"
   row link \"Quito\" /quito | \"30\"
  link \"Help Ask us\" /help
   heading 2 \"Help\"
   \"Ask us\"
  image \"A map\"
  \"End\"
  separator
 contentinfo \"2026\"
";
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{tree}OK · 1 page\n")
    );
    assert_eq!(report(dir.path(), &["--tree"])["trees"]["main.page"], tree);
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
    let run = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .output()
        .unwrap();
    let html = String::from_utf8(run.stdout).unwrap();
    for (page, html) in ["front", "story", "lights"]
        .iter()
        .zip(html.split_inclusive("</html>\n"))
    {
        let report = report(dir.path(), &["--tree", "--page", &format!("main.{page}")]);
        let tree = report["trees"][format!("main.{page}")].as_str().unwrap();
        println!(
            "{page} o200k_base {} for the HTML, {} for the tree",
            count(html),
            count(tree)
        );
        assert!(count(tree) < count(html), "{page}");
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
            "html.h2([html.text(\"Three steps\")])",
            "html.h4([html.text(\"Three steps\")])",
        ),
        (
            "article",
            "html.h2([html.id(id), html.text(title)])",
            "html.h2([html.id(id)])",
        ),
        ("wiki", "html.td([html.text(f\"$year:d\")]), ", ""),
    ] {
        let dir = projects::example("pages");
        projects::edit(dir.path(), &format!("src/{file}.aivl"), from, to);
        let text = said(&judge(dir.path(), &[]));
        println!("{file} o200k_base {}\n{text}", count(&text));
        assert!(
            text.contains(&format!("  src/{file}.aivl:"))
                && text.ends_with("1 finding in 3 pages\n"),
            "{text}"
        );
    }
}
