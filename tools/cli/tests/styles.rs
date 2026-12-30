//! A project chooses its own looks and describes them with the values of the Kit.
mod projects;
use std::process::Command;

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
