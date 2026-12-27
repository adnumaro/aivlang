use super::{pages as judged, rules, tree};
use crate::{equations::html::fitting, project, runtime};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[allow(dead_code)]
#[path = "../../tests/page_script/browser.rs"]
mod browser;

const FORM: &str = "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console','aiv/day']\ngrants=['Print']\n";
const BODY: &str = "Inside(FlowContent, NoCaption, Around(WithLinks, NoForm))";

/// The pages of a program that gives them in these equations.
fn pages(source: &str, names: &[String]) -> Vec<String> {
    let mut sources = BTreeMap::from([("main".to_owned(), source.to_owned())]);
    let app = project::check_config(FORM, &mut sources, &Default::default()).unwrap();
    let names: Vec<_> = names
        .iter()
        .map(|name| ("main".to_owned(), name.clone(), String::new()))
        .collect();
    texts(&judged::judged(&app, None, &names).unwrap())
}

fn texts(judged: &judged::Judged) -> Vec<String> {
    let all = 0..judged.names().len();
    all.map(|at| judged.text(at).unwrap()).collect()
}

/// The site of the repository, and its pages for the judge.
fn example() -> (project::Checked, judged::Judged) {
    let root = Path::new("../../examples/pages");
    let app = project::check(root, &mut project::load(root).unwrap()).unwrap();
    let site = app.pages.as_ref().unwrap();
    let judged = judged::judged(&app, Some((site, None)), &[]).unwrap();
    (app, judged)
}

/// The page without the places that only the judge asks for.
fn unmarked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, mark)) = rest.split_once(aiv_core::erlang::PLACE) {
        out += before;
        let end = mark.find(['"', ' ']).unwrap();
        rest = &mark[end..];
        // One space stood between the mark and a class of the page.
        match rest.strip_prefix(' ') {
            Some(more) => rest = more,
            None => out.truncate(out.strip_suffix(' ').unwrap_or(&out).len()),
        }
    }
    (out + rest).replace(" class=\"\"", "")
}

const ASKS: [&str; 4] = ["form", "button", "sign_in", "sign_out"];

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0 * 48271 % 2147483647;
        self.0 as usize % n
    }
    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
}

const WORDS: &[&str] = &[
    "",
    " ",
    "\n",
    "\n\n x",
    "a & b",
    "&amp;",
    "<b>",
    "</p>",
    "<!--",
    "\"'`",
    "\r",
    "a\r\nb",
    "\0",
    "x\0y",
    "\t",
    "é",
    "=",
    "/>",
    "plain",
    "two words",
    " edge ",
    "日本",
];

fn literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out += &format!("\\u{{{:x}}}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Parts that fit a place, as Aiv writes them.
fn parts(random: &mut Random, place: &str, depth: usize) -> String {
    let mut list = Vec::new();
    while random.below(4) == 0 {
        let name = random.pick(&["class", "id", "lang"]);
        let value = match name {
            "lang" => random.pick(&["en", "es"]),
            _ => random.pick(WORDS),
        };
        list.push(format!("html.{name}({})", literal(value)));
    }
    let mut fits = if place == "NoContent" {
        vec![]
    } else {
        fitting(place)
    };
    // They need the acts of a program. `forms` has them.
    fits.retain(|(name, _)| !ASKS.contains(name));
    let mut chosen: Vec<_> = (0..if depth == 0 || fits.is_empty() {
        0
    } else {
        random.below(4)
    })
        .map(|_| &fits[random.below(fits.len())])
        .collect();
    if place.starts_with("InTable") {
        // The judge refuses the others, and each browser puts those in an order of its own.
        let order = |name: &str| {
            ["caption", "thead", "tbody", "tfoot"]
                .iter()
                .position(|one| *one == name)
        };
        chosen.sort_by_key(|(name, _)| order(name));
        chosen.dedup_by(|a, b| a.0 == b.0 && a.0 != "tbody");
    }
    for (name, takes) in chosen {
        let inner = takes.as_ref().map(|takes| parts(random, takes, depth - 1));
        if *name == "details" {
            let summary = "Inside(PhrasingContent, NoCaption, Around(InSummary, NoForm))";
            let summary = parts(random, summary, depth - 1);
            let inner = inner.unwrap();
            list.push(format!("html.details(html.summary({summary}), {inner})"));
            continue;
        }
        let to = format!("html.fragment({})", literal(random.pick(WORDS)));
        list.push(match (*name, inner) {
            ("text", _) => format!("html.text({})", literal(random.pick(WORDS))),
            ("a", Some(inner)) => format!("html.a({to}, {inner})"),
            ("img", Some(inner)) => {
                let alt = match random.below(3) {
                    0 => "Decoration".to_owned(),
                    _ => format!("Alt(same({}))", literal(random.pick(WORDS))),
                };
                format!("html.img({to}, {alt}, {inner})")
            }
            (name @ ("nav" | "aside"), Some(inner)) => {
                format!(
                    "html.{name}(same({}), {inner})",
                    literal(random.pick(WORDS))
                )
            }
            ("time", Some(inner)) => {
                format!("html.time(Day(year: 2027, month: 1, day: 4), {inner})")
            }
            (name @ ("colspan" | "rowspan"), _) => format!("html.{name}({})", random.below(4)),
            (name, Some(inner)) => format!("html.{name}({inner})"),
            (name, None) => format!("html.{name}"),
        });
    }
    format!("[{}]", list.join(", "))
}

fn generated(count: usize, seed: u64) -> (String, Vec<String>) {
    let mut random = Random(seed);
    let mut source = String::from("main!Print =\n");
    let names: Vec<_> = (0..count).map(|n| format!("page{n}")).collect();
    for name in &names {
        source += &format!("  _ = {name} |> html.render print\n");
    }
    // A blank text for a person does not compile where it stands in the source.
    source += "  \"\"\nsame text = text\n";
    for name in &names {
        let [before, main, after] = [2, 6, 2].map(|depth| parts(&mut random, BODY, depth));
        let title = literal(random.pick(WORDS));
        source += &format!(
            "{name} = Html(lang: \"en\", title: {title}, head: [], before: {before}, main: {main}, after: {after})\n"
        );
    }
    (source, names)
}

const ASKED: &str = "entry = 'site'
[modules.sitemap]
[modules.asks]
imports = ['aiv/day']
[modules.site]
exports = ['view', 'done', 'say']
imports = ['aiv/html', 'asks', 'sitemap']
[pages]
module = 'sitemap'
view = 'site.view'
page.Home.path = '/'
page.Tasks.path = '/tasks'
page.Tasks.state = { words = '\"\"' }
[acts]
module = 'asks'
done = 'site.done'
say = 'site.say'
";
const ACT: &str = "Act = Book(name String, note Result(String, Nil), size Size, cabin Size, seats Int, on Day, insured Bool, tags List(Size), then Size)
Size = Small | Large
";
const ASKING: &str = "view page = case page
  Home -> frame([html.form(Book(name: _, note: _, size: _, cabin: Small, seats: 2, on: _, insured: True, tags: [Large], then: _), booking)])
  Tasks(words) -> frame([html.form(Tasks(words), searching)])
booking name note size cabin seats on insured tags then = [html.h2([html.text(\"Book\")]), html.input(name, \"Name\", [html.hint(\"As in your passport\"), html.autocomplete(\"name\")]), html.textarea(note, \"Note\", []), html.radios(size, \"Size\", sizes, [html.hint(\"Pick one\")]), html.select(cabin, \"Cabin\", sizes, []), html.number(seats, \"Seats\", [html.signed]), html.date(on, \"Day\", []), html.checkbox(insured, \"With insurance\", [html.hint(\"Free\")]), html.checkboxes(tags, \"Tags\", sizes, []), html.p([html.text(\"Now \"), html.a(Home, [html.text(\"leave\")])]), html.choose(then, Small, [html.text(\"Book \"), html.strong([html.text(\"now\")])]), html.choose(then, Large, [html.text(\"Book later\")])]
sizes = [html.option(Small, \"Small\"), html.option(Large, \"Large & wide\")]
searching words = [html.input(words, \"Search\", []), html.submit([html.text(\"Go\")])]
done _ _ _ = html.go(Home)
say trouble _ = case trouble
  Empty -> \"Fill this in.\"
  NoNumber -> \"Write a number.\"
  NoDay -> \"Write a day.\"
  NoChoice -> \"Choose one.\"
  Stale -> \"Look again.\"
  SentBefore -> \"Sent before.\"
  Unknown -> \"Nobody knows.\"
frame main = Html(lang: \"en\", title: \"T\", head: [], before: [], main:, after: [])
";

/// A page with every control, as it comes and after two refusals, a search, and the forms of a
/// session.
fn forms() -> Vec<String> {
    let sources = [
        ("sitemap", "Page = Home | Tasks(words String)\n"),
        ("asks", ACT),
        ("site", ASKING),
    ];
    let mut sources =
        BTreeMap::from(sources.map(|(name, text)| (name.to_owned(), text.to_owned())));
    let app = project::check_config(ASKED, &mut sources, &Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime::compile(&app, dir.path()).unwrap();
    std::fs::write(dir.path().join("asked.escript"), ANSWERS).unwrap();
    runtime::tool(&app, "escript", dir.path(), &["asked.escript".into()]).unwrap();
    let text = std::fs::read_to_string(dir.path().join("answers")).unwrap();
    let mut texts: Vec<_> = text.split('\u{1}').map(str::to_owned).collect();
    // The forms of a session, which only a site with a service can have.
    let door = "door = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.sign_in(\"no\", signing), html.sign_out([html.text(\"Sign out\")])], after: [])\nsigning token = [html.password(token, \"Your key\", []), html.submit([html.text(\"Sign in\")])]\nmain!Print = door |> html.render print\n";
    texts.extend(pages(door, &["door".into()]));
    texts
}

/// What the program makes of a submission: the act, or the faults and the page again.
const READS: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main(_) ->
    [begin
        {ok, M, Beam} = compile:file(File, [binary, report_errors]),
        {module, M} = code:load_binary(M, "", Beam)
    end || File <- filelib:wildcard("aiv*.erl")],
    P = 'aiv@pages',
    {ok, Body} = file:read_file("body"),
    Answer = fun(Refused) -> 'aiv@html':answer('aivapp@@site':view(home), fun(_) -> true end, fun(_, _, _) -> [{<<"Once">>, <<"1">>}] end, P:say(unknown, home), Refused, <<>>) end,
    {Read, Page} = case Body of
        <<>> -> {[], Answer({error, nil})};
        _ ->
            case P:sent(Body) of
                {ok, Act, _, _, _} -> {Act, <<>>};
                {refused, _, _, _, Faults} = Refused -> {Faults, Answer({ok, P:refused(Refused, home)})}
            end
    end,
    ok = file:write_file("read", unicode:characters_to_binary(io_lib:format("~0tp", [Read]))),
    ok = file:write_file("page", Page).
"##;

/// A person fills a form without any script in the page. The first time something is missing,
/// and the page comes back with the text and with the focus on the first wrong control.
#[test]
#[ignore = "requires Chromium"]
fn a_browser_sends_what_the_reader_understands() {
    use std::sync::{Arc, Mutex};
    let sources = [
        ("sitemap", "Page = Home | Tasks(words String)\n"),
        ("asks", ACT),
        ("site", ASKING),
    ];
    let mut sources =
        BTreeMap::from(sources.map(|(name, text)| (name.to_owned(), text.to_owned())));
    let app = project::check_config(ASKED, &mut sources, &Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime::compile(&app, dir.path()).unwrap();
    std::fs::write(dir.path().join("reads.escript"), READS).unwrap();
    let read = |body: &str| {
        std::fs::write(dir.path().join("body"), body).unwrap();
        runtime::tool(&app, "escript", dir.path(), &["reads.escript".into()]).unwrap();
        let file = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        (file("read"), file("page"))
    };
    let shown = Arc::new(Mutex::new(read("").1));
    let page = shown.clone();
    let site = browser::Site::start(move |_| browser::html(page.lock().unwrap().clone()));
    let browser = browser::Browser::start();
    let tab = browser.tab("");
    tab.open(&site.at("/"));
    let press = |count: usize| {
        tab.js("document.querySelector('#book button').click()");
        site.wait_for("POST", "/", count);
        let all = site.asked();
        all.iter()
            .rfind(|request| request.method == "POST")
            .unwrap()
            .body
            .clone()
    };
    tab.fill("#book-note", "one & two\nthree é");
    tab.fill("#book-seats", "3x");
    tab.js("document.querySelector('#book-insured').click()");
    let (faults, again) = read(&press(1));
    assert_eq!(
        faults,
        "[{<<\"name\">>,empty},{<<\"size\">>,no_choice},{<<\"seats\">>,no_number},{<<\"on\">>,empty}]"
    );
    *shown.lock().unwrap() = again;
    tab.open(&site.at("/"));
    assert_eq!(tab.js("document.activeElement.id"), json!("book-name"));
    assert_eq!(
        tab.js("document.querySelector('#book-note').value"),
        json!("one & two\nthree é")
    );
    assert_eq!(
        tab.js("document.querySelector('#book-seats').value"),
        json!("3x")
    );
    assert_eq!(
        tab.js("document.querySelector('#book-insured').checked"),
        json!(false)
    );
    tab.fill("#book-name", "Ada");
    tab.fill("#book-seats", "3");
    tab.js("document.querySelector('#book-size input[value=large]').click(); document.querySelector('#book-on').value = '2026-12-31'");
    let (act, _) = read(&press(2));
    assert_eq!(
        act,
        "{book,<<\"Ada\">>,{ok,<<\"one & two\\nthree é\"/utf8>>},large,small,3,{day,2026,12,31},false,[large],small}"
    );
}

const ANSWERS: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main(_) ->
    [begin
        {ok, M, Beam} = compile:file(File, [binary, report_errors]),
        {module, M} = code:load_binary(M, "", Beam)
    end || File <- filelib:wildcard("aiv*.erl")],
    P = 'aiv@pages',
    Answer = fun(Page, Refused) -> 'aiv@html':answer('aivapp@@site':view(Page), fun(_) -> true end, fun(_, _, _) -> [{<<"Once">>, <<"1">>}] end, P:say(unknown, home), Refused, <<>>) end,
    Sent = <<"Act=book+book&name=&note=a%0D%0Ab&seats=1x&on=&cabin=none&insured=false&tags=small&then=small">>,
    Pairs = P:pairs(Sent),
    ok = file:write_file("answers", lists:join(1, [
        Answer(home, {error, nil}),
        Answer(home, {ok, P:refused(P:sent(Sent), home)}),
        Answer(home, {ok, P:refused({{refused, <<"Not allowed.">>}, <<"book">>, <<"book">>, Pairs}, home)}),
        Answer({tasks, <<"a b">>}, {error, nil})])).
"##;

/// The judge accepts a form with every control, also after a refusal, and says what a person
/// gets from it.
#[test]
fn a_form_says_its_labels_its_choices_and_what_is_wrong() {
    let texts = forms();
    for text in &texts {
        let page = tree::read(text).unwrap();
        let found: Vec<_> = rules::judge(&page)
            .into_iter()
            .map(|one| one.message)
            .collect();
        // The frame has no heading, and the form starts with one of the second level.
        assert_eq!(
            found,
            ["The page has no html.h1. Put one in main: that says what the page is about."]
        );
    }
    let said = tree::read(&texts[1]).unwrap().print();
    let expected = "page \"T\" en
 main
  form
   heading 2 \"Book\"
   textbox \"Name\" required wrong \"As in your passport Fill this in.\"
   textbox \"Note\"
   radiogroup \"Size\" required wrong \"Pick one Choose one.\"
    radio \"Small\"
    radio \"Large & wide\"
   combobox \"Cabin\" wrong \"Choose one.\" (\"\" | \"Small\" | \"Large & wide\")
   textbox \"Seats\" required wrong \"Write a number.\"
   date \"Day\" wrong \"Fill this in.\"
   checkbox \"With insurance\" \"Free\"
   group \"Tags\"
    checkbox \"Small\" checked
    checkbox \"Large & wide\"
   \"Now\" link \"leave\" /
   button \"Book now\" button \"Book later\"
";
    assert_eq!(said, expected, "{said}");
    let said = tree::read(texts.last().unwrap()).unwrap().print();
    let expected = "page \"T\" en
 main
  form
   textbox \"Your key\" required
   button \"Sign in\"
  form button \"Sign out\"
";
    assert_eq!(said, expected, "{said}");
}

/// What both trees are compared by. A browser breaks a text in lines and takes the spaces at
/// their edges away, and it chooses the marks around a `q` by the language.
fn letters(text: &str) -> String {
    let left_out = |c: char| c.is_ascii_whitespace() || "“”‘’«»„‚".contains(c);
    text.chars().filter(|c| !left_out(*c)).collect()
}
fn spoken(text: &str) -> String {
    tree::collapsed(&text.replace(['“', '”', '‘', '’', '«', '»', '„', '‚'], ""))
}

#[derive(Default)]
struct Lines(Vec<String>);
impl Lines {
    fn text(&mut self, depth: usize, text: &str) {
        let (start, text) = (format!("{:depth$}text ", ""), letters(text));
        match self.0.last_mut().filter(|last| last.starts_with(&start)) {
            Some(last) => *last += &text,
            None if !text.is_empty() => self.0.push(start + &text),
            None => {}
        }
    }
    fn node(&mut self, depth: usize, role: &str, name: &str) {
        self.0.push(format!("{:depth$}{role} {}", "", spoken(name)));
    }

    /// Chromium gives a paragraph or a caption without content only if it has a height.
    fn whole(self) -> Vec<String> {
        let depth = |line: &str| line.len() - line.trim_start().len();
        let mut out: Vec<String> = Vec::new();
        for line in self.0.into_iter().rev() {
            let empty = ["paragraph", "caption"].contains(&line.trim());
            if !empty || out.last().is_some_and(|next| depth(next) > depth(&line)) {
                out.push(line);
            }
        }
        out.reverse();
        out
    }
}

/// What a screen reader says of a control after its name.
fn state(required: bool, wrong: bool, checked: bool, described: &str) -> String {
    let words = [
        (required, " required"),
        (wrong, " wrong"),
        (checked, " checked"),
    ];
    let words = words
        .iter()
        .filter(|(holds, _)| *holds)
        .map(|(_, word)| *word);
    format!("{} {described}", words.collect::<String>())
        .trim_end()
        .to_owned()
}

fn ours(page: &tree::Page, at: usize, depth: usize, out: &mut Lines) {
    let node = &page.nodes[at];
    if node.role == "text" {
        return out.text(depth, &node.text);
    }
    if page.hidden(at) {
        return;
    }
    // Chromium leaves the words of a box or a choice out beside it, because its name has them.
    if node.tag == "label" {
        let own = node.get("for");
        let ticks = |at: &usize| matches!(page.nodes[*at].role, "checkbox" | "radio");
        let mut all = 0..page.nodes.len();
        let beside = own.is_some() && all.any(|at| ticks(&at) && page.nodes[at].get("id") == own);
        let around: Vec<_> = page.inside(at).filter(ticks).collect();
        if beside || !around.is_empty() {
            return around.iter().for_each(|at| ours(page, *at, depth, out));
        }
    }
    let role = match node.role {
        "heading" => format!("heading {}", &node.tag[1..]),
        role => role.to_owned(),
    };
    let shown = !role.is_empty();
    if shown {
        let has = |name: &str| node.get(name).is_some();
        let state = state(
            page.required(at),
            has("aria-invalid"),
            has("checked"),
            &page.described(at),
        );
        out.node(depth, &role, &(page.name(at) + &state));
    }
    if matches!(role.as_str(), "textbox" | "option") {
        return;
    }
    for child in page.children(at) {
        ours(page, child, depth + usize::from(shown), out);
    }
}

fn theirs(nodes: &BTreeMap<&str, &Value>, at: &Value, depth: usize, out: &mut Lines) {
    let text = |value: &Value| value["value"].as_str().unwrap_or_default().to_owned();
    let role = text(&at["role"]);
    let role = match role.as_str() {
        "InlineTextBox" | "ListMarker" => return,
        "StaticText" => return out.text(depth, &text(&at["name"])),
        // No screen reader says where a group of rows begins.
        "RootWebArea" | "generic" | "none" | "rowgroup" | "LabelText" | "Legend"
        | "MenuListPopup" => "".into(),
        "Figcaption" => "figcaption".into(),
        "DescriptionList" => "terms".into(),
        "LineBreak" => "break".into(),
        "Date" => "date".into(),
        "DisclosureTriangle" => "summary".into(),
        "LayoutTable" => "table".into(),
        "LayoutTableRow" => "row".into(),
        "LayoutTableCell" => "cell".into(),
        "heading" => {
            let all = at["properties"].as_array().unwrap();
            let level = all.iter().find(|one| one["name"] == "level").unwrap();
            format!("heading {}", level["value"]["value"])
        }
        other => other.to_owned(),
    };
    let shown = !role.is_empty() && at["ignored"] == false;
    if shown {
        let name = text(&at["name"]);
        let is = |name: &str| {
            let mut all = at["properties"].as_array().into_iter().flatten();
            let own = all
                .find(|one| one["name"] == name)
                .map(|one| &one["value"]["value"]);
            own.is_some_and(|value| *value == true || *value == "true")
        };
        let state = state(
            is("required"),
            is("invalid"),
            is("checked"),
            &text(&at["description"]),
        );
        out.node(
            depth,
            &role,
            &(if role == "break" { String::new() } else { name } + &state),
        );
    }
    // Each browser has parts of its own in a date, one for each number and one for a calendar.
    if matches!(role.as_str(), "textbox" | "option" | "date") {
        return;
    }
    for child in at["childIds"].as_array().into_iter().flatten() {
        if let Some(child) = nodes.get(child.as_str().unwrap()) {
            theirs(nodes, child, depth + usize::from(shown), out);
        }
    }
}

/// Every role and every name that Chromium gives, for the four pages of the example and for
/// random ones that the types accept.
#[test]
#[ignore = "requires Chromium"]
fn chromium_gives_the_same_tree() {
    let mut texts = texts(&example().1);
    texts.extend(forms());
    // The deepest page that the judge accepts.
    texts.extend(pages(DEEP, &["fits".into()]));
    for seed in 1..=4 {
        let (source, names) = generated(200, seed);
        texts.extend(pages(&source, &names));
    }
    let browser = browser::Browser::start();
    let tab = browser.tab("");
    let frame = tab.call("Page.getFrameTree", json!({}));
    let (mut nodes, mut wrong) = (0, Vec::new());
    for (at, text) in texts.iter().enumerate() {
        let page = tree::read(text).unwrap();
        let mut own = Lines::default();
        ours(&page, page.find("body").unwrap(), 0, &mut own);
        // What a closed part holds comes once a person opens it, and the judge has it at once.
        let html = unmarked(text).replace("<details", "<details open=\"\"");
        tab.call(
            "Page.setDocumentContent",
            json!({"frameId":frame["frameTree"]["frame"]["id"], "html":html}),
        );
        let reply = tab.call("Accessibility.getFullAXTree", json!({}));
        let all = reply["nodes"].as_array().unwrap();
        let by_id = all
            .iter()
            .map(|node| (node["nodeId"].as_str().unwrap(), node))
            .collect();
        let mut other = Lines::default();
        theirs(&by_id, &all[0], 0, &mut other);
        assert_eq!(
            spoken(all[0]["name"]["value"].as_str().unwrap_or_default()),
            spoken(&page.title())
        );
        let (own, other) = (own.whole(), other.whole());
        nodes += own.len();
        if own != other {
            let line = own
                .iter()
                .zip(&other)
                .position(|(a, b)| a != b)
                .unwrap_or(own.len().min(other.len()));
            let near = |lines: &[String]| {
                lines[line.saturating_sub(3)..lines.len().min(line + 2)].join("\n")
            };
            let file = std::env::temp_dir().join(format!("judge-{at}.html"));
            std::fs::write(&file, html).unwrap();
            wrong.push(format!(
                "{}\nours\n{}\nChromium\n{}",
                file.display(),
                near(&own),
                near(&other)
            ));
        }
    }
    println!(
        "{} · {} pages, {nodes} nodes, {} pages with a difference",
        browser.version(),
        texts.len(),
        wrong.len()
    );
    assert!(
        wrong.is_empty(),
        "{}",
        wrong[..wrong.len().min(8)].join("\n\n")
    );
}

/// What a program prints, built as `aivk build` builds it.
fn printed(app: &project::Checked) -> String {
    let dir = tempfile::tempdir().unwrap();
    let program = runtime::compile(app, dir.path()).unwrap();
    let out = aivlang::beam_command("escript", &[])
        .arg(program)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The judged program is the shipped one. Without its marks each page is, byte for byte, what
/// the program writes, and the program has no mark. The random pages have every element.
#[test]
fn the_judge_reads_the_page_that_the_program_writes() {
    let mut seen = std::collections::BTreeSet::new();
    let mut read = |judged: &str, written: &str| {
        assert!(!written.contains(aiv_core::erlang::PLACE));
        assert_eq!(unmarked(judged), written);
        let page = tree::read(judged).unwrap();
        // Every element that takes a list says where it was built.
        let placed =
            |node: &tree::Node| node.place.is_some() || ["", "br", "hr"].contains(&node.tag);
        let body = page.find("body").unwrap();
        assert!(page.nodes[body..].iter().all(placed), "{judged}");
        seen.extend(page.nodes.iter().map(|node| node.tag.to_owned()));
    };
    // The files that `aivk build` writes for a site.
    let (app, judged) = example();
    let out = tempfile::tempdir().unwrap();
    let built = crate::pages::write(out.path(), &app, app.pages.as_ref().unwrap()).unwrap();
    let names = judged.names();
    assert_eq!(
        names,
        [
            "/",
            "/blog/how-we-count-berths/",
            "/search/",
            "/wiki/lighthouses/",
            "404.html"
        ]
    );
    // The address of a search has a state, so it has no file.
    let written = names.iter().zip(texts(&judged));
    for (name, text) in written.filter(|(name, _)| *name != "/search/") {
        let file = match name.strip_prefix('/') {
            Some(folder) => format!("{folder}index.html"),
            None => name.clone(),
        };
        read(
            &text,
            &std::fs::read_to_string(built.folder.join(file)).unwrap(),
        );
    }
    let (source, names) = generated(150, 7);
    let mut sources = BTreeMap::from([("main".to_owned(), source)]);
    let app = project::check_config(FORM, &mut sources, &Default::default()).unwrap();
    let names: Vec<_> = names
        .into_iter()
        .map(|name| ("main".to_owned(), name, String::new()))
        .collect();
    let judged = texts(&judged::judged(&app, None, &names).unwrap());
    let written = printed(&app);
    let written = written.split_inclusive("</html>\n");
    let written: Vec<_> = written.map(|page| page.trim_end_matches('\n')).collect();
    assert_eq!(judged.len(), written.len());
    judged
        .iter()
        .zip(written)
        .for_each(|(judged, written)| read(judged, written));
    let every = [
        "Inside(FlowContent, WithCaption, Around(WithLinks, NoForm))",
        "InList(Around(WithLinks, NoForm))",
        "InTerms(Around(WithLinks, NoForm))",
        "InTable(Around(WithLinks, NoForm))",
        "InRows(Around(WithLinks, NoForm))",
        "InRow(Around(WithLinks, NoForm))",
        "InDetails",
    ];
    for (name, _) in every
        .iter()
        .flat_map(|place| fitting(place))
        .filter(|(name, _)| *name != "text" && !ASKS.contains(name))
    {
        assert!(seen.contains(name), "{name}");
    }
}

/// Whatever aiv/html does not write is no page, and never a guess.
#[test]
fn only_the_text_of_aiv_html_is_read() {
    let page = |body: &str| {
        format!(
            "<!doctype html><html lang=\"en\"><head><title>T</title></head><body>{body}</body></html>"
        )
    };
    let body = "<p id=\"a&amp;b\">&lt;b&gt; &quot;c&quot;&#13;d</p><pre>\n\nd</pre><br>";
    let text = page(body);
    let read = tree::read(&text).unwrap();
    let paragraph = &read.nodes[read.find("p").unwrap()];
    assert_eq!(
        (
            paragraph.get("id"),
            &*read.nodes[read.find("p").unwrap() + 1].text
        ),
        (Some("a&b"), "<b> \"c\"\rd")
    );
    assert_eq!(read.nodes[read.find("pre").unwrap() + 1].text, "\nd");
    for body in [
        "<p>a",
        "a</p>",
        "<p>a</div>",
        "<P>a</P>",
        "<p id=a>b</p>",
        "&nbsp;",
        "a & b",
        "<!-- a -->",
        "<blink></blink>",
        "<pre>a</pre>",
        "<br/>",
    ] {
        assert!(tree::read(&page(body)).is_none(), "{body}");
    }
    assert!(tree::read(&format!("{text}<p></p>")).is_none());
}

const DEEP: &str = "main!Print = \"\" |> print
fits = page(508)
cut = page(509)
page n = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1([html.text(\"A\")]), nest(n)], after: [])
nest n =
  n == 0 -> html.p([html.text(\"end\")])
  _ -> html.div([nest(n - 1)])
";

/// Chromium keeps 512 elements open, and the judge refuses a page with more. So it never
/// describes a tree that no browser has.
#[test]
fn a_chain_that_a_browser_cuts_is_refused() {
    let texts = pages(DEEP, &["fits".into(), "cut".into()]);
    let said = |text| {
        rules::judge(&tree::read(text).unwrap())
            .into_iter()
            .map(|one| one.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(said(&texts[0]), Vec::<String>::new());
    let end = |text| tree::read(text).unwrap().print().contains("\"end\"");
    assert!(end(&texts[0]) && !end(&texts[1]));
    assert_eq!(
        said(&texts[1]),
        [
            "html.p is element 513 in a chain of parts inside parts. A browser keeps 512 and puts the rest somewhere else. Take wrappers out, or show only the first levels of the data and link to the others."
        ]
    );
}

/// Four times the rows may take about four times as long, to judge and to print.
#[test]
fn judging_takes_time_in_proportion_to_the_page() {
    let source = "main!Print = \"\" |> print
small = page(1000)
large = page(4000)
page n = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1([html.text(\"A\")]), html.table([html.thead([html.tr([html.th([html.text(\"Id\")]), html.th([html.text(\"Name\")]), html.th([html.text(\"Mail\")]), html.th([html.text(\"Total\")])])]), html.tbody(rows(n))])], after: [])
rows n =
  n == 0 -> []
  _ -> [html.tr([html.class(\"row\"), html.td([html.text(f\"$n:d\")]), html.td([html.a(html.path([\"people\", f\"$n:d\"]), [html.text(f\"Name <$n:d> & Co\")])]), html.td([html.text(f\"person$n:d@example.org\")]), html.td([html.text(\"12.50\")])]), ..rows(n - 1)]
";
    let texts = pages(source, &["small".into(), "large".into()]);
    let time = |text: &str| {
        let once = || {
            let start = std::time::Instant::now();
            let page = tree::read(text).unwrap();
            assert!(rules::judge(&page).is_empty());
            let judged = start.elapsed().as_secs_f64();
            assert!(!page.print().is_empty());
            (judged, start.elapsed().as_secs_f64())
        };
        (0..5)
            .map(|_| once())
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))
            .unwrap()
    };
    let (small, large) = (time(&texts[0]), time(&texts[1]));
    let whole = unmarked(&texts[1]).len();
    println!("{whole} bytes, {} with the places", texts[1].len());
    println!(
        "1,000 rows {:.0} ms and 4,000 rows {:.0} ms to judge, {:.0} and {:.0} ms with the tree",
        small.0 * 1e3,
        large.0 * 1e3,
        small.1 * 1e3,
        large.1 * 1e3
    );
    let grows = texts[1].len() as f64 / texts[0].len() as f64;
    assert!(large.1 / small.1 < 2.5 * grows, "{small:?} {large:?}");
}

fn text(body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><title>T</title></head><body><main><h1>A</h1>{body}</main></body></html>"
    )
}

/// Names that Chromium 160 gave for these links.
#[test]
fn words_of_two_parts_are_joined_as_in_a_browser() {
    for (link, name) in [
        ("<footer>N</footer>y", "N y"),
        // The part between them has no words, and stands in the same run as the second.
        ("<footer>N</footer><em></em>y", "Ny"),
        ("<footer>N</footer> <em></em> y", "Ny"),
        ("x<div></div>y", "x y"),
        ("N<br><em></em>y", "N y"),
        (
            "<nav aria-label=\"N\"><p>c</p></nav><em></em><em>q</em>y",
            "N qy",
        ),
        ("x<img src=\"/a\" alt=\"A\">y", "x A y"),
        ("<em><img src=\"/a\" alt=\"A\"></em>y", "Ay"),
        ("x<img src=\"/a\" alt=\"\">y", "xy"),
        (
            "<table><caption>A</caption></table><table><caption>B</caption></table>",
            "A B",
        ),
    ] {
        let text = text(&format!("<a href=\"/a\">{link}</a>"));
        let page = tree::read(&text).unwrap();
        assert_eq!(page.name(page.find("a").unwrap()), name, "{link}");
    }
}

/// A `mark` stands for any element that holds what a person does in it.
#[test]
fn a_part_that_holds_what_a_person_does_needs_an_id() {
    for (body, expected) in [
        // Two brothers, also when somebody wrote both by hand.
        ("<div><mark>a</mark></div><div>b</div>", vec!["div"]),
        (
            "<ul><li><mark>a</mark></li><li><mark>b</mark></li></ul>",
            vec!["li", "li"],
        ),
        // Only one row, and the next page can have another one there.
        ("<ul><li><mark>a</mark></li></ul>", vec!["li"]),
        // A link can lead to what the row only mentions.
        (
            "<ul><li><mark>a</mark><a href=\"/ana\">Ana</a></li><li>b</li></ul>",
            vec!["li"],
        ),
        // The row, and not the two lists around it.
        (
            "<ul><li id=\"x\">x</li><li id=\"y\"><mark>y</mark></li></ul><ul><li><mark>a</mark></li></ul>",
            vec!["li"],
        ),
        // An id on the row or in it, the only one of its kind, and a cell by its column.
        (
            "<ul><li id=\"x\"><mark>a</mark></li><li><mark id=\"y\">b</mark></li></ul>",
            vec![],
        ),
        ("<div><p>a</p><mark>b</mark></div><p>c</p>", vec![]),
        (
            "<table><tbody><tr id=\"x\"><td><mark>a</mark></td><td><mark>b</mark></td></tr></tbody></table>",
            vec![],
        ),
        // Nothing is lost without such an element.
        (
            "<ul><li><a href=\"/ana\">Ana</a></li><li><a href=\"/ana\">Ana</a></li></ul>",
            vec![],
        ),
    ] {
        let text = text(body);
        let page = tree::read(&text).unwrap();
        let found: Vec<_> = rules::kept(&page, "mark details")
            .into_iter()
            .map(|one| one.message)
            .collect();
        let tags: Vec<_> = found
            .iter()
            .map(|message| message["This html.".len()..].split(' ').next().unwrap())
            .collect();
        assert_eq!(tags, expected, "{body}");
    }
}
