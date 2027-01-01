//! Offline checks for project-aware cards and discovery.
mod projects;
use std::{fs, path::Path, process::Command};

#[track_caller]
fn kit(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn topic_examples_remain_complete_worker_modules() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n");
    for sample in ["--array", "--batch", "--worker"] {
        fs::write(root.join("src/main.aivl"), kit(root, &["teach", sample])).unwrap();
        kit(root, &["check", "--json"]);
    }
}

#[test]
fn lessons_and_discovery_use_the_checked_program() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    assert!(kit(root, &["teach", "--syntax"]).contains("size n Int"));
    assert!(kit(root, &["teach", "--bind"]).contains("s = \"Aiv\" |> print"));
    assert!(kit(root, &["teach", "--pipe"]).contains("sum label print"));
    let deploy = kit(root, &["teach", "--error", "P407"]);
    assert!(deploy.contains("retry deployment") && deploy.contains("incompatible storage"), "{deploy}");
    let lessons = kit(
        root,
        &[
            "teach",
            "--parameter",
            "--effect",
            "--returns",
            "--privacy",
            "--service",
            "--starter",
            "--array",
        ],
    );
    for expected in [
        "x String",
        "print(s)",
        "privacy.deny refuses",
        "aivk new app --web",
        "raw |> json.items sum(0)",
    ] {
        assert!(lessons.contains(expected), "{lessons}");
    }
    for old in [
        "x:String",
        "~p(s)",
        "privacy.deny()",
        "edition",
        "next:domain.Item",
    ] {
        assert!(!lessons.contains(old), "{lessons}");
    }
    kit(root, &["new", "app"]);
    let app = root.join("app");
    // The last rows of this lesson are a program.
    let dict = kit(root, &["teach", "--dict"]);
    let (_, program) = dict.split_once("beside it.\n").unwrap();
    let grants = "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/dict']\n";
    let own = root.join("counted");
    fs::create_dir_all(own.join("src")).unwrap();
    projects::modules(&own, &grants);
    fs::write(
        own.join("src/main.aivl"),
        program.trim_end().to_owned() + "\n",
    )
    .unwrap();
    assert!(kit(&own, &["check"]).starts_with("OK · 1 module · 3 functions"));
    // So are the equations of this one, from the first to the last.
    let html = kit(root, &["teach", "--html"]);
    let program = html.split_once("and after.\n").unwrap().1.split_once("An element").unwrap().0;
    let own = root.join("page");
    fs::create_dir_all(own.join("src")).unwrap();
    projects::modules(&own, &grants.replace("aiv/dict", "aiv/html"));
    fs::write(own.join("src/main.aivl"), program).unwrap();
    assert!(kit(&own, &["check"]).starts_with("OK · 1 module · 3 functions"));
    // The icon of this one stands in a page, and its rule in the stylesheet.
    let design = kit(root, &["teach", "--design"]);
    let line = |start: &str| design.lines().find(|line| line.starts_with(start)).unwrap();
    let own = root.join("icon");
    fs::create_dir_all(own.join("src")).unwrap();
    fs::create_dir_all(own.join("static")).unwrap();
    projects::modules(&own, &grants.replace("aiv/dict", "aiv/html"));
    let page = "main = page |> html.render\npage = Html(lang: \"en\", title: \"T\", head: html.stylesheet(\"/site.css\"), before: [], main: [html.h1(\"A\"), html.p(icon)], after: [])\n";
    fs::write(own.join("src/main.aivl"), format!("{page}{}\n", line("icon ="))).unwrap();
    fs::write(own.join("static/site.css"), line(".icon")).unwrap();
    assert!(kit(&own, &["check"]).starts_with("OK · 1 module · 3 functions"));
    // And this one is a whole site, with the command that fills its contract.
    let pages = kit(root, &["teach", "--pages"]);
    let line = |start: &str| pages.lines().find(|line| line.starts_with(start)).unwrap();
    let (_, view) = pages.split_once("view which").unwrap();
    let view = view.split_once("It gives").unwrap().0;
    let more = "home = frame(\"Home\")\npost slug = case slug\n  \"first\" -> Ok(frame(slug))\n  _ -> Error(Nil)\ntasks sort page = frame(f\"$page:d\" <> sorted(sort))\nsorted sort = case sort\n  Due -> \"due\"\n  Name -> \"name\"\nposts = [Post(\"first\")]\nlost = frame(\"Lost\")\nsorry = frame(\"Later\")\nframe title = Html(lang: \"en\", title: title, head: [], before: [], main: html.a(Post(\"first\"), \"First\"), after: [])\n";
    let site = root.join("site");
    fs::create_dir_all(site.join("src")).unwrap();
    fs::write(site.join("src/sitemap.aivl"), format!("{}\n{}\n", line("Page ="), line("Sort ="))).unwrap();
    fs::write(site.join("src/site.aivl"), format!("view which{view}{more}")).unwrap();
    projects::modules(&site, "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view','posts','lost','sorry']\nimports=['aiv/html','sitemap']\ncalls=[]\n");
    projects::command(&site, line("aivk form"));
    assert!(kit(&site, &["build"]).ends_with(" · 2 pages · 404.html · 0 other files\nTasks · No file, because its address has a state, and a host of files does not read one.\n"));
    // The lesson on acts is about a service, so its form and its commands stand in one.
    let acts = kit(root, &["teach", "--acts"]);
    assert!(acts.contains(r#"html.reset("Clear") restores the initial values."#));
    let line = |start: &str| acts.lines().find(|line| line.starts_with(start)).unwrap();
    kit(root, &["new", "service", "--web"]);
    let service = root.join("service");
    let write = |name: &str, text: String| fs::write(service.join(format!("src/{name}.aivl")), text).unwrap();
    write("asks", line("Act =").to_owned() + "\n");
    write("sitemap", "Page = One(key task.Key) | Numbered(number Int)\n".into());
    // The equations stand there as they are, and the words of say are the names in its line.
    let (_, done) = acts.split_once("\ndone act key page").unwrap();
    let done = done.split_once("\nsay trouble page = case trouble has the words for ").unwrap();
    let names = done.1.split_once(" (no answer came)").unwrap().0;
    let names = names.split([',', ' ', '(']).filter(|word| word.starts_with(char::is_uppercase));
    let words: String = names.map(|name| format!("  {name} -> \"{name}\"\n")).collect();
    let more = "view which = case which\n  One(_) -> page(html.a(Numbered(1), \"The number\"))\n  Numbered(_) -> page(html.a(One(task.key(\"1\")), \"The task\"))\nrename = html.form(Rename(key: task.key(\"1\"), title: \"\"), renaming)\npage part = Html(lang: \"en\", title: \"Task\", head: [], before: [], main: [html.h1(\"Task\"), part], after: [])\n";
    write("site", format!("{more}{}\ndone act key page{}\nsay trouble page = case trouble\n{words}", line("renaming _ title"), done.0));
    for form in ["asks exports=none imports=domain,aiv/store/task", "sitemap exports=none imports=aiv/store/task", "site exports=view,done,refused,say imports=aiv/html,aiv/store/task,asks,sitemap"] {
        projects::command(&service, &format!("aivk form modules/{form}"));
    }
    projects::command(&service, "aivk form pages/sitemap view=site.view One.path=/desk/{key}/ Numbered.path=/number/{number}/");
    projects::command(&service, line("aivk form"));
    assert!(kit(&service, &["check"]).starts_with("OK · 5 modules"));
    // The field of the lesson on design stands in the same form.
    let words = design.lines().find(|line| line.starts_with("words field")).unwrap();
    let site = fs::read_to_string(service.join("src/site.aivl")).unwrap();
    let site = site.replace("[ui.input(title", "[words(title").replace("head: []", "head: html.stylesheet(\"/site.css\")");
    write("site", format!("{site}{words}\n"));
    fs::create_dir_all(service.join("static")).unwrap();
    fs::write(service.join("static/site.css"), ".name, .error { display: block }\n").unwrap();
    let checked = kit(&service, &["check"]);
    assert!(checked.starts_with("OK · 5 modules"), "{checked}");
    // The lesson on several kinds is a whole service with its commands and its sources.
    let kinds = kit(root, &["teach", "--kinds"]);
    kit(root, &["new", "several", "--web"]);
    let several = root.join("several");
    for folder in ["src", "contracts"] {
        fs::remove_dir_all(several.join(folder)).unwrap();
        fs::create_dir(several.join(folder)).unwrap();
    }
    let config = fs::read_to_string(several.join("aiv.toml")).unwrap();
    fs::write(several.join("aiv.toml"), config.replacen("entry = \"task\"", "entry = \"shop\"", 1)).unwrap();
    for part in kinds.split("\nsrc/").skip(1) {
        let (file, text) = part.split_once('\n').unwrap();
        let text = text.split("\nA role counts").next().unwrap();
        fs::write(several.join("src").join(file), format!("{text}\n")).unwrap();
    }
    for line in kinds.lines().filter(|line| line.starts_with("aivk form")) {
        projects::command(&several, line);
    }
    assert!(kit(&several, &["check"]).starts_with("OK · 4 modules"));
    // The cases of this lesson hold for the service of the repository, beside its own.
    let cases = kit(root, &["teach", "--cases"]);
    let (_, taught) = cases.split_once("holds each one:\n").unwrap();
    let taught = taught.split_once("A view gets").unwrap().0;
    let desk = projects::example("desk");
    fs::write(desk.path().join("src/taught.aivl"), taught).unwrap();
    let form = cases.split_once("aivk form modules/cases ").unwrap().1.split_once(". A build").unwrap().0;
    projects::command(desk.path(), &format!("aivk form modules/taught {form}"));
    let judged = kit(desk.path(), &["judge"]);
    assert!(judged.contains(" · 22 cases · "), "{judged}");
    // They stand as the Kit writes them.
    assert!(!kit(desk.path(), &["build"]).contains("Corrected"));
    // Every function of the module is in one of the four lessons.
    let html = format!("{html}{design}{acts}{cases}");
    let context: serde_json::Value = serde_json::from_str(&kit(&own, &["context", "main", "--json"])).unwrap();
    for name in context["available"].as_object().unwrap().keys().filter_map(|name| name.strip_prefix("aiv/html.")) {
        assert!(html.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|word| word == name), "{name}");
    }
    fs::write(
        app.join("src/main.aivl"),
        "main!Print = print(ready)\nready = greet(\"Ana\")\ngreet name String = name\n",
    )
    .unwrap();
    let card = kit(&app, &["teach", "main.main"]);
    assert!(
        card.contains("print(String)->String") && card.contains("ready->String"),
        "{card}"
    );
    assert!(!card.contains("ready()") && !card.contains('~'), "{card}");
    assert!(card.contains("f\"$0 $1:d\""), "{card}");
    let full = kit(&app, &["teach", "main.main", "--reference"]);
    assert!(
        full.starts_with("# Aiv · Kit") && full.contains("print(String)->String"),
        "{full}"
    );
    let functions = kit(&app, &["discover", "main.main", "--all"]);
    assert!(functions.contains("ready->String"), "{functions}");
    assert!(
        functions.contains("print(String)->String!Print"),
        "{functions}"
    );
    projects::fill(&app, "modules/main", &["exports+=greet"]);
    let card = kit(&app, &["teach", "main.greet"]);
    assert!(card.contains("greet name String->String"), "{card}");
    assert!(card.contains("f\"$0 $1:d\""), "{card}");
}
