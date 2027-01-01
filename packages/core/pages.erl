-module('aiv@pages').
-export([address/1, written/1, dressed/1, read/1, page/1, document/2, document/4, shown/3, pairs/1, value/2, texts/2]).
-export([drawing/1, drawn_sheet/0, local/2, local_document/1, local_policy/1]).
-export([asked/1, searched/1, goal/1, id/1, secret/0, blank/0, field/1, like/2, liked/2, said/2, sent/1, refused/2, say/2]).

%% The addresses of the pages of a program, in both directions. The compiler adds page/1,
%% routes/1 and file/1 from the contract of the pages and their type. A page is a value of
%% that type: an atom, or a tuple with the values of its fields.
%%
%% page(Tag) is {Path, State}. A part of a path is a word or {At, Kind, Taken}: the place of
%% a field in the tuple, how a text says its value, and the words that another page has in the
%% same place. A field of the state is {Name, At, Kind, Start}.

%% The one address of a page. A field with the value that it has at the start is left out.
address(Page) ->
    {Path, State} = page(tag(Page)),
    Query = [[Name, $=, quoted(Text)]
        || {Name, At, Kind, Start} <- State, element(At, Page) =/= Start,
           Text <- texts(Kind, element(At, Page))],
    {url, iolist_to_binary([$/, [[part(Part, Page), $/] || Part <- Path]
        | case Query of [] -> []; _ -> [$? | lists:join($&, Query)] end])}.

tag(Page) when is_atom(Page) -> Page;
tag(Page) -> element(1, Page).

%% The HTML of a page with its one address in the head. A page answers at other spellings too,
%% and a search engine then knows which one counts.
document(Page, Html) -> headed(Page, 'aiv@html':render(Html), <<>>).

%% A host that has a certificate knows its origin. Then the address is whole, as search engines
%% ask for it.
document(Page, Html, Origin, Host) -> headed(Page, shown(Html, Page, Host), Origin).

headed(Page, Text, Origin) ->
    {url, Address} = address(Page),
    [Head, Rest] = binary:split(Text, <<"</head>">>),
    Href = binary:replace(Address, <<"&">>, <<"&amp;">>, [global]),
    iolist_to_binary([Head, "<link rel=\"canonical\" href=\"", Origin, Href, "\"></head>", Rest]).

%% A page with what only its host knows. Page is the one that shows its forms, or none for a page
%% without an address, which has no act. Offers says whether this person gets the form of an act
%% or of a session, and Adds gives its hidden values. Refused is
%% {ok, refused(...)} for the form that this page answers, or {error, nil}, and Said has the
%% words about an act that is done.
shown(Html, Page, {Offers, Adds, Refused, Said}) ->
    Lost = case Page of none -> <<>>; _ -> say(unknown, Page) end,
    'aiv@html':answer(Html, Offers, Adds, Lost, Refused, Said).

%% html renders every local form with method="dialog" and escapes user text.
%% Select the variant only for the response that actually shows the form.
local_document(Text) ->
    [Head, Body] = binary:split(Text, <<"</head>">>),
    Policy = local_policy(Text),
    Meta = <<"<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"", Policy/binary, "\">">>,
    First = binary:replace(Head, <<"<meta charset=\"utf-8\">">>, Meta),
    Link = <<"<link rel=\"stylesheet\" href=\"">>,
    [Before | Links] = binary:split(First, Link, [global]),
    Eager = binary:replace(Body, <<" loading=\"lazy\"">>, <<>>, [global]),
    iolist_to_binary([Before, [[Link, local_link(Rest)] || Rest <- Links], "</head>", Eager]).

local_link(Rest) ->
    [Address, After] = binary:split(Rest, <<"\"">>),
    [Path | _] = binary:split(Address, [<<"?">>, <<"#">>]),
    case local_sheet(Path) of
        none -> Rest;
        Copy -> [Copy, <<"\"">>, After]
    end.

%% Only trusted contract origins can enter either the HTML or HTTP policy.
%% An external image is fetched eagerly and cannot enable other image hosts.
%% The icon stands in the head, and a browser asks for it under the same rule.
local_policy(Text) ->
    case binary:match(Text, <<"<form method=\"dialog\"">>) of
        nomatch -> none;
        _ ->
            Images = case re:run(Text, <<"<(?:img src|link rel=\"icon\" href)=\"([^\"]*)\"">>, [global, {capture, [1], binary}]) of
                nomatch -> [];
                {match, All} -> [image_source(Url) || [Url] <- All]
            end,
            Sources = [<<"'self'">> | image_origins()],
            iolist_to_binary(["font-src data:; img-src data:", [[" ", S] || S <- Sources, lists:member(S, Images)]])
    end.

image_source(<<"/", _/binary>>) -> <<"'self'">>;
image_source(Url) ->
    case string:lowercase(Url) of
        <<"https://", Rest/binary>> ->
            [Host | _] = binary:split(Rest, [<<"/">>, <<"?">>, <<"#">>]),
            <<"https://", (re:replace(Host, <<":443$">>, <<>>, [{return, binary}]))/binary>>;
        _ -> none
    end.

%% The compiler also adds drawing/1, which has the drawing of a file by its address, and
%% drawn_sheet/0 with the address of the stylesheet for all of them.

%% An address that the source writes. The compiler has checked it, and a file has its digest.
written(Text) -> {url, file(Text)}.

part({At, Kind, Taken}, Page) ->
    [Text] = texts(Kind, element(At, Page)),
    case marked(Text) orelse lists:member(Text, Taken) of
        true -> [$~, quoted(Text)];
        false -> quoted(Text)
    end;
part(Word, _) -> Word.

%% A browser takes these out of a path, and the last one is the mark itself.
marked(<<>>) -> true;
marked(<<".">>) -> true;
marked(<<"..">>) -> true;
marked(<<"~", _/binary>>) -> true;
marked(_) -> false.

%% The page of an address in any spelling, or {error, nil} if its path is none. The state never
%% decides that: a field that is not there, or that says nothing good, has its start.
%% address(Page) is the one spelling, so a host can compare the two.
read(<<$/, Address/binary>>) ->
    [Path | Query] = binary:split(Address, <<"?">>),
    Parts = [decoded(Part) || Part <- binary:split(Path, <<"/">>, [global, trim])],
    found(routes(length(Parts)), Parts, lists:flatmap(fun pairs/1, Query));
read(_) -> {error, nil}.

found([], _, _) -> {error, nil};
found([Tag | Rest], Parts, Pairs) ->
    {Path, State} = page(Tag),
    case matched(Path, Parts, []) of
        error -> found(Rest, Parts, Pairs);
        [] when State =:= [] -> {ok, Tag};
        Values ->
            All = lists:sort([{At, state(Name, Kind, Start, Pairs)} || {Name, At, Kind, Start} <- State] ++ Values),
            {ok, list_to_tuple([Tag | [Value || {_, Value} <- All]])}
    end.

matched([], [], Values) -> Values;
matched([{At, Kind, _} | Path], [Part | Parts], Values) when is_binary(Part) ->
    Text = case Part of <<"~", Rest/binary>> -> Rest; _ -> Part end,
    case value(Kind, [Text]) of
        {ok, Value} -> matched(Path, Parts, [{At, Value} | Values]);
        error -> error
    end;
matched([Word | Path], [Word | Parts], Values) -> matched(Path, Parts, Values);
matched(_, _, _) -> error.

state(Name, Kind, Start, Pairs) ->
    case [Text || {Own, Text} <- Pairs, Own =:= Name] of
        [] -> Start;
        Texts ->
            case value(Kind, Texts) of
                {ok, Value} -> Value;
                error -> Start
            end
    end.

%% A form that leads to a page. A browser writes the state behind the path, so a value that
%% stands in the path has no control, and one that is at its start needs no hidden input.
searched(Page) ->
    {Path, State} = page(tag(Page)),
    {search, iolist_to_binary([$/, [[part(Part, Page), $/] || Part <- Path]]), named(tag(Page)),
        [begin
            Value = element(At, Page),
            {entry, Name, Kind, false, Value =/= Start andalso Value =/= blank(), given(Kind, Value)}
        end || {Name, At, Kind, Start} <- State]}.

%% The address of a page that somebody goes to after an act.
goal(Page) -> {url, Address} = address(Page), Address.

%% The name of a page in the id of its form.
named(Tag) -> binary:replace(atom_to_binary(Tag), <<"_">>, <<"-">>, [global]).

%% The name that the Kit uses in the rule for this constructor.
dressed(Look) -> {dressed, named(Look)}.

%% From here on nothing is about pages. A form sends the same text as a query.
%%
%% An act is a value of the type Act, as a page is one of Page. The compiler adds act/1 and
%% acts/1 from that type and say/1 from its contract: act(Tag) is {Name, Fields}, and a field
%% is {Name, At, Kind}.

%% What a form asks, for aiv/html. A value that a person still has to give is blank().
asked(Act) ->
    {Name, Fields} = act(tag(Act)),
    {ask, Act, Name, [begin
        Value = element(At, Act),
        {entry, Field, Kind, needed(Kind), true, given(Kind, Value)}
    end || {Field, At, Kind} <- Fields]}.

%% The fields of a form that stays in the browser, for aiv/html. The compiler adds kept/1, which
%% has the name and the fields of the value by the place of the form in the source.
local(Place, Value) ->
    {Name, Fields} = kept(Place),
    {stay, Name, [begin
        Own = element(At, Value),
        {entry, Field, Kind, needed(Kind), true, given(Kind, Own)}
    end || {Field, At, Kind} <- Fields]}.

%% No value of a program is this one.
blank() -> '$blank'.

%% No text says this one, so no act has it.
secret() -> secret.

%% The name of a part from the key of a record.
id({key, Text}) -> Text.

%% The three that the compiler writes for the fields of a form. Only the name counts here,
%% and the type of the value is for the checker.
field(Name) -> Name.
like(Name, _) -> Name.
liked(Name, _) -> Name.

needed({optional, _}) -> false;
needed({list, _}) -> false;
needed({own, _, Kind}) -> needed(Kind);
needed(bool) -> false;
needed(_) -> true.

given({optional, _}, '$blank') -> {ok, []};
given({list, _}, '$blank') -> {ok, []};
given(_, '$blank') -> {error, nil};
given(Kind, Value) -> {ok, texts(Kind, Value)}.

%% The text of one choice of a field. A control has the value without what the field puts
%% around it.
said({optional, Kind}, Value) -> said(Kind, Value);
said({list, Kind}, Value) -> said(Kind, Value);
said({own, Tag, Kind}, {Tag, Value}) -> said(Kind, Value);
said({own, _, Kind}, Value) -> said(Kind, Value);
said(Kind, Value) -> hd(texts(Kind, Value)).

%% The act of a submission. {ok, Act, Name, Form, Texts} has the id of its form and all its
%% texts, also those that the host put into it, whose names start with a capital.
%% {refused, Name, Form, Texts, Faults} has everything to show the form again. stale is a form
%% that this program does not have.
sent(Body) ->
    Pairs = [{Name, lines(Text)} || {Name, Text} <- pairs(Body)],
    case [Text || {<<"Act">>, Text} <- Pairs] of
        [Text] ->
            case binary:split(Text, <<" ">>) of
                [Name, Form] -> sent(acts(Name), Name, Form, Pairs);
                _ -> stale
            end;
        _ -> stale
    end.

sent(none, _, _, _) -> stale;
sent(Tag, Name, Form, Pairs) ->
    {_, Fields} = act(Tag),
    Values = [{Field, filled(Kind, [Text || {Own, Text} <- Pairs, Own =:= Field])} || {Field, _, Kind} <- Fields],
    case [{Field, Why} || {Field, {error, Why}} <- Values] of
        [] when Fields =:= [] -> {ok, Tag, Name, Form, Pairs};
        [] -> {ok, list_to_tuple([Tag | [Value || {_, {ok, Value}} <- Values]]), Name, Form, Pairs};
        Faults -> {refused, Name, Form, Pairs, Faults}
    end.

%% A browser sends each line break as two characters, and an author writes one.
lines(Text) -> binary:replace(Text, <<"\r\n">>, <<"\n">>, [global]).

%% The value of a field from what somebody typed, or what is wrong with it. In an address a
%% text can be empty. In a form that means that nobody filled the field.
filled({optional, Kind}, Texts) ->
    case lists:all(fun nothing/1, Texts) of
        true -> {ok, {error, nil}};
        false ->
            case filled(Kind, Texts) of
                {ok, Value} -> {ok, {ok, Value}};
                Error -> Error
            end
    end;
filled({list, Kind}, Texts) ->
    case value({list, Kind}, Texts) of
        error -> {error, no_choice};
        Values -> Values
    end;
filled({own, Tag, Kind}, Texts) ->
    case filled(Kind, Texts) of
        {ok, Value} -> {ok, {Tag, Value}};
        Error -> Error
    end;
%% A browser sends nothing for choices of which nobody took one, and something for every other
%% control. If the form has no control for the field, `refused` gives the words for a page that
%% is out of date.
filled(_, []) -> {error, no_choice};
filled(bool, Texts) -> read_as(bool, Texts, stale);
filled(Kind, [Text]) ->
    case nothing(Text) of
        true when is_tuple(Kind) -> {error, no_choice};
        true -> {error, empty};
        false ->
            case Kind of
                string -> {ok, Text};
                int when byte_size(Text) > 40 -> {error, no_number};
                int -> read_as(int, [string:trim(Text)], no_number);
                day -> read_as(day, [Text], no_day);
                {set, _} -> read_as(Kind, [Text], no_choice)
            end
    end;
filled(_, _) -> {error, stale}.

read_as(Kind, Texts, Why) ->
    case value(Kind, Texts) of
        error -> {error, Why};
        Value -> Value
    end.

nothing(Text) -> string:trim(Text) =:= <<>>.

%% A refusal as aiv/html shows it, with the words of the program. It comes from the reader, or
%% from the program with {Refusal, Name, Form, Texts}, or it is about the whole form. Page is
%% the one with the form.
refused({refused, Name, Form, Texts, Faults}, Page) ->
    Stale = say(stale, Page),
    Choice = fun(empty) -> no_choice; (Why) -> Why end,
    {submission, Name, Form, Texts, [{fault, Field, say(Why, Page), say(Choice(Why), Page), Stale} || {Field, Why} <- Faults], <<>>, false};
refused({{wrong, Field, Text}, Name, Form, Texts}, _) ->
    {submission, Name, Form, Texts, [{fault, Field, Text, Text, Text}], <<>>, false};
refused({{refused, Text}, Name, Form, Texts}, _) ->
    {submission, Name, Form, Texts, [], Text, false};
refused({Why, Name, Form, Texts}, Page) when is_atom(Why) ->
    {submission, Name, Form, Texts, [], say(Why, Page), false}.

%% The names and the texts of a query or of a form, in their order. What is no text is left out.
pairs(Text) ->
    [{Name, Value} || Pair <- binary:split(Text, <<"&">>, [global]), Pair =/= <<>>,
        [Name, Value] <- [[decoded(binary:replace(Own, <<"+">>, <<" ">>, [global]))
            || Own <- case binary:split(Pair, <<"=">>) of [Own] -> [Own, <<>>]; Both -> Both end]],
        is_binary(Name), is_binary(Value)].

%% The value that the texts of one field say: string, int, bool, day, {set, [{Text, Atom}]},
%% {own, Tag, Kind} for a type around one value, {optional, Kind} and {list, Kind}.
value({list, Kind}, Texts) -> values(Kind, Texts, []);
value({optional, _}, []) -> {ok, {error, nil}};
value({optional, Kind}, Texts) ->
    case value(Kind, Texts) of
        error -> error;
        Value -> {ok, Value}
    end;
value({own, Tag, Kind}, Texts) ->
    case value(Kind, Texts) of
        {ok, Value} -> {ok, {Tag, Value}};
        error -> error
    end;
value({set, All}, [Text]) ->
    case lists:keyfind(Text, 1, All) of
        {_, Value} -> {ok, Value};
        false -> error
    end;
value(string, [Text]) -> {ok, Text};
value(bool, [<<"true">>]) -> {ok, true};
value(bool, [<<"false">>]) -> {ok, false};
%% A box that nobody ticks sends nothing, so a form sends false before each one.
value(bool, [<<"false">>, <<"true">>]) -> {ok, true};
value(day, [<<Year:4/binary, $-, Month:2/binary, $-, Day:2/binary>>]) ->
    case lists:all(fun(C) -> C >= $0 andalso C =< $9 end, binary_to_list(<<Year/binary, Month/binary, Day/binary>>)) of
        true ->
            {Y, M, D} = {binary_to_integer(Year), binary_to_integer(Month), binary_to_integer(Day)},
            case Y > 0 andalso D > 0 andalso D =< days(Y, M) of
                true -> {ok, {day, Y, M, D}};
                false -> error
            end;
        false -> error
    end;
value(int, [Text]) ->
    case string:to_integer(Text) of
        {Number, <<>>} -> {ok, Number};
        _ -> error
    end;
value(_, _) -> error.

values(_, [], Values) -> {ok, lists:reverse(Values)};
values(Kind, [Text | Rest], Values) ->
    case value(Kind, [Text]) of
        {ok, Value} -> values(Kind, Rest, [Value | Values]);
        error -> error
    end.

%% The texts that say a value, so that value(Kind, texts(Kind, Value)) gives it back.
texts({list, Kind}, Values) -> lists:append([texts(Kind, Value) || Value <- Values]);
texts({optional, _}, {error, nil}) -> [];
texts({optional, Kind}, {ok, Value}) -> texts(Kind, Value);
texts({own, _, Kind}, {_, Value}) -> texts(Kind, Value);
texts({set, All}, Value) -> [element(1, lists:keyfind(Value, 2, All))];
texts(string, Text) -> [Text];
texts(bool, Value) -> [atom_to_binary(Value)];
texts(day, {day, Year, Month, Day}) -> [iolist_to_binary([padded(Year, 4), $-, padded(Month, 2), $-, padded(Day, 2)])];
texts(int, Value) -> [integer_to_binary(Value)].

%% How many days a month has, and none if the calendar does not have it. Beside a ledger no
%% module of a program may call the one of OTP.
days(Year, 2) when Year rem 400 =:= 0; Year rem 4 =:= 0, Year rem 100 =/= 0 -> 29;
days(_, 2) -> 28;
days(_, Month) when Month =:= 4; Month =:= 6; Month =:= 9; Month =:= 11 -> 30;
days(_, Month) when Month >= 1, Month =< 12 -> 31;
days(_, _) -> 0.

padded(Number, Length) -> padding(integer_to_binary(Number), Length).
padding(Text, Length) when byte_size(Text) < Length -> padding(<<$0, Text/binary>>, Length);
padding(Text, _) -> Text.

quoted(Text) -> << <<(octet(Octet))/binary>> || <<Octet>> <= Text >>.

octet(N) when N >= $a, N =< $z; N >= $A, N =< $Z; N >= $0, N =< $9; N =:= $-; N =:= $.; N =:= $_; N =:= $~ -> <<N>>;
octet(N) -> <<$%, (digit(N bsr 4)), (digit(N band 15))>>.

digit(N) when N < 10 -> $0 + N;
digit(N) -> $A - 10 + N.

%% error if the text has a broken escape or is no UTF-8.
decoded(Text) ->
    Octets = case binary:match(Text, <<"%">>) of
        nomatch -> Text;
        _ -> octets(Text, [])
    end,
    case is_binary(Octets) andalso unicode:characters_to_binary(Octets) of
        Octets -> Octets;
        _ -> error
    end.

octets(<<$%, High, Low, Rest/binary>>, Done) ->
    case {hex(High), hex(Low)} of
        {H, L} when is_integer(H), is_integer(L) -> octets(Rest, [H * 16 + L | Done]);
        _ -> error
    end;
octets(<<$%, _/binary>>, _) -> error;
octets(<<Octet, Rest/binary>>, Done) -> octets(Rest, [Octet | Done]);
octets(<<>>, Done) -> list_to_binary(lists:reverse(Done)).

hex(N) when N >= $0, N =< $9 -> N - $0;
hex(N) when N >= $A, N =< $F -> N - $A + 10;
hex(N) when N >= $a, N =< $f -> N - $a + 10;
hex(_) -> error.
