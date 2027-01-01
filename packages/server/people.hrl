%% A service that keeps its people, their grants and its kinds of record as rows of its
%% namespace. The Kit defines AIV_KINDS for it and generates kinds/0, kind/1, kind_vote/4,
%% kind_ask/2, kind_run/6, kind_query/2, kind_answer/4 and gate_digest/0 (tools/cli/src/kinds.rs).
%% Another service reads its people from a file of the operator (access.hrl).
%%
%% A record is known by the TAG of its kind and its key. The tag has the name of the kind and a
%% digest of its type, so a kind with another type has other names for its records.
%% A person has the highest of their role on the record and those on the records above it, where
%% an owner counts as an editor.
%%
%% A person is a random number. Every table has that number, and only their row in `keys` has their
%% name (seal.hrl). So another name changes one row, and a name that is free again leads to nothing
%% of whoever had it. PostgreSQL finds the row of a name by a keyed digest. No seal covers that
%% column, so whoever looks for a name compares the one inside.
-ifdef(AIV_KINDS).
-define(ACTION(Payload), people_action(Payload)).

%% The records that one operation can be given, or one statement can be asked for.
-define(PEOPLE_GIVEN, 100).
%% How often a change is computed again because something that it rests on has changed.
-define(PEOPLE_TRIES, 3).
%% The start needs the time of a whole audit. The requests get connections on which
%% PostgreSQL ends each statement.
-define(PEOPLE_LIMIT, 1500).
-define(PEOPLE_REQUEST, 5000).

%% Refuse a file, so that nobody believes that it says who may do what.
gate_start({postgres, _, {<<"aiv_tx_", Ns/binary>>, _}} = Db) ->
    false = os:getenv("AIV_IDENTITY_FILE"),
    ok = people_clock_start(),
    {people, Ns, Db}.

%% Once per running service or operator command. All its connections share the latest
%% accepted time. The first read checks the distance to this host, also after a restart.
people_clock_start() ->
    Timed = lists:any(fun(Name) -> maps:get(deadline, kind(Name), none) =/= none end, kinds()),
    Clock = case Timed of true -> atomics:new(1, []); false -> none end,
    persistent_term:put({?MODULE, people_clock}, Clock).

%% One page or one attempt at a change uses one second, also for records that it
%% discovers later. Each read still checks the clock. A retry gets a fresh scope.
people_clock_scope(Do) ->
    Previous = put(people_scope_second, first),
    Read = erase(people_read_second),
    try Do()
    after
        people_restore(people_scope_second, Previous),
        people_restore(people_read_second, Read)
    end.

people_restore(Name, undefined) -> erase(Name);
people_restore(Name, Value) -> put(Name, Value).

people_second(Time) ->
    case get(people_scope_second) of
        undefined -> Time;
        first -> put(people_scope_second, Time), Time;
        Earlier -> Earlier
    end.

people_wall() -> erlang:system_time(microsecond).

%% A result can arrive after that of a later statement. Compare with what was
%% known before asking, and never let a slow reply lower what the next read sees.
people_clock_before() ->
    case persistent_term:get({?MODULE, people_clock}) of
        none -> none;
        Clock -> {Clock, atomics:get(Clock, 1), people_wall()}
    end.

people_clock_keep(_, Seen, At) when Seen >= At -> ok;
people_clock_keep(Clock, Seen, At) ->
    case atomics:compare_exchange(Clock, 1, Seen, At) of
        ok -> ok;
        Other -> people_clock_keep(Clock, Other, At)
    end.

%% PostgreSQL took the sample somewhere between these two readings on the host.
%% Check microseconds before giving the program whole Unix seconds.
people_clock_value({Clock, Seen, Start}, At) ->
    Finish = people_wall(),
    if
        not is_integer(At) -> people_clock_bad(invalid);
        Finish < Start orelse At < Start - 60000000 orelse At > Finish + 60000000 -> people_clock_bad(skew);
        At < Seen -> people_clock_bad(backward);
        true -> people_clock_keep(Clock, Seen, At), At div 1000000
    end.

people_clock_bad(Why) ->
    request_event(#{event => database_clock, why => Why}),
    error(aiv_database_clock).

gate_authorized(Digest, Action, {people, Ns, Db}) -> Action(Ns, Digest, people_timed(Db)).

%% Only the router and the pages make an intent. A line on the pipe of a program is none.
people_action(Intent) when is_tuple(Intent) ->
    fun(Ns, Digest, Live) ->
        try people_apply(Intent, Ns, Digest, Live)
        catch throw:{aiv_many, Many} ->
            {Kind, What} = case Intent of
                {operation, Of, Name, _, _, _, _} -> {Of, Name};
                _ -> {element(2, Intent), atom_to_binary(element(1, Intent))}
            end,
            throw({aiv_many, #{event => too_many_records, operation => <<Kind/binary, ".", What/binary>>, records => Many, limit => ?PEOPLE_GIVEN}})
        end
    end;
people_action(_) -> error(no_intent).

record_action(Intent) -> people_action(Intent).

%% The operator reads which operation wanted more records than the host gives to one.
gate_told(Event) -> request_event(Event).

%% What everybody may see is the same on a page and in JSON.
gate_visits({read, Kind, _}) -> people_open(Kind);
gate_visits({keys, public, Kind, _, _, _}) -> people_open(Kind);
gate_visits(_) -> false.

people_open(Kind) -> maps:get(reads, kind(Kind)) =:= public.
record_writes(Kind, Role) -> people_height(Role) >= maps:get(least, kind(Kind)).

%% Whether somebody with this role may give these fields another value: only ones that they read.
record_changes(Kind, Role, Names) -> [] =:= [Name || Name <- people_hidden(kind(Kind), Role), lists:member(Name, Names)].

%% Whether everybody whom the service knows may have a record of their own of this kind.
record_owns(Kind) -> maps:get(owned, kind(Kind)) > 0.

%% Whether somebody with this role on the record above, which they see, creates one in it.
record_grows(Kind, Role) ->
    #{owned := Most, least := Least} = kind(Kind),
    Most > 0 orelse min(people_height(Role), 2) >= Least.

%% Only open_frame reads a stored command. No client sends these fields.
gate_stored(Stored) ->
    #{<<"actor">> := Actor, <<"kind">> := Tag, <<"made">> := [Author, Created], <<"asked">> := Asked, <<"seen">> := Seen} = people_headed(maps:remove(<<"value">>, Stored)),
    [match = hex(Value) || Value <- [Actor, Author, Asked]],
    true = is_binary(Tag) andalso lists:all(fun is_integer/1, [Created | Seen]),
    {write, _} = validate_write(maps:with([<<"id">>, <<"key">>, <<"version">>, <<"value">>], Stored)),
    ok.

%% What the head of a version says, with exactly these names. One name more comes from a later program
%% and can change what the others mean, so nobody gets anything of that version here.
people_headed(#{<<"actor">> := _, <<"asked">> := _, <<"id">> := _, <<"key">> := _, <<"kind">> := _, <<"made">> := _, <<"seen">> := [_, _, _, _], <<"version">> := _} = Head)
        when map_size(Head) =:= 8 -> Head.

pg_requests({aiv_pg, First, _}, _) ->
    true = unlink(First),
    true = exit(First, kill),
    pg_driver([{statement_limit, ?PEOPLE_LIMIT} | pg_options("AIV_DATABASE_URL")]).

%% All statements of a request share its time, with the wait for a connection.
people_timed({postgres, Pool, Storage}) ->
    {postgres, {Pool, erlang:monotonic_time(millisecond) + ?PEOPLE_REQUEST}, Storage}.

people_left(Deadline) ->
    Left = Deadline - erlang:monotonic_time(millisecond),
    true = Left > ?PEOPLE_LIMIT,
    Left.

people_query({pg_lease, _, _, Deadline} = Conn, Name, Sql, Params) ->
    _ = people_left(Deadline),
    pg_cached(Conn, Name, Sql, Params);
people_query({{aiv_pg, Pool, _}, Deadline}, Name, Sql, Params) ->
    Left = people_left(Deadline),
    pg_cached({aiv_pg, Pool, Left}, Name, Sql, Params).

%% The confirmation of the key, and the row of each kind for the operator to activate. The Kit looks
%% for the people whom the operator names by the digests that it gets here.
people_check(Name, People) ->
    seal_admin(fun() ->
        {Told, Seal} = pg_given(pg_namespace(Name)),
        json:encode(Told#{kinds => [people_kind(Seal, kind(Own)) || Seal =/= none, Own <- kinds()],
                          names => [binary:encode_hex(people_index(Seal, list_to_binary(One))) || Seal =/= none, One <- People]})
    end).

people_kind(Seal, #{name := Name, tag := Tag, reads := Most, least := Least, share := Share, owned := Owned} = K) ->
    Number = people_number(Seal, Tag),
    #{name => Name, open => Most =:= public, kind => Number, parent => people_upper(Seal, K), lowest => Least, share => Share, owned => Owned,
      said => binary:encode_hex(people_says(Seal, K)),
      sealed => binary:encode_hex(people_seal(Seal, <<"kind">>, [<<Number:64>>], Tag, people_typed(K)))}.

%% What the row of a kind remembers: a line for everything that its type can say, an empty line, and
%% a line for each field with whom it is about.
people_typed(#{type := Type, answers := Answers}) -> <<Type/binary, "\n\n", Answers/binary>>.

%% What the table has about a record of this kind that follows from its value, as a digest: only
%% another one means that the records have to be read again.
people_says(_, #{key := none, says := When}) when map_size(When) =:= 0 -> <<>>;
people_says(Seal, #{key := Field, says := When}) ->
    seal_index(Seal, <<"said">>, seal_form({Field, When})).

people_upper(_, #{within := none}) -> 0;
people_upper(Seal, #{within := {_, Above}}) -> people_number(Seal, maps:get(tag, kind(Above))).

%% A kind is a number in the tables, and nobody without the key learns its name from it.
people_number(Seal, Tag) ->
    <<Number:64/signed, _/binary>> = seal_index(Seal, <<"kind">>, Tag),
    case Number of 0 -> 1; _ -> Number end.

%% What the database has of the kinds that these forms do not have as they are: those without a
%% form, and of the others what a value can no longer say. `gone` has the values that other answers
%% would take from everybody (people_emptied/4). If a version does not open, nobody can count them.
%% `ends` has the kinds whose records would lose their end (people_ends/3).
people_kinds(Name) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Schema = pg_schema(Ns),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok, Result} = pg_transaction(Pool, fun(Conn) ->
            pg_snapshot(Conn, Schema),
            pg_audit(Conn, Ns),
            {_, Seal} = pg_storage(Conn, Ns),
            _ = pg_contract(Conn, Schema, Seal, <<"repeatable read">>),
            #{rows := Rows} = pg_query(Conn, <<
                "SELECT c.kind, c.sealed, (SELECT pg_catalog.count(*) FROM ", Schema/binary,
                ".records AS r WHERE r.kind=c.kind) FROM ", Schema/binary, ".kinds AS c ORDER BY c.kind"
            >>, []),
            Own = #{people_number(Seal, Tag) => people_typed(K) || Name0 <- kinds(), #{tag := Tag} = K <- [kind(Name0)]},
            Kinds = [people_versions(Conn, Schema, people_differs(Seal, Own, Row)) || Row <- Rows],
            Gone = try people_emptied(Conn, Schema, Seal, people_others(Conn, Schema, Seal)) catch throw:{aiv_unreadable, _} -> null end,
            #{kinds => [One || One <- Kinds, One =/= same], gone => Gone, ends => people_ends(Conn, Schema, Seal)}
        end, [{timeout, infinity}]),
        json:encode(Result)
    end).

people_differs(Seal, Own, [Number, Sealed, Records]) ->
    {Tag, Text} = people_unseal(Seal, <<"kind">>, [<<Number:64>>], Sealed),
    [Name | _] = binary:split(Tag, <<" ">>),
    case Own of
        #{Number := Text} -> same;
        #{Number := Now} ->
            [[Type, Was], [Next, Is]] = [[people_lines(Part) || Part <- binary:split(Whole, <<"\n\n">>)] || Whole <- [Text, Now]],
            #{kind => Number, name => Name, records => Records, lost => Type -- Next, new => Next -- Type, about => people_answered(Was, Is)};
        _ -> #{kind => Number, name => Name, records => Records}
    end.

people_lines(Text) -> binary:split(Text, <<"\n">>, [global]).

%% The fields that are about somebody else than before, with both answers. A field that is new has no
%% values under another one.
people_answered(Was, Is) ->
    [Before, Now] = [maps:from_list([list_to_tuple(binary:split(Line, <<" ">>)) || Line <- Lines]) || Lines <- [Was, Is]],
    [[Field, map_get(Field, Before), Answer] || Field := Answer <- maps:iterator(Now, ordered), is_map_key(Field, Before), map_get(Field, Before) =/= Answer].

%% How many versions lie under the former answers.
people_versions(Conn, Schema, #{kind := Number, about := [_ | _]} = Told) ->
    #{rows := [[Versions]]} = pg_query(Conn, <<
        "SELECT pg_catalog.count(*) FROM ", Schema/binary, ".records AS r JOIN ", Schema/binary, ".ledger AS l ON l.entity_key=r.entity_key WHERE r.kind=$1"
    >>, [Number]),
    Told#{versions => Versions};
people_versions(_, _, Told) -> Told.

%% The operator writes these rows with the deployment login: a token, a record with its owner, and
%% before them the person, if nobody has the name yet. The fingerprint of a token arrives in the
%% input, never as an argument.
people_row(Name, Person) ->
    people_with(Name, fun(Seal) ->
        {Number, Told} = people_meant(Seal, Person),
        {ok, Line} = file:read_line(standard_io),
        Digest = string:trim(Line),
        match = hex(Digest),
        Token = crypto:hash(sha256, people_token(Seal, Digest)),
        Told#{token => binary:encode_hex(Token), sealed => binary:encode_hex(people_token_seal(Seal, Token, Number, Digest))}
    end).

%% A record that the operator starts, for the person who owns it, or in development for others.
people_start(Name, Person, Kind, Key, Number) ->
    people_with(Name, fun(Seal) ->
        {Who, Told} = people_meant(Seal, Person),
        [Own, Text] = [list_to_binary(One) || One <- [Kind, Key]],
        match = web_key(Text),
        #{within := none, tag := Tag} = K = kind(Own),
        {Entity, Whole, Role, Hex} = {people_entity(Seal, K, Text), people_name(K, Text), list_to_integer(Number), fun binary:encode_hex/1},
        [History, At] = people_change(Seal, Whole, Entity, Who, Who, Role),
        {_, Stands} = people_standing(Seal, K, Whole),
        maps:merge(Told#{
            entity => Hex(Entity), kind => people_number(Seal, Tag),
            record => Hex(people_line_seal(Seal, Entity, people_number(Seal, Tag), <<>>, [], false, Whole, [])),
            grant => Hex(people_role_seal(Seal, [Entity, Who, Role, people_number(Seal, Tag), <<>>], Whole)), role => Role,
            history => Hex(History), at => At, stands => [Hex(One) || One <- Stands]
        }, case Role of 3 -> people_passed(pg_namespace(Name), Seal, K, Text, Who, maps:get(held, Told)); _ -> #{} end)
    end).

%% A record that gets another owner keeps its values. What was about the former one gets the key of
%% the new one in one version more, and the versions before it stay with the former one. The Kit
%% stores it if `seen` is still the last version.
people_passed(Ns, Seal, #{tag := Tag, about := About} = K, Key, Who, Keys) ->
    {Schema, Entity, Me} = {pg_schema(Ns), people_entity(Seal, K, Key), {seal_person(Who), seal_opens(Keys)}},
    {ok, Passed} = pg_transaction(pg_connect("AIV_ADMIN_DATABASE_URL"), fun(Conn) ->
        pg_snapshot(Conn, Schema),
        pg_audit(Conn, Ns),
        Ask = people_asks(Conn),
        case Ask(<<"aiv_people_last">>, <<
            "SELECT " ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE entity_key=$1 ORDER BY revision DESC LIMIT 1"
        >>, [Entity]) of
            #{rows := []} -> #{seen => 0};
            #{rows := [[_, _, Seen | _] = Row]} ->
                #{holders := Now, stored := Stored} = Found = people_frames(Ask, Schema, Seal, [Row]),
                #{holders := All} = Keyed = seal_carries(Found),
                {_, _, _, Parts} = people_head(Seal, K, Key, Row),
                Whose = #{Field => Holder || {[Holder], Names, _} <- Parts, Field <- Names},
                [throw({aiv_refused, {lost, people_where(<<"keys">>, [Holder])}}) || _ := Holder <- Whose, not is_map_key(Holder, All)],
                %% A record that went with somebody is not there, whoever has a role on it. If they are only
                %% closed it can come back.
                people_went(K, Parts, Now) andalso throw({aiv_refused, case people_went(K, Parts, All) of true -> gone; false -> leaving end}),
                {#{<<"value">> := Value} = Command, _} = pg_auth_frame(Keyed, Row),
                %% What is about somebody who is closed stays theirs.
                Theirs = lists:sort([Field || Field := owner <- About, #{Field := Holder} <- [Whose], Holder =/= element(1, Me),
                                              case Now of #{Holder := {ends, _}} -> false; _ -> true end]),
                Passing = [Field || Field <- Theirs, map_get(Field, Value) =/= null],
                case Theirs of
                    [First | _] when Passing =/= [] ->
                        Former = map_get(First, Whose),
                        Values = people_parts(fun(Field) ->
                            case {lists:member(Field, Theirs), Whose} of
                                {true, _} -> Me;
                                {false, #{Field := Holder}} -> {Holder, map_get(Holder, All)};
                                _ -> nobody
                            end
                        end, Value),
                        Bound = Command#{
                            <<"id">> := gate_named(Seal, [<<"own">>, people_name(K, Key), <<Seen:64>>, crypto:strong_rand_bytes(16)]),
                            <<"version">> := Seen, <<"actor">> := people_ref(Seal, Ns, K, Key, seal_who(Keys)), <<"kind">> := Tag, <<"asked">> := {own, Key}
                        },
                        [Request, Entity, _, Frame] = seal_frame(Keyed#{holders := All#{element(1, Me) => element(2, Me)}}, 0, Bound, seal_texts(Bound, lists:sort(maps:to_list(Values)))),
                        #{rows := [[Sealed]]} = Ask(<<"aiv_people_former">>, <<"SELECT sealed FROM ", Schema/binary, ".keys WHERE holder=$1">>, [Former]),
                        #{seen => Seen, request => binary:encode_hex(Request), frame => binary:encode_hex(Frame),
                          keys => [[binary:encode_hex(One) || One <- [Holder, map_get(Holder, Stored)]] || [Holder] <- maps:keys(Values), is_map_key(Holder, Stored)],
                          passed => Passing, former => case people_who(Seal, binary:part(Former, 1, 16), Sealed) of #{name := Name} -> Name; _ -> null end};
                    _ -> #{seen => Seen}
                end
        end
    end, [{timeout, infinity}]),
    Passed.

%% The row of somebody who gets another name. Nothing else of them changes.
people_renamed(Name, Old, Next) ->
    people_with(Name, fun(Seal) ->
        New = list_to_binary(Next),
        match = identifier(New),
        {Person, #{held := Keys}} = people_meant(Seal, Old),
        people_row_told(Person, people_held(Seal, seal_person(Person), seal_called(Keys, New)))
    end).

%% With the keys of the namespace in the first line of the input.
people_with(Name, Fun) ->
    seal_admin(fun() ->
        {#{proof := <<_/binary>>}, Seal} = pg_given(pg_namespace(Name)),
        json:encode(try maps:remove(held, Fun(Seal)) catch
            throw:{aiv_refused, {Why, Row}} -> #{refused => Why, row => Row};
            throw:{aiv_refused, Why} -> #{refused => Why}
        end)
    end).

%% Whom the operator means. The next line of the input has the row that the Kit has found by the
%% digest of the name, or nothing if nobody has it. Then this makes somebody who has.
people_meant(Seal, Text) ->
    Name = list_to_binary(Text),
    match = identifier(Name),
    {ok, Line} = file:read_line(standard_io),
    case [binary:decode_hex(Hex) || Hex <- string:lexemes(string:trim(Line), " ")] of
        [] -> {Person, Row, Keys} = people_new(Seal, Name), {Person, (people_row_told(Person, Row))#{held => Keys}};
        [<<2, Person:16/binary>>, Row] ->
            case people_who(Seal, Person, Row) of
                #{name := Name, held := Keys} -> {Person, #{person => binary:encode_hex(Person), held => Keys}};
                _ -> throw({aiv_refused, closed})
            end
    end.

people_row_told(Person, Row) ->
    [Sealed, Index] = [binary:encode_hex(One) || One <- Row],
    #{person => binary:encode_hex(Person), new => #{sealed => Sealed, name => Index}}.

people_index(Seal, Name) -> seal_index(Seal, <<"person">>, Name).
people_token(Seal, Digest) -> seal_index(Seal, <<"token">>, Digest).

%% Somebody who is not there yet, the row of `keys` that puts them there, and what it holds.
people_new(Seal, Name) ->
    {Person, Keys} = {crypto:strong_rand_bytes(16), seal_somebody(Seal, Name)},
    {Person, people_held(Seal, seal_person(Person), Keys), Keys}.

%% `sealed` and `name` of a row. The digest has the sort of the holder in it, so nobody can be found
%% as a record and no record as somebody. Whoever is closed or erased has a digest that no name makes,
%% and their name is free.
people_held(#{people := Own} = Seal, Holder, Keys) -> [seal_keep(Own, Holder, Keys), people_found(Seal, Holder, Keys)].

people_found(Seal, <<Sort, _/binary>>, Keys) ->
    case {Sort, seal_hides(Keys)} of
        {3, _} -> people_stands(Seal, seal_says(Keys));
        {2, none} -> people_index(Seal, seal_says(Keys));
        {2, Random} -> seal_index(Seal, <<"nobody">>, Random)
    end.

%% A record that stands for a person, by the SHA-256 of its whole name.
people_stands(Seal, Whole) -> seal_index(Seal, <<"record">>, Whole).

%% Who has this number. Without a row nobody has, and neither if somebody has changed it. Whoever is
%% closed or erased is `erased` here.
people_who(#{people := Own}, Person, Row) ->
    case seal_kept(Own, seal_person(Person), Row) of
        closed -> closed;
        Keys ->
            case {seal_state(Keys), seal_who(Keys)} of
                {open, closed} -> closed;
                {open, Who} -> Who#{person => Person, held => Keys, opens => seal_opens(Keys)};
                _ -> erased
            end
    end.

%% The same for a request. The operator learns which row it is, and nobody else that there is one.
%% Whoever is closed or erased is nobody.
people_somebody(Seal, Person, Row) ->
    case people_who(Seal, Person, Row) of
        #{} = Who -> maps:remove(held, Who);
        erased -> throw(aiv_denied);
        closed -> people_damaged(<<"keys">>, [seal_person(Person)])
    end.

%% The row does not say what it should. That is damage and no refusal: it gives nothing to anybody.
people_damaged(Table, Row) -> people_lost(people_where(Table, Row)).
people_lost(Where) ->
    request_event(#{event => changed_row, row => Where}),
    error(changed_row).

%% The number of whoever has this name, and the row of `keys` that this rests on. If nobody has the
%% name, the row and its digest are what the database needs to put them there.
people_called({postgres, Pool, {Schema, Seal}}, Name) ->
    case people_query(Pool, <<"aiv_people_called">>, <<
        "SELECT holder, sealed FROM ", Schema/binary, ".keys WHERE name=$1 AND pg_catalog.octet_length(name)=32"
    >>, [people_index(Seal, Name)]) of
        #{rows := []} -> {Person, Row, _} = people_new(Seal, Name), {Person, Row};
        #{rows := [[<<2, Person:16/binary>> = Holder, Row]]} ->
            case people_somebody(Seal, Person, Row) of
                #{name := Name} -> {Person, [Row, <<>>]};
                _ -> people_damaged(<<"keys">>, [Holder])
            end
    end.

%% The whole name of a record: its kind with its type, and its key.
people_name(#{tag := Tag}, Key) -> <<Tag/binary, 0, Key/binary>>.
people_entity(Seal, K, Key) -> seal_index(Seal, <<"entity">>, people_name(K, Key)).

%% The name for people that a record has among those in the same one. PostgreSQL gets a keyed
%% digest that holds the kind and the parent too, so it cannot tell that two names are equal.
people_label(_, #{key := none}, _, _) -> <<>>;
people_label(Seal, #{key := Field} = K, Parent, Value) ->
    case Value of #{Field := <<_, _/binary>> = Text} -> people_labelled(Seal, K, Parent, Text); _ -> <<>> end.

people_labelled(Seal, #{tag := Tag}, Parent, Text) -> seal_index(Seal, <<"name">>, [Tag, Parent, Text]).

%% A seal covers the kind of the row, its indexes and its role. A copy in another
%% row does not open. The names inside are for the service only.
people_seal(Seal, Kind, Bound, First, Second) ->
    seal_row(Seal, Kind, Bound, <<(byte_size(First)):16, First/binary, Second/binary>>).

people_unseal(Seal, Kind, Bound, Sealed) ->
    case seal_row_open(Seal, Kind, Bound, Sealed) of
        <<Size:16, First:Size/binary, Second/binary>> -> {First, Second};
        _ -> invalid
    end.

%% Where a page ends, in a form that tells nothing about the other rows. The same place has the
%% same text, or a page with a link to the next one would differ each time and a browser would
%% never hear that it has the page already. It tells whether two pages end with the same row,
%% which both of them show.
people_position(Seal, Bound, Bytes) ->
    base64:encode(seal_same(Seal, <<"position">>, Bound, Bytes), #{mode => urlsafe, padding => false}).

%% Where a record lies: its own name and those of the records above it, the outermost first. The
%% seal covers whether everybody may see it too, so it is made again when that changes.
people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Whole, Names) ->
    Rest = iolist_to_binary([[<<(byte_size(One)):16>>, One] || One <- Names]),
    people_seal(Seal, <<"record">>, people_line_bound(Entity, Number, Parent, Above, Shown), Whole, Rest).

people_line(Seal, [Entity, Number, Parent, Above, Shown, Sealed]) ->
    case people_unseal(Seal, <<"record">>, people_line_bound(Entity, Number, Parent, Above, Shown), Sealed) of
        {Whole, Rest} -> {Whole, [One || <<Size:16, One:Size/binary>> <= Rest]};
        invalid -> invalid
    end.

people_line_bound(Entity, Number, Parent, Above, Shown) ->
    [Entity, <<Number:64>>, case Shown of true -> <<1>>; false -> <<0>> end, Parent, Above].

%% A role: on which record, of whom and which one, and of which kind that record is and where it
%% lies, because the lists of a person go by these two. Inside is the whole name of the record.
people_role_seal(Seal, Row, Whole) -> seal_row(Seal, <<"grant">>, people_role_bound(Row), Whole).
people_role_open(Seal, Row, Sealed) -> seal_row_open(Seal, <<"grant">>, people_role_bound(Row), Sealed).
people_role_bound([Entity, Person, Role, Number, Parent]) -> [Entity, Person, <<Role:64>>, <<Number:64>>, Parent].

%% A token: of whom. Inside is the digest of the token, from which another key makes another row.
people_token_seal(Seal, Token, Person, Digest) -> seal_row(Seal, <<"token">>, [Token, Person], Digest).
people_token_open(Seal, Token, Person, Sealed) -> seal_row_open(Seal, <<"token">>, [Token, Person], Sealed).

%% The record in which one lies.
people_parent([]) -> <<>>;
people_parent(Above) -> lists:last(Above).

%% A position of another key opens nothing. Ask for the first page anyway, and say
%% so only to somebody who may see that page.
people_after(_, _, <<>>, First) -> {known, First};
people_after(Seal, Bound, Position, First) ->
    Size = byte_size(First),
    try seal_same_open(Seal, <<"position">>, Bound, base64:decode(Position, #{mode => urlsafe, padding => false})) of
        <<Bytes:Size/binary>> -> {known, Bytes};
        _ -> {unknown, First}
    catch error:_ -> {unknown, First} end.

people_position_known(known) -> ok;
people_position_known(unknown) -> throw(aiv_position).

%% Step along an index, one row at a time from the position. PostgreSQL expects few
%% rows when most records or people have few. It could then read and sort all of
%% them, also where there are many. For a single next row the index always wins.
%% $4 is the position and $5 the number of rows.
people_walk_sql(Schema, Table, First, Next, Newest) ->
    {By, Way} = case Newest of true -> {<<"<">>, <<" DESC">>}; false -> {<<">">>, <<>>} end,
    Row = <<"SELECT g.* FROM ", Schema/binary, ".", Table/binary, " AS g WHERE ">>,
    One = <<" ORDER BY g.seq", Way/binary, " LIMIT 1">>,
    <<"WITH RECURSIVE w AS ((", Row/binary, First/binary, " AND g.seq", By/binary, "$4", One/binary,
      ") UNION ALL SELECT n.* FROM w CROSS JOIN LATERAL (", Row/binary, Next/binary,
      " AND g.seq", By/binary, "w.seq", One/binary, ") AS n) SELECT entity_key AS entity, seq AS ord FROM w LIMIT $5">>.

people_role(1) -> member;
people_role(2) -> editor;
people_role(3) -> owner.

people_height(denied) -> 0;
people_height(public) -> 0;
people_height(member) -> 1;
people_height(editor) -> 2;
people_height(owner) -> 3.

%% One row even for an unknown token, so that a missing contract is a failure and
%% never looks like an empty answer.
-define(PEOPLE_HOLDER, "'\\x02'::bytea || person AS holder").
people_from(Schema) ->
    <<" FROM ", Schema/binary, ".contract AS k LEFT JOIN LATERAL (SELECT person, sealed, ", ?PEOPLE_HOLDER, " FROM ", Schema/binary,
      ".tokens WHERE token=pg_catalog.sha256($1) LIMIT 1) AS t ON true", (people_row_of(Schema, <<"t">>, <<"who">>))/binary>>.

%% The row in `keys` of a person whom a subquery with a limit has found, and there the column that
%% finds it. With `||` in the condition itself PostgreSQL would read all of `keys` each time: under
%% row security only an operator that cannot leak a value reaches the index, and this one could.
people_row_of(Schema, From, As) ->
    <<" LEFT JOIN LATERAL (SELECT sealed FROM ", Schema/binary, ".keys WHERE holder=", From/binary,
      ".holder LIMIT 1) AS ", As/binary, " ON true">>.

%% The best role of this person on the record of `r` or on one above it. An owner above is an
%% editor here, and the host works that out again from the row.
people_best(Schema) ->
    %% One lookup for each record. With a list of them in one condition PostgreSQL can read
    %% every role that the person has anywhere, and somebody can own many records.
    <<" LEFT JOIN LATERAL (SELECT o.entity_key, o.role, o.kind, o.parent, o.sealed FROM pg_catalog.unnest(r.above || r.entity_key) AS e(entity) "
      "CROSS JOIN LATERAL (SELECT entity_key, role, kind, parent, sealed FROM ", Schema/binary, ".grants "
      "WHERE entity_key=e.entity AND person=t.person LIMIT 1) AS o "
      "ORDER BY CASE WHEN o.entity_key=r.entity_key THEN o.role ELSE LEAST(o.role,2) END DESC LIMIT 1) AS g ON true">>.

%% Every record of `m` with where it lies, the role of this person and its latest version. For
%% somebody without a role it brings the rows of the records above too, each as one byte for
%% whether everybody may see it and then its seal. The host opens those before it believes them.
%% `Also` says when everybody gets them.
people_whole(Schema, Also) ->
    <<" LEFT JOIN LATERAL (SELECT entity_key, kind, parent, above, shown, sealed FROM ", Schema/binary,
      ".records WHERE entity_key=m.entity LIMIT 1) AS r ON true", (people_best(Schema))/binary,
      " LEFT JOIN LATERAL (SELECT pg_catalog.array_agg(pg_catalog.set_byte('\\x00'::bytea, 0, p.shown::integer) || p.sealed ORDER BY e.n) AS lines "
      "FROM pg_catalog.unnest(r.above) WITH ORDINALITY AS e(entity, n) CROSS JOIN LATERAL (SELECT shown, sealed FROM ", Schema/binary,
      ".records WHERE entity_key=e.entity LIMIT 1) AS p WHERE g.entity_key IS NULL", Also/binary, ") AS u ON true"
      " LEFT JOIN LATERAL (SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
      ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS latest ON true">>.

-define(PEOPLE_WHOLE, "r.entity_key, r.kind, r.parent, r.above, r.shown, r.sealed, u.lines, g.entity_key, g.role, g.kind, g.parent, g.sealed, " ?AIV_LATEST).

%% No row of a token has the digest of no bytes, so nobody is there without one.
people_select(Live, none, Name, Fields, Joins, Params) ->
    {_, Rows} = people_ask(Live, <<>>, Name, Fields, Joins, Params),
    {nobody, Rows};
people_select({postgres, _, {_, Seal}} = Live, Digest, Name, Fields, Joins, Params) ->
    Token = people_token(Seal, Digest),
    {[Person, Sealed, Row, Time], Rows} = people_ask(Live, Token, Name, Fields, Joins, Params),
    gate_require(Person =/= nil),
    gate_require(people_token_open(Seal, crypto:hash(sha256, Token), Person, Sealed) =:= Digest),
    {(people_somebody(Seal, Person, Row))#{sealed => Sealed, token => Token, row => Row, now => Time}, Rows}.

%% The first read of each attempt gives the operation its time, also when a creation
%% needs no records. Each row for a page carries the same second as the rest of that read.
people_ask({postgres, Pool, {Schema, Seal}}, Token, Name, Fields, Joins, Params) ->
    Before = people_clock_before(),
    Moment = case Before of
        none -> <<"pg_catalog.floor(extract(epoch FROM pg_catalog.statement_timestamp()))::bigint">>;
        _ -> <<"(extract(epoch FROM pg_catalog.statement_timestamp())*1000000)::bigint">>
    end,
    #{rows := [First | _] = Rows} = people_query(Pool, Name, <<
        "SELECT ", (pg_contract_fields())/binary,
        ", pg_catalog.current_setting('statement_timeout'), grant_epoch, grant_digest, people, t.person, t.sealed, who.sealed, ", Moment/binary,
        Fields/binary, (people_from(Schema))/binary, Joins/binary
    >>, [Token | Params]),
    {_, Role} = aiv_storage(),
    {Role, [Timeout, Epoch, Active, <<"rows">>, Person, Sealed, Row, At | Data]} =
        pg_check_binding(Seal, <<"read committed">>, First),
    Timeout = <<(integer_to_binary(?PEOPLE_LIMIT))/binary, "ms">>,
    Policy = gate_digest(),
    case Active of
        <<>> -> throw(aiv_denied);
        Policy when Epoch > 0 -> ok;
        _ -> throw(aiv_stale_directory)
    end,
    Time = case Before of
        none when is_integer(At) -> At;
        _ -> people_second(people_clock_value(Before, At))
    end,
    put(people_read_second, Time),
    Skip = length(First) - length(Data),
    {[Person, Sealed, Row, Time], [lists:nthtail(Skip, One) || One <- Rows]}.

%% The records with these names, as far as they are there, in one statement: the value, the role
%% of this person and what a change needs. `Want` says how much of each value the answer needs:
%%
%%   none    nothing of it, only whether this person gets the record
%%   read    what their role reads
%%   page    the same, and everything if a button has to try an operation of the program with it
%%   whole   everything, for whoever changes the record and for an operation that gets it
%%
%% A change counts for visitors too. So `whole` and `none`, which come before one, bring the rows
%% above for everybody.
people_load(_, _, Wanted, _) when length(Wanted) > ?PEOPLE_GIVEN -> throw({aiv_many, length(Wanted)});
people_load({postgres, _, {Schema, Seal}} = Live, Digest, Wanted, Want) ->
    Names = #{people_entity(Seal, kind(Kind), Key) => {Kind, Key} || {Kind, Key} <- Wanted},
    {Self, Rows} = people_select(Live, Digest, <<"aiv_people_load">>, <<", " ?PEOPLE_WHOLE>>,
        <<" LEFT JOIN LATERAL pg_catalog.unnest($2::bytea[]) AS m(entity) ON true", (people_whole(Schema, <<" OR $3">>))/binary>>,
        [maps:keys(Names), Want =:= whole orelse Want =:= none]),
    Records = people_opened(Live, Self, [{kind(element(1, maps:get(Entity, Names))), Row} || [Entity | _] = Row <- Rows, Entity =/= nil], Want),
    {Self, #{maps:get(Entity, Names) => Record || #{entity := Entity} = Record <- Records}}.

%% The rows of one statement as records. Many of them lie in the same one, and each record above
%% is opened once. Whose keys a value takes only the heads say. So that is one more question to
%% PostgreSQL, and none if all of it is about nobody or about whoever asks.
people_opened({postgres, Pool, {Schema, Seal}} = Live, Self, Rows, Want) ->
    {Records, _} = lists:mapfoldl(fun({K, Row}, Known) -> people_record(Seal, Self, K, Row, Known) end, #{}, Rows),
    Headed = [{Record, people_needs(Record, Want)} || Record <- lists:append(Records)],
    Own = case Self of
        #{person := Person, opens := Opens, row := Row} -> #{holders => #{seal_person(Person) => Opens}, stored => #{seal_person(Person) => Row}};
        nobody -> #{}
    end,
    Ask = fun(Name, Sql, Params) -> people_query(Pool, Name, Sql, Params) end,
    #{holders := All} = Keyed = people_keyed(Ask, <<Schema/binary, ".keys">>, maps:merge(Seal, Own), [Holder || {_, {_, Needed}} <- Headed, Holder <- Needed]),
    %% The operator learns which row is not there or does not open, and whoever asks gets no such record.
    %% If the namespace has got other keys since the first question, no row is damaged and this
    %% request is refused.
    case lists:usort([Holder || {_, {_, Needed}} <- Headed, Holder <- Needed, not is_map_key(Holder, All)]) of
        [] -> ok;
        Lost ->
            _ = people_select(Live, none, <<"aiv_people_who">>, <<>>, <<>>, []),
            [request_event(#{event => changed_row, row => people_where(<<"keys">>, [Holder])}) || Holder <- Lost]
    end,
    [people_effective(kind(Kind), Record) || {Head, Needs} <- Headed,
        #{kind := Kind} = Record <- people_filled(Keyed, Head, Needs)].

%% A row as a record of this kind, without its value. One whose seal does not open is not there.
people_record(Seal, Self, #{name := Kind, tag := Tag, reads := Most} = K,
              [Entity, Number, Parent, Above, Shown, Sealed, Lines, Upper, Role, Of, Place, Grant | Frame], Known) ->
    Number = people_number(Seal, Tag),
    case people_line(Seal, [Entity, Number, Parent, Above, Shown, Sealed]) of
        {<<Whole/binary>>, Names} ->
            [Tag, Key] = binary:split(Whole, <<0>>),
            {Version, Made, Seen, Parts} = people_head(Seal, K, Key, Frame),
            {Own, Given} = people_right(Seal, Self, Entity, Above, [Upper, Role, Of, Place, Grant]),
            Time = case Self of nobody -> get(people_read_second); #{now := At} -> At end,
            %% Only somebody without a role depends on what everybody may see, and a change.
            {Clear, Now} = case Own =/= denied orelse Most =:= public of
                true -> people_clear(Seal, Above, Names, Lines, Known);
                false -> {false, Known}
            end,
            {[#{kind => Kind, key => Key, entity => Entity, above => Above, names => Names, version => Version, seen => Seen, shown => Shown,
                made => Made, clear => Clear, role => Own, grant => Given, frame => Frame, parts => Parts, now => Time}], Now};
        invalid -> {[], Known}
    end.

people_head(_, _, _, [nil, nil, nil, nil]) -> {0, none, [0, 0, 0, 0], []};
people_head(Seal, #{tag := Tag}, Key, [Request, Entity, Revision, Frame]) ->
    {Parts, About} = open_head(Seal, 0, [Request, Entity, Revision, byte_size(Frame), Frame]),
    #{<<"kind">> := Tag, <<"key">> := Key, <<"version">> := V, <<"made">> := Made, <<"seen">> := Seen} = Command = people_headed(json:decode(About)),
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    {V + 1, Made, Seen, Parts}.

%% The fields that an answer needs of a record, and the holders whose keys that takes. The one with
%% whom the whole record goes is always among them, because it is not there without them. Nothing is
%% needed of a record that this person does not get in any case, so nobody is asked for either.
people_needs(#{kind := Kind, role := Role, clear := Clear, parts := Parts}, Want) ->
    #{roles := Roles, reads := Most, says := When, least := Least, operated := Operated} = K = kind(Kind),
    Gets = case Role of denied -> Most =:= public andalso Clear; _ -> lists:member(Want, [whole, none, keys]) orelse people_height(Role) >= people_height(Most) end,
    Tries = Want =:= page andalso Operated andalso people_height(Role) >= Least,
    Reads = [Field || Field := Lowest <- Roles, people_field(Role, Lowest)],
    %% The rule must see the same value for every reader, including a list of keys.
    Timed = maps:get(deadline, K, none) =/= none,
    Fields = [Field || Field := _ <- Roles, Timed orelse Want =:= whole orelse Tries orelse not lists:member(Want, [none, keys]) andalso lists:member(Field, Reads)
                                            orelse Role =:= denied andalso is_map_key(Field, When)],
    %% The number of a record depends on whether somebody is closed about whom this person would read a field.
    Asks = Fields ++ people_going(K) ++ case Want of keys -> Reads; _ -> [] end,
    case Gets andalso Parts =/= [] of
        true -> {Fields, [Holder || {Holders, Names, _} <- Parts, people_any(Names, Asks), Holder <- Holders]};
        false -> {none, []}
    end.

people_any(Names, Fields) -> lists:any(fun(Name) -> lists:member(Name, Fields) end, Names).

%% The fields that say with whom the whole record goes. None if it stays.
people_going(#{whom := nobody}) -> [];
people_going(#{whom := Whom, about := About}) -> [Field || Field := Whose <- About, Whose =:= Whom].

%% Whether the whole record went with somebody: nobody who is there has the part with these fields. The end
%% of an erasure and other keys after a leak leave them about nobody, and a record that is there never has
%% one of them so, because whoever stores it needs the key of that person.
people_went(K, Parts, Holders) ->
    Going = people_going(K),
    lists:any(fun({Own, Names, _}) ->
        people_any(Names, Going) andalso not lists:any(fun(Holder) -> people_there(map_get(Holder, Holders)) end, Own)
    end, Parts).

%% The record with the fields that the answer needs. If somebody is closed or erased, what was about them
%% says nothing, and a record that was about them as a whole is not there. If the row of somebody is
%% missing or does not open, that is no erasure: the record is not shown, and nobody writes over it.
people_filled(_, Record, {none, []}) -> [Record#{value => #{}}];
people_filled(#{holders := All, stored := Stored} = Seal, #{kind := Kind, frame := Frame, parts := Parts} = Record, {Fields, Needed}) ->
    #{shape := {record, _, _, Typed}} = K = kind(Kind),
    case lists:all(fun(Holder) -> is_map_key(Holder, All) end, Needed) andalso not people_went(K, Parts, All) of
        false -> [];
        true ->
            %% A field that no part names came after this version, and it can be missing.
            Named = lists:append([Names || {_, Names, _} <- Parts]),
            Later = #{Field => null || {Field, {nullable, _}} <- Typed, not lists:member(Field, Named)},
            try open_value(open_parts(Seal, 0, Frame, Parts, fun(_, Names) -> people_any(Names, Fields) end)) of
                Value -> [Record#{value => maps:merge(Later, Value), holders => maps:with(Needed, All), stored => maps:with(Needed, Stored),
                                  away => people_away(Seal, Record, All, Stored)}]
            catch error:_ ->
                %% The keys are there and a part does not open with them, so the version is damaged.
                request_event(#{event => changed_row, row => people_where(<<"ledger">>, Frame)}),
                []
            end
    end.

%% Whether the holder of this key is neither closed nor erased.
people_there({Number, _}) -> is_integer(Number);
people_there(erased) -> false.

%% The seal with the keys of these holders (seal_opens/1), and in `stored` the row that each one comes
%% from. One whose row is missing or does not open is not there.
people_keyed(Ask, Table, #{people := Own} = Seal, Holders) ->
    {Known, Stored} = {maps:get(holders, Seal, #{}), maps:get(stored, Seal, #{})},
    case [Holder || Holder <- lists:usort(Holders), not is_map_key(Holder, Known)] of
        [] -> Seal#{holders => Known, stored => Stored};
        New ->
            #{rows := Rows} = Ask(<<"aiv_people_keys">>, <<
                "SELECT k.holder, k.sealed FROM pg_catalog.unnest($1::bytea[]) AS h(holder) CROSS JOIN LATERAL (SELECT holder, sealed FROM ",
                Table/binary, " WHERE holder=h.holder LIMIT 1) AS k"
            >>, [New]),
            Found = [{Holder, seal_opens(Keys), Row} || [Holder, Row] <- Rows, Keys <- [seal_kept(Own, Holder, Row)], Keys =/= closed],
            Seal#{holders => maps:merge(Known, #{Holder => Opens || {Holder, Opens, _} <- Found}),
                  stored => maps:merge(Stored, #{Holder => Row || {Holder, _, Row} <- Found})}
    end.

%% The same for whole versions. A head that does not open names nobody, and whoever opens the
%% version finds that out.
people_frames(Ask, Schema, Seal, Frames) -> people_keyed(Ask, <<Schema/binary, ".keys">>, Seal, people_heads([Seal], Frames)).

people_heads(Seals, Frames) ->
    lists:append([Holders || [Request, Entity, Revision, Frame] <- Frames, Seal <- Seals,
        {Parts, _} <- [try open_head(Seal, 0, [Request, Entity, Revision, byte_size(Frame), Frame]) catch _:_ -> {[], none} end],
        {Holders, _, _} <- Parts]).

%% Whether everybody may see each record above. The row of each says it, and a row that somebody
%% has changed does not open. The names come from the row below, which is open already.
people_clear(_, [], [], _, Known) -> {true, Known};
people_clear(Seal, Above, Names, Lines, Known) when is_list(Lines), length(Lines) =:= length(Above) ->
    lists:foldl(fun({{At, Entity}, Whole, Line}, {Clear, Now}) ->
        Good = case Now of
            #{{Entity, Line} := Before} -> Before;
            _ ->
                <<Shown, Sealed/binary>> = Line,
                Around = lists:sublist(Above, At - 1),
                Row = [Entity, people_kind_of(Seal, Whole), people_parent(Around), Around, Shown =:= 1, Sealed],
                Shown =:= 1 andalso people_line(Seal, Row) =:= {Whole, lists:sublist(Names, At - 1)}
        end,
        {Clear andalso Good, Now#{{Entity, Line} => Good}}
    end, {true, Known}, lists:zip3(lists:enumerate(Above), Names, Lines));
people_clear(_, _, _, _, Known) -> {false, Known}.

%% A row whose seal does not open gives no right, and neither does one of another record.
people_right(_, nobody, _, _, _) -> {denied, none};
people_right(_, _, _, _, [nil | _]) -> {denied, none};
%% The role can be one on a record above. Then the kind and the place are those of that record.
people_right(Seal, #{person := Person}, Entity, Above, [Upper, Number, Of, Place, Sealed]) ->
    Here = Upper =:= Entity,
    case (Here orelse lists:member(Upper, Above)) andalso people_role_open(Seal, [Upper, Person, Number, Of, Place], Sealed) of
        <<Whole/binary>> ->
            case seal_index(Seal, <<"entity">>, Whole) of
                Upper when Here -> {people_role(Number), {Upper, Sealed}};
                Upper -> {people_role(min(Number, 2)), {Upper, Sealed}};
                _ -> {denied, none}
            end;
        _ -> {denied, none}
    end.

%% Whether this person gets the record at all. Whoever reads no field of it does not, and is
%% never told that it is there. Without a role that is for whatever everybody may see.
people_reads(#{version := 0}) -> false;
people_reads(#{kind := Kind, role := denied, clear := Clear, value := Value}) ->
    #{reads := Most} = K = kind(Kind),
    Most =:= public andalso Clear andalso people_shown(K, Value);
people_reads(#{kind := Kind, role := Role}) ->
    #{reads := Most} = kind(Kind),
    people_height(Role) >= people_height(Most).

%% What a record has to say before everybody may see it.
people_shown(#{says := When}, Value) -> maps:with(maps:keys(When), Value) =:= When.

people_writes(#{kind := Kind, role := Role}) -> people_height(Role) >= maps:get(least, kind(Kind)).

%% The fields that this role reads. A JSON client and a page get no other one.
people_fields(Kind, Role, Value) ->
    #{roles := Roles} = kind(Kind),
    maps:filter(fun(Field, _) -> people_field(Role, maps:get(Field, Roles)) end, Value).

%% The fields that somebody with this role does not read. They change none of them, and hear no
%% more about a guess than that it is refused.
people_hidden(#{roles := Roles}, Role) -> [Field || Field := Least <- Roles, not people_field(Role, Least)].

people_field(owner, _) -> true;
people_field(_, public) -> true;
people_field(denied, _) -> false;
people_field(_, member) -> true;
people_field(Role, Least) -> Role =:= Least.

%% The counts of the next version of a record (gate.hrl), from what each role gets of both.
people_counted(#{seen := Seen} = Old, New) -> gate_counted(Seen, people_gives(Old), people_gives(New)).

people_gives(#{kind := Kind, value := Value} = Record) ->
    fun(Role) -> case people_reads(Record#{role => Role}) of true -> people_fields(Kind, Role, Value); false -> none end end.

%% The approved end changes only the state and clears its time. Neither field
%% controls the SQL visibility flag. A null time means the state has no end.
people_until(#{deadline := {Field, Waiting, Ends, _}}, Value) ->
    case Value of #{Field := Waiting, Ends := At} when is_integer(At) -> At; _ -> none end;
people_until(_, _) -> none.

%% The effective version has the same counters as a materialized one. Keep
%% the revision read from the ledger separately for checking dependencies.
%% If the rule refuses the end, the record keeps its stored value and is marked
%% as overdue. The other records of the same answer are not affected.
people_effective(#{deadline := {Field, _, Ends, After}} = K,
                 #{key := Key, version := V, value := Old, now := Now} = Record) when V > 0, is_integer(Now) ->
    case people_until(K, Old) of
        none -> Record;
        At when At > Now -> Record#{until => At};
        At ->
            Next = Old#{Field := After, Ends := null},
            %% typed_invoke validates the envelope. The vote itself sees
            %% only key, proposed value and previous value.
            Command = #{<<"id">> => <<"deadline">>, <<"key">> => Key, <<"version">> => V, <<"value">> => Next},
            try people_vote(K, Command, Old) of
                ok ->
                    New = Record#{version := V + 1, value := Next, elapsed => At, stored_revision => V},
                    New#{seen := people_counted(Record, New)}
            catch _:_ ->
                request_event(#{event => deadline_refused, kind => maps:get(name, K)}),
                Record#{overdue => At}
            end
    end;
people_effective(_, Record) -> Record.

%% Whether an answer can have this record. Whoever reads the state never gets one that should
%% have ended. The end changes nothing that anybody else reads, so they get the record as it is.
people_shows(Record) -> people_reads(Record) andalso people_settled(Record).

people_settled(#{overdue := _, kind := Kind, role := Role}) ->
    #{deadline := {Field, _, _, _}, roles := Roles} = kind(Kind),
    not people_field(Role, map_get(Field, Roles));
people_settled(_) -> true.

%% A person can correct an overdue record only by ending it, with other fields that the rule
%% accepts. Any other change would be a confirmation or a renewal after the end.
people_ended(#{deadline := {Field, _, Ends, After}}, #{overdue := _}, Next) ->
    gate_require(maps:with([Field, Ends], Next) =:= #{Field => After, Ends => null});
people_ended(_, _, _) -> ok.

%% A person who leaves the state cancels its end. Refuse a time in any
%% other state, or an already ended hold. Check again after taking locks.
people_next(#{deadline := {Field, Waiting, Ends, _}} = K, Old, Value, Time) ->
    case {maps:get(Field, Old, none), maps:get(Field, Value, none), maps:get(Ends, Value, null)} of
        {Waiting, Other, _} when Other =/= Waiting -> Value#{Ends => null};
        {_, _, null} -> Value;
        _ ->
            At = people_until(K, Value),
            gate_require(is_integer(At) andalso At > Time),
            Value
    end;
people_next(_, _, Value, _) -> Value.

%% All times stay in the host. A decision is valid over the intersection
%% of the intervals of its target, the records it used and the next value.
people_window(K, Value, Records) ->
    From = [At || #{elapsed := At} <- Records] ++ [At || #{overdue := At} <- Records],
    Ends = [At || #{until := At} <- Records] ++ [At || At <- [people_until(K, Value)], At =/= none],
    {case From of [] -> none; _ -> lists:max(From) end, case Ends of [] -> none; _ -> lists:min(Ends) end}.

%% Expiry has its own identity, disjoint from the actor and request domains
%% for a person. Keep the creator and the existing eight-field header.
people_expiry_frame(Seal, #{tag := Tag} = K, #{key := Key, made := Made, value := Value,
                     stored_revision := V, seen := Seen}) ->
    Policy = gate_digest(),
    Actor = gate_named(Seal, [<<"deadline-rule">>, Policy]),
    Request = gate_named(Seal, [<<"deadline-end">>, people_name(K, Key), <<V:64>>, Policy]),
    Bound = #{<<"key">> => Key, <<"version">> => V, <<"value">> => Value,
              <<"id">> => Request, <<"kind">> => Tag, <<"actor">> => Actor,
              <<"made">> => Made, <<"seen">> => Seen, <<"asked">> => {deadline, Policy, V}},
    seal_frame(Seal, 0, Bound, seal_texts(Bound, [{[], Value}])).

%% When a person changes a record that has already ended, first store its
%% end, in the same transaction and with the same set of record locks.
people_first(_, _, #{twice := true}, _, _) -> none;
people_first(K, #{elapsed := _, entity := Entity, grant := {Upper, Grant},
                  above := Above, value := Value, shown := Shown} = Record, Seal, Rest, Read) ->
    [Index, Entity, Revision, Frame] = people_expiry_frame(Seal, K, Record),
    Label = people_label(Seal, K, people_parent(Above), Value),
    {K, [Entity, Upper, Grant, Index, Revision, Frame, Shown, <<>>, Label, Rest, Read, [], [], [], []]};
people_first(_, _, _, _, _) -> none.

%% For a page: what the person reads, and for the host alone the role, the whole value
%% and the time of the read, on which the forms of the page depend.
people_raw(#{kind := Kind, key := Key, value := Value, role := Role, now := Time} = Record) ->
    #{<<"key">> => Key, <<"version">> => people_version(Record), <<"value">> => people_fields(Kind, Role, Value),
      <<"role">> => Role, <<"open">> => true, <<"whole">> => Value, <<"now">> => Time}.

-define(PEOPLE_AWAY, 1000000000).
-define(PEOPLE_HALF, (?PEOPLE_AWAY div 2)).
-define(PEOPLE_MARK_BITS, 23).
-define(PEOPLE_CYCLE, (((1 bsl ?PEOPLE_MARK_BITS) + 1) * ?PEOPLE_AWAY)).

%% Keep the role, its range and the mark for closed people together. A receipt uses
%% the view of the request, even if the record has changed since the first attempt.
-record(people_view, {role, start = 0, width = ?PEOPLE_AWAY, away = 0}).

%% Only an operator can transfer a root record. If both people can write it, keep their
%% counters in disjoint ranges, even when the owner later becomes an editor. The offset
%% depends on the form and the role alone. A hidden change must never affect it.
people_view(#{within := none, owned := 0, least := 2}, editor) ->
    #people_view{role = editor, start = ?PEOPLE_HALF, width = ?PEOPLE_HALF};
people_view(#{within := none, owned := 0, least := 2}, owner) ->
    #people_view{role = owner, width = ?PEOPLE_HALF};
people_view(_, Role) -> #people_view{role = Role}.

people_version(#{kind := Kind, role := Role, seen := Seen} = Record) ->
    View = people_view(kind(Kind), Role),
    people_number_seen(Seen, View#people_view{away = maps:get(away, Record, 0)}).

%% Zero starts a record. After a full range, skip every block for closed people.
%% This also holds for a reader with the entire block of a billion. Otherwise the
%% next change would have the same number as the first with somebody closed.
people_number_seen([_, _, _, 0], _) -> 0;
people_number_seen(Seen, #people_view{role = Role, start = Start, width = Width, away = Away}) ->
    N = gate_number(Role, Seen) - 1,
    Number = (N div Width) * ?PEOPLE_CYCLE + Away + Start + (N rem Width) + 1,
    %% A rounded number could refer to a different edit. Check before committing too.
    gate_fresh(Number < (1 bsl 53)),
    Number.

%% Check the original role even for a replay. A receipt must refer to the view that
%% produced it, including the people who were closed when the caller read the record.
people_observed(View, 0) -> View;
people_observed(#people_view{start = Start, width = Width} = View, V) ->
    gate_fresh(is_integer(V) andalso V > 0 andalso V < (1 bsl 53)),
    N = (V - 1) rem ?PEOPLE_CYCLE,
    Within = N rem ?PEOPLE_AWAY,
    gate_fresh(Within >= Start andalso Within < Start + Width),
    View#people_view{away = N - Within}.

%% What comes on top of that number while somebody is closed about whom this person would read a field,
%% because no version says it. It depends on who that is: each closing and each undo writes another row
%% of `keys`. So nobody sends back what they have read without a field that is there again, and stores
%% nothing over it. The digest has a key, or it would find the row for whoever has a copy of the table.
%% A full cycle, including all 23 bits, fits in a JavaScript safe integer.
people_away(Seal, #{kind := Kind, role := Role, parts := Parts}, Holders, Stored) ->
    #{roles := Roles} = kind(Kind),
    Reads = [Field || Field := Least <- Roles, people_field(Role, Least)],
    case [map_get(Holder, Stored) || {[Holder], Names, _} <- Parts, #{Holder := {ends, _}} <- [Holders], people_any(Names, Reads)] of
        [] -> 0;
        Rows -> <<Mark:?PEOPLE_MARK_BITS, _/bitstring>> = seal_index(Seal, <<"away">>, Rows), ?PEOPLE_AWAY * (1 + Mark)
    end.

people_get(Found, Name) ->
    case Found of
        #{Name := Record} -> gate_require(people_reads(Record)), Record;
        _ -> throw(aiv_denied)
    end.

%% The same for whoever decides with the whole record. Nobody decides with one that is overdue.
people_current(Found, Name) ->
    Record = people_get(Found, Name),
    gate_require(not is_map_key(overdue, Record)),
    Record.

%% `held` is for a question about the record, which only people with a role ask.
people_apply({What, Kind, Key}, _, Digest, Live) when What =:= read; What =:= held ->
    {_, Found} = people_load(Live, Digest, [{Kind, Key}], read),
    #{value := Value, role := Role} = Record = people_get(Found, {Kind, Key}),
    gate_require(people_settled(Record) andalso (What =:= read orelse Role =/= denied)),
    {#{<<"key">> => Key, <<"version">> => people_version(Record), <<"value">> => people_fields(Kind, Role, Value)}, read};
%% Several records for a view, each only if this person gets it.
people_apply({get, Kind, Keys}, _, Digest, Live) ->
    {_, Found} = people_load(Live, Digest, [{Kind, Key} || Key <- Keys], page),
    {[people_raw(Record) || Key <- Keys, #{{Kind, Key} := Record} <- [Found], people_shows(Record)], read};
%% The one with this name. PostgreSQL finds it by a digest, and the value that opens says whether
%% it is the right one.
people_apply({named, Kind, Place, Text}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    #{key := Field, within := Within} = K = kind(Kind),
    Parent = case {Within, Place} of
        {none, none} -> <<>>;
        {{_, Above}, {ok, Key}} -> people_entity(Seal, kind(Above), Key);
        _ -> throw(aiv_invalid)
    end,
    {Self, Rows} = people_select(Live, Digest, <<"aiv_people_named">>, <<", " ?PEOPLE_WHOLE>>,
        <<" LEFT JOIN LATERAL (SELECT r.entity_key AS entity FROM ", Schema/binary, ".records AS r "
          "WHERE r.name=$2 AND pg_catalog.octet_length(r.name)=32) AS m ON true", (people_whole(Schema, <<>>))/binary>>,
        [case Text of <<>> -> <<0:256>>; _ -> people_labelled(Seal, K, Parent, Text) end]),
    Records = [Record || Record <- people_opened(Live, Self, [{K, Row} || [Entity | _] = Row <- Rows, Entity =/= nil], page),
                         people_shows(Record), maps:get(Field, maps:get(value, Record), none) =:= Text,
                         people_parent(maps:get(above, Record)) =:= Parent],
    {[people_raw(Record) || Record <- Records], read};
people_apply({What, Kind, Place, After, Limit}, _, Digest, Live) when What =:= list; What =:= mine; What =:= public ->
    {Records, Next} = people_page(What, kind(Kind), Place, After, Limit, Digest, Live, page),
    {#{<<"items">> => [people_raw(Record) || Record <- Records, people_settled(Record)], <<"next">> => Next}, read};
%% Whoever may write an overdue record finds it here, with the version that a correction has to send.
people_apply({keys, What, Kind, Place, After, Limit}, _, Digest, Live) ->
    {Records, Next} = people_page(What, kind(Kind), Place, After, Limit, Digest, Live, keys),
    Items = [#{<<"key">> => Key, <<"version">> => people_version(Record)}
             || #{key := Key} = Record <- Records, people_settled(Record) orelse people_writes(Record)],
    {#{<<"items">> => Items, <<"next">> => Next}, read};
%% Everybody whom the service knows may create a record of their own, in a record that they see.
%% Whoever creates one in a record without owning it writes there. How many is no right.
people_apply({may, {create, Kind, none}}, _, Digest, Live) ->
    gate_require(maps:get(owned, kind(Kind)) > 0),
    _ = people_select(Live, Digest, <<"aiv_people_who">>, <<>>, <<>>, []),
    {#{}, read};
people_apply({may, {create, Kind, Key}}, _, Digest, Live) ->
    #{within := {_, Above}} = K = kind(Kind),
    {_, Found} = people_load(Live, Digest, [{Above, Key}], none),
    _ = people_under(K, people_current(Found, {Above, Key})),
    {#{}, read};
people_apply({create, Kind, Id, Given}, Ns, Digest, Live) ->
    people_create(kind(Kind), Id, Given, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({change, Kind, Key, Id, V, Fields}, Ns, Digest, Live) ->
    people_changes(kind(Kind), Key, Id, V, {change, Fields}, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({write, Kind, Key, Id, V, Value}, Ns, Digest, Live) ->
    people_changes(kind(Kind), Key, Id, V, {write, Value}, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({operation, Kind, Name, Key, Id, V, Input}, Ns, Digest, Live) ->
    people_changes(kind(Kind), Key, Id, V, {operation, Name, Input}, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({people, Kind, Key, After, Limit}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    {_, Found} = people_load(Live, Digest, [{Kind, Key}], none),
    #{role := Role, entity := Entity, above := Above} = people_role_on(Found, {Kind, Key}),
    #{tag := Tag} = K = kind(Kind),
    gate_require(people_shares(K, Role)),
    Place = [people_number(Seal, Tag), people_parent(Above)],
    {Known, From} = people_after(Seal, [<<"people">>, Entity], After, <<0:128>>),
    {_, Rows} = people_select(Live, Digest, <<"aiv_people_of">>, <<", m.person, m.role, m.sealed, w.sealed">>,
        <<" LEFT JOIN LATERAL (SELECT person, role, sealed, ", ?PEOPLE_HOLDER, " FROM ", Schema/binary, ".grants "
          "WHERE entity_key=$2 AND person>$3 ORDER BY person LIMIT $4) AS m ON true",
          (people_row_of(Schema, <<"m">>, <<"w">>))/binary, " ORDER BY m.person">>,
        [Entity, From, Limit + 1]),
    people_position_known(Known),
    {Page, Next} = people_page(Rows, Limit, fun([Person | _]) -> people_position(Seal, [<<"people">>, Entity], Person) end),
    Items = lists:append([case {people_role_open(Seal, [Entity, Person, Own | Place], Row), people_who(Seal, Person, Held)} of
        {<<_/binary>>, #{name := Name}} -> [#{<<"person">> => Name, <<"role">> => atom_to_binary(people_role(Own))}];
        _ -> []
    end || [Person, Own, Row, Held] <- Page]),
    {#{<<"items">> => Items, <<"next">> => Next}, read};
people_apply({share, Kind, Key, Name, Given}, _, Digest, Live) ->
    people_share(kind(Kind), Key, Name, Given, Digest, Live, ?PEOPLE_TRIES);
people_apply(_, _, _, _) -> throw(aiv_invalid).

%% A name that nobody has yet gets the role like any other one, and whoever shares hears nothing
%% about it. So the row of somebody new goes along, and the function puts it in only with a role.
people_share(#{name := Kind, tag := Tag, reads := Most} = K, Key, Name, Given, Digest, {postgres, _, {_, Seal}} = Live, Tries) ->
    {#{person := Self} = Asks, Found} = people_load(Live, Digest, [{Kind, Key}], none),
    #{entity := Entity, above := Above, grant := {Upper, Grant}} = people_role_on(Found, {Kind, Key}),
    Role = case Given of
        <<"none">> -> 0;
        <<"member">> -> 1;
        <<"editor">> -> 2;
        _ -> throw(aiv_invalid)
    end,
    %% A role with which the person reads nothing would only be a gap in their list.
    gate_require(Role =:= 0 orelse Role >= people_height(Most)),
    {Person, Row} = people_called(Live, Name),
    Whole = people_name(K, Key),
    %% The function checks the rule. Its refusal tells nothing about the person.
    case people_call(Live, Asks, K, <<"share">>, [Entity, Upper, Grant, Person, Role,
             people_role_seal(Seal, [Entity, Person, Role, people_number(Seal, Tag), people_parent(Above)], Whole)
             | people_change(Seal, Whole, Entity, Self, Person, Role)] ++ Row) of
        1 -> {#{<<"key">> => Key, <<"person">> => Name, <<"role">> => Given}, commit};
        0 -> throw(aiv_denied);
        %% Somebody else has just brought the same name.
        2 when Tries > 1 -> people_share(K, Key, Name, Given, Digest, Live, Tries - 1);
        2 -> throw(aiv_changed)
    end.

%% The record for somebody with a role in it, also before it has a value.
people_role_on(Found, Name) ->
    case Found of
        #{Name := #{role := Role} = Record} when Role =/= denied -> Record;
        _ -> throw(aiv_denied)
    end.

%% A page of a list. `list` has the records on which this person has a role: in a record above,
%% or without one those with a role of their own. `mine` has those that they own, and `public`
%% those that everybody may see.
people_page(What, #{list := true, newest := Newest, within := Within} = K, Place, After, Limit, Digest,
            {postgres, _, {Schema, Seal}} = Live, Want) ->
    Number = people_number(Seal, maps:get(tag, K)),
    Parent = case {What, Within, Place} of
        {mine, _, none} -> none;
        {_, none, none} -> <<>>;
        {_, {_, Above}, {ok, Key}} -> people_entity(Seal, kind(Above), Key);
        _ -> throw(aiv_invalid)
    end,
    Bound = [<<"list">>, atom_to_binary(What), <<Number:64>>, case Parent of none -> <<>>; _ -> Parent end],
    First = case Newest of true -> 9223372036854775807; false -> 0 end,
    {Known, <<Mode, From:64>>} = people_after(Seal, Bound, After, <<0, First:64>>),
    Walk = fun(Table, Start, Again) -> people_walk_sql(Schema, Table, Start, Again, Newest) end,
    %% What a person has a role on by itself, in this one record above if there is one. Each of
    %% these walks has an index of its own, so it passes no row that the list does not have.
    There = <<" AND g.parent=$3">>,
    Mine = fun(More) ->
        Walk(<<"grants">>, <<"g.person=t.person AND g.kind=$2", More/binary>>, <<"g.person=w.person AND g.kind=$2", More/binary>>)
    end,
    {Name, Source} = case What of
        public ->
            In = <<"g.kind=$2 AND g.parent=$3 AND g.shown">>,
            {<<"aiv_people_public">>, <<"SELECT 0 AS mode, v.* FROM (", (Walk(<<"records">>, <<In/binary, " AND h.has">>, In))/binary, ") AS v">>};
        mine -> {<<"aiv_people_mine">>, <<"SELECT 0 AS mode, v.* FROM (", (Mine(<<" AND g.role=3 AND $3::bytea IS NOT NULL">>))/binary, ") AS v">>};
        list when Parent =:= <<>> ->
            {<<"aiv_people_list">>, <<"SELECT 0 AS mode, v.* FROM (", (Mine(There))/binary, ") AS v">>};
        list ->
            In = <<"g.kind=$2 AND g.parent=$3">>,
            {<<"aiv_people_within">>, <<
                "SELECT 1 AS mode, v.* FROM (", (Walk(<<"records">>, <<In/binary, " AND h.has">>, In))/binary, ") AS v "
                "UNION ALL SELECT 2, v.* FROM (", (Walk(<<"grants">>, <<"g.person=t.person AND NOT h.has AND g.kind=$2", There/binary>>,
                                                       <<"g.person=w.person AND g.kind=$2", There/binary>>))/binary, ") AS v">>}
    end,
    %% Whether the person has a role above with which they read these records, and whether
    %% everybody may see the records above. Without that the list has nothing, and says nothing
    %% about how much there is.
    {Has, Least} = case Name of
        <<"aiv_people_within">> ->
            {<<" LEFT JOIN LATERAL (SELECT EXISTS (SELECT FROM ", Schema/binary, ".records AS a "
               "CROSS JOIN LATERAL pg_catalog.unnest(a.above || a.entity_key) AS e(entity) "
               "CROSS JOIN LATERAL (SELECT role FROM ", Schema/binary, ".grants WHERE entity_key=e.entity AND person=t.person LIMIT 1) AS o "
               "WHERE a.entity_key=$3 AND least(o.role, 2) >= $6::integer) AS has) AS h ON true">>, [max(1, people_height(maps:get(reads, K)))]};
        <<"aiv_people_public">> ->
            {<<" LEFT JOIN LATERAL (SELECT NOT EXISTS (SELECT FROM ", Schema/binary, ".records AS p JOIN ", Schema/binary,
               ".records AS a ON a.entity_key=ANY(p.above || p.entity_key) WHERE p.entity_key=$3 AND NOT a.shown) AS has) AS h ON true">>, []};
        _ -> {<<>>, []}
    end,
    {Self, Rows} = people_select(Live, Digest, <<Name/binary, (case Newest of true -> <<"_new">>; false -> <<>> end)/binary>>,
        <<", m.mode, m.ord, " ?PEOPLE_WHOLE>>,
        <<Has/binary, " LEFT JOIN LATERAL (", Source/binary, ") AS m ON true", (people_whole(Schema, <<>>))/binary,
          " ORDER BY m.ord", (case Newest of true -> <<" DESC">>; false -> <<>> end)/binary>>,
        [Number, case Parent of none -> <<>>; _ -> Parent end, From, Limit + 1 | Least]),
    people_position_known(Known),
    %% The role above came or went between two pages, and the places of one list mean nothing in
    %% the other one.
    case Rows of
        [[Now | _] | _] when Mode =/= 0, Now =/= nil, Now =/= Mode -> throw(aiv_position);
        _ -> ok
    end,
    {Page, Next} = people_page(Rows, Limit, fun([Own, Seq | _]) -> people_position(Seal, Bound, <<Own, Seq:64>>) end),
    Opened = people_opened(Live, Self, [{K, lists:nthtail(2, Row)} || [_, _, Entity | _] = Row <- Page, Entity =/= nil], Want),
    %% PostgreSQL chose the rows by columns that the host opens only now. A list of a person has
    %% nothing on which they have no role, also if everybody may see it.
    Records = [Record || #{role := Role} = Record <- Opened, people_reads(Record),
                         case What of public -> true; mine -> Role =:= owner; list -> Role =/= denied end],
    {Records, Next};
people_page(_, _, _, _, _, _, _, _) -> throw(aiv_invalid).

%% Whether this person may create a record of this kind in that one. Whoever owns their own only
%% has to see it.
people_under(#{owned := Most}, Above) when Most > 0 -> Above;
people_under(#{least := Least}, #{role := Role} = Above) ->
    gate_require(min(people_height(Role), 2) >= Least),
    Above.

%% A repetition is the same request with the same content.
people_again(#{<<"asked">> := Before}, [_ | Parts], Ask) ->
    gate_again(Before =:= seal_asked(case Parts of [Part] when is_binary(Part) -> Part; _ -> Parts end, Ask)).

%% A person in one record, and no name. In another record the same person is another one. Two
%% kinds can have a record with the same key, so the kind counts too.
people_ref(Seal, Ns, #{name := Kind}, Key, #{refers := Refers}) -> gate_ref(Seal, Ns, [Kind, Key], Refers).

%% Whoever sends a request again gets the receipt of the first time, also if the same one would be
%% refused now. PostgreSQL finds it by its id, because the number that they sent can still be the one
%% of the last version.
people_repeated(Live, Request, Id, View, Ask, Refusal) ->
    case people_receipt(Live, Request) of
        {#{<<"key">> := Key, <<"seen">> := Seen} = Then, Texts} ->
            people_again(Then, Texts, Ask),
            {people_done(Id, Key, Seen, View), replay};
        _ -> throw(Refusal)
    end.

%% A receipt uses the same range and the same closed people as the original request.
people_done(Id, Key, Seen, View) ->
    #{<<"commit">> => true, <<"id">> => Id, <<"key">> => Key, <<"version">> => people_number_seen(Seen, View)}.

%% Change one record: look at it, find out what it becomes, and store that if everything that
%% it rests on is still as it was. No lock waits for code of the program. If something has
%% changed in between, all of it happens again. `V` is the number that this person has seen, so a
%% change that they could not see is no reason to refuse theirs.
people_changes(K, Key, Id, V, Ask, Ns, Digest, Live, Tries) ->
    people_clock_scope(fun() -> people_attempt(K, Key, Id, V, Ask, Ns, Digest, Live, Tries) end).

people_attempt(#{name := Kind, operated := Operated} = K, Key, Id, V, Ask, Ns, Digest, {postgres, _, {_, Seal}} = Live, Tries) ->
    case Ask of
        {operation, Name, _} -> kind_ask(Kind, Name) =/= none orelse throw(aiv_invalid);
        %% The owner of a record that an operator has started stores its first value.
        {write, _} when V =:= 0 -> ok;
        _ -> Operated andalso throw(aiv_invalid)
    end,
    {Self, Found} = people_load(Live, Digest, lists:usort([{Kind, Key} | people_named(Ask, Kind)]), whole),
    #{role := Role} = Record = people_role_on(Found, {Kind, Key}),
    gate_require(people_writes(Record)),
    Request = gate_named(Seal, [<<"change">>, people_name(K, Key), maps:get(refers, Self), <<V:64>>, Id]),
    View = people_observed(people_view(K, Role), V),
    Again = fun(Refusal) -> people_repeated(Live, Request, Id, View, Ask, Refusal) end,
    try gate_fresh(V =:= people_version(Record)), people_changed(K, Record, Request, Ask, Ns, Self, Found, Digest, Live) of
        {1, Seen} -> {people_done(Id, Key, Seen, View), commit};
        {2, _} when Tries > 1 -> people_changes(K, Key, Id, V, Ask, Ns, Digest, Live, Tries - 1);
        %% Nothing is written, and that is known.
        {2, _} -> throw(aiv_changed);
        {3, Label} -> Again(try people_taken(Live, K, Label) catch throw:Taken -> Taken end);
        {0, _} -> throw(aiv_denied)
    catch throw:Refusal -> Again(Refusal) end.

%% What PostgreSQL answers to the next version of this record, with its counts, or with the digest of
%% its name if that is the answer.
people_changed(#{tag := Tag} = K, #{key := Key, version := Now, value := Old, role := Role, made := Made, entity := Entity, grant := {Upper, Grant}} = Record,
               Request, Ask, Ns, #{now := Time} = Self, Found, Digest, {postgres, _, {_, Seal}} = Live) ->
    Actor = people_ref(Seal, Ns, K, Key, Self),
    First = [Author, Created] = case Made of none -> [Actor, Time]; _ -> Made end,
    %% Whoever does not read a field sends the value without it.
    Hidden = people_hidden(K, Role),
    {Asked, Given} = case Ask of
        {write, Value} when is_map(Value) ->
            gate_require(map_size(maps:with(Hidden, Value)) =:= 0),
            {maps:merge(maps:with(Hidden, Old), Value), #{}};
        {change, Fields} ->
            gate_require(map_size(maps:with(Hidden, Fields)) =:= 0),
            {maps:merge(Old, Fields), #{}};
        {operation, Run, Input} ->
            Ctx = #{<<"role">> => people_word(Role), <<"actor">> => Actor, <<"author">> => Author,
                    <<"now">> => Time, <<"created">> => Created, <<"key">> => Key},
            people_run(K, Run, Ctx, Input, Old, Found, Digest, Live)
    end,
    Next = people_next(K, Old, people_former(K, Old, Asked), Time),
    ok = people_ended(K, Record, Next),
    Carried = people_carried(Seal, K, Record, Next),
    ok = people_fits(Hidden, people_merged(Carried), Next),
    Command = #{<<"id">> => Request, <<"key">> => Key, <<"version">> => Now, <<"value">> => Next},
    ok = people_vote(K, Command, Old),
    ok = people_stays(K, Now, Old, Next),
    Referred = people_refers(K, Old, Next, maps:merge(Found, Given), Digest, Live),
    Seen = people_counted(Record, Record#{version := Now + 1, value := Next}),
    _ = people_version(Record#{seen := Seen}),
    Bound = Command#{<<"actor">> => Actor, <<"kind">> => Tag, <<"made">> => First, <<"asked">> => Ask, <<"seen">> => Seen},
    Known = maps:merge(people_same(K, Record, Next), case Role of owner -> #{owner => people_me(Self)}; _ -> #{} end),
    {Keyed, Values, Rests} = people_laid(Live, Self, K, Record#{whole => people_name(K, Key), carried => Carried}, Known, Next, Ask),
    [Index, Entity, Revision, Frame] = seal_frame(Keyed, 0, Bound, seal_texts(Bound, Values)),
    Others = maps:remove({maps:get(name, K), Key}, people_dependencies(Given, Referred)),
    {Rest, Read} = people_rests(Others),
    #{above := Above, names := Names, shown := Before} = Record,
    {Parent, Shown} = {people_parent(Above), people_shown(K, Next)},
    Label = people_label(Seal, K, Parent, Next),
    %% The seal of the place covers what everybody may see. Most changes leave that alone.
    Line = case Shown of
        Before -> <<>>;
        _ -> people_line_seal(Seal, Entity, people_number(Seal, Tag), Parent, Above, Shown, people_name(K, Key), Names)
    end,
    Prior = people_first(K, Record, Seal, Rest, Read),
    {Lower, Limit} = people_window(K, Next, [Record | maps:values(Others)]),
    Done = people_checked(Live, Self, K, <<"write">>,
        [Entity, Upper, Grant, Index, Revision, Frame, Shown, Line, Label, Rest, Read | Rests], Prior, Lower, Limit),
    {Done, case Done of 3 -> Label; _ -> Seen end}.

%% Whoever does not read a field could find its length, by filling up the others until nothing more
%% fits. So what this person does not read counts with its rounded size, and there is room for all
%% that the host adds. The same holds for what nobody reads, because somebody is closed.
people_fits(Hidden, Carried, Value) ->
    case maps:merge(maps:with(Hidden, Value), Carried) of
        None when map_size(None) =:= 0 -> ok;
        Unread ->
            [Own, Rest] = [iolist_size(json:encode(Part)) || Part <- [maps:without(Hidden, Value), Unread]],
            gate_require(Own + seal_rounded(Rest) =< ?MAX_FRAME - 2048)
    end.

%% A record never leaves the one in which it lies, and one that is about the person behind a field as
%% a whole stays about them.
people_stays(#{within := Within, whom := Whom}, V, Old, Next) ->
    Within =:= none orelse (true = V > 0),
    [gate_require(maps:get(Field, Next) =:= maps:get(Field, Old))
     || V > 0, Field <- [Own || {Own, _} <- [Within]] ++ [Own || {named, Own, _} <- [Whom]]],
    ok.

%% What was about the person behind a field does not stay when that field names somebody else. If the
%% value is the same as before, it is the one about the former person.
people_former(_, Old, Next) when map_size(Old) =:= 0 -> Next;
people_former(#{about := About}, Old, Next) ->
    Other = fun(By) -> maps:get(By, Old, null) =/= maps:get(By, Next, null) end,
    maps:map(fun(Field, Value) ->
        case About of
            #{Field := {named, By, _}} -> case Other(By) andalso maps:get(Field, Old, null) =:= Value of true -> null; false -> Value end;
            _ -> Value
        end
    end, Next).

%% What the last version has about somebody who is closed, by the holder. Whoever changes the record does
%% not see it and can say nothing about it, and if the erasure is undone it has to be there. So the host
%% opens it for this and for nobody, and it goes on under the same key, also if somebody else owns the
%% record by now. It ends if the change gives the field a value, which is about somebody else then, or
%% if the field that says whom it is about names somebody else.
people_carried(Seal, #{about := About}, #{value := Old, frame := Frame, parts := Parts, holders := Holders}, Next) ->
    case [Holder || Holder := {ends, _} <- Holders] of
        [] -> #{};
        Closed ->
            Stays = fun(Field, _) ->
                maps:get(Field, Next, null) =:= null andalso case About of
                    #{Field := {named, By, _}} -> maps:get(By, Old, null) =:= maps:get(By, Next, null);
                    _ -> true
                end
            end,
            Opened = try open_parts(seal_carries(Seal#{holders => Holders}), 0, Frame, Parts, fun(Own, _) -> Own -- Closed =:= [] andalso Own =/= [] end)
                     catch error:_ -> people_damaged(<<"ledger">>, Frame) end,
            #{Holder => maps:filter(Stays, json:decode(Json)) || {[Holder], _, <<_:16/binary, Json/binary>>} <- Opened}
    end;
people_carried(_, _, _, _) -> #{}.

people_merged(Carried) -> lists:foldl(fun maps:merge/2, #{}, maps:values(Carried)).

%% Whose key goes over which fields of a new version. The answer has the seal with these keys, the
%% fields of each part by their holders, and what this rests on when PostgreSQL stores it: who has to
%% own which record, and the row of `keys` of everybody who has a part. `Known` has whoever is known
%% without a question.
%%
%% If the request says something that the version does not store, nothing tells about whom that was.
%% So whoever sent it and everybody whom the record is about, before the change or after it, has a
%% part then, also an empty one. The digest of the request needs the salt of each, and nobody can
%% test a guess about it any more once one of them is erased.
people_laid({postgres, Pool, {Schema, Seal}}, Self, #{about := About}, Record, Known, Next, Ask) ->
    Wishes = #{Whose => people_wish(Whose, Record, Next) || Whose <- maps:values(About), Whose =/= nobody, not is_map_key(Whose, Known)},
    {Found, Rows} = people_wished(fun(Name, Sql, Params) -> people_query(Pool, Name, Sql, Params) end, Schema, Seal, lists:usort(maps:values(Wishes))),
    All = maps:merge(Known, #{Whose => map_get(Wish, Found) || Whose := Wish <- Wishes}),
    Carried = #{[Holder] => Own || Holder := Own <- maps:get(carried, Record, #{}), map_size(Own) > 0},
    Values = people_parts(fun(Field) -> case map_get(Field, About) of nobody -> nobody; Whose -> map_get(Whose, All) end end,
                          maps:without(maps:keys(people_merged(Carried)), Next)),
    {Me, _} = Own = people_me(Self),
    Keys = maps:merge(maps:get(holders, Record, #{}), maps:from_list([Own | [Holder || _ := {_, _} = Holder <- All]])),
    Empty = #{[Holder] => #{} || people_unstored(Ask, Next), Holder := Opens <- Keys, Opens =/= erased},
    Parts = maps:merge(maps:merge(Empty, Values), Carried),
    Stored = maps:merge(maps:put(Me, maps:get(row, Self), maps:get(stored, Record, #{})), Rows),
    Owns = [{Entity, Owner} || {owner, Entity} := {<<2, Owner:16/binary>>, _} <- Found],
    Held = [{Holder, Row} || [Holder] <- maps:keys(Parts), #{Holder := Row} <- [Stored]],
    {seal_carries(Seal#{holders => Keys}), lists:sort(maps:to_list(Parts)),
     [[Entity || {Entity, _} <- Owns], [Owner || {_, Owner} <- Owns], [Holder || {Holder, _} <- Held], [Row || {_, Row} <- Held]]}.

%% Whether a request says something that this version does not store. Nobody can say what the program
%% does with the input of an operation.
people_unstored({operation, _, Input}, _) -> Input =/= none;
people_unstored({input, Input}, _) -> Input =/= none;
people_unstored({_, Said}, Next) -> maps:with(maps:keys(Said), Next) =/= Said.

%% While a record names the same person, the last version says who that is. So nobody looks for a
%% row, and it still holds after the record of that person got another type and was left behind.
people_same(#{about := About}, #{value := Old, parts := Parts, holders := Holders}, Next) ->
    #{Whose => {Holder, map_get(Holder, Holders)}
      || {[Holder], Names, _} <- Parts, Field <- Names, Whose <- [map_get(Field, About)],
         case Whose of itself -> true; {named, By, _} -> map_get(By, Old) =:= map_get(By, Next); _ -> false end};
people_same(_, _, _) -> #{}.

%% The fields of each part. `Of` says for a field whose it is: `nobody`, a holder with their key, or
%% none if nobody owns the record any more. What is about somebody who is closed or erased, or whom
%% nobody can name, says nothing, and that is about nobody.
people_parts(Of, Value) ->
    maps:fold(fun(Field, One, Values) ->
        Holders = case Of(Field) of
            nobody -> [];
            {Holder, {Number, _}} when is_integer(Number) -> [Holder];
            _ -> gate_require(One =:= null), []
        end,
        Values#{Holders => (maps:get(Holders, Values, #{}))#{Field => One}}
    end, #{}, Value).

%% What an answer of the forms asks of PostgreSQL for this version of a record: who owns a record, or
%% the row of one that stands for a person.
people_wish(owner, #{entity := Entity}, _) -> {owner, Entity};
people_wish({above, Up}, #{above := Above}, _) -> {owner, lists:nth(Up, lists:reverse(Above))};
people_wish(itself, #{whole := Whole}, _) -> {stands, crypto:hash(sha256, Whole)};
people_wish({named, Field, Kind}, _, Value) -> {stands, crypto:hash(sha256, people_name(kind(Kind), map_get(Field, Value)))}.

%% The holder with their key for each wish, or none if nobody owns the record, in one question, and the
%% row of `keys` of each holder. A row that is missing or does not open stops whoever asks.
people_wished(_, _, _, []) -> {#{}, #{}};
people_wished(Ask, Schema, #{people := Own} = Seal, Wishes) ->
    #{rows := Rows} = Ask(<<"aiv_people_holders">>, <<
        "SELECT g.person, g.kind, g.parent, g.sealed, coalesce(p.holder, k.holder), coalesce(p.sealed, k.sealed) "
        "FROM ROWS FROM (pg_catalog.unnest($1::bytea[]), pg_catalog.unnest($2::bytea[])) WITH ORDINALITY AS x(entity, name, n) "
        "LEFT JOIN LATERAL (SELECT person, kind, parent, sealed, ", ?PEOPLE_HOLDER, " FROM ", Schema/binary,
        ".grants WHERE entity_key=x.entity AND role=3 LIMIT 1) AS g ON true "
        "LEFT JOIN LATERAL (SELECT holder, sealed FROM ", Schema/binary, ".keys WHERE holder=g.holder LIMIT 1) AS p ON true "
        "LEFT JOIN LATERAL (SELECT holder, sealed FROM ", Schema/binary,
        ".keys WHERE name=x.name AND pg_catalog.octet_length(name)=32 LIMIT 1) AS k ON true ORDER BY x.n"
    >>, [[case Wish of {owner, Entity} -> Entity; _ -> <<>> end || Wish <- Wishes],
         [case Wish of {stands, Whole} -> people_stands(Seal, Whole); _ -> <<>> end || Wish <- Wishes]]),
    Opened = fun(Holder, Row) -> case Row of nil -> closed; _ -> seal_kept(Own, Holder, Row) end end,
    {maps:from_list(lists:zipwith(fun
        ({owner, _} = Wish, [nil | _]) -> {Wish, none};
        ({owner, Entity} = Wish, [Person, Kind, Parent, Grant, Holder, Row]) ->
            case people_role_open(Seal, [Entity, Person, 3, Kind, Parent], Grant) of
                <<Whole/binary>> -> Entity = seal_index(Seal, <<"entity">>, Whole);
                error -> people_damaged(<<"grants">>, [Entity, Person])
            end,
            case Opened(Holder, Row) of
                closed -> people_damaged(<<"keys">>, [seal_person(Person)]);
                Keys -> {Wish, {Holder, seal_opens(Keys)}}
            end;
        ({stands, Whole} = Wish, [_, _, _, _, Holder, Row]) ->
            Keys = Opened(Holder, Row),
            %% No seal covers the digest that has found the row, so the row says which record it is.
            case Keys =/= closed andalso seal_says(Keys) of
                Whole -> {Wish, {Holder, seal_opens(Keys)}};
                _ -> people_lost(<<"keys WHERE name='\\x", (binary:encode_hex(people_stands(Seal, Whole), lowercase))/binary, "'">>)
            end
    end, Wishes, Rows)), #{Holder => Row || [_, _, _, _, <<_/binary>> = Holder, Row] <- Rows}}.

%% Every key that a new value names for the first time. The record is there, and this person
%% gets it. A missing one and one that is not for them are the same refusal.
people_refers(#{shape := Shape}, Old, Next, Found, Digest, Live) ->
    Before = case map_size(Old) of 0 -> []; _ -> kind_keys(Shape, Old) end,
    New = lists:usort(kind_keys(Shape, Next)) -- Before,
    maps:with(New, people_all(New, Found, Digest, Live, none)).

%% These records, from what was read before and from one more statement.
people_all(Names, Found, Digest, Live, Want) ->
    All = case [Name || Name <- lists:usort(Names), not is_map_key(Name, Found)] of
        [] -> Found;
        Missing -> {_, More} = people_load(Live, Digest, Missing, Want), maps:merge(Found, More)
    end,
    [people_current(All, Name) || Name <- Names],
    All.

%% The records that a request names, which the host has to look at in any case.
people_named({operation, Name, Input}, Kind) -> people_sent(Kind, Name, Input);
people_named({input, Input}, Kind) -> people_sent(Kind, <<"create">>, Input);
people_named({value, Value}, Kind) ->
    #{shape := Shape} = kind(Kind),
    kind_keys(Shape, Value);
people_named(_, _) -> [].

people_sent(Kind, Name, Input) ->
    case kind_ask(Kind, Name) of
        {none, _, _} when Input =:= none -> [];
        {Shape, _, _} when Shape =/= none, is_map(Input) -> kind_keys(Shape, Input);
        _ -> throw(aiv_invalid)
    end.

%% The keys in a value, each with its kind. A value of another shape has none here, and the
%% decoder refuses it later.
kind_keys({key, Kind}, Key) when is_binary(Key) ->
    try match = web_key(Key), [{Kind, Key}] catch error:_ -> throw(aiv_invalid) end;
kind_keys({nullable, Shape}, Value) when Value =/= null -> kind_keys(Shape, Value);
kind_keys({list, Shape}, Values) when is_list(Values) -> lists:append([kind_keys(Shape, Value) || Value <- Values]);
kind_keys({record, _, _, Fields}, Value) when is_map(Value) ->
    lists:append([kind_keys(Shape, One) || {Name, Shape} <- Fields, #{Name := One} <- [Value]]);
kind_keys(_, _) -> [].

%% Run an operation of the program with the records that it asks for. The host gives a record
%% only if this person gets it.
people_run(#{name := Kind, shape := Shape}, Name, Ctx, Input, Old, Found, Digest, Live) ->
    {Sent, Loads, _} = kind_ask(Kind, Name),
    Values = [{Sent, Input} || Sent =/= none] ++ [{Shape, Old} || Old =/= none],
    {Loaded, Given} = people_given(Loads, #{input => Input, old => Old}, Values, [], #{}, Found, Digest, Live),
    Result = people_alone(fun() ->
        Before = case Old of none -> none; _ -> decode_record(Shape, Old) end,
        case kind_run(Kind, Name, Ctx, Input, Before, [people_decoded(One) || One <- Loaded]) of
            {ok, Next} -> {ok, web_encode(Shape, Next)};
            {error, Why} -> {error, Why}
        end
    end),
    case Result of
        {ok, Next} -> {Next, Given};
        {error, nil} -> throw(aiv_rejected);
        {error, Why} when is_binary(Why) -> throw({aiv_rejected, Why});
        invalid -> throw(aiv_invalid);
        failed -> error(operation_failed)
    end.

%% Whether an operation takes these values now, for a button that has all of them. The answer is
%% the one of the operation itself. Without everything that it asks for there is none: another
%% record, who asks and who made the record, and when. Then the button stays, and so it does if
%% the operation fails.
people_suits(Kind, Name, Input, #{role := Role, whole := Value, key := Key, now := Time}) ->
    {_, Loads, Asks} = kind_ask(Kind, Name),
    Loads =/= [] orelse Asks -- [<<"actor">>, <<"author">>, <<"created">>] =/= Asks orelse begin
        Ctx = #{<<"role">> => people_word(Role), <<"now">> => Time, <<"key">> => Key},
        false =/= people_alone(fun() ->
            case kind_run(Kind, Name, Ctx, Input, decode_record(maps:get(shape, kind(Kind)), Value), []) of {ok, _} -> true; _ -> false end
        end)
    end.

people_decoded({one, #{kind := Kind, value := Value}}) -> decode_record(maps:get(shape, kind(Kind)), Value);
people_decoded({all, Kind, Records}) ->
    Shape = maps:get(shape, kind(Kind)),
    #{{key, Key} => {ok, decode_record(Shape, Value)} || #{key := Key, value := Value} <- Records}.

%% One statement for everything that is known by name now, and then the next step.
people_given([], _, _, Loaded, Given, _, _, _) -> {Loaded, Given};
people_given(Loads, Places, Values, Loaded, Given, Found, Digest, Live) ->
    {Now, Later} = people_ready(Loads, length(Loaded)),
    Wanted = [case Load of
        {one, Kind, Place, Field} ->
            From = case Place of At when is_integer(At) -> {one, #{value := Own}} = lists:nth(At, Loaded), Own; _ -> maps:get(Place, Places) end,
            case From of #{Field := Key} when is_binary(Key) -> {Load, [{Kind, Key}]}; _ -> throw(aiv_invalid) end;
        {all, Kind} -> {Load, [Name || {Own, _} = Name <- lists:usort(lists:append([kind_keys(Shape, Value) || {Shape, Value} <- Values])), Own =:= Kind]}
    end || Load <- Now],
    %% A Dict that comes later gets at least what is named by now, so one statement has that too.
    Ahead = [Name || {all, Kind} <- Later, {Own, _} = Name <- lists:append([kind_keys(Shape, Value) || {Shape, Value} <- Values]), Own =:= Kind],
    All = people_all(lists:append([Names || {_, Names} <- Wanted]) ++ Ahead, Found, Digest, Live, whole),
    New = [case Load of
        {one, _, _, _} -> {one, maps:get(hd(Names), All)};
        {all, Kind} -> {all, Kind, [maps:get(Name, All) || Name <- Names]}
    end || {Load, Names} <- Wanted],
    Records = lists:append([case One of {one, Record} -> [Record]; {all, _, Many} -> Many end || One <- New]),
    Next = maps:merge(Given, #{{Kind, Key} => Record || #{kind := Kind, key := Key} = Record <- Records}),
    map_size(Next) =< ?PEOPLE_GIVEN orelse throw({aiv_many, map_size(Next)}),
    More = [{maps:get(shape, kind(Kind)), Value} || #{kind := Kind, value := Value} <- Records],
    people_given(Later, Places, Values ++ More, Loaded ++ New, Next, All, Digest, Live).

%% The next loads that need none of the others. A Dict has what stands anywhere before it.
people_ready([First | Rest], Done) ->
    Ready = fun({one, _, Place, _}) -> not is_integer(Place) orelse Place =< Done; (_) -> false end,
    {More, Later} = case First of {all, _} -> {[], Rest}; _ -> lists:splitwith(Ready, Rest) end,
    {[First | More], Later}.

%% What the change rests on: the records that the operation was given, each as it was read.
people_dependencies(Given, Others) ->
    Timed = maps:filter(fun(_, R) -> is_map_key(elapsed, R) orelse is_map_key(until, R) end, Others),
    All = maps:merge(Given, Timed),
    map_size(All) =< ?PEOPLE_GIVEN orelse throw({aiv_many, map_size(All)}),
    All.

people_rests(Given) ->
    lists:unzip([{Entity, maps:get(stored_revision, Record, Version)}
                 || #{entity := Entity, version := Version} = Record <- maps:values(Given)]).

people_word(owner) -> <<"Owner">>;
people_word(editor) -> <<"Editor">>;
people_word(member) -> <<"Member">>.

people_vote(#{name := Kind, shape := Shape}, Command, Previous) ->
    gate_voted(vote(Command, Previous, fun(Input) ->
        typed_invoke(Input, Shape, fun(Key, Next, Prior) -> kind_vote(Kind, Key, Next, Prior) end)
    end)).

%% The program works alone, with the limits of a rule.
people_alone(Fun) ->
    {Pid, Ref} = spawn_opt(fun() ->
        exit({done, try Fun() catch throw:bad_record -> invalid; _:_ -> failed end})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {done, Result}} -> Result;
        {'DOWN', Ref, process, Pid, _} -> failed
    after 1000 ->
        exit(Pid, kill),
        receive {'DOWN', Ref, process, Pid, _} -> failed end
    end.

%% A new record: of a person, or in a record where the person writes. An accepted request keeps
%% its receipt, also when the same one would be refused now.
people_create(#{owned := 0, within := none}, _, _, _, _, _, _) -> throw(aiv_denied);
people_create(K, Id, Ask, Ns, Digest, Live, Tries) ->
    people_clock_scope(fun() -> people_creation(K, Id, Ask, Ns, Digest, Live, Tries) end).

people_creation(#{name := Kind, created := Built} = K, Id, Ask, Ns, Digest, {postgres, _, {_, Seal}} = Live, Tries) ->
    Built =:= (element(1, Ask) =:= input) orelse throw(aiv_invalid),
    {#{refers := Refers} = Self, Found} = people_load(Live, Digest, lists:usort(people_named(Ask, Kind)), whole),
    Request = gate_named(Seal, [<<"create">>, maps:get(tag, K), Refers, Id]),
    Again = fun(Refusal) -> people_repeated(Live, Request, Id, people_view(K, owner), Ask, Refusal) end,
    try people_made(K, Id, Ask, Ns, Self, Found, Request, Digest, Live) of
        {1, Command} -> {receipt(Command), commit};
        {2, _} when Tries > 1 -> people_create(K, Id, Ask, Ns, Digest, Live, Tries - 1);
        {2, _} -> throw(aiv_changed);
        {3, Label} -> Again(try people_taken(Live, K, Label) catch throw:Taken -> Taken end);
        {4, _} -> Again({aiv_rejected, <<"full">>});
        {0, _} -> Again(aiv_denied)
    catch throw:Refusal -> Again(Refusal) end.

people_made(#{tag := Tag, within := Within, owned := Most} = K, Id, Ask, Ns, #{refers := Refers, person := Person, now := Time} = Self,
            Found, Request, Digest, {postgres, _, {_, Seal}} = Live) ->
    <<Made:16/binary, _/binary>> = seal_index(Seal, <<"made">>, [Tag, Refers, Id]),
    Key = binary:encode_hex(Made, lowercase),
    Actor = people_ref(Seal, Ns, K, Key, Self),
    {Built, Given} = case Ask of
        {value, Own} -> {Own, #{}};
        {input, Input} ->
            Role = case Most of 0 -> <<"Editor">>; _ -> <<"Owner">> end,
            Ctx = #{<<"role">> => Role, <<"actor">> => Actor, <<"author">> => Actor,
                    <<"now">> => Time, <<"created">> => Time, <<"key">> => Key},
            people_run(K, <<"create">>, Ctx, Input, none, Found, Digest, Live)
    end,
    Value = people_next(K, #{}, Built, Time),
    Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => 0},
    ok = people_vote(K, Command#{<<"value">> => Value}, #{}),
    All = people_all(kind_keys(maps:get(shape, K), Value), maps:merge(Found, Given), Digest, Live, none),
    {Parent, Above, Names, {Upper, Grant}, Clear} = case Within of
        none -> {<<>>, [], [], {<<>>, <<>>}, true};
        {In, Kind} ->
            #{entity := Outer, above := Line, names := Whole, grant := Right} = Around =
                people_under(K, maps:get({Kind, maps:get(In, Value)}, All)),
            {Outer, Line ++ [Outer], Whole ++ [people_name(kind(Kind), maps:get(key, Around))],
             case Most of 0 -> Right; _ -> {<<>>, <<>>} end, maps:get(clear, Around) andalso maps:get(shown, Around)}
    end,
    New = #{kind => maps:get(name, K), clear => Clear, version => 1, value => Value},
    Bound = Command#{<<"id">> := Request, <<"value">> => Value, <<"actor">> => Actor, <<"kind">> => Tag,
                     <<"made">> => [Actor, Time], <<"asked">> => Ask, <<"seen">> => people_counted(New#{version := 0, seen => [0, 0, 0, 0]}, New)},
    {Number, Name, Entity} = {people_number(Seal, Tag), people_name(K, Key), people_entity(Seal, K, Key)},
    {Known, Row} = people_standing(Seal, K, Name),
    {Keyed, Values, Rests} = people_laid(Live, Self, K, #{above => Above}, Known#{owner => people_me(Self)}, Value, Ask),
    [Index, Entity, 1, Frame] = seal_frame(Keyed, 0, Bound, seal_texts(Bound, Values)),
    Dependencies = people_dependencies(Given, All),
    {Rest, Seen} = people_rests(Dependencies),
    {Lower, Limit} = people_window(K, Value, maps:values(Dependencies)),
    {Shown, Label} = {people_shown(K, Value), people_label(Seal, K, Parent, Value)},
    Done = people_checked(Live, Self, K, <<"create_record">>,
        [Entity, Number, Parent, Above, people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Name, Names),
         Shown, Label, Upper, Grant, Index, Frame, Rest, Seen,
         people_role_seal(Seal, [Entity, Person, 3, Number, Parent], Name)
         | people_change(Seal, Name, Entity, Person, Person, 3)] ++ Rests ++ Row, none, Lower, Limit),
    {Done, case Done of 3 -> Label; _ -> Command end}.

people_me(#{person := Person, opens := Opens}) -> {seal_person(Person), Opens}.

%% If a new record stands for a person: the holder with their key, and the row of `keys` that
%% PostgreSQL stores together with the record.
people_standing(_, #{stands := false}, _) -> {#{}, [<<>>, <<>>, <<>>]};
people_standing(Seal, _, Whole) ->
    {Holder, Keys} = {seal_standing(), seal_stands(Seal, crypto:hash(sha256, Whole))},
    {#{itself => {Holder, seal_opens(Keys)}}, [Holder | people_held(Seal, Holder, Keys)]}.

%% PostgreSQL has refused a name because another record has it. That column stands outside every
%% seal, so the value of the other record has to say the same. If it does not, somebody has
%% changed the table: nobody hears that the name is taken, and the operator reads which row it is.
people_taken({postgres, Pool, {Schema, Seal}}, K, Label) ->
    Rows = case Label of
        <<>> -> [];
        _ ->
            #{rows := Others} = people_query(Pool, <<"aiv_people_taken">>, <<
                "SELECT r.entity_key, r.parent, l.* FROM ", Schema/binary, ".records AS r CROSS JOIN LATERAL (SELECT "
                ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS l "
                "WHERE r.name=$1 AND pg_catalog.octet_length(r.name)=32"
            >>, [Label]),
            Others
    end,
    Keyed = people_frames(fun(Name, Sql, Params) -> people_query(Pool, Name, Sql, Params) end, Schema, Seal, [Frame || [_, _ | Frame] <- Rows]),
    Holds = fun([_, Parent | Frame]) ->
        try
            {#{<<"value">> := Value}, [_ | Parts]} = pg_auth_frame(Keyed, Frame),
            %% If the name went with somebody, no value says it any more. It is taken as long as the
            %% column has it, and that is no damage.
            people_label(Seal, K, Parent, Value) =:= Label
                orelse lists:any(fun({_, Names, erased}) -> lists:member(maps:get(key, K), Names); (_) -> false end, Parts)
        catch _:_ -> false end
    end,
    case [Entity || [Entity | _] = Row <- Rows, not Holds(Row)] of
        [] -> throw({aiv_rejected, <<"taken">>});
        [Entity | _] -> people_damaged(<<"records">>, [Entity])
    end.

%% The version that a request has left, with its texts. Without a row there is nothing in it. The
%% caller has looked at the rights. It compares the digest of the request, for which it takes the salts
%% of all parts, also of somebody who is closed, and gives nothing else of them to anybody.
people_receipt({postgres, Pool, {Schema, Seal}}, Request) ->
    Ask = fun(Of, Sql, Given) -> people_query(Pool, Of, Sql, Given) end,
    case Ask(<<"aiv_people_receipt">>, <<
        "SELECT " ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE request_id=$1"
    >>, [seal_index(Seal, <<"request">>, Request)]) of
        #{rows := []} -> {#{}, []};
        #{rows := [Row]} -> pg_auth_frame(seal_carries(people_frames(Ask, Schema, Seal, [Row])), Row)
    end.

%% Whether the token belongs to somebody, after a refusal that does not say it.
people_knows(Digest, Db) ->
    try people_select(people_timed(Db), Digest, <<"aiv_people_who">>, <<>>, <<>>, []) of _ -> true
    catch throw:aiv_denied -> false end.

people_shares(#{share := none}, _) -> false;
people_shares(#{share := Least}, Role) -> people_height(Role) >= people_height(Least).

%% A change of a role, and when it was. PostgreSQL stores that time and no other one. It is the one
%% of this computer, in microseconds since 2000, because PostgreSQL keeps a time so.
people_change(Seal, Whole, Entity, Actor, Person, Role) ->
    At = erlang:system_time(microsecond) - 946684800000000,
    [seal_row(Seal, <<"history">>, people_change_bound(<<At:64>>, Entity, Person, Role, Actor), Whole), At].

people_change_bound(At, Entity, Person, Role, Actor) -> [At, Entity, Person, <<Role:64>>, Actor].

%% Every function takes what this service was built for and the exact row of the
%% token that it opened. A row that changed since then stops the call.
people_call({postgres, Pool, {Schema, #{proof := Proof} = Seal}}, #{token := Token, sealed := Sealed},
            #{least := Least, share := Share, owned := Owned} = K, Function, Params) ->
    Rules = iolist_to_binary(lists:join($\s, [integer_to_binary(people_upper(Seal, K)), integer_to_binary(Least),
                                              atom_to_binary(Share), integer_to_binary(Owned)])),
    All = [Proof, gate_digest(), Rules, Token, Sealed | Params],
    Places = lists:join($,, [[$$, integer_to_binary(N)] || N <- lists:seq(1, length(All))]),
    #{rows := [[Done]]} = people_query(Pool, <<"aiv_people_", Function/binary>>, iolist_to_binary(
        [<<"SELECT ">>, Schema, $., Function, $(, Places, $)]), All),
    Done.

%% A change may have to store an expiry first. Both writes use the same connection
%% and token. Only after the last write holds its locks does the host ask for the
%% time again. Neither bound leaves the host.
people_checked(Live, Self, K, Function, Params, none, none, none) ->
    people_call(Live, Self, K, Function, Params);
people_checked({postgres, {Pool, Deadline}, Storage}, Self, K, Function, Params, First, Lower, Upper) ->
    try pg_transaction(Pool, fun(Conn) ->
        Live = {postgres, Conn, Storage},
        case First of
            none -> ok;
            {FirstK, FirstParams} -> people_stored(people_call(Live, Self, FirstK, <<"write">>, FirstParams))
        end,
        people_stored(people_call(Live, Self, K, Function, Params)),
        people_checked_time(Conn, Lower, Upper)
    end, [{timeout, people_left(Deadline)}]) of
        {ok, ok} -> 1
    catch
        throw:{people_not_stored, Done} -> Done;
        throw:aiv_database_clock -> error(aiv_database_clock)
    end.

%% A refusal rolls back the transaction even when the first write succeeded.
people_stored(1) -> ok;
people_stored(Done) -> throw({people_not_stored, Done}).

%% Always sample anew inside the transaction, including for an operator command.
%% Throw here so pg_transaction rolls back before the caller reports the failure.
people_clock_read(Conn) ->
    Before = people_clock_before(),
    #{rows := [[At]]} = pg_cached(Conn, <<"aiv_people_time">>,
        <<"SELECT (extract(epoch FROM pg_catalog.clock_timestamp())*1000000)::bigint">>, []),
    try people_clock_value(Before, At)
    catch error:aiv_database_clock -> throw(aiv_database_clock) end.

people_checked_time(Conn, Lower, Upper) ->
    Time = people_clock_read(Conn),
    case (Lower =:= none orelse Time >= Lower) andalso (Upper =:= none orelse Time < Upper) of
        true -> ok;
        false -> throw({people_not_stored, 2})
    end.

%% The operator requests one page of a kind. No person lends a token to the rule.
%% Only an acknowledged commit gives the cursor for the next page.
people_expire(Name, Kind, After, Limit) ->
    seal_admin(fun() ->
        seal_rows(fun() ->
            From = list_to_integer(After),
            Size = list_to_integer(Limit),
            true = From >= 0 andalso From < (1 bsl 63) andalso Size > 0 andalso Size =< ?PEOPLE_GIVEN,
            #{deadline := {_, _, _, _}} = K = kind(list_to_binary(Kind)),
            ok = people_clock_start(),
            try pg_migrate(pg_namespace(Name), fun(Conn, Ns, Schema) ->
                people_expire_page(Conn, Ns, Schema, K, From, Size)
            end)
            catch
                throw:aiv_database_clock -> throw({aiv_refused, database_clock});
                throw:{people_not_stored, 2} -> throw({aiv_refused, database_clock})
            end
        end)
    end).

%% The namespace lock of pg_migrate keeps operators from changing the policy.
%% Ordinary requests can run. Check the last sealed activation and the exact
%% form of this kind without walking the history. In a closed service the forms
%% that were active before still say what has ended.
people_expire_policy(Conn, Schema, Seal, Number, #{tag := Tag, least := Least, share := Share, owned := Owned} = K) ->
    #{rows := [Row]} = pg_query(Conn, <<
        "SELECT ", (pg_contract_fields())/binary, ", grant_epoch, grant_digest, people FROM ", Schema/binary, ".contract WHERE singleton"
    >>, []),
    #{rows := Last} = pg_query(Conn, <<
        "SELECT epoch, pg_catalog.timestamptz_send(at), sealed FROM ", Schema/binary, ".activations ORDER BY epoch DESC LIMIT 1"
    >>, []),
    #{rows := Forms} = pg_query(Conn, <<
        "SELECT parent, lowest, share, owned, said, sealed FROM ", Schema/binary, ".kinds WHERE kind=$1"
    >>, [Number]),
    try
        Digest = gate_digest(),
        {_, [Epoch, Active, <<"rows">>]} = pg_check_binding(Seal, <<"read committed">>, Row),
        true = is_integer(Epoch) andalso Epoch > 0,
        [[Epoch, _, _] = Activation] = Last,
        #{<<"digest">> := Active} = activation_read(activation_text(Seal, Activation)),
        Digest = case Active of <<>> -> people_closed(Conn, Schema, Seal, Epoch - 1); _ -> Active end,
        Parent = people_upper(Seal, K),
        Given = atom_to_binary(Share),
        Said = people_says(Seal, K),
        Typed = people_typed(K),
        [[Parent, Least, Given, Owned, Said, Sealed]] = Forms,
        {Tag, Typed} = people_unseal(Seal, <<"kind">>, [<<Number:64>>], Sealed),
        ok
    catch error:_ -> throw({aiv_refused, policy}) end.

%% The digest of the forms before the service was closed. Every number has its row.
people_closed(Conn, Schema, Seal, Epoch) when Epoch > 0 ->
    #{rows := [Row]} = pg_query(Conn, <<
        "SELECT epoch, pg_catalog.timestamptz_send(at), sealed FROM ", Schema/binary, ".activations WHERE epoch=$1"
    >>, [Epoch]),
    case activation_read(activation_text(Seal, Row)) of
        #{<<"digest">> := <<>>} -> people_closed(Conn, Schema, Seal, Epoch - 1);
        #{<<"digest">> := Digest} -> Digest
    end.

%% The kinds that have another deadline than in the forms that were active last. `ended` counts the
%% records whose end somebody can have read already although nobody has stored it: other forms would
%% put them back into the state before. `waiting` counts those whose time is still to come and would
%% not count any more.
people_ends(Conn, Schema, Seal) ->
    Was = #{Name => {Field, From, Ends, To}
        || <<"access/", Line/binary>> <- activation_lines(Conn, Schema, Seal), [Name, Said] <- [binary:split(Line, <<" deadline.at=">>)],
           [Field, From, Ends, To] <- [binary:split(Said, [<<".">>, <<",">>], [global])]},
    #{rows := [[Now]]} = pg_query(Conn, <<"SELECT pg_catalog.floor(extract(epoch FROM pg_catalog.clock_timestamp()))::bigint">>, []),
    [begin
        {Ended, Waiting} = people_ends(Conn, Schema, Seal, K, Before, Now),
        #{name => Name, ended => Ended, waiting => Waiting}
     end || Name <- kinds(), #{Name := Before} <- [Was], #{deadline := Is} = K <- [kind(Name)], Is =/= Before].

people_ends(Conn, Schema, Seal, #{tag := Tag} = K, Before, Now) ->
    people_walk(Conn, 16, {<<
        "l.* FROM ", Schema/binary, ".records AS r CROSS JOIN LATERAL (SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
        ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS l WHERE r.kind=$1"
    >>, [people_number(Seal, Tag)]}, fun(Rows, Known) ->
        Keyed = (people_batch(Conn, Schema, Seal))(Rows),
        lists:foldl(fun(Row, {Ended, Waiting} = Same) ->
            %% Nobody gets a record that does not open, and the audit names it.
            try pg_auth_frame(Keyed, Row) of
                {#{<<"value">> := Value}, _} ->
                    case people_until(#{deadline => Before}, Value) of
                        none -> Same;
                        At when At =< Now -> {Ended + 1, Waiting};
                        At -> case people_until(K, Value) of At -> Same; _ -> {Ended, Waiting + 1} end
                    end
            catch _:_ -> Same end
        end, Known, Rows)
    end, {0, 0}).

%% The same while the Kit holds the lock of an activation. Nobody reads an end after this.
people_ends_told(Name, Pid) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        {ok, {ends, Ends}} = pg_transaction(pg_connect("AIV_ADMIN_DATABASE_URL"), fun(Conn) ->
            pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY">>, []),
            people_format(Conn, Ns, list_to_integer(Pid)),
            {Schema, Seal} = pg_storage(Conn, Ns),
            {ends, people_ends(Conn, Schema, Seal)}
        end, [{timeout, infinity}]),
        json:encode(Ends)
    end).

people_expire_page(Conn, Ns, Schema, #{tag := Tag} = K, From, Size) ->
    pg_query(Conn, <<"LOCK TABLE ONLY ", Schema/binary, ".contract, ONLY ", Schema/binary, ".ledger IN ACCESS SHARE MODE">>, []),
    ok = pg_audit(Conn, Ns),
    {Schema, Seal} = pg_storage(Conn, Ns),
    Number = people_number(Seal, Tag),
    ok = people_expire_policy(Conn, Schema, Seal, Number, K),
    _ = people_clock_read(Conn),
    #{rows := Rows} = pg_query(Conn, <<
        "SELECT seq, entity_key FROM ", Schema/binary, ".records WHERE kind=$1 AND seq>$2 ORDER BY seq LIMIT $3"
    >>, [Number, From, Size + 1]),
    Positions = [Seq || [Seq, _] <- Rows],
    case Positions =:= lists:usort(Positions) of false -> throw({aiv_refused, unreadable}); true -> ok end,
    {Page, Next} = people_page(Rows, Size, fun hd/1),
    %% Use the same signed prefix, lock class and order as the service. Only
    %% read the latest versions after waiting, in fresh READ COMMITTED snapshots.
    Locks = lists:usort(lists:map(fun([_, <<Lock:32/signed, _:28/binary>>]) -> Lock end, Page)),
    #{num_rows := Taken} = pg_query(Conn, <<
        "SELECT pg_catalog.pg_advisory_xact_lock(1095325202, n) FROM pg_catalog.unnest($1::integer[]) AS item(n) ORDER BY n"
    >>, [Locks]),
    Taken = length(Locks),
    Now = people_clock_read(Conn),
    Count = lists:sum([people_expire_one(Conn, Schema, Seal, K, Number, Row, Now) || Row <- Page]),
    ok = people_checked_time(Conn, Now, none),
    #{checked => length(Page), expired => Count, next => Next}.

%% Open one latest frame at a time. Check its record, identity and fields
%% before asking exactly the same rule as a read or a change.
people_expire_one(Conn, Schema, Seal, K, Number, [Seq, Entity], Now) ->
    #{rows := Rows} = pg_cached(Conn, <<"aiv_expire_head">>, <<
        "SELECT m.name, " ?PEOPLE_WHOLE " FROM (SELECT entity_key AS entity, name FROM ", Schema/binary,
        ".records WHERE entity_key=$1 AND kind=$2 AND seq=$3) AS m CROSS JOIN (SELECT NULL::bytea AS person) AS t",
        (people_whole(Schema, <<>>))/binary
    >>, [Entity, Number, Seq]),
    try
        [[Name | Row]] = Rows,
        {[#{entity := Entity, key := Key} = Head], _} = people_record(Seal, #{now => Now}, K, Row, #{}),
        Entity = people_entity(Seal, K, Key),
        people_expire_head(Seal, K, Name, Head)
    of
        #{elapsed := _} = Record ->
            [_, Entity, _, _] = Params = people_expiry_frame(Seal, K, Record),
            #{num_rows := 1} = pg_cached(Conn, <<"aiv_expire_write">>, <<
                "INSERT INTO ", Schema/binary, ".ledger(" ?AIV_COLUMNS ") " ?AIV_VALUES
            >>, Params),
            1;
        #{overdue := _} -> throw({aiv_refused, deadline_refused});
        _ -> 0
    catch
        error:_ -> throw({aiv_refused, unreadable})
    end.

%% A root that the operator started may have no value yet. An operation with
%% input can leave a salt for its caller even on a kind about nobody. Only
%% a repeat needs that part. Refuse any personal part that names a field.
people_expire_head(_, #{within := none}, <<>>, #{version := 0, shown := false}) -> none;
people_expire_head(Seal, #{shape := {record, _, _, Typed}} = K, Name, #{frame := Frame, shown := Shown, above := Above} = Head) ->
    Wanted = fun([], _) -> true; ([_], []) -> false; (_, _) -> error(seal) end,
    {#{<<"value">> := Old}, [_, Fields]} = open_frame(Seal, 0, Frame, Wanted),
    true = is_binary(Fields),
    Later = #{Field => null || {Field, {nullable, _}} <- Typed},
    Value = maps:merge(Later, Old),
    Shown = people_shown(K, Value),
    Name = people_label(Seal, K, people_parent(Above), Value),
    people_effective(K, Head#{value => Value}).

people_page([[nil | _]], _, _) -> {[], null};
people_page(Rows, Limit, Position) when length(Rows) > Limit ->
    {Page, [_]} = lists:split(Limit, Rows),
    {Page, Position(lists:last(Page))};
people_page(Rows, _, _) -> {Rows, null}.

%% The rows whose seal does not open, each as the condition that finds it. They
%% give no right. The service login cannot read the history of the grants.
-define(PEOPLE_NAMED, 100).
people_verify(Conn, {Schema, Seal}) ->
    lists:append([people_unread(Conn, Schema, Table, Seal) || Table <- [<<"kinds">>, <<"records">>, <<"keys">>, <<"tokens">>, <<"grants">>]])
        ++ people_nobodies(Conn, Schema, Seal)
        ++ people_said(Conn, Schema, Seal, all, fun({[Entity | _] = Row, Is, Wanted, _}, Bad) ->
            %% A row that does not open is named already.
            Bad ++ [<<(people_where(<<"records">>, [Entity]))/binary, " · Its name or whether everybody may see it is not what its last version says."/utf8>>
                    || Is =/= Wanted, people_line(Seal, Row) =/= invalid]
        end, []).

%% What PostgreSQL knows about a record from its value: whether everybody may see it, and the
%% digest of its name. The last version says both again. Only some kinds have either. `Only` has the
%% numbers of some kinds, or is {records, Entities}.
people_said(Conn, Schema, Seal, Only, Visit, Acc) ->
    Kinds = #{Number => K || Kind <- kinds(), #{tag := Tag} = K <- [kind(Kind)], Number <- [people_number(Seal, Tag)],
              case is_list(Only) of true -> lists:member(Number, Only); false -> people_says(Seal, K) =/= <<>> end},
    {More, Params} = case Only of {records, Entities} -> {<<" AND r.entity_key=ANY($1::bytea[])">>, [Entities]}; _ -> {<<>>, []} end,
    Walk = fun() -> people_walk(Conn, 16, {iolist_to_binary([
        "r.entity_key, r.kind, r.parent, r.above, r.shown, r.sealed, r.name, l.* FROM ", Schema, ".records AS r CROSS JOIN LATERAL (SELECT "
        ?AIV_COLUMNS " FROM ", Schema, ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS l WHERE r.kind IN (",
        lists:join($,, [integer_to_binary(Number) || Number <- maps:keys(Kinds)]), ")", More
    ]), Params}, fun(Rows, Known) ->
        %% A record that is about somebody who is closed as a whole is not there. It can come back, so the
        %% table goes on saying what it says.
        Keyed = seal_carries(people_frames(people_asks(Conn), Schema, Seal, [lists:nthtail(7, Row) || Row <- Rows])),
        lists:foldl(fun([Entity, Number, Parent, Above, Shown, Sealed, Name | Frame], Now) ->
            K = maps:get(Number, Kinds),
            #{key := Field, says := When} = K,
            case try pg_auth_frame(Keyed, Frame) catch _:_ -> invalid end of
                %% One that does not open is named with the rows of the ledger.
                invalid -> Now;
                {#{<<"key">> := Key, <<"value">> := Value}, [_ | Parts]} ->
                    %% If a part of somebody who is erased is still there, so is what the table has from it,
                    %% and the end of that erasure takes both (erase.hrl).
                    case [One || {_, Fields, erased} <- Parts, One <- Fields, One =:= Field orelse is_map_key(One, When)] of
                        [] -> Visit({[Entity, Number, Parent, Above, Shown, Sealed], {Shown, Name},
                                     {people_shown(K, Value), people_label(Seal, K, Parent, Value)}, <<(maps:get(name, K))/binary, "/", Key/binary>>}, Now);
                        _ -> Now
                    end
            end
        end, Known, Rows)
    end, Acc) end,
    case map_size(Kinds) of 0 -> Acc; _ -> Walk() end.

%% Set the table right where the last version says something else.
people_correct(Conn, Schema, Seal, Only) ->
    people_said(Conn, Schema, Seal, Only, fun
        ({_, Same, Same, _}, done) -> done;
        ({[Entity, Number, Parent, Above, Was, Sealed] = Row, _, {Shown, Name}, _}, done) ->
            Line = case Shown of
                Was -> Sealed;
                _ -> {Whole, Names} = people_line(Seal, Row), people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Whole, Names)
            end,
            pg_cached(Conn, <<"aiv_correct">>, <<"UPDATE ", Schema/binary, ".records SET name=$2, shown=$3, sealed=$4 WHERE entity_key=$1">>, [Entity, Name, Shown, Line]),
            done
    end, done).

%% A preview has its own snapshot and must reopen the contract. During
%% activation the caller has already checked it under AccessExclusiveLock.
%% Reading it again on this connection would block the caller.
people_format(Conn, Ns, preview) -> pg_audit(Conn, Ns);
people_format(Conn, Ns, Pid) ->
    Check = <<"contract_storage_format_", (integer_to_binary(aiv_storage_format()))/binary, "_check">>,
    #{rows := [[true]]} = pg_query(Conn, <<
        "SELECT EXISTS (SELECT FROM pg_catalog.pg_constraint k "
        "JOIN pg_catalog.pg_class c ON c.oid=k.conrelid "
        "JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace "
        "JOIN pg_catalog.pg_locks l ON l.relation=c.oid "
        "JOIN pg_catalog.pg_stat_activity a ON a.pid=l.pid AND a.datid=l.database "
        "WHERE n.nspname::text=$1 AND c.relname='contract' AND c.relkind='r' "
        "AND k.conname::text=$2 AND k.contype='c' AND k.convalidated "
        "AND l.locktype='relation' AND l.granted AND l.mode='AccessExclusiveLock' "
        "AND l.pid=$3 AND a.datname=pg_catalog.current_database() AND a.usename=SESSION_USER)"
    >>, [pg_schema(Ns), Check, Pid]),
    ok.

%% Records about which the proposed forms say something different.
people_corrected(Name, Numbers, Caller) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Only = [list_to_integer(Number) || Number <- string:lexemes(Numbers, ",")],
        {ok, {told, All}} = pg_transaction(pg_connect("AIV_ADMIN_DATABASE_URL"), fun(Conn) ->
            pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY">>, []),
            people_format(Conn, Ns, Caller),
            {_, Seal} = pg_storage(Conn, Ns),
            people_said(Conn, pg_schema(Ns), Seal, Only, fun
                ({_, Same, Same, _}, Told) -> Told;
                ({[Entity, Number, Parent, Above, Was, _] = Row, _, {Shown, Digest}, Key}, {told, Told}) ->
                    %% Only the host makes the seal of the place, which covers `shown`.
                    Line = case Shown of
                        Was -> <<>>;
                        _ -> {Whole, Names} = people_line(Seal, Row), people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Whole, Names)
                    end,
                    Hex = fun binary:encode_hex/1,
                    {told, [#{entity => Hex(Entity), kind => Number, shown => Shown, name => Hex(Digest), sealed => Hex(Line), key => Key} | Told]}
            end, {told, []})
        end, [{timeout, infinity}]),
        json:encode(All)
    end).

people_unread(Conn, Schema, Table, Seal) ->
    people_walk(Conn, 1000, people_rows(Schema, Table, Table),
        fun(Rows, Bad) -> Bad ++ [people_where(Table, Row) || Row <- Rows, people_open(Table, Seal, Row) =:= invalid] end, []).

%% Tokens and roles that open, of a number that has no row in `keys`. Nobody can say whose they
%% are, so they give no right.
people_nobodies(Conn, Schema, Seal) ->
    lists:append([people_walk(Conn, 1000, <<
        (people_columns(Table))/binary, " FROM ", Schema/binary, ".", Table/binary, " AS g WHERE NOT EXISTS (SELECT FROM ", Schema/binary,
        ".keys AS k WHERE k.holder='\\x02'::bytea || g.person)"
    >>, fun(Rows, Bad) ->
        Bad ++ [<<(people_where(Table, Row))/binary, " · The row of this person in keys is gone."/utf8>> || Row <- Rows, people_open(Table, Seal, Row) =/= invalid]
    end, []) || Table <- [<<"tokens">>, <<"grants">>]]).

%% Only a record that does not open stops the walk over the records. Name it then, and say if that is
%% because nobody has the row of a person whom it is about.
people_unread_records(Conn, Schema, Seals) ->
    people_walk(Conn, 16, <<?AIV_COLUMNS " FROM ", Schema/binary, ".ledger">>, fun(Rows, Bad) ->
        Keyed = [pg_seal(Seal, Rows) || Seal <- Seals],
        Bad ++ [<<(people_where(<<"ledger">>, Row))/binary, (people_unheld(Keyed, Row))/binary>> || Row <- Rows, not lists:any(fun(Seal) ->
            try pg_auth_frame(Seal, Row) of _ -> true catch _:_ -> false end
        end, Keyed)]
    end, []).

people_unheld(Seals, [Request, Entity, Revision, Frame]) ->
    Lost = [Holder || #{holders := All} = Seal <- Seals,
                      {Parts, _} <- [try open_head(Seal, 0, [Request, Entity, Revision, byte_size(Frame), Frame]) catch _:_ -> {[], none} end],
                      {[Holder], _, _} <- Parts, not is_map_key(Holder, All)],
    case Lost of
        [] -> <<>>;
        [Holder | _] -> <<" · It is about somebody whose row in keys is gone or does not open: "/utf8, (people_where(<<"keys">>, [Holder]))/binary>>
    end.

%% The questions of an operator go over their connection.
people_asks(Conn) -> fun(Name, Sql, Params) -> pg_cached(Conn, Name, Sql, Params) end.

%% What opens the versions of a batch: the keys of the service and of everybody whom they are about, also
%% if somebody is closed. Whoever looks at every version or seals it again needs that, and nobody reads it.
people_batch(Conn, Schema, Seal) -> fun(Rows) -> seal_carries(people_frames(people_asks(Conn), Schema, Seal, Rows)) end.

%% The same after a leak, with the keys of before and with the new ones. By then `keys` has the new
%% ones already, and `former` has those from before.
people_both(Conn, Schema, Old, New) ->
    [fun(Rows) -> seal_carries(people_keyed(people_asks(Conn), <<Schema/binary, Table/binary>>, Seal, people_heads([Old, New], Rows))) end
     || {Table, Seal} <- [{<<".former">>, Old}, {<<".keys">>, New}]].

%% ---- another answer about whom something is ----

%% Seal the versions again that lie under a former answer. Every other row stays as it is. A program
%% with the former forms would go on writing versions under those, so the service is closed until an
%% operator activates the new ones. The answer is how many versions it was, and the number of the
%% contract from here on. If values would go, `Expect` has to say how many.
people_answers(Conn, Ns, Schema, Expect) ->
    pg_query(Conn, <<
        "LOCK TABLE ", Schema/binary, ".contract, ", Schema/binary, ".keys, ", Schema/binary, ".ledger",
        (iolist_to_binary(people_tables(Schema)))/binary, " IN ACCESS EXCLUSIVE MODE"
    >>, []),
    pg_audit(Conn, Ns),
    {_, Seal} = pg_storage(Conn, Ns),
    pg_contract(Conn, Schema, Seal, <<"read committed">>),
    Others = people_others(Conn, Schema, Seal),
    map_size(Others) > 0 orelse throw({aiv_refused, same_answers}),
    %% One kind can name another one that has stood for nobody until now.
    [people_stand(Conn, Schema, Seal, K) || Name <- kinds(), #{stands := true} = K <- [kind(Name)]],
    #{values := Values} = Gone = people_emptied(Conn, Schema, Seal, Others),
    Values =:= 0 orelse Values =:= Expect orelse throw({aiv_refused, {empties, Gone}}),
    Numbers = people_history(Conn, Schema, Others),
    Count = people_records(Conn, Schema, [people_batch(Conn, Schema, Seal)], [], fun() ->
        pg_convert(Conn, Schema, fun(Batch) -> people_answer(Conn, Schema, Seal, Others, Batch) end)
    end),
    people_correct(Conn, Schema, Seal, Numbers),
    [#{num_rows := 1} = pg_query(Conn, <<"UPDATE ", Schema/binary, ".kinds SET sealed=$2 WHERE kind=$1">>,
        [Number, people_seal(Seal, <<"kind">>, [<<Number:64>>], Tag, <<Type/binary, "\n\n", Answers/binary>>)])
     || Tag := {#{answers := Answers}, Number, Type, _} <- Others],
    #{rows := [[Epoch]]} = pg_query(Conn, <<
        "UPDATE ", Schema/binary, ".contract SET grant_epoch=grant_epoch+1, grant_digest='' WHERE singleton RETURNING grant_epoch"
    >>, []),
    ok = activation_store(Conn, Schema, Seal, Epoch, #{<<"digest">> => <<>>}),
    #{rows => Count, epoch => Epoch, emptied => Values}.

%% The kinds whose versions lie under another answer than the one of these forms, by their tags: the
%% kind, its number, the lines of its type and the former answer of each field that has another one now.
people_others(Conn, Schema, Seal) ->
    #{rows := Rows} = pg_query(Conn, <<"SELECT kind, sealed FROM ", Schema/binary, ".kinds">>, []),
    Own = #{people_number(Seal, Tag) => K || Name <- kinds(), #{tag := Tag} = K <- [kind(Name)]},
    maps:from_list([{map_get(tag, K), {K, Number, Type, maps:from_list([{Field, Former} || [Field, Former, _] <- Fields])}}
        || [Number, Sealed] <- Rows, #{Number := #{answers := Is} = K} <- [Own], {_, Text} <- [people_unseal(Seal, <<"kind">>, [<<Number:64>>], Sealed)],
           [Type, Was] <- [binary:split(Text, <<"\n\n">>)], Fields <- [people_answered(people_lines(Was), people_lines(Is))], Fields =/= []]).

%% The cursors over every version of these kinds. The answer is the numbers of the kinds.
people_history(Conn, Schema, Others) ->
    Numbers = [Number || _ := {_, Number, _, _} <- Others],
    pg_sized_cursor(Conn, <<?AIV_COLUMNS>>, <<?AIV_SIZE>>, <<
        "(SELECT l.* FROM ", Schema/binary, ".ledger AS l JOIN ", Schema/binary, ".records AS r ON r.entity_key=l.entity_key WHERE r.kind=ANY($1::bigint[])) AS h"
    >>, [Numbers]),
    Numbers.

%% The values that these answers would put under the key of somebody who is closed or erased, and that are
%% not about them now. Nobody gets such a value after that, and it goes for good. It stood in no review of
%% that erasure, so an operator has to say that it may. `owners` has the records whose owner that is and to
%% which a command gives another one: then these values are about the new owner.
people_emptied(Conn, Schema, Seal, Others) ->
    case map_size(Others) > 0 andalso erase_somebody(Conn, Schema, Seal) of
        false -> #{values => 0, fields => [], owners => []};
        true ->
            _ = people_history(Conn, Schema, Others),
            {_, {Fields, Owners}} = people_records(Conn, Schema, [people_batch(Conn, Schema, Seal)], [], fun() ->
                pg_sized(Conn, fun(Rows, All) ->
                    {_, Whom, Plans} = people_planned(Conn, Schema, Seal, Others, Rows),
                    lists:foldl(fun people_emptied/2, All, [{Kind, Entity, Field, Wish}
                        || {Plan, Filled} <- Plans, {Kind, Entity, Field, Former} <- Filled, Wish <- [map_get(Field, Plan)],
                           {Holder, Opens} <- [Whom(Wish)], Holder =/= Former, not people_there(Opens)])
                end, {#{}, #{}})
            end),
            #{values => lists:sum([Versions || _ := {_, Versions} <- Fields]), owners => people_ownable(Conn, Schema, Seal, maps:keys(Owners)),
              fields => [[Kind, Field, map_size(Records), Versions] || {Kind, Field} := {Records, Versions} <- maps:iterator(Fields, ordered)]}
    end.

people_emptied({Kind, Entity, Field, Wish}, {Fields, Owners}) ->
    {Records, Versions} = maps:get({Kind, Field}, Fields, {#{}, 0}),
    {Fields#{{Kind, Field} => {Records#{Entity => true}, Versions + 1}}, case Wish of {owner, Above} -> Owners#{Above => true}; _ -> Owners end}.

%% Of these records the ones that an operator starts and gives to somebody, as KIND=KEY.
people_ownable(Conn, Schema, Seal, Entities) ->
    #{rows := Rows} = pg_query(Conn, <<"SELECT ", (people_columns(<<"records">>))/binary, " FROM ", Schema/binary, ".records WHERE entity_key=ANY($1::bytea[])">>,
        [lists:sublist(Entities, ?PEOPLE_NAMED)]),
    lists:sort([<<Kind/binary, "=", Key/binary>> || Row <- Rows, {Whole, _} <- [people_line(Seal, Row)], {Kind, Key} <- [erase_named(Whole)],
                                                    Name <- kinds(), Name =:= Kind, #{within := none, owned := 0} <- [kind(Name)]]).

%% A row of `keys` for each record of this kind that has none.
people_stand(Conn, Schema, Seal, #{tag := Tag}) ->
    people_walk(Conn, 500, <<
        (people_columns(<<"records">>))/binary, " FROM ", Schema/binary, ".records WHERE kind=", (integer_to_binary(people_number(Seal, Tag)))/binary
    >>, fun(Rows, ok) ->
        Whole = [crypto:hash(sha256, Name) || Row <- Rows, {Name, _} <- [people_line(Seal, Row)]],
        New = [begin Holder = seal_standing(), [Holder | people_held(Seal, Holder, seal_stands(Seal, One))] end || One <- Whole],
        pg_cached(Conn, <<"aiv_stand">>, <<
            "INSERT INTO ", Schema/binary, ".keys (holder, mark, sealed, name) SELECT x.a, ''::bytea, x.b, x.c FROM ROWS FROM ("
            "unnest($1::bytea[]),unnest($2::bytea[]),unnest($3::bytea[])) AS x(a,b,c) ON CONFLICT DO NOTHING"
        >>, [[lists:nth(N, One) || One <- New] || N <- [1, 2, 3]]),
        ok
    end, ok).

%% The versions of a batch under the answers of now. The digest of the request goes, because it was made
%% with other salts: whoever repeats that request is refused.
people_answer(Conn, Schema, Seal, Others, Rows) ->
    {From, Whom, Plans} = people_planned(Conn, Schema, Seal, Others, Rows),
    Holders = maps:from_list([Holder || {Plan, _} <- Plans, _ := One <- Plan, {<<_/binary>>, _} = Holder <- [Whom(One)]]),
    ByRequest = maps:from_list(lists:zip([Request || [Request | _] <- Rows], [Plan || {Plan, _} <- Plans])),
    {From, seal_carries(Seal#{holders => Holders}), fun(#{<<"value">> := Value} = Command, _) ->
        Plan = map_get(hd(seal_metadata(Seal, Command)), ByRequest),
        Of = fun(Field) -> case Whom(map_get(Field, Plan)) of {Holder, {ends, Own}} -> {Holder, Own}; One -> One end end,
        %% Nothing is left of whoever is erased, also where it lay under another key.
        Left = maps:map(fun(Field, One) -> case Of(Field) of {_, erased} -> null; _ -> One end end, Value),
        seal_told(seal_texts(Command#{<<"asked">> := crypto:strong_rand_bytes(32)}, lists:sort(maps:to_list(people_parts(Of, Left)))))
    end}.

%% Whom each field of these versions is about with the answers of now. A field whose answer is the same
%% stays with the person whom it was about then, also if somebody else owns the record by now. A field
%% with another answer goes to whoever has that answer in the same version already, or else to whoever has
%% it now. Whoever is erased has no answer there: the end of the erasure takes their part out, and it
%% has to be the same before that and after it.
%%
%% The answer is what opens the versions, what gives the holder of a plan with their key (seal_opens/1),
%% and for each version the plan of each field and the filled fields that have another answer, with whom
%% each one was about.
people_planned(Conn, Schema, Seal, Others, Rows) ->
    Ask = people_asks(Conn),
    #{holders := Known} = Keyed = people_frames(Ask, Schema, Seal, Rows),
    From = seal_carries(Keyed),
    #{rows := Lines} = Ask(<<"aiv_above">>, <<"SELECT entity_key, above FROM ", Schema/binary, ".records WHERE entity_key=ANY($1::bytea[])">>,
        [lists:usort([Entity || [_, Entity | _] <- Rows])]),
    Above = maps:from_list([{Entity, Line} || [Entity, Line] <- Lines]),
    Plans = [begin
        {#{<<"kind">> := Tag, <<"key">> := Key, <<"value">> := Value}, _} = pg_auth_frame(From, Row),
        {#{name := Kind, about := About} = K, _, _, Was} = map_get(Tag, Others),
        {_, _, _, Parts} = people_head(Seal, K, Key, Row),
        Whose = #{Field => Holder || {[Holder], Names, _} <- Parts, Field <- Names},
        %% Who had an answer in this version, by the fields whose answer stays.
        Then = #{map_get(Field, About) => {holder, Holder} || Field := Holder <- Whose, not is_map_key(Field, Was), map_get(Holder, Known) =/= erased},
        Record = #{entity => Entity, above => map_get(Entity, Above), whole => people_name(K, Key)},
        {#{Field => case {map_get(Field, About), Was, Whose} of
            {_, _, #{Field := Holder}} when not is_map_key(Field, Was) -> {holder, Holder};
            {_, _, _} when not is_map_key(Field, Was) -> nobody;
            {nobody, _, _} -> nobody;
            {Is, _, _} -> maps:get(Is, Then, people_wish(Is, Record, Value))
        end || Field := _ <- Value}, [{Kind, Entity, Field, maps:get(Field, Whose, nobody)} || Field := One <- Value, One =/= null, is_map_key(Field, Was)]}
    end || [_, Entity | _] = Row <- Rows],
    {Wished, _} = people_wished(Ask, Schema, Seal, lists:usort([Wish || {Plan, _} <- Plans, _ := {Sort, _} = Wish <- Plan, Sort =/= holder])),
    Missing = [Entity || {owner, Entity} := none <- Wished],
    %% Without its owner nobody can say whom the field is about. That is damage, unless the last one is erased.
    [throw({aiv_unreadable, [<<(people_where(<<"grants">>, [Entity]))/binary, " AND role=3">>]}) || Entity <- Missing -- erase_owned(Conn, Schema, Seal, Missing)],
    Found = #{Wish => case One of none -> {none, erased}; _ -> One end || Wish := One <- Wished},
    {From, fun(nobody) -> nobody; ({holder, Holder}) -> {Holder, map_get(Holder, Known)}; (Wish) -> map_get(Wish, Found) end, Plans}.

people_records(Conn, Schema, Seals, [], Walk) ->
    try Walk()
    catch error:Reason:Stack ->
        case people_unread_records(Conn, Schema, Seals) of
            [] -> erlang:raise(error, Reason, Stack);
            Bad -> throw({aiv_unreadable, Bad})
        end
    end;
people_records(Conn, Schema, Seals, Bad, _) ->
    throw({aiv_unreadable, Bad ++ people_unread_records(Conn, Schema, Seals)}).

%% With another key every name has another digest. Only the active forms say which field it is, so
%% the kinds of other ones stay without names until somebody activates those.
people_rename(Conn, Schema, New) ->
    pg_query(Conn, <<"DROP TABLE ", Schema/binary, ".former">>, []),
    Says = [Said || Kind <- kinds(), Said <- [people_says(New, kind(Kind))], Said =/= <<>>],
    #{rows := Rows} = pg_query(Conn, <<"SELECT kind FROM ", Schema/binary, ".kinds WHERE said=ANY($1::bytea[])">>, [Says]),
    people_correct(Conn, Schema, New, [Number || [Number] <- Rows]).

people_walk(Conn, Size, {From, Params}, Visit, Acc) ->
    pg_query(Conn, <<"DECLARE aiv_people NO SCROLL CURSOR FOR SELECT ", From/binary>>, Params),
    people_fetch(Conn, <<"FETCH FORWARD ", (integer_to_binary(Size))/binary, " FROM aiv_people">>, Visit, Acc);
people_walk(Conn, Size, From, Visit, Acc) -> people_walk(Conn, Size, {From, []}, Visit, Acc).

people_fetch(Conn, Fetch, Visit, Acc) ->
    case pg_cached(Conn, <<"aiv_people">>, Fetch, []) of
        #{rows := Rows} when Rows =:= []; is_list(Acc), length(Acc) >= ?PEOPLE_NAMED ->
            pg_query(Conn, <<"CLOSE aiv_people">>, []),
            Acc;
        #{rows := Rows} -> people_fetch(Conn, Fetch, Visit, Visit(Rows, Acc))
    end.

people_columns(<<"kinds">>) -> <<"kind, parent, sealed">>;
people_columns(<<"records">>) -> <<"entity_key, kind, parent, above, shown, sealed">>;
people_columns(<<"keys">>) -> <<"holder, sealed, name">>;
people_columns(<<"tokens">>) -> <<"token, person, sealed">>;
people_columns(<<"grants">>) -> <<"entity_key, person, role, kind, parent, sealed">>;
people_columns(<<"grant_history">>) -> <<"at::text, entity_key, person, role, actor, pg_catalog.timestamptz_send(at), sealed">>.

%% The row of the service is opened by whoever reads the others.
people_rows(Schema, Kind, Table) ->
    <<(people_columns(Kind))/binary, " FROM ", Schema/binary, ".", Table/binary,
      (case Kind of <<"keys">> -> <<" WHERE pg_catalog.substr(holder, 1, 1) <> '\\x01'::bytea">>; _ -> <<>> end)/binary>>.

people_open(<<"kinds">>, Seal, [Number, _, Sealed]) ->
    people_unseal(Seal, <<"kind">>, [<<Number:64>>], Sealed);
people_open(<<"records">>, Seal, Row) -> people_line(Seal, Row);
%% A digest in the wrong row is damage too, so the name inside has to make the same one.
people_open(<<"keys">>, #{people := Own} = Seal, [Holder, Sealed, Index]) ->
    case seal_kept(Own, Holder, Sealed) of
        closed -> invalid;
        Keys -> case people_found(Seal, Holder, Keys) of Index -> Keys; _ -> invalid end
    end;
people_open(<<"tokens">>, Seal, [Token, Person, Sealed]) -> people_text(people_token_open(Seal, Token, Person, Sealed));
people_open(<<"grants">>, Seal, Row) -> people_text(people_role_open(Seal, lists:droplast(Row), lists:last(Row)));
people_open(<<"grant_history">>, Seal, [_, Entity, Person, Role, Actor, At, Sealed]) ->
    people_text(seal_row_open(Seal, <<"history">>, people_change_bound(At, Entity, Person, Role, Actor), Sealed)).

people_text(error) -> invalid;
people_text(Text) -> Text.

people_where(Table, Row) ->
    Names = case Table of
        <<"kinds">> -> [<<"kind">>];
        <<"records">> -> [<<"entity_key">>];
        <<"keys">> -> [<<"holder">>];
        <<"tokens">> -> [<<"token">>];
        <<"grants">> -> [<<"entity_key">>, <<"person">>];
        <<"grant_history">> -> [<<"at">>, <<"entity_key">>, <<"person">>];
        <<"ledger">> -> [<<"request_id">>]
    end,
    Tests = [[Name, <<"='">>, case Value of
                 _ when is_integer(Value) -> integer_to_binary(Value);
                 _ when Name =:= <<"at">> -> Value;
                 _ -> [<<"\\x">>, binary:encode_hex(Value, lowercase)]
             end, <<"'">>] || {Name, Value} <- lists:zip(Names, Row, trim)],
    iolist_to_binary([Table, <<" WHERE ">>, lists:join(<<" AND ">>, Tests)]).

%% The old keys made every index and every seal of these rows. Open each one with them
%% and seal it with the new ones. The caller holds all tables until its commit.
people_tables(Schema) ->
    [[<<", ">>, Schema, $., Table] || Table <- [<<"kinds">>, <<"records">>, <<"people">>, <<"tokens">>, <<"grants">>, <<"grant_history">>]].

people_rotate(Conn, Schema, Old, New) ->
    pg_query(Conn, <<"CREATE UNLOGGED TABLE ", Schema/binary, ".former (holder bytea PRIMARY KEY, sealed bytea NOT NULL)">>, []),
    pg_query(Conn, <<"INSERT INTO ", Schema/binary, ".former SELECT holder, sealed FROM ", Schema/binary, ".keys">>, []),
    Kinds = people_rekind(Conn, Schema, Old, New),
    Bad = lists:append([people_reseal(Conn, Schema, Kind, Table, Old, New) || {Kind, Table} <-
        [{<<"records">>, <<"records">>}, {<<"keys">>, <<"keys">>}, {<<"tokens">>, <<"tokens">>}, {<<"grants">>, <<"grants">>}
         | [{<<"grant_history">>, Part} || Part <- people_parted(Conn, Schema)]]]),
    pg_query(Conn, <<"DELETE FROM ", Schema/binary, ".people">>, []),
    %% A row of a person holds their number and a count, and no name.
    pg_query(Conn, <<
        "INSERT INTO ", Schema/binary, ".people (person, kind, owned) SELECT person, kind, pg_catalog.count(*)::integer FROM ",
        Schema/binary, ".grants WHERE role=3 GROUP BY person, kind"
    >>, []),
    Kinds ++ Bad.

%% The partitions of the history of the roles.
people_parted(Conn, Schema) ->
    #{rows := Parts} = pg_query(Conn, <<
        "SELECT c.relname FROM pg_catalog.pg_inherits i JOIN pg_catalog.pg_class c ON c.oid=i.inhrelid "
        "JOIN pg_catalog.pg_class h ON h.oid=i.inhparent JOIN pg_catalog.pg_namespace n ON n.oid=h.relnamespace "
        "WHERE n.nspname=$1 AND h.relname='grant_history' ORDER BY c.relname"
    >>, [Schema]),
    lists:append(Parts).

%% A service has few kinds, and the number of each comes from the key too.
people_rekind(Conn, Schema, Old, New) ->
    #{rows := Rows} = pg_query(Conn, <<"SELECT kind, parent, sealed, said FROM ", Schema/binary, ".kinds">>, []),
    Opened = [{Row, people_open(<<"kinds">>, Old, lists:droplast(Row))} || Row <- Rows],
    Numbers = #{Number => people_number(New, Tag) || {[Number | _], {Tag, _}} <- Opened},
    %% What these forms say, as it was and as it is now. Whatever an operator has not activated
    %% gets a digest that no forms have, so the next activation reads those records again.
    Says = #{{Tag, people_says(Old, K)} => people_says(New, K) || Kind <- kinds(), #{tag := Tag} = K <- [kind(Kind)]},
    Other = seal_index(New, <<"said">>, <<"other forms">>),
    [begin
        Next = maps:get(Number, Numbers),
        #{num_rows := 1} = pg_query(Conn, <<
            "UPDATE ", Schema/binary, ".kinds SET kind=$2, parent=$3, sealed=$4, said=$5 WHERE kind=$1"
        >>, [Number, Next, maps:get(Parent, Numbers, Parent), people_seal(New, <<"kind">>, [<<Next:64>>], Tag, Type), maps:get({Tag, Said}, Says, Other)])
    end || {[Number, Parent, _, Said], {Tag, Type}} <- Opened],
    [people_where(<<"kinds">>, Row) || {Row, invalid} <- Opened].

people_reseal(Conn, Schema, Kind, Table, Old, New) ->
    %% The old values that find a row, and the new ones. A partition of the history has
    %% no key, and no policy that would keep PostgreSQL from going straight to a place.
    {Place, Find, Set, Count} = case Kind of
        <<"keys">> -> {fun([Holder | _]) -> [Holder] end, <<"t.holder=x.a">>, <<"sealed=x.b, name=x.c">>, 3};
        <<"tokens">> -> {fun([Token | _]) -> [Token] end, <<"t.token=x.a">>, <<"token=x.b, sealed=x.c">>, 3};
        %% The names above one after the other, because an array cannot hold arrays of any length.
        <<"records">> -> {fun([Entity | _]) -> [Entity] end, <<"t.entity_key=x.a">>,
                          <<"entity_key=x.b, kind=x.f, parent=x.c, above=ARRAY(SELECT substr(x.d,i*32+1,32) "
                            "FROM generate_series(0,octet_length(x.d)/32-1) AS i ORDER BY i), sealed=x.e, name=''">>, 6};
        <<"grants">> -> {fun([Entity, Person | _]) -> [Entity, Person] end,
                         <<"t.entity_key=x.a AND t.person=x.b">>,
                         <<"entity_key=x.c, parent=x.d, sealed=x.e, kind=x.f">>, 6};
        <<"grant_history">> -> {none, <<"t.ctid=x.a::tid">>, <<"entity_key=x.b, sealed=x.c">>, 3}
    end,
    Letters = lists:sublist([<<"a">>, <<"b">>, <<"c">>, <<"d">>, <<"e">>, <<"f">>], Count),
    Types = [case {Place, N} of {none, 1} -> <<"text">>; {_, 6} -> <<"bigint">>; _ -> <<"bytea">> end || N <- lists:seq(1, Count)],
    Arrays = [[<<"unnest($">>, integer_to_binary(N), <<"::">>, Type, <<"[])">>] || {N, Type} <- lists:enumerate(Types)],
    Update = iolist_to_binary([<<"UPDATE ">>, Schema, $., Table, <<" AS t SET ">>, Set, <<" FROM ROWS FROM (">>,
        lists:join($,, Arrays), <<") AS x(">>, lists:join($,, Letters), <<") WHERE ">>, Find]),
    From = <<"ctid::text, ", (people_rows(Schema, Kind, Table))/binary>>,
    people_walk(Conn, 1000, From, fun(Rows, Bad) ->
        {Good, Unread} = lists:partition(fun({_, _, Open}) -> Open =/= invalid end,
            [{At, Row, people_open(Kind, Old, Row)} || [At | Row] <- Rows]),
        Places = case Kind of <<"grants">> -> people_places(Conn, Schema, New, [Whole || {_, _, Whole} <- Good]); _ -> #{} end,
        Next = [case Place of none -> [At]; _ -> Place(Row) end ++ people_renew(Kind, New, Row, Open, Places)
                || {At, Row, Open} <- Good],
        Size = length(Next),
        #{num_rows := Size} = pg_cached(Conn, <<"aiv_reseal">>, Update,
            [[lists:nth(N, Values) || Values <- Next] || N <- lists:seq(1, Count)]),
        Bad ++ [people_where(Kind, Row) || {_, Row, _} <- Unread]
    end, []).

%% Where the records of these roles lie. The records have their new names already.
people_places(Conn, Schema, New, Wholes) ->
    #{rows := Rows} = pg_cached(Conn, <<"aiv_places">>, <<
        "SELECT entity_key, parent FROM ", Schema/binary, ".records WHERE entity_key=ANY($1::bytea[])"
    >>, [lists:usort([seal_index(New, <<"entity">>, Whole) || Whole <- Wholes])]),
    maps:from_list([{Entity, Parent} || [Entity, Parent] <- Rows]).

people_renew(<<"records">>, New, [_, _, _, _, Shown, _], {Whole, Names}, _) ->
    [Entity | Above] = [seal_index(New, <<"entity">>, Name) || Name <- [Whole | Names]],
    {Parent, Number} = {people_parent(Above), people_kind_of(New, Whole)},
    [Entity, Parent, iolist_to_binary(Above), people_line_seal(New, Entity, Number, Parent, Above, Shown, Whole, Names), Number];
people_renew(<<"keys">>, New, [Holder | _], Keys, _) ->
    people_held(New, Holder, seal_beside(New, Keys));
people_renew(<<"tokens">>, New, [_, Person, _], Digest, _) ->
    Token = crypto:hash(sha256, people_token(New, Digest)),
    [Token, people_token_seal(New, Token, Person, Digest)];
people_renew(<<"grants">>, New, [_, Person, Role | _], Whole, Places) ->
    Entity = seal_index(New, <<"entity">>, Whole),
    {Number, Parent} = {people_kind_of(New, Whole), maps:get(Entity, Places, <<>>)},
    [Entity, Parent, people_role_seal(New, [Entity, Person, Role, Number, Parent], Whole), Number];
people_renew(<<"grant_history">>, New, [_, _, Person, Role, Actor, At, _], Whole, _) ->
    Entity = seal_index(New, <<"entity">>, Whole),
    [Entity, seal_row(New, <<"history">>, people_change_bound(At, Entity, Person, Role, Actor), Whole)].

people_kind_of(Seal, Whole) ->
    [Tag, _] = binary:split(Whole, <<0>>),
    people_number(Seal, Tag).

%% One line for each person whom the service knows, also without a token or a role, and until when
%% somebody who is closed can be taken back. A row that does not open has no name.
people_list(Name) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Schema = pg_schema(Ns),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok, ok} = pg_transaction(Pool, fun(Conn) ->
            pg_snapshot(Conn, Schema),
            pg_audit(Conn, Ns),
            {_, Seal} = pg_storage(Conn, Ns),
            _ = pg_contract(Conn, Schema, Seal, <<"repeatable read">>),
            %% The subquery makes the number, for the same reason as in people_row_of/3.
            people_walk(Conn, 500, <<
                "k.holder, k.sealed, (SELECT pg_catalog.count(*) FROM ", Schema/binary, ".grants AS o WHERE o.person=k.person AND o.role=3), "
                "(SELECT pg_catalog.count(*) FROM ", Schema/binary, ".tokens AS c WHERE c.person=k.person) "
                "FROM (SELECT holder, sealed, pg_catalog.substr(holder, 2) AS person FROM ", Schema/binary, ".keys OFFSET 0) AS k "
                "WHERE pg_catalog.substr(k.holder, 1, 1)='\\x02'::bytea"
            >>, fun(Rows, ok) -> file:write(standard_io, [people_told(Seal, Row) || Row <- Rows]) end, ok)
        end, [{timeout, infinity}]),
        <<>>
    end).

people_told(#{people := Own}, [Holder, Sealed, Owned, Tokens]) ->
    Line = #{<<"tokens">> => Tokens, <<"records">> => Owned},
    case seal_kept(Own, Holder, Sealed) of
        closed -> [encode_reply(Line#{<<"person">> => null}), $\n];
        Keys ->
            Told = Line#{<<"person">> => seal_says(Keys)},
            case seal_state(Keys) of
                open -> [encode_reply(Told), $\n];
                {ends, When} -> [encode_reply(Told#{<<"closed_until">> => erase_moment(When)}), $\n];
                {erased, _, _} -> []
            end
    end.
-else.
pg_requests(Pool, _) -> Pool.
people_verify(_, _) -> [].
people_records(_, _, _, [], Walk) -> Walk();
people_records(_, _, _, Bad, _) -> throw({aiv_unreadable, Bad}).
people_tables(_) -> [].
people_rotate(_, _, _, _) -> [].
people_rename(_, _, _) -> ok.
people_batch(_, _, Seal) -> Seal.
people_both(_, _, Old, New) -> [Old, New].
people_answers(_, _, _, _) -> throw({aiv_refused, same_answers}).
-endif.
