//! Menus and dialogs in a browser. Aiv renders each page, including the cases of
//! `examples/desk` and the styled popover button in a copy of `examples/styled`.
use super::{Browser, LISTEN, SCRIPT, Site, Tab, html, projects, reply, see};
use std::{
    fs,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// More cases for the copy of the example. Each has a page as its text.
const SHOWN: &str = r#"
printed page = Html(lang: "en", title: "", head: [], before: [], main: html.p(html.render(page)), after: [])
barge = found("Barge", Open, Ok(""))
printed_two = html.expect(printed(two_tasks), ["main"])
printed_three = html.expect(printed(listed([barge, boat, shed], Error(Nil))), ["main"])
printed_done = html.expect(printed(html.after_done(listed([found("Boat", Done, Ok("")), shed], Error(Nil)), site.done(finish, "Boat", page))), ["main"])
printed_refused = html.expect(printed(html.after_refused(two_tasks, finish, site.refused(finish, Ok("bad_transition"), page))), ["main"])
"#;

/// The pages with these names, with the script of the Kit in each, as the host adds it.
fn printed<const N: usize>(names: [&str; N]) -> [String; N] {
    changed(names, ("", ""))
}

/// The same after this change of the view.
fn changed<const N: usize>(names: [&str; N], (from, to): (&str, &str)) -> [String; N] {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("desk");
    let copy = Command::new("cp")
        .args(["-R", "../../examples/desk"])
        .arg(root)
        .status();
    assert!(copy.unwrap().success());
    let view = fs::read_to_string(root.join("src/site.aivl")).unwrap();
    assert!(!view.contains("html.id"), "The Kit writes the ids");
    assert!(view.contains(from), "{from}");
    if !from.is_empty() {
        fs::write(root.join("src/site.aivl"), view.replace(from, to)).unwrap();
    }
    let cases = root.join("src/cases.aivl");
    fs::write(&cases, fs::read_to_string(&cases).unwrap() + SHOWN).unwrap();
    names.map(|name| {
        let name = format!("cases.printed_{name}");
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["judge", "--tree", "--page", &name])
            .arg(root)
            .output()
            .unwrap();
        let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        let page = text
            .lines()
            .find_map(|line| line.trim_start().strip_prefix("text "));
        let page = page.unwrap_or_else(|| panic!("{text}"));
        page.replace("</head>", &format!("{SCRIPT}</head>"))
    })
}

const MENU: &str = "document.querySelector('li button')";
const FINISH: &str = "document.querySelector('li [popover] > button')";
/// What is open, from the outside in, and the words of what has the focus.
const OPEN: &str = "[...document.querySelectorAll(':popover-open, dialog:modal')].map(one => \
    one.getAttribute('aria-label')).join(' > ') + ' | ' + document.activeElement.textContent";

fn starts(tab: &Tab, site: &Site) {
    tab.open(&site.at("/desk/"));
    assert_eq!(tab.js(OPEN).as_str().unwrap().split(" | ").next(), Some(""));
    tab.js(&format!("{MENU}.focus()"));
}

/// A keyboard opens and closes both, and the focus goes back to where it came from.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_keyboard_opens_and_closes_the_menu_and_the_dialog_of_the_desk() {
    let [two] = printed(["two"]);
    let browser = Browser::start();
    // As the page is, without any script, and as a browser that does not know `commandfor`.
    let still = two.replace(SCRIPT, "");
    let older = still
        .replace(" commandfor=", " data-was=")
        .replace(" closedby=", " data-by=");
    for (page, modal) in [(two, true), (still, true), (older, false)] {
        let site = Site::start(move |_| html(page.clone()));
        let tab = browser.tab(LISTEN);
        starts(&tab, &site);
        let press = |key: &str, open: &str| {
            tab.press(key);
            assert_eq!(tab.js(OPEN), open, "{key}");
        };
        press("Enter", "More about Boat | More about Boat");
        press("Tab", "More about Boat | Change it");
        press("Tab", "More about Boat | Finish this task");
        // Its own button closes it, and so does this key.
        for key in ["Enter", "Escape"] {
            press("Enter", "More about Boat > Finish this task | Not yet");
            assert_eq!(
                tab.js("document.querySelector('dialog').matches(':modal')"),
                modal
            );
            if modal {
                press(key, "More about Boat | Finish this task");
            } else {
                // A popover in another one gives the focus back to nothing.
                tab.press(key);
                assert!(
                    tab.js(OPEN)
                        .as_str()
                        .unwrap()
                        .starts_with("More about Boat | ")
                );
                tab.js(&format!("{FINISH}.focus()"));
            }
        }
        tab.press("Escape");
        assert_eq!(tab.js(OPEN), " | More about Boat");
        assert_eq!(site.count("POST", "/desk/"), 0);
    }
}

/// An open dialog stays with its task when a row comes in front of it. It stays for a refusal,
/// with the words in it, and closes with its menu once the task is finished.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn the_dialog_of_the_desk_stays_with_its_task_and_closes_after_the_act() {
    let [two, three, done, refused] = printed(["two", "three", "done", "refused"]);
    let (sent, asked) = (Mutex::new(Vec::new()), AtomicUsize::new(0));
    let site = Site::start(move |request| {
        if request.method == "GET" {
            // The first page, the one after somebody else has added a task, and the last one.
            let pages = [&two, &three, &done];
            return html(pages[asked.fetch_add(1, Ordering::Relaxed).min(2)].clone());
        }
        let mut sent = sent.lock().unwrap();
        sent.push(request.body.clone());
        match sent.len() {
            2 => {
                let mut reply = html(refused.clone());
                reply.status = 422;
                reply
            }
            _ => see("/desk/"),
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    starts(&tab, &site);
    let open = "More about Boat > Finish this task";
    tab.js(&format!("{MENU}.click(), {FINISH}.click()"));
    // Another form of the page, as when somebody has it open twice.
    tab.js("document.querySelector('main > form').requestSubmit()");
    tab.wait("document.querySelectorAll('li').length === 3 && !navigation.transition");
    assert!(
        tab.js(OPEN)
            .as_str()
            .unwrap()
            .starts_with(&format!("{open} | "))
    );
    let words = "document.querySelector('dialog:modal').textContent";
    assert!(
        tab.js(words)
            .as_str()
            .unwrap()
            .contains("nobody can change Boat.")
    );

    let finish = "document.querySelector('dialog:modal form button').click()";
    tab.js(finish);
    tab.wait(&format!(
        "{words}.includes('This task is done') && !navigation.transition"
    ));
    let why = "This task is done, so nobody can change it.";
    assert_eq!(tab.js(OPEN), format!("{open} | {why}"));

    tab.js(finish);
    tab.wait("document.querySelector('[role=status]') && !navigation.transition");
    assert_eq!(tab.js(OPEN), " | Finished.");
    assert!(tab.same_document());
    let bodies: Vec<_> = site
        .asked()
        .into_iter()
        .filter(|one| one.method == "POST")
        .collect();
    assert!(bodies[1].body.contains("key=Boat") && bodies[2].body.contains("key=Boat"));
}

/// Every dialog begins with the same act here. The button of the second task still asks about
/// that one, and not about the first.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn each_button_of_the_desk_opens_the_dialog_of_its_own_task() {
    let add = "html.button(Add(title: \"Report\", effort: 1, status: Open, notes: Ok(\"\")), \"Add the report\")";
    let [page] = changed(
        ["three"],
        (
            "[warning, html.close",
            &format!("[warning, {add}, html.close"),
        ),
    );
    let site = Site::start(move |request| match request.method.as_str() {
        "GET" => html(page.clone()),
        _ => see("/desk/"),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    for (at, task) in ["Barge", "Boat"].into_iter().enumerate() {
        tab.open(&site.at("/desk/"));
        let row = format!("document.querySelectorAll('li')[{at}]");
        tab.js(&format!("{row}.querySelector('button').click(), {row}.querySelector('[popover] > button').click()"));
        let words = tab.js("document.querySelector('dialog:modal').textContent");
        let says = format!("nobody can change {task}.");
        assert!(words.as_str().unwrap().contains(&says), "{words}");
        tab.js("[...document.querySelectorAll('dialog:modal button')].find(one => one.textContent === 'Finish it').click()");
        site.wait_for("POST", "/desk/", at + 1);
    }
    let sent = site.asked().into_iter().filter(|one| one.method == "POST");
    let keys: Vec<_> = sent.map(|one| one.body.contains("key=Barge")).collect();
    assert_eq!(keys, [true, false]);
}

/// A menu that does the same in every row, and says something of its own in each.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn each_button_of_the_desk_shows_the_text_of_its_own_task() {
    let add = "html.button(Add(title: \"Report\", effort: 1, status: Open, notes: Ok(\"\")), \"Add the report\")";
    let same = format!(
        "choices found task.Found = [html.p(\"About \" <> found.value.title), {add}]\nunused found task.Found = case"
    );
    let [page] = changed(["three"], ("choices found task.Found = case", &same));
    let site = Site::start(move |_| html(page.clone()));
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/desk/"));
    for (at, task) in ["Barge", "Boat", "Shed"].into_iter().enumerate() {
        tab.js(&format!(
            "document.querySelectorAll('li')[{at}].querySelector('button').click()"
        ));
        let shown =
            tab.js("[...document.querySelectorAll(':popover-open p')].map(one => one.textContent)");
        assert_eq!(shown, serde_json::json!([format!("About {task}")]));
    }
}

/// Without the script a refusal is a new page, and nobody has to open the menu again to read it.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_refusal_shows_what_was_open_without_the_script_too() {
    let [refused] = printed(["refused"]);
    let page = refused.replace(SCRIPT, "");
    let site = Site::start(move |_| html(page.clone()));
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/desk/"));
    let seen = "[...document.querySelectorAll('li [role=group], dialog, [role=alert]')].map(one => one.checkVisibility())";
    // The menu and the dialog of the first task, the words in it, and the menu of the second.
    assert_eq!(tab.js(seen), serde_json::json!([true, true, true, false]));
    assert_eq!(
        tab.js("document.activeElement.getAttribute('role')"),
        "alert"
    );
}

/// Each part takes a class of its own, so a design reaches all of them.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_design_reaches_the_button_the_menu_and_what_closes_it() {
    let dir = tempfile::tempdir().unwrap();
    projects::modules(
        dir.path(),
        "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console','aiv/html']\ngrants=['Print']\n",
    );
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::create_dir_all(dir.path().join("static")).unwrap();
    let style = ".dots { color: rgb(1, 2, 3) } .menu { margin: 0; inset: auto; position-area: bottom span-right } .shut { color: rgb(4, 5, 6) } .sure::backdrop { background: rgb(7, 8, 9) }";
    fs::write(dir.path().join("static/site.css"), style).unwrap();
    let source = r#"main!Print = page |> html.render print
page = Html(lang: "en", title: "T", head: [html.stylesheet("/site.css")], before: [], main: [html.h1("T"), menu, sure], after: [])
menu =
  more = [html.class("dots"), html.text("More")] |> html.summary
  shut = [html.class("shut"), html.text("Close")] |> html.close
  more, [html.class("menu"), html.p("Text"), shut] |> html.popover
sure = html.summary("Delete"), [html.class("sure"), html.close("Keep it")] |> html.dialog
"#;
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    let kit = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let page = kit(&["run", "."]);
    let site = Site::start(move |request| match request.path.starts_with("/site.css") {
        true => reply(200, "text/css", style),
        false => html(page.clone()),
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/"));
    tab.click(".dots");
    let color = |of: &str, part: &str, what: &str| {
        tab.js(&format!(
            "getComputedStyle(document.querySelector('{of}'), '{part}').{what}"
        ))
    };
    assert_eq!(color(".dots", "", "color"), "rgb(1, 2, 3)");
    assert_eq!(color(".shut", "", "color"), "rgb(4, 5, 6)");
    // Right under its button, without a name for an anchor.
    let under = "(() => { const [a, b] = ['.dots', '.menu'].map(one => document.querySelector(one).getBoundingClientRect()); return Math.abs(a.bottom - b.top) < 1 && Math.abs(a.left - b.left) < 1; })()";
    assert_eq!(tab.js(under), true);
    tab.click(".shut");
    assert_eq!(
        tab.js("document.querySelector('.menu').matches(':popover-open')"),
        false
    );
    tab.js("[...document.querySelectorAll('button')].find(one => one.textContent === 'Delete').click()");
    assert_eq!(
        color(".sure", "::backdrop", "backgroundColor"),
        "rgb(7, 8, 9)"
    );
}

/// A browser gives buttons their own font. An Action uses the font of the frame.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn an_action_link_and_button_have_the_same_font_and_line_up() {
    let dir = projects::example("styled");
    projects::edit(
        dir.path(),
        "src/main.aivl",
        r#"  back = html.a(Home, "All workshops")"#,
        r#"  link = Home, [look.style(Action(Ink)), html.text("All workshops")] |> html.a
  more = [look.style(Action(Ink)), html.text("Hours")] |> html.summary
  hours = html.popover(more, html.p("Open until five."))
  back = [look.style(Row), link, hours] |> html.div"#,
    );
    let out = Command::new(projects::KIT)
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let built = dir.path().join("build/main");
    let page = fs::read(built.join("books/index.html")).unwrap();
    let style = fs::read(built.join("plain/look.css")).unwrap();
    let site = Site::start(move |request| {
        if request.path.starts_with("/plain/look.css") {
            reply(200, "text/css", style.clone())
        } else {
            html(page.clone())
        }
    });
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/books/"));
    let controls = tab.js("['a', 'button'].map(tag => {
        const control = document.querySelector('.plain-row > ' + tag + '.plain-action');
        const {fontFamily, fontSize, fontWeight, lineHeight} = getComputedStyle(control);
        const {top, height} = control.getBoundingClientRect();
        return {fontFamily, fontSize, fontWeight, lineHeight, top, height};
    })");
    assert!(controls[0]["height"].as_f64().unwrap() > 0.0);
    assert_eq!(controls[0], controls[1]);
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_generated_look_gives_the_button_the_font_of_the_link() {
    let dir = projects::example("styled");
    let root = dir.path();
    projects::write(root, "src/looks.aivl", "Look = Invite\n");
    projects::write(
        root,
        "src/brand.aivl",
        "dress look = case look\n  Invite -> [Bold]\n",
    );
    projects::fill(root, "modules/looks", &["exports=none"]);
    projects::fill(
        root,
        "modules/brand",
        &["exports=dress", "imports=looks,aiv/style"],
    );
    projects::fill(root, "looks/looks", &["dress=brand.dress"]);
    projects::fill(root, "modules/main", &["imports+=looks"]);
    projects::edit(
        root,
        "src/main.aivl",
        "head: look.head",
        r#"head: [look.head, html.stylesheet("/look.css")]"#,
    );
    projects::edit(
        root,
        "src/main.aivl",
        r#"  back = html.a(Home, "All workshops")"#,
        r#"  link = Home, [html.look(Invite), html.text("All workshops")] |> html.a
  more = [html.look(Invite), html.text("Hours")] |> html.summary
  hours = html.popover(more, html.p("Open until five."))
  place = html.popover(html.summary("Address"), html.p("River Street"))
  back = [link, hours, place] |> html.div"#,
    );
    let out = Command::new(projects::KIT)
        .arg("build")
        .arg(root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let built = root.join("build/main");
    let page = fs::read(built.join("books/index.html")).unwrap();
    let plain = fs::read(built.join("plain/look.css")).unwrap();
    let looks = fs::read(built.join("look.css")).unwrap();
    let site = Site::start(
        move |request| match request.path.split('?').next().unwrap() {
            "/plain/look.css" => reply(200, "text/css", plain.clone()),
            "/look.css" => reply(200, "text/css", looks.clone()),
            _ => html(page.clone()),
        },
    );
    let browser = Browser::start();
    let tab = browser.tab(LISTEN);
    tab.open(&site.at("/books/"));
    let fonts = tab.js(r#"(() => {
        const font = selector => {
            const {fontFamily, fontSize, fontWeight} = getComputedStyle(document.querySelector(selector));
            return {fontFamily, fontSize, fontWeight};
        };
        const link = font('a.aiv-look-invite');
        const button = font('button.aiv-look-invite');
        const other = font('button:not(.aiv-look-invite)');
        document.querySelector('link[href^="/look.css"]').sheet.disabled = true;
        return {link, button, other, original: font('button:not(.aiv-look-invite)')};
    })()"#);
    assert_eq!(fonts["button"], fonts["link"]);
    assert_eq!(fonts["button"]["fontWeight"], "700");
    assert_eq!(fonts["other"], fonts["original"]);
}
