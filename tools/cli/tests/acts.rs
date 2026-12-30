//! A form is made of a value of `Act` or `Page`, and its function gets the fields. The types
//! refuse a control that does not fit, and the Kit what only the act and the function show
//! together. What a submission becomes is in tools/cli/src/pages/tests.rs.
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

const ACTS: &str = "Act = Rename(key String, title String) | Delete(key String) | Book(size Size, seats Int, on Day, insured Bool, note Result(String, Nil), tags List(Tag)) | Assign(key String, person Person, due Result(Day, Nil)) | Close
Size = Small | ExtraLarge
Tag = Red | Blue
Person = Person(String)
";
const PAGES: &str = "Page = Home | Tasks(sort Sort, words String, team Result(String, Nil)) | Task(key String)
Sort = Due | Name
";
const SITE: &str = r#"view page = case page
  Home -> frame([BODY])
  Tasks(sort, words, team) -> frame(html.form(Tasks(sort, words, team), searching))
  Task(key) -> frame(key)
searching _ words _ = [ui.input(words, "Search", []), html.submit("Search")]
lost = frame("Nothing here")
done act _ _ = case act
  Close -> html.go(Home)
  Rename(..) -> tasks
  Delete(_) -> tasks
  Book(..) -> tasks
  Assign(..) -> tasks
tasks = html.go(Tasks(sort: Due, words: "", team: Error(Nil)))
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Look at the page as it is now."
  SentBefore -> "You have sent this form before."
  Unknown -> "Nobody knows whether it was saved."
frame body = Html(lang: "en", title: "T", head: [], before: [], main: body, after: [])
"#;

/// A program that prints its first page, with this in the main element, and more equations.
fn project(body: &str, more: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let main = "main!Print = Home |> site.view html.render print\n";
    for (name, text) in [("asks", ACTS), ("sitemap", PAGES), ("main", main)] {
        fs::write(root.join(format!("src/{name}.aivl")), text).unwrap();
    }
    fs::write(root.join("src/site.aivl"), SITE.replace("BODY", body) + more).unwrap();
    projects::modules(
        root,
        "entry='main'\n[modules.asks]\nexports=[]\nimports=['aiv/day']\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view','lost','say','done']\nimports=['aiv/html','aiv/day','asks','sitemap']\ncalls=[]\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console','site','sitemap']\ncalls=['site.view']\ngrants=['Print']\n",
    );
    projects::fill(
        root,
        "pages/sitemap",
        &[
            "view=site.view",
            "missing=site.lost",
            "Home.path=/",
            "Tasks.path=/tasks",
            "Tasks.state=sort Due, words \"\", team none",
            "Task.path=/tasks/{key}",
        ],
    );
    projects::fill(root, "acts/asks", &["done=site.done", "say=site.say"]);
    dir
}

fn asked(args: &[&str], root: &Path) -> (bool, String) {
    let out = Command::new(KIT).args(args).current_dir(root).output().unwrap();
    let text = if out.status.success() { out.stdout } else { out.stderr };
    (out.status.success(), String::from_utf8(text).unwrap())
}

/// The main element of the first page.
#[track_caller]
fn rendered(body: &str, more: &str) -> String {
    let (ok, text) = asked(&["run"], project(body, more).path());
    assert!(ok, "{body}\n{text}");
    let (_, text) = text.split_once("<main>").unwrap();
    text.split_once("</main>").unwrap().0.to_owned()
}

/// The first line of a refusal.
#[track_caller]
fn refused(body: &str, more: &str) -> String {
    let (ok, text) = asked(&["check"], project(body, more).path());
    assert!(!ok, "{body}\n{text}");
    text.lines().next().unwrap().to_owned()
}

/// The service that `aivk new` writes, with a site whose first page has this in its main
/// element. Its other page reads a task.
fn service(body: &str, more: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("shop");
    let (ok, text) = asked(&["new", "shop", "--web"], dir.path());
    assert!(ok, "{text}");
    fs::write(root.join("src/asks.aivl"), "Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Add(title String, status Status, effort Int, notes String) | Find(number Int)\n").unwrap();
    fs::write(root.join("src/sitemap.aivl"), "Page = Home | One(key task.Key)\n").unwrap();
    fs::write(root.join("src/site.aivl"), SERVICE.replace("BODY", body) + more).unwrap();
    projects::fill(&root, "web/tasks", &["list=true", "owned=5"]);
    projects::fill(&root, "modules/asks", &["exports=none", "imports=domain,aiv/store/task"]);
    projects::fill(&root, "modules/sitemap", &["exports=none", "imports=aiv/store/task"]);
    projects::fill(&root, "modules/site", &["exports=view,done,refused,say,lost,enter", "imports=aiv/html,aiv/store/task,asks,domain,sitemap", "grants=Read<task>"]);
    projects::fill(&root, "pages/sitemap", &["view=site.view", "missing=site.lost", "sign_in=site.enter", "Home.path=/", "One.path=/desk/{key}/"]);
    projects::fill(&root, "acts/asks", &["done=site.done", "refused=site.refused", "say=site.say", "Rename.does=task.change", "Finish.does=task.change", "Add.does=task.create"]);
    dir
}

const SERVICE: &str = r#"view page!Read<task> = case page
  Home -> Ok(frame([html.h1("Tasks"), BODY]))
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
one found task.Found = [html.h1("Task"), html.button(Finish(key: found.key, status: Done), "Finish")] |> frame
enter _ = lost
done act key _ = case act
  Rename(..) -> html.done(One(task.key(key)), "Renamed.")
  Finish(..) -> html.done(Home, "Finished.")
  Add(..) -> html.done(One(task.key(key)), "Added.")
  Find(_) -> html.go(Home)
refused act _ _ = case act
  Add(effort:, ..) if effort <= 0 -> html.wrong("effort", "At least one hour.")
  _ -> html.refused("That is not allowed.")
lost = frame([html.h1("Nothing here"), html.a(Home, "The start")])
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Look at the page as it is now."
  SentBefore -> "You have sent this form before."
  Unknown -> "Nobody knows whether it was saved."
frame main = Html(lang: "en", title: "Tasks", head: [], before: [], main, after: [])
"#;

/// A form for everybody, because its act changes nothing. Without it nobody could go on from the
/// first page.
const FIND: &str = "html.form(Find(_), finding)";
const FINDING: &str = "finding number = [ui.number(number, \"Number\", []), html.submit(\"Find\")]\n";

const RENAMING: &str = "renaming _ title = [ui.input(title, \"Title\", []), html.submit(\"Rename\")]\n";

fn hidden(name: &str, value: &str) -> String {
    format!("<input type=\"hidden\" name=\"{name}\" value=\"{value}\" autocomplete=\"off\">")
}

#[test]
fn a_form_writes_what_its_act_has() {
    // A fixed value is hidden, and a control starts with its value.
    let text = rendered("html.div([html.id(\"t-1\"), html.form(Rename(key: \"a&b\", title: \"Paint\"), renaming)])", RENAMING);
    let id = "t-1-rename";
    assert_eq!(
        text,
        format!(
            "<div id=\"t-1\"><form method=\"post\" id=\"{id}\">{}{}<div><label for=\"{id}-title\">Title</label><input type=\"text\" id=\"{id}-title\" name=\"title\" aria-required=\"true\" value=\"Paint\"></div><button>Rename</button></form></div>",
            hidden("Act", &format!("rename {id}")),
            hidden("key", "a&amp;b"),
        )
    );
}

/// Two fields whose types only their values say. On Erlang each needs a variable of its own.
#[test]
fn each_control_gets_its_own_field() {
    let booking = "booking size seats on insured note tags = [ui.select(size, \"Cabin\", [html.option(Small, \"Small\"), html.option(ExtraLarge, \"Large\")], []), ui.number(seats, \"Seats\", html.hint(\"At most 8\")), ui.date(on, \"Day\", []), ui.checkbox(insured, \"With insurance\", []), ui.textarea(note, \"Note\", html.placeholder(\"No \\\"nuts\\\"\")), ui.checkboxes(tags, \"Tags\", [html.choice(Red, \"Red\"), html.choice(Blue, \"Blue\")], []), html.submit(\"Book\")]\n";
    let act = "html.form(Book(size: ExtraLarge, seats: 3, on: Day(year: 2026, month: 3, day: 4), insured: True, note: Error(Nil), tags: [Blue]), booking)";
    let text = rendered(act, booking);
    for part in [
        "<select id=\"book-size\" name=\"size\" aria-required=\"true\"><option value=\"small\">Small</option><option value=\"extra-large\" selected=\"\">Large</option></select>",
        "<small id=\"book-seats-hint\">At most 8</small><input type=\"text\" id=\"book-seats\" name=\"seats\" aria-required=\"true\" aria-describedby=\"book-seats-hint\" value=\"3\" inputmode=\"numeric\">",
        "<input type=\"date\" id=\"book-on\" name=\"on\" aria-required=\"true\" value=\"2026-03-04\">",
        "<input type=\"checkbox\" id=\"book-insured\" name=\"insured\" value=\"true\" checked=\"\"><label for=\"book-insured\">With insurance</label>",
        "<textarea id=\"book-note\" name=\"note\" placeholder=\"No &quot;nuts&quot;\">\n</textarea>",
        "<fieldset aria-label=\"Tags\" id=\"book-tags\"><span>Tags</span><div><label><input type=\"checkbox\" name=\"tags\" value=\"red\"> Red</label></div><div><label><input type=\"checkbox\" name=\"tags\" value=\"blue\" checked=\"\"> Blue</label></div></fieldset>",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    // Without values nothing is chosen, and a select says so.
    let text = rendered("html.form(Book(size: _, seats: _, on: _, insured: _, note: _, tags: _), booking)", booking);
    for part in ["<option value=\"\"></option><option value=\"small\">", "name=\"seats\" aria-required=\"true\" aria-describedby=\"book-seats-hint\" value=\"\"", "type=\"date\" id=\"book-on\" name=\"on\" aria-required=\"true\" value=\"\""] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains("checked") && !text.contains("selected"), "{text}");
    // Further values follow the fields, and a type around one value has the controls of it.
    let assigning = "assigning _ person due people = [ui.select(person, \"Person\", map(people, one), []), ui.date(due, \"Due\", []), html.submit(\"Assign\")]\none name = html.option(name, name)\n";
    let text = rendered("html.form(Assign(key: \"1\", person: Person(\"Bo\"), due: Ok(Day(year: 2026, month: 12, day: 31))), assigning([\"Ada\", \"Bo\"]))", assigning);
    assert!(text.contains("<option value=\"Ada\">Ada</option><option value=\"Bo\" selected=\"\">Bo</option>"), "{text}");
    assert!(text.contains("name=\"due\" value=\"2026-12-31\""), "{text}");
}

#[test]
fn a_search_is_a_form_of_a_page() {
    let search = "finding _ words _ = [ui.input(words, \"Search\", html.placeholder(\"A word\")), html.submit([html.label(\"Go and find\"), html.disabled(False), html.text(\"Go\")])]\n";
    let text = rendered("html.form(Tasks(sort: Name, words: \"a b\", team: Ok(\"x\")), finding)", search);
    assert_eq!(
        text,
        format!(
            "<form action=\"/tasks/\" id=\"tasks\">{}{}<div><label for=\"tasks-words\">Search</label><input type=\"text\" id=\"tasks-words\" name=\"words\" value=\"a b\" placeholder=\"A word\"></div><button aria-label=\"Go and find\">Go</button></form>",
            hidden("sort", "name"),
            hidden("team", "x"),
        )
    );
    // A value at its start is no part of an address.
    let text = rendered("html.form(Tasks(sort: Due, words: \"\", team: Error(Nil)), finding)", search);
    assert!(!text.contains("hidden"), "{text}");
}

/// The two that the parameter of `Html` was for, each with what to write.
#[test]
fn only_an_act_stands_in_a_button() {
    let says = refused("html.button(Home, \"Start\")", "");
    assert!(says.starts_with("T001 · ") && says.contains("Home is a page, and a button asks an act. Write a link, as html.a(Home, [...])."), "{says}");
    let says = refused("html.button(Small, \"Small\")", "");
    assert!(says.starts_with("T001 · ") && says.contains("an act of the program") && says.contains("contracts/acts/"), "{says}");
    let says = refused("html.button(\"Delete\", \"Delete\")", "");
    assert!(says.starts_with("T001 · ") && says.contains("an act of the program"), "{says}");
    // An act that changes nothing is a link, also behind a function of the program.
    for (body, more) in [("html.button(Close, \"Close\")", ""), ("remove(Close, \"Close\")", "remove act label = html.button(act, label)\n")] {
        let says = refused(body, more);
        assert!(says.starts_with("H012 · Close changes nothing") && says.contains("html.a("), "{says}");
    }
}

/// What a button says of itself. Of an act that nobody can ask now, the page has only the words.
#[test]
fn a_button_is_on_or_off_or_out_of_use() {
    let add = |state: &str| format!("html.button(Add(title: \"One\", status: Open, effort: 1, notes: \"-\"), [{state}, html.text(\"Add\")])");
    let shown = |state: &str| {
        let page = |name: &str, main: &str| format!("{name} = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1(\"T\"), {main}], after: [])\n");
        let more = page("sample", &add(state)) + &page("printed", "html.p(html.render(sample))");
        let dir = service("html.p(\"-\")", &more);
        let ask = |page: &str| asked(&["judge", "--tree", "--page", page], &dir.path().join("shop")).1;
        let text = ask("site.printed");
        let html = text.lines().find_map(|line| line.trim_start().strip_prefix("text ")).unwrap_or_else(|| panic!("{text}"));
        let form = html.split_once("</h1>").unwrap().1.split_once("</main>").unwrap().0;
        // The place that only the judge writes.
        let (before, place) = form.split_once(" class=\"aiv-part:").unwrap();
        let form = before.to_owned() + place.split_once('"').unwrap().1;
        let tree = ask("site.sample");
        let lines = tree.split_once("  form\n").unwrap().1.lines().take_while(|line| line.starts_with("   "));
        (form, lines.map(str::trim).collect::<Vec<_>>().join(", "))
    };
    let (form, lines) = shown("html.pressed(True), html.disabled(False)");
    assert!(form.contains("name=\"title\" value=\"One\"") && form.ends_with("<button aria-pressed=\"true\">Add</button></form>"), "{form}");
    assert_eq!(lines, "button Add, pressed");
    let (form, lines) = shown("html.pressed(False)");
    assert!(form.ends_with("<button aria-pressed=\"false\">Add</button></form>"), "{form}");
    assert_eq!(lines, "button Add");
    let (form, lines) = shown("html.disabled(True)");
    assert_eq!((&*form, &*lines), ("<form method=\"post\"><button disabled=\"\">Add</button></form>", "button Add, disabled"));
}

#[test]
fn a_control_gives_the_type_of_its_field() {
    let seats = "html.form(Book(size: Small, seats: 1, on: _, insured: False, note: Error(Nil), tags: []), booking)";
    let form = |control: &str| format!("booking size seats on _ _ _ = [ui.radios(size, \"Cabin\", [html.choice(Small, \"Small\")], []), {control}, ui.date(on, \"Day\", []), html.submit(\"Book\")]\n");
    // One control takes the same values, so the Kit knows which one was meant.
    let text = rendered(seats, &form("ui.input(seats, \"Seats\", [])"));
    assert!(text.contains("name=\"seats\""), "{text}");
    // The settings can be left out.
    rendered(seats, &form("ui.number(seats, \"Seats\")"));
    let says = refused("html.form(Rename(key: \"1\", title: \"\"), renaming)", "renaming _ title = [ui.checkbox(title, \"Title\", []), html.submit(\"Go\")]\n");
    assert!(says.starts_with("T001 · title is of type String, and ui.checkbox gives a Bool. Write ui.input, ui.textarea, "), "{says}");
    let says = refused(seats, &form("ui.number(seats, \"Seats\", [])").replace("ui.radios(size, \"Cabin\", [html.choice(Small, \"Small\")], [])", "ui.input(size, \"Cabin\", [])"));
    assert!(says.contains("size is of type Size") && says.contains("[html.option(") && says.contains("ui.radios(size, \"...\", [html.choice("), "{says}");
}

/// A form starts a chain with its act written out, also with a value that is still missing. A
/// button and a sign-in take what the stage before gives.
#[test]
fn a_form_is_a_stage() {
    let more = "renaming _ title = [ui.input(title, \"Title\", []), html.submit(\"Go\")]\nact key = Delete(key)\n";
    let nested = rendered("html.section(html.form(Rename(key: \"1\", title: _), renaming))", more);
    let asks = "Rename(key: \"1\", title: _), renaming |> html.form";
    for row in [format!("{asks} html.section"), "[html.form(Rename(key: \"1\", title: _), renaming)] |> html.section".into()] {
        assert_eq!(rendered("card", &format!("{more}card = {row}\n")), nested, "{row}");
    }
    // The checks of an act see it in a chain too. This program does nothing with it.
    for row in ["Delete(\"1\"), \"Delete\" |> html.button html.section", "\"1\" |> Delete html.button(\"Delete\") html.section"] {
        let says = refused("card", &format!("{more}card = {row}\n"));
        assert!(says.starts_with("H012 · Delete changes nothing"), "{row}\n{says}");
    }
    let text = rendered("card", &format!("{more}card = \"1\" |> act html.button(\"Delete\") html.section\n"));
    assert!(text.starts_with("<section><form") && text.contains("Delete</button>"), "{text}");
    // One stage is a call, and the build writes it so. The act stays where the form reads it.
    let dir = project("card", &format!("{more}card = {asks}\n"));
    let (ok, text) = asked(&["build"], dir.path());
    assert!(ok, "{text}");
    let source = fs::read_to_string(dir.path().join("src/site.aivl")).unwrap();
    assert!(source.ends_with("card = html.form(Rename(key: \"1\", title: _), renaming)\n"), "{source}");
    let says = refused("card", &format!("{more}card = \"1\" |> act html.form(renaming)\n"));
    assert!(says.contains("html.form needs its act or its page written out here"), "{says}");
    // A field that is missing is named, and not the ones that a person fills in.
    let says = refused("card", &format!("{more}card = Rename(key: _), renaming |> html.form html.section\n"));
    assert!(says.contains("title"), "{says}");
}

#[test]
fn a_form_and_its_function_fit_together() {
    let form = "html.form(Rename(key: \"1\", title: _), renaming)";
    let submit = "html.submit(\"Go\")";
    let input = "ui.input(title, \"Title\", [])";
    for (body, more, says) in [
        (form, format!("renaming _ heading = [ui.input(heading, \"Title\", []), {submit}]\n"), "The second parameter of renaming gets the field title of Rename, and it is called heading. The fields come in this order: key, title. Write renaming _ title = ..."),
        (form, format!("renaming title = [{input}, {submit}]\n"), "renaming takes 1 value, and html.form gives it the 2 fields of Rename. The order of the fields is key, title. key has no parameter. Write its name in its place, or _ if nobody changes it, as in renaming _ title = ..."),
        (form, format!("renaming _ title people = [{input}, {submit}]\n"), "people is no field of Rename. Take it out, or give its value behind the function, as in renaming(people)."),
        ("html.form(Rename(key: \"1\", title: _), renaming(3))", format!("renaming _ title = [{input}, {submit}]\n"), "renaming takes 2 values, and html.form gives it the 2 fields of Rename and then 1 further value. The order of the fields is key, title. A further value has no parameter. Write renaming _ title more = ..."),
        // Another form uses the function too, so its head can be meant.
        (&format!("{form}, {form}"), format!("renaming title _ = [{input}, {submit}]\n"), "The first parameter of renaming gets the field key of Rename, and it is called title. The fields come in this order: key, title. Write renaming _ title = ..."),
        (form, format!("renaming _ _ = [{submit}]\n"), "Nothing gives title a value."),
        (form, format!("renaming _ title = [{submit}]\n"), "renaming gets title and makes no control of it."),
        ("html.form(Task(_), going)", format!("going key = [ui.input(key, \"Key\", []), {submit}]\n"), "key stands in the path of Task"),
        ("html.form(Tasks(sort: Due, words: \"\", team: _), going)", format!("going _ _ team = [ui.input(team, \"Team\", []), {submit}]\n"), "Make team a String"),
    ] {
        let line = refused(body, &more);
        assert!(line.starts_with("H012 · ") && line.contains(says), "{line}");
    }
    for (body, says) in [
        ("html.form(Rename(key: \"1\", title: _))", "html.form takes what it asks and the name of a function"),
        ("html.form(act, renaming)", "written out here"),
        ("html.form(Rename(key: \"1\"), renaming)", "Missing title."),
        ("html.form(Rename(key: \"1\", title: _), [])", "the name of a function"),
    ] {
        let line = refused(body, &format!("{RENAMING}act = Delete(\"1\")\n"));
        assert!(line.contains(says), "{line}");
    }
}

/// The names say which field each control means, so the build puts them in their order.
#[test]
fn the_build_puts_the_parameters_of_a_form_in_order() {
    let form = "html.form(Assign(key: \"1\", person: Person(\"a\"), due: _), assigning([\"a\"]))";
    let body = "= [ui.select(person, \"Person\", map(people, choice), []), ui.date(due, \"Due\", []), html.submit(\"Go\")]\nchoice name String = html.option(name, name)\n";
    let dir = project(form, &format!("assigning due _ person people {body}"));
    let (ok, text) = asked(&["build"], dir.path());
    assert!(ok, "{text}");
    let left = fs::read_to_string(dir.path().join("src/site.aivl")).unwrap();
    assert!(left.contains("\nassigning _ person due people = ["), "{left}");
    assert!(asked(&["run"], dir.path()).1.contains("name=\"due\""));
}

/// The Kit says Page and Done of types that aiv/html hides. A program without a page can have
/// types with these names, and they are its own.
#[test]
fn a_hidden_type_takes_no_name_from_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/domain.aivl"), "Page(title String)\nDone(at Int)\n").unwrap();
    projects::modules(root, "entry='main'\n[modules.domain]\nexports=[]\n[modules.main]\nexports=['main']\nimports=['aiv/console','domain']\ncalls=[]\ngrants=['Print']\n");
    for ty in ["Page(\"a\")", "Done(1)"] {
        fs::write(root.join("src/main.aivl"), format!("main!Print = print({ty})\n")).unwrap();
        let (ok, text) = asked(&["check"], root);
        let name = ty.split('(').next().unwrap();
        assert!(!ok && text.starts_with(&format!("T001 · Expected String and found {name}.")), "{text}");
    }
}

/// Every store has a Key, so a source always says whose. The build writes it if only one can
/// be meant.
#[test]
fn a_type_of_a_store_has_its_name_in_front() {
    let dir = service("html.p(\"-\")", "");
    let root = &dir.path().join("shop");
    let read = |name: &str| fs::read_to_string(root.join(format!("src/{name}.aivl"))).unwrap();
    let write = |name: &str, text: &str| fs::write(root.join(format!("src/{name}.aivl")), text).unwrap();
    let (asks, sitemap) = (read("asks"), read("sitemap"));
    assert!(asks.contains("key task.Key") && sitemap.contains("key task.Key"));
    let built = || {
        let (ok, text) = asked(&["build"], root);
        assert!(ok, "{text}");
        text
    };
    built();
    assert_eq!((read("asks"), read("sitemap")), (asks.clone(), sitemap.clone()));
    write("asks", &asks.replace("task.Key", "Key"));
    write("sitemap", &sitemap.replace("task.Key", "Key"));
    let said = built();
    assert!(said.contains("Corrected src/asks.aivl · 1 line") && said.contains("Corrected src/sitemap.aivl · 1 line"), "{said}");
    assert_eq!((read("asks"), read("sitemap")), (asks.clone(), sitemap.clone()));
    // A second store changes no source, and only its name says which one a type means.
    projects::fill(root, "modules/asks", &["imports=domain,aiv/store/task,aiv/store/users"]);
    built();
    assert_eq!(read("asks"), asks);
    write("asks", &asks.replacen("task.Key", "Key", 1));
    let (ok, text) = asked(&["check"], root);
    assert!(!ok && text.starts_with("P008 · aiv/store/task and aiv/store/users declare Key. Write task.Key or users.Key."), "{text}");
    // A type of the application with the same name is another type.
    write("asks", &asks.replace("task.Key, status", "Key, status"));
    let domain = read("domain");
    write("domain", &format!("{domain}Key = Main | Spare\n"));
    let (ok, text) = asked(&["check"], root);
    assert!(!ok && text.contains("Finish"), "{text}");
    assert!(!text.contains("P008"), "{text}");
}

/// A view reads a record and offers acts on it, and no text of the Kit has a name that no
/// source can write.
#[test]
fn a_view_offers_acts_on_the_record_that_it_reads() {
    let dir = service("html.p(\"-\")", "");
    let root = &dir.path().join("shop");
    let site = root.join("src/site.aivl");
    let text = fs::read_to_string(&site).unwrap();
    let button = "html.button(Finish(key: found.key, status: Done), \"Finish\")";
    let form = "html.form(Rename(key: found.key, title: found.value.title), renaming)";
    fs::write(&site, text.replace(button, form) + RENAMING).unwrap();
    let (ok, text) = asked(&["inspect"], root);
    assert!(ok && text.contains("  One · Rename\n"), "{text}");
    let types = asked(&["context", "site", "--types"], root).1;
    for line in ["aiv/store/task.Found(key task.Key, version Int, value task.Shown)", "aiv/store/task.Listed(items List(task.Found), next Result(String, Nil))", "opaque aiv/store/task.Key", "status Status", "site.view  fn(Page) -> Result(Html, Nil)", "aiv/html.go  fn(Page) -> Done", "aiv/html.button  fn(Act, List(Node)) -> Node"] {
        assert!(types.contains(line), "{line}\n{types}");
    }
    // The page that asks for a key gets the one that somebody wanted, and the judge gives it one.
    projects::edit(root, "src/site.aivl", "enter _ = lost", "enter _ = frame(html.p(\"Sign in\"))");
    let text = asked(&["judge", "--page", "site.enter"], root).1;
    assert!(text.starts_with("Y002 · The page has no html.h1.") && text.contains(" · site.enter\n"), "{text}");
    // What a store has depends on the program, so the message names the command for this one.
    projects::edit(root, "src/site.aivl", "task.get(key)", "task.fetch(key)");
    let text = asked(&["check"], root).1;
    assert!(text.contains("aiv/store/task has no fetch.") && text.contains(" aivk context site --types prints what it has."), "{text}");
    projects::edit(root, "src/site.aivl", "task.fetch(key)", "task.get(key)");
    let calls = asked(&["describe", "site.one"], root).1;
    assert!(calls.contains("Calls aiv/html.form,") && !calls.contains("aiv/$form") && !calls.contains("aiv/pages"), "{calls}");
}

/// A form of a record carries the version that the person saw. So its page reads the record,
/// and nobody chooses in the form which record it is.
#[test]
fn a_form_of_a_record_needs_its_version() {
    let finish = "html.button(Finish(key: task.key(\"1\"), status: Done), \"Finish\")";
    let naming = |fields: &str, control: &str| (format!("html.form(Rename({fields}), naming)"), format!("naming key title = [{control}ui.input(title, \"Title\", []), html.submit(\"Go\")]\n"));
    let (typed, control) = naming("key: _, title: _", "ui.select(key, \"Task\", [html.option(task.key(\"1\"), \"One\")], []), ");
    let (changed, _) = naming("key: task.key(\"1\"), title: _", "");
    for (body, more, says) in [
        (finish.to_owned(), "", "H012 · The page Home offers Finish, which changes a task, and site.view reads none for it. The form has to know which version the person saw. Read the record with task.get(key) or task.list(after), and take key from it, as in Finish(key: found.key, ...)."),
        (typed, control.as_str(), "key says which task Rename changes, so nobody can fill it in. Give each task a form or a button of its own, as in Rename(key: found.key, ...), and write _ for key in naming."),
        (changed, control.as_str(), "key says which task Rename changes, so nobody can fill it in."),
    ] {
        let (ok, text) = asked(&["check"], &service(&body, more).path().join("shop"));
        let line = text.lines().next().unwrap();
        assert!(!ok && line.starts_with("H012 · ") && line.contains(says), "{text}");
    }
    // A new record has no version, so any page may offer one.
    let adding = "html.button(Add(title: \"New\", status: Open, effort: 1, notes: \"-\"), \"Add\")";
    let (ok, text) = asked(&["check"], &service(&format!("{adding}, {FIND}"), FINDING).path().join("shop"));
    assert!(ok, "{text}");
}

#[test]
fn a_form_stands_where_a_browser_leaves_it() {
    let form = "html.form(Rename(key: \"1\", title: _), renaming)";
    let button = "html.button(Delete(\"1\"), \"Delete\")";
    let inside = |part: &str| format!("renaming _ title = [ui.input(title, \"Title\", []), {part}]\n");
    for (body, more, says) in [
        (form, inside(button), "html.button is a form of its own"),
        (form, inside(&form.replace("renaming", "other")), "html.form cannot stand inside html.form, however deep."),
        ("html.submit(\"Go\")", String::new(), "html.submit goes in html.form only, in the list that its function gives. To ask something by itself"),
        ("html.form_error", String::new(), "html.form_error goes in html.form only"),
        (form, inside("html.page_message"), "html.page_message cannot stand inside html.form"),
        (form, inside("html.p(html.form_error)"), "html.p cannot hold html.form_error"),
        ("html.a(Home, html.button(Delete(\"1\"), \"Delete\"))", String::new(), "html.button cannot stand inside html.a, however deep."),
        ("html.button(Delete(\"1\"), html.a(Home, \"Home\"))", String::new(), "html.a cannot stand inside html.button, however deep."),
        ("html.p(html.button(Delete(\"1\"), \"Delete\"))", String::new(), "html.p cannot hold html.button."),
    ] {
        let more = format!("{more}other _ title = [ui.input(title, \"Title\", [])]\n");
        let line = refused(body, &more);
        assert!(line.starts_with("T001 · ") && line.contains(says), "{line}");
    }
}

#[test]
fn every_trouble_has_its_words() {
    let dir = project("", "");
    let root = dir.path();
    let whole = fs::read_to_string(root.join("src/site.aivl")).unwrap();
    let write = |text: String| {
        fs::write(root.join("src/site.aivl"), text).unwrap();
        let (ok, text) = asked(&["check"], root);
        assert!(!ok, "{text}");
        text
    };
    let row = "  Unknown -> \"Nobody knows whether it was saved.\"\n";
    let text = write(whole.replace(row, ""));
    assert!(text.contains("This case lacks rows. Add") && text.contains("Unknown -> ?"), "{text}");
    let text = write(whole.replace(row, "  _ -> \"Something went wrong.\"\n"));
    assert!(text.starts_with("H012 · This row also takes Unknown, so nobody has said what a person reads then. Write a row for each of them in its place.\n"), "{text}");
    let rows = whole.split_once("  Stale ->").unwrap().1.split_once("frame body").unwrap().0;
    let text = write(whole.replace(&format!("  Stale ->{rows}"), "  Unknown -> \"Nobody knows.\"\n  other -> also(other)\nalso _ = \"Wrong.\"\n"));
    assert!(text.starts_with("H012 · This row also takes Stale and SentBefore, so"), "{text}");
    let text = write(whole.replace("say trouble _ = case trouble\n", "say _ _ = \"Wrong.\"\nother trouble = case trouble\n"));
    assert!(text.starts_with("H012 · site.say says the same for Empty, NoNumber, NoDay, NoChoice, Stale, SentBefore and Unknown. Write say trouble page = case trouble with a row for each of them.\n"), "{text}");
    let text = write(whole.replace("say trouble _ = case trouble", "say trouble = case trouble"));
    assert!(text.starts_with("H006 · site.say has the words for what goes wrong in a form, so it takes a Trouble and the page with the form, gives a String and has no effects, as say trouble page = case trouble with a row for each of them.\n"), "{text}");
    // A page without an address of its own gets no submission.
    let text = write(whole.replace("lost = frame(\"Nothing here\")", "lost = frame(html.form(Rename(key: \"1\", title: _), renaming))\nrenaming _ title = [ui.input(title, \"Title\", []), html.submit(\"Go\")]"));
    assert!(text.starts_with("H012 · site.lost is what a person sees at an address that leads to no page, and site.lost asks Rename there."), "{text}");
    for (field, when) in [("failed", "when a view fails"), ("sign_in", "who has to sign in first")] {
        // Somebody who signs in asked for a page, and nobody did when a view fails.
        projects::fill(root, "pages/sitemap", &["missing=none"]);
        if field == "sign_in" {
            projects::fill(root, "pages/sitemap", &["sign_in=site.lost"]);
            let text = asked(&["check"], root).1;
            assert!(text.starts_with("H006 · site.lost is what a person sees who has to sign in first, so it takes the page that they asked for and gives an Html, as lost page = Html(...).\n"), "{text}");
            projects::edit(root, "src/site.aivl", "lost = frame(", "lost _ = frame(");
        }
        projects::fill(root, "pages/sitemap", &[&format!("{field}=site.lost")]);
        let text = asked(&["check"], root).1;
        assert!(text.starts_with(&format!("H012 · site.lost is what a person sees {when}, and ")), "{text}");
        projects::fill(root, "pages/sitemap", &[&format!("{field}=none")]);
    }
}

/// Each act has its own row, so a new one cannot say what another one says. The function with
/// the refusals gets a reason of the rule, and may have a row for the rest.
#[test]
fn every_act_has_its_own_row() {
    let dir = service(FIND, FINDING);
    let root = &dir.path().join("shop");
    let site = fs::read_to_string(root.join("src/site.aivl")).unwrap();
    let says = |from: &str, to: &str| {
        assert!(site.contains(from), "{from}");
        fs::write(root.join("src/site.aivl"), site.replacen(from, to, 1)).unwrap();
        asked(&["check"], root).1
    };
    let add = "  Add(..) -> html.done(One(task.key(key)), \"Added.\")\n  Find(_) -> html.go(Home)\n";
    for (from, to, wanted) in [
        (add, "  Find(_) -> html.go(Home)\n  _ -> html.done(Home, \"Saved.\")\n", "H012 · This row also takes Add, so nobody has said what a person reads then. Write a row for each act in its place.\n"),
        // A row for some values of an act leaves the others to the last one.
        (add, "  Add(title: \"\", ..) -> html.done(Home, \"Emptied.\")\n  Find(number) if number > 3 -> html.go(Home)\n  _ -> html.done(Home, \"Saved.\")\n", "H012 · This row also takes Add and Find, so"),
        ("done act key _ = case act\n", "done act key _ = named(act, key)\nnamed act key = case act\n", "OK · "),
        ("done act key _ = case act\n", "done act key = case act\n", "H006 · site.done says where a person goes after an act, so it takes an Act, the key of the record as a String and the page with the form, gives an html.Done and changes nothing, as done act key page = case act with a row for each act.\n"),
        ("done act key _ = case act\n", "done _ _ _ = html.done(Home, \"Saved.\")\nother act key = case act\n", "H012 · "),
        // The contract says that the last value is a page, so nobody writes its type.
        ("done act key _ = case act\n  Rename(..) -> html.done(One(task.key(key)), \"Renamed.\")\n  Finish(..) -> html.done(Home, ", "done act key page = case act\n  Rename(..) -> html.done(One(task.key(key)), \"Renamed.\")\n  Finish(..) -> html.done(page, ", "OK · "),
        ("refused act _ _ = case act\n", "refused act = case act\n", "H006 · site.refused has the words for an act that the service refuses, so it takes an Act, the text of the Reject of the rule as a Result(String, Nil) and the page with the form, gives an html.Refusal and changes nothing, as refused act why page = case act.\n"),
        ("refused act _ _ = case act\n", "refused act why page = case act, why, page\n  Add(..), Ok(text), Home -> html.wrong(\"title\", text)\n  _, _, _ -> other(act)\nother act = case act\n", "OK · "),
    ] {
        let text = says(from, to);
        assert!(text.starts_with(wanted), "{to}\n{text}");
    }
}

/// Each way in which the contract, the acts and the two functions can disagree.
#[test]
fn an_act_is_an_operation_of_the_service() {
    let dir = service(FIND, FINDING);
    let root = &dir.path().join("shop");
    let check = || asked(&["check"], root);
    assert!(check().0, "{}", check().1);
    let line = || check().1.lines().next().unwrap().to_owned();
    for (given, says) in [
        ("Rename.does=task.rename", "Rename.does · The service does no task.rename. It does task.change, task.create."),
        ("Rename.does=task.create", "task.create has no field key, so key of Rename would be lost."),
        ("Find.does=task.change", "task.change needs the field key task.Key in Find"),
        ("refused=none", "The service can refuse Rename, and nothing says what a person reads then."),
    ] {
        projects::fill(root, "acts/asks", &[given]);
        let line = line();
        assert!(line.starts_with("H006 · contracts/acts/asks.aivf · ") && line.contains(says), "{line}");
        match given.starts_with("Find") {
            true => projects::command(root, "aivk form acts/asks.Find --remove"),
            false => projects::fill(root, "acts/asks", &["Rename.does=task.change", "refused=site.refused"]),
        }
    }
    projects::command(root, "aivk form acts/asks.Rename --remove");
    let says = line();
    assert!(says.starts_with("H012 · site.done says that Rename changed something, and nothing says what it does. Its fields fit task.change: aivk form acts/asks Rename.does=task.change."), "{says}");
    projects::fill(root, "acts/asks", &["Rename.does=task.change"]);
    projects::fill(root, "web/tasks", &["list=false", "owned=none"]);
    let says = line();
    assert!(says.ends_with("The service does no task.create. It does task.change. Let each person create some with owned in the form of contracts/web, as aivk form web/tasks list=true owned=100."), "{says}");
    projects::fill(root, "web/tasks", &["list=true", "owned=5"]);
    for (file, from, to, says) in [
        ("site", "html.wrong(\"effort\"", "html.wrong(\"size\"", "H012 · Add has no field size, so its form has no control for these words. It has title, status, effort, notes."),
        ("site", "html.done(Home, \"Finished.\")", "html.go(Home)", "H012 · Finish does something in the service, so say what happened"),
        ("site", "html.done(Home, \"Finished.\")", "html.done(Home, \"\")", "T001 · html.done needs words that a person reads."),
        ("site", "html.done(Home, \"Finished.\")", "html.done(\"https://example.org\", \"Finished.\")", "T001 · Expected Page and found String. Write a page of the program"),
        ("site", "-> html.refused(\"That is not allowed.\")", "-> html.done(Home, \"Saved.\")", "T001 · Expected Refusal and found Done. Write html.refused(text) or html.wrong(field, text)."),
        ("site", "  Finish(..) -> html.done(Home, \"Finished.\")\n", "", "T001 · This case lacks rows. Add"),
        // A text of the record that may stay empty, and one that is no text.
        ("asks", "effort Int, notes String)", "effort Int, notes Result(String, Nil))", "OK · 5 modules"),
        ("asks", "effort Int, notes String)", "effort Result(Int, Nil), notes String)", "T001 · "),
        ("asks", "Finish(key task.Key, status Status)", "Finish(key task.Key, status Status, tag Result(String, Nil))", "P009 · Write each field of Finish"),
    ] {
        let path = root.join(format!("src/{file}.aivl"));
        let old = fs::read_to_string(&path).unwrap();
        assert!(old.contains(from), "{from}");
        fs::write(&path, old.replacen(from, to, 1)).unwrap();
        let line = line();
        assert!(line.starts_with(says), "{line}");
        fs::write(&path, old).unwrap();
    }
}

/// No record keeps a day yet. The refusal stands at the field in the source of its author, and not
/// in the module that the Kit writes for the store.
#[test]
fn a_day_in_a_record_is_refused_at_its_field() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("desk");
    assert!(Command::new("cp").args(["-R", "../../examples/desk"]).arg(root).status().unwrap().success());
    let edit = |file: &str, from: &str, to: &str| {
        let path = root.join(file);
        let old = fs::read_to_string(&path).unwrap();
        assert!(old.contains(from), "{from}");
        fs::write(&path, old.replacen(from, to, 1)).unwrap();
    };
    // Its cases write a task without a day.
    fs::remove_file(root.join("src/cases.aivl")).unwrap();
    fs::remove_file(root.join("contracts/modules/cases.aivf")).unwrap();
    edit("src/domain.aivl", "notes String)", "notes String, due Day)");
    edit("src/asks.aivl", "Finish(key", "Move(key task.Key, due Day) | Finish(key");
    edit("src/site.aivl", "  Finish(..) ->", "  Move(..) -> html.done(page, \"Moved.\")\n  Finish(..) ->");
    for (form, value) in [("modules/domain", "imports+=aiv/day"), ("modules/asks", "imports+=aiv/day"), ("access/task", "due=member"), ("acts/asks", "Move.does=task.change")] {
        projects::fill(root, form, &[value]);
    }
    let (ok, text) = asked(&["check"], root);
    let says = "T001 · due of Task is a Day, and a record keeps none yet. Write due String in Task and Move, and the day as text, as in \"2026-12-31\". Its control is ui.input.\n  src/domain.aivl:2:";
    assert!(!ok && text.starts_with(says), "{text}");

    // Whoever changes only the record reads the rest at the act.
    edit("src/domain.aivl", "due Day", "due String");
    edit("src/asks.aivl", "notes Result(String, Nil))", "notes Result(String, Nil), due String)");
    edit("src/site.aivl", "notes: _), adding)", "notes: _, due: \"2026-12-31\"), adding)");
    edit("src/site.aivl", "adding title effort _ notes =", "adding title effort _ notes _ =");
    let (ok, text) = asked(&["check"], root);
    let says = "H006 · contracts/acts/asks.aivf · Move.does · due of Move is of type Day, and task.change takes it as String.";
    assert!(!ok && text.starts_with(says), "{text}");
}

/// The records inside another one. An act names the kind of record and carries both keys.
#[test]
fn an_act_changes_a_record_inside_another() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("shop");
    assert!(asked(&["new", "shop", "--records"], dir.path()).0);
    let site = SERVICE.replace("BODY", "html.p(\"-\")");
    let (_, rest) = site.split_once("lost = ").unwrap();
    let own = r#"view page!Read<project> = case page
  Home -> Ok(frame(html.h1("Projects")))
  One(key) -> case project.get(key)
    Ok(found) -> Ok(frame([html.h1("Project"), html.form(Create(project: found.key, title: _), adding), html.form(Close(key: found.key, closes_at: 3), closing)]))
    Error(Nil) -> Error(Nil)
enter _ = lost
adding _ title = [ui.input(title, "Title", []), html.submit("Add")]
closing _ closes_at = [ui.number(closes_at, "Closes at", []), html.submit("Close")]
done act key _ = case act
  Create(project, ..) -> html.done(One(key: project), "Added.")
  Close(..) -> html.done(One(project.key(key)), "Changed.")
refused _ _ _ = html.refused("That is not allowed.")
lost = "#;
    for (name, text) in [
        ("asks", "Act = Create(project project.Key, title String) | Close(key project.Key, closes_at Int)\n"),
        ("sitemap", "Page = Home | One(key project.Key)\n"),
        ("site", &format!("{own}{rest}")),
    ] {
        fs::write(root.join(format!("src/{name}.aivl")), text).unwrap();
    }
    for (form, values) in [
        ("access/project", &["archived=member", "closes_at=member", "quota=member"][..]),
        ("modules/asks", &["exports=none", "imports=aiv/store/project"]),
        ("modules/sitemap", &["exports=none", "imports=aiv/store/project"]),
        ("modules/site", &["exports=view,done,refused,say,lost,enter", "imports=aiv/html,aiv/store/project,asks,sitemap", "grants=Read<project>"]),
        ("pages/sitemap", &["view=site.view", "missing=site.lost", "sign_in=site.enter", "Home.path=/", "One.path=/desk/{key}/"]),
        ("acts/asks", &["done=site.done", "refused=site.refused", "say=site.say", "Create.does=task.create", "Close.does=project.change"]),
    ] {
        projects::fill(root, form, values);
    }
    let (ok, text) = asked(&["inspect"], root);
    assert!(ok && text.contains("  One · Close, Create\n"), "{text}");
    let unread = "A form carries the version of the record that the person saw, and no view can read a task yet. So only the address of the service in JSON can do";
    for (given, says) in [
        ("Create.does=project.create", "The service does no project.create. It does project.change, task.create.\n"),
        ("Create.does=task.approve", &format!("Create.does · {unread} task.approve. Take Create out.\n")),
        ("Close.does=task.edit", &format!("Close.does · {unread} task.edit. Take Close out.\n")),
    ] {
        projects::fill(root, "acts/asks", &[given]);
        let text = asked(&["check"], root).1;
        assert!(text.starts_with("H006 · contracts/acts/asks.aivf · ") && text.contains(says), "{text}");
        projects::fill(root, "acts/asks", &["Create.does=task.create", "Close.does=project.change"]);
    }
}

#[test]
fn a_page_with_an_act_needs_a_server_and_inspect_names_it() {
    let dir = project("html.form(Rename(key: \"1\", title: _), renaming)", RENAMING);
    let (ok, text) = asked(&["build"], dir.path());
    assert!(ok, "{text}");
    assert!(text.contains("Home · No file, because it has a form that asks Rename, and a host of files takes no form."), "{text}");
    let adding = "html.button(Add(title: \"New\", status: Open, effort: 1, notes: \"\"), \"Add\")";
    let dir = service(adding, "");
    let root = &dir.path().join("shop");
    let (ok, text) = asked(&["inspect"], root);
    assert!(ok && text.contains("acts/asks · what each page offers\n  Home · Add\n  One · Finish\n  No page · Rename, Find\n"), "{text}");
    let (_, json) = asked(&["inspect", "--json"], root);
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["acts"]["acts"][1], serde_json::json!({"act":"Finish","fields":["key","status"],"does":"task.change","offered":["One"]}));
}

/// What signs a person in is no act, and only these two forms go to the host.
#[test]
fn the_forms_for_the_host_have_their_own_field() {
    let signing = "signing token = [ui.password(token, \"Your key\", []), html.submit(\"Sign in\")]\n";
    let form = "html.sign_in(\"This key is not known.\", signing)";
    // A site needs a service for them. A page that a program prints goes wherever its author sends it.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(root, "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console']\ncalls=[]\ngrants=['Print']\n");
    fs::write(root.join("src/main.aivl"), format!("main!Print = door |> html.render print\ndoor = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [{form}, html.sign_out(\"Sign out\")], after: [])\n{signing}")).unwrap();
    let (ok, text) = asked(&["run"], root);
    assert!(ok, "{text}");
    assert_eq!(
        text.split_once("<main>").unwrap().1.split_once("</main>").unwrap().0,
        "<form method=\"post\" action=\"/aiv/session\" id=\"sign-in\"><div><label for=\"sign-in-token\">Your key</label><input type=\"password\" id=\"sign-in-token\" name=\"token\" aria-required=\"true\" autocomplete=\"current-password\"></div><button>Sign in</button></form><form method=\"post\" action=\"/aiv/session/end\"><button>Sign out</button></form>"
    );
    let submit = "html.submit(\"Go\")";
    for (body, more, says) in [
        // No other control takes the secret, and this one takes nothing else.
        (form, format!("signing token = [ui.input(token, \"Your key\", []), {submit}]\n"), "T001"),
        ("html.form(Rename(key: \"1\", title: _), renaming)", format!("renaming _ title = [ui.password(title, \"Title\", []), {submit}]\n"), "T001"),
        ("html.sign_in(\"\", signing)", signing.to_owned(), "T001"),
        // This site has no service that could keep a session.
        (form, signing.to_owned(), "H012 · html.sign_in is a form for the service that keeps the session, and this program has none, so it would lead nowhere. Take it out."),
        ("html.sign_out(\"Sign out\")", String::new(), "H012 · html.sign_out is a form for the service"),
        ("html.sign_in(signing)", signing.to_owned(), "P003"),
    ] {
        let line = refused(body, &more);
        assert!(line.starts_with(says), "{line}");
    }
}

#[test]
fn the_judge_reads_a_form() {
    let says = |body: &str, more: &str| {
        let (ok, text) = asked(&["judge", "--page", "/"], project(&format!("html.h1(\"T\"), {body}"), more).path());
        (ok, text)
    };
    let (ok, text) = says("html.form(Rename(key: \"1\", title: _), renaming)", RENAMING);
    assert!(ok, "{text}");
    for (body, more, code) in [
        ("html.form(Rename(key: \"1\", title: _), renaming), html.form(Rename(key: \"2\", title: _), renaming)", RENAMING, "Y005 · Two forms of this page have the id \"rename\""),
        ("html.form(Rename(key: \"1\", title: _), renaming)", "renaming _ title = [ui.input(title, \"Title\", [])]\n", "Y012 · This form has no button"),
        ("html.form(Rename(key: \"1\", title: _), renaming)", "renaming _ title = [ui.input(title, \"Title\", []), ui.textarea(title, \"Words\", []), html.submit(\"Go\")]\n", "Y012 · Two controls of this form fill the field title"),
        ("html.form(Assign(key: _, person: Person(\"a\"), due: _), assigning)", "assigning key _ due = [ui.input(key, \"Again\", []), ui.date(due, \"Again\", []), html.submit(\"Go\")]\n", "Y011 · Two controls of this form have the label \"Again\""),
        ("html.form(Rename(key: \"\", title: _), renaming)", RENAMING, "Y012 · The field key of this form is empty and has no control"),
        ("html.form(Rename(key: \"1\", title: _), renaming)", "renaming _ title = [ui.input(title, \"Title\", html.autocomplete(\"mail\")), html.submit(\"Go\")]\n", "Y011 · html.autocomplete(\"mail\") names nothing"),
    ] {
        let (ok, text) = says(body, more);
        assert!(!ok && text.contains(code), "{code}\n{text}");
        assert!(!code.contains("fill the field") || !text.contains("Y011"), "{text}");
    }
    let adding = |title: &str| format!("html.button(Add(title: \"{title}\", status: Open, effort: 1, notes: \"-\"), \"Add\")");
    let two = &format!("html.div([html.id(\"a\"), {}]), {}", adding("One"), adding("Two"));
    let (ok, text) = asked(&["judge", "--page", "/"], &service(two, "").path().join("shop"));
    assert!(!ok && text.starts_with("Y003 · Two buttons say \"Add\" and ask different things."), "{text}");
}

/// `aiv/ui` is written in Aiv, and no contract has to name it beside `aiv/html`. The build writes a
/// control of aiv/html as the one of aiv/ui, where nothing else is about its field.
#[test]
fn the_fields_of_the_base_come_with_aiv_html() {
    let form = "html.form(Book(size: Small, seats: 2, on: _, insured: True, note: Error(Nil), tags: [Red]), booking)";
    let booking = |from: &str| {
        let sizes = "[html.option(Small, \"Small\"), html.option(ExtraLarge, \"Large\")]";
        let tag = if from == "ui" { "choice" } else { "option" };
        let tags = format!("[html.{tag}(Red, \"Red\"), html.{tag}(Blue, \"Blue\")]");
        format!("booking size seats on insured note tags = [{from}.select(size, \"Cabin\", {sizes}, []), {from}.number(seats, \"Seats\", html.hint(\"At most 8\")), {from}.date(on, \"Day\", []), {from}.checkbox(insured, \"With insurance\", []), {from}.textarea(note, \"Note\", []), {from}.checkboxes(tags, \"Tags\", {tags}, []), html.submit(\"Book\")]\n")
    };
    assert_eq!(rendered(form, &booking("ui")), rendered(form, &booking("html")));
    let written = project(form, &booking("html"));
    let (ok, text) = asked(&["build"], written.path());
    assert!(ok && text.contains("A control of aiv/html is the control alone, and nothing shows its label."), "{text}");
    let source = fs::read_to_string(written.path().join("src/site.aivl")).unwrap();
    assert!(source.contains("ui.checkboxes(tags, \"Tags\", [html.choice(Red, \"Red\"), html.choice(Blue, \"Blue\")], [])"), "{source}");
    assert!(!source.contains("html.date") && source.contains("html.option(Small, \"Small\")"), "{source}");
    // A finding names the call of the program and not the row of the Kit, and of two controls the
    // right one.
    for (first, second, row) in [("blank", "\"Due\"", 2), ("\"Key\"", "blank", 3)] {
        let fields = format!("blank = \" \"\nassigning key _ due =\n  one = ui.input(key, {first}, [])\n  two = ui.date(due, {second}, [])\n  [one, two, html.submit(\"Go\")]\n");
        let program = project("html.h1(\"T\"), html.form(Assign(key: _, person: Person(\"a\"), due: _), assigning)", &fields);
        let source = fs::read_to_string(program.path().join("src/site.aivl")).unwrap();
        let head = source.lines().position(|line| line.starts_with("assigning")).unwrap();
        let (ok, text) = asked(&["judge", "--page", "/"], program.path());
        assert!(!ok && text.contains("Y011 · A control of this form has no words"), "{text}");
        assert!(text.contains(&format!("src/site.aivl:{}:", head + row)) && !text.contains("aiv/ui"), "{text}");
    }
    let says = refused(form, &booking("ui").replace("\"Seats\"", "\"\""));
    assert!(says.contains("ui.number needs the words that stand beside it"), "{says}");
    // No equation of it is open to a program that it does not export.
    let own = project("html.form(Rename(key: \"a\", title: _), naming)", "naming _ title = [ui.menu(title), html.submit(\"Go\")]\n");
    let (ok, text) = asked(&["check"], own.path());
    assert!(!ok && text.contains("aiv/ui has no menu. aivk teach --library=ui prints what it has."), "{text}");
}

/// In html.number(number, ...) the first number names the control. Only the second
/// one uses the field. The contract still imports aiv/html alone after the rewrite.
#[test]
fn a_field_named_after_its_control_is_rewritten_once() {
    let dir = service(FIND, &FINDING.replace("ui.number", "html.number"));
    let root = dir.path().join("shop");
    let contract = root.join("contracts/modules/site.aivf");
    let before = fs::read(&contract).unwrap();
    for _ in 0..2 {
        let (ok, text) = asked(&["build"], &root);
        assert!(ok, "{text}");
        let source = fs::read_to_string(root.join("src/site.aivl")).unwrap();
        assert!(source.contains(FINDING), "{source}");
        assert_eq!(fs::read(&contract).unwrap(), before);
    }
}

const NAMED: &str = "html.h1(\"T\"), html.form(Rename(key: \"1\", title: _), naming)";

/// A field that a design makes of the parts: the label floats over the box, and a word says that
/// the field can stay empty. Nothing of it is in aiv/ui.
#[test]
fn a_design_makes_a_field_of_its_own() {
    let looks = "words field label settings =\n  box = html.input(field, label, settings)\n  name = html.label_for(field, html.required(field, html.strong(\"* \")))\n  [box, name, html.optional(field, \"optional\"), html.error_for(field, html.strong(\"! \")), html.hint_for(field, [])] |> html.section\n";
    let naming = "naming _ title = [words(title, \"Title\", html.hint(\"A few words\")), html.submit(\"Go\")]\n";
    let text = rendered(NAMED, &format!("{naming}{looks}"));
    let field = "<section><input type=\"text\" id=\"rename-title\" name=\"title\" aria-required=\"true\" aria-describedby=\"rename-title-hint\" value=\"\"><label for=\"rename-title\"><span><strong>* </strong></span>Title</label><small id=\"rename-title-hint\">A few words</small></section>";
    assert!(text.contains(field), "{text}");
    // A field that can stay empty has the other word.
    let booked = "html.form(Book(size: Small, seats: 2, on: _, insured: True, note: _, tags: [Red]), booking)";
    let booking = "booking _ _ on _ note _ = [ui.date(on, \"Day\", []), words(note, \"Note\", []), html.submit(\"Go\")]\n";
    let text = rendered(booked, &format!("{booking}{looks}"));
    assert!(text.contains("<label for=\"book-note\">Note</label><span>optional</span></section>"), "{text}");
    // The whole of a choice can be pressed, and it stands wherever the group puts it.
    let sized = "html.form(Book(size: Small, seats: 2, on: Day(year: 2026, month: 3, day: 4), insured: True, note: Error(Nil), tags: [Red]), booking)";
    let booking = "booking size _ _ _ _ _ = [html.radios(size, \"Cabin\", [html.ul(map([Small, ExtraLarge], one)), html.p(html.label_for(size, []))], []), html.submit(\"Go\")]\none size = html.li(html.choice(size, [html.strong(told(size)), html.text(\" cabin\")]))\ntold size = case size\n  Small -> \"Small\"\n  ExtraLarge -> \"Large\"\n";
    let text = rendered(sized, booking);
    let group = "<fieldset role=\"radiogroup\" aria-label=\"Cabin\" aria-required=\"true\" id=\"book-size\"><ul><li><label><input type=\"radio\" name=\"size\" value=\"small\" checked=\"\"> <strong>Small</strong> cabin</label></li><li><label><input type=\"radio\" name=\"size\" value=\"extra-large\"> <strong>Large</strong> cabin</label></li></ul><p><span>Cabin</span></p></fieldset>";
    assert!(text.contains(group), "{text}");
}

/// A group in each row of a list has an id of its own, and says its label itself. So no person hears
/// the name of another row.
#[test]
fn a_group_in_each_row_has_its_own_name() {
    let more = "row key = [html.id(key), html.form(Book(size: Small, seats: 2, on: Day(year: 2026, month: 3, day: 4), insured: True, note: Error(Nil), tags: []), booking(key))] |> html.li\nbooking size _ _ _ _ _ key = [ui.radios(size, \"Cabin of \" <> key, [html.choice(Small, \"Small\"), html.choice(ExtraLarge, \"Large\")], html.hint(\"For \" <> key)), html.submit(\"Book \" <> key)]\n";
    let text = rendered("html.ul(map([\"a\", \"b\"], row))", more);
    for key in ["a", "b"] {
        let start = format!("aria-label=\"Cabin of {key}\" aria-required=\"true\" aria-describedby=\"{key}-book-size-hint\" id=\"{key}-book-size\"><span>Cabin of {key}</span><small id=\"{key}-book-size-hint\">For {key}</small>");
        assert_eq!(text.matches(&start).count(), 1, "{start}\n{text}");
    }
    assert!(!text.contains("aria-labelledby"), "{text}");
}

/// What nobody would see, or would hear twice. The control of aiv/ui has none of it.
#[test]
fn a_label_and_a_hint_have_a_place() {
    let judged = |naming: &str| {
        let dir = project(NAMED, &format!("naming _ title = [{naming}, html.submit(\"Go\")]\n"));
        asked(&["judge", "--page", "/"], dir.path())
    };
    for good in [
        "html.input(title, \"Title\", html.placeholder(\"A title\"))",
        "ui.input(title, \"Title\", []), html.form_error",
        "html.input(title, \"Title\", []), html.label_for(title, [])",
        "html.p([html.label_for(title, []), html.input(title, \"Title\", [])])",
    ] {
        let (ok, text) = judged(good);
        assert!(ok, "{good}\n{text}");
    }
    for (bad, says) in [
        ("html.p(html.input(title, \"Title\", []))", "Y011 · The label \"Title\" of this control shows nowhere"),
        ("html.input(title, \"Title\", [html.hint(\"Short\"), html.placeholder(\"A title\")])", "Y011 · The hint \"Short\" shows nowhere"),
        ("ui.input(title, \"Title\", []), html.label_for(title, [])", "Y012 · Two places of this form show the label of one field"),
        ("ui.input(title, \"Title\", html.hint(\"Short\")), html.hint_for(title, [])", "Y012 · Two places of this form show the hint of one field"),
    ] {
        let (ok, text) = judged(bad);
        assert!(!ok && text.contains(says), "{bad}\n{text}");
    }
    let says = refused(NAMED, "naming _ title = [ui.input(title, \"Title\", []), html.hint_for(title, \"Short\"), html.submit(\"Go\")]\n");
    assert!(says.starts_with("T001 · html.hint_for holds the place of a hint"), "{says}");
    let says = refused(NAMED, "naming _ title = [ui.input(title, \"Title\", html.hint_for(title, [])), html.submit(\"Go\")]\n");
    assert!(says.contains("html.hint_for goes in the list of the form, beside the control"), "{says}");
    let says = refused(NAMED, "naming _ title = [ui.input(title, \"Title\", []), html.hint(title, []), html.submit(\"Go\")]\n");
    assert!(says.contains("html.hint takes only the words"), "{says}");
}

/// A choice belongs to a group of the same type.
#[test]
fn a_choice_goes_in_its_group() {
    let form = "html.form(Book(size: Small, seats: 2, on: _, insured: True, note: Error(Nil), tags: [Red]), booking)";
    let says = |parts: &str| refused(form, &format!("booking size seats on _ _ _ = [{parts}, ui.number(seats, \"Seats\", []), ui.date(on, \"Day\", []), html.submit(\"Go\")]\n"));
    let only = "html.choice goes in html.checkboxes or html.radios only, however deep.";
    for alone in ["html.choice(Small, \"Small\")", "ui.select(size, \"Cabin\", [html.option(Small, \"Small\")], []), html.div(html.choice(Small, \"Small\"))"] {
        assert!(says(alone).contains(only), "{}", says(alone));
    }
    for part in ["error_for", "hint_for", "required", "optional"] {
        let hidden = says(&format!("html.{part}(seats, html.number(seats, \"Seats\", []))"));
        assert!(hidden.contains(&format!("html.number cannot stand inside html.{part}, which a person does not always see.")), "{hidden}");
    }
    let other = says("ui.radios(size, \"Cabin\", [html.choice(Small, \"Small\"), html.choice(\"b\", \"B\")], [])");
    assert!(other.starts_with("T001 · "), "{other}");
    let mixed = says("ui.select(size, \"Cabin\", [html.choice(Small, \"Small\")], [])");
    assert!(mixed.contains("html.option(value, text)"), "{mixed}");
}

/// The source of the Kit is ordinary Aiv: a project can have it under another name, without a
/// grant, and `aivk build` finds nothing to write in another way. It cannot take the name.
#[test]
fn the_base_is_a_module_that_a_project_could_have() {
    let source = include_str!("../../../packages/core/ui.aivl");
    let program = project(
        "html.form(Rename(key: \"a\", title: _), naming)",
        "naming _ title = [fields.input(title, \"Title\", []), html.submit(\"Go\")]\n",
    );
    let root = program.path();
    fs::write(root.join("src/fields.aivl"), source).unwrap();
    let exports = "exports=input,textarea,number,date,password,checkbox,select,radios,checkboxes";
    projects::fill(root, "modules/fields", &[exports, "imports=aiv/html"]);
    projects::fill(root, "modules/site", &["imports+=fields", "calls=fields.input"]);
    let (ok, text) = asked(&["build"], root);
    assert!(ok, "{text}");
    assert_eq!(fs::read_to_string(root.join("src/fields.aivl")).unwrap(), source, "{text}");
    for name in ["ui", "own/ui"] {
        let program = project("html.p(\"a\")", "");
        let root = program.path();
        fs::create_dir_all(root.join("src/own")).unwrap();
        fs::write(root.join(format!("src/{name}.aivl")), "one = 1\n").unwrap();
        for command in ["check", "build"] {
            let (ok, text) = asked(&[command], root);
            let says = format!("A004 · A source calls aiv/ui of the Kit ui, so the project cannot have the module {name}. Give src/{name}.aivl and its form another name.");
            assert!(!ok && text.starts_with(&says), "{text}");
        }
    }
}
