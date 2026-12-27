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

%% Two pages have no address, and their names are none. A form that somebody sends begins with
%% a sign that no address has.
walk_page(<<"404.html">> = Own, Records, Person) -> walk_alone(Own, fun own_missing/0, walk_host(), Records, Person);
%% The host makes this one before anybody asks, so nobody gets a form there.
walk_page(<<"failed">> = Own, Records, Person) -> walk_alone(Own, fun own_failed/0, {fun(_) -> false end, fun(_, _, _) -> [] end, {error, nil}, <<>>}, Records, Person);
walk_page(<<"!acts">>, Records, Person) -> {page, <<>>, <<>>, walk_unoffered(Records, Person)};
walk_page(<<"!", Body/binary>>, Records, Person) -> {walk_sent(Body, Records, Person), <<>>, <<>>, <<>>};
walk_page(Address, Records, Person) ->
    case 'aiv@pages':read(Address) of
        {error, nil} -> {none, Address, <<>>, <<>>};
        {ok, Page} ->
            {url, Own} = 'aiv@pages':address(Page),
            {Name, Kind, _, _, _} = own_page(page_tag_of(Page)),
            put(walk_address, Own),
            %% With this person only the kind of the page is asked for.
            case Person =/= '-' andalso (Kind =/= closed orelse Person =/= nobody) andalso
                 page_run(fun() ->
                     case own_view(Page) of
                         {ok, Html} -> {ok, 'aiv@pages':document(Page, Html, <<>>, walk_host())};
                         {error, _} -> lost
                     end
                 end, walk_reader(Records, Person), walk_offer(Records, Person)) of
                false when Person =:= '-' -> {page, Own, Name, <<>>};
                Closed when Closed =:= false; Closed =:= nobody -> walk_closed(Page, Own, Records);
                Ran -> walk_ran(Own, Name, Ran)
            end
    end.

walk_host() -> {fun page_offers/1, fun page_adds/3, {error, nil}, <<>>}.

%% Somebody who has not signed in gets the page that asks for it, and it knows where they
%% wanted to go.
walk_closed(Page, Own, Records) ->
    Ran = page_run(fun() ->
        case own_sign_in(Page) of
            none -> lost;
            {ok, Html} -> {ok, 'aiv@pages':shown(Html, Page, walk_host())}
        end
    end, walk_reader(Records, nobody), walk_offer(Records, nobody)),
    case walk_ran(Own, <<"sign_in">>, Ran) of {page, _, Name, Text} -> {closed, Own, Name, Text}; Other -> Other end.

walk_alone(Own, Give, Host, Records, Person) ->
    View = fun() -> case Give() of none -> lost; {ok, Html} -> {ok, 'aiv@pages':shown(Html, none, Host)} end end,
    walk_ran(Own, Own, page_run(View, walk_reader(Records, Person), walk_offer(Records, Person))).

walk_ran(Own, Name, {ok, Text}) -> {page, Own, Name, Text};
walk_ran(Own, Name, lost) -> {lost, Own, Name, <<>>};
walk_ran(Own, Name, nobody) -> {closed, Own, Name, <<>>};
walk_ran(Own, Name, {failed, Why, Place}) -> {failed, Own, Name, [atom_to_binary(Why), $\t, Place]}.

-ifndef(AIV_WEB).
walk_records() -> {[], []}.
walk_reader(_, _) -> none.
walk_offer(_, Person) -> page_offer(Person, none, none).
walk_unoffered(_, _) -> <<>>.
walk_sent(_, _, _) -> none.
-else.
%% Records says for each key the value and whose it is. What a person gets of a record, and
%% which fields, is up to the host: gate_seen/3 and page_read/2 answer every request of a
%% page. Only the pages of a list are made here, because the host makes them in SQL.
walk_seen(Records, Person, Record, Key) ->
    {Value, Whose} = maps:get(Key, Records, {none, theirs}),
    Role = case Whose of theirs -> denied; mine when Person =:= nobody -> denied; mine -> Person end,
    try
        {Row, read} = gate_seen(Key, Role, fun() -> {case Value of none -> 0; _ -> 1 end, case Value of none -> #{}; _ -> Value end} end),
        page_read(Record, Row)
    catch throw:_ -> {error, nil} end.

walk_reader(Records, Person) ->
    Seen = fun(Record, Key) -> walk_seen(Records, Person, Record, Key) end,
    fun({<<"signed_in">>, _, _}) -> {ok, Person =/= nobody};
       ({<<"get">>, Record, Key}) ->
            walk_shown(Person, Key, get),
            case Person =/= nobody orelse gate_open() of true -> {ok, Seen(Record, Key)}; false -> nobody end;
       ({<<"list">>, _, _}) when Person =:= nobody -> nobody;
       ({<<"list">>, Record, After}) ->
            From = case After of {ok, Text} -> Text; _ -> <<>> end,
            Keys = lists:sort([Key || Key := {_, mine} <- Records, Key > From]),
            Own = lists:sublist(Keys, web_collection_default()),
            [walk_shown(Person, Key, list) || Key <- Own],
            Next = case length(Keys) > length(Own) of true -> {ok, lists:last(Own)}; false -> {error, nil} end,
            {ok, {listed, [Found || Key <- Own, {ok, Found} <- [Seen(Record, Key)]], Next}}
    end.

%% The page that showed this record to this person first, and rather one about it than a list.
walk_shown(Person, Key, How) ->
    case get({walk_shown, Person, Key}) of
        {Known, _} when Known =:= get; Known =:= How -> ok;
        _ -> put({walk_shown, Person, Key}, {How, get(walk_address)}), ok
    end.

%% Whether a page shows a form to this person is up to the host too, in page_offer/3. The walk
%% keeps what a page offered to whom. Nobody sends these forms, so they get no hidden values.
walk_offer(Records, Person) ->
    Who = case Person of nobody -> nobody; _ -> <<"walk">> end,
    Host = page_offer(Who, {walk, walk_directory(Records, Person)}, none),
    fun({offer, sign_in_form, _, _}) -> {ok, []};
       ({offer, Act, _, _}) ->
            {Name, Does, _} = own_act(page_tag_of(Act)),
            Does =:= none orelse put({walk_offered, Person, Name, walk_about(Does, Act)}, true),
            {ok, []};
       %% The service knows everybody but nobody, so it need not ask the database for a token.
       (Question) -> Person =:= nobody orelse put(page_known, true), Host(Question)
    end.

%% The file of an operator that gives this person this role, or lets them own records.
walk_directory(Records, Person) ->
    Is = fun(Role) -> [<<"walk">> || Role =:= Person] end,
    Grant = #{<<"owner">> => case Person of owner -> <<"walk">>; _ -> <<"theirs">> end, <<"members">> => Is(member),
              <<"editors">> => Is(editor), <<"revision">> => 0, <<"approvals">> => []},
    {walk, #{<<"walk">> => <<"walk">>}, case web_owned() of
        0 -> #{Key => Grant || Key := {_, mine} <- Records};
        _ -> {owners, sets:from_list([<<"walk">>])}
    end}.

%% page_granted/3 asks in a transaction of the database. Here the same action gets the file from
%% above. Who wrote a draft and who has agreed is in the history of a record, and the walk has
%% none. So there somebody else wrote it, and enough people have agreed.
walk_granted({publish, _, _}, _, _) -> true;
walk_granted(What, Person, Directory) ->
    try {_, read} = (gate_action({may, What}))(Directory, <<"walk">>, Person, none), true
    catch throw:_ -> false; _:_ -> unavailable end.

%% The record that an act changes, or the one in which it adds or changes another.
walk_about({_, _, At}, Act) -> {key, Key} = element(At, Act), Key;
walk_about(create, _) -> none.

%% The acts that no page offered to this person and that the service would do all the same: the
%% rights and the rule accept them, so only the view stands in the way. Each act comes once, with
%% the number of records, a page with the first one, what it holds and what would change.
walk_unoffered(Records, Person) ->
    Own = lists:sort([{Key, Value} || Key := {Value, mine} <- Records]),
    Offer = walk_offer(Records, Person),
    May = fun(Record, Key, Act) ->
        put(page_read, #{}),
        Record =:= none orelse walk_seen(Records, Person, Record, Key),
        Offer({offers, Act}) =:= {ok, true}
    end,
    [case walk_open(own_act(Tag), Tag, Own, Person, May) of
        [] -> <<>>;
        [create] -> [element(1, own_act(Tag)), <<"\t0\t\t\t\n">>];
        [child | _] -> [element(1, own_act(Tag)), <<"\t-\t\t\t\n">>];
        [{Key, Value, Next} | _] = All ->
            {Name, _, _} = own_act(Tag),
            {_, Page} = get({walk_shown, Person, Key}),
            [lists:join($\t, [Name, integer_to_binary(length(All)), Page, walk_said(Value), walk_changed(Value, Next)]), $\n]
    end || Tag <- walk_tags()].

walk_open({Name, {change, _, _}, Fields}, _, Own, Person, _) ->
    {record, Id, Type, All} = aiv_schema(),
    Shape = {record, Id, Type, [One || {Field, _} = One <- All, lists:keymember(Field, 1, Fields)]},
    [{Key, Value, Next} || {Key, Value} <- walk_left(Name, Own, Person), Next <- walk_change(Person, Key, Value, Shape, 1)];
%% A publication has only the key. The host says whether this person may publish the record as it
%% is, and the rule says whether it takes the result.
walk_open({Name, {publish, Kind, _}, _}, Tag, Own, Person, May) ->
    {_, Field, _, _} = gate_policy(),
    [{Key, Value, Next} || {Key, Value} <- walk_left(Name, Own, Person), Next <- [Value#{Field := <<"Published">>}],
                           May(Kind, Key, {Tag, {key, Key}}),
                           try gate_vote(#{<<"id">> => <<"walk">>, <<"key">> => Key, <<"version">> => 1, <<"value">> => Next}, Value) of ok -> true catch _:_ -> false end];
%% A new record needs no other one, and the walk has some that the rule accepts.
walk_open({Name, create, _}, Tag, [_ | _], Person, May) ->
    [create || get({walk_offered, Person, Name, none}) =:= undefined, May(none, none, Tag)];
%% The walk has no records inside another one, so it only knows that nobody has asked.
walk_open({Name, {child, _, _}, _}, _, Own, Person, _) -> [child || _ <- walk_left(Name, Own, Person)];
walk_open(_, _, _, _, _) -> [].

%% The records that a page has read for this person, without the act. A record that no page reads
%% is no condition of a view.
walk_left(Name, Own, Person) ->
    [Pair || {Key, _} = Pair <- Own, get({walk_shown, Person, Key}) =/= undefined,
             get({walk_offered, Person, Name, Key}) =:= undefined].

%% The first other value of one field of the act, or of two, that the service stores.
walk_change(_, _, _, _, 3) -> [];
walk_change(Person, Key, Value, Shape, N) ->
    case lists:search(fun(Next) -> walk_stores(Person, Key, Value, Next) end, walk_vary(Value, Shape, N)) of
        {value, Next} -> [Next];
        false -> walk_change(Person, Key, Value, Shape, N + 1)
    end.

%% The host's own change over this one record. A ledger without a key gets as far as storing it
%% and no further, so whoever reaches that would have changed the record.
walk_stores(Role, Key, Previous, Fields) ->
    Live = #ledger{rows = #{Key => {1, Previous}}},
    Walk = #{<<"id">> => <<"walk">>, <<"actor">> => <<"walk">>},
    try gate_change(Role, #{<<"id">> => <<"walk">>, <<"key">> => Key, <<"version">> => 1}, Fields, Walk, Live) of _ -> false
    catch error:_:Stack -> lists:keymember(persist, 2, Stack); _:_ -> false end.

%% Whether the service takes this form from this person, if a page had offered it.
walk_sent(Body, Records, Person) ->
    case 'aiv@pages':sent(Body) of
        {ok, Act, _, _, _} ->
            case own_act(page_tag_of(Act)) of
                {_, {change, _, _} = Does, Fields} ->
                    Key = walk_about(Does, Act),
                    case Records of
                        #{Key := {Value, mine}} ->
                            Next = page_fields(Fields, Act),
                            case maps:merge(Value, Next) =/= Value andalso walk_stores(Person, Key, Value, Next) of true -> page; false -> none end;
                        _ -> none
                    end;
                {_, create, Fields} -> case walk_accepts(page_fields(Fields, Act), none) of true -> page; false -> none end;
                {_, {child, _, _}, _} -> unasked;
                _ -> none
            end;
        _ -> none
    end.

%% The fields of a record that say in what state it is. Its texts are made up.
walk_said(Value) ->
    {record, _, _, Fields} = aiv_schema(),
    lists:join(<<", ">>, [[Name, $\s, Text] || {Name, Shape} <- Fields, Text <- [walk_text(Shape, maps:get(Name, Value))], Text =/= none]).

%% The fields that change, with the new value of each that has no made up text.
walk_changed(Value, Next) ->
    {record, _, _, Fields} = aiv_schema(),
    lists:join(<<" and ">>, [case walk_text(Shape, New) of none -> [<<"another ">>, Name]; Text -> [Name, $\s, Text] end
                            || {Name, Shape} <- Fields, New <- [maps:get(Name, Next)], New =/= maps:get(Name, Value)]).

walk_text({enum, _, _}, Value) -> Value;
walk_text(int, Value) -> integer_to_binary(Value);
walk_text(bool, true) -> <<"True">>;
walk_text(bool, false) -> <<"False">>;
walk_text(_, _) -> none.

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
