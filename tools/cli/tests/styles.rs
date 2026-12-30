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
    String::from_utf8(if success { out.stdout } else { out.stderr }).unwrap()
}

#[test]
fn contrast_includes_unused_looks_and_only_explicit_dark_pairs() {
    let dir = site("Cover | Card | Gallery", r##"dress look = case look
  Cover -> [On(ink), Bold, Row(0.0)]
  Card -> [On(paper), Padding(8.0), Round(4.0)]
  Gallery -> [Grid(least: 8.0, gap: 1.0)]
paper = colors.pair("#ffffff", "#777777")
ink = colors.dark(colors.pair("#000000", "#FFFFFF"), "#111111", "#111111")
"##);
    let root = dir.path();
    let file = root.join("contracts/pages/sitemap.aivf");
    let before = fs::read(&file).unwrap();
    let text = check(root, false, true);
    assert!(text.contains("Contrast · Cover · #FFFFFF on #000000 · 21.00:1"), "{text}");
    assert!(text.contains("Contrast · Cover (dark) · #111111 on #111111 · 1.00:1"), "{text}");
    assert!(text.contains("Contrast · Card · #777777 on #ffffff · 4.48:1"), "{text}");
    let info: serde_json::Value = serde_json::from_str(&check(root, true, true)).unwrap();
    let pairs = info["contrast"].as_array().unwrap();
    assert_eq!(pairs.len(), 3);
    assert_eq!(pairs[0]["ratio"], 21.0);
    assert_eq!(pairs[1]["dark"], true);
    assert_eq!(pairs[2]["look"], "Card");
    assert!((pairs[2]["ratio"].as_f64().unwrap() - 4.478089453577214).abs() < 1e-10);
    assert_eq!(fs::read(file).unwrap(), before);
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
    let dir = site("Card", "dress look!Print = case look\n  Card ->\n    _ = print(\"called\")\n    [Bold]\n");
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
        ("Padding(8.1)", "Give Padding a length"),
        ("Grid(least: 7.9, gap: 0.0)", "Give Grid least a length"),
        ("Round(0.5), Round(0.2)", "Keep only one Round"),
        ("Row(0.0), Grid(least: 12.0, gap: 1.0)", "Keep only one Row or Grid"),
    ] {
        let dir = site("Card", &format!("dress look = case look\n  Card -> [{choices}]\n"));
        let text = check(dir.path(), false, false);
        assert!(text.contains(&format!("H015 · brand.dress · Card · {issue}")), "{text}");
    }
}

#[test]
fn the_generated_sheet_and_its_digest_follow_the_dress() {
    let dir = site("Cover | CardList", r##"dress look = case look
  Cover -> [On(paper), Bold, Padding(1.0), Round(0.25), Row(0.5)]
  CardList -> [Grid(least: 12.0, gap: 1.0)]
paper = colors.pair("#ffffff", "#17324d")
"##);
    let root = dir.path();
    projects::edit(root, "src/main.aivl", "head: look.head", r#"head: [look.head, html.stylesheet("/look.css")]"#);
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
        assert!(page.contains(&format!("href=\"{href}\"")), "{page}");
        assert!(!built("404.html").contains("/look.css"));
        assert_eq!(built("plain/look.css"), original);
        assert!(!root.join("static/look.css").exists());
        (css, page.replace(&href, "/look.css"))
    };
    let (day, first) = build();
    assert_eq!(day, ".aiv-look-cover { background-color: #ffffff; color: #17324d; font-weight: bold; padding: 1rem; border-radius: 0.25rem; display: flex; flex-wrap: wrap; gap: 0.5rem; }\n.aiv-look-card-list { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr)); gap: 1rem; }\n");
    projects::edit(root, "src/brand.aivl", "On(paper)", r##"On(colors.dark(paper, "#17324d", "#ffffff"))"##);
    let (both, second) = build();
    assert_eq!(both, day + "@media (prefers-color-scheme: dark) {\n  .aiv-look-cover { background-color: #17324d; color: #ffffff; }\n}\n");
    assert_eq!(first, second);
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
