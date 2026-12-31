use super::{pages as judged, rules, tree};
use crate::{equations::html::fitting, project, runtime};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, sync::OnceLock};

#[allow(dead_code)]
#[path = "../../tests/page_script/browser.rs"]
mod browser;

const FORM: &str = "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/html','aiv/console','aiv/day']\ngrants=['Print']\n";
const BODY: &str = "Inside(FlowContent, NoCaption, Around(WithLinks(NoBox), NoForm))";

fn equations(names: &[String], case: bool) -> Vec<judged::Equation> {
    let own = |name: &String| judged::Equation {
        module: "main".into(),
        name: name.clone(),
        given: String::new(),
        case,
    };
    names.iter().map(own).collect()
}

fn checked(source: &str) -> project::Checked {
    let mut sources = BTreeMap::from([("main".to_owned(), source.to_owned())]);
    project::check_config(FORM, &mut sources, &Default::default()).unwrap()
}

/// The pages of a program that gives them in these equations.
fn pages(source: &str, names: &[String]) -> Vec<String> {
    let app = checked(source);
    texts(&judged::judged(&app, None, &equations(names, false)).unwrap())
}

fn texts(judged: &judged::Judged) -> Vec<String> {
    (0..judged.names().len())
        .map(|at| judged.text(at))
        .collect()
}

/// What aiv/html reads in these texts, and nothing for one that it did not write.
fn trees(texts: &[String]) -> Vec<String> {
    read_trees(texts, false).0
}

/// Compile the full reader once. Each batch gets its own files and VM.
/// Only the scaling test needs the best time of five reads.
fn read_trees(texts: &[String], measure: bool) -> (Vec<String>, Vec<f64>) {
    static READER: OnceLock<Vec<u8>> = OnceLock::new();
    let reader = READER.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let source = "main!Print = page |> html.render print\npage = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [], after: [])\n";
        let app = checked(source);
        let code = crate::backend::generate(&app.builtins["aiv/html"], &app.effects);
        std::fs::write(dir.path().join("aiv@html.erl"), code).unwrap();
        runtime::compile_erlang(&app, dir.path(), &["aiv@html.erl".into()]).unwrap();
        std::fs::read(dir.path().join("aiv@html.beam")).unwrap()
    });
    let own = tempfile::tempdir().unwrap();
    std::fs::write(own.path().join("aiv@html.beam"), reader).unwrap();
    std::fs::write(own.path().join("reads.escript"), READER_OF_TEXTS).unwrap();
    std::fs::write(own.path().join("texts"), texts.join("\u{1}")).unwrap();
    let mut command = aivlang::beam_command("escript", &[]);
    let command = command.current_dir(own.path()).arg("reads.escript");
    let out = command
        .arg(if measure { "measure" } else { "once" })
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let file = |name: &str| std::fs::read_to_string(own.path().join(name)).unwrap();
    let trees: Vec<_> = file("trees").split('\u{1}').map(str::to_owned).collect();
    assert_eq!(trees.len(), texts.len());
    if !measure {
        return (trees, Vec::new());
    }
    let times = file("times");
    let times = times.lines().map(|time| time.parse::<f64>().unwrap() / 1e6);
    (trees, times.collect())
}

const READER_OF_TEXTS: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main([Mode]) ->
    {module, 'aiv@html'} = code:load_abs("aiv@html"),
    {ok, Texts} = file:read_file("texts"),
    All = binary:split(Texts, <<1>>, [global]),
    Read = case Mode of
        "once" -> ['aiv@html':read(Text) || Text <- All];
        "measure" ->
            Timed = [lists:min([timer:tc(fun() -> 'aiv@html':read(Text) end)
                                || _ <- lists:seq(1, 5)]) || Text <- All],
            ok = file:write_file("times", [[integer_to_list(Time), 10] || {Time, _} <- Timed]),
            [Tree || {_, Tree} <- Timed]
    end,
    ok = file:write_file("trees", lists:join(1, [tree(Tree) || Tree <- Read])).

tree({ok, {Lines, Parts}}) -> [Lines, 0, Parts];
tree({error, nil}) -> <<>>.
"##;

/// The site of the repository, and its pages for the judge.
fn example() -> (project::Checked, judged::Judged) {
    site("../../examples/pages")
}

fn site(root: &str) -> (project::Checked, judged::Judged) {
    let root = Path::new(root);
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

const ASKS: [&str; 5] = ["form", "local_form", "button", "sign_in", "sign_out"];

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
        let name = random.pick(&["class", "id", "lang", "data"]);
        let value = match name {
            "lang" => random.pick(&["en", "es"]),
            _ => random.pick(WORDS),
        };
        let first = if name == "data" { "\"part\", " } else { "" };
        list.push(format!("html.{name}({first}{})", literal(value)));
    }
    let mut fits = if place == "NoContent" {
        vec![]
    } else {
        fitting(place)
    };
    // They need the acts of a program. `forms` has them.
    // A toggle needs its own target and can only appear once. Add the pair in generated. A drawing
    // from a file needs that file, and these programs have none.
    fits.retain(|(name, _)| !ASKS.contains(name) && !["toggle", "inline"].contains(name));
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
        if matches!(*name, "details" | "popover" | "dialog") {
            let summary = "Inside(PhrasingContent, NoCaption, Around(InSummary, NoForm))";
            let summary = parts(random, summary, depth - 1);
            let inner = inner.unwrap();
            list.push(format!("html.{name}(html.summary({summary}), {inner})"));
            continue;
        }
        let to = format!("html.fragment({})", literal(random.pick(WORDS)));
        list.push(match (*name, inner) {
            (name @ ("text" | "name" | "named_by"), _) => {
                format!("html.{name}({})", literal(random.pick(WORDS)))
            }
            ("a", Some(inner)) => format!("html.a({to}, {inner})"),
            ("img", Some(inner)) => {
                let alt = match random.below(3) {
                    0 => "Decoration".to_owned(),
                    _ => format!("Alt(same({}))", literal(random.pick(WORDS))),
                };
                format!("html.img({to}, {alt}, {inner})")
            }
            ("label", _) => format!("html.label(same({}))", literal(random.pick(WORDS))),
            (name @ ("current" | "pressed" | "disabled"), _) => {
                format!("html.{name}({})", random.pick(&["True", "False"]))
            }
            ("svg", Some(inner)) => {
                // Chromium hears a gap where a drawing has no words, and the judge refuses that.
                let words = random.pick(WORDS);
                let alt = match words.trim() {
                    "" => "Decoration".to_owned(),
                    _ => format!("Alt({})", literal(words)),
                };
                format!("html.svg(16, 9, {alt}, {inner})")
            }
            ("shape", _) => "html.shape(\"M1 1h4\")".into(),
            ("circle", _) => "html.circle(1, 2.5, 3)".into(),
            ("rect", _) => "html.rect(1, 2, 0.5, 4)".into(),
            ("progress", _) => format!(
                "html.progress(same({}), {}, 4)",
                literal(random.pick(WORDS)),
                random.below(6)
            ),
            (name @ ("nav" | "aside" | "group"), Some(inner)) => {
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
        let [before, mut main, after] = [2, 6, 2].map(|depth| parts(&mut random, BODY, depth));
        if name == "page0" {
            main = format!(r#"[html.toggle("titles", "rows", "Titles only"), html.div(html.id("rows")), ..{main}]"#);
        }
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
session_minutes = 720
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
  Home -> frame(html.form(Book(name: _, note: _, size: _, cabin: Small, seats: 2, on: _, insured: True, tags: [Large], then: _), booking))
  Tasks(words) -> frame(html.form(Tasks(words), searching))
booking name note size cabin seats on insured tags then = [html.h2(\"Book\"), ui.input(name, \"Name\", [html.hint(\"As in your passport\"), html.placeholder(\"Ada Lovelace\"), html.autocomplete(\"name\")]), html.textarea(note, \"Note\", html.placeholder(\"A window seat\")), html.radios(size, \"Size\", [html.label_for(size, []), html.hint_for(size, []), html.error_for(size, []), html.choice(Small, \"Small\"), html.p(html.choice(Large, [html.strong(\"Large\"), html.text(\" & wide\")]))], html.hint(\"Pick one\")), ui.select(cabin, \"Cabin\", sizes, []), ui.number(seats, \"Seats\", html.signed), ui.date(on, \"Day\", []), ui.checkbox(insured, \"With insurance\", html.hint(\"Free\")), ui.checkboxes(tags, \"Tags\", [html.choice(Small, \"Small\"), html.choice(Large, \"Large & wide\")], []), html.p([html.text(\"Now \"), html.a(Home, \"leave\")]), html.choose(then, Small, [html.text(\"Book \"), html.strong(\"now\")]), html.choose(then, Large, \"Book later\")]
sizes = [html.option(Small, \"Small\"), html.option(Large, \"Large & wide\")]
searching words = [ui.input(words, \"Search\", []), html.submit([html.pressed(True), html.label(\"Go and look\"), html.text(\"Go\")]), html.submit([html.pressed(False), html.disabled(True), html.text(\"Later\")])]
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

/// The program with a form that has every control, and the folder with its modules.
fn asking() -> (project::Checked, tempfile::TempDir) {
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
    (app, dir)
}

/// A page with every control, as it comes and after two refusals, a search, and the forms of a
/// session.
fn forms() -> Vec<String> {
    let (app, dir) = asking();
    std::fs::write(dir.path().join("asked.escript"), ANSWERS).unwrap();
    runtime::tool(&app, "escript", dir.path(), &["asked.escript".into()]).unwrap();
    let text = std::fs::read_to_string(dir.path().join("answers")).unwrap();
    let mut texts: Vec<_> = text.split('\u{1}').map(str::to_owned).collect();
    // The forms of a session, which only a site with a service can have.
    let door = "door = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.sign_in(\"no\", signing), html.sign_out(\"Sign out\")], after: [])\nsigning token = [ui.password(token, \"Your key\", []), html.submit(\"Sign in\")]\nmain!Print = door |> html.render print\n";
    texts.extend(pages(door, &["door".into()]));
    texts
}

/// The page of a case after an act, beside the one that the host gives for the same form.
const AFTER: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main(_) ->
    [begin
        {ok, M, Beam} = compile:file(File, [binary, report_errors]),
        {module, M} = code:load_binary(M, "", Beam)
    end || File <- filelib:wildcard("aiv*.erl")],
    P = 'aiv@pages',
    H = 'aiv@html',
    View = 'aivapp@@site':view(home),
    Sent = <<"Act=book+book&name=Ada&note=&size=large&cabin=small&seats=3&on=2026-12-31&insured=false&tags=large&then=small">>,
    {ok, Act, <<"book">>, <<"book">>, _} = P:sent(Sent),
    Host = fun(Refused, Said) ->
        {ok, {Lines, _}} = H:read(H:answer(View, fun(_) -> true end, fun(_, _, _) -> [{<<"Once">>, <<"1">>}] end, <<>>, Refused, Said)),
        Lines
    end,
    [begin
        Own = H:heard(H:after_refused(View, P:asked(Act), Why)),
        Own = Host({ok, P:refused({Why, <<"book">>, <<"book">>, P:pairs(Sent)}, home)}, <<>>)
    end || Why <- [{refused, <<"Not allowed.">>}, {wrong, <<"seats">>, <<"Too many.">>}, {wrong, <<"size">>, <<"None left.">>}, {wrong, <<"cabin">>, <<"None left.">>}]],
    %% The first choice of a group gets the focus, wherever the group puts it.
    Focus = H:answer(View, fun(_) -> true end, fun(_, _, _) -> [] end, <<>>, {ok, P:refused({{wrong, <<"size">>, <<"None left.">>}, <<"book">>, <<"book">>, P:pairs(Sent)}, home)}, <<>>),
    [_, _] = binary:split(Focus, <<" autofocus">>, [global]),
    {_, _} = binary:match(Focus, <<"<input type=\"radio\" name=\"size\" value=\"small\" autofocus=\"\"">>),
    Done = H:heard(H:after_done(View, H:done(home, <<"Booked.">>))),
    Done = Host({error, nil}, <<"Booked.">>),
    Plain = H:heard(H:after_done(View, H:go(home))),
    Plain = Host({error, nil}, <<>>),
    %% The host knows a form by its id. If the page has given it another one since, the text is
    %% lost, and no case can tell, because it has only the page that comes back.
    Lost = Host({ok, P:refused({{refused, <<"No.">>}, <<"book">>, <<"berth-book">>, P:pairs(Sent)}, home)}, <<>>),
    nomatch = binary:match(Lost, <<"value Ada">>),
    {_, _} = binary:match(Host({ok, P:refused({{refused, <<"No.">>}, <<"book">>, <<"book">>, P:pairs(Sent)}, home)}, <<>>), <<"value Ada">>).
"##;

/// A menu with a link and a dialog, and one with a dialog alone, for each of two rows.
const BOXES: &str = "view page = case page
  Home -> Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1(\"A\"), row(1), row(2)], after: [])
row key Int =
  sure = html.summary(f\"Drop $key:d\"), [html.close(\"Keep it\"), html.form(Drop(key, why: _), dropping)] |> html.dialog
  menu = html.summary(f\"More about $key:d\"), [html.a(Home, \"Start\"), sure] |> html.popover
  name = html.summary(f\"Rename $key:d\"), [html.close(\"Close\"), html.form(Name(key, title: _), naming)] |> html.dialog
  [menu, html.popover(html.summary(f\"Also $key:d\"), name)] |> html.div
dropping _ why = [ui.input(why, \"Why\", []), html.submit(\"Drop it\")]
naming _ title = [ui.input(title, \"Title\", []), html.submit(\"Rename\")]
done act _ _ = case act
  Drop(..) -> html.go(Home)
  Name(..) -> html.go(Home)
say trouble _ = case trouble
  Empty -> \"Fill this in.\"
  NoNumber -> \"Write a number.\"
  NoDay -> \"Write a day.\"
  NoChoice -> \"Choose one.\"
  Stale -> \"Look again.\"
  SentBefore -> \"Sent before.\"
  Unknown -> \"Nobody knows.\"
";

const OFFERS: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main(_) ->
    [begin
        {ok, M, Beam} = compile:file(File, [binary, report_errors]),
        {module, M} = code:load_binary(M, "", Beam)
    end || File <- filelib:wildcard("aiv*.erl")],
    P = 'aiv@pages',
    Answer = fun(Offers, Refused) -> 'aiv@html':answer('aivapp@@site':view(home), Offers, fun(_, _, _) -> [] end, <<>>, Refused, <<>>) end,
    All = Answer(fun(_) -> true end, {error, nil}),
    Id = <<"dialog::name:key=2;-name">>,
    {_, _} = binary:match(All, <<"id=\"", Id/binary, "\"">>),
    Pairs = P:pairs(<<"Act=name+x&key=2&title=Boat">>),
    Refused = P:refused({{refused, <<"Not now.">>}, <<"name">>, Id, Pairs}, home),
    ok = file:write_file("answers", lists:join(1, [All, Answer(fun(_) -> false end, {error, nil}), Answer(fun(_) -> true end, {ok, Refused})])).
"##;

/// Two rows whose dialogs have one act in common and one of their own.
const COMMON: &str = "view page = case page
  Home -> Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1(\"A\"), row(1, \"Ana\"), row(2, \"Bea\")], after: [])
row key Int name =
  every = html.form(Name(key: 0, title: _), naming)
  html.dialog(html.summary(\"About \" <> name), [html.close(\"No\"), every, html.p(name), html.form(Drop(key, why: _), dropping)])
";

/// The host takes out an act that this person may not do, and what is left says who it is about.
#[test]
fn two_dialogs_without_their_own_act_are_still_two() {
    let (_, rest) = BOXES.split_once("dropping _ why").unwrap();
    let sources = [
        ("sitemap", "Page = Home\n".to_owned()),
        (
            "asks",
            "Act = Drop(key Int, why String) | Name(key Int, title String)\n".to_owned(),
        ),
        ("site", format!("{COMMON}dropping _ why{rest}")),
    ];
    let sources = sources.map(|(name, text)| (name.to_owned(), text));
    let config = ASKED.lines().filter(|line| !line.starts_with("page.Tasks"));
    let config = config.collect::<Vec<_>>().join("\n");
    let app = project::check_config(&config, &mut sources.into(), &Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime::compile(&app, dir.path()).unwrap();
    let (start, _) = OFFERS.split_once("    All = Answer(").unwrap();
    let ask = "    ok = file:write_file(\"answers\", Answer(fun({drop, _, _}) -> false; (_) -> true end, {error, nil})).\n";
    std::fs::write(dir.path().join("asked.escript"), format!("{start}{ask}")).unwrap();
    runtime::tool(&app, "escript", dir.path(), &["asked.escript".into()]).unwrap();
    let text = std::fs::read_to_string(dir.path().join("answers")).unwrap();
    assert!(
        !text.contains("Drop it") && text.contains("<p>Bea</p>"),
        "{text}"
    );
    let ids = text
        .split("<dialog ")
        .skip(1)
        .map(|rest| rest.split_once(" id=\"").unwrap().1);
    let ids: Vec<_> = ids.map(|rest| rest.split_once('"').unwrap().0).collect();
    assert!(ids.len() == 2 && ids[0] != ids[1], "{ids:?}");
    for id in ids {
        assert!(id.starts_with("dialog::name:key=0;"), "{id}");
        assert_eq!(
            text.matches(&format!("commandfor=\"{id}\" command=\"show-modal\""))
                .count(),
            1
        );
    }
}

/// Nobody gets a menu or a dialog for what they may not ask, and a form that comes back shows
/// with everything around it.
#[test]
fn the_host_leaves_out_a_dialog_without_its_act_and_opens_the_one_that_was_refused() {
    let sources = [
        ("sitemap", "Page = Home\n"),
        (
            "asks",
            "Act = Drop(key Int, why String) | Name(key Int, title String)\n",
        ),
        ("site", BOXES),
    ];
    let sources = sources.map(|(name, text)| (name.to_owned(), text.to_owned()));
    let config = ASKED.lines().filter(|line| !line.starts_with("page.Tasks"));
    let config = config.collect::<Vec<_>>().join("\n");
    let app = project::check_config(&config, &mut sources.into(), &Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime::compile(&app, dir.path()).unwrap();
    std::fs::write(dir.path().join("asked.escript"), OFFERS).unwrap();
    runtime::tool(&app, "escript", dir.path(), &["asked.escript".into()]).unwrap();
    let text = std::fs::read_to_string(dir.path().join("answers")).unwrap();
    let texts: Vec<_> = text.split('\u{1}').map(str::to_owned).collect();
    let trees = trees(&texts);
    let lines = |at: usize| tree::read(&trees[at]).unwrap().lines;
    let some = lines(0);
    assert!(
        some.contains("button Also 2") && some.contains("dialog Drop 1"),
        "{some}"
    );
    let menu = |key: u8| {
        format!("\n  button More about {key}\n  group More about {key}\n   link Start\n    to /")
    };
    let left = format!(" main\n  heading 1 A{}{}", menu(1), menu(2));
    assert!(lines(1).trim_end().ends_with(&left), "{}", lines(1));
    // The dialog of the second row and the menu around it, and nothing else.
    let shown = &texts[2];
    assert_eq!(shown.matches("<dialog open=\"\"").count(), 1, "{shown}");
    assert_eq!(shown.matches("<div role=\"group\"").count(), 1, "{shown}");
    let (_, after) = lines(2).split_once("dialog Rename 2").unwrap();
    assert!(
        after.contains("alert\n") && after.contains("value Boat"),
        "{after}"
    );
    assert!(!lines(0).contains("alert"));
}

/// Menus and dialogs in pairs. Those of a pair begin with the same and differ somewhere, in what
/// they do or in what they say, and the last two in nothing.
const PAIRS: &str = "view page = case page
  Home -> Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1(\"A\"), ..pairs], after: [])
pairs = [first(1), first(2), second(1), second(2), third(Small), third(Large), left, right, leads(\"#a\"), leads(\"#b\"), listed(\"#a\"), listed(\"#b\"), about(\"Ana\"), about(\"Bea\"), begins(\"a\"), begins(\"b\"), chooses(\"Small\"), chooses(\"Little\"), boat(\"Boat\"), boat(\"Boat-pair\"), picks(Small), picks(Large), one, one]
picks value = sure([html.form(Set(key: 6, size: _), offering(value))])
offering _ size value = [ui.radios(size, \"Size\", html.choice(value, \"Recommended\"), []), html.submit(\"Go\")]
about name = sure([every, html.p(name)])
begins title = sure([html.form(Name(key: 4, title), naming)])
chooses word = sure([html.form(Set(key: 5, size: _), picking(word))])
picking _ size word = [ui.select(size, \"Size\", [html.option(Small, word), html.option(Large, \"Large\")], []), html.submit(\"Go\")]
boat name = sure([html.form(Pair(one: name, two: _), leaving)])
sure parts = html.dialog(html.summary(\"Sure?\"), [html.close(\"No\"), ..parts])
every = html.form(Name(key: 0, title: _), naming)
first key Int = sure([every, html.form(Name(key, title: _), naming)])
second key Int = html.popover(html.summary(\"More\"), [every, sure([html.form(Name(key, title: _), naming)])])
third size = sure([html.form(Set(key: 1, size: _), setting(size))])
left = sure([html.form(Pair(one: \"a\", two: _), leaving)])
right = sure([html.form(Pair(one: _, two: \"a\"), taking)])
leads to = sure([every, html.p(html.a(html.fragment(to), \"Read\"))])
listed to = html.popover(html.summary(\"More\"), html.a(html.fragment(to), \"Read\"))
one = sure([html.form(Name(key: 3, title: \"b\"), naming)])
naming _ title = [ui.input(title, \"Title\", []), html.submit(\"Go\")]
setting _ size to = [html.choose(size, to, \"Go\")]
leaving _ two = [ui.input(two, \"Two\", []), html.submit(\"Go\")]
taking one _ = [ui.input(one, \"One\", []), html.submit(\"Go\")]
done act _ _ = case act
  Name(..) -> html.go(Home)
  Set(..) -> html.go(Home)
  Pair(..) -> html.go(Home)
";

/// A button opens the first part with the id that it names. So two of them share one only if
/// they do the same and say the same.
#[test]
fn a_menu_has_the_id_of_all_that_it_does() {
    let (_, say) = BOXES.split_once("say trouble").unwrap();
    let sources = [
        ("sitemap", "Page = Home\n".to_owned()),
        ("asks", "Act = Name(key Int, title String) | Set(key Int, size Size) | Pair(one String, two String)\nSize = Small | Large\n".to_owned()),
        ("site", format!("{PAIRS}say trouble{say}")),
    ];
    let sources = sources.map(|(name, text)| (name.to_owned(), text));
    let config = ASKED.lines().filter(|line| !line.starts_with("page.Tasks"));
    let config = config.collect::<Vec<_>>().join("\n");
    let app = project::check_config(&config, &mut sources.into(), &Default::default()).unwrap();
    let judged = judged::judged(&app, Some((app.pages.as_ref().unwrap(), None)), &[]).unwrap();
    let tree = judged.tree(0);
    let page = tree::read(&tree).unwrap();
    // Those of the page itself, and none that stands in another one.
    let own = page.children(page.find("main").unwrap());
    let own = own.filter(|at| page.nodes[*at].opens());
    let ids: Vec<_> = own.map(|at| page.nodes[at].get("id").unwrap()).collect();
    assert_eq!(ids.len(), 24, "{ids:?}");
    for pair in ids[..22].chunks(2) {
        assert_ne!(pair[0], pair[1]);
    }
    assert_eq!(ids[22], ids[23]);
    let known: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(known.len(), 23, "{ids:?}");
    let number = |id: &str, start: &str| {
        let rest = id.strip_prefix(start).unwrap_or_else(|| panic!("{id}"));
        assert!(rest.bytes().all(|byte| byte.is_ascii_digit()), "{id}");
    };
    number(ids[1], "dialog::name:key=0;name:key=2;");
    // A text or what a control begins with changes the number alone, and the forms have none. So
    // the host finds a form again after somebody else has changed the record.
    for at in [12, 14, 16] {
        let bare = |id: &str| id.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
        assert_eq!(bare(ids[at]), bare(ids[at + 1]));
    }
    let forms = page.nodes.iter().filter(|node| node.tag == "form");
    let forms: Vec<_> = forms.filter_map(|node| node.get("id")).collect();
    assert_eq!(
        forms
            .iter()
            .filter(|id| **id == "dialog::name:key=4;-name")
            .count(),
        2,
        "{forms:?}"
    );
    // The form of one record has not the id of the dialog of another.
    assert!(forms.contains(&"dialog::pair:one=Boat;-pair"), "{forms:?}");
    number(ids[18], "dialog::pair:one=Boat;");
    number(ids[19], "dialog::pair:one=Boat-pair;");
    assert!(forms.iter().all(|form| !ids.contains(form)));
}

#[test]
fn a_case_gets_the_page_that_the_host_answers() {
    let (app, dir) = asking();
    std::fs::write(dir.path().join("after.escript"), AFTER).unwrap();
    runtime::tool(&app, "escript", dir.path(), &["after.escript".into()]).unwrap();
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
    let (app, dir) = asking();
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
        Answer({tasks, <<"a b">>}, {error, nil}),
        'aiv@html':answer('aivapp@@site':view(home), fun(_) -> true end, fun(_, _, _) -> [] end, <<>>, {error, nil}, <<"Booked.">>)])).
"##;

/// The judge accepts a form with every control, also after a refusal, and says what a person
/// gets from it.
#[test]
fn a_form_says_its_labels_its_choices_and_what_is_wrong() {
    let trees = trees(&forms());
    for text in &trees {
        let page = tree::read(text).unwrap();
        let found: Vec<_> = rules::judge(&page, None, None)
            .into_iter()
            .map(|one| one.message)
            .collect();
        // The frame has no heading, and the form starts with one of the second level.
        assert_eq!(
            found,
            ["The page has no html.h1. Put one in main: that says what the page is about."]
        );
    }
    let said = tree::read(&trees[1]).unwrap().lines;
    let expected = "page T
 language en
 main
  form
   heading 2 Book
   textbox Name
    required
    wrong
    text As in your passport
    text Fill this in.
   textbox Note
    value a b
   radiogroup Size
    required
    wrong
    text Pick one
    text Choose one.
    text Size
    radio Small
    radio Large & wide
   combobox Cabin
    wrong
    text Choose one.
    option
    option Small
    option Large & wide
   textbox Seats
    required
    wrong
    value 1x
    text Write a number.
   date Day
    wrong
    text Fill this in.
   checkbox With insurance
    text Free
   group Tags
    text Tags
    checkbox Small
     checked
    checkbox Large & wide
   text Now
   link leave
    to /
   button Book now
   button Book later";
    assert_eq!(said, expected, "{said}");
    let said = tree::read(trees.last().unwrap()).unwrap().lines;
    let expected = "page T
 language en
 main
  form
   textbox Your key
    required
   button Sign in
  form
   button Sign out";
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
        return out.text(depth, node.text);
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
        // The words of a field, which only our lines leave to the field.
        "note" => String::new(),
        role => role.to_owned(),
    };
    let shown = !role.is_empty();
    if shown {
        let has = |name: &str| node.get(name).is_some();
        let state = state(
            node.required,
            has("aria-invalid"),
            has("checked"),
            node.notes,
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

fn value(value: &Value) -> String {
    value["value"].as_str().unwrap_or_default().to_owned()
}

/// Whether Chromium says this about a node.
fn is(at: &Value, name: &str) -> bool {
    let mut all = at["properties"].as_array().into_iter().flatten();
    let own = all.find(|one| one["name"] == name);
    own.is_some_and(|one| one["value"]["value"] == true || one["value"]["value"] == "true")
}

/// The role that Chromium gives, in the words of our tree.
fn their_role(at: &Value) -> String {
    let role = value(&at["role"]);
    match role.as_str() {
        // No screen reader says where a group of rows begins.
        "RootWebArea" | "generic" | "none" | "rowgroup" | "LabelText" | "Legend"
        | "MenuListPopup" => "".into(),
        "Figcaption" => "figcaption".into(),
        "DescriptionList" => "terms".into(),
        "LineBreak" => "break".into(),
        "Date" => "date".into(),
        "DisclosureTriangle" | "DisclosureTriangleGrouped" => "summary".into(),
        "LayoutTable" => "table".into(),
        "LayoutTableRow" => "row".into(),
        "LayoutTableCell" => "cell".into(),
        "heading" => {
            let all = at["properties"].as_array().unwrap();
            let level = all.iter().find(|one| one["name"] == "level").unwrap();
            format!("heading {}", level["value"]["value"])
        }
        other => other.to_owned(),
    }
}

/// The choices inside a label.
fn ticks<'a>(nodes: &BTreeMap<&str, &'a Value>, at: &Value) -> Vec<&'a Value> {
    let ids = at["childIds"].as_array().into_iter().flatten();
    let children = ids.filter_map(|id| nodes.get(id.as_str().unwrap()));
    let own = |at: &&'a Value| match their_role(at).as_str() {
        "checkbox" | "radio" => vec![*at],
        _ => ticks(nodes, at),
    };
    children.flat_map(own).collect()
}

fn theirs(nodes: &BTreeMap<&str, &Value>, at: &Value, depth: usize, out: &mut Lines) {
    let role = their_role(at);
    match role.as_str() {
        "InlineTextBox" | "ListMarker" => return,
        "StaticText" => return out.text(depth, &value(&at["name"])),
        _ => {}
    }
    // It leaves the plain words of a choice out beside it, and gives what looks another way twice.
    if at["role"]["value"] == "LabelText" {
        let ticks = ticks(nodes, at);
        if !ticks.is_empty() {
            return ticks.iter().for_each(|at| theirs(nodes, at, depth, out));
        }
    }
    let shown = !role.is_empty() && at["ignored"] == false;
    if shown {
        let name = value(&at["name"]);
        let state = state(
            is(at, "required"),
            is(at, "invalid"),
            is(at, "checked"),
            &value(&at["description"]),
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

/// What Chromium says about a page in the lines of ours. It leaves out what the lines leave
/// out: how a word looks, the text that is the name of the part around it, and the words that
/// belong to a control or a table and stand beside it.
fn their_lines(
    nodes: &BTreeMap<&str, &Value>,
    at: &Value,
    (depth, named): (usize, bool),
    notes: &[&Value],
    out: &mut Lines,
) {
    let role = their_role(at);
    match role.as_str() {
        "InlineTextBox" | "ListMarker" | "caption" | "break" => return,
        "StaticText" if named => return,
        "StaticText" => return out.text(depth, &value(&at["name"])),
        _ if notes.contains(&&at["backendDOMNodeId"]) => return,
        _ => {}
    }
    let label = matches!(at["role"]["value"].as_str(), Some("LabelText" | "Legend"));
    let quiet = "paragraph list sectionheader sectionfooter strong emphasis code mark subscript superscript time";
    let shown = !role.is_empty() && at["ignored"] == false;
    let shown = shown && !quiet.split(' ').any(|quiet| quiet == role);
    let mut inside = (depth, named || label);
    if shown {
        out.node(depth, &role, &value(&at["name"]));
        for (name, word) in [
            ("required", "required"),
            ("invalid", "wrong"),
            ("checked", "checked"),
            ("pressed", "pressed"),
            ("disabled", "disabled"),
        ] {
            if is(at, name) {
                out.node(depth + 1, word, "");
            }
        }
        if role == "textbox" && !value(&at["value"]).is_empty() {
            out.node(depth + 1, "value", &value(&at["value"]));
        }
        out.text(depth + 1, &value(&at["description"]));
        let by_content = "link term cell columnheader rowheader button option summary";
        let by_content =
            role.starts_with("heading ") || by_content.split(' ').any(|own| own == role);
        inside = (depth + 1, by_content);
    }
    if matches!(role.as_str(), "textbox" | "date" | "option") {
        return;
    }
    for child in at["childIds"].as_array().into_iter().flatten() {
        if let Some(child) = nodes.get(child.as_str().unwrap()) {
            their_lines(nodes, child, inside, notes, out);
        }
    }
}

/// Our lines without those that Chromium has elsewhere: the address of a link, the language,
/// the size of a cell, the choice of a select and the day in a date.
fn our_lines(page: &str) -> Lines {
    let mut out = Lines::default();
    let mut above = vec![""];
    for line in page.lines().skip(1) {
        let text = line.trim_start_matches(' ');
        let depth = line.len() - text.len();
        let (role, name) = text.split_once(' ').unwrap_or((text, ""));
        above.truncate(depth);
        match role {
            "text" => out.text(depth - 1, name),
            "to" | "language" | "address" | "columns" | "rows" | "chosen" | "current" => {}
            "value" if matches!(above.last(), Some(&"date" | &"progressbar")) => {}
            "heading" => {
                let (level, name) = name.split_once(' ').unwrap_or((name, ""));
                out.node(depth - 1, &format!("heading {level}"), name);
            }
            _ => out.node(depth - 1, role, name),
        }
        above.push(role);
    }
    out
}

/// Every role and every name that Chromium gives, for the four pages of the example and for
/// random ones that the types accept. And the same for the lines that an author reads.
#[test]
#[ignore = "requires Chromium"]
fn chromium_gives_the_same_tree() {
    let mut texts = texts(&example().1);
    // It has drawings from files, local forms and parts with the name of their heading.
    texts.extend(self::texts(&site("../../bench/pages/ebb/site").1));
    texts.extend(forms());
    // The deepest page that the judge accepts.
    texts.extend(pages(DEEP, &["fits".into()]));
    // Each gives 200 pages. The full comparison in the book has 15.
    let seeds = std::env::var("AIV_JUDGE_SEEDS").map_or(4, |seeds| seeds.parse().unwrap());
    for seed in 1..=seeds {
        let (source, names) = generated(200, seed);
        texts.extend(pages(&source, &names));
    }
    let browser = browser::Browser::start();
    let tab = browser.tab("");
    let frame = tab.call("Page.getFrameTree", json!({}));
    let (mut nodes, mut lines, mut wrong, mut vast) = (0, 0, Vec::new(), 0);
    let trees = trees(&texts);
    for (at, text) in texts.iter().enumerate() {
        let page = tree::read(&trees[at]).unwrap();
        // Chromium reads a hundred parts for a name and leaves out the rest. The quotes of a q are
        // four more.
        let named = "heading link cell rowheader columnheader term button summary table";
        let long = |(at, node): (usize, &tree::Node)| {
            let quotes = page.nodes[at..node.end].iter().filter(|one| one.tag == "q");
            let parts = node.end - at + 4 * quotes.count();
            named.split(' ').any(|role| role == node.role) && parts > 100
        };
        if page.nodes.iter().enumerate().any(long) {
            vast += 1;
            continue;
        }
        let mut own = Lines::default();
        ours(&page, page.find("body").unwrap(), 0, &mut own);
        // What a closed part holds comes once a person opens it, and the judge has it at once.
        let html = unmarked(text)
            // Of the workshops of Ebb Press a browser keeps one open.
            .replace("<details name=\"workshop\"", "<details")
            .replace("<details", "<details open=\"\"")
            .replace("<dialog popover=\"\"", "<dialog open=\"\"")
            .replace("<div popover=\"\"", "<div popover=\"manual\"");
        tab.call(
            "Page.setDocumentContent",
            json!({"frameId":frame["frameTree"]["frame"]["id"], "html":html}),
        );
        tab.js("document.querySelectorAll('[popover]').forEach(one => one.showPopover())");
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
        let notes: Vec<_> = all
            .iter()
            .flat_map(|node| node["properties"].as_array().into_iter().flatten())
            .filter(|one| one["name"] == "describedby")
            .flat_map(|one| {
                one["value"]["relatedNodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
            })
            .map(|node| &node["backendDOMNodeId"])
            .collect();
        let mut said = Lines::default();
        their_lines(&by_id, &all[0], (0, false), &notes, &mut said);
        // Chromium takes a table with one cell for a way to place things, and a heading in it for
        // a cell. The judge refuses such a page, because it has no data.
        let placing = all
            .iter()
            .any(|node| node["role"]["value"] == "LayoutTableCell");
        // And it drops a space that stands alone between two elements, if one of them has a
        // drawing or an amount and no text. The name of the part around them keeps ours.
        let gap = |text: &str| !text.is_empty() && text.trim().is_empty();
        let mut between = html.split('>').filter_map(|text| text.split_once('<'));
        let gaps = (html.contains("<svg") || html.contains("<progress"))
            && between.any(|(text, _)| gap(&text.replace("&#13;", " ")));
        let cells = |lines: Vec<String>| -> Vec<String> {
            let cell = |line: String| {
                let line = match placing {
                    true => {
                        line.replacen("rowheader", "cell", 1)
                            .replacen("columnheader", "cell", 1)
                    }
                    false => line,
                };
                let text = line.trim_start();
                match gaps {
                    true => line[..line.len() - text.len()].to_owned() + &text.replace(' ', ""),
                    false => line,
                }
            };
            lines.into_iter().map(cell).collect()
        };
        let both = [
            (cells(own.whole()), cells(other.whole())),
            (cells(our_lines(page.lines).whole()), cells(said.whole())),
        ];
        nodes += both[0].0.len();
        lines += both[1].0.len();
        for (own, other) in both.into_iter().filter(|(own, other)| own != other) {
            let line = own
                .iter()
                .zip(&other)
                .position(|(a, b)| a != b)
                .unwrap_or(own.len().min(other.len()));
            let near = |lines: &[String]| {
                lines[line.saturating_sub(3)..lines.len().min(line + 2)].join("\n")
            };
            let file = std::env::temp_dir().join(format!("judge-{at}.html"));
            std::fs::write(&file, &html).unwrap();
            wrong.push(format!(
                "{}\nours\n{}\nChromium\n{}",
                file.display(),
                near(&own),
                near(&other)
            ));
        }
    }
    println!(
        "{} · {} pages, {nodes} nodes, {lines} lines, {} differences, {vast} pages with a name of more than 100 parts left out",
        browser.version(),
        texts.len() - vast,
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

/// A text, and what takes no list.
const NO_LIST: [&str; 7] = ["", "br", "hr", "progress", "path", "circle", "rect"];

/// The judged program is the shipped one. Without its marks each page is, byte for byte, what
/// the program writes, and the program has no mark. The random pages have every element.
#[test]
fn the_judge_reads_the_page_that_the_program_writes() {
    let mut seen = std::collections::BTreeSet::new();
    let mut read = |judged: &judged::Judged, at: usize, written: &str| {
        let (text, parts) = (judged.text(at), judged.tree(at));
        assert!(!written.contains(aiv_core::erlang::PLACE));
        assert_eq!(unmarked(&text), written);
        let page = tree::read(&parts).unwrap();
        // Every element that takes a list says where it was built.
        let placed = |node: &tree::Node| node.place.is_some() || NO_LIST.contains(&node.tag) || node.toggle();
        let body = page.find("body").unwrap();
        assert!(page.nodes[body..].iter().all(placed), "{text}");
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
    let written = names.iter().enumerate();
    for (at, name) in written.filter(|(_, name)| *name != "/search/") {
        let file = match name.strip_prefix('/') {
            Some(folder) => format!("{folder}index.html"),
            None => name.clone(),
        };
        read(
            &judged,
            at,
            &std::fs::read_to_string(built.folder.join(file)).unwrap(),
        );
    }
    // A message position has no tag of its own. Without a reply it must
    // leave the surrounding nodes adjacent in the judged and shipped pages.
    let app = checked(
        r#"main!Print = pending |> html.render print
pending = Html(lang: "en", title: "T", head: [], before: [], main: [html.p("A"), html.page_message, html.p("B")], after: [])
"#,
    );
    let judged = judged::judged(&app, None, &equations(&["pending".into()], false)).unwrap();
    let written = printed(&app);
    assert!(written.contains("<p>A</p><p>B</p>"), "{written}");
    read(&judged, 0, written.trim_end_matches('\n'));
    let (source, names) = generated(150, 7);
    let app = checked(&source);
    let judged = judged::judged(&app, None, &equations(&names, false)).unwrap();
    let written = printed(&app);
    let written = written.split_inclusive("</html>\n");
    let written: Vec<_> = written.map(|page| page.trim_end_matches('\n')).collect();
    assert_eq!(judged.names().len(), written.len());
    for (at, written) in written.into_iter().enumerate() {
        read(&judged, at, written);
    }
    let every = [
        "Inside(FlowContent, WithCaption, Around(WithLinks(NoBox), NoForm))",
        "InList(Around(WithLinks(NoBox), NoForm))",
        "InTerms(Around(WithLinks(NoBox), NoForm))",
        "InTable(Around(WithLinks(NoBox), NoForm))",
        "InRows(Around(WithLinks(NoBox), NoForm))",
        "InRow(Around(WithLinks(NoBox), NoForm))",
        "Inside(FlowContent, NoCaption, Around(WithLinks(InBox), NoForm))",
        "InDrawing",
        "InDetails",
    ];
    for (name, _) in every
        .iter()
        .flat_map(|place| fitting(place))
        .filter(|(name, _)| *name != "text" && !ASKS.contains(name))
    {
        let tag = match name {
            // The first is checked between the two paragraphs above, the next one in the examples
            // of the guide, and the last one is no element.
            "page_message" | "inline" | "named_by" => continue,
            "popover" => "div",
            "close" => "button",
            "group" => "section",
            "toggle" => "input",
            "shape" => "path",
            name => name,
        };
        assert!(seen.contains(tag), "{name}");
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
    let mut texts = vec![page(body)];
    texts.extend(
        [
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
        ]
        .map(page),
    );
    texts.push(format!("{}<p></p>", texts[0]));
    let trees = trees(&texts);
    let read = tree::read(&trees[0]).unwrap();
    let paragraph = read.find("p").unwrap();
    assert_eq!(
        (
            read.nodes[paragraph].get("id"),
            read.nodes[paragraph + 1].text
        ),
        (Some("a&b"), "<b> \"c\"\rd")
    );
    assert_eq!(read.nodes[read.find("pre").unwrap() + 1].text, "\nd");
    for (text, tree) in texts.iter().zip(&trees).skip(1) {
        assert_eq!(tree, "", "{text}");
    }
}

/// What a person hears is what a case can hold: the lines of a page, copied into a case of the
/// same page, hold, whatever stands in it.
#[test]
fn a_page_holds_its_own_lines() {
    let (mut source, names) = generated(150, 11);
    source += "held page =\n  lines = page |> html.heard json.split(\"\\n\")\n  html.expect(page, lines)\n";
    for name in &names {
        source += &format!("case_{name} = held({name})\n");
    }
    let mut sources = BTreeMap::from([("main".to_owned(), source)]);
    let form = FORM.replace("'aiv/day'", "'aiv/day','aiv/json'");
    let app = project::check_config(&form, &mut sources, &Default::default()).unwrap();
    let cases: Vec<_> = names.iter().map(|name| format!("case_{name}")).collect();
    let judged = judged::judged(&app, None, &equations(&cases, true)).unwrap();
    assert_eq!(judged.cases(), 150);
    let mut lines = 0;
    for at in 0..judged.cases() {
        let tree = judged.tree(at);
        lines += tree::read(&tree).unwrap().lines.lines().count();
        if let Some(missing) = judged.missing(at) {
            let own = tree::read(&tree).unwrap().lines;
            panic!(
                "{}: {} in {:?}\n{own}",
                missing.why, missing.line, missing.around
            );
        }
    }
    assert!(lines > 1000, "{lines}");
}

const DEEP: &str = "main!Print = \"\" |> print
fits = page(508)
cut = page(509)
page n = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1(\"A\"), nest(n)], after: [])
nest n =
  n == 0 -> html.p(\"end\")
  _ -> html.div([nest(n - 1)])
";

/// Chromium keeps 512 elements open, and the judge refuses a page with more. So it never
/// describes a tree that no browser has.
#[test]
fn a_chain_that_a_browser_cuts_is_refused() {
    let texts = trees(&pages(DEEP, &["fits".into(), "cut".into()]));
    let said = |text| {
        rules::judge(&tree::read(text).unwrap(), None, None)
            .into_iter()
            .map(|one| one.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(said(&texts[0]), Vec::<String>::new());
    let end = |text| tree::read(text).unwrap().lines.contains("text end");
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
page n = Html(lang: \"en\", title: \"T\", head: [], before: [], main: [html.h1(\"A\"), html.table([html.thead(html.tr([html.th(\"Id\"), html.th(\"Name\"), html.th(\"Mail\"), html.th(\"Total\")])), html.tbody(rows(n))])], after: [])
rows n =
  n == 0 -> []
  _ -> [html.tr([html.class(\"row\"), html.td(f\"$n:d\"), html.td(html.a(html.path([\"people\", f\"$n:d\"]), f\"Name <$n:d> & Co\")), html.td(f\"person$n:d@example.org\"), html.td(\"12.50\")]), ..rows(n - 1)]
";
    let texts = pages(source, &["small".into(), "large".into()]);
    let (trees, times) = read_trees(&texts, true);
    let time = |at: usize| {
        let once = |_| {
            let start = std::time::Instant::now();
            let page = tree::read(&trees[at]).unwrap();
            assert!(rules::judge(&page, None, None).is_empty());
            start.elapsed().as_secs_f64()
        };
        let judged = (0..5).map(once).reduce(f64::min).unwrap();
        (judged, times[at])
    };
    let (small, large) = (time(0), time(1));
    let whole = unmarked(&texts[1]).len();
    println!("{whole} bytes, {} with the places", texts[1].len());
    println!(
        "1,000 rows {:.0} ms and 4,000 rows {:.0} ms to judge, {:.0} and {:.0} ms to read",
        small.0 * 1e3,
        large.0 * 1e3,
        small.1 * 1e3,
        large.1 * 1e3
    );
    let grows = texts[1].len() as f64 / texts[0].len() as f64;
    assert!(large.0 / small.0 < 2.5 * grows, "{small:?} {large:?}");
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
    let all = [
        ("<footer>N</footer>y", "N y"),
        (
            "<q>x</q><button type=\"button\" popovertarget=\"a\">y</button>z",
            "“x” y z",
        ),
        // Such a group takes no name from what is in it.
        (
            "x<section role=\"group\"><nav aria-label=\"N\">c</nav></section>",
            "x",
        ),
        (
            "x<section role=\"group\" aria-label=\"N\">c</section>",
            "x N",
        ),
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
    ];
    let texts = all.map(|(link, _)| text(&format!("<a href=\"/a\">{link}</a>")));
    for ((link, name), tree) in all.iter().zip(trees(&texts)) {
        let page = tree::read(&tree).unwrap();
        assert_eq!(page.name(page.find("a").unwrap()), *name, "{link}");
    }
}

/// A `mark` stands for any element that holds what a person does in it.
#[test]
fn a_part_that_holds_what_a_person_does_needs_an_id() {
    let all = [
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
    ];
    let texts: Vec<_> = all.iter().map(|(body, _)| text(body)).collect();
    for ((body, expected), tree) in all.iter().zip(trees(&texts)) {
        let page = tree::read(&tree).unwrap();
        let found: Vec<_> = rules::kept(&page, "mark details")
            .into_iter()
            .map(|one| one.message)
            .collect();
        let tags: Vec<_> = found
            .iter()
            .map(|message| message["This html.".len()..].split(' ').next().unwrap())
            .collect();
        assert_eq!(tags, *expected, "{body}");
    }
}
