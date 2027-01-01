//! The pages of a program are one type. Its contract gives each one an address, the Kit
//! derives both directions, and `aivk build` writes the pages that need no server.
#[path = "pages/local.rs"]
mod local;
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

const TYPES: &str = "Page = Home | Pricing | Post(slug String) | NewPost | Tasks(sort Sort, page Int, tags List(String), team Result(Int, Nil)) | Member(team Int, role Role, name Name, active Bool)
Sort = Due | HighestPrice
Role = Editor | Owner
Name = Name(String)
";
const VIEW: &str = r#"view page = case page
  Home -> frame("Home", [BODY])
  Pricing -> frame("Prices", [])
  Post(slug) -> frame(slug, html.a(Home, "Home"))
  NewPost -> frame("New", [])
  Tasks(sort, ..) -> frame(sorted(sort), [])
  Member(..) -> frame("Member", [])
sorted sort = case sort
  Due -> "due"
  HighestPrice -> "price"
written = [Post("first")]
lost = frame("Nothing here", [])
frame title body = Html(lang: "en", title: title, head: html.stylesheet("/site.css"), before: [], main: [html.h1(title), ..body], after: [])
"#;
const FORM: [&str; 10] = [
    "view=site.view",
    "write=site.written",
    "missing=site.lost",
    "Home.path=/",
    "Pricing.path=/pricing",
    "Post.path=/blog/{slug}",
    "NewPost.path=/blog/new",
    "Tasks.path=/tasks",
    "Tasks.state=sort Due, page 1, tags none, team none",
    "Member.path=/teams/{team}/{role}/{name}/{active}",
];

/// A site with this in the main element of its first page, and more equations.
fn site(body: &str, more: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["src", "static/images"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::write(root.join("src/sitemap.aivl"), TYPES).unwrap();
    fs::write(root.join("src/site.aivl"), VIEW.replace("BODY", body) + more).unwrap();
    fs::write(root.join("static/site.css"), ".lead, .wide { color: red }\nbody { background: url(images/a%20b.svg) }\n").unwrap();
    fs::write(root.join("static/images/a b.svg"), "<svg/>").unwrap();
    projects::modules(
        root,
        "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view','written','lost']\nimports=['aiv/html','sitemap']\ncalls=[]\n",
    );
    projects::fill(root, "pages/sitemap", &FORM);
    dir
}

fn asked(args: &[&str], root: &Path) -> (bool, String) {
    let out = Command::new(KIT).args(args).current_dir(root).output().unwrap();
    let text = if out.status.success() { out.stdout } else { out.stderr };
    (out.status.success(), String::from_utf8(text).unwrap())
}

#[track_caller]
fn accepted(args: &[&str], root: &Path) -> String {
    let (ok, text) = asked(args, root);
    assert!(ok, "{args:?}\n{text}");
    text
}

/// The first line of a refusal.
#[track_caller]
fn refused(args: &[&str], root: &Path) -> String {
    let (ok, text) = asked(args, root);
    assert!(!ok, "{args:?}\n{text}");
    text.lines().next().unwrap().to_owned()
}

/// What the first page has in its main element.
#[track_caller]
fn home(body: &str, more: &str) -> String {
    let dir = site(body, more);
    accepted(&["build"], dir.path());
    let text = fs::read_to_string(dir.path().join("build/site/index.html")).unwrap();
    let (_, rest) = text.split_once("<main><h1>Home</h1>").unwrap();
    rest.split_once("</main>").unwrap().0.to_owned()
}

/// The refusal of a site with this in its first page.
#[track_caller]
fn wrong(body: &str, more: &str) -> String {
    refused(&["check"], site(body, more).path())
}

/// Every file of a folder.
fn files(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, start: &str, all: &mut Vec<String>) {
        for item in fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let name = format!("{start}{}", item.file_name().to_string_lossy());
            match item.file_type().unwrap().is_dir() {
                true => walk(&item.path(), &format!("{name}/"), all),
                false => all.push(name),
            }
        }
    }
    let mut all = Vec::new();
    walk(dir, "", &mut all);
    all.sort();
    all
}

/// A page, a text and a name for either stand where an address goes.
#[test]
fn a_link_takes_a_page_or_an_address() {
    let all = [
        ("Home", "/"),
        ("Pricing", "/pricing/"),
        ("Post(\"first\")", "/blog/first/"),
        ("Tasks(sort: Due, page: 1, tags: [], team: Error(Nil))", "/tasks/"),
        ("Tasks(sort: HighestPrice, page: 2, tags: [\"a b\", \"\"], team: Ok(-3))", "/tasks/?sort=highest-price&amp;page=2&amp;tags=a%20b&amp;tags=&amp;team=-3"),
        ("Member(team: 7, role: Owner, name: Name(\"Ada\"), active: True)", "/teams/7/owner/Ada/true/"),
        ("html.at(Pricing, \"plans\")", "/pricing/#plans"),
        ("\"https://example.org/a?b=c#d\"", "https://example.org/a?b=c#d"),
        ("\"mailto:ada@example.org?subject=Hi\"", "mailto:ada@example.org?subject=Hi"),
        ("\"tel:+34600000000\"", "tel:+34600000000"),
        ("\"#top\"", "#top"),
        ("\"/images/a b.svg#x\"", "/images/a%20b.svg?v=DIGEST#x"),
        ("rules", "https://rules.example.org/"),
        ("best", "/pricing/"),
    ];
    let body: Vec<_> = all.iter().map(|(to, _)| format!("html.a({to}, [])")).collect();
    let own = home(&body.join(", "), "rules = \"https://rules.example.org/\"\nbest = Pricing\n");
    // The start of the SHA-256 of <svg/>.
    let digest = "d4dc56669143";
    let links: String = all.iter().map(|(_, to)| format!("<a href=\"{}\"></a>", to.replace("DIGEST", digest))).collect();
    assert_eq!(own, links);
    // The same inside a helper, a record, a list and a tuple.
    let more = "Nav(to Url, label String)
item to label = html.a(to, label)
menu rows = case rows
  [] -> []
  [Nav(to, label), ..rest] -> [item(to, label), ..menu(rest)]
pairs rows = case rows
  [] -> []
  [#(to, label), ..rest] -> [item(to, label), ..pairs(rest)]
";
    let own = "item(Pricing, \"a\"), html.div(menu([Nav(to: Home, label: \"b\"), Nav(to: \"#x\", label: \"c\")])), html.div(pairs([#(Home, \"d\"), #(Pricing, \"e\")]))";
    assert_eq!(
        home(own, more),
        "<a href=\"/pricing/\">a</a><div><a href=\"/\">b</a><a href=\"#x\">c</a></div><div><a href=\"/\">d</a><a href=\"/pricing/\">e</a></div>"
    );
}

/// Links on both sides of a spread, and pages, addresses and classes out of lists that a
/// spread puts together. The Kit reads each text of such a list.
#[test]
fn links_stand_beside_a_spread() {
    let more = "menu = [Home, Pricing]
others = [\"https://example.org\"]
link to = html.li(html.a(to, []))
tone class = html.li(html.class(class))
places = [html.at(Pricing, \"plans\")]
list links = map(links, link)
";
    let links = |all: &[&str]| all.iter().map(|to| format!("<li><a href=\"{to}\"></a></li>")).collect::<String>();
    for (list, to) in [
        ("[link(Post(\"first\")), ..map(menu, link), link(\"#top\"), ..map(others, link), link(Home)]", &["/blog/first/", "/", "/pricing/", "#top", "https://example.org", "/"][..]),
        ("map([Post(\"first\"), ..menu, Home], link)", &["/blog/first/", "/", "/pricing/", "/"]),
        ("map([\"#top\", ..others, \"tel:+34600000000\"], link)", &["#top", "https://example.org", "tel:+34600000000"]),
        // Beside a list of addresses a page becomes one, before it and after it.
        ("list([Home, ..places, Pricing, ..places])", &["/", "/pricing/#plans", "/pricing/", "/pricing/#plans"]),
    ] {
        assert_eq!(home(&format!("html.ul({list})"), more), format!("<ul>{}</ul>", links(to)), "{list}");
    }
    let tones = "tones = [\"wide\"]\n";
    let own = home("html.ul(map([..tones, \"lead\", ..tones], tone))", &format!("{more}{tones}"));
    assert_eq!(own, "<ul><li class=\"wide\"></li><li class=\"lead\"></li><li class=\"wide\"></li></ul>");
    let wrong = |list: &str| wrong(&format!("html.ul(map({list}, link))"), &more.replace("example.org", "example"));
    let form = "is no address. An address in the source starts with https://, http://, mailto: or tel:, with / for a file of static/, or with # for a place in the page.";
    assert_eq!(wrong("[\"#top\", ..others, \"#end\"]"), format!("H008 · \"https://example\" {form}"));
}

/// A list before |> gets the addresses that it gets between the parentheses of a call. The
/// build writes both rows in the same way.
#[test]
fn a_chain_takes_the_addresses_that_a_call_takes() {
    let more = "link to = html.a(to, [])
pairs all List(#(Url, String)) = map(all, pair)
pair one #(Url, String) = html.a(one.0, one.1)
under all List(Url) word = [html.text(word), ..map(all, link)]
";
    for (call, chain, shown) in [
        ("html.p(map([\"#a\", \"#b\"], link))", "[\"#a\", \"#b\"] |> map(link) html.p", "<p><a href=\"#a\"></a><a href=\"#b\"></a></p>"),
        ("html.p(pairs([#(Home, \"a\"), #(Pricing, \"b\")]))", "[#(Home, \"a\"), #(Pricing, \"b\")] |> pairs html.p", "<p><a href=\"/\">a</a><a href=\"/pricing/\">b</a></p>"),
        ("html.p(under([\"#a\", \"#b\"], \"c\"))", "[\"#a\", \"#b\"], \"c\" |> under html.p", "<p>c<a href=\"#a\"></a><a href=\"#b\"></a></p>"),
    ] {
        for row in [call, chain] {
            assert_eq!(home("card", &format!("card = {row}\n{more}")), shown, "{row}");
        }
        let dir = site("card", &format!("card = {call}\n{more}"));
        accepted(&["build"], dir.path());
        let source = fs::read_to_string(dir.path().join("src/site.aivl")).unwrap();
        assert!(source.contains(&format!("\ncard = {chain}\n")), "{source}");
    }
}

/// The address of a page can only mean that page, so the Kit writes its value.
#[test]
fn the_address_of_a_page_becomes_its_value() {
    let all = [
        ("/pricing", "Pricing"),
        ("/pricing/", "Pricing"),
        ("/", "Home"),
        ("/blog/first", "Post(\"first\")"),
        ("/blog/new", "NewPost"),
        ("/pricing#plans", "html.at(Pricing, \"plans\")"),
        ("/tasks", "Tasks(sort: Due, page: 1, tags: [], team: Error(Nil))"),
        ("/teams/7/owner/Ada/true", "Member(team: 7, role: Owner, name: Name(\"Ada\"), active: True)"),
    ];
    let body: Vec<_> = all.iter().map(|(text, _)| format!("html.a(\"{text}\", [])")).collect();
    let dir = site(&body.join(", "), "");
    assert!(accepted(&["build"], dir.path()).starts_with("Corrected src/site.aivl"));
    let source = fs::read_to_string(dir.path().join("src/site.aivl")).unwrap();
    for (text, value) in all {
        assert!(source.contains(&format!("html.a({value}, [])")), "{text}\n{source}");
    }
}

/// Nobody sees a link that leads nowhere, so each of these says what to write.
#[test]
fn an_address_that_leads_nowhere_is_refused() {
    let form = "An address in the source starts with https://, http://, mailto: or tel:, with / for a file of static/, or with # for a place in the page.";
    for (text, says) in [
        ("/princing", "\"/princing\" is no page and no file of this program. Put the file at static/princing, or write a value of the type Page for a page.".to_owned()),
        ("/a b.svg", "\"/a b.svg\" is no page and no file of this program. \"/images/a b.svg\" has the same name at the end. Put the file at static/a b.svg, or write a value of the type Page for a page.".into()),
        ("site.css", "\"site.css\" is no address. Write \"/site.css\" for the file.".into()),
        ("ada@example.org", "\"ada@example.org\" is no address. Write \"mailto:ada@example.org\".".into()),
        ("example.org/a", "\"example.org/a\" is no address. Write \"https://example.org/a\".".into()),
        ("#", "Write the id of an element after #, as \"#prices\".".into()),
    ] {
        assert_eq!(wrong(&format!("html.a(\"{text}\", [])"), ""), format!("H008 · {says}"));
    }
    for text in ["", " ", "javascript:alert(1)", "htps://example.org", "https:/example.org", "https://example", "https://exa mple.org", "https://example..org", "https://a.example:99999", "mailto:ada.example.org", "mailto:@example.org", "tel:call", "//example.org", "data:text/html,x"] {
        assert_eq!(wrong(&format!("html.a(\"{text}\", [])"), ""), format!("H008 · \"{text}\" is no address. {form}"));
    }
    // The place is the one of the text, also behind a name or in the row of another module.
    let (ok, text) = asked(&["check"], site("html.a(rules, [])", "rules = \"rules.example.org\"\n").path());
    assert!(!ok && text.contains("Write \"https://rules.example.org\".\n  src/site.aivl:14:9"), "{text}");
    assert_eq!(wrong("html.a(best, [])", "best = \"/pricing\"\n"), "H008 · \"/pricing\" is the address of a page. Write the page itself in its place, Pricing.");
    let data = wrong("link(\"a\")", "link text = html.a(text <> f\"$text\", [])\nmore all = case all\n  [] -> []\n  [one, ..rest] -> [link(one), ..more(rest)]\n");
    assert_eq!(data, "H008 · This address comes from data in more, so nobody knows yet whether it is one. Give it to html.url, whose Result says so, and match it with case, Ok(address) and Error(_). For the name of a file that people bring, write html.path([\"uploads\", name]).");
    for (part, says) in [
        ("html.a(Post, [])", "T001 · Post needs its values here. Write them after it, as Post(...)."),
        ("html.a(to(Due), [])", "T001 · Expected Page and found String. If both are addresses, write the link in each row: a page or a text becomes an address only as an argument."),
        ("html.div(items(menu))", "T001 · Expected a list of addresses and found a List(Page). Write the type of the parameter that takes it, as in items all List(Page)."),
    ] {
        let more = "to sort = case sort\n  Due -> Pricing\n  HighestPrice -> \"https://example.org\"\nmenu = [Home]\nitems all = case all\n  [] -> []\n  [one, ..rest] -> [html.a(one, []), ..items(rest)]\n";
        let more = if part.contains("to(") { more } else { &more[more.find("menu").unwrap()..] };
        assert_eq!(wrong(part, more), says);
    }
    let more = "menu = [Home, Pricing]\nitems all List(Page) = case all\n  [] -> []\n  [one, ..rest] -> [html.a(one, []), ..items(rest)]\n";
    assert_eq!(home("html.div(items(menu))", more), "<div><a href=\"/\"></a><a href=\"/pricing/\"></a></div>");
}

/// A stylesheet belongs to the source of the program, with the files that it names.
#[test]
fn every_file_that_a_stylesheet_names_is_there() {
    let dir = site("", "");
    fs::write(dir.path().join("static/site.css"), "a { color: red }\nb { background: url(\"images/c.svg\") }").unwrap();
    assert_eq!(
        refused(&["check"], dir.path()),
        "H008 · \"static/site.css\" · line 2 · No file is at \"images/c.svg\". Put one in static/, or correct the address."
    );
    // No other site, also with an address that the contract lists for images, and no data:.
    projects::fill(dir.path(), "pages/sitemap", &["img=https://a.example"]);
    for (sheet, line, address) in [
        ("b { background: url(https://a.example/b.svg) }", 1, "https://a.example/b.svg"),
        ("input[value^=\"B\"] {\r\n  background: image-set('//a.example/b.svg' 1x);\r\n}", 2, "//a.example/b.svg"),
        ("/* a */\n@IMPORT 'https://a.example/b.css';", 2, "https://a.example/b.css"),
        ("@font-face {\n  src: u\\72l(\"https\\3a //a.example/b.woff2\") }", 2, "https://a.example/b.woff2"),
        ("b { background: url(data:image/svg+xml,b) }", 1, "data:image/svg+xml,b"),
    ] {
        fs::write(dir.path().join("static/site.css"), sheet).unwrap();
        assert_eq!(
            refused(&["check"], dir.path()),
            format!("H008 · \"static/site.css\" · line {line} · \"{address}\" is no file of static/. A stylesheet can name nothing else: a page loads no data:, and a rule could tell another site what a field holds. Put the file in static/ and write its address, as \"/image.svg\".")
        );
    }
    fs::write(dir.path().join("static/site.css"), "b { background: var(--a, image-set(var(--b) 1x)) }").unwrap();
    assert_eq!(
        refused(&["check"], dir.path()),
        "H008 · \"static/site.css\" · line 1 · The Kit cannot tell whether \"var\" gives an address here. Write each address itself, as url(\"/image.svg\") or image-set(\"/image.avif\" 1x)."
    );
    let own = "@namespace url(http://www.w3.org/1999/xhtml);\nb { background: url(/image.svg), image-set('image.svg' 1x), URL('images/a b.svg#c') }";
    fs::write(dir.path().join("static/site.css"), own).unwrap();
    fs::write(dir.path().join("static/image.svg"), "<svg/>").unwrap();
    accepted(&["check"], dir.path());
    // The end of its name is no way around it, because a host serves this one as a stylesheet too.
    fs::write(dir.path().join("static/OTHER.CSS"), "b { background: url(//a.example/b.svg) }").unwrap();
    assert!(refused(&["check"], dir.path()).starts_with("H008 · \"static/OTHER.CSS\" · line 1 · \"//a.example/b.svg\" is no file of static/."));
}

/// The policy of the host lets a page show no image of another site, and nobody would see why.
/// Whoever follows the message has a page that shows it.
#[test]
fn an_image_of_another_site_is_in_the_contract() {
    let dir = site("photo(boat)", "photo from Url = html.img(from, Decoration, [])\nboat = \"https://Pictures.example:443/boat.png?a#b\"\n");
    let root = dir.path();
    let says = |address: &str| format!("H008 · \"{address}\" is an image of another site, and a page shows only those of the sites that its contract lists. Put the file in static/ and write its address there");
    let (ok, text) = asked(&["check"], root);
    let line = format!("{}, or list that site: aivk form pages/sitemap img+=https://pictures.example", says("https://Pictures.example:443/boat.png?a#b"));
    assert!(!ok && text.starts_with(&format!("{line}\n  src/site.aivl:15:8")), "{text}");
    projects::command(root, line.split_once("list that site: ").unwrap().1);
    accepted(&["check"], root);
    // Another port is another site, and so is the name above it.
    for (address, more) in [
        ("https://pictures.example:8443/boat.png", ", or list that site: aivk form pages/sitemap img+=https://pictures.example:8443"),
        ("https://example.org/boat.png", ", or list that site: aivk form pages/sitemap img+=https://example.org"),
        ("http://pictures.example/boat.png", ", or write https:// if that site has it there too."),
        ("https://192.0.2.7/boat.png", ". The contract can only list a site by its name in ASCII letters."),
    ] {
        let dir = site(&format!("html.img(\"{address}\", Decoration, [])"), "");
        projects::fill(dir.path(), "pages/sitemap", &["img=https://pictures.example"]);
        assert_eq!(refused(&["check"], dir.path()), says(address) + more);
    }
    // The icon too. A browser loads neither a link nor the image of a preview.
    let head = |parts: &str| {
        let dir = site("html.a(\"https://a.example\", \"A\")", "");
        projects::edit(dir.path(), "src/site.aivl", "head: html.stylesheet(\"/site.css\")", &format!("head: [html.stylesheet(\"/site.css\"), {parts}]"));
        asked(&["check"], dir.path())
    };
    let (ok, text) = head("html.icon(\"https://a.example/a.svg\")");
    assert!(!ok && text.starts_with(&says("https://a.example/a.svg")), "{text}");
    assert!(head("html.preview(\"https://a.example/a.png\", Decoration)").0);
}

/// A host of files sends no policy, so the build looks at each page that it writes. The judge of a
/// check has seen the address from data before.
#[test]
fn a_page_that_becomes_a_file_has_no_image_of_an_unlisted_site() {
    let more = "photo name = case html.url(\"https://a.example/?of=1&name=\" <> name)\n  Ok(to) -> html.img(to, Decoration, [])\n  Error(_) -> html.br\nicon name = case html.url(\"https://b.example/\" <> name)\n  Ok(to) -> html.icon(to)\n  Error(_) -> html.description(name)\n";
    let dir = site("photo(\"boat\")", more);
    let root = dir.path();
    projects::edit(root, "src/site.aivl", "head: html.stylesheet(\"/site.css\")", "head: [html.stylesheet(\"/site.css\"), icon(title)]");
    assert!(refused(&["check"], root).starts_with("H008 · \"https://"));
    for (page, address, site) in [("/", "https://a.example/?of=1&name=boat", "https://a.example"), ("/", "https://b.example/Home", "https://b.example")] {
        let says = format!("H008 · On the page \"{page}\", \"{address}\" is an image of another site, and a page shows only those of the sites that its contract lists. Put the file in static/ and write its address there, or list that site: ");
        let repair = format!("aivk form pages/sitemap img+={site}");
        assert_eq!(refused(&["build"], root), says + &repair);
        assert!(!root.join("build/site").exists());
        projects::command(root, &repair);
    }
    accepted(&["build"], root);
}

/// A class without a rule changes nothing on the page, and nobody notices.
#[test]
fn every_class_stands_in_a_stylesheet() {
    let two = "tone sort = case sort\n  Due -> \"lead\"\n  HighestPrice -> \"wide\"\nbox class = html.p(html.class(\"lead \" <> class))\n";
    let own = "html.p(html.class(tone(Due))), html.p(html.class(tone(HighestPrice))), box(tone(Due)), box(\"wide\")";
    assert_eq!(home(own, two), "<p class=\"lead\"></p><p class=\"wide\"></p><p class=\"lead lead\"></p><p class=\"lead wide\"></p>");
    let none = "because static/site.css has no rule for it. Write one, or take the class out.";
    let (ok, text) = asked(&["check"], site("box(\"wide led\")", "box class = html.p(html.class(\"lead \" <> class))\n").path());
    assert!(!ok && text.starts_with(&format!("H009 · The class \"led\" does nothing, {none}\n  src/site.aivl:2:")), "{text}");
    let data = wrong("box([\"a\"])", "box all = case all\n  [] -> html.br\n  [one, ..] -> html.p(html.class(\"tone-\" <> one))\n");
    assert_eq!(data, "H009 · This class comes from data in box, so nobody can tell whether a stylesheet has it. Choose it with case and write a text in each row, as in case language, \"sql\" -> \"language-sql\" and _ -> \"language\".");
    let dir = site("html.p(html.class(\"lead\"))", "");
    fs::write(dir.path().join("static/site.css"), "").unwrap();
    assert!(refused(&["check"], dir.path()).contains(none));
    // Only a stylesheet that a page loads counts, and what that one imports.
    fs::write(dir.path().join("static/images/other.css"), ".lead { color: red }").unwrap();
    let says = "because no page loads static/images/other.css, which has a rule for it. Put html.stylesheet(\"/images/other.css\") into head of Html, or take the class out.";
    assert!(refused(&["check"], dir.path()).contains(says));
    for import in ["@import \"images/other.css\";", "@import url(/images/third.css) layer(a);"] {
        fs::write(dir.path().join("static/images/third.css"), "@import 'other.css' print;").unwrap();
        fs::write(dir.path().join("static/site.css"), import).unwrap();
        accepted(&["check"], dir.path());
    }
    fs::remove_dir_all(dir.path().join("static")).unwrap();
    projects::edit(dir.path(), "src/site.aivl", "html.stylesheet(\"/site.css\")", "[]");
    assert!(refused(&["check"], dir.path()).contains("because there is no stylesheet in static/. Write one, as static/site.css with a rule for the class, or take the class out."));
}

#[test]
fn a_class_needs_more_than_an_empty_rule() {
    let dir = site("html.p(html.class(\"lead\"))", "");
    let root = dir.path();
    let file = root.join("static/site.css");
    let empty = "H009 · The class \"lead\" does nothing, because its rules in static/site.css are empty. Add a declaration, or take the class out.";
    for css in [".lead {}", ".lead { \t\r\n }", ".lead { /* color: red } */ } .lead:hover { /**/ }"] {
        fs::write(&file, css).unwrap();
        let (ok, text) = asked(&["check"], root);
        assert!(!ok && text.starts_with(&format!("{empty}\n  src/site.aivl:3:9\n")), "{css}\n{text}");
    }
    fs::write(&file, "/* .lead { color: red } */ .other { content: '.lead' }").unwrap();
    assert!(refused(&["check"], root).contains("static/site.css has no rule for it"));
    fs::write(&file, "@import 'images/other.css';").unwrap();
    let imported = root.join("static/images/other.css");
    fs::write(&imported, ".lead { }").unwrap();
    assert_eq!(refused(&["check"], root), empty.replace("site.css", "images/other.css"));
    fs::write(&imported, ".lead {} .lead a { color: inherit }").unwrap();
    accepted(&["check"], root);
}

/// The class of one library on a page that loads the other one. The source shows only that some page
/// loads it, and the judge of a check sees which.
#[test]
fn a_page_has_the_rules_for_its_own_classes() {
    let more = "plain = Html(lang: \"en\", title: \"Plain\", head: html.stylesheet(\"/plain.css\"), before: [], main: [html.h1(\"Plain\"), html.p([html.class(\"wide\"), html.data(\"part\", 3), html.text(\"a\")])], after: [])\n";
    let dir = site("html.p([html.class(\"lead\"), html.data(\"part\", 3), html.text(\"a\")])", more);
    let write = |name: &str, text: &str| fs::write(dir.path().join("static").join(name), text).unwrap();
    write("plain.css", ".wide { width: calc(attr(data-part type(<number>), 0) * 1%) }");
    let says = |page: &str| refused(&["judge", "--page", page], dir.path());
    let home = says("/");
    assert_eq!(refused(&["check"], dir.path()).lines().next(), home.lines().next());
    assert!(home.starts_with("H009 · The value \"part\" does nothing, because this page does not load static/plain.css, which has a rule that reads it. Put html.stylesheet(\"/plain.css\") into head of Html, or take the value out."), "{home}");
    assert_eq!(home.matches("H009").count(), 1, "{home}");
    write("site.css", ".lead, .wide { color: red } [data-part='3'] { color: blue }");
    accepted(&["judge", "--page", "site.plain"], dir.path());
    write("plain.css", "[data-part] { color: red }");
    let plain = says("site.plain");
    assert!(plain.starts_with("H009 · The class \"wide\" does nothing, because this page does not load static/site.css, which has a rule for it."), "{plain}");
    // The useful rule is still on the other page.
    write("plain.css", ".wide { /* width: 100% */ } [data-part] { color: red }");
    assert_eq!(says("site.plain"), plain);
}

/// A browser draws a path up to the first character that it does not know, and nobody sees why
/// the rest is missing.
#[test]
fn every_path_can_be_drawn() {
    let drawing = |path: &str| format!("html.p(html.svg(9, 9, Decoration, {path}))");
    let says = |path: &str| {
        let (ok, text) = asked(&["check"], site(&drawing(&format!("html.shape({path})")), "").path());
        assert!(!ok, "{path}");
        text
    };
    let text = says("\"M1 1 L2 2 k3 3\"");
    assert!(text.starts_with("H009 · \"k\" is no character of a path, so a browser draws nothing from there on. A path has the letters M L H V C S Q T A Z in both cases, numbers, commas and spaces, as in html.shape(\"M3 9h12\")."), "{text}");
    // The caret stands under that character.
    let caret = text.lines().rev().find(|line| line.trim_end().ends_with('^')).unwrap();
    let line = text.lines().find(|line| line.contains("k3 3")).unwrap();
    assert_eq!(line.chars().nth(caret.chars().count() - 1), Some('k'), "{text}");
    assert!(says("\"hello\"").starts_with("H009 · \"o\" is no character of a path"));
    for none in ["\"\"", "\"  \"", "\"L2 2\"", "\"1 1\""] {
        assert!(says(none).starts_with("H009 · This path draws nothing, because a path begins with M"), "{none}");
    }
    // Through a name and a case, as a class is.
    let more = "arrow open Bool = case open\n  True -> \"M1 1h2\"\n  False -> \"M1 1w2\"\n";
    let (ok, text) = asked(&["check"], site(&drawing("html.shape(arrow(True))"), more).path());
    assert!(!ok && text.starts_with("H009 · \"w\" is no character of a path") && text.contains("False -> \"M1 1w2\""), "{text}");
    accepted(&["check"], site(&drawing("html.shape(\" m-1.5,2e1Z\")"), "").path());
}

/// The name of a value is a part of an attribute, so it stands in the source and is plain.
#[test]
fn every_value_is_read_by_a_stylesheet() {
    let value = |name: &str| wrong(&format!("html.p(html.data({name}, \"1\"))"), "");
    assert_eq!(value("\"part\""), "H009 · The value \"part\" does nothing, because static/site.css has no rule that reads it. Write one with attr(data-part) or [data-part] in a rule, or take the value out.");
    for bad in ["\"Part\"", "\"a b\"", "\"\"", "\"x=\\\"\""] {
        assert!(value(bad).ends_with("is no name for a value. A name has lowercase letters, digits and -, as in html.data(\"part\", share)."), "{bad}");
    }
    for own in ["\"aiv\"", "\"aiv-x\""] {
        assert!(value(own).starts_with("H009 · The names that begin with aiv belong to the Kit. Give \"aiv"), "{own}");
    }
    // The marks of the Kit are classes, so an author has none that looks like one, in a field either.
    for part in ["html.p(html.class(\"lead aiv-part:site:1\"))", "html.form(Home, asking)"] {
        let says = wrong(part, "asking = [html.submit([html.class(\"aiv-wide\"), html.text(\"Go\")])]\n");
        assert!(says.starts_with("H009 · The names that begin with aiv belong to the Kit. Give \"aiv-"), "{says}");
    }
    let data = wrong("box([\"a\"])", "box all = case all\n  [] -> html.br\n  [one, ..] -> html.p(html.data(one, \"1\"))\n");
    assert!(data.starts_with("H009 · The name of this value comes from data in box, so nobody can tell whether a stylesheet reads it."), "{data}");
}

/// The contract and the type say the same pages and fields.
#[test]
fn the_contract_fits_the_type() {
    let command = "aivk form pages/sitemap";
    for (given, says) in [
        ("Tasks.state=sort Later, page 1, tags none, team none", "Tasks.state · sort cannot start as Later. Write Due or HighestPrice.".to_owned()),
        ("Tasks.state=sort Due, tags none, team none", "Tasks · Nothing says page. If another value is another page, put {page} in Tasks.path. If it is the same page in another state, add it to Tasks.state with its value at the start, which is a whole number.".into()),
        ("Tasks.path=/tasks/{page}", "Tasks · page is in the path and in the state. Take it out of one of them.".into()),
        ("Tasks.state=sort Due, page 1, tags none, team none, who 1", "Tasks.state · Tasks has no field who. It has sort, page, tags, team.".into()),
        ("Post.path=/blog/{name}", "Post.path · Post has no field name. It has slug.".into()),
        ("Pricing.path=/", "Home and Pricing have the same address, /. Give one of them another word.".into()),
        ("Contact.path=/contact", format!("Contact is no page of src/sitemap.aivl. Take it out with {command}.Contact --remove.")),
        ("write=site.nothing", "write · site exports no nothing.".into()),
        ("missing=site.nothing", "missing · site exports no nothing.".into()),
    ] {
        let dir = site("", "");
        projects::fill(dir.path(), "pages/sitemap", &[given]);
        assert_eq!(refused(&["check"], dir.path()), format!("H006 · contracts/pages/sitemap.aivf · {says}"), "{given}");
    }
    let dir = site("", "");
    projects::fill(dir.path(), "pages/sitemap", &["view=site.written"]);
    assert_eq!(refused(&["check"], dir.path()), "H006 · site.written is the view of the pages, so it takes a Page and gives an Html, or a Result(Html, Nil) if a page with some values does not exist.");
    // A new page has no address until the contract has one, and the Kit proposes it.
    let types = |from: &str, to: &str| {
        let dir = site("", "");
        projects::edit(dir.path(), "src/sitemap.aivl", from, to);
        projects::edit(dir.path(), "src/site.aivl", "  Pricing ->", "  HowItWorks(..) -> frame(\"\", [])\n  Pricing ->");
        dir
    };
    let dir = types("| NewPost", "| NewPost | HowItWorks(step Int, for String)");
    assert_eq!(
        refused(&["check"], dir.path()),
        format!("H006 · contracts/pages/sitemap.aivf · HowItWorks has no address yet. Give one, as {command} 'HowItWorks.path=/how-it-works/{{step}}/{{for}}/'.")
    );
    // Another name in the type must not change an address that somebody has.
    let dir = site("", "");
    for (file, from) in [("src/sitemap.aivl", "Post(slug"), ("src/site.aivl", "  Post("), ("src/site.aivl", "[Post(")] {
        projects::edit(dir.path(), file, from, &from.replace("Post", "Article"));
    }
    let (_, text) = asked(&["check"], dir.path());
    assert!(text.contains(&format!("keep the address: {command} 'Article.path=/blog/{{slug}}/'.")), "{text}");
    projects::command(dir.path(), &format!("{command} 'Article.path=/blog/{{slug}}'; {command}.Post --remove"));
    accepted(&["build"], dir.path());
    assert!(dir.path().join("build/site/blog/first/index.html").is_file());
}

/// An address carries what a text can say, and no value that only its module can build.
#[test]
fn a_field_that_an_address_cannot_carry_is_refused() {
    let carried = "It can be a String, an Int, a Bool, a Day of aiv/day, a type whose constructors have no fields, or a type around one String, Int or Bool in a module without equations. In the state of a page it can also be a Result(T, Nil) or a List(T) with one of these.";
    for ty in ["Float", "Box", "#(Int, Int)", "List(List(Int))", "Result(Int, String)"] {
        let dir = site("", "");
        projects::edit(dir.path(), "src/sitemap.aivl", "slug String", &format!("slug {ty}"));
        projects::edit(dir.path(), "src/sitemap.aivl", "Sort =", "Box = Box(width Int, height Int)\nSort =");
        projects::edit(dir.path(), "src/site.aivl", "frame(slug, ", "frame(\"\", ");
        projects::edit(dir.path(), "src/site.aivl", "  Post(slug)", "  Post(_)");
        projects::edit(dir.path(), "src/site.aivl", "[Post(\"first\")]", "[Home]");
        assert_eq!(refused(&["check"], dir.path()), format!("H007 · An address cannot carry the field slug of Post: no text says a {ty}. {carried}"));
    }
    // Two fields in a path, where one text says one value.
    let dir = site("", "");
    projects::fill(dir.path(), "pages/sitemap", &["Tasks.path=/tasks/{tags}", "Tasks.state=sort Due, page 1, team none"]);
    assert!(refused(&["check"], dir.path()).ends_with("Tasks.path · tags can have no text or several, and a part of a path is one text. Put it in the state, as aivk form pages/sitemap 'Tasks.state+=tags none'."));
}

/// A page that reads something needs a server and the others do not, also when one function
/// gives a part of all of them.
#[test]
fn the_effects_belong_to_a_page() {
    let dir = site("", "");
    let root = dir.path();
    let view = r#"view!Clock,Trace page = case page
  Post(slug) -> frame(slug, [])
  _ -> frame(heading(page), body(page))
heading other = case other
  Home -> "Home"
  same -> title(same)
title!Clock page = case page
  Pricing -> now()
  NewPost | Tasks(..) -> "Same"
  _ -> "Other"
now!Clock =
  time = clock.now()
  f"At $time:d"
body!Trace page = case page
  Member(..) -> [html.text(trace("read"))]
  _ -> []
written = [Post("first")]
lost!Clock = now() |> frame([])
frame title body = Html(lang: "en", title: title, head: [], before: [], main: body, after: [])
"#;
    fs::write(root.join("src/site.aivl"), view).unwrap();
    projects::fill(root, "modules/site", &["imports+=aiv/clock,aiv/observe", "grants=Clock,Trace"]);
    let text = accepted(&["inspect"], root);
    let (_, pages) = text.split_once("pages/sitemap · the effects of each page\n").unwrap();
    assert_eq!(
        pages,
        "  Home / ! {}\n  Pricing /pricing/ ! {Clock}\n  Post /blog/{slug}/ ! {}\n  NewPost /blog/new/ ! {}\n  Tasks /tasks/?sort={sort}&page={page}&tags={tags}&team={team} ! {}\n  Member /teams/{team}/{role}/{name}/{active}/ ! {Trace}\n"
    );
    let report: serde_json::Value = serde_json::from_str(&accepted(&["inspect", "--json"], root)).unwrap();
    assert_eq!(report["pages"]["pages"][1], serde_json::json!({"page":"Pricing","address":"/pricing/","effects":["Clock"],"asks":[],"open_to":"everybody"}));
    let text = accepted(&["build"], root);
    let (_, text) = text.split_once("Built · ").unwrap();
    assert_eq!(
        text,
        "./build/site · 3 pages · 2 other files\nPricing · No file, because its view has the effect Clock.\nTasks · No file, because its address has a state, and a host of files does not read one.\nMember · No file, because its view has the effect Trace.\n404.html · No file, because site.lost has the effect Clock.\n"
    );
    projects::edit(root, "src/site.aivl", "[Post(\"first\")]", "[Post(\"first\"), Pricing]");
    assert_eq!(refused(&["build"], root), "H010 · site.written holds Pricing, and no file can hold that page: its view has the effect Clock. Take it out of site.written.");
}

/// A browser asks for a page twice and ahead of time. So what gives a page changes nothing, and
/// the message has the way to the call. An effect of another part of the program is no matter.
#[test]
fn a_view_only_looks() {
    let dir = site("", "");
    let root = dir.path();
    let view = |more: &str, lost: &str| {
        format!(
            r#"view!Clock,Print,Read,Write page = case page
  Post(slug) -> frame(noted(slug))
  _ -> frame("Page")
noted slug = {more}
keep slug =
  _ = store.put("last", slug)
  slug
written = [Post("first")]
lost{lost}
frame title = Html(lang: "en", title: title, head: [], before: [], main: [html.h1(title)], after: [])
"#
        )
    };
    projects::fill(root, "modules/site", &["imports+=aiv/clock,aiv/console,aiv/store", "grants=Clock,Print,Read,Write"]);
    let says = |more: &str, lost: &str| {
        fs::write(root.join("src/site.aivl"), view(more, lost)).unwrap();
        refused(&["check"], root)
    };
    let quiet = " = frame(\"Lost\")";
    assert_eq!(
        says("keep(slug)", quiet),
        "H011 · site.view has the effect Write for the page Post (site.view → site.noted → site.keep → aiv/store.put), and a browser can ask for a page at any time, also twice. A view only reads. Take it out."
    );
    assert_eq!(
        says("print(slug)", quiet),
        "H011 · site.view has the effect Print for the page Post (site.view → site.noted → aiv/console.print), and nobody reads what a page prints. Take it out, or use trace, which the operator switches on."
    );
    assert!(says("case store.get(slug)\n  Ok(text) -> text\n  Error(Nil) -> slug", quiet).contains(
        "(site.view → site.noted → aiv/store.get), and that store is in memory and empty at each request"
    ));
    assert!(says("slug", "!Write = \"Lost\" |> keep frame").starts_with(
        "H011 · site.lost has the effect Write (site.lost → site.keep → aiv/store.put), and a browser"
    ));
    // Nobody asks for a page through this function.
    let idle = view("slug", quiet).replace("view!Clock,Print,Read,Write page", "view page");
    fs::write(root.join("src/site.aivl"), idle).unwrap();
    accepted(&["check"], root);
}

/// The page for a view that fails has to be there when everything else is not.
#[test]
fn the_page_for_a_failure_needs_nothing() {
    let dir = site("", "sorry = frame(\"Later\", [])\nlate!Clock =\n  time = clock.now()\n  frame(f\"$time:d\", [])\n");
    let root = dir.path();
    projects::fill(root, "modules/site", &["exports+=late,sorry", "imports+=aiv/clock", "grants=Clock"]);
    projects::fill(root, "pages/sitemap", &["failed=site.sorry"]);
    accepted(&["check"], root);
    // The judge has it, because no page of the site gives it.
    assert!(accepted(&["judge", "--page", "site.sorry", "--tree"], root).starts_with("page Later\n"));
    projects::fill(root, "pages/sitemap", &["failed=site.late"]);
    assert_eq!(refused(&["check"], root), "H006 · site.late is what a person sees when a view fails, so it needs nothing else, and it has the effect Clock. Write it without one.");
    projects::fill(root, "pages/sitemap", &["failed=site.written"]);
    assert_eq!(refused(&["check"], root), "H006 · site.written is what a person sees when a view fails, so it takes nothing and gives an Html.");
}

/// What a host needs for itself, and what it would let no browser load.
#[test]
fn some_addresses_belong_to_the_host() {
    let dir = site("", "");
    let root = dir.path();
    projects::fill(root, "pages/sitemap", &["Pricing.path=/aiv/prices"]);
    assert_eq!(refused(&["check"], root), "H006 · contracts/pages/sitemap.aivf · Pricing.path · /aiv/ is for the host, which serves its script there. Begin with another word.");
    projects::fill(root, "pages/sitemap", &["Pricing.path=/prices/aiv"]);
    accepted(&["check"], root);
    fs::create_dir(root.join("static/aiv")).unwrap();
    fs::write(root.join("static/aiv/a.txt"), "").unwrap();
    assert_eq!(refused(&["check"], root), "H008 · \"static/aiv/a.txt\" · The addresses that begin with /aiv/ are for the host. Put the file in another folder.");
    fs::remove_dir_all(root.join("static/aiv")).unwrap();
    let says = "is a stylesheet of another site, and a page loads only its own. Put the file in static/ and write its address, as \"/site.css\".";
    projects::edit(root, "src/site.aivl", "html.stylesheet(\"/site.css\")", "html.stylesheet(\"https://cdn.example.org/a.css\")");
    assert_eq!(refused(&["check"], root), format!("H008 · \"https://cdn.example.org/a.css\" {says}"));
    // Through a name and a parameter too.
    projects::edit(root, "src/site.aivl", "html.stylesheet(\"https://cdn.example.org/a.css\")", "sheet(look)");
    projects::edit(root, "src/site.aivl", "written =", "sheet file = html.stylesheet(file)\nlook = \"https://cdn.example.org/b.css\"\nwritten =");
    assert_eq!(refused(&["check"], root), format!("H008 · \"https://cdn.example.org/b.css\" {says}"));
}

/// What any host of files serves: a folder for each page, and every file under its name.
#[test]
fn the_pages_become_files() {
    let body = "html.a(Tasks(sort: Due, page: 1, tags: [], team: Error(Nil)), []), html.a(Post(\"first\"), [])";
    let dir = site(body, "");
    let root = dir.path();
    projects::edit(root, "src/site.aivl", "[Post(\"first\")]", "[Post(\"first\"), Post(\"a+b\"), Post(\"new\"), Post(\"é & 日本\")]");
    fs::write(root.join("static/robots.txt"), "User-agent: *\n").unwrap();
    accepted(&["build"], root);
    let all = [
        "404.html", "blog/a+b/index.html", "blog/first/index.html", "blog/new/index.html", "blog/~new/index.html", "blog/é & 日本/index.html",
        "images/a b.svg", "index.html", "pricing/index.html", "robots.txt", "site.css",
    ];
    assert_eq!(files(&root.join("build/site")), all);
    // Again, and without what is gone. A file of somebody else stays where it is.
    projects::edit(root, "src/site.aivl", ", Post(\"a+b\")", "");
    accepted(&["build"], root);
    assert_eq!(files(&root.join("build/site")).len(), all.len() - 1);
    fs::write(root.join("build/site/notes.txt"), "mine").unwrap();
    assert!(refused(&["build"], root).starts_with("B003 · build/site holds something that aivk build did not write."));
    fs::remove_file(root.join("build/site/notes.txt")).unwrap();
    // What no file can be, and a link that only the finished pages show.
    let long = format!("Post(\"{}\")", "x".repeat(300));
    for (value, says) in [
        ("Post(\"../../x\")", "The page \"/blog/..%2F..%2Fx/\" can have no file, because one of its values has a / in it, and a host of files would look in another folder. Give the field another value, or serve the site instead of its files."),
        ("Post(\"a/b\")", "The page \"/blog/a%2Fb/\" can have no file, because one of its values has a / in it"),
        (long.as_str(), "can have no file, because its address is no name that a folder can have."),
        ("Pricing, Post(\"/\")", "can have no file"),
    ] {
        let dir = site(body, "");
        projects::edit(dir.path(), "src/site.aivl", "[Post(\"first\")]", &format!("[Post(\"first\"), {value}]"));
        let text = refused(&["build"], dir.path());
        assert!(text.starts_with("H010 · ") && text.contains(says), "{text}");
        assert!(!dir.path().join("build/site").exists());
    }
    let dir = site("html.a(Post(\"second\"), []), show(html.url(\"/images/a%20b.svg\")), show(html.url(\"/nothing?a&b\"))", "show link = case link\n  Ok(to) -> html.a(to, [])\n  Error(_) -> html.br\n");
    assert_eq!(refused(&["build"], dir.path()), "H010 · The page \"/\" has a link to \"/blog/second/\", which leads nowhere. If it is a page, add its value to site.written. If it is a file, put it in static/.");
    projects::edit(dir.path(), "src/site.aivl", "[Post(\"first\")]", "[Post(\"first\"), Post(\"second\")]");
    assert!(refused(&["build"], dir.path()).contains("has a link to \"/nothing?a&b\", which leads nowhere."));
    let dir = site("", "");
    fs::create_dir(dir.path().join("static/pricing")).unwrap();
    fs::write(dir.path().join("static/pricing/index.html"), "x").unwrap();
    assert!(refused(&["build"], dir.path()).starts_with("H010 · Two things have the address \"/pricing/\""));
}

/// A page with values that nobody has is an Error, and a file for it is refused.
#[test]
fn a_view_can_say_that_a_page_does_not_exist() {
    let dir = site("", "");
    let root = dir.path();
    let view = "view page = case page\n  Post(\"first\") -> Ok(frame(\"First\"))\n  Post(_) -> Error(Nil)\n  _ -> Ok(frame(\"Page\"))\nwritten = [Post(\"first\")]\nframe title = Html(lang: \"en\", title: title, head: [], before: [], main: [], after: [])\nlost = frame(\"Lost\")\n";
    fs::write(root.join("src/site.aivl"), view).unwrap();
    accepted(&["build"], root);
    projects::edit(root, "src/site.aivl", "[Post(\"first\")]", "[Post(\"first\"), Post(\"second\")]");
    assert_eq!(refused(&["build"], root), "H010 · site.written holds the page \"/blog/second/\", and site.view gives an Error for it. Take the page out of site.written, or give it a view.");
}

/// Two entries with one name have one address, and only one of them would have a page.
#[test]
fn the_same_page_twice_is_refused() {
    let dir = site("", "");
    let root = dir.path();
    let says = |first: &str, one: usize, two: usize| {
        format!("H010 · site.written has the page {first} twice, as number {one} and as number {two}. A page has one address, so one of the two would be nowhere. If they come from two things with the same name, give one of them another.")
    };
    projects::edit(root, "src/site.aivl", "[Post(\"first\")]", "[Post(\"first\"), NewPost, NewPost, Post(\"first\")]");
    let text = refused(&["check"], root);
    assert_eq!(text, says("Post(\"first\")", 1, 4));
    // Values that a function computes are there only when it runs.
    projects::edit(root, "src/site.aivl", "[Post(\"first\"), NewPost, NewPost, Post(\"first\")]", "map([\"a\", \"b\", \"a\"], named)\nnamed name = Post(name)");
    accepted(&["check"], root);
    assert_eq!(refused(&["build"], root), says("\"/blog/a/\"", 1, 3));
    assert!(!root.join("build/site").exists());
}

/// A client in JavaScript and Linux ARM64 have no pages yet, and say so.
#[test]
fn another_target_refuses_the_pages() {
    let dir = site("", "");
    let text = refused(&["prepare", ".", "--target", "javascript", "--plan"], dir.path());
    assert!(text.contains("J001") && text.contains("The pages of contracts/pages/"), "{text}");
    assert_eq!(
        refused(&["run"], dir.path()),
        "A009 · This program has pages and no main, so there is nothing to run. aivk dev serves the pages, and aivk build writes them as files."
    );
}

#[test]
fn a_toggle_belongs_to_a_page_and_names_the_part_it_controls() {
    let panel = r#"html.div([html.id("list"), html.text("Boats")])"#;
    for (control, code) in [
        (r#"html.toggle("short", "missing", "Titles")"#, "Y028"),
        (r#"html.toggle("short", "short", "Titles")"#, "Y028"),
        (r#"html.toggle("two ids", "list", "Titles")"#, "Y028"),
        (r#"html.toggle("short", "list", "")"#, "Y011"),
        (r#"html.toggle("short", "list", html.progress("Taken", 1, 5))"#, "Y028"),
        (r#"html.toggle("short", "list", "One"), html.toggle("other", "list", "Two")"#, "Y028"),
        (r#"html.a(Home, html.toggle("short", "list", "Titles"))"#, "T001"),
    ] {
        let dir = site(&format!("{control}, {panel}"), "");
        let message = refused(&["check", "--no-browser"], dir.path());
        assert!(message.starts_with(code), "{control}: {message}");
    }
    // A field with a generated ID can precede either end of aria-controls.
    for id in ["titles", "results"] {
        let dir = projects::example("pages");
        let file = "src/search.aivl";
        projects::edit(dir.path(), file, "[ui.input(words,", r#"[html.id("find"), ui.input(words,"#);
        let source = fs::read_to_string(dir.path().join(file)).unwrap();
        let changed = source.replace(&format!(r#""{id}""#), r#""find-words""#);
        assert_ne!(source, changed);
        projects::write(dir.path(), file, changed);
        // A duplicate control ID can also change the words of the checkbox case.
        let (ok, message) = asked(&["check", "--no-browser"], dir.path());
        assert!(!ok && message.lines().any(|line| line.starts_with("Y028 ")), "{id}: {message}");
    }
    let dir = projects::example("pages");
    projects::edit(dir.path(), "src/search.aivl", "ui.input(words, \"Words\", settings)",
        "html.input(words, \"Words\", settings), html.hint_for(words, titles)");
    let message = refused(&["check", "--no-browser"], dir.path());
    assert!(message.starts_with("T001"), "{message}");
}

/// The example of the repository: three pages, and every link between them.
#[test]
fn a_site_of_three_pages() {
    let dir = projects::example("pages");
    let root = dir.path();
    accepted(&["build"], root);
    let read = |name: &str| fs::read_to_string(root.join("build/main").join(name)).unwrap();
    let pages = ["index.html", "blog/how-we-count-berths/index.html", "wiki/lighthouses/index.html"].map(read);
    for page in &pages {
        assert!(page.starts_with("<!doctype html><html lang=\"en\"><head>"), "{page}");
        // Every element is closed in the order in which it was opened.
        let mut open = Vec::new();
        for tag in page.split('<').skip(2).map(|rest| rest.split(['>', ' ']).next().unwrap()) {
            match tag.strip_prefix('/') {
                Some(name) => assert_eq!(open.pop(), Some(name), "{page}"),
                None if ["meta", "link", "img", "br", "hr"].contains(&tag) => {}
                None => open.push(tag),
            }
        }
        assert!(open.is_empty(), "{open:?} {page}");
        for part in [
            r#"<a href="/" class="brand">Harbour</a>"#,
            r#"<li><a href="/#pricing">Pricing</a></li><li><a href="/blog/how-we-count-berths/">Blog</a></li><li><a href="/wiki/lighthouses/">Wiki</a></li>"#,
            r#"<a href="mailto:hello@harbour.example">Write to us</a>"#,
        ] {
            assert!(page.contains(part), "{part}\n{page}");
        }
    }
    for (page, part) in [
        (0, r#"<section role="group" aria-label="Plans" class="plans"><article class="plan"><h3>Day</h3>"#),
        (0, r#"<progress aria-label="Berths taken in all harbours" value="1204" max="1650"></progress>"#),
        (0, r#"<li>Vigo, 62 of 100 berths taken<span class="bar" data-part="62"></span></li>"#),
        (0, r#"<img src="/images/mira.svg?v="#),
        (1, r#"<a href="https://rules.example.org/berths?lang=en&amp;v=2#free">the rules</a>.</p>"#),
        (1, "<pre>\n<code class=\"language-sql\">\nselect *\n  from berths\n where depth &gt; 2 &amp;&amp; length &lt; 12;\n</code></pre>"),
        (1, r#"<img src="/images/chart%201.svg?v="#),
        (2, r##"<li><a href="#history">History</a></li>"##),
        (2, r#"<nav aria-label="Main"><ul>"#),
        (2, r#"<nav aria-label="Contents" class="contents">"#),
        (2, "<tr><th scope=\"row\">Kõpu</th><td>1531</td><td>26 nautical miles</td></tr></tbody></table>"),
    ] {
        assert!(pages[page].contains(part), "{part}\n{}", pages[page]);
    }
}

/// The forms for a list give their elements to a function. A page there is a link too, and
/// the texts of a list that stands in the source are known.
#[test]
fn a_form_for_a_list_links_its_elements() {
    let own = "html.div(map([Home, Pricing], link)), html.div(map(menu, numbered(#))), html.div(map([\"https://a.example\", \"/site.css\"], link)), html.div(map(tones, box)), fold([Home, Pricing], html.br, more)";
    let more = "menu = [Pricing]\ntones = [\"lead\", \"wide\"]\nlink to = html.a(to, [])\nnumbered to n = html.a(to, f\"$n:d\")\nbox class = html.em(html.class(class))\nmore done to = [done, html.a(to, [])] |> html.div\n";
    let text = home(own, more);
    let digest = text.split("?v=").nth(1).unwrap()[..12].to_owned();
    assert_eq!(
        text.replace(&digest, "V"),
        "<div><a href=\"/\"></a><a href=\"/pricing/\"></a></div><div><a href=\"/pricing/\">0</a></div><div><a href=\"https://a.example\"></a><a href=\"/site.css?v=V\"></a></div><div><em class=\"lead\"></em><em class=\"wide\"></em></div><div><div><br><a href=\"/\"></a></div><a href=\"/pricing/\"></a></div>"
    );
    let missing = wrong("html.div(map(tones, box))", "tones = [\"lead\", \"led\"]\nbox class = html.em(html.class(class))\n");
    assert!(missing.starts_with("H009 · The class \"led\" does nothing"), "{missing}");
}

/// Wherever a type says that an address stands there: a parameter with its type, a field and
/// the new value of a field.
#[test]
fn an_address_stands_wherever_the_type_asks_for_one() {
    let more = "Nav(to Url, label String)
item to Url label = html.a(to, label)
shown nav Nav = item(nav.to, nav.label)
moved nav Nav = shown(Nav(..nav, to: Pricing))
base = Nav(to: \"#x\", label: \"n\")
";
    let own = "item(Pricing, \"a\"), item(\"mailto:ada@example.org\", \"b\"), shown(Nav(to: Post(\"first\"), label: \"c\")), shown(base), moved(base)";
    assert_eq!(
        home(own, more),
        "<a href=\"/pricing/\">a</a><a href=\"mailto:ada@example.org\">b</a><a href=\"/blog/first/\">c</a><a href=\"#x\">n</a><a href=\"/pricing/\">n</a>"
    );
}

/// A name from data, as the one of an uploaded picture, stays one segment in its folder. What
/// the source writes as a whole has a shorter spelling that the Kit can check.
#[test]
fn a_path_is_for_names_from_data() {
    let dir = site("html.div(map(names, picture)), html.a(html.path([]), [])", "names = [\"a b.webp\", \"a/b?c#d\", \"..\", \".\", \"\", \"~x\", \"\\\\x\"]\npicture name = html.a(html.path([\"uploads\", name]), [])\n");
    let root = dir.path();
    // The host of the uploads is another one, so nothing here is a file of the site.
    let text = refused(&["build"], root);
    assert_eq!(text, "H010 · The page \"/\" has a link to \"/uploads/%5Cx\", which leads nowhere. If it is a page, add its value to site.written. If it is a file, put it in static/.");
    projects::edit(root, "src/site.aivl", "view page = case page\n", "main!Print = frame(\"\", html.div(map(names, picture))) |> html.render print\nview page = case page\n");
    projects::fill(root, "modules/site", &["exports+=main", "imports+=aiv/console", "grants=Print"]);
    let text = accepted(&["run"], root);
    let (_, links) = text.split_once("<div>").unwrap();
    let to = ["/uploads/a%20b.webp", "/uploads/a%2Fb%3Fc%23d", "/uploads/~..", "/uploads/~.", "/uploads/~", "/uploads/~x", "/uploads/%5Cx"];
    let to: String = to.iter().map(|to| format!("<a href=\"{to}\"></a>")).collect();
    assert!(links.starts_with(&to), "{links}");

    let dir = site("html.a(html.path([\"pricing\"]), []), html.a(html.path([\"site.css\"]), []), article(\"first\")", "article slug = html.a(html.path([\"blog\", slug]), [])\n");
    accepted(&["build"], dir.path());
    let source = fs::read_to_string(dir.path().join("src/site.aivl")).unwrap();
    assert!(source.contains("html.a(Pricing, []), html.a(\"/site.css\", [])") && source.contains("article slug = html.a(Post(slug), [])"), "{source}");
    assert_eq!(
        wrong("member(7)", "member n Int = html.a(html.path([\"teams\", f\"$n:d\", \"owner\", \"Ada\", \"true\"]), [])\n"),
        "H008 · This is the address of the page Member. Write the page itself, Member(...), and give each field its own value."
    );
}

/// Every page says its one address, because it also answers at other spellings. A person at
/// an address without a page sees another one, which has none.
#[test]
fn a_page_names_its_address_and_a_lost_person_gets_a_page() {
    let dir = site("", "");
    let root = dir.path();
    accepted(&["build"], root);
    let read = |name: &str| fs::read_to_string(root.join("build/site").join(name)).unwrap();
    for (name, address) in [("index.html", "/"), ("blog/first/index.html", "/blog/first/")] {
        assert!(read(name).contains(&format!("<link rel=\"canonical\" href=\"{address}\"></head>")), "{name}");
    }
    let lost = read("404.html");
    assert!(lost.contains("<title>Nothing here</title>") && !lost.contains("canonical"), "{lost}");
    projects::fill(root, "pages/sitemap", &["missing=none"]);
    assert!(accepted(&["build"], root).ends_with("Nobody says what a person sees at an address that leads to no page. Name it with aivk form pages/sitemap missing=MODULE.VALUE.\n"));
    fs::write(root.join("static/404.html"), "own").unwrap();
    assert!(!accepted(&["build"], root).contains("Nobody says"));
    projects::fill(root, "pages/sitemap", &["missing=site.written"]);
    assert_eq!(refused(&["check"], root), "H006 · site.written is what a person sees at an address that leads to no page, so it takes nothing and gives an Html.");
}

/// The view says which pages exist. The build asks it about every page that the source links
/// and writes out, also on a page that no file can hold.
#[test]
fn a_link_to_a_page_that_does_not_exist_is_refused() {
    let dir = site("", "");
    let root = dir.path();
    let view = "view!Clock page = case page
  Home -> stamp() |> frame(html.a(gone, [])) Ok
  Post(\"first\") -> \"First\" |> frame(html.br) Ok
  Post(_) -> Error(Nil)
  _ -> \"Page\" |> frame(html.br) Ok
gone = Post(\"second\")
stamp!Clock =
  time = clock.now()
  f\"$time:d\"
written = [Post(\"first\")]
lost = \"Lost\" |> frame(html.br)
frame title part = Html(lang: \"en\", title: title, head: [], before: [], main: [part], after: [])
";
    fs::write(root.join("src/site.aivl"), view).unwrap();
    projects::fill(root, "modules/site", &["imports+=aiv/clock", "grants=Clock"]);
    let (ok, text) = asked(&["build"], root);
    assert!(!ok && text.contains("H010 · This link leads to \"/blog/second/\", and site.view gives an Error for that page. Link another page, or give this one a view.\n  src/site.aivl:2:"), "{text}");
    projects::edit(root, "src/site.aivl", "Post(\"second\")", "Post(\"first\")");
    accepted(&["build"], root);
}

/// With several databases the host needs the key of a project to find its database. What a page
/// asks and what a person's own records ask is not made for that, so the Kit refuses both.
#[test]
fn a_service_with_several_databases_has_no_pages_and_no_records_of_ones_own() {
    let dir = projects::example("documents");
    let root = dir.path();
    let config = fs::read_to_string(root.join("aiv.toml")).unwrap();
    fs::write(root.join("aiv.toml"), config.replace("[postgres]", "[postgres]\nshards = ['east', 'west']")).unwrap();
    accepted(&["check"], root);
    asked(&["form", "web/projects", "owned=4"], root);
    assert!(refused(&["check"], root).contains("needs records that people share"));
    projects::command(root, "aivk form web/projects owned=none");
    fs::write(root.join("src/sitemap.aivl"), "Page = Home\n").unwrap();
    projects::command(root, "aivk form modules/sitemap exports=none");
    asked(&["form", "pages/sitemap", "view=project.main"], root);
    let said = refused(&["check"], root);
    assert!(said.contains("A service with several databases has no pages yet."), "{said}");
}

/// Only the workshop pages ask for the library. Their cases describe the same status in
/// words that the two badges show in different colors.
#[test]
fn the_style_library_keeps_the_words_of_a_page() {
    let dir = projects::example("styled");
    let root = dir.path();
    let report = accepted(&["judge"], root);
    assert!(report.contains("5 pages · 3 cases"), "{report}");
    accepted(&["build"], root);
    let read = |file: &str| fs::read_to_string(root.join("build/main").join(file)).unwrap();
    let home = read("index.html");
    for part in [
        r#"<link rel="stylesheet" href="/plain/look.css?v="#,
        r#"<header class="plain-panel plain-ink">"#,
        r#"<div class="plain-grid"><article class="plain-panel plain-paper">"#,
        r#"<div class="plain-row"><strong>10 am</strong> <span class="plain-badge plain-mint">4 places left</span>"#,
        r#"<span class="plain-badge plain-gold">Full</span>"#,
        r#"<a href="/posters/" class="plain-action plain-ink">About Posters</a>"#,
    ] {
        assert!(home.contains(part), "{part}\n{home}");
    }
    assert!(read("books/index.html").contains(r#"<section class="plain-panel plain-mint">"#));
    assert_eq!(read("plain/look.css"), fs::read_to_string(root.join("static/plain/look.css")).unwrap());
    let missing = read("404.html");
    assert!(!missing.contains("stylesheet") && !missing.contains("plain-"), "{missing}");
}

/// A selector for links inside a panel must not stand in for a missing tone.
#[test]
fn the_style_library_reports_each_missing_tone() {
    let dir = projects::example("styled");
    let root = dir.path();
    let file = root.join("static/plain/look.css");
    let sheet = fs::read_to_string(&file).unwrap();
    for tone in ["paper", "ink", "mint", "gold"] {
        let class = format!("plain-{tone}");
        let (before, rule) = sheet.split_once(&format!(".{class} {{")).unwrap();
        let (_, after) = rule.split_once('}').unwrap();
        fs::write(&file, format!("{before}{after}")).unwrap();
        let issue = refused(&["check"], root);
        assert!(issue.starts_with(&format!("H009 · The class \"{class}\"")), "{issue}");
    }
}

/// A different site copies only the library. It can keep its own sheet everywhere and
/// use a typed style on just one page.
#[test]
fn the_style_library_moves_to_another_site() {
    let dir = site(
        "",
        r#"home =
  link = Pricing, [look.style(Action(Mint)), html.text("Prices")] |> html.a
  Html(lang: "en", title: "Shop", head: [look.head, html.stylesheet("/site.css")], before: [], main: [html.h1("Shop"), link], after: [])
"#,
    );
    let root = dir.path();
    let library = Path::new("../../examples/styled");
    for folder in ["src/plain", "contracts/modules/plain", "static/plain"] {
        projects::copy(&library.join(folder), &root.join(folder));
    }
    let file = "src/site.aivl";
    projects::edit(root, file, r#"Home -> frame("Home", [])"#, "Home -> home");
    projects::fill(root, "modules/site", &["imports+=plain/look,plain/styles", "calls+=plain/look.head,plain/look.style"]);
    accepted(&["build"], root);
    let read = |file: &str| fs::read_to_string(root.join("build/site").join(file)).unwrap();
    let home = read("index.html");
    assert!(home.contains(r#"<a href="/pricing/" class="plain-action plain-mint">Prices</a>"#), "{home}");
    assert!(home.contains("/plain/look.css?v=") && home.contains("/site.css?v="), "{home}");
    let other = read("pricing/index.html");
    assert!(other.contains("/site.css?v=") && !other.contains("/plain/"), "{other}");

    projects::edit(root, file, "Action(Mint)", r#"Action("mint")"#);
    assert_eq!(refused(&["check"], root), "T001 · Expected Tone and found String.");
    projects::edit(root, file, r#"Action("mint")"#, "Action(Mint)");
    projects::edit(root, file, "look.head, ", "");
    let issue = refused(&["check"], root);
    assert!(issue.starts_with("H009 · ") && issue.contains("static/plain/look.css"), "{issue}");
}
