//! A project chooses its own looks and describes them with the values of the Kit.
mod projects;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

#[track_caller]
fn program(source: &str, action: &str, success: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::write(root, "src/main.aivl", source);
    projects::modules(
        root,
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console','aiv/colors','aiv/style']\ngrants=['Print']\n",
    );
    let out = Command::new(projects::KIT).arg(action).current_dir(root).output().unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    String::from_utf8(if success { out.stdout } else { out.stderr }).unwrap()
}

#[test]
fn a_dark_pair_belongs_only_to_the_set_that_asks_for_it() {
    let text = program(
        r##"Look = Cover | Card | Gallery
paper = colors.pair("#ffffff", "#17324d")
ink = colors.dark(paper, "#17324d", "#ffffff")
dress look = case look
  Cover -> [On(ink), Bold, Row(0.5)]
  Card -> [On(paper), Padding(1.0), Round(0.25)]
  Gallery -> [Grid(least: 12.0, gap: 1.0)]
main!Print =
  paper.night != OnePair -> print("changed the original")
  ink.fill != paper.fill || ink.text != paper.text -> print("changed the default")
  ink.night != Dark(fill: "#17324d", text: "#ffffff") -> print("lost the dark pair")
  dress(Cover) == dress(Card) -> print("lost the look")
  _ -> print("ok")
"##,
        "run",
        true,
    );
    assert_eq!(text.trim(), "ok");
}

#[test]
fn a_style_takes_a_set_and_lengths_take_numbers() {
    for (source, issue) in [
        (r##"On("#ffffff")"##, "Expected Colors and found String"),
        (r#"Padding("2rem")"#, "Expected Float and found String"),
        (r##"[Bold, colors.pair("#ffffff", "#17324d")]"##, "Expected Style and found Colors"),
    ] {
        let text = program(&format!("main = {source}\n"), "check", false);
        assert!(text.contains(issue), "{text}");
    }
}

/// A change to the dress alone keeps the recipe and its page cases intact.
#[test]
fn the_recipe_keeps_its_views_and_cases_when_the_dress_changes() {
    let dir = projects::example("looks");
    let root = dir.path();
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    let view = read("src/main.aivl");
    let cases = read("src/cases.aivl");
    let render = || {
        let report: serde_json::Value = serde_json::from_str(&check(root, true, true)).unwrap();
        assert_eq!(report["judged"]["cases"], 7);
        assert_eq!(report["judged"]["findings"], serde_json::json!([]));
        let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let sheet = read("build/main/look.css");
        let html = read("build/main/index.html");
        let digest: String = Sha256::digest(sheet.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let url = format!("/look.css?v={}", &digest[..12]);
        assert!(html.contains(&url));
        (sheet, html.replace(&url, "/look.css"))
    };
    let (first, original) = render();
    let next = read("src/brand.aivl")
        .replace("#ffdf49", "#ffac96")
        .replace("#f4bc40", "#e2a1e5")
        .replace("least: 23.0", "least: 48.0")
        .replace("Round(1.5)", "Round(0.0)");
    projects::write(root, "src/brand.aivl", next);
    let (second, changed) = render();
    assert!(first.contains("#ffdf49") && first.contains("23rem") && first.contains("#f4bc40"));
    assert!(second.contains("#ffac96") && second.contains("48rem") && second.contains("#e2a1e5"));
    assert!(first.contains("border-radius: 1.5rem") && second.contains("border-radius: 0rem"));
    assert_eq!(original, changed);
    assert_eq!(read("src/main.aivl"), view);
    assert_eq!(read("src/cases.aivl"), cases);
}

/// Check the page cases independently of the files that a static build writes.
fn build_theme(root: &Path, cases: usize) -> String {
    let out = Command::new(projects::KIT)
        .args(["check", "--no-browser", "--json"]).current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["judged"]["cases"], cases);
    assert_eq!(report["judged"]["findings"], serde_json::json!([]));
    let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::read_to_string(root.join("build/main/look.css")).unwrap()
}

/// The visible marker and aria-current move together.
fn walks_menu(html: &str, page: &str) {
    if page == "404.html" {
        assert!(!html.contains("<nav") && !html.contains("aria-current"), "{html}");
        return;
    }
    let (_, start) = html.split_once(r#"<nav aria-label="Walks" class="aiv-look-links">"#).unwrap();
    let (nav, _) = start.split_once("</nav>").unwrap();
    let open = format!("/{}", page.strip_suffix("index.html").unwrap());
    let mut expected = String::new();
    for (to, name) in [
        ("/", "All walks"), ("/river/", "River bend"),
        ("/grove/", "Hazel grove"), ("/ridge/", "West ridge"),
    ] {
        let current = to == open;
        let attribute = if current { r#" aria-current="true""# } else { "" };
        let mark = if current { " (here)" } else { "" };
        expected.push_str(&format!(
            r#"<a href="{to}"{attribute} class="aiv-look-route-link">{name}{mark}</a>"#
        ));
    }
    assert_eq!(nav, expected);
}

#[test]
fn a_change_of_theme_keeps_every_walk_and_link() {
    let dir = projects::example("theme");
    let root = dir.path();
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    let sources = || ["main", "cases", "looks", "sitemap", "base/settings", "base/theme", "base/navigation"]
        .map(|name| read(&format!("src/{name}.aivl")));
    let original = sources();
    let render = |accent: &str, width: &str, radius: &str| {
        let css = build_theme(root, 5);
        for name in ["title", "route-link"] {
            let rule = format!(".aiv-look-{name} {{ background-color: {accent}; color: #ffffff;");
            let line = css.lines().find(|line| line.starts_with(&rule)).expect("the accent pair");
            assert!(line.contains(&format!("border-radius: {radius}rem;")), "{line}");
            if name == "route-link" {
                assert!(line.contains("padding: 0.75rem;"), "{line}");
            }
        }
        assert!(css.contains(&format!("minmax(min({width}rem, 100%), 1fr)")), "{css}");
        let digest: String = Sha256::digest(css.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let url = format!("/look.css?v={}", &digest[..12]);
        ["index.html", "river/index.html", "grove/index.html", "ridge/index.html", "404.html"]
            .map(|path| {
                let html = read(&format!("build/main/{path}"));
                assert!(html.contains(&url) && html.contains("aiv-look-route-link"), "{html}");
                walks_menu(&html, path);
                html.replace(&url, "/look.css")
            })
    };
    let first = render("#174c40", "20", "0.75");
    projects::fill(root, "modules/brand", &["imports+=aiv/colors,base/settings"]);
    projects::edit(root, "src/brand.aivl", "site = theme.base", r##"plum = colors.pair("#682449", "#ffffff")
site = Theme(..theme.base, accent: plum, column: 42.0, radius: 0.0)"##);
    assert_eq!(render("#682449", "42", "0"), first);
    assert_eq!(sources(), original);
}

#[test]
fn navigation_with_an_empty_marker_keeps_the_current_link_without_parentheses() {
    let dir = projects::example("theme");
    let root = dir.path();
    projects::edit(root, "src/main.aivl", r#""here""#, r#""""#);
    let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let html = fs::read_to_string(root.join("build/main/index.html")).unwrap();
    assert!(html.contains(r#"aria-current="true" class="aiv-look-route-link">All walks</a>"#), "{html}");
    assert!(!html.contains(" ()"), "{html}");
}

#[test]
fn navigation_with_no_matching_destination_keeps_the_other_links() {
    let dir = projects::example("theme");
    let root = dir.path();
    projects::edit(root, "src/main.aivl", "destination(grove), ", "");
    projects::edit(root, "src/cases.aivl",
        r#"" link Hazel grove (here)", "  current", "  to /grove/""#,
        r#"" link West ridge", "  to /ridge/", "no current""#);
    build_theme(root, 5);
    let html = fs::read_to_string(root.join("build/main/grove/index.html")).unwrap();
    assert_eq!(html.matches("<a ").count(), 3);
    assert!(!html.contains("aria-current") && !html.contains("(here)"), "{html}");
}

/// Take only the library. The recipe keeps its own Look, button labels and form.
#[test]
fn the_recipe_can_use_the_same_theme_for_its_buttons() {
    let dir = projects::example("looks");
    let root = dir.path();
    for folder in ["src/base", "contracts/modules/base"] {
        projects::copy(&Path::new("../../examples/theme").join(folder), &root.join(folder));
    }
    projects::fill(root, "modules/brand", &[
        "imports+=base/theme", "calls+=base/theme.base,base/theme.grid,base/theme.action",
    ]);
    let brand = "src/brand.aivl";
    projects::edit(root, brand, "[Grid(least: 14.5, gap: 0.75)]", "theme.grid(theme.base)");
    projects::edit(root, brand, "[On(leaf), Bold, Padding(1.5), Round(1.0)]", "theme.action(theme.base)");
    let css = build_theme(root, 7);
    assert!(css.contains(".aiv-look-portion { background-color: #174c40; color: #ffffff; font-weight: bold;"));
    let dark = |rule: &str| css.contains(&format!("@media (prefers-color-scheme: dark) {{\n  {rule}"));
    assert!(dark(".aiv-look-counter { background-color: #162e29; color: #fff9e9; }") && !dark(".aiv-look-portion "), "{css}");
    assert!(css.contains(".aiv-look-sizes { display: grid;") && css.contains("min(20rem, 100%)"));
    let html = fs::read_to_string(root.join("build/main/index.html")).unwrap();
    assert!(html.contains(r#"<button name="size" value="four" class="aiv-look-portion">4 glasses</button>"#));
}

#[test]
fn a_fares_table_keeps_its_headers_and_cells_when_the_brand_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::write(root, "aiv.toml", "entry='main'\n");
    for folder in ["src/base", "contracts/modules/base"] {
        projects::copy(&Path::new("../../examples/theme").join(folder), &root.join(folder));
    }
    projects::write(root, "src/sitemap.aivl", "Page = Home\n");
    projects::write(root, "src/looks.aivl", "Look = ScrollArea | Tariff | Amount\n");
    projects::write(root, "src/brand.aivl", r##"ink = colors.pair("#174c40", "#ffffff")
site = Theme(..theme.base, accent: ink, space: 0.5)
dress look = case look
  ScrollArea -> [Scroll]
  Tariff -> theme.cover(site)
  Amount -> theme.panel(site)
"##);
    projects::write(root, "src/main.aivl", r#"view page = case page
  Home -> Html(lang: "en", title: "Ferry fares", head: html.stylesheet("/look.css"), before: [], main: [html.h1("Ferry fares"), day, night], after: [])
columns = ["Ticket", "Adult", "Child"]
prices = [#("Single", ["4", "2"]), #("Return", ["7", "3"])]
day = table.view(ScrollArea, Tariff, Amount, "Day fares & passes", columns, prices, "No day fares.")
night = table.view(ScrollArea, Tariff, Amount, "Night fares", columns, [], "No night fares.")
"#);
    projects::write(root, "src/cases.aivl", r#"headings = html.expect(main.view(Home), ["table Day fares & passes", " row", "  columnheader Ticket", "  columnheader Adult", "  columnheader Child"])
prices = html.expect(main.view(Home), ["table Day fares & passes", " row", "  rowheader Single", "  cell 4", "  cell 2", " row", "  rowheader Return", "  cell 7", "  cell 3"])
night = html.expect(main.view(Home), ["text No night fares.", "no table Night fares", "no text No day fares."])
"#);
    projects::fill(root, "modules/sitemap", &["exports=none"]);
    projects::fill(root, "modules/looks", &["exports=none"]);
    projects::fill(root, "modules/brand", &[
        "exports=dress", "imports=looks,aiv/colors,aiv/style,base/settings,base/theme",
        "calls=base/theme.base,base/theme.cover,base/theme.panel",
    ]);
    projects::fill(root, "modules/main", &[
        "exports=view", "imports=aiv/html,sitemap,looks,base/table", "calls=base/table.view",
    ]);
    projects::fill(root, "modules/cases", &["exports=none", "imports=aiv/html,main,sitemap", "calls=main.view"]);
    projects::fill(root, "pages/sitemap", &["view=main.view", "Home.path=/"]);
    projects::fill(root, "looks/looks", &["dress=brand.dress"]);

    let render = |accent: &str| {
        let css = build_theme(root, 3);
        assert!(css.lines().any(|line| line.starts_with(".aiv-look-scroll-area {") && line.contains("overflow-x: auto;")), "{css}");
        assert!(css.contains(&format!(".aiv-look-tariff {{ background-color: {accent};")), "{css}");
        assert!(css.contains(".aiv-look-amount { background-color: #ffffff;"), "{css}");
        let html = fs::read_to_string(root.join("build/main/index.html")).unwrap();
        assert!(html.contains(concat!(
            r#"<main><h1>Ferry fares</h1><div class="aiv-look-scroll-area"><table><caption>Day fares &amp; passes</caption><thead><tr>"#,
            r#"<th scope="col" class="aiv-look-tariff">Ticket</th>"#,
            r#"<th scope="col" class="aiv-look-tariff">Adult</th>"#,
            r#"<th scope="col" class="aiv-look-tariff">Child</th></tr></thead><tbody>"#,
            r#"<tr><th scope="row" class="aiv-look-tariff">Single</th>"#,
            r#"<td class="aiv-look-amount">4</td><td class="aiv-look-amount">2</td></tr>"#,
            r#"<tr><th scope="row" class="aiv-look-tariff">Return</th>"#,
            r#"<td class="aiv-look-amount">7</td><td class="aiv-look-amount">3</td></tr>"#,
            "</tbody></table></div><p>No night fares.</p></main>",
        )), "{html}");
    };
    render("#174c40");
    projects::edit(root, "src/brand.aivl", "#174c40", "#682449");
    render("#682449");

    // Judge the page alone so a failed price case cannot stand in for the missing cell.
    projects::edit(root, "src/main.aivl", r#"["7", "3"]"#, r#"["7"]"#);
    let out = Command::new(projects::KIT)
        .args(["judge", "--page", "/", "--json"]).current_dir(root).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{report}");
    assert_eq!(findings[0]["code"], "Y006", "{report}");
    assert_eq!(findings[0]["rule"], "uneven-rows", "{report}");
}

#[test]
fn the_ferry_reports_each_result_even_when_both_looks_use_the_same_colors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::write(root, "aiv.toml", "entry='main'\n");
    for folder in ["src/base", "contracts/modules/base"] {
        projects::copy(&Path::new("../../examples/theme").join(folder), &root.join(folder));
    }
    projects::write(root, "src/sitemap.aivl", "Page = Home\n");
    projects::write(root, "src/looks.aivl", "Look = Plain | Notice\n");
    projects::write(root, "src/brand.aivl", r#"dress look = choose(theme.base, look)
choose t look = case look
  Plain -> status.style(t, t.paper)
  Notice -> status.style(t, t.accent)
"#);
    projects::write(root, "src/main.aivl", r#"Availability = Open | Full
availability seats booked =
  booked >= seats -> Full
  _ -> Open
report result = case result
  Open -> status.show(Plain, "Seats available")
  Full -> status.show(Notice, "Sold out")
crossing name booked = [html.h2(name), report(availability(40, booked))] |> html.article
crossings = [html.h1("Ferry"), crossing("Morning", 39), crossing("Noon", 40), crossing("Evening", 41), status.show(Notice, "")]
view page = case page
  Home -> Html(lang: "en", title: "Ferry", head: html.stylesheet("/look.css"), before: [], main: crossings, after: [])
"#);
    projects::write(root, "src/cases.aivl", r#"one_left = html.expect(main.view(Home), ["item Morning", " text Seats available", " no text Sold out"])
at_capacity = html.expect(main.view(Home), ["item Noon", " text Sold out", " no text Seats available"])
over_capacity = html.expect(main.view(Home), ["item Evening", " text Sold out", " no text Seats available"])
static_labels = html.expect(main.view(Home), ["no status"])
"#);
    projects::fill(root, "modules/sitemap", &["exports=none"]);
    projects::fill(root, "modules/looks", &["exports=none"]);
    projects::fill(root, "modules/main", &[
        "exports=view", "imports=aiv/html,sitemap,looks,base/status", "calls=base/status.show",
    ]);
    projects::fill(root, "modules/cases", &["exports=none", "imports=aiv/html,main,sitemap", "calls=main.view"]);
    projects::fill(root, "modules/brand", &[
        "exports=dress", "imports=looks,base/theme,base/settings,base/status", "calls=base/theme.base,base/status.style",
    ]);
    projects::fill(root, "pages/sitemap", &["view=main.view", "Home.path=/"]);
    projects::fill(root, "looks/looks", &["dress=brand.dress"]);

    let paper = ("#ffffff", "#19352d");
    let render = |accent: (&str, &str), padding: &str, radius: &str| {
        let css = build_theme(root, 4);
        let html = fs::read_to_string(root.join("build/main/index.html")).unwrap();
        for (look, (fill, ink)) in [("plain", paper), ("notice", accent)] {
            let rule = format!(
                ".aiv-look-{look} {{ background-color: {fill}; color: {ink}; \
                 font-weight: bold; padding: {padding}rem; border-radius: {radius}rem; }}"
            );
            assert!(css.lines().any(|line| line == rule), "{css}");
        }
        let (_, main) = html.split_once("<main>").unwrap();
        let (main, _) = main.split_once("</main>").unwrap();
        assert_eq!(main, concat!(
            "<h1>Ferry</h1>",
            r#"<article><h2>Morning</h2><span class="aiv-look-plain">Seats available</span></article>"#,
            r#"<article><h2>Noon</h2><span class="aiv-look-notice">Sold out</span></article>"#,
            r#"<article><h2>Evening</h2><span class="aiv-look-notice">Sold out</span></article>"#,
        ));
    };
    render(("#174c40", "#ffffff"), "0.25", "0.75");
    projects::edit(root, "src/brand.aivl", "dress look = choose(theme.base, look)", r#"dress look =
  t = theme.base
  choose(Theme(..t, accent: t.paper, space: 2.5, radius: 0.0), look)"#);
    render(paper, "0.5", "0");
}

/// A second site copies the library once. Only its brand changes between builds.
#[test]
fn the_ferry_keeps_both_pages_when_only_the_brand_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let ferry = Path::new("../../bench/pages/ferry");
    let theme = Path::new("../../examples/theme");
    fs::copy(ferry.join("aiv.toml"), root.join("aiv.toml")).unwrap();
    for folder in ["src", "contracts"] {
        projects::copy(&ferry.join(folder), &root.join(folder));
    }
    for folder in ["src/base", "contracts/modules/base"] {
        assert!(!root.join(folder).exists(), "the ferry should use the shared {folder}");
        projects::copy(&theme.join(folder), &root.join(folder));
    }

    let inputs = || [
        "aiv.toml", "src/main.aivl", "src/cases.aivl", "src/looks.aivl", "src/sitemap.aivl",
        "contracts/modules/main.aivf", "contracts/modules/cases.aivf", "contracts/modules/brand.aivf",
        "contracts/modules/looks.aivf", "contracts/modules/sitemap.aivf",
        "contracts/looks/looks.aivf", "contracts/pages/sitemap.aivf",
        "src/base/settings.aivl", "src/base/theme.aivl", "src/base/navigation.aivl",
        "src/base/table.aivl", "src/base/status.aivl",
        "contracts/modules/base/settings.aivf", "contracts/modules/base/theme.aivf",
        "contracts/modules/base/navigation.aivf", "contracts/modules/base/table.aivf",
        "contracts/modules/base/status.aivf",
    ].map(|file| fs::read(root.join(file)).unwrap());
    let original = inputs();

    let render = |accent: &str, width: &str, radius: &str| {
        let brand = root.join("src/brand.aivl");
        let supplied = fs::read(&brand).unwrap();
        let css = build_theme(root, 6);
        assert_eq!(fs::read(&brand).unwrap(), supplied);
        assert_eq!(inputs(), original);
        let rule = |name: &str| {
            let prefix = format!(".aiv-look-{name} {{");
            css.lines().find(|line| line.starts_with(&prefix)).unwrap_or_else(|| panic!("missing {prefix}"))
        };
        for name in ["heading", "destination", "notice", "panel", "plain"] {
            let line = rule(name);
            let (fill, ink) = match name {
                "panel" | "plain" => ("#ffffff", "#19352d"),
                _ => (accent, "#ffffff"),
            };
            assert!(line.contains(&format!("background-color: {fill}; color: {ink};")), "{line}");
            assert!(line.contains(&format!("border-radius: {radius}rem;")), "{line}");
        }
        assert!(rule("canvas").contains("background-color: #edf2ec; color: #19352d; padding: 1.25rem;"));
        assert!(rule("scroll-area").contains("overflow-x: auto;"));
        assert!(rule("crossings").contains("display: flex; flex-wrap: wrap;"));
        assert!(rule("destination").contains("padding: 0.75rem;"));
        let columns = rule("columns");
        assert!(columns.contains("display: grid;") && columns.contains("gap: 1.25rem;"), "{columns}");
        assert!(columns.contains(&format!("repeat(auto-fit, minmax(min({width}rem, 100%), 1fr))")), "{columns}");
        let digest: String = Sha256::digest(css.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let link = format!(r#"<link rel="stylesheet" href="/look.css?v={}">"#, &digest[..12]);
        let pages = ["index.html", "times/index.html"].map(|file| {
            let html = fs::read_to_string(root.join("build/main").join(file)).unwrap();
            assert_eq!(html.matches(r#"rel="stylesheet""#).count(), 1, "{file}");
            assert!(html.contains(&link), "{file} needs {link}");
            assert!(!html.contains("<style") && !html.contains(" style="), "{file}");
            assert_eq!(html.matches("aria-current=").count(), 1, "{file}");
            assert_eq!(html.matches(r#"class="aiv-look-destination""#).count(), 2, "{file}");
            html.replacen(&link, r#"<link rel="stylesheet" href="/look.css">"#, 1)
        });
        let [home, times] = &pages;
        assert!(home.contains(r#"<a href="/" aria-current="true" class="aiv-look-destination">Fares (this page)</a>"#));
        assert!(times.contains(r#"<a href="/times/" aria-current="true" class="aiv-look-destination">Times (this page)</a>"#));
        assert!(home.contains(concat!(
            r#"<h1 class="aiv-look-heading">Ferry fares from Mill Quay to Gull Island</h1>"#,
            r#"<div class="aiv-look-canvas"><div class="aiv-look-scroll-area">"#,
            r#"<table><caption>Prices in euros</caption><thead><tr>"#,
            r#"<th scope="col" class="aiv-look-heading">Ticket</th>"#,
            r#"<th scope="col" class="aiv-look-heading">Price</th></tr></thead><tbody>"#,
            r#"<tr><th scope="row" class="aiv-look-heading">Single</th>"#,
            r#"<td class="aiv-look-panel">4</td></tr>"#,
            r#"<tr><th scope="row" class="aiv-look-heading">Return</th>"#,
            r#"<td class="aiv-look-panel">7</td></tr></tbody></table></div></div>"#,
        )), "{home}");
        assert_eq!(home.matches(r#"<th scope="col" class="aiv-look-heading">"#).count(), 2);
        assert_eq!(home.matches(r#"<th scope="row" class="aiv-look-heading">"#).count(), 2);
        assert_eq!(home.matches(r#"<td class="aiv-look-panel">"#).count(), 2);
        assert!(times.contains(concat!(
            r#"<h1 class="aiv-look-heading">Sailings from Mill Quay to Gull Island</h1>"#,
            r#"<div class="aiv-look-canvas"><div class="aiv-look-columns">"#,
            r#"<article class="aiv-look-panel"><h2>9 am</h2>"#,
            r#"<span class="aiv-look-plain">Seats available</span></article>"#,
            r#"<article class="aiv-look-panel"><h2>10 am</h2>"#,
            r#"<span class="aiv-look-notice">Sold out</span></article></div></div>"#,
        )), "{times}");
        (link, pages)
    };

    let (green, initial) = render("#174c40", "20", "0.75");
    fs::copy(ferry.join("plum/brand.aivl"), root.join("src/brand.aivl")).unwrap();
    let (plum, changed) = render("#682449", "42", "0");
    assert_ne!(green, plum);
    assert_eq!(initial, changed);
}

/// Keep the pages and stylesheets of a site with no looks contract.
fn site(looks: &str, brand: &str) -> tempfile::TempDir {
    let dir = projects::example("styled");
    let root = dir.path();
    projects::write(root, "src/looks.aivl", format!("Look = {looks}\n"));
    projects::write(root, "src/brand.aivl", brand);
    projects::fill(root, "modules/looks", &["exports=none"]);
    projects::fill(root, "modules/brand", &["exports=dress", "imports=looks,aiv/style,aiv/colors"]);
    projects::fill(root, "looks/looks", &["dress=brand.dress"]);
    dir
}

#[track_caller]
fn check(root: &Path, json: bool, success: bool) -> String {
    let mut command = Command::new(projects::KIT);
    command.arg("check").current_dir(root);
    if json { command.arg("--json"); }
    let out = command.output().unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    String::from_utf8(if success || json { out.stdout } else { out.stderr }).unwrap()
}

#[test]
fn contrast_includes_unused_looks_and_only_explicit_dark_pairs() {
    let dir = site("Cover | Card | Gallery", r##"dress look = case look
  Cover -> [On(ink), Bold, Row(0.0)]
  Card -> [On(paper), Padding(8.0), Round(4.0)]
  Gallery -> [Grid(least: 8.0, gap: 1.0)]
paper = colors.pair("#ffffff", "#777777")
ink = colors.dark(colors.pair("#000000", "#FFFFFF"), "#111111", "#111112")
"##);
    let root = dir.path();
    fs::write(root.join("aiv.toml"), "entry = \"main\"\n[design]\ncontrast = 1\n").unwrap();
    let file = root.join("contracts/pages/sitemap.aivf");
    let before = fs::read(&file).unwrap();
    let text = check(root, false, true);
    assert!(text.contains("Contrast · Cover · #FFFFFF on #000000 · 21.00:1"), "{text}");
    assert!(text.contains("Contrast · Cover (dark) · #111112 on #111111 · 1.000"), "{text}");
    assert!(text.contains("Contrast · Card · #777777 on #ffffff · 4.48:1"), "{text}");
    let info: serde_json::Value = serde_json::from_str(&check(root, true, true)).unwrap();
    let pairs = info["contrast"].as_array().unwrap();
    assert_eq!(info["judged"]["design"]["contrast"], 1.0);
    assert_eq!(pairs.len(), 3);
    assert_eq!(pairs.iter().filter(|pair| pair["dark"] == true).count(), 1);
    assert_eq!(pairs[0]["ratio"], 21.0);
    assert_eq!(pairs[1]["dark"], true);
    assert!(pairs[1]["ratio"].as_f64().unwrap() > 1.0);
    assert_eq!(pairs[2]["look"], "Card");
    assert!((pairs[2]["ratio"].as_f64().unwrap() - 4.478089453577214).abs() < 1e-10);
    assert_eq!(fs::read(file).unwrap(), before);

    projects::edit(root, "src/brand.aivl", "#111112", "#111111");
    let out = Command::new(projects::KIT).args(["check", "--no-browser"]).current_dir(root).output().unwrap();
    let issue = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && issue.contains("H015 · brand.dress · Cover · The dark text and fill are both #111111 (contrast 1:1). Change the text or fill color."), "{out:?}");
}

#[test]
fn a_stricter_minimum_is_visible_even_when_the_site_passes() {
    let dir = site("Cover | Card", r##"dress look = case look
  Cover -> [On(colors.pair("#ffffff", "#000000"))]
  Card -> []
"##);
    let root = dir.path();
    fs::write(root.join("aiv.toml"), "entry = \"main\"\n[design]\ncontrast = 7\n").unwrap();
    assert!(check(root, false, true).contains("Contrast · aiv.toml asks for 7:1 in place of 4.5:1"));
    let info: serde_json::Value = serde_json::from_str(&check(root, true, true)).unwrap();
    assert_eq!(info["judged"]["design"]["contrast"], 7.0);
    assert_eq!(info["judged"]["design"]["low_contrast"], serde_json::json!([]));
}

#[test]
fn a_declared_pair_needs_the_contrast_that_the_project_asks_for() {
    let dir = site("Cover | Card", r##"dress look = case look
  Cover -> [On(ink)]
  Card -> [On(paper)]
paper = colors.pair("#ffffff", "#767676")
ink = colors.dark(colors.pair("#174c40", "#ffffff"), "#9fd8c6", "#9fd8c7")
"##);
    let root = dir.path();
    let check = |success| {
        let out = Command::new(projects::KIT).args(["check", "--no-browser"]).current_dir(root).output().unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        String::from_utf8(if success { out.stdout } else { out.stderr }).unwrap()
    };
    let design = |settings: &str| fs::write(root.join("aiv.toml"), format!("entry = \"main\"\n{settings}")).unwrap();
    // The dark side counts as much as the light one, and the repair passes as it is written.
    let text = check(false);
    assert!(text.contains("H015 · brand.dress · Cover · The dark text #9fd8c7 on #9fd8c6 has a contrast of 1.00:1, and a text needs 4.5:1. Write #"), "{text}");
    let repair = text.split("Write ").nth(1).unwrap()[..7].to_owned();
    projects::edit(root, "src/brand.aivl", "#9fd8c7", &repair);
    let text = check(true);
    assert!(text.contains("Contrast · Card · #767676 on #ffffff · 4.54:1") && !text.contains("aiv.toml"), "{text}");

    // One step lighter is 4.48:1. Only this pair passes if the project names it, and the check says so.
    projects::edit(root, "src/brand.aivl", "#767676", "#777777");
    assert!(check(false).contains("The text #777777 on #ffffff has a contrast of 4.47:1"));
    design("[design]\nlow_contrast = [\"#777777 on #FFFFFF\"]\n");
    assert!(check(true).contains("Contrast · aiv.toml accepts #777777 on #FFFFFF"));
    projects::edit(root, "src/brand.aivl", "#777777", "#787878");
    assert!(check(false).contains("#787878"));
    design("[design]\ncontrast = 3\n");
    assert!(check(true).contains("Contrast · aiv.toml asks for 3:1 in place of 4.5:1"));
    design("[design]\ncontrast = 7\n");
    assert!(check(false).contains("needs 7:1"));
    // A text with the color behind it says nothing to anybody, whatever the project accepts.
    projects::edit(root, "src/brand.aivl", "#787878", "#ffffff");
    design("[design]\ncontrast = 1\nlow_contrast = [\"#ffffff on #ffffff\"]\n");
    assert!(check(false).contains("The text and fill are both #ffffff"));
    for (settings, why) in [
        ("[design]\ncontrast = 0.5\n", "from 1 to 21"),
        ("[design]\nlow_contrast = [\"grey on white\"]\n", "as the Kit prints it"),
        ("[design]\nlow_contrast = [\"color(srgb 0.5 2 0) on #ffffff\"]\n", "as the Kit prints it"),
        ("[design]\ncontrasts = 3\n", "contrasts"),
    ] {
        design(settings);
        let text = check(false);
        assert!(text.contains("A000 · aiv.toml · ") && text.contains(why), "{text}");
    }
}

#[test]
fn a_dress_has_a_finite_domain_and_returns_only_styles_without_effects() {
    for (looks, source, issue) in [
        ("Badge(String)", "dress look = case look\n  Badge(_) -> [Bold]\n", "Give Badge no fields"),
        ("Card", "dress flag = case flag\n  True -> [Bold]\n  False -> []\n", "must take the Look of looks"),
        ("Card", "dress look = case look\n  Card -> [1]\n", "List(Style)"),
    ] {
        let dir = site(looks, source);
        let text = check(dir.path(), false, false);
        assert!(text.starts_with("H015 · ") && text.contains(issue), "{text}");
    }
    let dir = site("Card", "dress!Print look = case look\n  Card ->\n    _ = print(\"called\")\n    [Bold]\n");
    projects::fill(dir.path(), "modules/brand", &["imports+=aiv/console", "grants=Print"]);
    let text = check(dir.path(), false, false);
    assert!(text.starts_with("H015 · ") && text.contains("no effects"), "{text}");
}

#[test]
fn a_dress_that_does_not_finish_stops_the_check() {
    let dir = site("Card", "dress look = case look\n  Card -> forever(0)\nforever n =\n  n < 0 -> [Bold]\n  _ -> forever(n + 1)\n");
    let text = check(dir.path(), false, false);
    assert!(text.contains("H015 · brand.dress stopped (time)"), "{text}");
}

#[test]
fn the_kit_checks_both_pairs_and_the_lengths_in_each_row() {
    for (choices, issue) in [
        (r##"On(colors.pair("#fff", "#000000"))"##, "Write the fill"),
        (r##"On(colors.dark(colors.pair("#ffffff", "#000000"), "#000000", "#fffffg"))"##, "Write the dark text"),
        (r##"On(colors.pair("#AbCDEF", "#abcdef"))"##, "The text and fill are both #AbCDEF (contrast 1:1). Change the text or fill color."),
        ("Padding(8.1)", "Give Padding a length"),
        ("Grid(least: 7.9, gap: 0.0)", "Give Grid least a length"),
        ("Round(0.5), Round(0.2)", "Keep only one Round"),
        ("Row(0.0), Grid(least: 12.0, gap: 1.0)", "Keep only one Row or Grid"),
        (r#"Css("gap")"#, "\"gap\" is no declaration. Write a name, a colon and a value"),
        (r#"Css("color: red } p { color: blue")"#, "Css takes declarations alone"),
        (r#"Css("gap: 1px"), Css("margin: 0")"#, "Keep only one Css"),
        (r#"Moves("200ms; color: red", [#("from", [Bold])])"#, "\"200ms; color: red\" says not how long something moves"),
        (r#"Moves("200ms", [])"#, "Moves has no step"),
        (r#"Moves("200ms", [#("start", [Bold])])"#, "\"start\" is no step of Moves"),
        (r#"Moves("200ms", [#("101%", [Bold])])"#, "\"101%\" is no step of Moves"),
        (r#"Moves("200ms", [#("from", [When(":hover", [Bold])])])"#, "The step \"from\" of Moves takes at least one style, and no When, Moves or Face"),
        (r#"Moves("200ms", [#("0%, to", [Padding(9.0)])])"#, "Moves, 0%, to · Give Padding a length"),
        (r#"Face("font-family: Archivo")"#, "Face names a font and its file"),
        (r#"When("hover", [Bold])"#, "\"hover\" is no condition of When. Write a state"),
        (r#"When(":hover a", [Bold])"#, "\":hover a\" is no condition of When"),
        (r#"When(":hover", [])"#, "When(\":hover\") has no style"),
        (r#"When(":hover", [Bold]), When(":hover", [Round(1.0)])"#, "Keep only one When(\":hover\")"),
        (r#"When("@media print", [When(":hover", [Padding(9.0)])])"#, "When(\"@media print\") · When(\":hover\") · Give Padding a length"),
        (r##"When(":hover", [On(colors.pair("#ffffff", "#777777"))])"##, "When(\":hover\") · The text #777777 on #ffffff has a contrast of 4.47:1"),
        (r##"On(colors.pair("#ffffff", "#000000")), When(":hover", [Css("color: red")])"##, "When(\":hover\") · On gives this look its colors"),
        (r##"On(colors.pair("#ffffff", "#000000")), Css("gap: 1px; all: unset")"##, "On gives this look its colors, and the Kit measures them. Take all out of Css"),
        (r##"On(colors.pair("#ffffff", "#000000")), Css("-webkit-text-fill-color: #eee")"##, "On gives this look its colors, and the Kit measures them. Take -webkit-text-fill-color out of Css"),
        (r##"Css("Color: red"), On(colors.pair("#ffffff", "#000000"))"##, "On gives this look its colors, and the Kit measures them. Take Color out of Css"),
    ] {
        let dir = site("Card", &format!("dress look = case look\n  Card -> [{choices}]\n"));
        let text = check(dir.path(), false, false);
        assert!(text.contains(&format!("H015 · brand.dress · Card · {issue}")), "{text}");
    }
}

/// Css says what the other styles do not, in the same rule and behind them.
#[test]
fn css_takes_any_declarations_of_a_look() {
    let dir = site("Card | Aside", r#"dress look = case look
  Card -> [Css("padding: 0 24px; background: url('/boat.svg') ;; transition: opacity .2s"), Bold, Padding(1.0)]
  Aside -> [Css(quiet("0.8"))]
quiet much = "opacity: " <> much
"#);
    let root = dir.path();
    let refused = check(root, false, false);
    assert!(refused.starts_with("H008 · brand.dress · Card · No file is at \"/boat.svg\"."), "{refused}");
    projects::write(root, "static/boat.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
    check(root, false, true);
    let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let css = fs::read_to_string(root.join("build/main/look.css")).unwrap();
    assert!(css.contains("\n.aiv-look-card { font-weight: bold; padding: 1rem; padding: 0 24px; background: url('/boat.svg'); transition: opacity .2s; }\n"), "{css}");
    assert!(css.ends_with("\n.aiv-look-aside { opacity: 0.8; }\n"), "{css}");
}

/// Each condition has a rule behind the one that it narrows, and its pair is measured like any other.
#[test]
fn when_gives_a_look_more_styles_under_a_condition() {
    let dir = site("Action", r##"dress look = case look
  Action -> [When(":hover", [On(deep)]), On(leaf), Css("cursor: pointer"), off, narrow, mark]
leaf = colors.dark(colors.pair("#174c40", "#ffffff"), "#9fd8c6", "#10241f")
deep = colors.pair("#0c2b24", "#ffffff")
off = When(":disabled", [On(colors.pair("#eeeeee", "#999999"))])
narrow = When("@media (max-width: 40rem)", [Padding(0.5), When(":hover", [Bold])])
mark = When("::before", [Css("content: '→'; color: #9fd8c6")])
"##);
    let root = dir.path();
    let info: serde_json::Value = serde_json::from_str(&check(root, true, true)).unwrap();
    let pairs: Vec<_> = info["contrast"].as_array().unwrap().iter()
        .map(|pair| (pair["when"].as_str().unwrap_or_default(), pair["dark"] == true, pair["text"].as_str().unwrap())).collect();
    assert_eq!(pairs, [("", false, "#ffffff"), ("", true, "#10241f"), (":hover", false, "#ffffff"), (":disabled", false, "#999999")]);
    assert!(check(root, false, true).contains(r##"Contrast · Action ":disabled" · #999999 on #eeeeee · 2.46:1"##));
    let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(root.join("build/main/look.css")).unwrap(), "\
:where(button, input, select, textarea):where(.aiv-look-action) { font: inherit; }
:where(.aiv-look-action a) { color: inherit; }
.aiv-look-action { background-color: #174c40; color: #ffffff; cursor: pointer; }
@media (prefers-color-scheme: dark) {
  .aiv-look-action { background-color: #9fd8c6; color: #10241f; }
}
.aiv-look-action:hover { background-color: #0c2b24; color: #ffffff; }
.aiv-look-action:disabled { background-color: #eeeeee; color: #999999; }
@media (max-width: 40rem) {
  .aiv-look-action { padding: 0.5rem; }
}
@media (max-width: 40rem) {
  .aiv-look-action:hover { font-weight: bold; }
}
.aiv-look-action::before { content: '→'; color: #9fd8c6; }
");
}

/// One rule for each font, and a movement that nobody gets who asks for less.
#[test]
fn a_look_has_a_font_and_an_animation() {
    let dir = site("Page | Card", r##"dress look = case look
  Page -> [letters, Css("font-family: Archivo, sans-serif")]
  Card -> [Bold, letters, rises, When(":hover", [Moves("1s linear infinite", [#("50%", [Css("rotate: 1turn")])])])]
letters = Face("font-family: Archivo; src: url('/archivo.woff2'); font-weight: 400 900")
rises = Moves("200ms ease-out", [#("from, 20%", [Css("opacity: 0")]), #("to", [Padding(1.0)])])
"##);
    let root = dir.path();
    let refused = check(root, false, false);
    assert!(refused.starts_with("H008 · brand.dress · Page · No file is at \"/archivo.woff2\"."), "{refused}");
    projects::write(root, "static/archivo.woff2", "no font");
    let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(root.join("build/main/look.css")).unwrap(), "\
@font-face { font-family: Archivo; src: url('/archivo.woff2'); font-weight: 400 900; }
:where(button, input, select, textarea):where(.aiv-look-page) { font: inherit; }
.aiv-look-page { font-family: Archivo, sans-serif; }
:where(button, input, select, textarea):where(.aiv-look-card) { font: inherit; }
.aiv-look-card { font-weight: bold; }
@keyframes aiv-moves-1 {
  from, 20% { opacity: 0; }
  to { padding: 1rem; }
}
@media (prefers-reduced-motion: no-preference) {
  .aiv-look-card { animation: 200ms ease-out aiv-moves-1; }
}
@keyframes aiv-moves-2 {
  50% { rotate: 1turn; }
}
@media (prefers-reduced-motion: no-preference) {
  .aiv-look-card:hover { animation: 1s linear infinite aiv-moves-2; }
}
");
}

#[test]
fn the_generated_sheet_and_its_digest_follow_the_dress() {
    let dir = site("Cover | Unstyled | CardList", r##"dress look = case look
  Cover -> [On(paper), Bold, Padding(1.0), Round(0.25), Row(0.5)]
  Unstyled -> []
  CardList -> [Grid(least: 12.0, gap: 1.0)]
paper = colors.pair("#ffffff", "#17324d")
"##);
    let root = dir.path();
    projects::fill(root, "modules/main", &["imports+=looks"]);
    projects::edit(root, "src/main.aivl", "head: look.head", r#"head: [look.head, html.stylesheet("/look.css")]"#);
    projects::edit(root, "src/main.aivl", "look.style(Panel(Ink)), intro", "look.style(Panel(Ink)), html.look(Cover), intro");
    let original = fs::read_to_string(root.join("static/plain/look.css")).unwrap().replace('\n', "\r\n");
    projects::write(root, "static/plain/look.css", &original);
    let build = || {
        let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let built = |name| fs::read_to_string(root.join("build/main").join(name)).unwrap();
        let css = built("look.css");
        let digest: String = Sha256::digest(css.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let href = format!("/look.css?v={}", &digest[..12]);
        let page = built("index.html");
        assert!(page.contains(r#"<header class="plain-panel plain-ink aiv-look-cover">"#), "{page}");
        assert!(page.contains(&format!("href=\"{href}\"")), "{page}");
        assert!(!built("404.html").contains("/look.css"));
        assert_eq!(built("plain/look.css"), original);
        assert!(!root.join("static/look.css").exists());
        (css, page.replace(&href, "/look.css"))
    };
    let (day, first) = build();
    assert_eq!(day, concat!(
        ":where(button, input, select, textarea):where(.aiv-look-cover) { font: inherit; }\n",
        ":where(.aiv-look-cover a) { color: inherit; }\n",
        ".aiv-look-cover { background-color: #ffffff; color: #17324d; font-weight: bold; padding: 1rem; border-radius: 0.25rem; display: flex; flex-wrap: wrap; gap: 0.5rem; }\n",
        ":where(button, input, select, textarea):where(.aiv-look-card-list) { font: inherit; }\n",
        ".aiv-look-card-list { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr)); gap: 1rem; }\n",
    ));
    projects::edit(root, "src/brand.aivl", "On(paper)", r##"On(colors.dark(paper, "#17324d", "#ffffff"))"##);
    let (both, second) = build();
    let night = "gap: 0.5rem; }\n@media (prefers-color-scheme: dark) {\n  .aiv-look-cover { background-color: #17324d; color: #ffffff; }\n}\n";
    assert_eq!(both, day.replace("gap: 0.5rem; }\n", night));
    assert_eq!(first, second);
    projects::edit(root, "src/main.aivl", "html.look(Cover)", "html.look(Unstyled)");
    let issue = check(root, false, false);
    assert!(issue.contains("H009") && issue.contains("aiv-look-unstyled"), "{issue}");
}

#[test]
fn the_generated_sheet_never_replaces_a_static_file_or_folder() {
    for path in ["static/look.css", "static/LOOK.css", "static/look.css/old.txt"] {
        let dir = site("Card", "dress look = case look\n  Card -> [Bold]\n");
        projects::write(dir.path(), path, "original");
        let text = check(dir.path(), false, false);
        assert!(text.contains("H008 · ") && text.contains("The Kit writes /look.css"), "{text}");
        assert_eq!(fs::read_to_string(dir.path().join(path)).unwrap(), "original");
    }
}

/// Two modules both have a Look. Only the form of the site says which one goes on a part.
fn looked(value: &str, with_form: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::write(root, "src/sitemap.aivl", "Page = Home\n");
    projects::write(root, "src/looks.aivl", "Look = HomeTitle\n");
    projects::write(root, "src/other.aivl", "Look = Another\n");
    projects::write(root, "src/brand.aivl", "dress look = case look\n  HomeTitle -> [Bold]\n");
    projects::write(root, "src/main.aivl", r#"view page = case page
  Home -> Html(lang: "en", title: "Workshops", head: html.stylesheet("/look.css"), before: [], main: title, after: [])
title = [html.look(CHOICE), html.text("Workshops")] |> html.h1
"#.replace("CHOICE", value));
    projects::modules(root, "entry='main'
[modules.sitemap]
exports=[]
[modules.looks]
exports=[]
[modules.other]
exports=[]
[modules.brand]
exports=['dress']
imports=['looks','aiv/style']
calls=[]
[modules.main]
exports=['view']
imports=['aiv/html','sitemap','looks','other']
calls=[]
");
    projects::fill(root, "pages/sitemap", &["view=main.view", "Home.path=/"]);
    if with_form {
        projects::fill(root, "looks/looks", &["dress=brand.dress"]);
    }
    dir
}

#[test]
#[cfg(unix)]
fn inspecting_a_dress_reuses_only_complete_rows_from_the_current_program() {
    use std::os::unix::fs::MetadataExt;
    let dir = looked("HomeTitle", true);
    let cache = tempfile::tempdir().unwrap();
    let inspect = || Command::new(projects::KIT)
        .args(["inspect", "--json"]).arg(dir.path())
        .env("XDG_CACHE_HOME", cache.path()).output().unwrap();
    let first = inspect();
    assert!(first.status.success(), "{first:?}");
    let record = fs::read_dir(cache.path().join("aivk")).unwrap().next().unwrap().unwrap().path();
    let inode = record.metadata().unwrap().ino();
    let saved = fs::read(&record).unwrap();
    assert_eq!(inspect().stdout, first.stdout);
    assert_eq!(record.metadata().unwrap().ino(), inode);
    fs::write(&record, "incomplete").unwrap();
    assert_eq!(inspect().stdout, first.stdout);
    assert_eq!(fs::read(&record).unwrap(), saved);
    projects::edit(dir.path(), "src/brand.aivl", "[Bold]", "[Padding(25.0)]");
    let invalid = inspect();
    assert!(!invalid.status.success(), "{invalid:?}");
    assert!(format!("{invalid:?}").contains("H015"), "{invalid:?}");
}

#[test]
fn html_look_matches_the_generated_rule_without_a_static_folder() {
    let dir = looked("HomeTitle", true);
    let root = dir.path();
    assert!(!root.join("static").exists());
    // The judge must follow the same branch as a build, regardless of the two call sites.
    projects::edit(root, "src/main.aivl", "title = [", "title =\n  html.look(HomeTitle) == html.look(HomeTitle) -> [");
    projects::edit(root, "src/main.aivl", "|> html.h1", "|> html.h1\n  _ -> html.p(\"Different\")");
    assert!(check(root, false, true).contains("Judged · 1 page"));
    let out = Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let read = |file| fs::read_to_string(root.join("build/main").join(file)).unwrap();
    let page = read("index.html");
    assert!(page.contains("<h1 class=\"aiv-look-home-title\">Workshops</h1>"), "{page}");
    assert!(!page.contains("aiv-part:"), "{page}");
    assert_eq!(read("look.css"), concat!(
        ":where(button, input, select, textarea):where(.aiv-look-home-title) { font: inherit; }\n",
        ".aiv-look-home-title { font-weight: bold; }\n",
    ));
    projects::edit(root, "src/main.aivl", r#"html.stylesheet("/look.css")"#, "[]");
    let issue = check(root, false, false);
    assert!(issue.contains("H009") && issue.contains("html.stylesheet(\"/look.css\")"), "{issue}");
}

#[test]
fn a_rule_with_the_same_spelling_does_not_load_the_dress() {
    let dir = looked("HomeTitle", true);
    let root = dir.path();
    projects::edit(root, "src/main.aivl", "/look.css", "/site.css");
    projects::edit(root, "src/main.aivl", "html.look(HomeTitle)", "html.class(\"lead\"), html.look(HomeTitle)");
    let own = ".lead { margin: 0 }\n.aiv-look-home-title { margin: 0 }\n";
    projects::write(root, "static/site.css", own);
    let build = || Command::new(projects::KIT).arg("build").current_dir(root).output().unwrap();
    let issue = check(root, false, false);
    assert!(issue.contains("H009") && issue.contains("html.look(HomeTitle)") && issue.contains("html.stylesheet(\"/look.css\")"), "{issue}");
    let missing = build();
    let issue = String::from_utf8_lossy(&missing.stderr);
    assert!(!missing.status.success() && issue.contains("H009") && issue.contains("does not load the generated stylesheet"), "{missing:?}");
    projects::write(root, "static/site.css", format!("@import \"parts/base.css\";\n{own}"));
    projects::write(root, "static/parts/base.css", "@import url(\"../look.css\");\n");
    check(root, false, true);
    let loaded = build();
    assert!(loaded.status.success(), "{loaded:?}");
    // The custom rule with the same spelling cannot fill an empty row in the dress.
    projects::edit(root, "src/looks.aivl", "HomeTitle", "HomeTitle | SubTitle");
    projects::edit(root, "src/brand.aivl", "[Bold]", "[]\n  SubTitle -> [Bold]");
    let issue = check(root, false, false);
    assert!(issue.contains("H009") && issue.contains("html.look(HomeTitle)") && issue.contains("aiv-look-home-title"), "{issue}");
    assert!(!issue.contains("does not load"), "{issue}");
}

#[test]
fn only_imports_at_the_start_of_a_stylesheet_load_the_dress() {
    let dir = looked("HomeTitle", true);
    let root = dir.path();
    projects::edit(root, "src/main.aivl", "/look.css", "/site.css");
    let write = |css: &str| projects::write(root, "static/site.css", css);
    for css in [
        r#"body { margin: 0 } @import "/look.css";"#,
        "@media all { @import url(/look.css); }",
        "@layer base {} @import url('/look.css');",
        r#"@namespace "urn:example"; @import "/look.css";"#,
    ] {
        write(css);
        let issue = check(root, false, false);
        assert!(
            issue.contains("H009") && issue.contains("does not load the generated stylesheet"),
            "{css}\n{issue}"
        );
    }
    // Ignoring an import for a look never exempts its address from the file check.
    for css in [
        r#"body {} @import "/missing.css";"#,
        "@media all { @import url(/missing.css); }",
    ] {
        write(css);
        let issue = check(root, false, false);
        assert!(
            issue.contains("H008") && issue.contains("/missing.css"),
            "{css}\n{issue}"
        );
    }
    write(r#"@import "/look.css"; body { margin: 0 }"#);
    check(root, false, true);
    write(r#"@charset "UTF-8"; @layer base, theme; @import url(/look.css); body { margin: 0 }"#);
    check(root, false, true);
}

#[test]
fn a_class_literal_cannot_stand_for_a_look_even_in_a_comparison() {
    let dir = looked("HomeTitle", true);
    let root = dir.path();
    projects::edit(root, "src/main.aivl", "title = [", "title =\n  html.look(HomeTitle) == html.class(\"aiv-look-home-title\") -> html.p(\"Same\")\n  _ -> [");
    for action in ["check", "build"] {
        let out = Command::new(projects::KIT).arg(action).current_dir(root).output().unwrap();
        let issue = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && issue.starts_with("H009 · The names that begin with aiv belong to the Kit."), "{issue}");
    }
}

#[test]
fn html_look_accepts_only_the_look_of_the_declared_module() {
    for (value, with_form) in [("Another", true), ("Home", true), ("\"title\"", true), ("HomeTitle", false)] {
        let dir = looked(value, with_form);
        let issue = check(dir.path(), false, false);
        assert!(issue.contains("T001") && issue.contains("contracts/looks/"), "{value}: {issue}");
    }
}

#[test]
fn the_judge_points_to_the_part_with_two_looks() {
    let dir = looked("HomeTitle", true);
    let root = dir.path();
    projects::edit(root, "src/looks.aivl", "HomeTitle", "HomeTitle | SubTitle");
    projects::edit(root, "src/brand.aivl", "[Bold]", "[Bold]\n  SubTitle -> [Padding(1.0)]");
    projects::edit(root, "src/main.aivl", "html.look(HomeTitle)", "html.look(HomeTitle), second");
    projects::edit(root, "src/main.aivl", "|> html.h1", "|> html.h1\nsecond = html.look(SubTitle)");
    for (again, why) in [(false, "two looks, HomeTitle and SubTitle"), (true, "html.look(HomeTitle) twice")] {
        if again {
            projects::edit(root, "src/main.aivl", "SubTitle", "HomeTitle");
        }
        let report: serde_json::Value = serde_json::from_str(&check(root, true, false)).unwrap();
        let findings = report["judged"]["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "{report}");
        let issue = &findings[0];
        assert_eq!(issue["code"], "H015");
        assert_eq!(issue["function"], "main.title");
        assert_eq!(issue["line"], 3);
        let source = fs::read_to_string(root.join("src/main.aivl")).unwrap();
        let line = source.lines().nth(2).unwrap();
        assert_eq!(issue["column"], line.find("html.h1").unwrap() + 1);
        assert!(issue["message"].as_str().unwrap().contains(why), "{issue}");
    }
    projects::edit(root, "src/main.aivl", ", second,", ",");
    projects::edit(root, "src/main.aivl", "main: title", "main: [title, html.p([second, html.text(\"Enrol\")])]");
    check(root, false, true);
}
