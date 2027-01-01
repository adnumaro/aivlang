//! aiv/html: what a page is made of, the text that the Kit writes for it, and what the
//! types refuse. bench/html/check.mjs reads the text back with an HTML parser.
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const HEAD: &str = r#"<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">"#;

/// What the address of an empty file has at its end.
const EMPTY: &str = "?v=e3b0c44298fc";
/// And that of the one with a rule for `dark`.
const DARK: &str = "fdc08552a0f4";
/// Every class of these tests, also the odd ones.
const CSS: &str = r#"[data-part], [data-tone-2], .a, .x, .y, .z, .row, .dark, .lead, .wide, .wide-lead, .case, .print, .else, .Lead, .x\", .name\=\"title, .\<b\>\&amp\;\<\/b\>, .\"\'\`, .\0 é😀 { color: red }"#;

fn project(source: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("static")).unwrap();
    for (name, text) in [("site.css", CSS), ("x", ""), ("a b.css", ".dark { color: white }")] {
        fs::write(dir.path().join("static").join(name), text).unwrap();
    }
    fs::create_dir(dir.path().join("src")).unwrap();
    // A class counts only if the program names a stylesheet for it. Most of these pages have an
    // empty head, so an equation of its own does.
    let named = match source.contains("html.class") && !source.contains("html.stylesheet") {
        true => "look = html.stylesheet(\"/site.css\")\n",
        false => "",
    };
    fs::write(dir.path().join("src/main.aivl"), format!("{source}{named}")).unwrap();
    projects::modules(
        dir.path(),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console']\ngrants=['Print']\n",
    );
    dir
}

/// What `command` says about a program, and whether it accepts it.
fn asked(command: &str, root: &Path) -> (bool, String) {
    let out = Command::new(KIT).arg(command).arg(root).output().unwrap();
    let text = if out.status.success() { out.stdout } else { out.stderr };
    (out.status.success(), String::from_utf8(text).unwrap())
}

/// A program that prints a page with these parts in its main element, and more equations.
fn page(body: &str, more: &str) -> String {
    format!(
        "main!Print = page |> html.render print\npage = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [{body}], after: [])\n{more}"
    )
}

#[track_caller]
fn rendered(body: &str, more: &str) -> String {
    let (ok, text) = asked("run", project(&page(body, more)).path());
    assert!(ok, "{body}\n{text}");
    let start = format!(r#"<!doctype html><html lang="en"><head>{HEAD}<title>T</title></head><body><main>"#);
    let text = text.strip_prefix(&start).unwrap_or_else(|| panic!("{text}"));
    text.strip_suffix("</main></body></html>\n").unwrap_or_else(|| panic!("{text}")).to_owned()
}

#[track_caller]
fn refused(source: &str) -> String {
    let (ok, text) = asked("check", project(source).path());
    assert!(!ok, "{source}\n{text}");
    text
}

/// Each function with its text. The list of the Kit decides whether one is missing.
#[test]
fn every_part_has_its_text() {
    let mut parts = vec![
        ("text", r#"html.text("a")"#, "a".to_owned()),
        ("br", "html.br", "<br>".to_owned()),
        ("hr", "html.hr", "<hr>".to_owned()),
        ("page_message", "html.page_message", String::new()),
        ("a", r##"html.a(html.fragment("x"), [html.text("a")])"##, r##"<a href="#x">a</a>"##.to_owned()),
        ("img", r#"html.img("/x", Alt("a"), [])"#, format!(r#"<img src="/x{EMPTY}" alt="a">"#)),
        ("img", r#"html.img("/x", Decoration, [html.id("i")])"#, format!(r#"<img src="/x{EMPTY}" alt="" id="i">"#)),
        ("size lazy", r#"html.img("/x", Alt("a"), [html.lazy, html.class("x"), html.size(640, 480)])"#, format!(r#"<img src="/x{EMPTY}" alt="a" width="640" height="480" loading="lazy" class="x">"#)),
        ("details summary", r#"html.details(html.summary([html.id("s"), html.text("a")]), [html.id("d"), html.text("b")])"#, r#"<details id="d"><summary id="s">a</summary>b</details>"#.to_owned()),
        ("current label", r##"html.a(html.fragment("x"), [html.current(True), html.current(False), html.label("b & c"), html.current(True), html.text("b")])"##, r##"<a href="#x" aria-label="b &amp; c" aria-current="true">b</a>"##.to_owned()),
        ("data", r#"html.p([html.data("part", "1"), html.class("x"), html.data("tone-2", "a \"b\""), html.data("part", 62)])"#, r#"<p class="x" data-part="62" data-tone-2="a &quot;b&quot;"></p>"#.to_owned()),
        ("named_by", r#"html.article([html.named_by("x&y"), html.class("x"), html.text("a")])"#, r#"<article aria-labelledby="x&amp;y" class="x">a</article>"#.to_owned()),
        ("group", r#"html.group("Days", [html.class("x"), html.text("a")])"#, r#"<section role="group" aria-label="Days" class="x">a</section>"#.to_owned()),
        ("toggle", r#"html.toggle("x&y", "results", "Titles only")"#, r#"<label><input type="checkbox" id="x&amp;y" aria-controls="results"> Titles only</label>"#.to_owned()),
        ("output", r#"html.output("3")"#, "<output>3</output>".to_owned()),
        ("progress", r#"html.progress("Taken", 3, 4)"#, r#"<progress aria-label="Taken" value="3" max="4"></progress>"#.to_owned()),
        // Nobody has more than all or less than nothing, and of nothing all is taken by nobody.
        ("progress", r#"html.progress("Taken", 7, 4), html.progress("Taken", -1, 0)"#, r#"<progress aria-label="Taken" value="4" max="4"></progress><progress aria-label="Taken" value="0" max="1"></progress>"#.to_owned()),
        ("svg shape circle rect g", r#"html.svg(18, 16, Alt("Find"), [html.class("a"), html.shape("M3 9h12"), html.g([html.class("x"), html.circle(1, 2.5, 0.25)]), html.rect(-1, 0, 100000, 3.0)])"#, r#"<svg width="18" height="16" viewBox="0 0 18 16" role="img" aria-label="Find" class="a"><path d="M3 9h12"></path><g class="x"><circle cx="1" cy="2.5" r="0.25"></circle></g><rect x="-1" y="0" width="100000" height="3"></rect></svg>"#.to_owned()),
        ("name", r#"html.details(html.summary("a"), [html.name("b & c"), html.name("d"), html.text("e")])"#, r#"<details name="d"><summary>a</summary>e</details>"#.to_owned()),
        ("popover close", r#"html.popover(html.summary([html.id("s"), html.text("a & "), html.strong("b")]), [html.id("d"), html.text("c"), html.close("e")])"#, r#"<button type="button" popovertarget="d" id="s">a &amp; <strong>b</strong></button><div popover="" role="group" aria-label="a &amp; b" id="d">c<button type="button" popovertarget="d" popovertargetaction="hide">e</button></div>"#.to_owned()),
        ("dialog", r#"html.dialog(html.summary("a"), [html.id("d"), html.class("x"), html.close([html.class("y"), html.text("e")])])"#, r#"<button type="button" commandfor="d" command="show-modal" popovertarget="d">a</button><dialog popover="" closedby="any" aria-label="a" class="x" id="d"><button type="button" commandfor="d" command="close" popovertarget="d" popovertargetaction="hide" class="y">e</button></dialog>"#.to_owned()),
        ("colspan rowspan", r#"html.table([html.tbody([html.tr([html.th([html.rowspan(2)]), html.td([html.text("a"), html.colspan(3), html.class("x")])])])])"#, r#"<table><tbody><tr><th rowspan="2" scope="row"></th><td colspan="3" class="x">a</td></tr></tbody></table>"#.to_owned()),
        ("nav", r#"html.nav("A & b", [html.id("i"), html.text("a")])"#, r#"<nav aria-label="A &amp; b" id="i">a</nav>"#.to_owned()),
        ("aside", r#"html.aside("Tips", [html.text("a")])"#, r#"<aside aria-label="Tips">a</aside>"#.to_owned()),
        ("pre", r#"html.pre([html.text("\n a")])"#, "<pre>\n\n a</pre>".to_owned()),
        ("class", r#"html.p([html.class("a")])"#, r#"<p class="a"></p>"#.to_owned()),
        ("id", r#"html.p([html.id("a")])"#, r#"<p id="a"></p>"#.to_owned()),
        ("lang", r#"html.p([html.lang("fr")])"#, r#"<p lang="fr"></p>"#.to_owned()),
    ];
    let plain = |names: &str, around: [&str; 2], text: [&str; 2]| -> Vec<_> {
        let one = |name: &str| {
            let name: &'static str = name.to_owned().leak();
            let source: &'static str = format!(r#"{}html.{name}([html.text("a")]){}"#, around[0], around[1]).leak();
            (name, source, format!("{}<{name}>a</{name}>{}", text[0], text[1]))
        };
        names.split(' ').map(one).collect()
    };
    parts.extend(plain(
        "header section article footer div blockquote figure h1 h2 h3 h4 h5 h6 p span strong em small mark cite q code kbd sub sup",
        ["", ""],
        ["", ""],
    ));
    parts.extend(plain("figcaption", ["html.figure([", "])"], ["<figure>", "</figure>"]));
    parts.extend(plain("li", ["html.ul([", "])"], ["<ul>", "</ul>"]));
    parts.extend(plain("li", ["html.ol([", "])"], ["<ol>", "</ol>"]));
    parts.extend(plain("dt dd", ["html.dl([", "])"], ["<dl>", "</dl>"]));
    parts.extend(plain("caption", ["html.table([", "])"], ["<table>", "</table>"]));
    for (part, scope) in [("thead", "col"), ("tbody", "row"), ("tfoot", "row")] {
        let around = [format!("html.table([html.{part}([html.tr(["), "])])])".into()];
        let text = [format!("<table><{part}><tr>"), format!("</tr></{part}></table>")];
        let mut cells = plain("th td", [&around[0], &around[1]], [&text[0], &text[1]]);
        cells[0].2 = cells[0].2.replace("<th>", &format!("<th scope=\"{scope}\">"));
        parts.extend(cells);
    }
    let bodies: Vec<_> = parts.iter().map(|(_, source, _)| *source).collect();
    let expected: String = parts.iter().map(|(.., text)| text.as_str()).collect();
    assert_eq!(rendered(&bodies.join(", "), ""), expected);

    let listed = listed();
    let used = bodies.join(" ");
    let words: Vec<_> = used.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').collect();
    for name in listed {
        // The next tests have these.
        let other = ["render", "stylesheet", "description", "icon", "preview", "time", "url", "at", "path"].contains(&name.as_str());
        // tools/cli/tests/page_cases.rs has what a case needs.
        let other = other || ["heard", "expect", "after_done", "after_refused"].contains(&name.as_str());
        // A look needs a site contract. See html_look_matches_the_generated_rule_without_a_static_folder in styles.rs.
        let other = other || name == "look";
        // These need an act, and tools/cli/tests/acts.rs has them.
        let form = "form form_error button submit choose input textarea number date checkbox select radios checkboxes option choice label_for hint_for error_for optional required hint placeholder autocomplete signed pressed disabled wrong refused done go password sign_in sign_out";
        let form = form.split(' ').any(|own| own == name);
        // A drawing needs a file, and tools/cli/tests/pages/local.rs has it and the local form.
        let form = form || ["inline", "local_form", "reset", "fieldset", "legend"].contains(&name.as_str());
        assert!(other || form || words.contains(&name.as_str()), "{name}");
    }
}

/// A path from data has the characters of a path, or it is none. In the source the Kit refuses
/// any other, in tools/cli/tests/pages.rs.
#[test]
fn a_path_from_data_holds_nothing_else() {
    let good = "M1,2.5 l-3e1+4 AaCcEeHhLlQqSsTtVvZz 09";
    let bad = ["M1 1\\\"><script>", "M1 1 url(#a)", "M1 1b2", "M1 1/2", "M1\\n1", "M1 1é", "M1 1:2"];
    let all: Vec<_> = [&[good][..], &bad[..]].concat().iter().map(|text| format!("read(\"{text}\")")).collect();
    // The Kit does not follow a text out of a list, so these are data for it.
    let more = "read text = case [text]\n  [one] -> one\n  _ -> \"\"\n";
    let more = format!("drawn = html.svg(9, 9, Decoration, map([{}], html.shape))\n{more}", all.join(", "));
    let start = "<svg width=\"9\" height=\"9\" viewBox=\"0 0 9 9\" aria-hidden=\"true\">";
    let none = "<path></path>".repeat(bad.len());
    assert_eq!(rendered("drawn", &more), format!("{start}<path d=\"{good}\"></path>{none}</svg>"));
}

/// Two rows whose menus begin with the same button. Each opens its own.
#[test]
fn a_button_opens_the_menu_of_its_own_row() {
    let more = "row to = html.li(html.popover(html.summary(\"More about \" <> to), [html.sign_out(\"Sign out\"), html.a(html.fragment(to), \"Read it\")]))\n";
    let text = rendered("html.ul([row(\"a\"), row(\"b\")])", more);
    let ids: Vec<_> = text.split(" popovertarget=\"").skip(1).map(|rest| rest.split_once('"').unwrap().0).collect();
    assert!(ids[0].starts_with("popover::sign-out;@%23a;") && ids[1].starts_with("popover::sign-out;@%23b;"), "{ids:?}");
    for id in ids {
        assert_eq!(text.matches(&format!(" id=\"{id}\"")).count(), 1, "{text}");
    }
}

/// The names of the functions of the module, from the checked program.
fn listed() -> Vec<String> {
    let dir = project(&page("html.br", ""));
    let out = Command::new(KIT).args(["context", "main", "--json"]).arg(dir.path()).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let names = report["available"].as_object().unwrap().keys();
    names.filter_map(|name| Some(name.strip_prefix("aiv/html.")?.to_owned())).collect()
}

/// What the lesson on the library says about the module.
fn lesson() -> String {
    let out = Command::new(KIT).args(["teach", "--library=html"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// An image, a form or a frame with a name replaces a property of the document for every
/// script, such as its title. The attributes of every element are the functions whose part
/// stands anywhere, and none of them writes a name.
#[test]
fn no_element_has_a_name() {
    let listed = listed();
    let has = |name: &str| listed.iter().any(|own| own == name);
    assert!(has("img") && has("br"));
    // The one of a form writes its id, its method and its address. See tools/cli/tests/acts.rs.
    for absent in ["iframe", "object", "embed"] {
        assert!(!has(absent), "{absent}");
    }
    // Only a details takes one, and a script of the page cannot find that by its name.
    assert!(lesson().contains("\nhtml.name goes in html.details\n"), "{}", lesson());
    assert!(lesson().contains("\nhtml.class data id lang look go in the list of any element\n"), "{}", lesson());
    let odd = r#"x\" name=\"title"#;
    let all = format!("[html.class(\"{odd}\"), html.id(\"{odd}\"), html.lang(\"{odd}\")]");
    let image = format!("html.img(html.fragment(\"{odd}\"), Alt(\"{odd}\"), {all})");
    let link = format!("html.a(html.fragment(\"{odd}\"), {all})");
    let nav = format!("html.nav(\"{odd}\", {all})");
    let details = format!("html.details(html.summary(\"a\"), [html.name(\"{odd}\"), ..{all}])");
    let drawing = format!("html.svg(1, 1, Alt(\"{odd}\"), {all})");
    for (part, own) in [(image, vec!["img src", "alt"]), (link, vec!["a href"]), (nav, vec!["nav aria-label"]), (details, vec!["details name"]), (drawing, vec!["svg width", "height", "viewBox", "role", "aria-label"])] {
        let text = rendered(&part, "");
        let tag = text.split(['<', '>']).nth(1).unwrap();
        // What stands outside the quotes.
        let names: Vec<_> = tag.split('"').step_by(2).map(|name| name.trim().trim_end_matches('=')).collect();
        assert_eq!(names, [own, vec!["class", "id", "lang", ""]].concat(), "{text}");
    }
}

/// A browser that guesses takes the cells around into account, and is wrong for this row. The
/// table inside has a section of its own.
#[test]
fn a_heading_of_a_table_says_what_it_names() {
    let inner = "html.table(html.tbody(html.tr(html.th(html.class(\"x\")))))";
    let head = format!("html.thead(html.tr([html.th([{inner}]), html.td([]), html.th([])]))");
    assert_eq!(
        rendered(&format!("html.table([{head}, html.tfoot(html.tr(html.th([])))])"), ""),
        r#"<table><thead><tr><th scope="col"><table><tbody><tr><th scope="row" class="x"></th></tr></tbody></table></th><td></td><th scope="col"></th></tr></thead><tfoot><tr><th scope="row"></th></tr></tfoot></table>"#
    );
}

/// An image whose text has no word is not decoration, and a name without one is none. So the
/// page says nothing there. In the source the Kit refuses it.
#[test]
fn words_that_a_person_hears_are_never_blank() {
    let image = |alt: &str| format!("html.img(\"/x\", {alt}, [])");
    for blank in ["", " ", "\\t\\n \\f\\r"] {
        let body = format!("{}, {}, html.nav(none, []), html.aside(none, [])", image("Alt(none)"), image("Decoration"));
        let says = format!(r#"<img src="/x{EMPTY}"><img src="/x{EMPTY}" alt=""><nav></nav><aside></aside>"#);
        assert_eq!(rendered(&body, &format!("none = \"{blank}\"\n")), says);
    }
    let alt = "Alt needs the words that a person hears in place of the image. Write them, or write Decoration if the image adds nothing to the page.";
    let name = |part: &str| format!("html.{part} needs the name that a person hears for it, as in html.{part}(\"Contents\", [...]).");
    for (part, says) in [
        (image("Alt(\"\")"), alt.to_owned()),
        (image("Alt(\"  \")"), alt.to_owned()),
        ("html.nav(\"\", [])".into(), name("nav")),
        ("html.p([]), html.div([html.aside(\" \", [])])".into(), name("aside")),
        ("html.nav([html.br])".into(), "html.nav(label, children) takes 2 values, and this call has 1. For label write the name that a person hears for it, such as \"Contents\".".into()),
    ] {
        assert_eq!(repair(&part, ""), says, "{part}");
    }
    // The name is a String and no part. Only one way to write it is left, so the Kit does.
    let made = r#"html.nav(html.text("A"), html.br), html.nav(name, html.br), html.p(html.text(html.text(name)))"#;
    assert_eq!(rendered(made, "name = \"B\"\n"), r#"<nav aria-label="A"><br></nav><nav aria-label="B"><br></nav><p>B</p>"#);
    // Somewhere else the HTML of the part could be meant.
    let more = "shown = loud(html.text(\"a\"))\nloud text = text <> \"!\"\n";
    assert_eq!(repair("html.br", more), "Expected String and found a part of a page. html.render(page) gives String, for a whole page.");
}

/// No function makes a main element and the document takes one, so there is no page with
/// none or with two.
#[test]
fn a_document_has_one_main_element() {
    assert_eq!(repair("html.main([])", "").split_once('.').unwrap().0, "aiv/html has no main");
    let start = "main!Print = page |> html.render print\npage = Html(lang: \"en\", title: \"T\", head: [], before: [], after: []";
    let text = refused(&format!("{start})\n"));
    assert!(text.starts_with("P009") && text.contains("Missing main."), "{text}");
    let text = refused(&format!("{start}, main: [], main: [])\n"));
    assert!(text.starts_with("P009") && text.contains("main occurs twice"), "{text}");
    let source = format!("{start}, main: [])\n");
    let (ok, text) = asked("run", project(&source).path());
    assert!(ok && text.ends_with("<body><main></main></body></html>\n"), "{text}");
}

#[test]
fn the_document_has_its_head_and_no_text_after_its_end() {
    let source = r##"main!Print = page |> html.render print
page = Html(lang: "a\"b", title: "</title> & \"x\"", head: [html.stylesheet("/a b.css"), html.description("1 < 2 & \"3\"")], before: [html.class("dark"), html.text(" x")], main: [html.id("m"), html.text("y ")], after: [html.hr, html.lang("fr")])
"##;
    let (ok, text) = asked("run", project(source).path());
    assert!(ok, "{text}");
    assert_eq!(
        text,
        format!(
            "<!doctype html><html lang=\"a&quot;b\"><head>{HEAD}<title>&lt;/title&gt; &amp; &quot;x&quot;</title><link rel=\"stylesheet\" href=\"/a%20b.css?v={DARK}\"><meta name=\"description\" content=\"1 &lt; 2 &amp; &quot;3&quot;\"></head><body class=\"dark\" lang=\"fr\"> x<main id=\"m\">y </main><hr></body></html>\n"
        )
    );
}

/// What a chat shows for a link comes from the page itself, wherever its lines stand in the head.
#[test]
fn a_page_has_an_icon_and_a_preview() {
    let page = |title: &str, head: &str, more: &str| {
        let source = format!("main!Print = page |> html.render print\npage = Html(lang: \"en\", title: \"{title}\", head: [{head}], before: [], main: [], after: [])\n{more}");
        let (ok, text) = asked("run", project(&source).path());
        assert!(ok, "{text}");
        let head = text.split_once("</title>").unwrap().1;
        head.split_once("</head>").unwrap().0.to_owned()
    };
    let og = |name: &str, text: &str| format!("<meta property=\"og:{name}\" content=\"{text}\">");
    let card = "<meta name=\"twitter:card\" content=\"summary_large_image\">";
    let image = og("image", "https://a.example/b.png?c=d&amp;e");
    assert_eq!(
        page("A & b", r#"html.icon("/x"), html.preview("https://a.example/b.png?c=d&e", Alt("A \"boat\"")), html.description("1 < 2")"#, ""),
        format!("<link rel=\"icon\" href=\"/x{EMPTY}\">{card}{}{}{image}{}<meta name=\"description\" content=\"1 &lt; 2\">", og("title", "A &amp; b"), og("description", "1 &lt; 2"), og("image:alt", "A &quot;boat&quot;"))
    );
    // What nobody has written is not there, also when a blank text comes from data.
    for alt in ["Decoration", "Alt(none)"] {
        assert_eq!(page(" ", &format!("html.preview(\"https://a.example/b.png?c=d&e\", {alt})"), "none = \" \"\n"), format!("{card}{image}"));
    }
    // Another website does not know where a short address begins.
    let data = "shown text = case html.url(text)\n  Ok(to) -> html.preview(to, Decoration)\n  Error(_) -> html.description(\"none\")\n";
    assert_eq!(page(" ", r#"shown("/b.png"), shown("https://a.example/b.png?c=d&e")"#, data), format!("{card}{image}"));
    let says = "H008 · Another website reads the image of html.preview, and it takes only a whole address. Write the one that the image has on the internet, as \"https://example.org/boat.png\".";
    for (part, more) in [
        ("html.preview(\"/x\", Decoration)", ""),
        ("html.preview(\"/no.png\", Decoration)", ""),
        ("html.preview(\"http://a.example/b.png\", Decoration)", ""),
        ("html.preview(html.path([name, name]), Decoration)", "name = \"a\" <> \"b\"\n"),
        // Behind a parameter and a case.
        ("shown(True), shown(False)", "shown own = html.preview(image(own), Decoration)\nimage own = case own\n  True -> html.fragment(\"a\")\n  False -> html.at(\"/x\", \"b\")\n"),
    ] {
        let text = refused(&format!("main!Print = page |> html.render print\npage = Html(lang: \"en\", title: \"T\", head: [{part}], before: [], main: [], after: [])\n{more}"));
        assert_eq!(text.lines().next().unwrap(), says, "{part}");
    }
}

/// Of several the last one counts, as with an id. A number that means nothing writes nothing.
#[test]
fn a_setting_of_one_element_is_written_once() {
    let image = |all: &str| rendered(&format!("html.img(\"/x\", Decoration, [{all}])"), "");
    let says = |own: &str| format!(r#"<img src="/x{EMPTY}" alt=""{own}>"#);
    assert_eq!(image("html.size(1, 2), html.lazy, html.size(3, 4), html.lazy"), says(r#" width="3" height="4" loading="lazy""#));
    for none in ["html.size(0, 4)", "html.size(3, -4)"] {
        assert_eq!(image(none), says(""), "{none}");
    }
    let cell = |all: &str| {
        let text = rendered(&format!("html.table(html.tbody(html.tr(html.td([{all}]))))"), "");
        text.strip_prefix("<table><tbody><tr><td").unwrap().split_once('>').unwrap().0.to_owned()
    };
    assert_eq!(cell("html.colspan(2), html.rowspan(5), html.colspan(3)"), r#" colspan="3" rowspan="5""#);
    assert_eq!(cell("html.colspan(1), html.rowspan(0), html.colspan(-2)"), "");
}

/// A program reads the day, and a person the words.
#[test]
fn a_time_has_its_day() {
    let dir = project(&page(r#"html.p([on(Day(year: 987, month: 1, day: 4), "a & b")])"#, "on day text = html.time(day, [html.class(\"x\"), html.text(text)])\n"));
    projects::fill(dir.path(), "modules/main", &["imports+=aiv/day"]);
    let (ok, text) = asked("run", dir.path());
    assert!(ok && text.contains(r#"<p><time datetime="0987-01-04" class="x">a &amp; b</time></p>"#), "{text}");
}

/// A parser reads a bare U+000D as a line feed, and no HTML text can hold U+0000.
#[test]
fn text_and_attributes_are_escaped() {
    let odd = r##""<b>&amp;</b> \"'`\r\n\t\u{0}é\u{1f600}""##;
    let read = "&lt;b&gt;&amp;amp;&lt;/b&gt; &quot;'`&#13;\n\t\u{fffd}é\u{1f600}";
    let body = "html.p([html.class(odd), html.id(odd), html.lang(odd), html.text(odd)]), html.img(html.fragment(\"\"), Alt(odd), [])";
    assert_eq!(
        rendered(body, &format!("odd = {odd}\n")),
        format!("<p class=\"{read}\" id=\"{read}\" lang=\"{read}\">{read}</p><img src=\"#\" alt=\"{read}\">")
    );
    // Long strings take the same way, also with one character at the end.
    let more = "long n s =\n  n == 0 -> s\n  _ -> long(n - 1, s <> s)\n";
    let text = rendered("html.text(long(12, \"plain \") <> \"<\")", more);
    assert_eq!(text, "plain ".repeat(4096) + "&lt;");
}

#[test]
fn classes_add_up_and_the_last_id_and_language_count() {
    let body = r#"html.p([html.id("a"), html.class("x"), html.text("t"), html.lang("en"), html.class(""), html.class("y z"), html.id("b"), html.lang("fr")]), html.p([html.class(""), html.id("")])"#;
    assert_eq!(rendered(body, ""), r#"<p class="x y z" id="b" lang="fr">t</p><p></p>"#);
}

#[test]
fn an_address_from_data_never_runs_code() {
    let taken = [
        "https://example.org", "HTTPS://example.org:8443/a?b=c&d=%20#e", "http://a.example/é", "https://xn--e1afmkfd.example/",
        "mailto:ada@example.org?subject=Hi", "tel:+34600000000", "/", "/a/b?c=d#e", "#", "#top",
    ];
    // The guard of the site takes a whole address of a local file in the sources for a leak.
    let not = [
        "", " ", "javascript:alert(1)", "JavaScript:alert(1)", " javascript:alert(1)", "java\\tscript:alert(1)", "\\u{1}javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>", "vbscript:x", "file:/etc/passwd", "blob:x", "//evil.example", "/\\\\evil.example", "\\\\\\\\evil.example",
        "/\\t/evil.example", "/\\n/evil.example", "https:evil.example", "https:/evil.example", "https:///evil.example", "https://", "https://user@evil.example",
        "https://good.example@evil.example/", "https://a b", "https://a.example/ b", "https://a.example/\\\"onclick=x", "https://a.example/\\u{0}", "https://a.example\\n",
        "pricing", "example.org", "?a=b", "mailto:", "tel:", "&#106;avascript:alert(1)", "javascript&colon;alert(1)",
    ];
    let more = "link text = case html.url(text)\n  Ok(to) -> html.a(to, [])\n  Error(_) -> html.br\n";
    let call = |text: &&str| format!("link(\"{text}\")");
    let body: Vec<_> = taken.iter().chain(&not).map(call).collect();
    let mut expected: String =
        taken.iter().map(|text| format!("<a href=\"{}\"></a>", text.replace('&', "&amp;"))).collect();
    expected += &"<br>".repeat(not.len());
    assert_eq!(rendered(&body.join(", "), more), expected);
}

/// Every String is an id, so there is nothing to refuse. `at` puts it after any address.
#[test]
fn an_id_is_a_place_in_a_page() {
    let page = r##"html.a(html.fragment("a b#é"), []), html.a(html.fragment(""), []), html.a(html.at("https://a.example/b?c=d", "e f"), []), html.a(html.at(html.fragment("x"), "y"), [])"##;
    let links = ["#a%20b%23%C3%A9", "#", "https://a.example/b?c=d#e%20f", "#y"].map(|to| format!("<a href=\"{to}\"></a>"));
    assert_eq!(rendered(page, ""), links.concat());
}

/// The refusal of a page with this part in its body, without its code and its place.
#[track_caller]
fn repair(part: &str, more: &str) -> String {
    let text = refused(&page(part, more));
    let first = text.lines().next().unwrap();
    first.strip_prefix("T001 · ").unwrap_or_else(|| panic!("{part}\n{text}")).to_owned()
}

const HOME: &str = "home = html.fragment(\"\")\n";
const LINE: &str = "a, br, cite, code, em, img, inline, kbd, mark, progress, q, small, span, strong, sub, sup, svg, text, time";
const BLOCKS: &str = "article, blockquote, div, figure, footer, header, section";

/// A parser would close, move or drop an element in each of these. One element between the
/// two makes the page right, and the message names it.
#[test]
fn a_part_in_the_wrong_place_gets_the_element_that_it_needs() {
    for (part, says) in [
        ("html.ul([html.p([])])", "html.ul cannot hold html.p. Put html.p in html.li."),
        ("html.ul([html.p([]), html.li([])])", "html.ul cannot hold html.p. Put html.p in html.li."),
        ("html.ul([html.ul([])])", "html.ul cannot hold html.ul. Put html.ul in html.li."),
        (r#"html.ul([html.text("a")])"#, "html.ul cannot hold html.text. Put html.text in html.li."),
        ("html.div([html.li([])])", "html.div cannot hold html.li. Put html.li in html.ol or html.ul."),
        ("html.li([])", "The main of Html cannot hold html.li. Put html.li in html.ol or html.ul."),
        ("html.dl([html.p([])])", "html.dl cannot hold html.p. Put html.p in html.dd."),
        ("html.table([html.tr([])])", "html.table cannot hold html.tr. Put html.tr in html.tbody, html.tfoot or html.thead."),
        ("html.table([html.tbody([html.td([])])])", "html.tbody cannot hold html.td. Put html.td in html.tr."),
        ("html.table([html.tbody([html.tr([html.p([])])])])", "html.tr cannot hold html.p. Put html.p in html.td or html.th."),
        ("html.figcaption([])", "The main of Html cannot hold html.figcaption. Put html.figcaption in html.figure."),
        ("html.figure([html.div([html.figcaption([])])])", "html.div cannot hold html.figcaption. Put html.figcaption in html.figure."),
        ("html.figure([html.a(\"https://example.org\", [html.figcaption([])])])", "html.a cannot hold html.figcaption. Put html.figcaption in html.figure."),
        ("html.div([html.colspan(2)])", "html.div cannot hold html.colspan. html.colspan goes in html.td or html.th."),
        ("html.p([html.lazy])", "html.p cannot hold html.lazy. html.lazy goes in html.img."),
        ("html.p([html.size(8, 8)])", "html.p cannot hold html.size. html.size goes in html.img or html.inline."),
        ("html.div([html.summary([]), html.p([])])", "html.div cannot hold html.summary. html.summary goes in html.details, html.dialog or html.popover, before its list."),
        ("html.details(html.summary([]), [html.summary([])])", "html.details cannot hold html.summary. html.summary goes in html.details, html.dialog or html.popover, before its list."),
        ("html.dialog(html.p([]), [])", "html.dialog cannot hold html.p. Take html.p out. Here html.dialog takes html.summary."),
        ("html.close(\"a\")", "html.close goes in html.dialog or html.popover only, however deep, and closes the one around it."),
        ("html.section([html.div([html.close(\"a\")])])", "html.close goes in html.dialog or html.popover only, however deep, and closes the one around it."),
        ("html.p([html.label(\"a\")])", "html.p cannot hold html.label. html.label goes in these elements: a, button, choose, close, reset, sign_out, submit, summary."),
        ("html.a(\"#a\", [html.pressed(True)])", "html.a cannot hold html.pressed. html.pressed goes in html.button, html.choose, html.reset or html.submit."),
        ("html.div(html.shape(\"M1 1\"))", "html.div cannot hold html.shape. html.shape goes in html.g or html.svg."),
        ("html.svg(1, 1, Decoration, html.p(\"a\"))", "html.svg cannot hold html.p. Take html.p out. Here html.svg takes html.circle, html.g, html.rect or html.shape."),
        ("html.popover(html.summary(\"a\"), [html.name(\"b\")])", "html.popover cannot hold html.name. html.name goes in html.details."),
        ("html.details([html.summary([]), html.p([])])", "html.details(summary, children) takes 2 values, and this call has 1. For summary write html.summary(children)."),
        ("html.img(\"#a\")", "html.img(src, alt, attributes) takes 3 values, and this call has 1. For src write a page of the program, an address in quotes as \"https://example.org\", or html.fragment(id). For alt write Alt(String) or Decoration."),
        ("html.details(html.p([]), [])", "html.details cannot hold html.p. Take html.p out. Here html.details takes html.summary."),
        (r#"html.details(html.strong([]), [])"#, "html.details cannot hold html.strong. Put html.strong in html.summary."),
        (r#"html.details("a", [])"#, "A String goes in as html.text(text). html.details cannot hold html.text. Put html.text in html.summary."),
        // More than one element is missing, so the message names the next one.
        ("html.div([html.td([])])", "html.div cannot hold html.td. html.td goes in html.tr."),
        ("html.dl([html.li([])])", "html.dl cannot hold html.li. Take html.li out, or replace html.dl with html.ol or html.ul. html.dl takes html.dd or html.dt."),
    ] {
        assert_eq!(repair(part, ""), says, "{part}");
    }
}

/// Nothing can stand between these two. One of them has to go, or to be another element.
#[test]
fn a_block_inside_a_line_leaves_it_or_the_line_becomes_a_block() {
    let says = |outer: &str, inner: &str| {
        format!("{outer} cannot hold {inner}. Take {inner} out, or replace {outer} with one of these: {BLOCKS}. {outer} takes these parts: {LINE}.")
    };
    for (outer, inner) in [("p", "ul"), ("p", "hr"), ("h1", "h2"), ("pre", "p"), ("strong", "div"), ("h1", "output")] {
        let empty = if inner == "hr" { "" } else { "([])" };
        let part = format!("html.{outer}([html.br, html.{inner}{empty}])");
        assert_eq!(repair(&part, ""), says(&format!("html.{outer}"), &format!("html.{inner}")));
    }
    let twice = says("html.p", "html.p");
    let twice = twice.replace("Take html.p", "Take the inner html.p").replace("replace html.p", "replace the outer html.p");
    assert_eq!(repair("html.p([html.p([])])", ""), twice);
    // Inside a line another element would not help either. A link takes what its place takes.
    let inside = format!("html.strong cannot hold html.div. Take html.div out. Here html.strong takes these parts: {LINE}.");
    assert_eq!(repair("html.p([html.strong([html.div([])])])", ""), inside);
    let link = LINE.strip_prefix("a, ").unwrap();
    let link = link.replace("code, em", "code, current, em").replace("kbd, mark", "kbd, label, mark");
    let link = format!("html.a cannot hold html.div. Take html.div out. Here html.a takes these parts: {link}.");
    assert_eq!(repair("html.p([html.a(home, [html.div([])])])", HOME), link);
}

#[test]
fn a_link_in_a_link_and_a_part_in_an_image_are_taken_out() {
    let within = |part: &str| format!("html.a(html.fragment(\"\"), [{part}])");
    let link = "html.a cannot stand inside html.a, however deep. Take one of them out.";
    for part in [
        within(""),
        format!("html.div([html.p([html.em([{}])])])", within("")),
        format!("html.table([html.tbody([html.tr([html.td([{}])])])])", within("")),
    ] {
        assert_eq!(repair(&within(&part), ""), link, "{part}");
    }
    assert_eq!(
        repair("html.img(home, Decoration, [html.br])", HOME),
        "html.img cannot hold html.br. Take html.br out. Here html.img takes html.lazy or html.size."
    );
    assert_eq!(
        repair("html.inline(home, Decoration, [html.br])", HOME),
        "html.inline cannot hold html.br. Take html.br out. Here html.inline takes html.size."
    );
    // Whoever presses a summary opens it, so nothing else in it can be pressed.
    for within in ["", "html.em([html.text(\"a\")]), "] {
        let part = format!("html.details(html.summary([{within}html.strong([html.a(home, [])])]), [])");
        assert_eq!(repair(&part, HOME), "html.a cannot stand inside html.summary, however deep. Take one of them out.");
    }
    let part = "html.a(home, [html.details(html.summary([]), [])])";
    assert_eq!(repair(part, HOME), "html.details cannot stand inside html.a, however deep. Take one of them out.");
}

/// The part that does not fit can stand behind the name of an equation.
#[test]
fn a_part_from_an_equation_is_found_behind_its_name() {
    let more = "rows all = case all\n  [] -> []\n  [x, ..rest] -> [html.p([html.text(x)]), ..rows(rest)]\ncell = html.td([])\n";
    let says = "html.ul cannot hold html.p. Put html.p in html.li. rows gives html.p.";
    assert_eq!(repair(r#"html.ul(rows(["a"]))"#, more), says);
    assert_eq!(repair(r#"html.ul([html.li([]), ..rows(["a"])])"#, more), says);
    assert_eq!(repair("html.p([cell])", more), "html.p cannot hold html.td. html.td goes in html.tr. cell gives html.td.");
    // The function of map gives each part.
    let more = "item x = html.p([html.text(x)])\n";
    let says = "html.ul cannot hold html.p. Put html.p in html.li. item gives html.p.";
    assert_eq!(repair(r#"html.ul(map(["a"], item))"#, more), says);
    assert_eq!(repair(r#"html.ul([html.li([]), ..map(["a"], item)])"#, more), says);
    // An equation of its own that takes a part.
    let more = "wrap inner = html.ul([inner])\n";
    assert_eq!(repair("wrap(html.p([]))", more), "wrap cannot hold html.p. Put html.p in html.li.");
    // The first row has decided the place of both.
    let more = "item last =\n  last -> html.li([])\n  _ -> html.p([])\n";
    assert_eq!(repair("html.ul([item(True)])", more), "This place cannot hold html.p. Put html.p in html.li.");
}

#[test]
fn a_name_that_stands_in_two_kinds_of_place_becomes_an_equation() {
    let says = "who stands in two kinds of place, and a name inside an equation is good for one. Make who an equation of its own, or write its value in both places.";
    let two = "html.div([html.p([who]), who])";
    assert_eq!(repair("card(\"Ada\")", &format!("card name =\n  who = html.text(name)\n  {two}\n")), says);
    assert_eq!(repair("card(html.text(\"Ada\"))", &format!("card who = {two}\n")), says);
    assert_eq!(rendered("card(\"Ada\")", &format!("card name = {}\nwho name = html.text(name)\n", two.replace("who", "who(name)"))), "<div><p>Ada</p>Ada</div>");
}

/// A value that is no part, or a part where another value goes.
#[test]
fn a_value_of_another_type_gets_the_way_to_its_place() {
    let more = "names = [\"a\", \"b\"]\nitems = [html.li([])]\nlists = [items]\nwrap inner = html.ul([inner])\nhome = html.fragment(\"\")\n";
    for (part, says) in [
        ("html.ul(lists)", "html.ul takes one list, and this one holds lists. Give the parts in one list."),
        ("wrap(items)", "wrap takes one part, and items is a list of parts."),
        ("html.p([True])", "html.p takes parts, and this is of type Bool. Turn it into a String for html.text(text)."),
        ("html.p(names)", "html.p takes parts, and this is a list of String values. Write map(names, html.text)."),
        (r#"html.ul("a")"#, "A String goes in as html.text(text). html.ul cannot hold html.text. Put html.text in html.li."),
        (r#"html.stylesheet("/x")"#, "The main of Html takes parts, and this is of type Head. It goes in the head of Html."),
        ("html.p([home])", "html.p takes parts, and this is of type Url. It goes in html.a(href, children), html.at(page, id), html.icon(href), html.img(src, alt, attributes), html.inline(src, alt, attributes), html.preview(image, alt) or html.stylesheet(href)."),
        ("html.a(True, [])", "Expected Url and found Bool. Write a page of the program, an address in quotes as \"https://example.org\", or html.fragment(id). For a String from data, html.url(text) gives a Result."),
        (r#"html.a(html.url("https://example.org"), [])"#, "Expected Url and found a Result with one. Match it with case, Ok(x) and Error(_)."),
        (r#"html.img(home, "a", [])"#, "Expected Alt and found String. Write Alt(String) or Decoration."),
        ("html.img(home, [])", "html.img(src, alt, attributes) takes 3 values, and this call has 2. For src write a page of the program, an address in quotes as \"https://example.org\", or html.fragment(id). For alt write Alt(String) or Decoration."),
        ("html.text(html.br)", "Expected String and found a part of a page. html.render(page) gives String, for a whole page."),
        ("html.menu([])", "aiv/html has no menu. aivk teach --library=html prints what it has."),
    ] {
        assert_eq!(repair(part, more), says, "{part}");
    }
    // A part inside a larger type.
    let pair = "pair = first(#(html.br, \"a\"))\nfirst all #(String, String) = all.0\n";
    assert_eq!(repair("html.br", pair), "Expected #(String, String) and found #(Node, String).");
    let rows = "both = [Ok(html.li([])), Ok(html.p([]))]\n";
    assert_eq!(repair("html.br", rows), "This place cannot hold what stands here. Put what stands here in html.li.");
    // The type of a part never has to be written.
    let kept = "Tab(title String, body List(Node))\n";
    assert_eq!(repair("html.br", kept), "A type that holds a part takes the type of the part as a variable, as in Card(part) = Card(title String, body List(part)). Read its fields with case.");
    let kept = "Tab(part) = Tab(title String, body List(part))\ntab one Tab(part) = html.section(one.body)\n";
    assert_eq!(repair("html.br", kept), "html.section takes parts, and the header says that this can be of any type. Take the type out of the header, and read the value with case.");
    let kept = kept.replace("one Tab(part) = html.section(one.body)", "one = case one\n  Tab(title, body) -> html.section([html.h2(title), ..body])");
    let shown = rendered("tab(Tab(title: \"a\", body: [html.br, html.hr]))", &kept);
    assert_eq!(shown, "<section><h2>a</h2><br><hr></section>");
    // In a chain the message names the stage.
    let chain = |chain: &str| repair("html.br", &format!("card = {chain}\nsame x = x\n"));
    assert_eq!(chain(r#""a" |> html.ul same"#), "html.ul cannot hold html.text. Put html.text in html.li.");
    assert_eq!(chain("[html.br] |> html.ul same"), "html.ul cannot hold html.br. Put html.br in html.li.");
    assert_eq!(chain("html.br |> same html.render"), "html.render takes Html, and the chain gives it a part of a page. Write Html(lang: ..., title: ..., head: ..., before: ..., main: ..., after: ...).");
}

/// Only one function makes a part of a String, so the Kit writes it.
#[test]
fn a_string_among_the_parts_goes_in_as_text() {
    let written = page(
        r#"html.br, html.p(["a", "<b>"]), html.p([html.br, both("d", 4)])"#,
        "both name n Int = [html.em(\"c\"), name <> \"!\", n, html.strong([\"e\", 5, html.br])] |> html.span\n",
    );
    let corrected = "main!Print = page |> html.render print
page =
  p = [html.text(\"a\"), html.text(\"<b>\")] |> html.p
  p2 = [html.br, both(\"d\", 4)] |> html.p
  Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.br, p, p2], after: [])
both name n =
  strong = [html.text(\"e\"), html.text(\"5\"), html.br] |> html.strong
  [html.em(\"c\"), html.text(name <> \"!\"), html.text(f\"$n:d\"), strong] |> html.span
";
    let dir = project(&written);
    let (ok, text) = asked("run", dir.path());
    assert!(ok, "{text}");
    let body = "<body><main><br><p>a&lt;b&gt;</p><p><br><span><em>c</em>d!4<strong>e5<br></strong></span></p></main></body>";
    assert!(text.contains(body), "{text}");
    let file = dir.path().join("src/main.aivl");
    assert_eq!(fs::read_to_string(&file).unwrap(), written);
    let (ok, text) = asked("build", dir.path());
    assert!(ok, "{text}");
    assert_eq!(fs::read_to_string(&file).unwrap(), corrected);
}

/// What a build leaves in the file of a program.
#[track_caller]
fn built(source: &str) -> String {
    let dir = project(source);
    let (ok, text) = asked("build", dir.path());
    assert!(ok, "{source}\n{text}");
    fs::read_to_string(dir.path().join("src/main.aivl")).unwrap()
}

/// One part, or one text, stands without a list, and the build takes the brackets away. The
/// page is the same as with a list.
#[test]
fn one_part_stands_without_a_list() {
    let long = "main!Print = Html(lang: \"en\", title: \"\", head: [html.description(\"d\")], before: [html.header([html.text(\"top\")])], main: [html.p([html.strong([html.text(\"a\")])]), card(html.br, [html.hr], \"t\")], after: []) |> html.render print\ncard inside Node more List(Node) title String = html.section([html.h2([html.text(title)]), html.p([inside]), ..more])\nAct = Go | Stop\n";
    let short = "main!Print =\n  p = \"a\" |> html.strong html.p\n  Html(lang: \"en\", title: \"\", head: html.description(\"d\"), before: html.header(\"top\"), main: [p, card(html.br, html.hr, \"t\")], after: []) |> html.render print\ncard inside more title = [html.h2(title), html.p([inside]), ..more] |> html.section\nAct = Go | Stop\n";
    assert_eq!(built(long), short);
    assert_eq!(built(short), short);
    let run = |source: &str| {
        let (ok, text) = asked("run", project(source).path());
        assert!(ok, "{text}");
        text
    };
    let text = run(short);
    assert_eq!(run(long), text);
    let body = "<body><header>top</header><main><p><strong>a</strong></p><section><h2>t</h2><p><br></p><hr></section></main></body>";
    assert!(text.contains(body), "{text}");
    for (written, left) in [
        ("card = html.p(html.text(\"a\"))", "card = html.p(\"a\")"),
        ("card = \"a\" |> html.text html.p html.div", "card = \"a\" |> html.p html.div"),
        ("card = html.div([html.p([html.br])])", "card = html.br |> html.p html.div"),
        ("card = html.p([html.text(\"a\" <> name)])\nname = \"b\"", "card = html.p(\"a\" <> name)\nname = \"b\""),
        // A text among other parts says that it is one.
        ("card = [html.class(\"a\"), \"b\"] |> html.p", "card = [html.class(\"a\"), html.text(\"b\")] |> html.p"),
        // Several parts without their list.
        ("card = html.section(html.h2(\"a\"), html.br)", "card = [html.h2(\"a\"), html.br] |> html.section"),
    ] {
        let own = built(&page("card", &format!("{written}\n")));
        let own = own.replace("look = html.stylesheet(\"/site.css\")\n", "");
        assert_eq!(own, page("card", &format!("{left}\n")).replace("[card]", "card"), "{written}");
    }
    // The next refusal is about the part itself.
    assert_eq!(repair("html.ul(html.p([]))", ""), "html.ul cannot hold html.p. Put html.p in html.li.");
    // The first text could be a class, so its author says what each one is.
    assert_eq!(
        repair(r#"html.p("lead", "Two are open.")"#, ""),
        "html.p(children) takes 1 value, and this call has 2. Several parts stand in one list, as [html.class(\"a\"), html.text(\"b\")]."
    );
}

/// A part that goes down through many functions costs one more analysis, and not one for each.
#[test]
fn a_part_goes_down_through_many_functions_at_once() {
    let down: String = (1..200).map(|i| format!("c{i} x = c{}(x)\n", i - 1)).collect();
    let time = |given: &str| {
        let more = format!("c0 x = html.p(x)\n{down}");
        let dir = project(&page(&format!("c199({given})"), &more));
        let start = std::time::Instant::now();
        let (ok, text) = asked("check", dir.path());
        assert!(ok, "{text}");
        start.elapsed()
    };
    let (text, part) = (time("\"a\""), time("html.br"));
    assert!(part < text * 6 + std::time::Duration::from_secs(1), "{part:?} for a part, {text:?} for a text");
}

/// Nothing in these equations says whether the value is a text. It is one, unless a caller
/// gives a part. Then every caller can give a text, one part or a list.
#[test]
fn a_parameter_takes_a_text_a_part_and_a_list() {
    let more = "box inner = html.div(inner)\nnoted note = case note\n  Ok(text) -> html.p(text)\n  Error(Nil) -> html.br\nitems all = all |> map(html.li) html.ul\nouter inner = html.section(box(inner))\ntwice text = [html.h2(text), html.p(text), html.div(text)] |> html.section\nloud text =\n  own = html.p(text)\n  [own, html.text(text <> \"!\")] |> html.div\ntree n =\n  n == 0 -> html.div(\"end\")\n  _ -> html.div(twig(n - 1))\ntwig n = tree(n)\n";
    for (part, text) in [
        ("box(\"a\"), box(html.br), box([html.br, html.hr])", "<div>a</div><div><br></div><div><br><hr></div>"),
        ("noted(Ok(\"a\")), noted(Error(Nil))", "<p>a</p><br>"),
        ("items([\"a\", \"b\"])", "<ul><li>a</li><li>b</li></ul>"),
        ("outer(\"a\"), outer([html.br, html.br])", "<section><div>a</div></section><section><div><br><br></div></section>"),
        // The same value in two kinds of place can only be a text.
        ("twice(\"a\")", "<section><h2>a</h2><p>a</p><div>a</div></section>"),
        ("loud(\"a\")", "<div><p>a</p>a!</div>"),
        ("tree(1)", "<div><div>end</div></div>"),
        ("html.ul(map([html.br, html.text(\"a\")], html.li))", "<ul><li><br></li><li>a</li></ul>"),
    ] {
        assert_eq!(rendered(part, more), text, "{part}");
    }
    // It gives a part to the function that it calls, and only its other use says so.
    let both = "both inner = [box(inner), html.div([html.hr, ..inner])] |> html.section\nbox inner = html.div(inner)\n";
    assert_eq!(rendered("both([html.br, html.hr])", both), "<section><div><br><hr></div><div><hr><br><hr></div></section>");
    // The type of a parameter says which of the two it is.
    for (part, takes) in [("box(\"a\")", "String"), ("box(\"a\"), box(html.br)", "List(Node)"), ("outer(html.br)", "List(Node)")] {
        let dir = project(&page(part, more));
        let out = Command::new(KIT).args(["context", "main"]).arg(dir.path()).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains(&format!("main.box  fn({takes}) -> Node")), "{part}\n{text}");
    }
    // What the brackets alone say stays in the source.
    let shown = "shown part = case part\n  Ok(one) -> html.p([one])\n  Error(Nil) -> html.br\n";
    let source = page("shown(found), html.hr", &format!("found = Ok(html.br)\n{shown}"));
    assert_eq!(built(&source), source);
}

/// A whole row that builds an element from several parts has the list first, so no row ends
/// in a run of closers. Inside another expression the element is a call.
#[test]
fn a_row_with_several_parts_is_a_chain() {
    for (written, left) in [
        ("card = html.div([html.br, html.hr])", "card = [html.br, html.hr] |> html.div"),
        ("card = html.nav(\"N\", [html.br, html.hr])", "card = \"N\", [html.br, html.hr] |> html.nav"),
        ("card = frame(\"a\", [html.br, html.hr])\nframe title parts = html.div([html.h2(title), ..parts])", "card = \"a\", [html.br, html.hr] |> frame\nframe title parts = [html.h2(title), ..parts] |> html.div"),
        ("card = html.section(html.p([html.br, html.br]))", "card = [html.br, html.br] |> html.p html.section"),
        // Any other call with one stage stays a call.
        ("card = [html.br] |> html.div", "card = html.div(html.br)"),
        ("card = \"a\" |> html.p", "card = html.p(\"a\")"),
        ("card = html.p(f\"$sum:d\")\nsum = [1, 2] |> total\ntotal all = fold(all, 0, add)\nadd a b = a + b", "card = html.p(f\"$sum:d\")\nsum = total([1, 2])\ntotal all = fold(all, 0, add)\nadd a b = a + b"),
    ] {
        let done = page("card", &format!("{left}\n")).replace("[card]", "card");
        assert_eq!(built(&page("card", &format!("{written}\n"))), done, "{written}");
        assert_eq!(built(&done), done);
    }
}

/// Every function of the module that takes a value can be a stage. The first one gets all of
/// its values, and a later one the value before it.
#[test]
fn every_function_is_a_stage() {
    for (row, text) in [
        ("\"https://a.example\", \"Go\" |> html.a html.p", r#"<div><p><a href="https://a.example">Go</a></p></div>"#),
        ("\"https://a.example\" |> html.a(\"Go\") html.p", r#"<div><p><a href="https://a.example">Go</a></p></div>"#),
        ("\"x\" |> html.fragment html.a(\"Go\") html.p", r##"<div><p><a href="#x">Go</a></p></div>"##),
        ("\"#x\", Decoration, html.class(\"a\") |> html.img html.p", r##"<div><p><img src="#x" alt="" class="a"></p></div>"##),
        ("\"#x\" |> html.img(Decoration, []) html.p", r##"<div><p><img src="#x" alt=""></p></div>"##),
        ("\"N\", html.br |> html.nav html.header", r#"<div><header><nav aria-label="N"><br></nav></header></div>"#),
        ("\"N\" |> html.aside(\"a\") html.section", r#"<div><section><aside aria-label="N">a</aside></section></div>"#),
        ("\"s\" |> html.summary html.details(\"a\") html.section", "<div><section><details><summary>s</summary>a</details></section></div>"),
        ("2 |> html.colspan html.td html.tr html.tbody html.table", r#"<div><table><tbody><tr><td colspan="2"></td></tr></tbody></table></div>"#),
        ("\"a\" |> html.class html.p html.section", r#"<div><section><p class="a"></p></section></div>"#),
        ("[\"a\", \"b\"] |> map(html.dt) html.dl html.section", "<div><section><dl><dt>a</dt><dt>b</dt></dl></section></div>"),
        ("link(\"https://a.example\") |> html.p html.section\nlink to = html.a(to, \"Go\")", r#"<div><section><p><a href="https://a.example">Go</a></p></section></div>"#),
        ("\"https://a.example\" |> link html.p\nlink to = html.a(to, \"Go\")", r#"<div><p><a href="https://a.example">Go</a></p></div>"#),
    ] {
        assert_eq!(rendered("html.div(card)", &format!("card = {row}\n")), text, "{row}");
    }
}

/// Without a type in the header the value is one of the program, and its error names the way.
#[test]
fn a_number_in_a_form_of_a_list_becomes_a_text() {
    assert_eq!(
        repair("html.ul(map([1], html.li))", ""),
        "html.li takes parts, and map gives it an Int. Write an equation that turns it into a String and name it here, as in item n = html.li(f\"$n:d\")."
    );
}

/// The types that say where a part stands are for the compiler. What an author asks the Kit
/// shows a part as Node and has the rules in words.
#[test]
fn no_text_for_an_author_names_the_type_of_a_place() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let view = "row name = html.li([html.text(name)])\npage rows = Html(lang: \"en\", title: \"\", head: [], before: [], main: [html.ul(rows)], after: [])\ntable rows = html.table([html.tbody(rows)])\ncard name = html.section([html.text(name)])\nword name = html.em([html.text(name)])\n";
    fs::write(root.join("src/view.aivl"), view).unwrap();
    let main = |body: &str| fs::write(root.join("src/main.aivl"), format!("main!Print = print(\"\")\n{body}\n")).unwrap();
    main("");
    projects::modules(root, "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console','view']\ngrants=['Print']\ncalls=['view.row','view.page','view.table','view.card','view.word']\n[modules.view]\nexports=['row','page','table','card','word']\nimports=['aiv/html']\n");
    let ask = |args: &str, input: &str| {
        use std::io::Write;
        let mut kit = Command::new(KIT);
        let kit = kit.args(args.split(' ')).current_dir(root).stdin(std::process::Stdio::piped());
        let mut kit = kit.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        kit.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = kit.wait_with_output().unwrap();
        let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        for hidden in ["Inside", "InList", "InTerms", "InTable", "InRow", "FlowContent", "PhrasingContent", "WithLinks", "NoLinks", "WithCaption", "NoCaption", "NoContent", "Around", "InForm", "NoForm", "InButton", "InControl", "InSummary", "InCell", "InDetails", "InGroup", "InBox", "NoBox", "WithName", "InLink", "InPress", "InOpener", "InDrawing", "InFieldset", "Dressed"] {
            assert!(!text.contains(hidden), "aivk {args}\n{text}");
        }
        text
    };
    let says = |args: &str, lines: &[&str]| {
        let text = ask(args, "");
        for line in lines {
            assert!(text.lines().any(|own| own.trim() == *line), "aivk {args}\n{text}");
        }
    };
    let card = "view.card goes in before, main and after of Html, and in these elements: a, article, aside, blockquote, dd, details, dialog, div, figcaption, figure, footer, group, header, li, nav, popover, section, td, th";
    let word = "view.word goes in before, main and after of Html, and in every element except these: dl, img, inline, ol, svg, table, tbody, tfoot, thead, tr, ul";
    says("describe view.row", &["public view.row(name String) -> Node", "view.row goes in html.ol or html.ul"]);
    says("describe view.page --signature", &["view.page(rows List(Node))->Html", "view.page takes html.li"]);
    says("describe view.card", &[card]);
    says("describe view.word", &[word]);
    says("teach view.page", &["page rows List(Node)->Html", "html.ul(List(Node))->Node", "html.ul takes html.li", "view.page takes html.li"]);
    says("discover view.page --from rows", &["html.ol(List(Node))->Node", "html.ol ul take html.li"]);
    says("discover main.main --from String", &["view.row(String)->html.Node", "view.row goes in html.ol or html.ul", card, word]);
    says("context view --types", &["view.row goes in html.ol or html.ul", "html.ol ul take html.li", "html.li goes in html.ol or html.ul", "opaque aiv/html.Node"]);
    says("teach --library=html", &[
        "html.ELEMENT(List(Node))->Node for each element without a line of its own.",
        "One part, or one text, stands without a list, as in html.p(html.br) and html.p(\"a\").",
        "html.a takes what its own place takes, except these: a, button, details, dialog, figcaption, form, local_form, page_message, popover, sign_in, sign_out, toggle",
        "html.toggle(String,String,List(Node))->Node",
        "html.toggle takes these parts: br, cite, code, em, img, inline, kbd, mark, q, small, span, strong, sub, sup, svg, text, time",
        "html.colspan rowspan go in html.td or html.th",
        "html.img takes html.lazy or html.size",
        "html.inline takes html.size",
        "html.local_form(Value,List(Node))->Node",
        "html.legend goes in html.fieldset, before its list",
        "html.close goes in the list of html.dialog or html.popover",
        "html.name goes in html.details",
        "html.label goes in these elements: a, button, choose, close, reset, sign_out, submit, summary",
        "html.disabled pressed go in html.button, html.choose, html.reset or html.submit",
        "html.current goes in html.a",
        "html.circle g rect shape go in html.g or html.svg",
        "html.class data id lang look go in the list of any element",
        "html.look(Look)->Node",
        "html.summary goes in html.details, html.dialog or html.popover, before its list",
        "html.button(Act,List(Node))->Node",
        "html.number(Field(Int),String,List(Node))->Node",
        "html.done(Page,String)->Done",
        "html.form local_form sign_in take the name of a function that gives the list, see --acts",
        "html.nav(String,List(Node))->Node",
        "html.figure takes every part except these: caption, dd, dt, li, tbody, td, tfoot, th, thead, tr",
        "html.ol ul take html.li",
        "html.tr takes html.td or html.th",
    ]);
    for args in ["describe view.table --json", "teach view.table --reference", "discover view.row --all", "discover view.row --all --json", "discover view.row --name Html", "context view --types --json", "context main --types", "ticket view.page", "skeleton view.page", "form modules/view"] {
        ask(args, "");
    }
    assert!(ask("fill view.word", "html.dd([html.text(name)])").contains("which goes in html.dl."));
    // A module that puts parts together and does not import aiv/html.
    main("bad = view.table([view.row(\"a\")])");
    for args in ["check", "check --json", "repair"] {
        assert!(ask(args, "").contains("goes in html.ol or html.ul."), "{args}");
    }
    main("bad = view.table(?)");
    for args in ["check", "check --json"] {
        assert!(ask(args, "").contains("? a list of html.tr"), "{args}");
    }
}

/// An application can use one of these words for a type of its own, also beside aiv/html.
#[test]
fn the_words_for_a_place_stay_free_for_an_application() {
    let own = "FlowContent = Inside | Outside\nstate = Inside\n";
    let text = refused(&page("html.text(state)", own));
    assert!(text.starts_with("T001 · Expected String and found FlowContent."), "{text}");
    let own = "Inside(String)\nInList = Ends | Goes(Inside)\nshown list = case list\n  Ends -> html.li([])\n  Goes(Inside(text)) -> html.li(text)\n";
    assert_eq!(rendered("html.ul([shown(Goes(Inside(\"a\"))), shown(Ends)])", own), "<ul><li>a</li><li></li></ul>");
}

/// Elements before and after a spread, in the order of the source.
#[test]
fn parts_stand_on_both_sides_of_a_spread() {
    let more = "names = [\"a\", \"b\"]\nitem name = html.li(name)\ncell name = html.td(name)\nsame n Int = n\n";
    for (part, text) in [
        (r#"html.ul([html.class("x"), ..map(names, item), item("c"), ..map(names, item), item("d")])"#, "<ul class=\"x\"><li>a</li><li>b</li><li>c</li><li>a</li><li>b</li><li>d</li></ul>"),
        (r#"html.nav("N", [html.br, ..map(names, html.text), html.br])"#, "<nav aria-label=\"N\"><br>ab<br></nav>"),
    ] {
        assert_eq!(rendered(part, more), text);
    }
    for (part, says) in [
        ("html.ul([item(\"c\"), ..map(names, cell), item(\"d\")])", "html.ul cannot hold html.td. html.td goes in html.tr. cell gives html.td."),
        ("html.ul([..map(names, item), cell(\"d\")])", "html.ul cannot hold html.td. html.td goes in html.tr. cell gives html.td."),
        ("html.p([..map([1], same), html.br])", "html.p takes parts, and this is a list of Int values. Write map(xs, f) with an equation f that gives html.text(text)."),
    ] {
        assert_eq!(repair(part, more), says, "{part}");
    }
}

/// A String beside the dots, a list without them and dots before one part.
#[test]
fn a_spread_among_the_parts_is_written_right() {
    let more = "names = [\"a\", \"b\"]\nitem name = html.li(name)\nitems = map(names, item)\n";
    let texts = "..map(names, html.text)";
    for (written, corrected) in [
        (r#"html.p(["x", ..map(names, html.text), "y", 5, ..html.br])"#, format!(r#"[html.text("x"), {texts}, html.text("y"), html.text("5"), html.br] |> html.p"#)),
        ("html.p([html.br, ..names, html.br])", format!("[html.br, {texts}, html.br] |> html.p")),
        (r#"html.p([..names, "x", ..names])"#, format!(r#"[{texts}, html.text("x"), {texts}] |> html.p"#)),
        ("html.p([..names, html.br])", format!("[{texts}, html.br] |> html.p")),
        (r#"html.aside("T", [..names, "x"])"#, format!(r#""T", [{texts}, html.text("x")] |> html.aside"#)),
        (r#"html.p([html.br, .."x", ..("y" <> "z")])"#, r#"[html.br, html.text("x"), html.text("y" <> "z")] |> html.p"#.into()),
        ("html.ul([items])", "html.ul(items)".into()),
        ("html.ul([item(\"c\"), items, item(\"d\")])", "[item(\"c\"), ..items, item(\"d\")] |> html.ul".into()),
        ("html.ul([items, item(\"c\"), items])", "[..items, item(\"c\"), ..items] |> html.ul".into()),
        ("html.ul([map(names, item), ..items])", "[..map(names, item), ..items] |> html.ul".into()),
    ] {
        let source = |card: &str| page("card", &format!("card = {card}\n{more}"));
        assert_eq!(built(&source(written)), source(&corrected).replace("[card]", "card"), "{written}");
    }
}

/// What a hole needs, in the names of the elements.
#[test]
fn a_hole_names_the_parts_that_fit() {
    for (part, needs) in [
        ("html.ul([?])", "html.li".to_owned()),
        ("html.table([html.tbody([html.tr(?)])])", "a list of html.td or html.th".into()),
        ("html.p([?])", format!("these parts: {LINE}")),
        ("html.div([?])", "every part except these: caption, dd, dt, figcaption, li, tbody, td, tfoot, th, thead, tr".into()),
        ("html.a(?, [])", "Url".into()),
        ("card(html.br, [html.hr])", "a list of html.dd or html.dt from one Node, more List(Node)".into()),
    ] {
        let more = "card one more = html.div([html.p([one]), html.section(more), html.dl(?)])\n";
        let text = refused(&page(part, if part.starts_with("card") { more } else { "" }));
        assert_eq!(text.lines().next().unwrap(), format!("P011 · One hole is left. ? {needs}"), "{part}");
    }
}

#[test]
fn only_the_kit_builds_a_part() {
    // How many more there are changes with each new element.
    let built = "Only aiv/html builds Node. Call html.text(text), html.class(names) or one of N more. aivk teach --library=html prints them.";
    for (part, says) in [
        (r#"Node("script", [])"#, built),
        (r#"html.Element("script", [])"#, built),
        (r#"html.a(Url("javascript:alert(1)"), [])"#, "Only aiv/html builds Url. Call html.path(segments), html.fragment(id) or one of N more. aivk teach --library=html prints them."),
    ] {
        let text = refused(&page(part, ""));
        let first = text.lines().next().unwrap();
        let first = first.split(' ').map(|word| if word.parse::<u8>().is_ok() { "N" } else { word });
        assert_eq!(first.collect::<Vec<_>>().join(" "), format!("T008 · {says}"), "{part}");
    }
    // The module has a private `items` and `line` of its own.
    for name in ["raw", "items", "line", "element", "script", "style", "onclick", "iframe", "canvas"] {
        let says = format!("aiv/html has no {name}. aivk teach --library=html prints what it has.");
        let text = repair(&format!("html.p([html.{name}(\"a\")])"), "");
        // The compiler can add the name that is nearest.
        let near = text.split_once(" Did you mean ").and_then(|(_, rest)| rest.split_once("? "));
        let text = near.map_or(text.clone(), |(near, _)| text.replace(&format!(" Did you mean {near}?"), ""));
        assert_eq!(text, says);
    }
    // The language and the title are fields, so a page always has both.
    for (fields, missing) in [(r#"title: "T""#, "Missing lang."), (r#"lang: "en""#, "Missing title.")] {
        let text = refused(&format!("main!Print = page |> html.render print\npage = Html({fields}, head: [], before: [], main: [], after: [])\n"));
        assert!(text.starts_with("P009") && text.contains(missing), "{text}");
    }
}

/// These stand where a parser leaves them.
#[test]
fn parts_in_their_places_compile() {
    for part in [
        r##"html.a(html.fragment(""), html.div([html.p([]), html.h1([])]))"##,
        r##"html.p(html.em(html.a(html.fragment(""), html.strong([]))))"##,
        "html.div(html.div(html.ul(html.li(html.ol(html.li(html.p([])))))))",
        "html.table(html.tbody(html.tr(html.td(html.table([])))))",
        r#"html.table([html.class("a"), html.tbody([html.id("b"), html.tr(html.lang("en"))])])"#,
    ] {
        rendered(part, "");
    }
}

#[test]
fn discovery_finds_the_parts_by_type_and_hides_the_renderer() {
    let dir = project(&page("html.br", ""));
    let ask = |args: &[&str]| {
        let out = Command::new(KIT).args(["discover", "main.main"]).arg(dir.path()).args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let urls = ask(&["--to", "Url"]);
    assert_eq!(urls, "html.at(Url,String)->Url\nhtml.fragment(String)->Url\nhtml.path(List(String))->Url\n");
    let from = ask(&["--from", "String"]);
    assert!(from.contains("html.text(String)->Node") && from.contains("html.url(String)->Result(Url,Nil)\n"), "{from}");
    for private in ["escaped", "quoted", "placed", "join", "replace", "search"] {
        assert!(!from.contains(&format!("html.{private}(")), "{from}");
    }
}

/// A part has a place, and no header writes it. A page is a type like any other.
#[test]
fn a_header_names_a_page_and_leaves_the_type_of_a_part_out() {
    let body = "card(html.text(\"a\"))";
    let more = "card inside html.Node = html.p([inside])\ntitled page Html = page.title\n";
    assert_eq!(rendered(body, more), "<p>a</p>");
}

/// The packager checks every call of a program that shares a process with a credential.
#[test]
fn a_program_with_a_credential_can_write_a_page() {
    let dir = projects::example("outbound");
    let root = dir.path();
    projects::fill(root, "modules/main", &["imports+=aiv/html"]);
    projects::edit(root, "src/main.aivl", "print(f\"$placed, then $found\")", "f\"$placed, then $found\" |> page print\n");
    let mut source = fs::read_to_string(root.join("src/main.aivl")).unwrap();
    source += "page text = Html(lang: \"en\", title: text, head: [], before: [], main: html.a(html.fragment(text), [link(text)]), after: []) |> html.render\n";
    source += "link text = case html.url(text)\n  Ok(to) -> html.img(to, Alt(text), [])\n  Error(_) -> html.text(text)\n";
    fs::write(root.join("src/main.aivl"), source).unwrap();
    let (ok, text) = asked("build", root);
    assert!(ok, "{text}");
}

/// The brackets of a row, without those in a String: the closers at its end, all closers, and
/// how many are open at once.
fn brackets(row: &str) -> (usize, usize, usize) {
    let (mut quoted, mut skip, mut open, mut most, mut all, mut last) = (false, false, 0usize, 0, 0, 0);
    for c in row.chars() {
        match c {
            _ if skip => skip = false,
            '\\' if quoted => skip = true,
            '"' => (quoted, last) = (!quoted, 0),
            _ if quoted => {}
            '(' | '[' | '{' => {
                (open, last) = (open + 1, 0);
                most = most.max(open);
            }
            ')' | ']' | '}' => (open, all, last) = (open.saturating_sub(1), all + 1, last + 1),
            ' ' => {}
            _ => last = 0,
        }
    }
    (last, all, most)
}

/// Every source below a folder, and every program of the guide.
fn sources(folder: &Path, guide: bool) -> Vec<String> {
    fn read(folder: &Path, guide: bool, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            let name = entry.file_name().unwrap().to_str().unwrap().to_owned();
            if entry.is_dir() && !["target", "build"].contains(&name.as_str()) {
                read(&entry, guide, found);
            } else if name.ends_with(".aivl") {
                found.push(fs::read_to_string(&entry).unwrap());
            } else if name.ends_with(".md") && guide {
                let text = fs::read_to_string(&entry).unwrap();
                let blocks = text.split("\n```").filter_map(|block| block.split_once('\n'));
                let own = blocks.filter(|(name, _)| matches!(name.split(' ').next(), Some("aiv" | "built")));
                found.extend(own.map(|(_, code)| code.to_owned() + "\n"));
            }
        }
    }
    let mut found = Vec::new();
    read(folder, guide, &mut found);
    found
}

#[test]
fn no_row_of_a_view_ends_in_a_run_of_closers() {
    let own = sources(Path::new("../../examples"), false);
    let mut rows = own.iter().flat_map(|text| text.lines()).filter(|row| row.contains("html.")).peekable();
    assert!(rows.peek().is_some(), "no example views");
    for row in rows {
        assert!(brackets(row).0 <= 2, "{row}");
    }
}

/// AIV_VIEWS names another tree, such as the one of an older version.
#[test]
#[ignore = "measure the token and bracket counts of example, guide and benchmark sources"]
fn measurement_view_sources() {
    let other = std::env::var_os("AIV_VIEWS");
    let root = other.clone().unwrap_or_else(|| "../..".into());
    let count = |text: &str| tiktoken_rs::o200k_base_singleton().encode_ordinary(text).len();
    for (kind, folder) in [("examples", "examples"), ("guide", "docs/guide"), ("bench", "bench")] {
        let own = sources(&Path::new(&root).join(folder), kind == "guide");
        let rows: Vec<_> = own.iter().flat_map(|text| text.lines()).filter(|row| row.contains("html.")).collect();
        let found: Vec<_> = rows.iter().map(|row| brackets(row)).collect();
        let ends = |n: usize| found.iter().filter(|(last, ..)| *last >= n).count();
        let deep = |n: usize| found.iter().filter(|(.., most)| *most >= n).count();
        let pages: String = own.iter().filter(|text| text.contains("html.")).map(String::as_str).collect();
        println!(
            "{kind}: {} rows of views, {} end in 3 closers or more, {} in 4 or more, {} open 4 at once or more, {} open 5 or more, at most {}, {} closers, o200k_base {} for the sources with a view, {} for all",
            rows.len(),
            ends(3),
            ends(4),
            deep(4),
            deep(5),
            found.iter().map(|(.., most)| *most).max().unwrap_or(0),
            found.iter().map(|(_, all, _)| *all).sum::<usize>(),
            count(&pages),
            count(&own.concat())
        );
        let long = rows.iter().zip(&found).find(|(_, (last, ..))| *last > 2);
        if other.is_none() && kind == "examples" {
            assert!(long.is_none(), "{long:?}");
        }
    }
}

/// Four times the rows may take about four times as long. A renderer that joins its text
/// at each step, or adds to the end of a list, takes sixteen.
#[test]
fn rendering_takes_time_in_proportion_to_the_text() {
    let dir = project(
        r#"main!Print = 1 |> rows html.render print
rows n = Html(lang: "en", title: "T", head: [], before: [], main: html.table(html.tbody(lines(n))), after: [])
deep n = Html(lang: "en", title: "T", head: [], before: [], main: [nest(n)], after: [])
lines n =
  n == 0 -> []
  _ -> [html.tr([html.class("row"), html.td(f"$n:d"), html.td(html.a(html.fragment(f"$n:d"), f"Name <$n:d>")), html.td("12.50")]), ..lines(n - 1)]
nest n =
  n == 0 -> html.text("end")
  _ -> html.div([nest(n - 1)])
"#,
    );
    let root = dir.path();
    projects::fill(root, "modules/main", &["exports=main,rows,deep"]);
    let (ok, text) = asked("build", root);
    assert!(ok, "{text}");
    // Microseconds of the fastest of five runs, and the bytes of the page. The process has
    // room for the page from the start, so no garbage collection falls into one of them.
    let script = r#"main([File]) ->
    {ok, Sections} = escript:extract(File, []),
    {ok, Files} = zip:extract(proplists:get_value(archive, Sections), [memory]),
    [{module, _} = code:load_binary(list_to_atom(filename:rootname(Name)), Name, Beam) || {Name, Beam} <- Files],
    [begin
        Page = 'aivapp@@main':Make(N),
        Render = fun() ->
            Own = self(),
            spawn_opt(fun() -> Own ! timer:tc(fun() -> byte_size('aiv@html':render(Page)) end) end, [{min_heap_size, 20000000}]),
            receive Run -> Run end
        end,
        {Time, Size} = lists:min([Render() || _ <- lists:seq(1, 5)]),
        io:format("~b ~b~n", [Time, Size])
    end || {Make, N} <- [{rows, 5000}, {rows, 20000}, {deep, 5000}, {deep, 20000}]].
"#;
    fs::write(root.join("time.escript"), format!("#!/usr/bin/env escript\n{script}")).unwrap();
    let mut seen = String::new();
    for _ in 0..3 {
        let out = Command::new("escript")
            .args(["time.escript", "build/main.escript"])
            .current_dir(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        let runs: Vec<Vec<f64>> =
            text.lines().map(|line| line.split(' ').map(|n| n.parse().unwrap()).collect()).collect();
        assert_eq!(runs.len(), 4, "{text}");
        assert!(runs.iter().all(|row| row.len() == 2 && row.iter().all(|n| n.is_finite() && *n > 0.0)), "{text}");
        let grows = |pair: &[Vec<f64>]| (pair[1][0] / pair[0][0], pair[1][1] / pair[0][1]);
        assert!(runs.chunks(2).all(|pair| grows(pair).1 > 3.9), "{text}");
        // A busy computer can slow one run down, and not make a slow renderer fast.
        if runs.chunks(2).all(|pair| grows(pair).0 < 2.5 * grows(pair).1) {
            return;
        }
        seen += &text;
    }
    panic!("{seen}");
}

/// Each element with several parts of its own gets a row and a name, wherever its row stands.
/// So does an element where the brackets of a row pile up. The page stays the same.
#[test]
fn a_nested_part_gets_a_row_and_a_name() {
    for (written, left) in [
        ("card = html.section([html.h2(\"A\"), html.ul([html.li(\"b\"), html.li(\"c\")])])", "card =\n  ul = [html.li(\"b\"), html.li(\"c\")] |> html.ul\n  [html.h2(\"A\"), ul] |> html.section"),
        // The inner one first, and the calls that take nothing else go with it.
        ("card = html.section([html.div(html.ul([html.li([html.br, html.em(\"b\")]), html.li(\"c\")])), html.br])", "card =\n  li = [html.br, html.em(\"b\")] |> html.li\n  div = [li, html.li(\"c\")] |> html.ul html.div\n  [div, html.br] |> html.section"),
        // A row of a body, of a case and of a condition.
        ("card =\n  all = html.div([html.br, html.p([html.br, html.br])])\n  html.section([all, html.p([html.em(\"a\"), html.br])])", "card =\n  p = [html.br, html.br] |> html.p\n  all = [html.br, p] |> html.div\n  p2 = [html.em(\"a\"), html.br] |> html.p\n  [all, p2] |> html.section"),
        ("card = shown(Ok(\"a\"))\nshown one = case one\n  Ok(text) -> html.div([html.br, html.p([html.br, html.text(text)])])\n  Error(Nil) -> html.br", "card = \"a\" |> Ok shown\nshown one = case one\n  Ok(text) ->\n    p = [html.br, html.text(text)] |> html.p\n    [html.br, p] |> html.div\n  Error(Nil) -> html.br"),
        ("card = many(2)\nmany n =\n  n > 1 -> html.div([html.br, html.p([html.br, html.br])])\n  _ -> html.br", "card = many(2)\nmany n =\n  n > 1 ->\n    p = [html.br, html.br] |> html.p\n    [html.br, p] |> html.div\n  _ -> html.br"),
        // Nothing but its place in another call says that it nests.
        ("card = html.nav(\"N\", html.ul([html.li(\"b\"), html.li(\"c\")]))", "card =\n  ul = [html.li(\"b\"), html.li(\"c\")] |> html.ul\n  html.nav(\"N\", ul)"),
        ("card = frame(\"a\", html.p(html.a(\"https://example.org/\" <> trim(trim(\"b\")), \"c\")))\nframe title parts = [html.h2(title), ..parts] |> html.div\ntrim x = x <> \"\"", "card =\n  p = \"https://example.org/\" <> trim(trim(\"b\")), \"c\" |> html.a html.p\n  frame(\"a\", p)\nframe title parts = [html.h2(title), ..parts] |> html.div\ntrim x = x <> \"\""),
    ] {
        let source = page("card", &format!("{written}\n"));
        let done = page("card", &format!("{left}\n")).replace("[card]", "card");
        assert_eq!(built(&source), done, "{written}");
        assert_eq!(built(&done), done);
    }
}

/// One class is a name, and then the function is. A number only tells two of them apart.
#[test]
fn a_part_has_the_name_of_its_class_or_of_its_function() {
    let name = |part: &str, more: &str| {
        let source = built(&page("card", &format!("card = html.section([html.br, {part}])\n{more}")));
        let row = source.lines().skip_while(|row| !row.starts_with("card")).nth(1).unwrap().to_owned();
        row.trim().split(' ').next().unwrap().to_owned()
    };
    for (part, more, wanted) in [
        ("html.div([html.class(\"lead\"), html.br])", "", "lead"),
        ("html.div([html.class(\"wide-lead\"), html.br])", "", "wide_lead"),
        ("html.div([html.class(\"lead\"), html.class(\"wide\")])", "", "div"),
        ("html.div([html.class(\"case\"), html.br])", "", "div"),
        ("html.div([html.class(\"print\"), html.br])", "", "div"),
        ("html.div([html.class(\"else\"), html.br])", "", "div"),
        ("html.div([html.class(\"Lead\"), html.br])", "", "div"),
        ("html.div([html.p(html.class(\"lead\")), html.br])", "", "div"),
        ("html.div([html.class(\"lead\"), html.br])", "lead = html.br\n", "div"),
        ("box([html.br, html.br])", "box parts = html.div(parts)\n", "box2"),
        ("html.div(box([html.br, html.br]))", "box parts = html.div(parts)\n", "div"),
        ("html.div([html.br, html.br])", "div = html.br\n", "div2"),
    ] {
        assert_eq!(name(part, more), wanted, "{part} {more}");
    }
}

/// An element goes before all that stands left of it. If both have an effect, it stays, and the
/// build names the place.
#[test]
fn a_part_with_an_effect_keeps_its_turn() {
    let more = "said!Print word =\n  done = print(word)\n  html.p(word)\n";
    let row = |parts: &str| format!("card!Print = html.div([{parts}])\n{more}");
    let run = |parts: &str| {
        let source = page("card()", &row(parts)).replace("page =", "page!Print =").replace("card()", "card");
        let dir = project(&source);
        let before = asked("run", dir.path());
        assert!(before.0, "{}", before.1);
        let (ok, said) = asked("build", dir.path());
        assert!(ok, "{said}");
        assert_eq!(asked("run", dir.path()).1, before.1, "{parts}");
        (said, fs::read_to_string(dir.path().join("src/main.aivl")).unwrap())
    };
    let (said, source) = run("said(\"a\"), html.section([said(\"b\"), html.br])");
    assert!(source.contains("[said(\"a\"), html.section([said(\"b\"), html.br])] |> html.div"), "{source}");
    assert!(said.contains("This part stays inside the row."), "{said}");
    let (said, source) = run("html.section([said(\"a\"), html.br]), html.p([html.br, html.br]), said(\"b\")");
    assert!(source.contains("  section = [said(\"a\"), html.br] |> html.section\n  p = "), "{source}");
    assert!(!said.contains("stays inside"), "{said}");
}

/// The build says once for each kind what it rewrote, with one example from the source. That is
/// the lesson for the next view, and a check says nothing about a form that it accepts.
#[test]
fn a_build_says_how_to_write_the_next_view() {
    let source = page("card", "// Today\ncard = html.section([html.h2([html.text(\"Today\")]), html.ul([html.li([html.text(\"Shelves\")]), html.li([html.text(\"Boat\")])])\nnote = html.p([html.text(\"Two are open.\")])\n");
    let dir = project(&source);
    let (ok, said) = asked("check", dir.path());
    assert!(ok && said.starts_with("OK · ") && said.lines().count() == 1, "{said}");
    let (ok, said) = asked("build", dir.path());
    assert!(ok, "{said}");
    let (note, _) = said.split_once("Built · ").unwrap();
    assert_eq!(note, r#"Corrected src/main.aivl · 5 lines
  3 lines in src/main.aivl · One part, or one text, stands without a list.
    - note = html.p([html.text("Two are open.")])
    + note = html.p("Two are open.")
  1 line in src/main.aivl · Keep source free of comments. Use the operation contract for intent.
    - // Today
  1 line in src/main.aivl · A closer was missing.
  1 line in src/main.aivl · A part that holds several parts, or that nests deep, has a row and a name.
  1 line in src/main.aivl · A row that builds an element from several parts has them before |>.
    - card = html.section([html.h2([html.text("Today")]), html.ul([html.li([html.text("Shelves")]), html.li([html.text("Boat")])])
    + card =
    +   ul = [html.li("Shelves"), html.li("Boat")] |> html.ul
    +   [html.h2("Today"), ul] |> html.section
The files on disk have the new lines. A copy from before this build is out of date.
"#);
    let (_, again) = asked("build", dir.path());
    assert!(again.starts_with("Built · "), "{again}");
}
