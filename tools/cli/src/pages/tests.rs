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
