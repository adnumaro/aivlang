//! Forms that stay in the browser, in Chromium: what `aivk compare` finds by filling them in beside
//! the design, what `aivk check --browser` finds without one, and what a comparison counts.
use super::{CSS, Command, Path, TempDir, Value, compared, folder, fs, html, json, messages, projects, same};

const STYLE: &str = "form { padding: 8px }
.error, .ready, .paper { display: none }
input:user-invalid + .error { display: block }
form:valid .ready { display: block }
@media print { .paper { display: block } }
";
/// The slip of a design: two fields, their words, a button to check it and one to clear it.
const SLIP: &str = r#"<main><h1>Boats</h1><form method="dialog" autocomplete="off"><p class="paper">Slip of the harbour</p><label for="a">Name</label><input id="a" name="name" required pattern=".*\S.*"><span class="error">Enter your name.</span><label for="b">Email</label><input id="b" type="email" name="email" required><span class="error">Enter an address.</span><button>Check</button><output><span class="ready">Ready to print.</span></output><button type="reset">Clear</button></form></main>"#;
/// The same in Aiv, with the name of the equation for its parts in place of FILLING.
const FILLING: &str = r#"FILLING name email =
  paper = [html.class("paper"), html.text("Slip of the harbour")] |> html.p
  who = html.input(name, "Name", [])
  nobody = name, [html.class("error"), html.text("Enter your name.")] |> html.error_for
  mail = email, "Email", html.autocomplete("email") |> html.input
  nowhere = email, [html.class("error"), html.text("Enter an address.")] |> html.error_for
  ready = [html.class("ready"), html.text("Ready to print.")] |> html.span html.output
  [paper, html.label_for(name, []), who, nobody, html.label_for(email, []), mail, nowhere, html.submit("Check"), ready, html.reset("Clear")]
"#;
const SENT: &str = r#"sent = frame([html.h1("Boats"), html.form(Ask(name: _, email: _), sending)])
sending name email =
  paper = [html.class("paper"), html.text("Slip of the harbour")] |> html.p
  who = html.input(name, "Name", [])
  nobody = [html.class("error"), html.text("Enter your name.")] |> html.span
  mail = email, "Email", html.autocomplete("email") |> html.input
  nowhere = [html.class("error"), html.text("Enter an address.")] |> html.span
  ready = [html.class("ready"), html.text("Ready to print.")] |> html.span html.output
  [paper, html.label_for(name, []), who, nobody, html.label_for(email, []), mail, nowhere, html.submit("Check"), ready, html.reset("Clear")]
"#;
const VIEW: &str = "view page = case page\n  Home(..) -> sample\nSlip(name String, email String)\nsample = frame([html.h1(\"Boats\"), html.local_form(Slip(name: _, email: _), filling)])\n";

fn slip() -> TempDir {
    let dir = folder(&format!("{VIEW}{}", FILLING.replace("FILLING", "filling")), STYLE);
    projects::write(dir.path(), "design/Main.html", html(STYLE, SLIP));
    dir
}

/// The states of the form that a comparison walks through, and not only the ones after one press.
const STEPS: [&str; 7] = ["filled in badly", "filled in with spaces", "filled in well", "filled in well and sent", "printed", "cleared", "cleared and sent"];

/// Eight faults of a slip, each planted on one side. Without filling in the form a comparison would
/// miss six of them, so each has to be found in one of its steps.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_comparison_fills_in_a_form_badly_and_well_and_prints_it() {
    let dir = slip();
    let (report, out) = compared(dir.path(), &["Main=site.sample"]);
    same(&report);
    assert!(out.status.success());
    // The page and what one press or some letters change, four controls under the mouse and the
    // keyboard, and the steps of the form.
    let all = report["states"].as_u64().unwrap();
    assert_eq!(report["same"], all);

    let root = dir.path().join("site");
    let source = fs::read_to_string(root.join("src/site.aivl")).unwrap();
    // In the page, by another equation for each, or in a copy of the design.
    let mut more = String::new();
    let mut plant = |name: &str, slip: &str, from: &str, to: &str| {
        let filling = FILLING.replace("FILLING", &format!("{name}_parts"));
        assert!(filling.contains(from), "{from}");
        more += &format!("{name} = frame([html.h1(\"Boats\"), {slip}, {name}_parts)])\n{}", filling.replace(from, to));
    };
    let local = "html.local_form(Slip(name: _, email: _)";
    plant("optional", "html.local_form(Loose(name: _, email: _)", "", "");
    plant("any_text", local, "html.autocomplete(\"email\")", "[]");
    plant("wrong_words", local, "Ready to print.", "Sent.");
    plant("no_clear", local, "html.reset(\"Clear\")", "html.submit(\"Clear\")");
    plant("no_paper", local, "[paper, ", "[");
    // The name and the email go into the address of the page. Its fields look the same.
    more += SENT;
    let view = source.replace("Slip(name String, email String)\n", "Slip(name String, email String)\nLoose(name Result(String, Nil), email String)\n").replace("  Home(..) -> sample\n", "  Home(..) -> sample\n  Ask(..) -> sample\n");
    projects::write(&root, "src/site.aivl", format!("{view}{more}"));
    projects::write(&root, "src/sitemap.aivl", "Page = Home(open Bool) | Ask(name String, email String)\n");
    projects::fill(&root, "pages/sitemap", &["Ask.path=/ask", "Ask.state=name \"\", email \"\""]);
    let mut pairs = Vec::new();
    for (name, says) in [
        ("optional", "The text \"Enter your name.\""),
        ("any_text", "The text \"Enter an address.\""),
        ("wrong_words", "The text \"Ready to print.\""),
        ("no_clear", "The field"),
        ("no_paper", "The text \"Slip of the harbour\""),
        ("sent", "The form with \"Check\" stays in the browser in the design. On the page it asks for \"/ask/?name="),
    ] {
        projects::write(dir.path(), &format!("design/{name}.html"), html(STYLE, SLIP));
        pairs.push((name, format!("{name}=site.{name}"), says));
    }
    // The Kit always writes these two, so here the design has the fault.
    for (name, from, to, says) in [
        ("spaces", " pattern=\".*\\S.*\"", "", "The text \"Enter your name.\""),
        ("no_words", "<span class=\"error\">Enter your name.</span>", "<span class=\"error\"></span>", "The text \"Enter your name.\""),
    ] {
        assert!(SLIP.contains(from));
        projects::write(dir.path(), &format!("design/{name}.html"), html(STYLE, &SLIP.replace(from, to)));
        pairs.push((name, format!("{name}=site.sample"), says));
    }
    let args: Vec<_> = pairs.iter().map(|(_, pair, _)| pair.as_str()).collect();
    let (report, out) = compared(dir.path(), &args);
    assert!(!out.status.success());
    let findings = report["findings"].as_array().unwrap();
    for (name, _, says) in &pairs {
        let step = |page: &Value| {
            let page = page.as_str().unwrap();
            page.starts_with(&format!("{name} > ")) && STEPS.iter().any(|step| page.ends_with(&format!(", {step}")))
        };
        let own = findings.iter().filter(|one| one["pages"].as_array().unwrap().iter().any(step));
        let said: Vec<_> = own.map(|one| one["message"].as_str().unwrap()).collect();
        assert!(said.iter().any(|one| one.contains(says)), "{name}: {said:#?}");
    }
    // The design alone says how many pictures there are, whatever is wrong with the page.
    for board in report["artboards"].as_array().unwrap() {
        assert_eq!(board["states"], all, "{board}");
        assert!(board["same"].as_u64().unwrap() < all, "{board}");
    }
    // Each reason has the pictures that it is in.
    let causes = report["causes"].as_array().unwrap();
    let paper = causes.iter().find(|one| one["cause"] == "The text \"Slip of the harbour\" of the design is not on the page").unwrap();
    assert_eq!(paper["states"], json!(["no_paper > Check, printed"]));
}

/// The pictures after the one on paper are for the screen again.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_printed_form_does_not_print_what_comes_after_it() {
    let css = "@media print { h1 { display: none } }\n";
    let dir = folder(
        "view page = case page\n  Home(..) -> sample\nsample = frame([html.h1(\"Boats\"), html.form(Ask(name: _), asking), more(\"One\"), more(\"Two\"), more(\"Three\"), more(\"Four\"), more(\"Five\"), more(\"Six\")])\nmore name = html.summary(name), [html.id(name), html.p(\"Open.\"), html.details(html.summary(\"More about \" <> name), [html.id(name <> \"-more\"), html.text(\"More.\")])] |> html.details\nasking name = [html.label_for(name, []), html.input(name, \"Name\", []), html.submit(\"Find\")]\n",
        css,
    );
    let root = dir.path().join("site");
    projects::edit(&root, "src/site.aivl", "  Home(..) -> sample\n", "  Home(..) -> sample\n  Ask(..) -> sample\n");
    projects::write(&root, "src/sitemap.aivl", "Page = Home(open Bool) | Ask(name String)\n");
    projects::fill(&root, "pages/sitemap", &["Ask.path=/ask", "Ask.state=name \"\""]);
    let more = ["One", "Two", "Three", "Four", "Five", "Six"].map(|name| format!("<details><summary>{name}</summary><p>Open.</p><details><summary>More about {name}</summary>More.</details></details>"));
    let body = format!("<main><h1>Boats</h1><form action=\"/find\"><label for=\"a\">Name</label><input id=\"a\" name=\"name\"><button>Find</button></form>{}</main>", more.concat());
    projects::write(dir.path(), "design/Main.html", html(css, &body));
    let (report, _) = compared(dir.path(), &["Main=site.sample"]);
    same(&report);
    // This form of the design goes to a service, so nobody sends it filled in.
    assert!(!report.to_string().contains("and sent"), "{report:#}");
}

/// A page that fails in its first picture hides what comes after, and not how much that is.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_page_that_fails_early_does_not_make_the_total_smaller() {
    let dir = slip();
    let count = || {
        let (report, _) = compared(dir.path(), &["Main=site.sample"]);
        (report["states"].clone(), report["same"].clone(), report)
    };
    let (all, good, _) = count();
    assert_eq!(all, good);
    projects::edit(&dir.path().join("site"), "src/site.aivl", "html.h1(\"Boats\")", "html.h1(\"Ships\")");
    let (states, good, report) = count();
    assert_eq!((states, good), (all.clone(), json!(0)));
    let causes = report["causes"].as_array().unwrap();
    let lost = causes.iter().find(|one| one["cause"].as_str().unwrap().starts_with("The page differs in an earlier picture")).unwrap();
    let first = causes.iter().find(|one| one["cause"] == "The text \"Ships\" of the page is not in the design").unwrap();
    assert_eq!(lost["pictures"].as_u64().unwrap() + first["pictures"].as_u64().unwrap(), all.as_u64().unwrap());
    assert!(first["place"].as_str().unwrap().starts_with("src/site.aivl:"), "{first}");
}

/// What a check says about the pages of this site in Chromium.
fn check(root: &Path) -> Value {
    let out = Command::new(projects::KIT).args(["check", "--browser", "--json"]).arg(root).output().unwrap();
    let mut report: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"));
    report["judged"].take()
}

/// Without a design the check visits each local form empty, wrong, right and cleared.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_check_fills_in_every_local_form() {
    let dir = slip();
    let root = dir.path().join("site");
    let report = check(&root);
    assert_eq!(report["ok"], true, "{report:#}");
    let pages = report["browser"]["pages"].to_string();
    assert!(pages.contains("[local forms filled in]"), "{pages}");
    let sheet = fs::read_to_string(root.join("static/site.css")).unwrap();
    fs::write(root.join("static/valid.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    // The mark appears only after both fields are right. It comes with the stylesheet.
    fs::write(root.join("static/site.css"), format!("{sheet}form:valid .ready {{ background: url(/valid.svg) }}\n")).unwrap();
    let marked = check(&root);
    assert_eq!(marked["ok"], true, "{marked:#}");
    let bytes = |part: &Value| part["local_styles"][0]["bytes"].as_u64().unwrap();
    assert_eq!(bytes(&report), sheet.len() as u64);
    assert!(bytes(&marked) > fs::metadata(root.join("static/site.css")).unwrap().len());
    // Both the fresh judgment and a cache hit include the embedded file.
    for _ in 0..2 {
        let out = Command::new(projects::KIT).args(["check", "--no-browser", "--json"]).arg(&root).output().unwrap();
        let cached: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(out.status.success());
        assert_eq!(cached["judged"]["local_styles"], marked["local_styles"]);
    }
    assert!(marked["browser"]["pages"].to_string().contains("[local forms filled in]"), "{marked:#}");
    for (css, rule, says) in [
        (sheet.replace(".error, .ready", ".ready"), "local-early", "The words about a mistake in name show before anybody has typed."),
        (sheet.replace("input:user-invalid + .error", ".never + .error"), "local-late", "Somebody leaves name empty or wrong and submits, and its words do not show."),
    ] {
        fs::write(root.join("static/site.css"), css).unwrap();
        let report = check(&root);
        let found = &report["findings"][0];
        assert_eq!((&found["code"], &found["rule"]), (&json!("Y029"), &json!(rule)), "{report:#}");
        assert!(found["message"].as_str().unwrap().starts_with(says), "{found:#}");
        assert_eq!(found["file"], "src/site.aivl", "{found:#}");
    }
    // A form inside something closed is visited too.
    fs::write(root.join("static/site.css"), sheet.replace("input:user-invalid + .error", ".never + .error")).unwrap();
    projects::edit(&root, "src/site.aivl", "html.local_form(Slip(name: _, email: _), filling)", "html.details(html.summary(\"Slip\"), [html.name(\"one\"), html.local_form(Slip(name: _, email: _), filling)])");
    assert_eq!(check(&root)["findings"][0]["rule"], "local-late");

    // Test a real empty submission, even if a field starts with a valid value. The
    // required select and radio group already have choices that a person cannot clear.
    let order = r#"view page = case page
  Home(..) -> sample
Size = Small | Large
Order(name String, count Int, size Size, wide Size)
sample = frame([html.h1("Order"), html.local_form(Order(name: "Ana", count: 2, size: Large, wide: Small), ordering)])
ordering name count size wide =
  sizes = [html.option(Small, "Small"), html.option(Large, "Large")]
  choices = [html.label_for(wide, []), html.choice(Small, "S"), html.choice(Large, "L")]
  who = [html.label_for(name, []), html.input(name, "Name", html.placeholder("Name")), html.error_for(name, [html.class("error"), html.text("Enter a name.")])]
  how_many = [html.label_for(count, []), html.number(count, "Count", []), html.error_for(count, [html.class("error"), html.text("Enter a number.")])]
  which = [html.label_for(size, []), html.select(size, "Size", sizes, []), html.error_for(size, [html.class("error"), html.text("Choose a size.")])]
  width = [html.radios(wide, "Width", choices, []), html.error_for(wide, [html.class("error"), html.text("Choose a width.")])]
  [..who, ..how_many, ..which, ..width, html.submit("Check"), html.reset("Clear")]
"#;
    let dir = folder(order, STYLE);
    let root = dir.path().join("site");
    let report = check(&root);
    assert_eq!(report["ok"], true, "{report:#}");
    // Spaces still show the error. Only a genuinely empty name reveals the missing words.
    fs::write(root.join("static/site.css"), format!("{CSS}{STYLE}input:placeholder-shown + .error {{ display: none }}\n")).unwrap();
    let report = check(&root);
    assert_eq!(report["findings"][0]["rule"], "local-late", "{report:#}");
    assert!(report["findings"][0]["message"].as_str().unwrap().contains("leaves name empty"), "{report:#}");
}

/// A box that changes nothing, or that nobody finds again, is no use to anybody.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_check_refuses_a_box_that_does_nothing_or_hides_itself() {
    let dir = folder(
        "view page = case page\n  Home(..) -> sample\nsample = frame([html.h1(\"Boats\"), html.toggle(\"short\", \"list\", \"Titles only\"), html.p([html.id(\"list\"), html.text(\"Kept.\")])])\n",
        "",
    );
    let root = dir.path().join("site");
    let first = |css: &str| {
        fs::write(root.join("static/site.css"), css).unwrap();
        let report = check(&root);
        report["findings"][0].clone()
    };
    for css in ["", "main:has(#shrot:checked) #list { display: none }", "#short:checked { accent-color: red }"] {
        let found = first(css);
        assert_eq!((&found["code"], &found["rule"]), (&json!("Y028"), &json!("toggle-same")), "{css}: {found:#}");
        assert_eq!(found["file"], "src/site.aivl");
    }
    // Whoever has pressed it does not find it again, however the rule hides it.
    for hidden in ["display: none", "visibility: hidden", "opacity: 0", "position: absolute; left: -9999px", "transform: scale(0)"] {
        assert_eq!(first(&format!("main:has(#short:checked) {{ {hidden} }}"))["rule"], "toggle-hides", "{hidden}");
    }
    // A label that everybody sees is enough, as for a box that the stylesheet draws itself.
    assert_eq!(first("#short { opacity: 0 } main:has(#short:checked) #list { color: red }"), Value::Null);
    // What the check does not try can still show a difference: paper, a width between, the mouse.
    let rule = "main:has(#short:checked) #list { color: red }";
    for css in [
        format!("@media print {{ {rule} }}"),
        format!("@media (min-width: 600px) and (max-width: 900px) {{ {rule} }}"),
        "main:has(#short:checked) #list:hover { color: red }".to_owned(),
    ] {
        assert_eq!(first(&css), Value::Null, "{css}");
    }
    // One that it did try, or that is about another box, says nothing for this one.
    for css in ["@media (max-width: 500px) { main:has(#short:checked) #list { color: canvastext } }", "@media print { main:has(#other:checked) #list, #short:checked { color: red } }"] {
        assert_eq!(first(css)["rule"], "toggle-same", "{css}");
    }
    // A list with nothing to hide proves nothing, if the same box hides something in another one.
    projects::edit(&root, "src/site.aivl", "sample = frame([html.h1(\"Boats\"), html.toggle(\"short\", \"list\", \"Titles only\"), html.p([html.id(\"list\"), html.text(\"Kept.\")])])\n",
        "sample = listed(html.span(\"Kept.\"))\nempty = listed([])\nlisted parts = frame([html.h1(\"Boats\"), html.toggle(\"short\", \"list\", \"Titles only\"), html.p([html.id(\"list\"), ..parts])])\n");
    let css = "main:has(#short:checked) #list span { display: none }";
    assert_eq!(first(css), Value::Null);
    // One that only a narrow screen shows counts.
    assert_eq!(first("@media (max-width: 500px) { main:has(#short:checked) #list { display: none } }"), Value::Null);
}

/// The design has a picture after a press, and an equation has no page there.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_press_that_leaves_an_equation_needs_a_page() {
    let dir = folder(
        "view page = case page\n  Home(..) -> sample\nsample = frame([html.h1(\"Boats\"), html.a(Home(True), \"Open\")])\nopened = frame([html.h1(\"Open boats\"), html.a(Home(True), \"Open\")])\n",
        "",
    );
    let body = "<main><h1>Boats</h1><a href=\"#\" onclick=\"document.querySelector('h1').textContent = 'Open boats'; return false\">Open</a></main>";
    projects::write(dir.path(), "design/Main.html", html("", body));
    let (report, out) = compared(dir.path(), &["Main=site.sample"]);
    assert!(!out.status.success());
    let said = messages(&report);
    assert!(said[0].contains("leads to another page, and behind an equation there is none. Name the page after it"), "{said:?}");
    assert_eq!((&report["states"], &report["same"]), (&json!(4), &json!(3)), "{report:#}");
    let (report, _) = compared(dir.path(), &["Main=site.sample", "Main > Open=site.opened"]);
    same(&report);
    assert_eq!(report["states"], 4, "{report:#}");
}

/// A control over most of the window is one like any other. Only if the page has none, a press
/// beside something can do the same there, and nothing here presses beside something.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_control_over_the_whole_window_is_pressed_like_any_other() {
    let css = "body, h1, p { margin: 0 }\n.cover { display: block; width: 100%; height: 760px; background: #cde }\n";
    let dir = folder(
        "view page = case page\n  Home(..) -> sample\nsample = frame([html.a(\"#top\", [html.class(\"cover\"), html.text(\"Enter the harbour\")]), html.h1([html.id(\"top\"), html.text(\"Boats\")])])\nbare = frame([html.p([html.class(\"cover\"), html.text(\"Enter the harbour\")]), html.h1(\"Boats\")])\n",
        css,
    );
    let body = "<main><a class=\"cover\" href=\"#\" onclick=\"document.querySelector('h1').textContent = 'Berths'; return false\">Enter the harbour</a><h1>Boats</h1></main>";
    projects::write(dir.path(), "design/Main.html", html(css, body));
    let (report, out) = compared(dir.path(), &["Main=site.sample"]);
    assert!(!out.status.success(), "{report:#}");
    assert!(messages(&report)[0].contains("Pressing the link \"Enter the harbour\""), "{report:#}");
    // The page as it opens, the press, the mouse and the keyboard.
    assert_eq!((&report["states"], &report["same"]), (&json!(4), &json!(3)), "{report:#}");
    let (report, _) = compared(dir.path(), &["Main=site.bare"]);
    assert!(report["not_pressed"]["because only a press beside something does this on the page"].is_array(), "{report:#}");
    assert!(!messages(&report).iter().any(|one| one.contains("nothing to press")), "{report:#}");
}

/// A design can load a file for a field, such as a mark. That hides no request of the page.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_file_of_the_design_does_not_hide_what_the_page_sends() {
    let dir = slip();
    let root = dir.path().join("site");
    projects::write(&root, "src/sitemap.aivl", "Page = Home(open Bool) | Ask(name String, email String)\n");
    projects::edit(&root, "src/site.aivl", "  Home(..) -> sample\n", "  Home(..) -> sample\n  Ask(..) -> sample\n");
    projects::fill(&root, "pages/sitemap", &["Ask.path=/ask", "Ask.state=name \"\", email \"\""]);
    let source = fs::read_to_string(root.join("src/site.aivl")).unwrap();
    projects::write(&root, "src/site.aivl", source + SENT);
    let mark = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"><path d=\"M0 0h9v9z\"/></svg>";
    for file in ["design/mark.svg", "site/static/mark.svg", "site/static/other.svg"] {
        projects::write(dir.path(), file, mark);
    }
    let marked = |address: &str| format!("{STYLE}input:focus {{ background: url({address}) }}\n");
    projects::write(dir.path(), "design/Main.html", html(&marked("mark.svg"), SLIP));
    projects::write(dir.path(), "design/sent.html", html(&marked("mark.svg"), SLIP));
    let site = |address: &str| fs::write(root.join("static/site.css"), format!("{CSS}{}", marked(address))).unwrap();
    site("/mark.svg");
    let (report, _) = compared(dir.path(), &["Main=site.sample", "sent=site.sent"]);
    let said = messages(&report);
    assert!(said.iter().any(|one| one.contains("On the page it asks for \"/ask/?name=")), "{report:#}");
    // The mark has the same pixels whether the design loads it or the page already has it.
    let board = |name: &str| report["artboards"].as_array().unwrap().iter().find(|one| one["artboard"] == name).unwrap().clone();
    assert_eq!(board("Main")["same"], board("Main")["states"], "{report:#}");
    assert_eq!(board("sent")["states"], board("Main")["states"], "{report:#}");
    assert!(board("sent")["same"].as_u64() < board("sent")["states"].as_u64(), "{report:#}");
    // Even a different address for those pixels sends nothing when a field gets focus.
    for address in ["/other.svg", "/mark.svg?focus"] {
        site(address);
        let (local, out) = compared(dir.path(), &["Main=site.sample"]);
        same(&local);
        assert!(out.status.success());
        assert_eq!(local["states"], board("Main")["states"], "{local:#}");
    }
}

/// What follows a picture that differs is not looked at, and it counts.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_press_behind_a_page_that_differs_counts_as_missed() {
    let dir = folder(
        "view page = case page\n  Home(..) -> sample\nsample = opened(\"Rowing boats.\")\nlate = opened(\"Sailing boats.\")\nopened words = frame([html.h1(\"Boats\"), html.details(html.summary(\"More\"), [html.p(words), html.details(html.summary(\"Berths\"), [html.p(\"Ten.\")])])])\n",
        "",
    );
    let body = "<main><h1>Boats</h1><details><summary>More</summary><p>Rowing boats.</p><details><summary>Berths</summary><p>Ten.</p></details></details></main>";
    projects::write(dir.path(), "design/Main.html", html("", body));
    let (report, _) = compared(dir.path(), &["Main=site.sample"]);
    same(&report);
    let all = report["states"].clone();
    let (report, _) = compared(dir.path(), &["Main=site.late"]);
    assert_eq!(report["states"], all, "{report:#}");
    let causes = report["causes"].as_array().unwrap();
    let lost = causes.iter().find(|one| one["cause"].as_str().unwrap().starts_with("The page differs in an earlier picture")).unwrap();
    assert!(lost["states"].as_array().unwrap().contains(&json!("Main > More > Berths")), "{lost:#}");
}
