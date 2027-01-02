%% The entry of `aivk walk`, beside the host of the pages. Each line of the input asks for pages:
%% the world, the person and the addresses, with a tab between them. The answer to each address is
%% one line with what became of it, its own address, its kind and the length of the text behind it.
%% The Kit adds walk_words/0 and walk_numbers/0, the texts and numbers that the rule compares.

%% The search for records ends by itself. If it has found this many, the walk says that it
%% stopped there.
-define(WALK_RECORDS, 900).
%% What a rule and an operation have in the service, in milliseconds and in words.
-define(WALK_TIME, 1000).
-define(WALK_HEAP, 4000000).
%% The pages of one shape that the comparison of two stores tries for each person.
-define(TWICE_PAGES, 2).

%% A review and a program that goes out wait so many seconds at most, whatever runs then.
walk(Args) ->
    %% Only aivk walk says what an erasure leaves that nobody can change. It takes seconds if a rule is slow.
    {Stuck, Most} = lists:partition(fun(Own) -> Own =:= "stuck" end, Args),
    persistent_term:put(walk_asks_stuck, Stuck =/= []),
    [spawn(fun() -> timer:sleep(1000 * list_to_integer(Own)), halt(75, [{flush, false}]) end) || Own <- Most],
    %% A rule that fills the memory ends the walk and not the computer. No process of it may have more
    %% than 1 GB, and a program with a hundred kinds of record needs 195 MB in all.
    Heap = #{size => 1 bsl 27, kill => true, error_logger => false},
    _ = {process_flag(max_heap_size, Heap), erlang:system_flag(max_heap_size, Heap)},
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    {Records, Missing, Kept} = walk_records(),
    %% An operator starts some records. Before anybody adds one they are the only ones there.
    Begun = [One || {{Kind, <<"main">>}, _} = One <- Records, walk_started(Kind)],
    %% Every process reads the worlds from here, and none has a copy of its own.
    persistent_term:put(walk_worlds, #{empty => maps:from_list(Begun), full => maps:from_list(Records)}),
    Written = [begin {url, Address} = 'aiv@pages':address(Page), Address end || Page <- walk_written()],
    walk_tell([{records, integer_to_binary(length(Records)), <<>>, lists:join($\n, Missing)},
               {keys, <<>>, <<>>, lists:join($\n, [[Kind, $\t, Key, $\t, walk_state(Kind, Value)] || Whose <- [mine, theirs], {{Kind, Key}, {Value, Own}} <- Records, Own =:= Whose])},
               {written, walk_word(Records), <<>>, lists:join($\n, Written)},
               {many, <<>>, <<>>, lists:join($\n, walk_many(Records))},
               {stuck, <<>>, <<>>, lists:join($\n, Kept)}]),
    walk_next().

walk_next() ->
    case file:read_line(standard_io) of
        eof -> ok;
        {ok, Line} ->
            [World, Person | Addresses] = binary:split(binary:part(Line, 0, byte_size(Line) - 1), <<"\t">>, [global]),
            put(walk_world, World),
            walk_tell(walk_pages(Addresses, map_get(binary_to_existing_atom(World), persistent_term:get(walk_worlds)), binary_to_atom(Person))),
            walk_next()
    end.

walk_tell(Answers) ->
    ok = file:write(standard_io, [begin
        Bytes = iolist_to_binary(Text),
        [atom_to_binary(What), $\t, Own, $\t, Kind, $\t, integer_to_binary(byte_size(Bytes)), $\n, Bytes]
    end || {What, Own, Kind, Text} <- Answers]).

%% A single question stays in this process. Several pages are made side by side, and then each one
%% leaves here what it would have left if they had come one after the other. Beside others a view
%% can run out of time that has enough of it alone, so whatever has stopped runs again here.
walk_pages(Addresses, Records, Person) when Person =:= '-'; tl(Addresses) =:= [] -> [walk_made(Address, Records, Person) || Address <- Addresses];
walk_pages(Addresses, Records, Person) ->
    World = get(walk_world),
    Made = walk_parallel(fun(Address) ->
        put(walk_world, World),
        Answer = walk_made(Address, Records, Person),
        {Answer, [One || {Name, _} = One <- erase(), is_tuple(Name)]}
    end, Addresses, []),
    [case Answer of
        {failed, _, _, [Why | _]} when Why =:= <<"time">>; Why =:= <<"memory">> -> walk_made(Address, Records, Person);
        _ -> [walk_keep(One) || One <- Left], Answer
    end || {Address, {Answer, Left}} <- lists:zip(Addresses, Made)].

walk_made(Address, Records, Person) -> {What, Own, Kind, Text} = walk_page(Address, Records, Person), {What, Own, Kind, walk_heard(Text)}.

%% As many at a time as this machine has cores, and the answers in the order of the items. Known is
%% what each process has in its dictionary at the start.
walk_parallel(Do, Items, Known) ->
    {Self, Next, All} = {self(), atomics:new(1, []), list_to_tuple(Items)},
    Pids = [spawn_link(fun() -> [put(Name, Value) || {Name, Value} <- Known], Self ! {self(), walk_work(Do, All, Next)} end)
            || _ <- lists:seq(1, min(tuple_size(All), erlang:system_info(schedulers_online)))],
    [Own || {_, Own} <- lists:keysort(1, lists:append([receive {Pid, Own} -> Own end || Pid <- Pids]))].
walk_work(Do, All, Next) ->
    case atomics:add_get(Next, 1, 1) of
        At when At =< tuple_size(All) -> [{At, Do(element(At, All))} | walk_work(Do, All, Next)];
        _ -> []
    end.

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
walk_page(<<"!endless">>, _, _) -> {page, <<>>, <<>>, walk_endless()};
walk_page(<<"!twice">>, Records, _) -> {page, <<>>, <<>>, twice(Records)};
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
            [walk_shown(element(1, Answer), Person, Name0, How, Own) || {Name0, How} <- get(walk_read)],
            get(walk_world) =:= <<"full">> andalso walk_shaped(Answer, Person, Page),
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
walk_ran(Own, Name, {failed, Why, Place} = Ran) ->
    walk_stopped(Ran) andalso get(walk_world) =:= <<"full">> andalso put(walk_stopped, true),
    {failed, Own, Name, [atom_to_binary(Why), $\t, Place]}.

%% Whether a page, a rule or an operation had no time or no memory left. Another computer can have
%% enough of both.
walk_stopped({failed, Why, _}) -> Why =:= time orelse Why =:= memory;
walk_stopped({refused, 503, _}) -> true;
walk_stopped(_) -> false.

-ifndef(AIV_WEB).
walk_records() -> {[], [], []}.
walk_started(_) -> false.
walk_reader(_, _) -> none.
walk_offer(_, Person) -> page_offer(Person, none, none).
walk_shown(_, _, _, _, _) -> ok.
walk_shaped(_, _, _) -> ok.
walk_keep(_) -> ok.
walk_word(_) -> <<>>.
walk_unoffered(_, _) -> <<>>.
walk_choice(_, _, _) -> none.
walk_many(_) -> [].
walk_endless() -> <<>>.
walk_state(_, _) -> <<>>.
-else.
%% Records says for the kind and the key of each one the value and whose it is. What a person
%% gets of a record, which fields and which forms is up to the host: a page asks as it asks in
%% the service, and only page_service/3 has another answer here. Only the pages of a list are
%% made here, because the host makes them in SQL.
walk_reader(Records, Person) ->
    Owner = {walk, {Records, Person}},
    Host = case Person of nobody -> page_visitor(Owner); _ -> page_reader(<<"walk">>, Owner) end,
    fun(Question) -> Person =:= nobody orelse put(page_known, true), Host(Question) end.

walk_read(Name, How) -> put(walk_read, [{Name, How} | walk_list(walk_read)]).

%% The same page of a list as in the service, in the order of the keys.
walk_divided(All, After, Limit, Newest) ->
    Sorted = case Newest of true -> lists:reverse(lists:sort(All)); false -> lists:sort(All) end,
    Rest = [One || {Key, _} = One <- Sorted, After =:= <<>> orelse (case Newest of true -> Key < After; false -> Key > After end)],
    Own = lists:sublist(Rest, Limit),
    {Own, case length(Rest) > length(Own) of true -> element(1, lists:last(Own)); false -> null end}.

-ifdef(AIV_KINDS).
walk_kinds() -> kinds().
walk_started(Kind) -> #{within := Within, owned := Most} = kind(Kind), Within =:= none andalso Most =:= 0.
walk_vote(Kind, Key, Next, Prior) -> kind_vote(Kind, Key, Next, Prior).
walk_whole(_, _) -> ok.
walk_lists(Kind) -> maps:get(list, kind(Kind)).
walk_most(Kind) -> case kind(Kind) of #{owned := 0} -> infinity; #{owned := Most} -> Most end.

%% The records of one kind. A store with as many records as the full world has the same ones, so
%% nobody has to go through those of all other kinds.
walk_those(Records, Kind) ->
    Full = map_get(full, persistent_term:get(walk_worlds)),
    case map_size(Records) =:= map_size(Full) of
        true -> [{Key, map_get({Kind, Key}, Records)} || Key <- walk_once({walk_keys, Kind}, fun() -> [Key || {Own, Key} := _ <- Full, Own =:= Kind] end)];
        false -> [{Key, One} || {Own, Key} := One <- Records, Own =:= Kind]
    end.

%% The records of their own that somebody has: no more than the service lets them create, and
%% each of the people has other ones. A page about one record shows them all.
walk_held(Records, Person, Kind) ->
    All = lists:sort([Key || walk_owns(Kind, Person), {Key, {_, mine}} <- walk_those(Records, Kind)]),
    case walk_most(Kind) of
        Most when Most < length(All) ->
            At = maps:get(Person, #{person => 1, owner => 2, editor => 3}, 0) * Most rem length(All),
            {Before, After} = lists:split(At, All),
            lists:sublist(After ++ Before, Most);
        _ -> All
    end.

%% What nobody has in a list, because the service lets nobody have so many.
walk_unheld(Kind, Found) ->
    Most = walk_most(Kind),
    Owners = length([Person || Person <- walk_people(), walk_owns(Kind, Person)]),
    [[<<"a list of ">>, Kind, <<" with ">>, integer_to_binary(Found - Most * Owners),
      <<" more values that the rule accepts, because one person has at most ">>, integer_to_binary(Most)]
     || Most =/= infinity, Found > Most * Owners].

%% Who owns the records that lie in no other one or in one of an operator. The staff changes the
%% records of others, so it owns only what nobody but the owner reads.
walk_owns(_, Person) when Person =:= nobody; Person =:= newcomer -> false;
walk_owns(Kind, Person) ->
    case kind(Kind) of
        #{owned := 0} -> false;
        #{reads := owner} -> true;
        _ -> Person =:= case walk_begun() of true -> person; false -> owner end
    end.

%% Whether an operator starts records of some kind.
walk_begun() -> walk_once(walk_begun, fun() -> lists:any(fun walk_started/1, kinds()) end).

walk_full(Records, Person, Kind) -> length(walk_held(Records, Person, Kind)) >= walk_most(Kind).
walk_text_key(Kind) -> maps:get(key, kind(Kind)).
%% The fields that can go while their record stays, those about one person together.
walk_going(Kind) ->
    #{whom := Whom, about := About} = kind(Kind),
    maps:values(maps:groups_from_list(fun({_, Whose}) -> Whose end, fun({Field, _}) -> Field end,
        [One || {_, Whose} = One <- maps:to_list(About), Whose =/= nobody, Whose =/= Whom])).
walk_clear(Kind, Value) -> people_shown(kind(Kind), Value).
walk_within(Kind) -> case kind(Kind) of #{within := {Field, Above}} -> {Field, Above}; _ -> none end.

walk_service({get, Kind, Keys}, _, {Records, Person}) ->
    [walk_read({Kind, Key}, get) || Key <- Keys],
    {[people_raw(Record) || Key <- Keys, Record <- walk_record(Records, Person, Kind, Key), people_shows(Record)], read};
walk_service({named, Kind, Place, Name}, _, {Records, Person}) ->
    #{key := Field} = K = kind(Kind),
    All = [Key || {Key, {#{Field := Text} = Value, _}} <- walk_those(Records, Kind), Text =:= Name, walk_lies(K, Value, list, Place)],
    walk_service({get, Kind, lists:sublist(lists:sort(All), 1)}, none, {Records, Person});
walk_service({What, Kind, Place, After, Limit}, _, {Records, Person}) when What =:= list; What =:= mine; What =:= public ->
    #{newest := Newest} = K = kind(Kind),
    Held = walk_held(Records, Person, Kind),
    All = [{Key, Record} || {Key, {Value, _}} <- walk_those(Records, Kind), walk_lies(K, Value, What, Place),
                            Record <- walk_record(Records, Person, Kind, Key), people_shows(Record),
                            What =:= public orelse maps:get(role, Record) =/= owner orelse lists:member(Key, Held),
                            case What of
                                list -> maps:get(role, Record) =/= denied;
                                mine -> maps:get(role, Record) =:= owner;
                                public -> maps:get(clear, Record) andalso people_shown(K, Value)
                            end],
    {Own, Next} = walk_divided(All, After, Limit, Newest),
    [walk_read({Kind, Key}, list) || {Key, _} <- Own],
    {#{<<"items">> => [people_raw(Record) || {_, Record} <- Own], <<"next">> => Next}, read};
walk_service({may, {create, Kind, none}}, _, _) -> gate_require(maps:get(owned, kind(Kind)) > 0), {#{}, read};
walk_service({may, {create, Kind, Key}}, _, {Records, Person}) ->
    #{within := {_, Above}} = K = kind(Kind),
    [Around] = case walk_record(Records, Person, Above, Key) of [] -> throw(aiv_denied); One -> One end,
    gate_require(people_reads(Around)),
    _ = people_under(K, Around),
    {#{}, read}.

walk_lies(#{within := none}, _, _, _) -> true;
walk_lies(_, _, mine, _) -> true;
walk_lies(#{within := {Field, _}}, Value, _, {ok, Key}) -> map_get(Field, Value) =:= Key;
walk_lies(_, _, _, _) -> false.

%% A record as the host has it after a statement, with the role that this person has.
walk_record(Records, Person, Kind, Key) ->
    case Records of
        #{{Kind, Key} := {Value, Whose}} ->
            K = kind(Kind),
            {Above, Names, Clear, Upper} = case walk_around(Records, Person, K, Value) of
                none -> {[], [], true, denied};
                #{above := Line, names := Whole, clear := Bright, role := Role, kind := Of, key := Outer, value := Around} ->
                    Name = people_name(kind(Of), Outer),
                    {Line ++ [Name], Whole ++ [Name], Bright andalso people_shown(kind(Of), Around),
                     case Role of owner -> editor; _ -> Role end}
            end,
            Own = walk_role(K, Whose, Person),
            Best = case people_height(Own) >= people_height(Upper) of true -> Own; false -> Upper end,
            [people_effective(K, #{kind => Kind, key => Key, entity => people_name(K, Key), above => Above, names => Names, version => 1, seen => [1, 1, 1, 1],
               value => Value, made => none, clear => Clear, role => Best, grant => none, now => walk_time()})];
        _ -> []
    end.

walk_around(_, _, #{within := none}, _) -> none;
walk_around(Records, Person, #{within := {Field, Above}}, Value) ->
    case walk_record(Records, Person, Above, map_get(Field, Value)) of [Around] -> Around; [] -> none end.

%% Whoever walks as the staff has that role on what an operator has started. Without a record of
%% an operator the role is the one on each record that lies in no other one.
walk_role(_, theirs, _) -> denied;
walk_role(_, _, Person) when Person =:= nobody; Person =:= newcomer -> denied;
walk_role(#{within := Within, owned := 0}, _, Person) ->
    case Within =:= none andalso Person =/= person of true -> Person; false -> denied end;
walk_role(#{name := Kind, within := Within}, _, Person) ->
    case walk_owns(Kind, Person) of
        true -> owner;
        false when Within =:= none -> case walk_begun() of true -> denied; false -> Person end;
        false -> denied
    end.

%% Whether the rights let this person change this record, and whether the service stores it.
walk_right(Records, Person, Kind, Key) ->
    case walk_record(Records, Person, Kind, Key) of [Record] -> people_reads(Record) andalso people_writes(Record); [] -> false end.

walk_stores(Records, Person, Kind, Key, _, Asked) ->
    case walk_record(Records, Person, Kind, Key) of
        [#{value := Previous, now := Time} = Record] ->
            try
                Next = people_next(kind(Kind), Previous, Asked, Time),
                ok = people_ended(kind(Kind), Record, Next),
                people_reads(Record) andalso people_writes(Record) andalso walk_accepts(Kind, Next, Previous) andalso
                    ok =:= people_stays(kind(Kind), 1, Previous, Next) andalso walk_nameless(Records, kind(Kind), Key, Next)
            catch throw:_ -> false end;
        [] -> false
    end.

%% Whether no other record in the same one has this name.
walk_nameless(_, #{key := none}, _, _) -> true;
walk_nameless(Records, #{name := Kind, key := Field, within := Within}, Key, Next) ->
    Place = fun(Value) -> {map_get(Field, Value), case Within of none -> none; {Above, _} -> map_get(Above, Value) end} end,
    map_get(Field, Next) =:= <<>> orelse
        [] =:= [Other || {Other, {Value, _}} <- walk_those(Records, Kind), Other =/= Key, Place(Value) =:= Place(Next)].

%% The same for a person who gives fields another value, and not an operation of the program.
walk_changes(Records, Person, Kind, Key, Previous, Next) ->
    [#{role := Role}] = walk_record(Records, Person, Kind, Key),
    record_changes(Kind, Role, [Name || Name := Value <- Next, map_get(Name, Previous) =/= Value])
        andalso walk_stores(Records, Person, Kind, Key, Previous, Next).

%% What an operation makes of a record for this person, with the records that it asks for.
walk_operation(Records, Person, Kind, Name, Key, _, Input) ->
    case walk_record(Records, Person, Kind, Key) of
        [#{role := Role, value := Previous}] when Role =/= denied -> walk_run(Records, Person, Kind, Name, Role, Key, Previous, Input);
        _ -> refused
    end.

%% The same for a new record, which is the one of whoever creates it if each person has their own.
walk_built(Records, Person, Kind, Input) ->
    Role = case walk_most(Kind) of infinity -> editor; _ -> owner end,
    walk_run(Records, Person, Kind, <<"create">>, Role, <<"new">>, none, Input).

walk_run(Records, Person, Kind, Name, Role, Key, Previous, Input) ->
    case persistent_term:get({twice_never, Kind, Name}, false) of
        false -> walk_run(Records, Person, Kind, Name, Role, Key, Previous, Input, 3);
        _ -> put(walk_halted, [{Kind, Key} | walk_list(walk_halted)]), refused
    end.
walk_run(Records, Person, Kind, Name, Role, Key, Previous, Input, Left) ->
    Start = erlang:monotonic_time(millisecond),
    [Me, Other] = [binary:encode_hex(crypto:hash(sha256, Who), lowercase) || Who <- [<<"me">>, <<"other">>]],
    Ctx = #{<<"role">> => people_word(Role), <<"actor">> => Me, <<"now">> => walk_time(), <<"created">> => walk_time(),
            <<"author">> => case Role of owner -> Me; _ -> Other end, <<"key">> => Key},
    Live = {walk, {Records, Person}},
    try
        {Asked, _} = people_run(kind(Kind), Name, Ctx, Input, Previous, #{}, <<"walk">>, Live),
        Old = case Previous of none -> #{}; _ -> Previous end,
        Next = people_next(kind(Kind), Old, Asked, walk_time()),
        _ = people_refers(kind(Kind), Old, Next, #{}, <<"walk">>, Live),
        {ok, Next}
    catch
        error:operation_failed ->
            %% The host has given it its second (people_alone in people.hrl).
            case erlang:monotonic_time(millisecond) - Start >= ?WALK_TIME of
                true when Left > 1 -> walk_run(Records, Person, Kind, Name, Role, Key, Previous, Input, Left - 1);
                Late -> Late andalso walk_never(Kind, Name, time), put(walk_halted, [{Kind, Key} | walk_list(walk_halted)]), refused
            end;
        _:_ -> refused
    end.

%% What people_load/4 has for a walker in place of the rows of the database.
walk_load({Records, Person}, Wanted) ->
    {walk, #{Name => Record || {Kind, Key} = Name <- Wanted, Record <- walk_record(Records, Person, Kind, Key)}}.

walk_time() -> aiv_rt:now().

%% The host gives an operation so many records and no more. A record that names more in one list
%% gets that refusal each time, so its rule has to stop it before.
walk_many(Records) ->
    [lists:join($\t, [Kind, Name, Of, Field, Wanted, integer_to_binary(?PEOPLE_GIVEN), integer_to_binary(?PEOPLE_GIVEN - Single)])
     || {Kind, Name, Before, Wanted, Single} <- walk_loads(), Of <- lists:usort(Before), {record, _, _, Fields} <- [own_shape(Of)],
        {Field, {list, Shape}} <- Fields,
        lists:any(fun(Value) -> walk_long(Of, Field, Shape, Wanted, Value, ?PEOPLE_GIVEN - Single) end,
                  lists:sublist([Value || {{Own, _}, {#{Field := [_ | _]} = Value, _}} <- Records, Own =:= Of], 3))].

walk_long(Of, Field, Shape, Wanted, Value, Most) ->
    [First | _] = map_get(Field, Value),
    Keys = [<<"long", (integer_to_binary(At))/binary>> || At <- lists:seq(1, Most + 1)],
    Long = [walk_other(Shape, First, Wanted, Key) || Key <- Keys],
    length(lists:usort(Long)) > Most andalso
        lists:any(fun(Prior) -> walk_accepts(Of, Value#{Field := Long}, Prior) end, [none, Value]).

%% The same value with another record of this kind in it.
walk_other({key, Kind}, _, Kind, Key) -> Key;
walk_other({nullable, Shape}, Value, Kind, Key) when Value =/= null -> walk_other(Shape, Value, Kind, Key);
walk_other({record, _, _, Fields}, Value, Kind, Key) -> #{Name => walk_other(Shape, map_get(Name, Value), Kind, Key) || {Name, Shape} <- Fields};
walk_other(_, Value, _, _) -> Value.
-else.
walk_many(_) -> [].
%% A service whose people stand in a file has one kind, and each walker has their role on every
%% record of it.
walk_kinds() -> [walk_only()].
walk_started(_) -> false.
walk_vote(_, Key, Next, Prior) -> aiv_vote(Key, Next, Prior).
walk_whole(_, Next) -> gate_integrity(#{<<"value">> => Next}).
walk_lists(_) -> web_collection().
walk_most(_) -> case web_owned() of 0 -> infinity; Most -> Most end.
walk_unheld(_, _) -> [].
%% These people have every record that the walk found, also more than they may.
walk_full(Records, _, _) -> case map_size(Records) =< walk_most(none) of true -> false; false -> unknown end.
walk_text_key(_) -> none.
walk_going(_) -> [].
walk_clear(_, _) -> true.
walk_within(_) -> none.

walk_service({get, Kind, [Key]}, _, {Records, Person}) ->
    walk_read({Kind, Key}, get),
    walk_seen(Records, Person, Kind, Key);
walk_service({list, Kind, none, After, Limit}, _, {Records, Person}) ->
    {Own, Next} = walk_divided([{Key, mine} || {_, Key} := {_, mine} <- Records], After, Limit, false),
    [walk_read({Kind, Key}, list) || {Key, _} <- Own],
    {#{<<"items">> => [element(1, walk_seen(Records, Person, Kind, Key)) || {Key, _} <- Own], <<"next">> => Next}, read};
%% Who wrote a draft and who has agreed is in the history of a record, and the walk has none. So
%% there somebody else wrote it, and enough people have agreed.
walk_service({may, {publish, _, _}}, _, _) -> {#{}, read};
walk_service({may, _} = Intent, _, {Records, Person}) ->
    (record_action(Intent))(walk_directory(Records, Person), <<"walk">>, <<"walk">>, none).

walk_seen(Records, Person, Kind, Key) ->
    {Value, Whose} = maps:get({Kind, Key}, Records, {none, theirs}),
    Role = case Whose of theirs -> denied; mine when Person =:= nobody -> denied; mine -> Person end,
    gate_seen(Key, Role, fun() -> case Value of none -> {0, #{}, [0, 0, 0, 0]}; _ -> {1, Value, [1, 1, 1, 1]} end end).

%% The file of an operator that gives this person this role, or lets them own records.
walk_directory(Records, Person) ->
    Is = fun(Role) -> [<<"walk">> || Role =:= Person] end,
    Grant = #{<<"owner">> => case Person of owner -> <<"walk">>; _ -> <<"theirs">> end, <<"members">> => Is(member),
              <<"editors">> => Is(editor), <<"revision">> => 0, <<"approvals">> => []},
    {walk, #{<<"walk">> => <<"walk">>}, case web_owned() of
        0 -> #{Key => Grant || {_, Key} := {_, mine} <- Records};
        _ -> {owners, sets:from_list([<<"walk">>])}
    end}.

%% The host's own change over this one record. A ledger without a key gets as far as storing it
%% and no further, so whoever reaches that would have changed the record. The rule comes first,
%% because it needs no process.
walk_stores(_, Role, Kind, Key, Previous, Next) ->
    walk_accepts(Kind, Next, Previous) andalso walk_gate(Role, Key, Previous, Next) =:= stored.

walk_changes(Records, Role, Kind, Key, Previous, Next) -> walk_stores(Records, Role, Kind, Key, Previous, Next).

%% Whether the rights let this person change this record at all, whatever the rule says.
walk_right(Records, Role, Kind, Key) ->
    {Value, _} = maps:get({Kind, Key}, Records),
    walk_gate(Role, Key, Value, #{}) =/= denied.

walk_gate(Role, Key, Previous, Fields) ->
    Live = #ledger{rows = #{Key => {1, Previous}}},
    Walk = #{<<"id">> => <<"walk">>, <<"actor">> => <<"walk">>},
    try gate_change(Role, maps:remove(<<"value">>, walk_command(Key, #{})), Fields, Walk, Live) of _ -> refused
    catch
        error:_:Stack -> case lists:keymember(persist, 2, Stack) of true -> stored; false -> refused end;
        throw:aiv_denied -> denied;
        _:_ -> refused
    end.

walk_operation(_, _, _, _, _, _, _) -> refused.
walk_built(_, _, _, _) -> refused.
-endif.

%% The page that showed this record to this person first, and rather one about it than a list. If
%% the page of a record fails, no page can offer its acts, and that is another fault.
walk_shown(page, Person, Record, How, Address) ->
    Name = {walk_shown, get(walk_world), Person, Record},
    case get(Name) of
        {Known, _} when Known =:= get; Known =:= How -> ok;
        _ -> put(Name, {How, Address}), ok
    end;
walk_shown(failed, Person, Record, get, _) -> put({walk_failed, get(walk_world), Person, Record}, true), ok;
walk_shown(_, _, _, _, _) -> ok.

%% The comparison of two stores (twice.hrl) goes to a few pages of each shape. The same parts and the
%% same acts in the same order come from the same code. A form stays there while its button is out of
%% use, so that counts too.
walk_shaped({page, _, Name, <<_, _/binary>> = Text}, Person, Page) ->
    Found = case re:run(Text, <<"aiv-part:[^\" ]+|name=\"Act\" value=\"[^ \"]+| disabled=\"\"">>, [global, {capture, first, binary}]) of {match, All} -> lists:append(All); nomatch -> [] end,
    {Parts, Acts} = lists:partition(fun(<<"aiv-part:", _/binary>>) -> true; (_) -> false end, Found),
    Shape = {walk_shape, Person, erlang:phash2({Name, lists:usort(Parts), Acts})},
    length(walk_list(Shape)) < ?TWICE_PAGES andalso put(Shape, [Page | walk_list(Shape)]);
walk_shaped(_, _, _) -> ok.

%% What a page has left in the process that made it, for the questions that come later.
walk_keep({{walk_shown, _, Person, Record}, {How, Address}}) -> walk_shown(page, Person, Record, How, Address);
walk_keep({{walk_failed, _, _, _} = Name, true}) -> put(Name, true);
walk_keep({{walk_shape, _, _} = Name, [Page]}) -> length(walk_list(Name)) < ?TWICE_PAGES andalso put(Name, [Page | walk_list(Name)]);
walk_keep({{walk_offered, _, _, _} = Name, Offers}) -> put(Name, (Offers -- walk_list(Name)) ++ walk_list(Name)).

%% Whether a page shows a form to this person is up to the host too, in page_offer/3. The walk
%% keeps what a page offered to whom. Nobody sends these forms, so they get no hidden values.
walk_offer(Records, Person) ->
    Who = case Person of nobody -> nobody; _ -> <<"walk">> end,
    Host = page_offer(Who, {walk, {Records, Person}}, none),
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

%% The record that an act changes, or the one in which it adds or changes another.
walk_about({create, _, _, _}, _) -> none;
walk_about({child, _, At}, Act) -> {key, Key} = element(At, Act), {hd(walk_kinds()), Key};
walk_about(Doing, Act) -> {key, Key} = element(element(tuple_size(Doing), Doing), Act), {element(2, Doing), Key}.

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
%% about a hyphen. An operation that has stopped beside others runs again here alone, as a page does.
walk_unoffered(Records, Person) ->
    Own = lists:sort([{Name, Value} || Name := {Value, mine} <- Records]),
    Seen = [Pair || {Name, _} = Pair <- Own, get({walk_shown, get(walk_world), Person, Name}) =/= undefined,
                    get({walk_failed, get(walk_world), Person, Name}) =:= undefined],
    Known = [Pair || {Name, _} = Pair <- get(), Name =:= walk_world orelse element(1, Name) =:= walk_known orelse element(3, Name) =:= Person],
    Open = fun(Tag, Among) -> put(walk_halted, []), {Tag, walk_open(own_act(Tag), Tag, Among, Person, Records, Own), get(walk_halted)} end,
    [case Halted =/= [] andalso Open(Tag, [Pair || {Name, _} = Pair <- Seen, lists:member(Name, Halted)]) of
        false -> walk_unoffer(Tag, Person, Found);
        {_, More, _} -> walk_unoffer(Tag, Person, lists:sort(Found ++ More))
    end || {Tag, Found, Halted} <- walk_parallel(fun(Tag) -> Open(Tag, Seen) end, walk_tags(), Known)].

walk_unoffer(_, _, []) -> <<>>;
walk_unoffer(Tag, _, [One]) when is_binary(One) -> [element(1, own_act(Tag)), $\t, One, <<"\t\t\t\n">>];
walk_unoffer(Tag, Person, [{{Kind, _} = Record, Value, Next} | _] = All) ->
    {_, Page} = get({walk_shown, get(walk_world), Person, Record}),
    [lists:join($\t, [element(1, own_act(Tag)), integer_to_binary(length(All)), Page, walk_said(Kind, Value), walk_changed(Kind, Value, Next)]), $\n].

walk_open({_, {change, Kind, _}, Fields}, _, All, Person, Records, Own) ->
    Names = [Name || {Name, _, _} <- Fields],
    Others = lists:usort([maps:with(Names, Value) || {{Of, _}, Value} <- Own, Of =:= Kind]),
    Mine = [Pair || {{Of, Key}, _} = Pair <- All, Of =:= Kind, walk_right(Records, Person, Kind, Key)],
    Tries = fun({_, Value}) -> walk_tries(Kind, Value, Names, Others) end,
    Takes = fun({{_, Key}, Value}, Nexts) -> lists:search(fun(Next) -> walk_changes(Records, Person, Kind, Key, Value, Next) end, Nexts) end,
    %% One record after the other, because what all of them could become fills the memory.
    Asked = [begin
        Offers = walk_offers(Person, Pair),
        Open = [Next || Next <- Tries(Pair), not walk_covered(Offers, Value, Next)],
        {Pair, Open =/= [], Takes(Pair, Open)}
    end || {_, Value} = Pair <- Mine],
    case [{Name, Value, Next} || {{Name, Value}, _, {value, Next}} <- Asked] of
        [] ->
            Left = lists:keymember(true, 2, Asked),
            case Left andalso not lists:any(fun(Pair) -> Takes(Pair, Tries(Pair)) =/= false end, Mine) of true -> [<<"?">>]; false -> [] end;
        Found -> Found
    end;
%% An operation of the program with plain values in the place of what a person gives.
walk_open({Name, {operation, Kind, Run, _}, Fields}, _, Seen, Person, Records, _) ->
    Input = walk_input(Fields),
    Open = [Pair || {{Of, Key}, _} = Pair <- Seen, Of =:= Kind, walk_right(Records, Person, Kind, Key),
                    not lists:keymember(Name, 1, walk_offers(Person, Pair))],
    [{Record, Value, Next} || {{_, Key} = Record, Value} <- Open, {ok, Next} <- [walk_operation(Records, Person, Kind, Run, Key, Value, Input)],
                              Next =/= Value, walk_stores(Records, Person, Kind, Key, Value, Next)];
%% A publication has only the key. The host says whether this person may publish the record as it
%% is, and the rule says whether it takes the result.
walk_open({Name, {publish, Kind, _}, _}, Tag, Seen, Person, Records, _) ->
    Field = walk_draft(),
    [{Record, Value, Next} || {{_, Key} = Record, Value} = Pair <- Seen, not lists:keymember(Name, 1, walk_offers(Person, Pair)),
                           Next <- [Value#{Field := <<"Published">>}], walk_may(Records, Person, Record, {Tag, {key, Key}}),
                           walk_accepts(Kind, Next, Value)];
%% A new record needs no other one, and the walk has some that the rule accepts. But a person who
%% has as many as they may have gets no more.
walk_open({Name, {create, Kind, Form, Above}, Fields}, Tag, _, Person, Records, Own) ->
    Outer = case Above of none -> none; {Of, _} -> {Of, hd(walk_known(Of))} end,
    Act = list_to_tuple([Tag | [case Above of {_, At} -> {key, element(2, Outer)}; _ -> '$blank' end
                               || At <- lists:seq(2, lists:max([1 | [At || {_, At, _} <- Fields] ++ [At || {_, At} <- [Above]]]))]]),
    All = [Value || {{One, _}, Value} <- Own, One =:= Kind],
    Asked = All =:= [] orelse lists:keymember(Name, 1, walk_offers(Person, {none, none})) orelse not walk_may(Records, Person, Outer, Act)
        orelse Form =:= input andalso walk_built(Records, Person, Kind, walk_input(Fields)) =:= refused,
    case walk_full(Records, Person, Kind) of
        _ when Asked -> [];
        true -> [];
        false -> [<<"0">>];
        unknown -> [<<"-">>]
    end;
%% The walk has no records inside another one, so it only knows that nobody has asked.
walk_open({Name, {child, _, _}, _}, _, Seen, Person, _, _) ->
    [<<"-">> || lists:any(fun(Pair) -> not lists:keymember(Name, 1, walk_offers(Person, Pair)) end, Seen)];
walk_open(_, _, _, _, _, _) -> [].

%% Plain values in the place of what a person gives to an operation.
walk_input([]) -> none;
walk_input(Fields) -> #{Field => hd(walk_values(Shape)) || {Field, _, Shape} <- Fields}.

%% Whether the host would show this form after a page has read this record.
walk_may(Records, Person, Record, Act) ->
    [put(Name, #{}) || Name <- [page_read, page_kept, page_beside, page_rights]],
    [put(page_asks, 32), put(walk_read, [])],
    case Record of none -> ok; {Kind, Key} -> (walk_reader(Records, Person))({<<"get">>, Kind, {key, Key}}) end,
    (walk_offer(Records, Person))({offers, Act}) =:= {ok, true}.

-ifdef(AIV_KINDS).
walk_draft() -> <<>>.
-else.
walk_draft() -> element(2, gate_policy()).
-endif.

walk_offers(Person, {Record, _}) -> walk_list({walk_offered, get(walk_world), Person, Record}).

%% The values that an act could give a record: another one for one field, those that another
%% record has together, which All has once each, and a few for two fields.
walk_tries(Kind, Value, Names, All) ->
    {record, _, _, Fields} = own_shape(Kind),
    Own = [{Name, Shape} || {Name, Shape} <- Fields, lists:member(Name, Names)],
    One = [Value#{Name := New} || {Name, Shape} <- Own, New <- walk_values(Shape), New =/= map_get(Name, Value)],
    Whole = [maps:merge(Value, Other) || Other <- All],
    One ++ (Whole -- [Value]) ++ walk_pairs(Value, [{Name, walk_few(Shape)} || {Name, Shape} <- Own]).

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
                Of = case Does of {child, _, _} -> none; _ -> element(2, Does) end,
                Tries = [Given | [maps:merge(Given, maps:with(Others, Value)) || {Kind, _} := {Value, mine} <- map_get(full, persistent_term:get(walk_worlds)), Kind =:= Of]],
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
walk_takes({create, Kind, input, _}, _, Tries, Records, Person) ->
    lists:any(fun(Given) -> case walk_built(Records, Person, Kind, Given) of {ok, Next} -> walk_accepts(Kind, Next, none); refused -> false end end, Tries);
walk_takes({create, Kind, _, _}, _, Tries, _, _) -> lists:any(fun(Next) -> walk_accepts(Kind, Next, none) end, Tries);
walk_takes({operation, Kind, Name, _} = Does, Act, Tries, Records, Person) ->
    {_, Key} = Record = walk_about(Does, Act),
    case Records of
        #{Record := {Value, mine}} ->
            lists:any(fun(Given) ->
                case walk_operation(Records, Person, Kind, Name, Key, Value, Given) of
                    {ok, Next} -> Next =/= Value andalso walk_stores(Records, Person, Kind, Key, Value, Next);
                    refused -> false
                end
            end, Tries);
        _ -> false
    end;
walk_takes({change, Kind, _} = Does, Act, Tries, Records, Person) ->
    {_, Key} = Record = walk_about(Does, Act),
    case Records of
        #{Record := {Value, mine}} ->
            lists:any(fun(Given) -> Next = maps:merge(Value, Given), Next =/= Value andalso walk_changes(Records, Person, Kind, Key, Value, Next) end, Tries);
        _ -> false
    end;
walk_takes(_, _, _, _, _) -> false.

%% The fields of a record that say in what state it is. Its texts are made up.
walk_said(Kind, Value) ->
    {record, _, _, Fields} = own_shape(Kind),
    lists:join(<<", ">>, [[Name, $\s, Text] || {Name, Shape} <- Fields, Text <- [walk_text(Shape, map_get(Name, Value))], Text =/= none]).

%% The same for the Kit, which takes one record of each state first: every field with a few values, and
%% whether one that can be empty is.
walk_state(Kind, Value) ->
    {record, _, _, Fields} = own_shape(Kind),
    lists:join($,, [[Name, $=, Text] || {Name, Shape} <- Fields, Text <- [walk_alternative(Shape, map_get(Name, Value))], Text =/= none]).
walk_alternative({nullable, _}, null) -> <<"-">>;
walk_alternative({nullable, Shape}, Value) -> case walk_alternative(Shape, Value) of none -> <<"+">>; Text -> Text end;
walk_alternative(int, _) -> none;
walk_alternative(Shape, Value) -> walk_text(Shape, Value).

%% The fields that change, with the new value of each that has no made up text.
walk_changed(Kind, Value, Next) ->
    {record, _, _, Fields} = own_shape(Kind),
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
    Kinds = walk_kinds(),
    Found = walk_search([{Kind, [Of || Of <- lists:takewhile(fun(One) -> One =/= Kind end, Kinds), walk_names(own_shape(Kind), Of)]} || Kind <- Kinds], #{}),
    {Records, Missing, Stuck} = lists:unzip3([map_get(Kind, Found) || Kind <- Kinds]),
    {lists:append(Records), lists:append(Missing), lists:append(Stuck)}.

%% A record that another one names comes first, so that there is a key to name. Kinds that wait for
%% no other one are searched side by side.
walk_search([], Found) -> Found;
walk_search(Open, Found) ->
    {Now, Later} = lists:partition(fun({_, Names}) -> lists:all(fun(Of) -> is_map_key(Of, Found) end, Names) end, Open),
    Own = walk_parallel(fun({Kind, Known}) ->
        [put(Name, Keys) || {Name, Keys} <- [{walk_kind, Kind} | Known]],
        Records = walk_kind_records(Kind),
        {Kind, Records, proplists:get_value({walk_known, Kind}, erase())}
    end, [{Kind, [{Name, get(Name)} || Of <- Names, Name <- [{walk_known, Of}]]} || {Kind, Names} <- Now], []),
    [put({walk_known, Kind}, Keys) || {Kind, _, Keys} <- Own],
    walk_search(Later, maps:merge(Found, #{Kind => Records || {Kind, Records, _} <- Own})).

walk_names({key, Kind}, Of) -> Kind =:= Of;
walk_names(Shape, Of) when is_tuple(Shape) -> walk_names(tuple_to_list(Shape), Of);
walk_names(Shapes, Of) -> is_list(Shapes) andalso lists:any(fun(Shape) -> walk_names(Shape, Of) end, Shapes).

walk_kind_records(Kind) ->
    {record, _, _, Fields} = own_shape(Kind),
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
    Records = walk_named(Kind, Found ++ walk_erased(Kind, Found)),
    put({walk_known, Kind}, walk_first(Kind, [{Key, Value} || {{_, Key}, {Value, mine}} <- Records])),
    Several = length(walk_kinds()) > 1,
    Of = case Several of true -> [Kind, $.]; false -> <<>> end,
    None = [[<<"found no record of the kind ">>, Kind, <<" that its rule accepts">>] || Several, Records =:= []],
    Page = [case Several of true -> [<<"a second page of the list of ">>, Kind]; false -> <<"a second page of the list">> end
            || Found =/= [], walk_paged(Kind), length(Records) =< web_collection_default() + 1],
    Missing = [[<<"found no record with ">>, walk_of(Of, Text)] || Found =/= [], {Name, Shape} <- Fields, Text <- walk_missing(Shape, Name, Seen)],
    {Stuck, Unasked} = case persistent_term:get(walk_asks_stuck) andalso walk_going(Kind) of
        [_ | _] -> Own = walk_stuck(Kind, Found), {Own, [[<<"whether somebody can still change a ">>, Kind, <<" after an erasure, because its rule did not come to its end">>]
                                                        || Own =:= [], persistent_term:get({twice_never, Kind, <<"main">>}, false) =/= false]};
        _ -> {[], []}
    end,
    {Records, None ++ Missing ++ Page ++ walk_unheld(Kind, length(Records) - 1) ++ Cut ++ Unasked, Stuck}.

%% When somebody is erased, what was about them goes, and nobody asks the rule. So for each of these
%% people there is a record as it is after that, also if the rule accepts none like it.
walk_erased(Kind, Found) ->
    [{walk_call(Kind, <<"left", (integer_to_binary(At))/binary>>, maps:merge(Full, maps:from_keys(Fields, null))), none}
     || {At, Fields} <- lists:enumerate(walk_going(Kind)),
        Full <- lists:sublist([Record || {Record, _} <- Found, lists:any(fun(Field) -> map_get(Field, Record) =/= null end, Fields)], 1)].

%% The fields without which nobody can change a record any more: the rule took a change of it before they
%% went, and takes none after that. One record says it for all.
walk_stuck(Kind, Found) ->
    {record, _, _, Shapes} = own_shape(Kind),
    lists:append([begin
        Others = [{Name, walk_values(Shape)} || {Name, Shape} <- Shapes, not lists:member(Name, Fields)],
        Changes = fun(Record) -> lists:any(fun({Name, All}) ->
            lists:any(fun(Value) -> Value =/= map_get(Name, Record) andalso walk_accepts(Kind, Record#{Name := Value}, Record) end, All)
        end, Others) end,
        Stuck = [Full || {Full, _} <- Found, Left <- [maps:merge(Full, maps:from_keys(Fields, null))], Left =/= Full, Changes(Full), not Changes(Left)],
        [[Kind, $\t, lists:join(<<" and ">>, Fields), $\t, walk_said(Kind, Full)] || Full <- lists:sublist(Stuck, 1)]
    end || Fields <- walk_going(Kind)]).

%% Whether somebody can have a second page of a list.
walk_paged(Kind) -> walk_lists(Kind) andalso walk_most(Kind) > web_collection_default().

%% The name of a field behind the one of its kind, also after some words.
walk_of(<<>>, Text) -> Text;
walk_of(Of, [<<"a value in ">> | Rest]) -> [<<"a value in ">>, Of | Rest];
walk_of(Of, [<<"anything in ">> | Rest]) -> [<<"anything in ">>, Of | Rest];
walk_of(Of, Text) -> [Of | Text].

%% A record that lies in another one is mostly in the first of these. So that is one that an
%% operator starts or that everybody may see, and the next one is not for everybody.
walk_first(Kind, Records) ->
    {Clear, Others} = lists:partition(fun({_, Value}) -> walk_started(Kind) orelse walk_clear(Kind, Value) end, Records),
    lists:uniq([Key || {Key, _} <- lists:sublist(Clear, 1) ++ lists:sublist(Others, 1) ++ Records]).

%% The keys of the records of a kind. One that comes later, or the kind itself, has the first.
walk_known(Kind) ->
    case get({walk_known, Kind}) of
        [_ | _] = Keys -> Keys;
        _ -> [walk_key(Kind, 1)]
    end.

%% Whether the rule stores this value, as a new record or in place of another one.
walk_accepts(Next, Prior) -> walk_accepts(get(walk_kind), Next, Prior).
walk_accepts(Kind, Next, Prior) ->
    Shape = own_shape(Kind),
    try
        ok = walk_whole(Kind, Next),
        Before = case Prior of none -> {error, nil}; _ -> {ok, decode_record(Shape, Prior)} end,
        walk_limited(Kind, <<"main">>, fun() -> commit =:= walk_vote(Kind, <<"r01">>, decode_record(Shape, Next), Before) end, 3)
    catch _:_ -> false end.

%% The rule has the limits of the service here too (people_alone in people.hrl), so it cannot hold the
%% walk. A busy computer can stop one that takes no time, and then it runs again. After the third time
%% nobody asks it any more, and every record that it would have to accept is refused.
walk_limited(_, _, _, 0) -> false;
walk_limited(Kind, Name, Run, Left) ->
    persistent_term:get({twice_never, Kind, Name}, false) =:= false andalso begin
        {Pid, Ref} = spawn_opt(fun() -> exit({done, try Run() catch _:_ -> false end}) end,
                               [monitor, {max_heap_size, #{size => ?WALK_HEAP, kill => true, error_logger => false}}]),
        receive
            {'DOWN', Ref, process, Pid, {done, Result}} -> Result;
            {'DOWN', Ref, process, Pid, _} -> walk_never(Kind, Name, memory), false
        after ?WALK_TIME ->
            exit(Pid, kill),
            receive {'DOWN', Ref, process, Pid, _} -> ok end,
            Left =:= 1 andalso walk_never(Kind, Name, time),
            walk_limited(Kind, Name, Run, Left - 1)
        end
    end.

%% Nobody knows what the program does where this function did not come to its end. So the comparison
%% of the stores is not whole either.
walk_never(Kind, Name, Why) ->
    persistent_term:put({twice_never, Kind, Name}, Why),
    persistent_term:put(walk_stopped, true).

%% The functions of the source that did not come to their end, each with the reason.
walk_endless() ->
    lists:join($\n, lists:usort([iolist_to_binary([twice_function(Kind, Name), $\t, atom_to_binary(Why)])
                                 || {{twice_never, Kind, Name}, Why} <- persistent_term:get(), Why =/= true])).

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
walk_together(A, B) -> (A =:= pick orelse A =:= some) andalso (B =:= pick orelse B =:= some).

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
    [<<"Word">>, <<>>, <<"a <b> & \"c\"">>, binary:copy(<<"longword">>, 20) | walk_address() ++ walk_words()];
walk_values(int) ->
    [1 | lists:usort([1000000, -1, 0, 2 | [N + D || N <- walk_numbers(), D <- [-1, 0, 1]]]) -- [1]];
walk_values({key, Kind}) -> lists:sublist(walk_known(Kind), 2);
walk_values(bool) -> [false, true];
walk_values({enum, _, All}) -> [Name || {Name, _} <- All];
walk_values({nullable, Shape}) -> [null | walk_values(Shape)];
walk_values({list, Shape}) ->
    [First | Rest] = All = walk_values(Shape),
    [[], [First], lists:sublist(All ++ [First, First], 3) | [[One] || One <- Rest]];
walk_values({record, _, _, Fields}) ->
    Plain = maps:from_list([{Name, hd(walk_values(Shape))} || {Name, Shape} <- Fields]),
    [Plain | [Plain#{Name := Value} || {Name, Shape} <- Fields, Value <- tl(walk_values(Shape))]].

%% A name for people often stands in an address, and the rule then lets only such texts be one.
walk_address() -> [<<"word">> || walk_once(walk_address, fun() -> lists:any(fun(Kind) -> walk_text_key(Kind) =/= none end, walk_kinds()) end)].

%% What stays the same during the whole walk, and what the walk asks for with each record.
walk_once(Name, Do) ->
    case persistent_term:get(Name, none) of none -> Value = Do(), persistent_term:put(Name, Value), Value; Value -> Value end.

%% For several fields at once.
walk_few(int) -> [1, 0, 1000000];
walk_few(string) -> [<<"Word">>, <<>> | walk_address()];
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

%% Enough of them for a second page of a list, and the first one is somebody else's. A record
%% that comes again gets another number, and stays out if the rule takes no other text.
walk_named(_, []) -> [];
walk_named(Kind, Found) ->
    Most = case walk_paged(Kind) of true -> web_collection_default() + 2; false -> 0 end,
    More = lists:append(lists:duplicate(Most div length(Found) + 1, Found)),
    All = Found ++ lists:sublist(More, max(0, Most - length(Found))),
    Own = lists:uniq(fun(Record) -> walk_called(Kind, Record) end, lists:uniq([walk_own(Record, Prior, At) || {At, {Record, Prior}} <- lists:enumerate(All)])),
    [{First, Before} | _] = Found,
    Theirs = walk_elsewhere(Kind, walk_own(First, Before, 0)),
    [{{Kind, <<"theirs">>}, {Theirs, theirs}} | [{{Kind, walk_key(Kind, At)}, {Record, mine}} || {At, Record} <- lists:enumerate(Own)]].

%% A record that nobody owns belongs to whoever has the one above, so somebody else's lies there.
walk_elsewhere(Kind, Record) ->
    case {walk_within(Kind), walk_most(Kind)} of {{Field, _}, infinity} -> Record#{Field := <<"theirs">>}; _ -> Record end.

%% The name of a record for people. No two in the same one have the same.
walk_called(Kind, Record) -> case walk_text_key(Kind) of none -> Record; Field -> map_get(Field, Record) end.
walk_call(Kind, Name, Record) -> case walk_text_key(Kind) of none -> Record; Field -> Record#{Field := Name} end.

%% `aivk dev` starts a record with this key too, and a source names it.
walk_key(Kind, 1) -> case walk_started(Kind) of true -> <<"main">>; false -> <<"r001">> end;
walk_key(_, At) -> iolist_to_binary([$r, [$0 + At div N rem 10 || N <- [100, 10, 1]]]).

%% A word that a text of some record has, for a search.
walk_word(Records) ->
    Texts = [Text || {{Kind, _}, {Value, mine}} <- Records, {record, _, _, Fields} <- [own_shape(Kind)],
                     {Name, string} <- Fields, Name =/= walk_text_key(Kind), Text <- [map_get(Name, Value)], Text =/= <<>>],
    case Texts of [] -> <<>>; [First | _] -> hd(binary:split(First, <<" ">>)) end.

%% Two records rarely have the same texts, so each one gets its number into them, also if they are
%% of two kinds. The rule has to accept the result too, and it can ask for a text of its own,
%% which then stays.
walk_own(Record, Prior, Number) ->
    Kind = get(walk_kind),
    At = Number + 1000 * length(lists:takewhile(fun(Other) -> Other =/= Kind end, walk_kinds())),
    Shape = own_shape(Kind),
    Own = fun(Value, Keep) -> walk_call(Kind, walk_key(Kind, Number), walk_numbered(Shape, Value, At, Keep)) end,
    Numbered = fun(Keep) -> {Own(Record, Keep), case Prior of none -> none; _ -> Own(Prior, Keep) end} end,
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
