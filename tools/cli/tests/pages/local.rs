//! What a page takes from a design as it is: a drawing from a file, a form that stays in the
//! browser and a part with the name of its heading. Each refusal here is one that a page needs to
//! prove what it promises. `tests/compare.rs` tries the same forms in Chromium.
use super::{TempDir, accepted, fs, home, projects, refused, site};

/// The parts of a form with two fields that a person has to fill in.
const SLIP: &str = r#"html.local_form(Slip(name: _, email: _), filling)"#;
const FILLING: &str = r#"Slip(name String, email String)
filling name email =
  who = name, "Name", html.autocomplete("name") |> html.input
  nobody = name, [html.class("lead"), html.text("Enter your name.")] |> html.error_for
  mail = email, "Email", [html.autocomplete("email"), html.hint("We never write.")] |> html.input
  nowhere = email, "Enter an address." |> html.error_for
  [html.label_for(name, []), who, nobody, html.label_for(email, []), mail, html.hint_for(email, []), nowhere, html.submit("Check"), html.reset("Clear")]
"#;

#[test]
fn a_local_form_has_no_address_and_ties_each_mistake_to_its_field() {
    assert_eq!(
        home(SLIP, FILLING),
        concat!(
            r#"<form method="dialog" autocomplete="off" id="slip"><label for="slip-name">Name</label>"#,
            r#"<input type="text" id="slip-name" name="name" required="" aria-describedby="slip-name-error" value="" autocomplete="name" pattern=".*\S.*">"#,
            r#"<span class="lead" id="slip-name-error">Enter your name.</span><label for="slip-email">Email</label>"#,
            r#"<input type="email" id="slip-email" name="email" required="" aria-describedby="slip-email-hint slip-email-error" value="" autocomplete="email">"#,
            r#"<span id="slip-email-hint">We never write.</span><span id="slip-email-error">Enter an address.</span>"#,
            r#"<button>Check</button><button type="reset">Clear</button></form>"#
        )
    );
    // Every kind of field has what the browser needs to refuse a wrong value of it.
    let more = "Size = Small | Large\nOrder(count Int, day Day, size Size, wide Size, extra Bool, note Result(String, Nil))\nordering count day size wide extra note =\n  sizes = [html.option(Small, \"Small\"), html.option(Large, \"Large\")]\n  some = [html.label_for(wide, []), html.choice(Small, \"S\"), html.choice(Large, \"L\")]\n  first = [html.label_for(count, []), html.number(count, \"Count\", []), html.error_for(count, \"A number.\"), html.label_for(day, []), html.date(day, \"Day\", []), html.error_for(day, \"A day.\")]\n  second = [html.label_for(size, []), html.select(size, \"Size\", sizes, []), html.error_for(size, \"A size.\"), html.radios(wide, \"Width\", some, []), html.error_for(wide, \"A width.\")]\n  third = [html.label_for(extra, []), html.checkbox(extra, \"Extra\", []), html.label_for(note, []), html.textarea(note, \"Note\", [])]\n  [..first, ..second, ..third, html.submit(\"Check\")]\n";
    let dir = site("html.local_form(Order(count: 2, day: _, size: _, wide: _, extra: False, note: _), ordering)", more);
    projects::fill(dir.path(), "modules/site", &["imports+=aiv/day"]);
    accepted(&["build"], dir.path());
    let form = fs::read_to_string(dir.path().join("build/site/index.html")).unwrap();
    for part in [
        r#"<input type="text" id="order-count" name="count" required="" aria-describedby="order-count-error" value="2" pattern="\s*[+\-]?\d{1,39}\s*" inputmode="numeric">"#,
        r#"<input type="date" id="order-day" name="day" required=""#,
        r#"<select id="order-size" name="size" required="""#,
        r#"<fieldset role="radiogroup" aria-label="Width" aria-required="true" aria-describedby="order-wide-error" id="order-wide">"#,
        r#"<label><input type="radio" name="wide" value="small" required=""> S</label>"#,
        r#"<input type="checkbox" id="order-extra" name="extra" value="true">"#,
        "<textarea id=\"order-note\" name=\"note\">\n</textarea>",
    ] {
        assert!(form.contains(part), "{part}\n{form}");
    }
    assert!(!form.contains("type=\"hidden\""), "{form}");
}

/// The author shares a stylesheet. Both it and the sheet it imports keep their bytes for
/// ordinary pages. Only the local form gets the embedded pictures, even through a cycle.
#[test]
fn a_local_form_has_its_own_stylesheet_and_only_its_own_image_origins() {
    let picture = r#"html.img("https://Pictures.example:443/boat.svg", Decoration, [html.lazy])"#;
    let dir = site(&format!("{SLIP}, {picture}"), FILLING);
    let root = dir.path();
    projects::fill(root, "pages/sitemap", &["img=https://unused.example, https://pictures.example"]);
    let sheet = "@import \"images/paint.css\";\n.lead { color: red }\n";
    let paint = "@import \"paint.css\";\np { background: url(a%20b.svg) }\nli { list-style-image: url(a%20b.svg?again) }\n";
    projects::write(root, "static/site.css", sheet);
    projects::write(root, "static/images/paint.css", paint);
    accepted(&["build"], root);
    let read = |file: &str| fs::read_to_string(root.join("build/site").join(file)).unwrap();
    assert_eq!(read("site.css"), sheet);
    assert_eq!(read("images/paint.css"), paint);
    let other = read("pricing/index.html");
    assert!(!other.contains("Content-Security-Policy") && other.contains(r#"href="/site.css?v="#), "{other}");
    let page = read("index.html");
    let (head, rest) = page.split_once(r#"<link rel="stylesheet" href=""#).unwrap();
    assert!(head.contains(r#"content="font-src data:; img-src data: https://pictures.example""#), "{head}");
    assert!(rest.contains("boat.svg") && !rest.contains(r#"loading="lazy""#), "{rest}");
    let linked = |text: &str| {
        let file = text.split(['?', '"']).next().unwrap().strip_prefix('/').unwrap();
        assert!(file.ends_with(".css"), "{file}");
        read(file)
    };
    let own = linked(rest);
    let imported = linked(own.strip_prefix("@import \"").unwrap());
    assert_eq!(imported.matches("data:image/svg+xml").count(), 2, "{imported}");
    assert!(!imported.contains("a%20b.svg"), "{imported}");
    assert_eq!(linked(imported.strip_prefix("@import \"").unwrap()), imported);

    fs::remove_file(root.join("static/images/a b.svg")).unwrap();
    let said = refused(&["build"], root);
    assert!(said.starts_with(r#"H008 · "static/images/paint.css" · line 2 · No file is at "a%20b.svg""#), "{said}");
}

/// The icon stands in the head, and the page needs no picture of its own for the browser to load it.
#[test]
fn a_local_form_allows_the_icon_of_its_page_and_nothing_more() {
    let dir = site(SLIP, FILLING);
    let root = dir.path();
    projects::fill(root, "pages/sitemap", &["img=https://unused.example, https://pictures.example"]);
    let sheet = r#"head: html.stylesheet("/site.css")"#;
    let mut head = sheet.to_owned();
    for (icon, sources) in [("/images/a b.svg", "data: 'self'"), ("https://Pictures.example:443/boat.svg", "data: https://pictures.example")] {
        let more = format!(r#"head: [html.stylesheet("/site.css"), html.icon("{icon}")]"#);
        projects::edit(root, "src/site.aivl", &head, &more);
        head = more;
        accepted(&["build"], root);
        let page = fs::read_to_string(root.join("build/site/index.html")).unwrap();
        assert!(page.contains(r#"<link rel="icon" href=""#) && !page.contains("<img"), "{page}");
        assert!(page.contains(&format!(r#"content="font-src data:; img-src {sources}""#)), "{icon}\n{page}");
    }
}

/// A separate sheet that only an ordinary page loads may still name part of a drawing.
#[test]
fn a_shape_in_an_import_names_its_own_line_when_a_local_form_would_lose_it() {
    let dir = site(SLIP, FILLING);
    let root = dir.path();
    projects::edit(root, "src/site.aivl", r#"Pricing -> frame("Prices", [])"#,
        r#"Pricing -> Html(lang: "en", title: "Prices", head: html.stylesheet("/shape.css"), before: [], main: html.h1("Prices"), after: [])"#);
    projects::write(root, "static/shape.css", "p { filter: url(images/a%20b.svg#sea) }");
    accepted(&["build"], root);
    projects::write(root, "static/site.css", "@import \"shape.css\";\n.lead { color: red }");
    for property in ["filter", "mask", "clip-path"] {
        projects::write(root, "static/shape.css", format!("p {{\n  {property}: url(images/a%20b.svg#sea)\n}}"));
        let said = refused(&["build"], root);
        assert!(said.starts_with(r#"H008 · "static/shape.css" · line 2 · "images/a%20b.svg#sea""#)
            && said.contains("inline drawing"), "{property}: {said}");
    }
}

/// Every case is a project of its own, so they run side by side.
fn each<T: Sync>(cases: &[T], check: impl Fn(&T) + Sync) {
    std::thread::scope(|scope| cases.iter().for_each(|case| drop(scope.spawn(|| check(case)))));
}

/// The source of a site with this form on its first page, checked without a browser.
#[track_caller]
fn checked(body: &str, more: &str) -> String {
    refused(&["check", "--no-browser"], site(body, more).path())
}

#[test]
fn a_local_form_that_could_send_something_is_refused() {
    let dialog = format!(r#"html.dialog(html.summary("Ask"), [{SLIP}, html.close("Back")])"#);
    let without = |line: &str| FILLING.replace(line, "[]");
    each(&[
        // The browser would close the dialog and show nothing.
        (dialog.as_str(), FILLING.to_owned(), "Y029 · A browser closes the html.dialog around this html.local_form"),
        // A page has an address, and the fields would go into it.
        ("html.local_form(Post(slug: _), naming)", "naming slug = [html.input(slug, \"Name\", [])]\n".into(), "H012 · Post is a page, and it has an address. A local form stays in the browser. Write html.form for Post"),
        // A button of its own is a form with an act, and no form stands in another one.
        (SLIP, FILLING.replace("html.reset(\"Clear\")", "html.sign_out(\"Clear\")"), "T001 · "),
        (SLIP, FILLING.replace("html.reset(\"Clear\")", "html.reset([])"), "Y011 · This button has no text"),
        (SLIP, FILLING.replace("html.reset(\"Clear\")", "html.choose(name, \"Ana\", \"Ana\")"), "Y029 · html.choose gives the field name a value and sends the form"),
        // Nobody reads the value again, so it would only stand in the page.
        ("html.local_form(Slip(name: \"Ana\", email: _), filling)", FILLING.replace("filling name email", "filling _ email").replace("who = name, \"Name\", html.autocomplete(\"name\") |> html.input\n", "who = html.br\n").replace("  nobody = name, [html.class(\"lead\"), html.text(\"Enter your name.\")] |> html.error_for\n", "  nobody = html.br\n").replace("html.label_for(name, []), ", ""), "Y029 · The field name of this html.local_form has a value and no control"),
        // A label alone uses the field in the source but leaves it without a control.
        ("html.local_form(Slip(_), filling)", "Slip(name Result(String, Nil))\nfilling name = [html.label_for(name, []), html.submit(\"Check\")]\n".into(), "Y029 · The field name of this html.local_form has no control"),
        ("html.local_form(Slip(Error(Nil)), filling)", "Slip(name Result(String, Nil))\nfilling _ = [html.submit(\"Check\")]\n".into(), "Y029 · The field name of this html.local_form has no control"),
        ("html.local_form(Slip(_), filling)", "Size = Small | Large\nSlip(sizes List(Size))\nfilling sizes = [html.label_for(sizes, []), html.submit(\"Check\")]\n".into(), "Y029 · The field sizes of this html.local_form has no control"),
        // The text of another part with the right id never supplies the missing reference.
        (SLIP, FILLING.replace("name, [html.class(\"lead\"), html.text(\"Enter your name.\")] |> html.error_for", "[html.id(\"slip-name-error\"), html.text(\"Take care.\")] |> html.span"), "Y029 · The browser refuses a wrong name"),
        (SLIP, FILLING.replace("who, nobody,", "who, nobody, html.span([html.id(\"slip-name-error\"), html.text(\"Take care.\")]),"), "Y029 · The browser refuses a wrong name"),
        (SLIP, without("[html.class(\"lead\"), html.text(\"Enter your name.\")]"), "Y029 · The browser refuses a wrong name, and this form does not say why. Write the words behind the control, as in html.error_for(name,"),
        (SLIP, FILLING.replace("[html.label_for(name, []), who, nobody,", "[html.label_for(name, []), who,").replace("  nobody = name, [html.class(\"lead\"), html.text(\"Enter your name.\")] |> html.error_for\n", ""), "Y029 · The browser refuses a wrong name"),
        (SLIP, FILLING.replace("name, \"Name\", html.autocomplete(\"name\") |> html.input", "name, \"Name\", [] |> html.textarea"), "Y029 · A browser takes an html.textarea with nothing but spaces for one that is filled in. Write html.input for name"),
        (SLIP, FILLING.replace("html.submit(\"Check\"), ", ""), "Y012 · This form has no button"),
        ("html.local_form(Slip, filling)", "Slip = Slip\nfilling = [html.submit(\"Check\")]\n".into(), "H012 · Slip has no field, so nobody could fill in this form."),
        ("html.local_form(Slip(name: _), filling)", "Slip(name #(Int, Int))\nfilling _ = [html.submit(\"Check\")]\n".into(), "H012 · "),
        ("html.local_form(slip, filling)", format!("{FILLING}slip = Slip(name: \"\", email: \"\")\n"), "P003 · html.local_form takes a value of a type of the program and the name of a function"),
    ], |(body, more, says)| {
        let said = checked(body, more);
        assert!(said.starts_with(says), "{body}\n{more}\n{said}");
    });
    // A form that asks something has nothing to clear, and an unused field says so.
    let dir = projects::example("pages");
    projects::edit(dir.path(), "src/search.aivl", "settings), submit]", "settings), submit, html.reset(\"Clear\")]");
    let said = refused(&["check", "--no-browser"], dir.path());
    assert!(said.starts_with("Y029 · html.reset puts a local form back as it was. This form asks something"), "{said}");
}

/// The words of a mistake are heard with their field and nowhere else, and the fields with their title.
#[test]
fn a_mistake_and_a_legend_are_heard_with_their_fields() {
    let more = FILLING.replace("[html.label_for(name, []), who,", "[html.named_by(\"top\"), html.fieldset(html.legend([html.id(\"top\"), html.text(\"Slip\")]), [html.div(nobody), html.label_for(name, []), who]),")
        .replace(" nobody, html.label_for(email", " html.label_for(email");
    let dir = site(&format!("{SLIP}, html.section([html.named_by(\"news\"), html.h2([html.id(\"news\"), html.text(\"News\")])])"), &more);
    let tree = accepted(&["judge", "--page", "/", "--tree"], dir.path());
    let form = " form Slip\n   group Slip\n    textbox Name\n     required\n     text Enter your name.\n   textbox Email\n    required\n    text We never write.\n    text Enter an address.\n   button Check\n   button Clear\n  region News\n   heading 2 News\n";
    assert!(tree.contains(form), "{tree}");
    // The control can have its own id. Only the span it names is read with it.
    let more = more.replace("html.autocomplete(\"name\")", "html.id(\"contact\")")
        .replace("html.submit(\"Check\")", "html.span([html.id(\"slip-early-hint\"), html.text(\"Bring your ticket.\")]), html.submit(\"Check\")");
    let dir = site(SLIP, &more);
    let tree = accepted(&["judge", "--page", "/", "--tree"], dir.path());
    assert_eq!(tree.matches("Enter your name.").count(), 1, "{tree}");
    assert!(tree.contains("textbox Name\n     required\n     text Enter your name.\n") && tree.contains("Bring your ticket."), "{tree}");
}

#[test]
fn a_name_from_a_heading_needs_a_part_and_a_heading() {
    let heading = r#"html.h2([html.id("news"), html.text("News")])"#;
    each(&[
        (format!("html.section([html.named_by(\"other\"), {heading}])"), "Y007 · html.named_by(\"other\") takes its words from the part with that id, and none of this page has it"),
        (format!("html.section([html.named_by(\"news\"), {heading}])").replace("news", "opening news"), "Y007 · html.named_by(\"opening news\") needs one id without spaces"),
        (format!("html.section([html.named_by(\"\"), {heading}])"), "Y007 · html.named_by(\"\") needs one id without spaces"),
        (format!("html.div([html.named_by(\"news\"), {heading}])"), "Y007 · html.named_by(\"news\") names nothing here. It goes in the list of an html.section"),
        (format!("html.nav(\"News\", [html.named_by(\"news\"), {heading}])"), "Y007 · html.named_by(\"news\") names nothing here."),
        (format!("html.popover(html.summary(\"More\"), [html.named_by(\"news\"), {heading}])"), "Y007 · html.named_by(\"news\") names nothing here."),
    ], |(body, says)| {
        let said = checked(body, "");
        assert!(said.starts_with(says), "{body}\n{said}");
    });
    let shared = format!(r#"html.section([html.named_by("slip-name"), html.h2([html.id("slip-name"), html.text("Name")]), {SLIP}])"#);
    let said = checked(&shared, FILLING);
    assert!(said.starts_with("Y007 · More than one part of the page has the id of html.named_by"), "{said}");
    let legend = checked("html.local_form(Slip(name: _), filling)", "Slip(name Result(String, Nil))\nfilling name = [html.fieldset(html.legend([]), [html.label_for(name, []), html.input(name, \"Name\", [])]), html.submit(\"Check\")]\n");
    assert!(legend.starts_with("Y011 · This html.legend has no text"), "{legend}");
}

#[test]
fn a_box_that_hides_itself_is_refused() {
    let list = r#"html.div([html.id("list"), html.text("Boats")])"#;
    for body in [
        format!(r#"html.div([html.id("all"), html.toggle("short", "all", "Titles"), {list}])"#),
        format!(r#"html.toggle("short", "own", [html.id("own"), html.text("Titles")]), {list}"#),
    ] {
        let said = checked(&body, "");
        assert!(said.starts_with("Y028 · The part ") && said.contains("holds this html.toggle"), "{body}\n{said}");
    }
}

/// A site with this drawing and one more file of the same kind.
fn drawn(drawing: &str, body: &str, more: &str) -> TempDir {
    let dir = site(body, more);
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9" width="18" height="18">"#;
    fs::write(dir.path().join("static/boat.svg"), format!("{head}{drawing}</svg>")).unwrap();
    dir
}

const BOAT: &str = r##"<title>Boat</title><linearGradient id="sea"><stop stop-color="#fff"/></linearGradient><path fill="url(#sea)" style="mix-blend-mode:multiply" d="M0 0h9v9z"/>"##;

/// The drawing stands in the page with ids of its own, also twice, and what no attribute can say
/// is in a stylesheet, because the policy of the host lets no style stand in a page.
#[test]
fn a_drawing_from_a_file_stands_in_the_page_itself() {
    let dir = drawn(BOAT, r#"html.inline("/boat.svg", Alt("A boat"), html.class("lead")), html.inline("/boat.svg", Decoration, html.size(4, 4))"#, "");
    accepted(&["build"], dir.path());
    let out = dir.path().join("build/site");
    let text = fs::read_to_string(out.join("index.html")).unwrap();
    let one = |number: u32, alt: &str, size: &str, class: &str| format!(
        r##"<svg{alt}{size} viewBox="0 0 9 9"{class}><linearGradient id="aiv-draw-{number}-sea"><stop stop-color="#fff"></stop></linearGradient><path fill="url(#aiv-draw-{number}-sea)" d="M0 0h9v9z" class="aiv-draw-multiply"></path></svg>"##
    );
    let both = one(1, r#" role="img" aria-label="A boat""#, r#" width="18" height="18""#, r#" class="lead""#)
        + &one(2, r#" aria-hidden="true""#, r#" width="4" height="4""#, "");
    assert!(text.contains(&both), "{both}\n{text}");
    assert!(!text.contains('\0') && !text.contains("style="), "{text}");
    assert!(text.contains(r#"<link rel="stylesheet" href="/drawing.css?v="#), "{text}");
    assert_eq!(fs::read_to_string(out.join("drawing.css")).unwrap(), ".aiv-draw-multiply { mix-blend-mode: multiply }\n");
    let other = fs::read_to_string(out.join("pricing/index.html")).unwrap();
    assert!(!other.contains("drawing.css"), "{other}");
    // Its content is a part of the page, so another content is another verdict.
    accepted(&["check", "--no-browser"], dir.path());
    fs::write(dir.path().join("static/boat.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><script/></svg>"#).unwrap();
    assert!(refused(&["check", "--no-browser"], dir.path()).starts_with("H016 · "));
}

/// One refusal for each thing that a drawing of somebody else could do in a page. The rest of the
/// list is in src/pages/drawing.rs.
#[test]
fn a_drawing_that_could_do_more_than_draw_is_refused() {
    let body = r#"html.inline("/boat.svg", Alt("A boat"), [])"#;
    each(&[
        ("\n<script>x()</script>", "\"static/boat.svg\" · line 2 · The drawing has the element script. It would run code in the page. Take it out."),
        ("<path onclick=\"x()\"/>", "\"static/boat.svg\" · line 1 · The element path has onclick, which would run code in the page. Take it out."),
        ("<a href=\"/x\"><path/></a>", "The drawing has the element a. It is a link inside a drawing"),
        ("<animate attributeName=\"href\" to=\"/x\"/>", "The drawing has the element animate. It moves the drawing and can change an address."),
        ("<foreignObject><form/></foreignObject>", "The drawing has the element foreignObject. It holds a part of a page, such as a form."),
        ("<image href=\"https://other.example/x.png\"/>", "The drawing has the element image. It loads another file."),
        ("<path fill=\"url(https://other.example/x.svg#y)\"/>", "The drawing asks for \"https://other.example/x.svg#y\", and it can use nothing but its own parts."),
        ("<path style=\"background:url(/x)\"/>", "A style of the drawing has background, which the Kit does not know."),
        ("<style>@import '/x.css';</style>", "The style of the drawing has @import, which can load a file or move something."),
        ("<blink/>", "The drawing has the element blink. The Kit does not know it."),
        ("<path data-name=\"x\"/>", "The element path has the attribute data-name, which the Kit does not know."),
        ("<mask id=\"a\">\n<path mask=\"url(#a)\"/></mask>", "\"static/boat.svg\" · line 1 · The part \"a\" of the drawing uses itself, maybe by way of another one."),
    ], |(drawing, says)| {
        let said = refused(&["check", "--no-browser"], drawn(drawing, body, "").path());
        assert!(said.starts_with("H016 · ") && said.contains(says), "{drawing}\n{said}");
    });
    // The Kit has to read the file, so the source names it.
    let named = "show name = html.inline(html.path([name]), Alt(\"A boat\"), [])\n";
    for (body, more, says) in [
        ("show(\"boat.svg\")", named, "H016 · This address comes from data in show, and html.inline takes only a file of static/"),
        ("html.inline(\"/site.css\", Decoration, [])", "", "H016 · \"/site.css\" is no SVG file of static/."),
        ("html.inline(\"https://other.example/x.svg\", Decoration, [])", "", "H016 · \"https://other.example/x.svg\" is no SVG file of static/."),
        ("html.inline(\"/boat.svg\", Decoration, html.lazy)", "", "Y004 · html.lazy waits with a file until somebody scrolls to it"),
    ] {
        let said = refused(&["check", "--no-browser"], drawn("", body, more).path());
        assert!(said.starts_with(says), "{body}\n{said}");
    }
    // The Kit writes this file for the drawings of the site, if one of them needs it.
    let dir = drawn(BOAT, body, "");
    fs::write(dir.path().join("static/drawing.css"), "p { color: red }").unwrap();
    let said = refused(&["check", "--no-browser"], dir.path());
    assert!(said.starts_with("H008 · \"static/drawing.css\" · The Kit writes /drawing.css for the drawings of this site."), "{said}");
}
