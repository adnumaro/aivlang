%% Erasing somebody from a store that never deletes. Only the commands of an operator come here. What is
%% about somebody lies under a key of their own (seal.hrl), so the erasure is one row of `keys`: without
%% the key nobody opens any of it, wherever it lies.
%%
%%   close   The row says from when on it ends, and the tokens go. To the service they are nobody. Others
%%           go on, and what they change keeps what it has about them (people_carried/4).
%%   undo    Until that moment the row can be again as it was.
%%   end     After it the row loses the key, the 16 bytes and the name, in one statement. Then a walk over
%%           the versions seals each one that has a part of theirs again without it, the other tables
%%           lose their number, and PostgreSQL writes `keys` anew, because its file still has the old rows.
%%
%% The row says where this stands if somebody stops the command. As long as it says that parts can be
%% left, the next run does everything after the statement again, and each step finds what is still there.
-ifdef(AIV_KINDS).

%% The versions that one transaction seals again, and how large they are together. A change of one of
%% these records waits for it.
-define(ERASE_ROWS, 200).
-define(ERASE_BYTES, 4194304).
%% The rows that go to PostgreSQL in one statement.
-define(ERASE_MANY, 10000).
%% What stands in grant_history in the place of everybody who is erased.
-define(ERASE_MARK, <<0:128>>).

erase_told(Fun) ->
    seal_admin(fun() ->
        json:encode(try Fun() catch
            throw:{aiv_refused, {Why, More}} -> #{refused => Why, more => More};
            throw:{aiv_refused, Why} -> #{refused => Why}
        end)
    end).

%% The clock of PostgreSQL alone says when it is, because an operator can run these commands anywhere.
erase_now(Conn) ->
    #{rows := [[Now]]} = pg_query(Conn, <<"SELECT pg_catalog.floor(extract(epoch FROM pg_catalog.clock_timestamp()))::bigint">>, []),
    Now.

%% An operator decides by the moment whether there is still time to undo something. The list beside the
%% backups has days.
erase_moment(At) -> list_to_binary(calendar:system_time_to_rfc3339(At, [{offset, "Z"}])).
erase_day(At) -> binary:part(erase_moment(At), 0, 10).

erase_from(Day) -> calendar:rfc3339_to_system_time(binary_to_list(<<Day/binary, "T00:00:00Z">>)).

erase_hex(Holder) -> binary:encode_hex(Holder, lowercase).

%% The keys of the namespace, once it is clear that its tables are the ones of the Kit.
erase_opened(Conn, Ns) ->
    pg_audit(Conn, Ns),
    {Schema, Seal} = pg_storage(Conn, Ns),
    _ = pg_contract(Conn, Schema, Seal, <<"read committed">>),
    Seal.

%% ---- whom the operator means ----

%% A name, or KIND=KEY for a record that stands for somebody. A name leads only to somebody who is there:
%% whoever is closed has another digest, and somebody else can have the name by now.
erase_meant(Conn, Schema, Seal, Whom) ->
    Found = case binary:split(Whom, <<"=">>) of
        [Name] -> erase_row(Conn, Schema, Seal, people_index(Seal, Name), Name);
        [Kind, Key] -> erase_record(Conn, Schema, Seal, Kind, Key)
    end,
    Found =/= none orelse throw({aiv_refused, nobody}),
    Found.

%% The holder with this digest, what the row holds and the row, if it says who that is.
erase_row(Conn, Schema, #{people := Own}, Index, Says) ->
    case pg_query(Conn, <<
        "SELECT holder, sealed FROM ", Schema/binary, ".keys WHERE name=$1 AND pg_catalog.octet_length(name)=32"
    >>, [Index]) of
        #{rows := []} -> none;
        #{rows := [[Holder, Row]]} ->
            Keys = seal_kept(Own, Holder, Row),
            Keys =/= closed andalso seal_says(Keys) =:= Says orelse throw({aiv_refused, {lost, people_where(<<"keys">>, [Holder])}}),
            {Holder, Keys, Row}
    end.

%% A record of today, or one from before its kind got another type. No form knows that one any more, and
%% other records can still name it.
erase_record(Conn, Schema, Seal, Kind, Key) ->
    Row = fun(Whole) ->
        Digest = crypto:hash(sha256, Whole),
        erase_row(Conn, Schema, Seal, people_stands(Seal, Digest), Digest)
    end,
    case [Found || Name <- kinds(), Name =:= Kind, Found <- [Row(people_name(kind(Name), Key))], Found =/= none] of
        [Found] -> Found;
        [] ->
            Before = people_walk(Conn, 1000, people_rows(Schema, <<"records">>, <<"records">>), fun(Rows, Names) ->
                Names ++ [Whole || One <- Rows, {Whole, _} <- [people_line(Seal, One)], {Own, Its} <- [erase_named(Whole)], Own =:= Kind, Its =:= Key]
            end, []),
            hd([Found || Whole <- Before, Found <- [Row(Whole)], Found =/= none] ++ [none])
    end.

%% The kind and the key of a record, from its whole name.
erase_named(Whole) ->
    [Tag, Key] = binary:split(Whole, <<0>>),
    {erase_kind(Tag), Key}.

erase_kind(Tag) -> hd(binary:split(Tag, <<" ">>)).

%% Everybody who is closed and had this name, or has this number.
erase_called(Conn, Schema, #{people := Own}, Whom) ->
    people_walk(Conn, 1000, people_rows(Schema, <<"keys">>, <<"keys">>), fun(Rows, All) ->
        All ++ [{Holder, Keys, Row} || [<<2, _/binary>> = Holder, Row, _] <- Rows, Keys <- [seal_kept(Own, Holder, Row)], Keys =/= closed,
                {ends, _} <- [seal_state(Keys)], seal_says(Keys) =:= Whom orelse erase_hex(Holder) =:= Whom]
    end, []).

%% Somebody who is closed, by the name that they had, by their number, or by KIND=KEY.
erase_closed(Conn, Schema, Seal, Whom) ->
    case binary:match(Whom, <<"=">>) of
        nomatch ->
            case erase_called(Conn, Schema, Seal, Whom) of
                [One] -> One;
                [] -> throw({aiv_refused, nobody});
                Many -> throw({aiv_refused, {several, [begin {ends, When} = seal_state(Keys), [erase_hex(Holder), erase_moment(When)] end || {Holder, Keys, _} <- Many]}})
            end;
        _ ->
            {_, Keys, _} = Found = erase_meant(Conn, Schema, Seal, Whom),
            case seal_state(Keys) of
                {ends, _} -> Found;
                open -> throw({aiv_refused, open});
                {erased, _, At} -> throw({aiv_refused, {erased, erase_day(At)}})
            end
    end.

%% ---- before it ----

%% What an erasure takes and leaves, for whoever decides about it. Nothing changes. `Days` is how long it
%% can be undone, and `Backups` how long a backup lives, or nothing if nobody has said it. A name is free as
%% soon as somebody is closed, so `others` has whoever is closed and was called the same.
erase_look(Name, Whom, Days, Backups) ->
    erase_told(fun() ->
        {ok, Told} = activation_open(Name, fun(Conn, Schema, Seal) ->
            Meant = list_to_binary(Whom),
            {<<Sort, Person/binary>> = Holder, Keys, _} = erase_meant(Conn, Schema, Seal, Meant),
            case seal_state(Keys) of
                open -> ok;
                {ends, When} -> throw({aiv_refused, {ends, erase_moment(When)}});
                {erased, _, At} -> throw({aiv_refused, {erased, erase_day(At)}})
            end,
            Ends = erase_now(Conn) + 86400 * list_to_integer(Days),
            {Kinds, Whole, Unread} = erase_takes(Conn, Schema, Seal, Holder),
            Numbers = #{people_number(Seal, maps:get(tag, kind(Own))) => Own || Own <- kinds()},
            Count = fun(Sql, Params) -> #{rows := Rows} = pg_query(Conn, Sql, [Person | Params]), Rows end,
            Has = case Sort of
                3 -> #{};
                2 ->
                    [[Tokens, Roles]] = Count(<<
                        "SELECT (SELECT pg_catalog.count(*) FROM ", Schema/binary, ".tokens WHERE person=$1), "
                        "(SELECT pg_catalog.count(*) FROM ", Schema/binary, ".grants WHERE person=$1 AND role<3)"
                    >>, []),
                    %% Nobody has to own a record that goes as a whole.
                    Owns = Count(<<
                        "SELECT g.kind, pg_catalog.count(*) FROM ", Schema/binary, ".grants AS g WHERE g.person=$1 AND g.role=3 AND NOT EXISTS ("
                        "SELECT FROM pg_catalog.unnest($2::bytea[]) AS w(entity) WHERE w.entity=g.entity_key) GROUP BY g.kind ORDER BY g.kind"
                    >>, [Whole]),
                    #{tokens => Tokens, roles => Roles, owns => [[maps:get(Number, Numbers, null), Many] || [Number, Many] <- Owns],
                      others => [[erase_hex(Other), erase_moment(When)] || {Other, Its, _} <- erase_called(Conn, Schema, Seal, Meant), {ends, When} <- [seal_state(Its)]]}
            end,
            Has#{holder => erase_hex(Holder), ends => erase_moment(Ends), kinds => Kinds, unread => Unread,
                 backups => case Backups of [] -> null; _ -> erase_moment(Ends + 86400 * list_to_integer(Backups)) end}
        end),
        Told
    end).

%% The parts of a holder, for each type of a record: how many go as a whole, in how many others there are
%% fields and which ones, and how many versions have a part of theirs without a field. A record goes as a
%% whole if its last version is about them so. If only an earlier one is, somebody else has it by now, and
%% it stays. Only the heads name a holder. One that does not open names nobody, and is counted.
erase_takes(Conn, Schema, Seal, Holder) ->
    Going = #{Tag => people_going(K) || Name <- kinds(), #{tag := Tag} = K <- [kind(Name)]},
    {All, Unread} = erase_heads(Conn, Schema, Seal, fun
        (_, closed, {All, Unread}) -> {All, Unread + 1};
        ([_, Entity, Revision | _], {Parts, About}, {All, Unread}) ->
            case [Names || {[Own], Names, _} <- Parts, Own =:= Holder] of
                [] -> {All, Unread};
                [Names] ->
                    #{<<"kind">> := Tag} = json:decode(About),
                    {Tag, Last, Versions, Fields} = maps:get(Entity, All, {Tag, 0, 0, []}),
                    Now = case people_any(Names, maps:get(Tag, Going, [])) of true -> max(Last, Revision); false -> Last end,
                    {All#{Entity => {Tag, Now, Versions + 1, lists:umerge(Fields, lists:sort(Names))}}, Unread}
            end
    end, {#{}, 0}),
    Whole = erase_whole(Conn, Schema, #{Entity => Last || Entity := {_, Last, _, _} <- All, Last > 0}),
    Kinds = maps:fold(fun(Entity, {Tag, _, Versions, Fields}, Kinds) ->
        Own = #{whole := [R, V], fields := [Names, In, Of], bare := Bare} = maps:get(Tag, Kinds, #{whole => [0, 0], fields => [[], 0, 0], bare => 0}),
        Kinds#{Tag => case {is_map_key(Entity, Whole), Fields} of
            {true, _} -> Own#{whole := [R + 1, V + Versions]};
            {false, []} -> Own#{bare := Bare + Versions};
            {false, _} -> Own#{fields := [lists:umerge(Names, Fields), In + 1, Of + Versions]}
        end}
    end, #{}, All),
    {[Own#{kind => erase_kind(Tag), known => is_map_key(Tag, Going)} || Tag := Own <- maps:iterator(Kinds, ordered)], maps:keys(Whole), Unread}.

%% Of these records the ones of which this is the last version.
erase_whole(Conn, Schema, All) ->
    lists:foldl(fun(Some, Whole) ->
        #{rows := Rows} = pg_query(Conn, <<
            "SELECT l.entity_key, pg_catalog.max(l.revision) FROM ", Schema/binary, ".ledger AS l WHERE l.entity_key=ANY($1::bytea[]) GROUP BY l.entity_key"
        >>, [Some]),
        maps:merge(Whole, #{Entity => true || [Entity, Last] <- Rows, map_get(Entity, All) =:= Last})
    end, #{}, erase_split(maps:keys(All))).

%% Every version with what its head says, or `closed` for one that does not open. Only heads leave the
%% database.
erase_heads(Conn, Schema, Seal, Visit, Acc) ->
    people_walk(Conn, 1000, <<(pg_page_columns())/binary, " FROM ", Schema/binary, ".ledger AS l">>, fun(Rows, All) ->
        lists:foldl(fun(Row, Now) -> Visit(Row, try open_head(Seal, 0, Row) catch _:_ -> closed end, Now) end, All, Rows)
    end, Acc).

%% ---- closing, and back again ----

%% Nobody gets anything of theirs from here on. `Number` is the holder about whom the operator has read.
erase_close(Name, Whom, Number, Days) ->
    erase_told(fun() ->
        pg_migrate(pg_namespace(Name), fun(Conn, Ns, Schema) ->
            Seal = erase_opened(Conn, Ns),
            {Holder, Keys, Row} = erase_meant(Conn, Schema, Seal, list_to_binary(Whom)),
            {seal_state(Keys), erase_hex(Holder)} =:= {open, list_to_binary(Number)} orelse throw({aiv_refused, moved}),
            Ends = erase_now(Conn) + 86400 * list_to_integer(Days),
            erase_store(Conn, Schema, Seal, [{Holder, Row, seal_ends(Holder, Keys, Ends)}]),
            erase_tokens(Conn, Schema, Seal, erase_persons([Holder])),
            #{ends => erase_moment(Ends)}
        end)
    end).

%% Somebody who is closed is again as before, but for the tokens. After the time the list beside the backups
%% can name them, and the next restore would erase them. So then only the list decides: with "listed" the
%% input has everybody in it. Whoever it does not name was closed in the tables of a backup and taken back
%% since then, or no command has ended the erasure yet. The Kit keeps the list from any other command
%% meanwhile. `roles` is how many roles on records of others are in force again, also one that an owner took
%% away meanwhile: that owner could only name somebody else, because the name was free.
erase_undo(Name, Whom, Called, How) ->
    erase_told(fun() ->
        Listed = case How of "listed" -> erase_given(#{}); _ -> none end,
        pg_migrate(pg_namespace(Name), fun(Conn, Ns, Schema) ->
            Seal = erase_opened(Conn, Ns),
            {<<Sort, Person/binary>> = Holder, Keys, Row} = erase_closed(Conn, Schema, Seal, list_to_binary(Whom)),
            {ends, When} = seal_state(Keys),
            Over = When =< erase_now(Conn),
            case Listed of
                #{Holder := At} -> throw({aiv_refused, {listed, erase_day(At)}});
                none when Over -> throw({aiv_refused, {over, erase_moment(When)}});
                _ -> ok
            end,
            Back = case {Sort, Called} of
                {2, [_ | _]} -> seal_called(seal_back(Keys), list_to_binary(Called));
                _ -> seal_back(Keys)
            end,
            Sort =:= 2 andalso begin
                Is = seal_says(Back),
                match = identifier(Is),
                #{rows := [[Taken]]} = pg_query(Conn, <<"SELECT EXISTS (SELECT FROM ", Schema/binary, ".keys WHERE name=$1)">>, [people_index(Seal, Is)]),
                Taken andalso throw({aiv_refused, {taken, Is}})
            end,
            erase_store(Conn, Schema, Seal, [{Holder, Row, Back}]),
            #{rows := [[Roles]]} = pg_query(Conn, <<"SELECT pg_catalog.count(*) FROM ", Schema/binary, ".grants WHERE person=$1 AND role<3">>, [Person]),
            #{back => case Sort of 2 -> seal_says(Back); 3 -> list_to_binary(Whom) end, roles => Roles,
              over => case Over of true -> erase_moment(When); false -> null end}
        end)
    end).

%% Each of these rows of `keys` gets other contents, if it is still the one that this command has read.
erase_store(Conn, Schema, Seal, Changes) ->
    erase_each(Changes, fun(Some) ->
        New = [[Holder, Row | people_held(Seal, Holder, Keys)] || {Holder, Row, Keys} <- Some],
        Size = length(New),
        case pg_query(Conn, <<
            "UPDATE ", Schema/binary, ".keys AS k SET sealed=x.c, name=x.d FROM ROWS FROM ("
            "unnest($1::bytea[]),unnest($2::bytea[]),unnest($3::bytea[]),unnest($4::bytea[])) AS x(a,b,c,d) WHERE k.holder=x.a AND k.sealed=x.b"
        >>, [[lists:nth(N, One) || One <- New] || N <- [1, 2, 3, 4]]) of
            #{num_rows := Size} -> ok;
            _ -> throw({aiv_refused, moved})
        end
    end).

erase_each(All, Fun) -> lists:foreach(Fun, erase_split(All)).

erase_split([]) -> [];
erase_split(All) when length(All) =< ?ERASE_MANY -> [All];
erase_split(All) -> {Some, Rest} = lists:split(?ERASE_MANY, All), [Some | erase_split(Rest)].

%% Their tokens, and every session of a browser whose token is gone. Nobody can find those later: a
%% session has the digest of its token, and only the row of the token says whose it is.
erase_tokens(_, _, _, []) -> ok;
erase_tokens(Conn, Schema, Seal, Persons) ->
    erase_each(Persons, fun(Some) ->
        pg_query(Conn, <<"DELETE FROM ", Schema/binary, ".tokens WHERE person=ANY($1::bytea[])">>, [Some])
    end),
    #{rows := [[There]]} = pg_query(Conn, <<"SELECT pg_catalog.to_regclass($1) IS NOT NULL">>, [<<Schema/binary, ".sessions">>]),
    There andalso people_walk(Conn, 1000, <<"id, sealed FROM ", Schema/binary, ".sessions">>, fun(Rows, ok) ->
        Own = [{Id, crypto:hash(sha256, people_token(Seal, Digest))}
               || [Id, Sealed] <- Rows, <<_:64, Digest/binary>> <- [seal_row_open(Seal, <<"session">>, [Id], Sealed)]],
        pg_query(Conn, <<
            "DELETE FROM ", Schema/binary, ".sessions AS s USING ROWS FROM (unnest($1::bytea[]),unnest($2::bytea[])) AS x(id,token) "
            "WHERE s.id=x.id AND NOT EXISTS (SELECT FROM ", Schema/binary, ".tokens AS t WHERE t.token=x.token)"
        >>, [[Id || {Id, _} <- Own], [Token || {_, Token} <- Own]]),
        ok
    end, ok),
    ok.

erase_persons(Holders) -> [Person || <<2, Person/binary>> <- Holders].

%% Whether anybody is closed or erased.
erase_somebody(Conn, Schema, #{people := Own}) ->
    people_walk(Conn, 1000, people_rows(Schema, <<"keys">>, <<"keys">>), fun(Rows, Any) ->
        Any orelse lists:any(fun([Holder, Row, _]) -> Keys = seal_kept(Own, Holder, Row), Keys =/= closed andalso seal_state(Keys) =/= open end, Rows)
    end, false).

%% ---- the end ----

%% A line with the day of today, and one for everybody who is closed or erased: the holder, where it stands
%% and the day for the list beside the backups. That is today for somebody who is due. The audit asks with
%% the login of the service.
erase_list(Name, Env) ->
    seal_admin(fun() ->
        {ok, ok} = activation_open(Name, Env, fun(Conn, Schema, #{people := Own}) ->
            Now = erase_now(Conn),
            Stands = fun(Holder, Row) ->
                case seal_kept(Own, Holder, Row) of
                    closed -> none;
                    Keys ->
                        case seal_state(Keys) of
                            open -> none;
                            {ends, When} when When > Now -> {closed, When};
                            {ends, _} -> {due, Now};
                            {erased, 1, At} -> {left, At};
                            {erased, 2, At} -> {erased, At}
                        end
                end
            end,
            ok = file:write(standard_io, [json:encode(#{today => erase_day(Now)}), $\n]),
            people_walk(Conn, 1000, people_rows(Schema, <<"keys">>, <<"keys">>), fun(Rows, ok) ->
                file:write(standard_io, [[json:encode(#{holder => erase_hex(Holder), state => State, day => erase_day(At)}), $\n]
                                         || [Holder, Row, _] <- Rows, {State, At} <- [Stands(Holder, Row)]])
            end, ok)
        end),
        <<>>
    end).

%% The end for the holders in the input, a line for each with the day of the list. With "due" it is for
%% somebody whose time is over. With "again" the tables come from a backup, and the list says who was erased.
erase_end(Name, Mode) ->
    erase_told(fun() ->
        Given = erase_given(#{}),
        Ns = pg_namespace(Name),
        Now = pg_migrate(Ns, fun(Conn, _, Schema) -> erase_keys(Conn, Ns, Schema, Mode, Given) end),
        maps:merge(Now, erase_rest(Ns, pg_schema(Ns)))
    end).

erase_given(All) ->
    case file:read_line(standard_io) of
        {ok, Line} ->
            case string:lexemes(string:trim(Line), " ") of
                [] -> erase_given(All);
                [Holder, Day] -> erase_given(All#{binary:decode_hex(Holder) => erase_from(Day)})
            end;
        eof -> All
    end.

%% Before everybody in the input is erased again, whose list it is: who of them is in these tables, and who
%% else is closed here. An operator can have taken somebody back after this backup, and nothing in the
%% tables says it. Nothing changes.
erase_there(Name) ->
    erase_told(fun() ->
        Given = erase_given(#{}),
        {ok, Told} = activation_open(Name, fun(Conn, Schema, #{people := Own} = Seal) ->
            Now = erase_now(Conn),
            {there, All} = people_walk(Conn, 1000, people_rows(Schema, <<"keys">>, <<"keys">>), fun(Rows, {there, All}) ->
                {there, [{Holder, is_map_key(Holder, Given), State, Keys}
                         || [Holder, Row, _] <- Rows, Keys <- [seal_kept(Own, Holder, Row)], State <- [case Keys of closed -> lost; _ -> seal_state(Keys) end],
                            is_map_key(Holder, Given) orelse is_tuple(State) andalso element(1, State) =:= ends] ++ All}
            end, {there, []}),
            Names = erase_names(Conn, Schema, Seal, [seal_says(Keys) || {<<3, _/binary>>, _, State, Keys} <- All, State =/= lost]),
            Called = fun(<<2, _/binary>>, Keys) -> seal_says(Keys); (_, Keys) -> maps:get(seal_says(Keys), Names, null) end,
            #{today => erase_day(Now),
              again => [[erase_hex(Holder), Called(Holder, Keys), State =/= open] || {Holder, true, State, Keys} <- All, State =:= open orelse is_tuple(State) andalso element(1, State) =:= ends],
              left => length([Holder || {Holder, true, {erased, 1, _}, _} <- All]), erased => length([Holder || {Holder, true, {erased, 2, _}, _} <- All]),
              lost => [people_where(<<"keys">>, [Holder]) || {Holder, true, lost, _} <- All],
              closed => [[Called(Holder, Keys), erase_moment(When), When =< Now] || {Holder, false, {ends, When}, Keys} <- All]}
        end),
        Told
    end).

%% The records with these digests of their names, each as KIND=KEY.
erase_names(_, _, _, []) -> #{};
erase_names(Conn, Schema, Seal, Digests) ->
    Wanted = maps:from_keys(Digests, true),
    {names, Names} = people_walk(Conn, 1000, people_rows(Schema, <<"records">>, <<"records">>), fun(Rows, {names, All}) ->
        {names, maps:merge(All, #{Digest => <<Kind/binary, "=", Key/binary>> || One <- Rows, {Whole, _} <- [people_line(Seal, One)],
                                  Digest <- [crypto:hash(sha256, Whole)], is_map_key(Digest, Wanted), {Kind, Key} <- [erase_named(Whole)]})}
    end, {names, #{}}),
    Names.

%% The erasure. Every request has the table `contract` until it ends. So this waits for each one that
%% has opened a key, and whoever comes later finds another row of `keys` and stores nothing under it.
erase_keys(Conn, Ns, Schema, Mode, Given) ->
    #{people := Own} = Seal = erase_opened(Conn, Ns),
    Now = erase_now(Conn),
    Rows = erase_rows(Conn, Schema, maps:keys(Given)),
    Opened = [{Holder, Row, seal_kept(Own, Holder, Row)} || [Holder, Row] <- Rows],
    Gone = [{Holder, Row, seal_erased(Holder, Keys, 1, map_get(Holder, Given))} || {Holder, Row, Keys} <- Opened, Keys =/= closed,
            case seal_state(Keys) of {erased, _, _} -> false; {ends, When} -> Mode =:= "again" orelse When =< Now; open -> Mode =:= "again" end],
    Gone =:= [] orelse begin
        %% Whoever waits for this lock holds up every request that comes after it.
        pg_query(Conn, <<"SET LOCAL lock_timeout = '1s'">>, []),
        try pg_query(Conn, <<"LOCK TABLE ", Schema/binary, ".contract IN ACCESS EXCLUSIVE MODE">>, [])
        catch error:_ -> throw({aiv_refused, busy}) end,
        erase_store(Conn, Schema, Seal, Gone)
    end,
    #{erased => length(Gone), lost => [people_where(<<"keys">>, [Holder]) || {Holder, _, closed} <- Opened]}.

erase_rows(Conn, Schema, Holders) ->
    Ask = fun(Some) -> #{rows := Rows} = pg_query(Conn, <<
        "SELECT k.holder, k.sealed FROM ", Schema/binary, ".keys AS k WHERE k.holder=ANY($1::bytea[])">>, [Some]), Rows end,
    lists:append([Ask(Some) || Some <- erase_split(Holders)]).

%% Everything else of whoever is erased. Nobody can open it any more, so nobody notices a difference
%% between before this and after it, and it can run again from its beginning. The namespace can get other
%% keys between two steps, so each one takes those of its moment.
erase_rest(Ns, Schema) ->
    Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
    {ok, Walked} = pg_transaction(Pool, fun(Conn) ->
        %% erase_keys just audited this namespace. Keep the snapshot of keys and
        %% versions off contract so the operator can close the service between batches.
        pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY">>, []),
        {_, Seal} = pg_storage(Conn, Ns),
        All = erase_all(Conn, Schema, Seal),
        case [Holder || Holder := 1 <- All] of [] -> none; Left -> {Left, erase_versions(Conn, Pool, Schema, Seal, All)} end
    end, [{timeout, infinity}]),
    case Walked of
        none -> #{versions => 0, unread => [], left => 0, waited => 0, inactive => false};
        {Left, #{versions := Versions, unread := Unread, still := Still, inactive := Inactive}} ->
            pg_migrate(Ns, fun(Conn, _, _) -> erase_tables(Conn, Schema, erase_opened(Conn, Ns), erase_persons(Left)) end),
            %% Before the row says that nothing is left, or a command that stops here would never do it.
            Waited = pg_compact(Pool, Schema),
            Done = [Holder || Holder <- Left, not is_map_key(Holder, Still), is_integer(Waited)],
            pg_migrate(Ns, fun(Conn, _, _) ->
                #{people := Own} = Seal = erase_opened(Conn, Ns),
                erase_store(Conn, Schema, Seal, [{Holder, Row, seal_erased(Holder, Keys, 2, At)} || [Holder, Row] <- erase_rows(Conn, Schema, Done),
                                                 Keys <- [seal_kept(Own, Holder, Row)], Keys =/= closed, {erased, 1, At} <- [seal_state(Keys)]])
            end),
            #{versions => Versions, unread => Unread, left => length(Left) - length(Done), waited => Waited, inactive => Inactive}
    end.

%% Everybody who is erased, with the state of their row.
erase_all(Conn, Schema, #{people := Own}) ->
    {all, All} = people_walk(Conn, 1000, people_rows(Schema, <<"keys">>, <<"keys">>), fun(Rows, {all, Known}) ->
        {all, maps:merge(Known, #{Holder => State || [Holder, Row, _] <- Rows, Keys <- [seal_kept(Own, Holder, Row)], Keys =/= closed, {erased, State, _} <- [seal_state(Keys)]})}
    end, {all, #{}}),
    All.

%% One walk for everybody. A version that does not open is named and stops nothing. If its head says that
%% it has something of somebody who is erased, that one is in `still`, and the next run tries again. So is
%% whoever has a piece in a version that stays because other forms are active, and then `inactive` is true.
erase_versions(Conn, Pool, Schema, Seal, All) ->
    erase_batch(Pool, Schema, Seal, All, erase_heads(Conn, Schema, Seal, fun
        ([Request | _], closed, State) -> erase_unread(State, Request);
        ([Request, _, _, Size, _], {Parts, _}, #{batch := Batch, bytes := Bytes} = State) ->
            case [Holder || {[Holder], _, _} <- Parts, is_map_key(Holder, All)] of
                [] -> State;
                _ when length(Batch) >= ?ERASE_ROWS; Bytes + Size > ?ERASE_BYTES ->
                    (erase_batch(Pool, Schema, Seal, All, State))#{batch := [Request], bytes := Size};
                _ -> State#{batch := [Request | Batch], bytes := Bytes + Size}
            end
    end, #{versions => 0, unread => [], still => #{}, inactive => false, batch => [], bytes => 0})).

erase_unread(#{unread := Unread} = State, Request) when length(Unread) < ?PEOPLE_NAMED ->
    State#{unread := Unread ++ [people_where(<<"ledger">>, [Request])]};
erase_unread(State, _) -> State.

erase_batch(_, _, _, _, #{batch := []} = State) -> State;
erase_batch(Pool, Schema, Seal, All, #{batch := Batch, versions := Versions, still := Still, inactive := Inactive} = State) ->
    {ok, {Good, Bad, Kept}} = pg_transaction(Pool, fun(Conn) ->
        pg_query(Conn, <<"SET LOCAL lock_timeout = '10s'">>, []),
        %% If the namespace has got other keys since, nothing would open, and that would look like damage.
        pg_query(Conn, <<"LOCK TABLE ", Schema/binary, ".contract IN ACCESS SHARE MODE">>, []),
        _ = pg_contract(Conn, Schema, Seal, <<"read committed">>),
        erase_again(Conn, Schema, Seal, Batch)
    end, [{timeout, infinity}]),
    Named = lists:foldl(fun([Request | _], Now) -> erase_unread(Now, Request) end, State, Bad),
    Theirs = #{Holder => true || Row <- Bad ++ Kept, Holder <- people_heads([Seal], [Row]), is_map_key(Holder, All)},
    Named#{versions := Versions + Good, still := maps:merge(Still, Theirs), inactive := Inactive orelse Kept =/= [], batch := [], bytes := 0}.

%% These versions without what is about somebody who is erased. What is about anybody else, also about
%% somebody who is closed, stays under their key. The answer is how many it was, the versions that do not
%% open, and those that stay as they are because other forms are active.
erase_again(Conn, Schema, Seal, Requests) ->
    #{rows := All} = pg_query(Conn, <<"SELECT " ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE request_id=ANY($1::bytea[])">>, [Requests]),
    %% The locks of the functions that change a record, in the same order. The table `records` goes by the
    %% last version, and nobody may store another one in between.
    pg_query(Conn, <<
        "SELECT pg_catalog.pg_advisory_xact_lock(1095325202, x.n) FROM (SELECT DISTINCT u.n FROM unnest($1::integer[]) AS u(n) ORDER BY u.n) AS x"
    >>, [[Lock || [_, <<Lock:32/signed, _/binary>> | _] <- All]]),
    Others = erase_others(Conn, Schema, Seal, [Entity || [_, Entity | _] <- All]),
    {Kept, Rows} = lists:partition(fun([_, Entity | _]) -> is_map_key(Entity, Others) end, All),
    Open = people_batch(Conn, Schema, Seal),
    Keyed = Open(Rows),
    {Good, Bad} = lists:partition(fun(Row) -> try pg_auth_frame(Keyed, Row) of _ -> true catch _:_ -> false end end, Rows),
    Good =:= [] orelse begin
        pg_again(Conn, Schema, {Keyed, Keyed, fun(_, Texts) -> seal_settled(Texts) end}, Good),
        %% The name and whether everybody may see the record can come from a field that went. A kind without
        %% a form does not say any more which field is the name, so there it goes in any case.
        Entities = lists:usort([Entity || [_, Entity | _] <- Good]),
        people_correct(Conn, Schema, Seal, {records, Entities}),
        pg_query(Conn, <<
            "UPDATE ", Schema/binary, ".records AS r SET name='' WHERE r.entity_key=ANY($1::bytea[]) AND r.name<>'' AND r.kind<>ALL($2::bigint[]) "
            "AND (SELECT l.request_id FROM ", Schema/binary, ".ledger AS l WHERE l.entity_key=r.entity_key ORDER BY l.revision DESC LIMIT 1)=ANY($3::bytea[])"
        >>, [Entities, [people_number(Seal, maps:get(tag, kind(Name))) || Name <- kinds()], [Request || [Request | _] <- Good]])
    end,
    {length(Good), Bad, Kept}.

%% The ones of these records about whose kind the active forms say something else than the forms of this
%% program: who sees such a record, which field is its name, or that there is no such kind. An operator can
%% activate other forms between two batches, and can run this with forms that nobody has activated. The
%% caller has the table `contract`, so no other ones become active before its transaction ends. A kind
%% that an operator has given up is in no forms, and has the mark of that or no row.
erase_others(Conn, Schema, Seal, Entities) ->
    Own = #{people_number(Seal, Tag) => people_says(Seal, K) || Name <- kinds(), #{tag := Tag} = K <- [kind(Name)]},
    #{rows := Rows} = pg_query(Conn, <<
        "SELECT r.entity_key, r.kind, c.said FROM ", Schema/binary, ".records AS r LEFT JOIN ", Schema/binary, ".kinds AS c ON c.kind=r.kind "
        "WHERE r.entity_key=ANY($1::bytea[])"
    >>, [Entities]),
    Left = people_left(Seal),
    #{Entity => true || [Entity, Number, Said] <- Rows, case Own of
        #{Number := Says} -> Says =/= Said;
        _ -> Said =/= nil andalso Said =/= Left
    end}.

%% Their number goes from every other table. In the history of the roles a mark that everybody shares
%% takes its place, because what happened stays.
erase_tables(Conn, Schema, Seal, Persons) ->
    erase_tokens(Conn, Schema, Seal, Persons),
    erase_each(Persons, fun(Some) ->
        [pg_query(Conn, <<"DELETE FROM ", Schema/binary, ".", Table/binary, " WHERE person=ANY($1::bytea[])">>, [Some]) || Table <- [<<"people">>, <<"grants">>]],
        Gone = maps:from_keys(Some, true),
        [people_walk(Conn, 1000, {<<"ctid::text, ", (people_columns(<<"grant_history">>))/binary, " FROM ", Schema/binary, ".", Part/binary,
                                    " WHERE person=ANY($1::bytea[]) OR actor=ANY($1::bytea[])">>, [Some]}, fun(Rows, ok) ->
            erase_marks(Conn, Schema, Seal, Part, Gone, Rows)
        end, ok) || Part <- people_parted(Conn, Schema)]
    end).

%% Of these records without an owner, the ones whose last owner is erased. The mark in the history says it. If
%% somebody has only taken the row out of `grants`, the last owner stands there with their number.
erase_owned(_, _, _, []) -> [];
erase_owned(Conn, Schema, Seal, Entities) ->
    #{rows := Rows} = pg_query(Conn, <<
        "SELECT DISTINCT ON (h.entity_key) ", (people_columns(<<"grant_history">>))/binary, " FROM ", Schema/binary, ".grant_history AS h "
        "WHERE h.entity_key=ANY($1::bytea[]) AND h.role=3 ORDER BY h.entity_key, h.at DESC"
    >>, [Entities]),
    [Entity || [_, Entity, ?ERASE_MARK | _] = Row <- Rows, people_open(<<"grant_history">>, Seal, Row) =/= invalid].

erase_marks(Conn, Schema, Seal, Part, Gone, Rows) ->
    Mark = fun(Person) -> case Gone of #{Person := _} -> ?ERASE_MARK; _ -> Person end end,
    New = [[Place, Mark(Person), Mark(Actor), case people_open(<<"grant_history">>, Seal, Row) of
               %% It opens for nobody, before this and after it, and the number goes all the same.
               invalid -> Sealed;
               Whole -> seal_row(Seal, <<"history">>, people_change_bound(At, Entity, Mark(Person), Role, Mark(Actor)), Whole)
           end] || [Place | [_, Entity, Person, Role, Actor, At, Sealed] = Row] <- Rows],
    pg_query(Conn, <<
        "UPDATE ", Schema/binary, ".", Part/binary, " AS t SET person=x.b, actor=x.c, sealed=x.d FROM ROWS FROM ("
        "unnest($1::text[]),unnest($2::bytea[]),unnest($3::bytea[]),unnest($4::bytea[])) AS x(a,b,c,d) WHERE t.ctid=x.a::tid"
    >>, [[lists:nth(N, One) || One <- New] || N <- [1, 2, 3, 4]]),
    ok.
-endif.
