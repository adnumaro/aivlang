%% The entry of `aivk walk`, beside the host of the pages. Each line of the input asks for one
%% page: the world, the person and the address, with a tab between them. The answer is one line
%% with what became of it, its own address, its kind and the length of the text behind it.
%% The Kit adds walk_words/0 and walk_numbers/0, the texts and numbers that the rule compares.

%% The search for records ends by itself. If it has found this many, the walk says that it
%% stopped there.
-define(WALK_RECORDS, 900).

walk() ->
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    {Records, Missing} = walk_records(),
    Worlds = #{empty => #{}, full => maps:from_list(Records)},
    put(walk_records, [Value || {_, {Value, mine}} <- Records]),
    walk_tell(records, integer_to_binary(length(Records)), <<>>, lists:join($\n, Missing)),
    Written = [begin {url, Address} = 'aiv@pages':address(Page), Address end || Page <- walk_written()],
    walk_tell(written, walk_word(Records), <<>>, lists:join($\n, Written)),
    walk_next(Worlds).

walk_next(Worlds) ->
    case file:read_line(standard_io) of
        eof -> ok;
        {ok, Line} ->
            [World, Person, Address] = binary:split(binary:part(Line, 0, byte_size(Line) - 1), <<"\t">>, [global]),
            put(walk_world, World),
            {What, Own, Kind, Text} = walk_page(Address, maps:get(binary_to_existing_atom(World), Worlds), binary_to_atom(Person)),
            walk_tell(What, Own, Kind, walk_heard(Text)),
            walk_next(Worlds)
    end.

walk_tell(What, Own, Kind, Text) ->
    Bytes = iolist_to_binary(Text),
    ok = file:write(standard_io, [atom_to_binary(What), $\t, Own, $\t, Kind, $\t, integer_to_binary(byte_size(Bytes)), $\n, Bytes]).

%% What aiv/html reads in the text of a page: its lines and its parts. Other answers stay.
walk_heard(<<"<!doctype html>", _/binary>> = Text) ->
    case 'aiv@html':read(Text) of {ok, {Lines, Parts}} -> [Lines, 0, Parts]; {error, nil} -> <<>> end;
walk_heard(Text) -> Text.

%% Two pages have no address, and their names are none. A question about an act begins with a
%% sign that no address has.
walk_page(<<"404.html">> = Own, Records, Person) -> walk_alone(Own, fun own_missing/0, walk_host(), Records, Person);
%% The host makes this one before anybody asks, so nobody gets a form there.
walk_page(<<"failed">> = Own, Records, Person) -> walk_alone(Own, fun own_failed/0, {fun(_) -> false end, fun(_, _, _) -> [] end, {error, nil}, <<>>}, Records, Person);
walk_page(<<"!acts">>, Records, Person) -> {page, <<>>, <<>>, walk_unoffered(Records, Person)};
walk_page(<<"!", Choice/binary>>, Records, Person) -> {walk_choice(Choice, Records, Person), <<>>, <<>>, <<>>};
walk_page(Address, Records, Person) ->
    case 'aiv@pages':read(Address) of
        {error, nil} -> {none, Address, <<>>, <<>>};
        {ok, Page} ->
            {url, Own} = 'aiv@pages':address(Page),
            {Name, Kind, _, _, _} = own_page(page_tag_of(Page)),
            put(walk_read, []),
            %% With this person only the kind of the page is asked for.
            Answer = case Person =/= '-' andalso (Kind =/= closed orelse Person =/= nobody) andalso
                 page_run(fun() ->
                     case own_view(Page) of
                         {ok, Html} -> {ok, 'aiv@pages':document(Page, Html, <<>>, walk_host())};
                         {error, _} -> lost
                     end
                 end, walk_reader(Records, Person), walk_offer(Records, Person)) of
                false when Person =:= '-' -> {page, Own, Name, <<>>};
                Closed when Closed =:= false; Closed =:= nobody -> walk_closed(Page, Own, Records);
                Ran -> walk_ran(Own, Name, Ran)
            end,
            [walk_shown(element(1, Answer), Person, Key, How, Own) || {Key, How} <- get(walk_read)],
            Answer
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
walk_shown(_, _, _, _, _) -> ok.
walk_word(_) -> <<>>.
walk_unoffered(_, _) -> <<>>.
walk_choice(_, _, _) -> none.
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
            put(walk_read, [{Key, get} | get(walk_read)]),
            case Person =/= nobody orelse gate_open() of true -> {ok, Seen(Record, Key)}; false -> nobody end;
       ({<<"list">>, _, _}) when Person =:= nobody -> nobody;
       ({<<"list">>, Record, After}) ->
            From = case After of {ok, Text} -> Text; _ -> <<>> end,
            Keys = lists:sort([Key || Key := {_, mine} <- Records, Key > From]),
            Own = lists:sublist(Keys, web_collection_default()),
            put(walk_read, [{Key, list} || Key <- Own] ++ get(walk_read)),
            Next = case length(Keys) > length(Own) of true -> {ok, lists:last(Own)}; false -> {error, nil} end,
            {ok, {listed, [Found || Key <- Own, {ok, Found} <- [Seen(Record, Key)]], Next}}
    end.

%% The page that showed this record to this person first, and rather one about it than a list. If
%% the page of a record fails, no page can offer its acts, and that is another fault.
walk_shown(page, Person, Key, How, Address) ->
    Name = {walk_shown, get(walk_world), Person, Key},
    case get(Name) of
        {Known, _} when Known =:= get; Known =:= How -> ok;
        _ -> put(Name, {How, Address}), ok
    end;
walk_shown(failed, Person, Key, get, _) -> put({walk_failed, get(walk_world), Person, Key}, true), ok;
walk_shown(_, _, _, _, _) -> ok.

%% Whether a page shows a form to this person is up to the host too, in page_offer/3. The walk
%% keeps what a page offered to whom. Nobody sends these forms, so they get no hidden values.
walk_offer(Records, Person) ->
    Who = case Person of nobody -> nobody; _ -> <<"walk">> end,
    Host = page_offer(Who, {walk, walk_directory(Records, Person)}, none),
    fun({offer, sign_in_form, _, _}) -> {ok, []};
       ({offer, Act, _, Open}) ->
            {Name, Does, Fields} = own_act(page_tag_of(Act)),
            Does =:= none orelse begin
                Own = {walk_offered, get(walk_world), Person, walk_about(Does, Act)},
                Offer = {Name, walk_fixed(Fields, Act, Open), [Field || {Field, _, _} <- Fields]},
                lists:member(Offer, walk_list(Own)) orelse put(Own, [Offer | walk_list(Own)])
            end,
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

walk_list(Name) -> case get(Name) of undefined -> []; All -> All end.

%% The fields of an act that nobody fills in and that say one of a few things. A number or a text
%% can come from the record, as in one hour more, so another one is no other offer.
walk_fixed(Fields, Act, Open) ->
    #{Field => page_value(Shape, element(At, Act))
      || {Field, At, Shape} <- Fields, not lists:member(Field, Open), walk_picks(Shape), element(At, Act) =/= '$blank'}.

walk_picks({enum, _, _}) -> true;
walk_picks(bool) -> true;
walk_picks({nullable, Shape}) -> walk_picks(Shape);
walk_picks(_) -> false.

%% Whether one of these offers leads from the one value of a record to the other.
walk_covered(Offers, Previous, Next) ->
    lists:any(fun({_, Fixed, Names}) ->
        lists:all(fun({Name, Value}) ->
            case Fixed of
                #{Name := Own} -> Own =:= Value;
                _ -> lists:member(Name, Names) orelse map_get(Name, Previous) =:= Value
            end
        end, maps:to_list(Next))
    end, Offers).

%% What no page offered to this person and the service would do all the same: the rights and the
%% rule accept it, so only the view stands in the way. Each act comes once, with the number of
%% records, a page with the first one, what it holds and what would change. An act of which the
%% walk has never seen the service store anything has a question mark, and one that it cannot ask
%% about a hyphen.
walk_unoffered(Records, Person) ->
    Own = lists:sort([{Key, Value} || Key := {Value, mine} <- Records]),
    Seen = [Pair || {Key, _} = Pair <- Own, get({walk_shown, get(walk_world), Person, Key}) =/= undefined,
                    get({walk_failed, get(walk_world), Person, Key}) =:= undefined],
    Offer = walk_offer(Records, Person),
    May = fun(Record, Key, Act) ->
        put(page_read, #{}),
        Record =:= none orelse walk_seen(Records, Person, Record, Key),
        Offer({offers, Act}) =:= {ok, true}
    end,
    [case walk_open(own_act(Tag), Tag, Seen, Person, May, [Value || {_, Value} <- Own]) of
        [] -> <<>>;
        [One] when is_binary(One) -> [element(1, own_act(Tag)), $\t, One, <<"\t\t\t\n">>];
        [{Key, Value, Next} | _] = All ->
            {Name, _, _} = own_act(Tag),
            {_, Page} = get({walk_shown, get(walk_world), Person, Key}),
            [lists:join($\t, [Name, integer_to_binary(length(All)), Page, walk_said(Value), walk_changed(Value, Next)]), $\n]
    end || Tag <- walk_tags()].

walk_open({_, {change, _, _}, Fields}, _, Seen, Person, _, All) ->
    Names = [Name || {Name, _, _} <- Fields],
    Mine = [{Pair, walk_tries(element(2, Pair), Names, All)} || Pair <- Seen, walk_right(Person, Pair)],
    Asked = [{Pair, [Next || Next <- Tries, not walk_covered(walk_offers(Person, Pair), element(2, Pair), Next)]} || {Pair, Tries} <- Mine],
    Takes = fun({Key, Value}, Tries) -> lists:search(fun(Next) -> walk_stores(Person, Key, Value, Next) end, Tries) end,
    case [{Key, Value, Next} || {{Key, Value} = Pair, Tries} <- Asked, {value, Next} <- [Takes(Pair, Tries)]] of
        [] ->
            Left = lists:any(fun({_, Tries}) -> Tries =/= [] end, Asked),
            case Left andalso not lists:any(fun({Pair, Tries}) -> Takes(Pair, Tries) =/= false end, Mine) of true -> [<<"?">>]; false -> [] end;
        Found -> Found
    end;
%% A publication has only the key. The host says whether this person may publish the record as it
%% is, and the rule says whether it takes the result.
walk_open({Name, {publish, Kind, _}, _}, Tag, Seen, Person, May, _) ->
    {_, Field, _, _} = gate_policy(),
    [{Key, Value, Next} || {Key, Value} = Pair <- Seen, not lists:keymember(Name, 1, walk_offers(Person, Pair)),
                           Next <- [Value#{Field := <<"Published">>}], May(Kind, Key, {Tag, {key, Key}}),
                           try gate_vote(walk_command(Key, Next), Value) of ok -> true catch _:_ -> false end];
%% A new record needs no other one, and the walk has some that the rule accepts. But a person who
%% has as many as they may have gets no more, and the walk gives them all that it found.
walk_open({Name, create, _}, Tag, _, Person, May, [_ | _] = All) ->
    Asked = lists:keymember(Name, 1, walk_offers(Person, {none, none})) orelse not May(none, none, Tag),
    case length(All) < web_owned() of
        _ when Asked -> [];
        true -> [<<"0">>];
        false -> [<<"-">>]
    end;
%% The walk has no records inside another one, so it only knows that nobody has asked.
walk_open({Name, {child, _, _}, _}, _, Seen, Person, _, _) ->
    [<<"-">> || lists:any(fun(Pair) -> not lists:keymember(Name, 1, walk_offers(Person, Pair)) end, Seen)];
walk_open(_, _, _, _, _, _) -> [].

walk_offers(Person, {Key, _}) -> walk_list({walk_offered, get(walk_world), Person, Key}).

%% The values that an act could give a record: another one for one field, those that another
%% record has together, and a few for two fields.
walk_tries(Value, Names, All) ->
    {record, _, _, Fields} = aiv_schema(),
    Own = [{Name, Shape} || {Name, Shape} <- Fields, lists:member(Name, Names)],
    One = [Value#{Name := New} || {Name, Shape} <- Own, New <- walk_values(Shape), New =/= map_get(Name, Value)],
    Whole = lists:usort([maps:merge(Value, maps:with(Names, Other)) || Other <- All]),
    One ++ (Whole -- [Value]) ++ walk_pairs(Value, [{Name, walk_few(Shape)} || {Name, Shape} <- Own]).

%% The host's own change over this one record. A ledger without a key gets as far as storing it
%% and no further, so whoever reaches that would have changed the record. The rule comes first,
%% because it needs no process.
walk_stores(Role, Key, Previous, Next) ->
    walk_accepts(Next, Previous) andalso walk_gate(Role, Key, Previous, Next) =:= stored.

%% Whether the rights let this person change this record at all, whatever the rule says.
walk_right(Role, {Key, Value}) -> walk_gate(Role, Key, Value, #{}) =/= denied.

walk_gate(Role, Key, Previous, Fields) ->
    Live = #ledger{rows = #{Key => {1, Previous}}},
    Walk = #{<<"id">> => <<"walk">>, <<"actor">> => <<"walk">>},
    try gate_change(Role, maps:remove(<<"value">>, walk_command(Key, #{})), Fields, Walk, Live) of _ -> refused
    catch
        error:_:Stack -> case lists:keymember(persist, 2, Stack) of true -> stored; false -> refused end;
        throw:aiv_denied -> denied;
        _:_ -> refused
    end.

walk_command(Key, Value) -> #{<<"id">> => <<"walk">>, <<"key">> => Key, <<"version">> => 1, <<"value">> => Value}.

%% Whether the service takes this choice from this person. The Kit gives the names that a person
%% fills in, the one of the choice, the form with it and the form with a choice that the control
%% shows. The rule can ask more of the other fields than a plain value, so they also get those of
%% each record. If it takes nothing at all, also not what the control shows, nobody knows.
walk_choice(Choice, Records, Person) ->
    [Open, Field, Hidden, Shown] = binary:split(Choice, <<" ">>, [global]),
    Others = binary:split(Open, <<",">>, [global]) -- [Field],
    Takes = fun(Body) ->
        case 'aiv@pages':sent(Body) of
            {ok, Act, _, _, _} ->
                {_, Does, Fields} = own_act(page_tag_of(Act)),
                Given = page_fields(Fields, Act),
                Tries = [Given | [maps:merge(Given, maps:with(Others, Value)) || Value <- get(walk_records)]],
                walk_takes(Does, Act, Tries, Records, Person);
            _ -> false
        end
    end,
    case Takes(Hidden) of
        true -> page;
        unasked -> unasked;
        false -> case Shown =/= <<"-">> andalso Takes(Shown) of true -> none; _ -> unasked end
    end.

walk_takes({child, _, _}, _, _, _, _) -> unasked;
walk_takes(create, _, Tries, _, _) -> lists:any(fun(Next) -> walk_accepts(Next, none) end, Tries);
walk_takes({change, _, _} = Does, Act, Tries, Records, Person) ->
    Key = walk_about(Does, Act),
    case Records of
        #{Key := {Value, mine}} ->
            lists:any(fun(Given) -> Next = maps:merge(Value, Given), Next =/= Value andalso walk_stores(Person, Key, Value, Next) end, Tries);
        _ -> false
    end;
walk_takes(_, _, _, _, _) -> false.

%% The fields of a record that say in what state it is. Its texts are made up.
walk_said(Value) ->
    {record, _, _, Fields} = aiv_schema(),
    lists:join(<<", ">>, [[Name, $\s, Text] || {Name, Shape} <- Fields, Text <- [walk_text(Shape, map_get(Name, Value))], Text =/= none]).

%% The fields that change, with the new value of each that has no made up text.
walk_changed(Value, Next) ->
    {record, _, _, Fields} = aiv_schema(),
    lists:join(<<" and ">>, [case walk_text(Shape, New) of none -> [<<"another ">>, Name]; Text -> [Name, $\s, Text] end
                            || {Name, Shape} <- Fields, New <- [map_get(Name, Next)], New =/= map_get(Name, Value)]).

walk_text({enum, _, _}, Value) -> Value;
walk_text(int, Value) -> integer_to_binary(Value);
walk_text(bool, true) -> <<"True">>;
walk_text(bool, false) -> <<"False">>;
walk_text(_, _) -> none.

%% Records that the rule of the service accepts, and what no record has. They follow from the
%% type, the rule and the numbers of the view, so every walk of a program has the same ones.
%%
%% The search has goals: each value of each field that walk_values/1 names, each two alternatives
%% of two fields together, and each alternative with each number. A record counts if it reaches a
%% new one. From every record the search changes one field in every way, so it is over when
%% nothing new comes up. Then it looks for each alternative that is still missing with up to
%% three changes at once.
walk_records() ->
    {record, _, _, Fields} = aiv_schema(),
    Values = [{Name, walk_values(Shape)} || {Name, Shape} <- Fields],
    Few = [{Name, walk_few(Shape)} || {Name, Shape} <- Fields],
    Plain = maps:from_list([{Name, hd(All)} || {Name, All} <- Values]),
    Start = [Plain | [Plain#{Name := Value} || {Name, All} <- Few, Value <- All, Value =/= map_get(Name, Plain)]],
    {Found, Seen, Cut} = case walk_nearest(Start, none, Values, Few) of
        none -> {[], #{}, []};
        {First, none} ->
            {Full, Before} = walk_full({First, none}, Fields),
            Goals = [Goal || Record <- [First, Full], Goal <- walk_goals(maps:keys(Record), Record, Fields)],
            walk_grow([First, Full], lists:uniq([{Full, Before}, {First, none}]), maps:from_keys(Goals, true), #{}, {Fields, Values, Few})
    end,
    Records = walk_named(Found),
    Page = [<<"a second page of the list">> || Found =/= [], web_collection(), length(Records) =< web_collection_default() + 1],
    Missing = [[<<"found no record with ">>, Text] || Found =/= [], {Name, Shape} <- Fields, Text <- walk_missing(Shape, Name, Seen)],
    {Records, Missing ++ Page ++ Cut}.

%% Whether the rule stores this value, as a new record or in place of another one.
walk_accepts(Next, Prior) ->
    Shape = aiv_schema(),
    try
        ok = gate_integrity(#{<<"value">> => Next}),
        commit =:= aiv_vote(<<"r01">>, decode_record(Shape, Next), case Prior of none -> {error, nil}; _ -> {ok, decode_record(Shape, Prior)} end)
    catch _:_ -> false end.

walk_try(Next, Prior) ->
    case walk_accepts(Next, none) of
        true -> {Next, none};
        false -> Prior =/= none andalso walk_accepts(Next, Prior) andalso {Next, Prior}
    end.

walk_grow([], All, Seen, Tried, {Fields, Values, Few} = Types) ->
    Bases = walk_bases(lists:reverse(All), Fields),
    Wanted = [{Name, Value, Base} || {Name, Shape} <- Fields, {Goal, Value} <- walk_wanted(Shape, Name), not is_map_key(Goal, Seen),
                                     Base <- Bases, not is_map_key({Goal, Base}, Tried)],
    case walk_reach(Wanted, Values, Few) of
        none -> {lists:reverse(All), Seen, []};
        {Next, Prior} ->
            New = walk_goals(maps:keys(Next), Next, Fields),
            Known = maps:from_keys([{Goal, Base} || {Name, Shape} <- Fields, {Goal, _} <- walk_wanted(Shape, Name), Base <- Bases], true),
            walk_grow([Next], [{Next, Prior} | All], maps:merge(Seen, maps:from_keys(New, true)), maps:merge(Tried, Known), Types)
    end;
walk_grow(_, All, Seen, _, _) when length(All) >= ?WALK_RECORDS ->
    {lists:reverse(All), Seen, [<<"more records than the first ", (integer_to_binary(?WALK_RECORDS))/binary>>]};
walk_grow([Record | Rest], All, Seen, Tried, {Fields, Values, _} = Types) ->
    {New, More, Now} = lists:foldl(fun(Change, {Own, Pairs, Goals} = Before) ->
        Next = maps:merge(Record, Change),
        Fresh = [Goal || Goal <- walk_goals(maps:keys(Change), Next, Fields), not is_map_key(Goal, Goals)],
        case Fresh =/= [] andalso walk_try(Next, Record) of
            false -> Before;
            Pair -> {[Next | Own], [Pair | Pairs], maps:merge(Goals, maps:from_keys(Fresh, true))}
        end
    end, {[], All, Seen}, walk_changes(Record, Fields, Values)),
    walk_grow(Rest ++ lists:reverse(New), More, Now, Tried, Types).

%% This record with something in every field in which the rule lets it stand. One thing can need
%% another one, so whatever was refused is tried again.
walk_full({Record, _} = Own, Fields) ->
    Full = lists:foldl(fun({Name, Value}, {Now, _} = Before) ->
        case walk_try(Now#{Name := Value}, Now) of false -> Before; Next -> Next end
    end, Own, [{Name, Value} || {Name, Shape} <- Fields, {{_, Holds}, Value} <- walk_wanted(Shape, Name), Holds =:= filled orelse Holds =:= value,
                                lists:member(map_get(Name, Record), [<<>>, null, []])]),
    case Full of Own -> Own; _ -> walk_full(Full, Fields) end.

%% Every number changes at once first, because one record then reaches several goals.
walk_changes(Record, Fields, Values) ->
    Numbers = [{Name, All} || {Name, int} <- Fields, {Own, All} <- Values, Own =:= Name],
    Most = case Numbers of [_, _ | _] -> lists:max([length(All) || {_, All} <- Numbers]); _ -> 0 end,
    [#{Name => lists:nth(min(At, length(All)), All) || {Name, All} <- Numbers} || At <- lists:seq(1, Most)]
        ++ [#{Name => Value} || {Name, All} <- Values, Value <- All, Value =/= map_get(Name, Record)].

%% What a record reaches with these fields: what each one holds, and with which other field.
walk_goals(Names, Record, Fields) ->
    All = [{Name, walk_facets(Shape, map_get(Name, Record), Name)} || {Name, Shape} <- Fields],
    Own = [Pair || {Name, _} = Pair <- All, lists:member(Name, Names)],
    [{Path, Holds} || {_, Facets} <- Own, {Path, Holds, _} <- Facets]
        ++ [case A < B of true -> {A, HoldsA, B, HoldsB}; false -> {B, HoldsB, A, HoldsA} end
            || {A, FacetsA} <- Own, {PathA, HoldsA, KindA} <- FacetsA, PathA =:= A, KindA =/= text,
               {B, FacetsB} <- All, B =/= A, {PathB, HoldsB, KindB} <- FacetsB, PathB =:= B, walk_together(KindA, KindB)].

walk_together(pick, number) -> true;
walk_together(number, pick) -> true;
walk_together(A, B) -> lists:member(A, [pick, some]) andalso lists:member(B, [pick, some]).

%% What a value holds: its place, what stands there and what kind of answer that is.
walk_facets({enum, _, _}, Value, Path) -> [{Path, Value, pick}];
walk_facets(bool, Value, Path) -> [{Path, Value, pick}];
walk_facets(int, Value, Path) -> [{Path, Value, number}];
walk_facets(string, <<>>, Path) -> [{Path, empty, some}];
walk_facets(string, Value, Path) -> [{Path, filled, some}, {Path, Value, text}];
walk_facets({nullable, _}, null, Path) -> [{Path, null, some}];
walk_facets({nullable, Shape}, Value, Path) -> [{Path, value, some} | walk_facets(Shape, Value, Path)];
walk_facets({list, _}, [], Path) -> [{Path, empty, some}];
walk_facets({list, Shape}, Values, Path) ->
    [{Path, filled, some}, {Path, {items, min(3, length(Values))}, text} | lists:append([walk_facets(Shape, Value, [Path, items]) || Value <- Values])];
walk_facets({record, _, _, Fields}, Value, Path) -> lists:append([walk_facets(Shape, map_get(Name, Value), [Path, Name]) || {Name, Shape} <- Fields]);
walk_facets(_, Value, Path) -> [{Path, Value, text}].

%% The alternatives of a field, each with a value that has it.
walk_wanted({enum, _, All}, Name) -> [{{Name, One}, One} || {One, _} <- All];
walk_wanted(bool, Name) -> [{{Name, One}, One} || One <- [false, true]];
walk_wanted(string, Name) -> [{{Name, filled}, <<"Word">>}, {{Name, empty}, <<>>}];
walk_wanted({nullable, Shape}, Name) -> [{{Name, null}, null}, {{Name, value}, hd(walk_values(Shape))}];
walk_wanted({list, Shape}, Name) -> [{{Name, empty}, []}, {{Name, filled}, [hd(walk_values(Shape))]}];
walk_wanted(_, _) -> [].

%% The first record, the full one and one with each alternative. The missing ones may be near.
walk_bases(All, Fields) ->
    Picks = [{Name, One} || {Name, Shape} <- Fields, walk_picks(Shape), {{_, One}, _} <- walk_wanted(Shape, Name)],
    Own = [hd(Has) || {Name, One} <- Picks, Has <- [[Record || {Record, _} <- All, map_get(Name, Record) =:= One]], Has =/= []],
    lists:sublist(lists:uniq([Record || {Record, _} <- lists:sublist(All, 2)] ++ Own), 12).

walk_reach([], _, _) -> none;
walk_reach([{Name, Value, Base} | Rest], Values, Few) ->
    Other = fun(All) -> lists:keydelete(Name, 1, All) end,
    case walk_near(Base#{Name := Value}, Base, Other(Values), Other(Few)) of
        none -> walk_reach(Rest, Values, Few);
        Pair -> Pair
    end.

walk_nearest([], _, _, _) -> none;
walk_nearest([Record | Rest], Prior, Values, Few) ->
    case walk_near(Record, Prior, Values, Few) of none -> walk_nearest(Rest, Prior, Values, Few); Pair -> Pair end.

%% This record if the rule accepts it, or else the first one with one or two more changes. For a
%% large type two changes at once have only a few values. What the search misses then is an
%% alternative, and the walk names it.
walk_near(Record, Prior, Values, Few) ->
    One = fun() -> [Record#{Name := Value} || {Name, All} <- Values, Value <- All, Value =/= map_get(Name, Record)] end,
    Size = lists:sum([length(All) || {_, All} <- Values]),
    Two = fun() -> walk_pairs(Record, case Size =< 200 of true -> Values; false -> Few end) end,
    walk_firsts([fun() -> [Record] end, One, Two], Prior).

walk_firsts([], _) -> none;
walk_firsts([Give | Rest], Prior) ->
    case lists:search(fun(Next) -> walk_try(Next, Prior) =/= false end, Give()) of
        {value, Next} -> walk_try(Next, Prior);
        false -> walk_firsts(Rest, Prior)
    end.

walk_pairs(Record, Values) ->
    [Record#{A := One, B := Two} || {A, As} <- Values, {B, Bs} <- Values, A < B,
                                   One <- As, One =/= map_get(A, Record), Two <- Bs, Two =/= map_get(B, Record)].

%% The values of a type that a record gets, the plain one first.
walk_values(string) ->
    [<<"Word">>, <<>>, <<"a <b> & \"c\"">>, binary:copy(<<"longword">>, 20) | walk_words()];
walk_values(int) ->
    [1 | lists:usort([1000000, -1, 0, 2 | [N + D || N <- walk_numbers(), D <- [-1, 0, 1]]]) -- [1]];
walk_values(bool) -> [false, true];
walk_values({enum, _, All}) -> [Name || {Name, _} <- All];
walk_values({nullable, Shape}) -> [null | walk_values(Shape)];
walk_values({list, Shape}) ->
    [First | Rest] = All = walk_values(Shape),
    [[], [First], lists:sublist(All ++ [First, First], 3) | [[One] || One <- Rest]];
walk_values({record, _, _, Fields}) ->
    Plain = maps:from_list([{Name, hd(walk_values(Shape))} || {Name, Shape} <- Fields]),
    [Plain | [Plain#{Name := Value} || {Name, Shape} <- Fields, Value <- tl(walk_values(Shape))]].

%% For several fields at once.
walk_few(int) -> [1, 0, 1000000];
walk_few(string) -> [<<"Word">>, <<>>];
walk_few({nullable, Shape}) -> [null, hd(walk_values(Shape))];
walk_few({list, Shape}) -> [[], [hd(walk_values(Shape))]];
walk_few({record, _, _, _} = Shape) -> [hd(walk_values(Shape))];
walk_few(Shape) -> walk_values(Shape).

%% The alternatives of a type that no accepted record has. A rule often asks for a text or a
%% value, so nobody hears of an empty one that is missing.
walk_missing({enum, _, All}, Path, Seen) -> [[walk_path(Path), $\s, One] || {One, _} <- All, not is_map_key({Path, One}, Seen)];
walk_missing(bool, Path, Seen) -> [[walk_path(Path), $\s, walk_text(bool, One)] || One <- [true, false], not is_map_key({Path, One}, Seen)];
walk_missing({nullable, Shape}, Path, Seen) ->
    case Seen of #{{Path, value} := _} -> walk_missing(Shape, Path, Seen); _ -> [[<<"a value in ">>, walk_path(Path)]] end;
walk_missing({list, Shape}, Path, Seen) ->
    case Seen of #{{Path, filled} := _} -> walk_missing(Shape, [Path, items], Seen); _ -> [[<<"anything in ">>, walk_path(Path)]] end;
walk_missing({record, _, _, Fields}, Path, Seen) -> lists:append([walk_missing(Shape, [Path, Name], Seen) || {Name, Shape} <- Fields]);
walk_missing(_, _, _) -> [].

walk_path([Path, items]) -> walk_path(Path);
walk_path([Path, Name]) -> [walk_path(Path), $., Name];
walk_path(Name) -> Name.

%% Enough of them for a second page of a list, and the last one is somebody else's. A record
%% that comes again gets another number, and stays out if the rule takes no other text.
walk_named([]) -> [];
walk_named(Found) ->
    Most = case web_collection() of true -> web_collection_default() + 2; false -> 0 end,
    More = lists:append(lists:duplicate(Most div length(Found) + 1, Found)),
    All = Found ++ lists:sublist(More, max(0, Most - length(Found))),
    Own = lists:uniq([walk_own(Record, Prior, At) || {At, {Record, Prior}} <- lists:enumerate(All)]),
    [{<<"theirs">>, {walk_own(Record, Prior, 0), theirs}} || {Record, Prior} <- [hd(Found)]]
        ++ [{walk_key(At), {Record, mine}} || {At, Record} <- lists:enumerate(Own)].

walk_key(At) -> iolist_to_binary([$r, [$0 + At div N rem 10 || N <- [100, 10, 1]]]).

%% A word that a text of some record has, for a search.
walk_word(Records) ->
    {record, _, _, Fields} = aiv_schema(),
    Texts = [Text || {_, {Value, mine}} <- Records, {Name, string} <- Fields, Text <- [map_get(Name, Value)], Text =/= <<>>],
    case Texts of [] -> <<>>; [First | _] -> hd(binary:split(First, <<" ">>)) end.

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
