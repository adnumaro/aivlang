-module('aiv@pages').
-export([address/1, written/1, read/1, page/1, document/2, document/4, pairs/1, value/2, texts/2]).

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
document(Page, Html) -> document(Page, Html, <<>>, <<>>).

%% A host that has a certificate knows its origin. Then the address is whole, as search engines
%% ask for it. More goes at the end of the head, and only the host has something for it.
document(Page, Html, Origin, More) ->
    {url, Address} = address(Page),
    [Head, Rest] = binary:split('aiv@html':render(Html), <<"</head>">>),
    Href = binary:replace(Address, <<"&">>, <<"&amp;">>, [global]),
    iolist_to_binary([Head, "<link rel=\"canonical\" href=\"", Origin, Href, "\">", More, "</head>", Rest]).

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

%% From here on nothing is about pages. A form sends the same text as a query.

%% The names and the texts of a query or of a form, in their order. What is no text is left out.
pairs(Text) ->
    [{Name, Value} || Pair <- binary:split(Text, <<"&">>, [global]), Pair =/= <<>>,
        [Name, Value] <- [[decoded(binary:replace(Own, <<"+">>, <<" ">>, [global]))
            || Own <- case binary:split(Pair, <<"=">>) of [Own] -> [Own, <<>>]; Both -> Both end]],
        is_binary(Name), is_binary(Value)].

%% The value that the texts of one field say: string, int, bool, {set, [{Text, Atom}]},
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
texts(int, Value) -> [integer_to_binary(Value)].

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
