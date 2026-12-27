%% The entry of `aivk walk`, beside the host of the pages. Each line of the input asks for one
%% page: the world, the person and the address, with a tab between them. The answer is one line
%% with what became of it, its own address, its kind and the length of the text behind it.
%% The Kit adds walk_words/0 and walk_numbers/0, the texts and numbers that the rule compares.

%% A page gets at most this many records, and the rule this many questions about each step.
-define(WALK_RECORDS, 200).

walk() ->
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    {Records, Missing} = walk_records(),
    Worlds = #{empty => #{}, full => maps:from_list(Records)},
    walk_tell(records, integer_to_binary(length(Records)), <<>>, lists:join($\n, Missing)),
    Written = [begin {url, Address} = 'aiv@pages':address(Page), Address end || Page <- walk_written()],
    walk_tell(written, <<>>, <<>>, lists:join($\n, Written)),
    walk_next(Worlds).

walk_next(Worlds) ->
    case file:read_line(standard_io) of
        eof -> ok;
        {ok, Line} ->
            [World, Person, Address] = binary:split(binary:part(Line, 0, byte_size(Line) - 1), <<"\t">>, [global]),
            {What, Own, Kind, Text} = walk_page(Address, maps:get(binary_to_existing_atom(World), Worlds), binary_to_atom(Person)),
            walk_tell(What, Own, Kind, Text),
            walk_next(Worlds)
    end.

walk_tell(What, Own, Kind, Text) ->
    Bytes = iolist_to_binary(Text),
    ok = file:write(standard_io, [atom_to_binary(What), $\t, Own, $\t, Kind, $\t, integer_to_binary(byte_size(Bytes)), $\n, Bytes]).

%% The three pages without an address have a name that no address is.
walk_page(<<"404.html">> = Own, Records, Person) -> walk_alone(Own, fun own_missing/0, Records, Person);
walk_page(<<"failed">> = Own, Records, Person) -> walk_alone(Own, fun own_failed/0, Records, Person);
walk_page(<<"sign_in">> = Own, Records, Person) -> walk_alone(Own, fun own_sign_in/0, Records, Person);
walk_page(Address, Records, Person) ->
    case 'aiv@pages':read(Address) of
        {error, nil} -> {none, Address, <<>>, <<>>};
        {ok, Page} ->
            {url, Own} = 'aiv@pages':address(Page),
            case own_page(case Page of _ when is_atom(Page) -> Page; _ -> element(1, Page) end) of
                %% Only its kind is asked for.
                {Name, _, _, _} when Person =:= '-' -> {page, Own, Name, <<>>};
                {Name, closed, _, _} when Person =:= nobody -> {closed, Own, Name, <<>>};
                {Name, _, _, _} ->
                    View = fun() ->
                        case own_view(Page) of {ok, Html} -> {ok, 'aiv@pages':document(Page, Html)}; {error, _} -> lost end
                    end,
                    walk_ran(Own, Name, page_run(View, walk_reader(Records, Person)))
            end
    end.

walk_alone(Own, Give, Records, Person) ->
    View = fun() -> case Give() of none -> lost; {ok, Html} -> {ok, 'aiv@html':render(Html)} end end,
    walk_ran(Own, Own, page_run(View, walk_reader(Records, Person))).

walk_ran(Own, Name, {ok, Text}) -> {page, Own, Name, Text};
walk_ran(Own, Name, lost) -> {lost, Own, Name, <<>>};
walk_ran(Own, Name, nobody) -> {closed, Own, Name, <<>>};
walk_ran(Own, Name, {failed, Why, Place}) -> {failed, Own, Name, [atom_to_binary(Why), $\t, Place]}.

-ifndef(AIV_WEB).
walk_records() -> {[], []}.
walk_reader(_, _) -> none.
-else.
%% Records says for each key the value and whose it is. What a person gets of a record, and
%% which fields, is up to the host: gate_seen/3 and page_typed/1 answer every request of a
%% page. Only the pages of a list are made here, because the host makes them in SQL.
walk_reader(Records, Person) ->
    Seen = fun(Key) ->
        {Value, Whose} = maps:get(Key, Records, {none, theirs}),
        Role = case Whose of theirs -> denied; mine when Person =:= nobody -> denied; mine -> Person end,
        try
            {Row, read} = gate_seen(Key, Role, fun() -> {case Value of none -> 0; _ -> 1 end, case Value of none -> #{}; _ -> Value end} end),
            page_typed(Row)
        catch throw:_ -> {error, nil} end
    end,
    fun({<<"signed_in">>, _, _}) -> {ok, Person =/= nobody};
       ({<<"get">>, _, Key}) ->
            case Person =/= nobody orelse gate_open() of true -> {ok, Seen(Key)}; false -> nobody end;
       ({<<"list">>, _, _}) when Person =:= nobody -> nobody;
       ({<<"list">>, _, After}) ->
            From = case After of {ok, Text} -> Text; _ -> <<>> end,
            Keys = lists:sort([Key || Key := {_, mine} <- Records, Key > From]),
            Own = lists:sublist(Keys, web_collection_default()),
            Next = case length(Keys) > length(Own) of true -> {ok, lists:last(Own)}; false -> {error, nil} end,
            {ok, {listed, [Found || Key <- Own, {ok, Found} <- [Seen(Key)]], Next}}
    end.

%% Records that the rule of the service accepts, and what no record has. They follow from the
%% type and the rule alone, so every walk of a program has the same ones.
walk_records() ->
    {record, _, _, Fields} = Shape = aiv_schema(),
    Plain = hd(walk_values(Shape)),
    Found = case walk_first(Plain, Shape, 1) of none -> []; First -> walk_grow([First], [{First, none}], Shape) end,
    Missing = lists:append([walk_missing(Name, One, [maps:get(Name, Record) || {Record, _} <- Found]) || {Name, One} <- Fields]),
    {walk_named(walk_chosen(Found, Fields), Found), Missing}.

%% Whether the rule stores this value, as a new record or in place of another one.
walk_accepts(Next, Prior) ->
    Shape = aiv_schema(),
    try
        ok = gate_integrity(#{<<"value">> => Next}),
        commit =:= aiv_vote(<<"r01">>, decode_record(Shape, Next), case Prior of none -> {error, nil}; _ -> {ok, decode_record(Shape, Prior)} end)
    catch _:_ -> false end.

walk_first(_, _, 4) -> none;
walk_first(Plain, Shape, N) ->
    case lists:search(fun(Next) -> walk_accepts(Next, none) end, [Plain | walk_vary(Plain, Shape, N)]) of
        {value, First} -> First;
        false -> walk_first(Plain, Shape, N + 1)
    end.

%% From each record change one field, and two if one gives nothing new. Each record keeps the one
%% that it was before.
walk_grow([], All, _) -> All;
walk_grow(_, All, _) when length(All) >= ?WALK_RECORDS -> All;
walk_grow([Record | Rest], All, Shape) ->
    Try = fun(N) ->
        [{Next, Prior} || Next <- walk_vary(Record, Shape, N), not lists:keymember(Next, 1, All),
                          {ok, Prior} <- [case {walk_accepts(Next, none), walk_accepts(Next, Record)} of
                              {true, _} -> {ok, none};
                              {_, true} -> {ok, Record};
                              _ -> error
                          end]]
    end,
    New = case Try(1) of [] -> Try(2); Some -> Some end,
    Fresh = lists:sublist(New, 40),
    walk_grow(Rest ++ [Next || {Next, _} <- Fresh], All ++ Fresh, Shape).

walk_vary(Record, {record, _, _, Fields}, 1) ->
    [Record#{Name := Value} || {Name, Shape} <- Fields, Value <- walk_values(Shape), Value =/= maps:get(Name, Record)];
walk_vary(Record, Shape, N) ->
    lists:usort([Next || One <- walk_vary(Record, Shape, 1), Next <- walk_vary(One, Shape, N - 1)]).

%% A few values of a type, the plain one first.
walk_values(string) ->
    [<<"Word">>, <<>>, <<"a <b> & \"c\"">>, binary:copy(<<"longword">>, 20) | walk_words()];
walk_values(int) ->
    [1 | lists:usort([1000000, -1, 0, 2 | [N + D || N <- walk_numbers(), D <- [-1, 0, 1]]]) -- [1]];
walk_values(bool) -> [false, true];
walk_values({enum, _, All}) -> [Name || {Name, _} <- All];
walk_values({nullable, Shape}) -> [null, hd(walk_values(Shape))];
walk_values({list, Shape}) ->
    [First | _] = All = walk_values(Shape),
    [[], [First], lists:sublist(All ++ [First, First], 3)];
walk_values({record, _, _, Fields} = Shape) ->
    Plain = maps:from_list([{Name, hd(walk_values(One))} || {Name, One} <- Fields]),
    [Plain | lists:sublist(walk_vary(Plain, Shape, 1), 6)].

%% The alternatives of a field that no accepted record has.
walk_missing(_, _, []) -> [];
walk_missing(Name, {enum, _, All}, Seen) -> [[Name, $\t, One] || {One, _} <- All, not lists:member(One, Seen)];
walk_missing(Name, {list, _}, Seen) -> [[Name, $\t] || lists:all(fun(One) -> One =:= [] end, Seen)];
walk_missing(Name, {nullable, _}, Seen) -> [[Name, $\t] || lists:all(fun(One) -> One =:= null end, Seen)];
walk_missing(Name, bool, Seen) -> [[Name, $\t, case One of true -> <<"True">>; false -> <<"False">> end] || One <- [true, false], not lists:member(One, Seen)];
walk_missing(_, _, _) -> [].

%% The first record with each value of each field.
walk_chosen(Found, Fields) ->
    {Chosen, _} = lists:foldl(fun({Record, _} = Pair, {Own, Seen}) ->
        case [One || {Name, _} <- Fields, One <- [{Name, maps:get(Name, Record)}], not is_map_key(One, Seen)] of
            [] -> {Own, Seen};
            New -> {[Pair | Own], maps:merge(Seen, maps:from_keys(New, true))}
        end
    end, {[], #{}}, Found),
    lists:reverse(Chosen).

%% Enough of them for a second page of a list, and the last one is somebody else's.
walk_named([], _) -> [];
walk_named(Chosen, Found) ->
    Most = case web_collection() of true -> web_collection_default() + 2; false -> 0 end,
    More = lists:append(lists:duplicate(Most div length(Found) + 1, Found)),
    All = Chosen ++ lists:sublist(More, max(0, Most - length(Chosen))),
    Own = [{walk_key(At), {walk_own(Record, Prior, At), mine}} || {At, {Record, Prior}} <- lists:enumerate(All)],
    [{<<"theirs">>, {walk_own(Record, Prior, 0), theirs}} || {Record, Prior} <- [hd(Chosen)]] ++ Own.

walk_key(At) -> iolist_to_binary([$r, [$0 + At div N rem 10 || N <- [100, 10, 1]]]).

%% Two records rarely have the same texts, so each one gets its number into them. The rule has
%% to accept the result too, and it can ask for a text of its own, which then stays.
walk_own(Record, Prior, At) ->
    Shape = aiv_schema(),
    Numbered = fun(Keep) ->
        {walk_numbered(Shape, Record, At, Keep), case Prior of none -> none; _ -> walk_numbered(Shape, Prior, At, Keep) end}
    end,
    case [Next || Keep <- [[], walk_words()], {Next, Before} <- [Numbered(Keep)], walk_accepts(Next, Before)] of
        [Next | _] -> Next;
        [] -> Record
    end.

walk_numbered(string, <<>>, _, _) -> <<>>;
walk_numbered(string, Text, At, Keep) ->
    case lists:member(Text, Keep) of true -> Text; false -> <<Text/binary, " ", (integer_to_binary(At))/binary>> end;
walk_numbered({nullable, Shape}, Value, At, Keep) when Value =/= null -> walk_numbered(Shape, Value, At, Keep);
walk_numbered({list, Shape}, Values, At, Keep) -> [walk_numbered(Shape, Value, At, Keep) || Value <- Values];
walk_numbered({record, _, _, Fields}, Value, At, Keep) ->
    maps:from_list([{Name, walk_numbered(Shape, maps:get(Name, Value), At, Keep)} || {Name, Shape} <- Fields]);
walk_numbered(_, Value, _, _) -> Value.
-endif.
