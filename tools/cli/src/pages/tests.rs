//! Both directions of an address over generated values, in one process of Erlang, with the
//! module that the Kit makes of a contract and its type.
use std::collections::BTreeMap;

const CONFIG: &str = "entry = 'site'
[modules.sitemap]
[modules.site]
exports = ['view']
imports = ['aiv/html', 'sitemap']
[pages]
module = 'sitemap'
view = 'site.view'
session_minutes = 720
page.Home.path = '/'
page.Pricing.path = '/pricing/'
page.Post.path = '/blog/{slug}'
page.NewPost.path = '/blog/new'
page.Member.path = '/teams/{team}/{role}/{name}/{active}'
page.Tasks.path = '/tasks'
page.Tasks.state = { sort = 'Due', page = '1', tags = 'none', team = 'none' }
";
const TYPES: &str = "Page = Home | Pricing | Post(slug String) | NewPost | Member(team Int, role Role, name Name, active Bool) | Tasks(sort Sort, page Int, tags List(String), team Result(Int, Nil))
Sort = Due | HighestPrice
Role = Editor | Owner
Name = Name(String)
";
const VIEW: &str = "view page = case page
  Home | _ -> Html(lang: \"en\", title: \"\", head: [], before: [], main: [], after: [])
";

#[test]
fn one_page_has_one_address_and_one_address_one_page() {
    let sources = [("sitemap", TYPES), ("site", VIEW)];
    let mut sources =
        BTreeMap::from(sources.map(|(name, text)| (name.to_owned(), text.to_owned())));
    let app = crate::project::check_config(CONFIG, &mut sources, &Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    crate::runtime::compile(&app, dir.path()).unwrap();
    std::fs::write(dir.path().join("both.escript"), BOTH).unwrap();
    crate::runtime::tool(&app, "escript", dir.path(), &["both.escript".into()]).unwrap();
}

const BOTH: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main(_) ->
    %% The packager keeps what the program calls, so take the whole module.
    P = 'aiv@pages',
    {ok, P, Beam} = compile:file("aiv@pages.erl", [binary, report_errors]),
    {module, P} = code:load_binary(P, "", Beam),
    Odd = [<<>>, <<"/">>, <<"?">>, <<"#">>, <<"%">>, <<"%2F">>, <<".">>, <<"..">>, <<"...">>, <<"../..">>, <<"~">>, <<"~~">>, <<"~new">>, <<"new">>,
           <<"a b+c">>, <<"é/ü"/utf8>>, <<"日本語 🚢"/utf8>>, <<0>>, <<"\r\n">>, <<"a&b=c">>, <<"\\">>, <<"%zz">>, <<"//x">>, binary:copy(<<"x/">>, 20000)],
    rand:seed(exsss, {3, 1, 4}),
    One = fun(L) -> lists:nth(rand:uniform(length(L)), L) end,
    Text = fun() -> case rand:uniform(2) of 1 -> One(Odd); _ -> unicode:characters_to_binary([rand:uniform(16#D7FF) || _ <- lists:seq(1, rand:uniform(9))]) end end,
    Int = fun() -> One([0, 1, -1, rand:uniform(1 bsl 80) - (1 bsl 79)]) end,
    Page = fun(1) -> home; (2) -> pricing; (3) -> new_post; (4) -> {post, Text()};
              (5) -> {member, Int(), One([editor, owner]), {name, Text()}, One([true, false])};
              (6) -> {tasks, One([due, highest_price]), Int(), [Text() || _ <- lists:seq(1, rand:uniform(4) - 1)], One([{error, nil}, {ok, Int()}])} end,
    Pages = lists:usort([{post, T} || T <- Odd] ++ [{member, 1, owner, {name, T}, true} || T <- Odd] ++ [Page(rand:uniform(6)) || _ <- lists:seq(1, 4000)]),
    Addresses = [begin
        {url, Address} = P:address(Own),
        {Own, {ok, Own}} = {Own, P:read(Address)},
        %% A browser keeps every character of it.
        true = lists:all(fun(C) -> C > 32 andalso C < 127 andalso not lists:member(C, "\"<>\\^`{|}#") end, binary_to_list(Address)),
        [] = [Part || Part <- binary:split(hd(binary:split(Address, <<"?">>)), <<"/">>, [global]), lists:member(Part, [<<".">>, <<"..">>])],
        Address
    end || Own <- Pages],
    true = length(lists:usort(Addresses)) =:= length(Pages),
    Start = {tasks, due, 1, [], {error, nil}},
    [{Other, Wanted} = {Other, P:read(Other)} || {Other, Wanted} <- [
        {<<"/pricing">>, {ok, pricing}}, {<<"/%70ricing/">>, {ok, pricing}}, {<<"/pricing/?utm_source=x">>, {ok, pricing}},
        {<<"/tasks?page=2&sort=highest-price">>, {ok, {tasks, highest_price, 2, [], {error, nil}}}},
        {<<"/tasks/?page=1&sort=due">>, {ok, Start}}, {<<"/tasks/?page=x&sort=later&team=&tags">>, {ok, {tasks, due, 1, [<<>>], {error, nil}}}},
        {<<"/tasks/?page=2&page=3">>, {ok, Start}}, {<<"/tasks/?tags=a+b&tags=%2B">>, {ok, {tasks, due, 1, [<<"a b">>, <<"+">>], {error, nil}}}},
        {<<"/tasks/?tags=%ff&page=007">>, {ok, {tasks, due, 7, [], {error, nil}}}},
        {<<"/blog/new">>, {ok, new_post}}, {<<"/blog/~new">>, {ok, {post, <<"new">>}}}, {<<"/blog/~first">>, {ok, {post, <<"first">>}}},
        {<<"/teams/x/owner/a/true/">>, {error, nil}}, {<<"/teams/1/boss/a/true/">>, {error, nil}}, {<<"/teams/1/owner/a/yes/">>, {error, nil}},
        {<<"/Pricing/">>, {error, nil}}, {<<"/blog/">>, {error, nil}}, {<<"/blog/a/b/">>, {error, nil}}, {<<"/blog/%zz/">>, {error, nil}}, {<<"/blog/%ff/">>, {error, nil}},
        {<<"//evil.example/">>, {error, nil}}, {<<"pricing">>, {error, nil}}, {<<>>, {error, nil}}]],
    io:format("ok ~b~n", [length(Pages)]).
"##;

#[cfg(feature = "server")]
const ASKS: &str = "Act = Rename(key String, title String) | Sign | Mark(key note.Key) | BookASeat(size Size, seats Int, on Day, insured Bool, note Result(String, Nil), name Name, tags List(String), later Result(Day, Nil))
Size = Small | ExtraLarge
Name = Name(String)
";
#[cfg(feature = "server")]
const SITE: &str = "view!Read<note> which = case which
  Home -> Ok(shown(note.get(note.key(\"9\"))))
  Notices -> Ok(notices([html.details(html.summary(\"Updates\"), html.div(html.page_message))], []))
  Repeated -> Ok(notices([html.page_message], [html.page_message]))
notices before after = Html(lang: \"en\", title: \"News\", head: [], before:, main: [row(\"2\")], after:)
shown _ = [html.div([html.id(\"a\"), row(\"1\")]), html.div([html.id(\"b\"), row(\"2\")]), row(\"3\"), html.button(Mark(note.key(\"9\")), \"Mark\")] |> frame
enter _ = frame(html.sign_in(\"Unknown key\", signing))
signing token = [ui.password(token, \"Key\", []), html.form_error, html.submit(\"Sign in\")]
row key = html.form(Rename(key, title: \"old\"), renaming(key))
renaming _ title key =
  notice = case key
    \"1\" -> []
    \"2\" -> [html.details(html.summary(\"Help\"), html.div(html.form_error))]
    _ -> [html.form_error, html.div(html.form_error)]
  [ui.input(title, \"Title\", []), ..notice, html.submit(\"Rename\")]
done act _ _ = case act
  Mark(_) -> html.done(Home, \"Published.\")
  Rename(..) -> html.go(Home)
  Sign -> html.go(Home)
  BookASeat(..) -> html.go(Home)
refused _ _ _ = html.refused(\"no\")
say trouble _ = case trouble
  Empty -> \"empty\"
  NoNumber -> \"number\"
  NoDay -> \"day\"
  NoChoice -> \"choice\"
  Stale -> \"stale\"
  SentBefore -> \"before\"
  Unknown -> \"unknown\"
frame main = Html(lang: \"en\", title: \"\", head: [], before: [], main:, after: [])
";
#[cfg(feature = "server")]
const WITH_ACTS: &str = "entry = 'rule'
[encryption]
cipher = 'aes-256-gcm'
key_id = 'v1'
key_env = 'AIV_KEY'
[postgres]
role = 'aiv_notes'
[modules.rule]
exports = ['main']
imports = ['domain']
[modules.domain]
[access]
form = 'access/note'
publish = 'state'
minimum = 1
[web]
form = 'web/notes'
base = '/notes'
[modules.sitemap]
[modules.asks]
imports = ['aiv/day', 'aiv/store/note']
[modules.site]
exports = ['view', 'done', 'refused', 'say', 'enter']
imports = ['aiv/html', 'aiv/store/note', 'asks', 'sitemap']
grants = ['Read<note>']
[pages]
module = 'sitemap'
view = 'site.view'
session_minutes = 720
sign_in = 'site.enter'
page.Home.path = '/'
page.Notices.path = '/notices'
page.Repeated.path = '/repeated'
[acts]
module = 'asks'
done = 'site.done'
refused = 'site.refused'
say = 'site.say'
does = { Mark = 'note.publish' }
";

/// Every act comes back from its own form, and a refusal goes to the form that was sent.
#[cfg(feature = "server")]
#[test]
fn an_act_comes_back_from_its_form_and_a_refusal_goes_to_it() {
    let sources = [
        ("sitemap", "Page = Home | Notices | Repeated\n"),
        ("asks", ASKS),
        ("site", SITE),
        (
            "domain",
            "State = Draft | Published\nNote(title String, state State)\n",
        ),
        ("rule", "main next Note = next.title != \"\"\n"),
    ];
    let mut sources =
        BTreeMap::from(sources.map(|(name, text)| (name.to_owned(), text.to_owned())));
    let app = crate::project::check_config(WITH_ACTS, &mut sources, &Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    crate::runtime::compile(&app, dir.path()).unwrap();
    std::fs::write(dir.path().join("sent.escript"), SENT).unwrap();
    crate::runtime::tool(&app, "escript", dir.path(), &["sent.escript".into()]).unwrap();
}

#[cfg(feature = "server")]
const SENT: &str = r##"#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
main(_) ->
    %% The packager keeps what the program calls, so take the whole modules.
    [begin
        {ok, M, Beam} = compile:file(File, [binary, report_errors]),
        {module, M} = code:load_binary(M, "", Beam)
    end || File <- filelib:wildcard("aiv*.erl")],
    P = 'aiv@pages',
    rand:seed(exsss, {3, 1, 4}),
    One = fun(L) -> lists:nth(rand:uniform(length(L)), L) end,
    Text = fun() -> One([<<"a">>, <<" x ">>, <<"&=+%">>, <<"é/ü"/utf8>>, <<"日本語 🚢"/utf8>>, <<0, 1>>, <<"a\nb">>, <<"%zz">>, <<"\"<>'">>]) end,
    Day = fun() -> One([{day, 2024, 2, 29}, {day, 2026, 12, 31}, {day, 1, 1, 1}, {day, 9999, 1, 9}]) end,
    May = fun(F) -> One([{error, nil}, {ok, F()}]) end,
    Act = fun(1) -> {rename, Text(), Text()}; (2) -> sign;
             (3) -> {book_a_seat, One([small, extra_large]), One([0, -7, 1 bsl 70]), Day(), One([true, false]), May(Text), {name, Text()}, [Text() || _ <- lists:seq(1, rand:uniform(3) - 1)], May(Day)} end,
    %% As a browser sends them, with two characters for each line break.
    Body = fun(Own) ->
        {ask, Own, Name, Entries} = P:asked(Own),
        Pairs = [{<<"Act">>, <<Name/binary, " f g">>}, {<<"Version">>, <<"3">>} | [{Field, One1} || {entry, Field, _, _, true, {ok, All}} <- Entries, One1 <- All]],
        iolist_to_binary(lists:join($&, [[K, $=, uri_string:quote(binary:replace(V, <<"\n">>, <<"\r\n">>, [global]))] || {K, V} <- Pairs]))
    end,
    [begin
        Own = Act(rand:uniform(3)),
        {ok, Own, _, <<"f g">>, [{<<"Act">>, _}, {<<"Version">>, <<"3">>} | _]} = P:sent(Body(Own))
    end || _ <- lists:seq(1, 4000)],
    Faults = fun(S) -> {refused, _, _, _, All} = P:sent(iolist_to_binary(["Act=book-a-seat+f&", S])), All end,
    [{Sent, Wanted} = {Sent, Faults(Sent)} || {Sent, Wanted} <- [
        {"size=small&seats=12a&on=2026-02-30&insured=false&insured=true&note=+&name=+&later=", [{<<"seats">>, no_number}, {<<"on">>, no_day}, {<<"name">>, empty}]},
        {"size=tiny&seats=&on=&insured=x&name=Bo&tags=&later=2026-13-01", [{<<"size">>, no_choice}, {<<"seats">>, empty}, {<<"on">>, empty}, {<<"insured">>, stale}, {<<"later">>, no_day}]},
        {"size=small&size=small&seats=" ++ lists:duplicate(500, $9) ++ "&on=+123-01-01&insured=false&name=Bo", [{<<"size">>, stale}, {<<"seats">>, no_number}, {<<"on">>, no_day}]},
        {"", [{F, no_choice} || F <- [<<"size">>, <<"seats">>, <<"on">>, <<"insured">>, <<"name">>]]}]],
    {ok, {book_a_seat, small, 4, {day, 2026, 2, 3}, false, {error, nil}, {name, <<"Bo">>}, [], {error, nil}}, _, _, _} =
        P:sent(<<"Act=book-a-seat+f&size=small&seats=+4+&on=2026-02-03&insured=false&name=Bo&note=">>),
    [stale = P:sent(Gone) || Gone <- [<<>>, <<"Act=gone+f">>, <<"Act=rename">>, <<"Act=rename+f&Act=rename+f">>]],
    %% The page again, with what somebody typed in the form that was sent and in no other one.
    put(aiv_host, spawn_link(fun Host() -> receive {aiv_asked, From, Tag, _} -> From ! {Tag, {error, nil}}, Host() end end)),
    {ok, Page} = 'aivapp@@site':view(home),
    %% The host hears which values the form fixes, and which fields have a control.
    Adds = fun({rename, Key, _}, Fixed, Open) ->
                {[{<<"key">>, Key}], [<<"title">>]} = {Fixed, Open},
                [{<<"Version">>, <<"v", Key/binary>>}];
              (_, [{<<"key">>, <<"9">>}], []) -> [] end,
    On = fun(Where, Refused, Said) -> 'aiv@html':answer(Where, fun(_) -> true end, Adds, P:say(unknown, home), Refused, Said) end,
    Told = fun(Refused, Said) -> On(Page, Refused, Said) end,
    Answer = fun(Refused) -> Told(Refused, <<>>) end,
    Has = fun(Html, Part) -> {Part, true} = {Part, binary:match(Html, Part) =/= nomatch} end,
    Count = fun(Html, Part) -> length(binary:matches(Html, Part)) end,
    Fresh = Answer({error, nil}),
    [Has(Fresh, Part) || Part <- [<<"name=\"Version\" value=\"v1\"">>, <<"<meta name=\"aiv-unknown\" content=\"unknown\"></head>">>]],
    0 = Count(Fresh, <<"aria-invalid">>),
    0 = Count(Fresh, <<"role=\"alert\"">>),
    Empty = Answer({ok, P:refused(P:sent(<<"Act=rename+b-rename&key=2&title=+">>), home)}),
    Has(Empty, <<"<strong id=\"b-rename-title-error\">empty</strong><input type=\"text\" id=\"b-rename-title\" name=\"title\" aria-required=\"true\" aria-describedby=\"b-rename-title-error\" aria-invalid=\"true\" autofocus=\"\" value=\" \">">>),
    {1, 1, 2} = {Count(Empty, <<"aria-invalid">>), Count(Empty, <<"autofocus">>), Count(Empty, <<"value=\"old\"">>)},
    Has(Empty, <<"<details><summary>Help</summary><div></div></details>">>),
    0 = Count(Empty, <<"role=\"alert\"">>),
    Sent = [{<<"key">>, <<"1">>}, {<<"title">>, <<"<new>">>}],
    Taken = Answer({ok, P:refused({{wrong, <<"title">>, <<"taken">>}, <<"rename">>, <<"a-rename">>, Sent}, home)}),
    [Has(Taken, Part) || Part <- [<<"<strong id=\"a-rename-title-error\">taken</strong>">>, <<"value=\"&lt;new&gt;\"">>]],
    %% Words for the whole form, or for a field that it does not show, stand at its start.
    [begin
        Whole = Answer({ok, P:refused({Why, <<"rename">>, <<"a-rename">>, Sent}, home)}),
        Has(Whole, <<"id=\"a-rename\"><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">", Words/binary, "</p>">>),
        {0, 1, 1} = {Count(Whole, <<"aria-invalid">>), Count(Whole, <<"autofocus">>), Count(Whole, <<"&lt;new&gt;">>)}
    end || {Why, Words} <- [{{refused, <<"closed">>}, <<"closed">>}, {{wrong, <<"key">>, <<"gone">>}, <<"gone">>}, {stale, <<"stale">>}]],
    %% The second form has a place for its alert, inside a closed section.
    Second = [{<<"key">>, <<"2">>}, {<<"title">>, <<"my <edit>">>}],
    [begin
        Placed = Answer({ok, P:refused({Why, <<"rename">>, <<"b-rename">>, Second}, home)}),
        Has(Placed, <<"value=\"my &lt;edit&gt;\"></div><details open=\"\"><summary>Help</summary><div><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">", Words/binary, "</p></div></details><button>Rename</button>">>),
        {1, 1, 2} = {Count(Placed, <<"role=\"alert\"">>), Count(Placed, <<"autofocus">>), Count(Placed, <<"value=\"old\"">>)}
    end || {Why, Words} <- [{{refused, <<"<closed> &">>}, <<"&lt;closed&gt; &amp;">>}, {{wrong, <<"key">>, <<"gone">>}, <<"gone">>}, {stale, <<"stale">>}]],
    %% A page case hears one alert inside the same group, with the original words.
    Example = 'aiv@html':after_refused(Page, P:asked({rename, <<"2">>, <<"edit">>}), {refused, <<"<closed> &">>}),
    Heard = 'aiv@html':heard(Example),
    1 = Count(Heard, <<"alert\n">>),
    Has(Heard, <<"summary Help\n    alert\n     text <closed> &">>),
    %% A sign-in has its own alert. Two places in another form leave one alert at its start.
    Unknown = P:refused({unknown, <<>>, <<>>, []}, home),
    Login = 'aiv@html':answer('aivapp@@site':enter(home), fun(_) -> true end, fun(_, _, _) -> [] end, <<>>, {ok, Unknown}, <<>>),
    Has(Login, <<"autocomplete=\"current-password\"></div><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">Unknown key</p><button>Sign in</button>">>),
    Twice = Answer({ok, P:refused({stale, <<"rename">>, <<"rename">>, [{<<"key">>, <<"3">>}]}, home)}),
    Has(Twice, <<"id=\"rename\"><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">stale</p>">>),
    [{1, 1} = {Count(Html, <<"role=\"alert\"">>), Count(Html, <<"autofocus">>)} || Html <- [Login, Twice]],
    %% A form that the page does not have any more gets nothing, and no neighbour does. The words
    %% stand at the start of the page then, as those about an act that is done.
    [begin
        [Head, Rest] = binary:split(Fresh, <<"<main>">>),
        Top = <<Head/binary, "<main><p role=\"", Role/binary, "\" tabindex=\"-1\" autofocus=\"\">", Words/binary, "</p>", Rest/binary>>,
        Top = Shown
    end || {Role, Words, Shown} <- [
        {<<"alert">>, <<"stale">>, Answer({ok, P:refused({stale, <<"rename">>, <<"c-rename">>, Sent}, home)})},
        {<<"alert">>, <<"stale">>, Answer({ok, P:refused(P:sent(<<"Act=rename+c-rename&key=2&title=+">>), home)})},
        {<<"status">>, <<"Saved &lt;it&gt;.">>, Told({error, nil}, <<"Saved <it>.">>)}]],
    Button = Answer({ok, P:refused({{refused, <<"no">>}, <<"mark">>, <<"mark">>, []}, home)}),
    Has(Fresh, <<"<form method=\"post\"><input type=\"hidden\" name=\"Act\" value=\"mark mark\" autocomplete=\"off\"><input type=\"hidden\" name=\"key\" value=\"9\" autocomplete=\"off\"><button>Mark</button></form>">>),
    Has(Button, <<"<form method=\"post\"><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">no</p>">>),
    %% A page can put a status or an alert outside main. A form still has its own place.
    {ok, Notices} = 'aivapp@@site':view(notices),
    {ok, Repeated} = 'aivapp@@site':view(repeated),
    H = 'aiv@html',
    Saved = <<"Saved <it>.">>,
    Missing = {ok, P:refused({stale, <<"sign">>, <<"sign">>, []}, home)},
    [begin
        Shown = On(Notices, Failure, Message),
        Other = On(Repeated, Failure, Message),
        Has(Shown, <<"<body><details open=\"\"><summary>Updates</summary><div><p role=\"", Role/binary, "\" tabindex=\"-1\" autofocus=\"\">", Words/binary, "</p></div></details><main>">>),
        {1, 1, 1} = {Count(Shown, Words), Count(Shown, <<"autofocus">>), Count(Shown, <<"value=\"old\"">>)},
        Has(H:heard(Case), <<"summary Updates\n  ", Role/binary, "\n   text ", Plain/binary>>),
        Has(Other, <<"<body><main><p role=\"", Role/binary, "\" tabindex=\"-1\" autofocus=\"\">", Words/binary, "</p>">>),
        {1, 1} = {Count(Other, Words), Count(Other, <<"autofocus">>)}
    end || {Role, Plain, Words, Failure, Message, Case} <- [
        {<<"status">>, Saved, <<"Saved &lt;it&gt;.">>, {error, nil}, Saved, H:after_done(Notices, H:done(P:goal(home), Saved))},
        {<<"alert">>, <<"stale">>, <<"stale">>, Missing, <<>>, H:after_refused(Notices, P:asked(sign), H:refused(<<"stale">>))}]],
    Silent = H:render(Notices),
    Silent = H:render(H:after_done(Notices, H:go(P:goal(home)))),
    Silent = H:render(H:after_done(Notices, H:done(P:goal(home), <<>>))),
    Failure = {ok, P:refused({stale, <<"rename">>, <<"rename">>, Second}, home)},
    Own = On(Notices, Failure, <<>>),
    Has(Own, <<"<body><details><summary>Updates</summary><div></div></details><main>">>),
    Has(Own, <<"value=\"my &lt;edit&gt;\"></div><details open=\"\"><summary>Help</summary><div><p role=\"alert\"">>),
    1 = Count(Own, <<"autofocus">>),
    %% If the service no longer offers the form, only the message reaches the page.
    Gone = H:answer(Notices, fun(_) -> false end, Adds, <<>>, Failure, <<>>),
    Has(Gone, <<"<summary>Updates</summary><div><p role=\"alert\" tabindex=\"-1\" autofocus=\"\">stale</p>">>),
    {1, 0, 0} = {Count(Gone, <<"autofocus">>), Count(Gone, <<"<form">>), Count(Gone, <<"my &lt;edit&gt;">>)},
    io:format("ok~n").
"##;
