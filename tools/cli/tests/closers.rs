//! A bracket that is missing, one too many or of the wrong kind. The Kit corrects it if one
//! place gives a right program, and otherwise says what is open.
mod projects;
use std::{fs, process::Command};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

/// A program whose page is `card`.
fn project(more: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let head = "main!Print = page |> html.render print\npage = Html(lang: \"en\", title: \"T\", head: [], before: [], main: card, after: [])\n";
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), format!("{head}{more}\n")).unwrap();
    projects::modules(
        dir.path(),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console']\ngrants=['Print']\n",
    );
    dir
}

fn kit(command: &str, dir: &TempDir) -> (bool, String) {
    let out = Command::new(KIT)
        .arg(command)
        .arg(dir.path())
        .output()
        .unwrap();
    let text = if out.status.success() {
        out.stdout
    } else {
        out.stderr
    };
    (out.status.success(), String::from_utf8(text).unwrap())
}

/// What `aivk build` leaves after the first two rows.
#[track_caller]
fn built(more: &str) -> String {
    let dir = project(more);
    let (ok, text) = kit("build", &dir);
    assert!(ok, "{more}\n{text}");
    let source = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    source.splitn(3, '\n').nth(2).unwrap().trim_end().to_owned()
}

#[track_caller]
fn refused(more: &str) -> String {
    let (ok, text) = kit("check", &project(more));
    assert!(!ok, "{more}\n{text}");
    text
}

const TOTAL: &str = "card = html.p(f\"$total:d\")\n";

#[test]
fn one_right_place_is_the_correction() {
    let card = "card = [html.h2(\"A\"), html.p(\"b\")] |> html.section";
    for written in [
        // Missing at the end and in the middle, one and two of them.
        "card = html.section([html.h2(\"A\"), html.p(\"b\")",
        "card = html.section([html.h2(\"A\"), html.p(\"b\"",
        "card = html.section([html.h2(\"A\"), html.p(\"b\"])",
        "card = html.section([html.h2(\"A\", html.p(\"b\")])",
        "card = [html.h2(\"A\"), html.p(\"b\") |> html.section",
        // One too many, and the wrong kind or order in one run.
        "card = html.section([html.h2(\"A\"), html.p(\"b\")]))",
        "card = html.section([html.h2(\"A\")), html.p(\"b\")])",
        "card = html.section([html.h2(\"A\"), html.p(\"b\"]))",
        "card = html.section([html.h2(\"A\"), html.p(\"b\"])))",
        "card = html.section([html.h2(\"A\"), html.p(\"b\"))]",
        // The layout of another language.
        "card = html.section([\n  html.h2(\"A\"),\n  html.p(\"b\"\n])",
        "card = html.section([\n  html.h2(\"A\"),\n  html.p(\"b\")\n]",
    ] {
        assert_eq!(built(written), card, "{written}");
    }
    // Two corrections undo each other if the closer stands anywhere else, so that is no answer.
    assert_eq!(
        built("card = [html.id(\"x\"), html.text(name <> \", \" <> name] |> html.p\nname = \"a\""),
        "card = [html.id(\"x\"), html.text(name <> \", \" <> name)] |> html.p\nname = \"a\""
    );
    // Only the types say where the list of the ul ends.
    assert_eq!(
        built("card = html.section([html.ul([html.li(\"x\"), html.li(\"y\"), html.p(\"b\")])"),
        "card =\n  ul = [html.li(\"x\"), html.li(\"y\")] |> html.ul\n  [ul, html.p(\"b\")] |> html.section"
    );
    let more = "sum a b = a + b\ntwice a = a * 2";
    for (written, right) in [
        ("total = 2 * (3 + 4", "total = 2 * (3 + 4)"),
        ("total = sum(1, sum(2, 3)", "total = sum(1, sum(2, 3))"),
        ("total = sum(twice(1, 3)", "total = 1 |> twice sum(3)"),
        (
            "total = size([1, 2, 3)\nsize xs = case xs\n  [] -> 0\n  [_, ..rest -> 1 + size(rest)",
            "total = size([1, 2, 3])\nsize xs = case xs\n  [] -> 0\n  [_, ..rest] -> 1 + size(rest)",
        ),
        (
            "total = case 1\n  1 -> twice(2\n  _ -> sum(1, 2)",
            "total = case 1\n  1 -> twice(2)\n  _ -> sum(1, 2)",
        ),
        (
            "total =\n  one = twice(1\n  sum(one, 2)",
            "total =\n  one = twice(1)\n  sum(one, 2)",
        ),
        // Several rows, each with places of its own.
        (
            "total =\n  one = [1, 2, twice(3) |> size\n  two = [1, 2, 3] |> size twice\n  sum(one, two)\nsize xs = case xs\n  [ -> 0\n  [_, ..rest] -> 1 + size(rest)",
            "total =\n  one = size([1, 2, twice(3)])\n  two = [1, 2, 3] |> size twice\n  sum(one, two)\nsize xs = case xs\n  [] -> 0\n  [_, ..rest] -> 1 + size(rest)",
        ),
    ] {
        assert_eq!(
            built(&format!("{TOTAL}{written}\n{more}")),
            format!("{TOTAL}{right}\n{more}"),
            "{written}"
        );
    }
}

/// Each closer of these rows goes once, and comes back at its place or is refused. It never
/// becomes another program. The same over the two example sites, for the evidence of the book:
/// 455 mistakes, 450 of them corrected to the source and 5 refused.
#[test]
fn a_closer_that_goes_comes_back_or_is_refused() {
    let rows = "card = [title, asks(Ok(\"a\")), html.p([html.br, html.em(\"b\")])] |> html.section\ntitle = \"#a\", \"A\" |> html.a html.h2\nasks note = case note\n  Ok(text) -> html.img(\"#a\", Alt(text), [])\n  Error(_) -> html.div([])";
    let left = built(rows);
    let (mut quoted, mut back, mut all) = (false, 0, 0);
    for (at, c) in rows.char_indices() {
        quoted ^= c == '"';
        if quoted || !")]".contains(c) {
            continue;
        }
        all += 1;
        let dir = project(&format!("{}{}", &rows[..at], &rows[at + 1..]));
        let (ok, text) = kit("build", &dir);
        if ok {
            let source = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
            assert!(source.ends_with(&format!("\n{left}\n")), "{at}\n{source}");
            back += 1;
        } else {
            assert!(
                text.starts_with("P003 · ") && text.contains("still open"),
                "{at}\n{text}"
            );
        }
    }
    println!("{back} of {all} come back");
    assert!(back + 2 >= all, "{back} of {all}");
}

/// An object of JSON closes in the same way.
#[test]
fn an_object_gets_its_brace() {
    let dir = project("card = html.br\nshown = #{x: 1, nested: #{y: 2}");
    projects::fill(dir.path(), "modules/main", &["imports+=aiv/json"]);
    let (ok, text) = kit("build", &dir);
    assert!(ok, "{text}");
    let source = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    assert!(
        source.ends_with("\nshown = #{x: 1, nested: #{y: 2}}\n"),
        "{source}"
    );
}

/// Each of several equations is decided by itself.
#[test]
fn a_fault_in_another_equation_decides_nothing() {
    let left = built(
        "card = [title, html.p(\"b\") |> html.section\ntitle = html.h2(words(\"A\")\nwords text = text <> (\"!\" <> \"?\"",
    );
    assert_eq!(
        left,
        "card = [title, html.p(\"b\")] |> html.section\ntitle = \"A\" |> words html.h2\nwords text = text <> (\"!\" <> \"?\")"
    );
    // The error of another equation stays, and so does the one behind the bracket.
    let text = refused("card = html.section([html.h2(\"A\"), other\nother = html.p(missing)");
    assert!(
        text.contains("missing does not exist") && !text.contains("P003"),
        "{text}"
    );
}

#[test]
fn several_right_places_are_shown() {
    let text = refused("card = html.section([html.div([html.h2(\"A\"), html.p(\"b\")])");
    let (message, _) = text.split_once("\n  Run").unwrap();
    assert_eq!(
        message,
        "P003 · card ends, and [ at 3:21 and html.section( at 3:20 are still open. Their closers are missing.
    With )] after \"A\" at 3:43, write card = [html.div(html.h2(\"A\")), html.p(\"b\")] |> html.section
    With )] after \"b\" at 3:56, write card = [html.h2(\"A\"), html.p(\"b\")] |> html.div html.section"
    );
    assert!(text.contains("src/main.aivl:3:21"), "{text}");
    let text = refused(&format!(
        "{TOTAL}total = twice((3 + 1) * 2\ntwice a = a * 2"
    ));
    assert!(
        text.contains("write total = twice((3 + 1)) * 2\n")
            && text.contains("write total = twice((3 + 1) * 2)\n"),
        "{text}"
    );
}

#[test]
fn a_refusal_says_what_is_open() {
    for (written, says, at) in [
        // Two runs are wrong, so more than one bracket stands in a wrong place.
        (
            "card = html.p([html.text(\"a\"), html.br)], \"b\"]",
            "[ at 3:15 is still open where ) at 3:39 stands, and ] closes it. Around it, html.p( at 3:14 is open too.",
            "3:15",
        ),
        (
            "card = html.p(\"a\")) <> (\"b\"",
            ") at 3:19 closes nothing. All that opens before it is closed.",
            "3:19",
        ),
        (
            "card = both(html.br)\nboth one =\n  two = (one\n  three = ((one, one\n  html.p([two, three])",
            "Row 5 ends, and ( at 5:9 is still open. Its closer is missing.",
            "5:9",
        ),
        // One is missing in each of two rows.
        (
            "card = html.p(words)\nwords =\n  one = loud(\"a\"\n  loud(one\nloud a = a <> \"!\"",
            "words ends, and loud( at 6:7 and loud( at 5:13 are still open. Their closers are missing.",
            "6:7",
        ),
    ] {
        let text = refused(written);
        assert!(
            text.starts_with(&format!("P003 · {says}\n"))
                && text.contains(&format!("src/main.aivl:{at}\n")),
            "{written}\n{text}"
        );
    }
}

/// The search has a limit, so a long equation costs no more than its message.
#[test]
fn a_long_equation_is_refused_at_once() {
    let all: Vec<_> = (0..40_000).map(|n| n.to_string()).collect();
    let start = std::time::Instant::now();
    let text = refused(&format!(
        "{TOTAL}total = first([{})\nfirst xs = case xs\n  [] -> 0\n  [x, .._] -> x",
        all.join(", ")
    ));
    assert!(
        text.starts_with("P003 · [ at 4:15 is still open where ) at 4:"),
        "{}",
        &text[..300.min(text.len())]
    );
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
