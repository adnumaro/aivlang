%% Compiled only into the one-use administrative program. Both source and
%% destination live on the same primary. No application values enter SQL,
%% arguments, the build directory or the reply.
repartition([Into, Expected, Mode, Other]) ->
    process_flag(sensitive, true),
    seal_admin(fun() ->
        Old = rp_source(),
        New = pg_namespace(Into),
        true = Old =/= New,
        Operation = case Mode of "split" -> split; "rollback" -> rollback end,
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        try 'Elixir.Postgrex':transaction(Pool, fun(Conn) ->
            rp_run(Conn, Operation, Old, New, list_to_integer(Expected), list_to_integer(Other))
        end, [{timeout, infinity}]) of
            {ok, Result} -> json:encode(Result)
        catch throw:{rp_failed, Phase} -> json:encode(#{ok => false, phase => Phase})
        end
    end).

rp_stage(Phase, Fun) ->
    try Fun() catch _:_ -> throw({rp_failed, Phase}) end.

rp_run(Conn, Mode, Old, New, A, B) ->
    pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL READ COMMITTED">>, []),
    pg_query(Conn, <<"SET LOCAL synchronous_commit = on">>, []),
    pg_query(Conn, <<"SET LOCAL lock_timeout = '5s'">>, []),
    pg_query(Conn, <<"SET LOCAL quote_all_identifiers = off">>, []),
    pg_query(Conn, <<"SET LOCAL row_security = on">>, []),
    lists:foreach(fun(Ns) ->
        pg_query(Conn, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325200, pg_catalog.hashtext($1))">>, [Ns])
    end, lists:sort([Old, New])),
    From = pg_schema(Old),
    Into = pg_schema(New),
    Source = rp_stage(source, fun() ->
        rp_lock(Conn, From),
        S = seal_keys(<<"postgres", Old/binary>>, rp_storage(), rp_shape()),
        rp_check(Conn, From, rp_policy(), S, rp_contract(), rp_storage(), A, Mode =:= rollback),
        S
    end),
    Target = rp_stage(target, fun() ->
        T = pg_keys(New, aiv_storage()),
        case Mode of
            split -> 0 = B, rp_create(Conn, New, T);
            rollback -> rp_lock(Conn, Into)
        end,
        rp_check(Conn, Into, pg_policy_query(New), T, aiv_contract_shape(), aiv_storage(), B, false),
        T
    end),
    CopyEpoch = case Mode of split -> A + 1; rollback -> A end,
    Scope = doc_hash([<<"repartition/v1">>, Old, New, <<CopyEpoch:64>>, rp_pin()]),
    Copy = {Mode, Conn, {Into, Target}, Scope},
    pg_cursor(Conn, From),
    {Rows, Projects, Documents, Links, Frames} =
        rp_walk(Conn, Source, Copy, {none, {0, 0, 0, 0, 0}}),
    rp_stage(history, fun() ->
        true = Projects > 0,
        pg_count(Conn, From, Rows)
    end),
    rp_stage(copy, fun() -> pg_count(Conn, Into, Frames) end),
    %% Reject both queued operations using a stale epoch and a fresh
    %% activation on the retired side. The fence moves only after readback.
    NextA = rp_advance(Conn, From, A),
    NextB = case Mode of
        split ->
            rp_freeze(Conn, From),
            B;
        rollback ->
            Next = rp_advance(Conn, Into, B),
            rp_freeze(Conn, Into),
            pg_query(Conn, <<"ALTER TABLE ONLY ", From/binary,
                             ".contract DROP CONSTRAINT aiv_split_fence">>, []),
            Next
    end,
    rp_check(Conn, From, rp_policy(), Source, rp_contract(), rp_storage(), NextA, Mode =:= split),
    rp_check(Conn, Into, pg_policy_query(New), Target, aiv_contract_shape(), aiv_storage(),
             NextB, Mode =:= rollback),
    #{ok => true, action => Mode, projects => Projects, document_count => Documents,
      links => Links, receipts => retained_in_aggregate,
      aggregate => #{namespace => Old, epoch => NextA, enabled => false, rows => Rows},
      documents => #{namespace => New, epoch => NextB, enabled => false, rows => Frames}}.

rp_lock(Conn, Schema) ->
    pg_query(Conn, <<"LOCK TABLE ONLY ", Schema/binary, ".contract, ONLY ",
                     Schema/binary, ".ledger IN ACCESS EXCLUSIVE MODE">>, []).

rp_check(Conn, Schema, Policy, Seal, Shape, {_, _, _, Role}, Epoch, Frozen) ->
    %% Inspect the live catalog before executing any query on the tables.
    #{rows := [[true]]} = pg_query(Conn, Policy, []),
    %% Policy verifies the complete CHECK definition. Also require the
    %% expected side of this particular cutover to carry the constraint.
    #{rows := [[Frozen]]} = pg_query(Conn, <<
        "SELECT EXISTS(SELECT FROM pg_catalog.pg_constraint "
        "WHERE conrelid='", Schema/binary, ".contract'::regclass "
        "AND conname='aiv_split_fence')"
    >>, []),
    #{cipher := Cipher, key_id := Id, proof := Proof} = Seal,
    #{rows := [[Admin, Admin, <<"read committed">>, <<"on">>, Shape, Cipher,
                Id, Proof, Epoch, <<>>]]} = pg_query(Conn, <<
        "SELECT ", (pg_contract_fields())/binary, ", grant_epoch, grant_digest FROM ",
        Schema/binary, ".contract WHERE singleton"
    >>, []),
    true = Admin =/= Role.

rp_freeze(Conn, Schema) ->
    pg_query(Conn, <<"ALTER TABLE ONLY ", Schema/binary,
                     ".contract ADD CONSTRAINT aiv_split_fence CHECK (grant_digest = ''::text)">>, []).

rp_advance(Conn, Schema, Epoch) ->
    #{rows := [[Next]]} = pg_query(Conn, <<
        "UPDATE ONLY ", Schema/binary, ".contract SET grant_epoch=grant_epoch+1 "
        "WHERE singleton AND grant_epoch=$1 AND grant_digest='' RETURNING grant_epoch"
    >>, [Epoch]),
    Next.

rp_create(Conn, Ns, Seal) ->
    %% Serialize with the legacy importer. Never shadow an older namespace.
    pg_query(Conn, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325200, 0)">>, []),
    case pg_query(Conn, <<
        "SELECT to_regclass('public.aiv_contract_v1') IS NULL AND "
        "to_regclass('public.aiv_ledger_v1') IS NULL"
    >>, []) of
        #{rows := [[true]]} -> ok;
        _ ->
            pg_query(Conn, <<
                "LOCK TABLE ONLY public.aiv_contract_v1, ONLY public.aiv_ledger_v1 IN ACCESS SHARE MODE"
            >>, []),
            pg_legacy_tables(Conn),
            #{rows := [[false]]} = pg_query(Conn, <<
                "SELECT EXISTS(SELECT FROM public.aiv_contract_v1 WHERE namespace=$1) "
                "OR EXISTS(SELECT FROM public.aiv_ledger_v1 WHERE namespace=$1)"
            >>, [Ns])
    end,
    [Insert, Audit | Ddl] = lists:reverse(pg_import_sql(Ns)),
    lists:foreach(fun(Sql) -> pg_query(Conn, Sql, []) end, lists:reverse(Ddl)),
    #{rows := [[true]]} = pg_query(Conn, Audit, []),
    #{num_rows := 1} = pg_query(Conn, Insert, pg_binding(Seal)).

%% Authenticate in keyed entity order. Keep one previous aggregate and a
%% bounded cursor batch. Re-run the original vote with its exact prior value.
rp_walk(Conn, Seal, Copy, {Pending, Counts} = State) ->
    case pg_query(Conn, <<"FETCH FORWARD 16 FROM aiv_history">>, []) of
        #{rows := []} ->
            pg_query(Conn, <<"CLOSE aiv_history">>, []),
            rp_finish(Pending, Counts, Copy);
        #{rows := Rows} ->
            Next = lists:foldl(fun([_, Entity | _] = Row, {Last, Totals}) ->
                {Prior, Acc} = case Last of
                    {Entity, _, _, _, _} -> {Last, Totals};
                    _ -> {none, rp_finish(Last, Totals, Copy)}
                end,
                Current = rp_stage(history, fun() -> rp_open(Seal, Row, Prior) end),
                {Current, Acc}
            end, State, Rows),
            rp_walk(Conn, Seal, Copy, Next)
    end.

rp_open(Seal, [_, Entity | _] = Row, Prior) ->
    {Stored, Bytes} = pg_auth_frame(Seal, Row),
    #{<<"key">> := Key, <<"version">> := V, <<"value">> := Value} = Stored,
    match = web_key(Key),
    {Previous, Chain} = case Prior of
        none -> 0 = V, {#{}, <<>>};
        {Entity, Key, V, Prev, Hash} -> {Prev, Hash}
    end,
    Command = maps:without([<<"actor">>, <<"patch">>], Stored),
    ok = gate_integrity(Command),
    commit = vote(Command, Previous, fun(Input) -> typed_invoke(Input, fun rp_old_vote/3) end),
    {Entity, Key, V + 1, Value, crypto:hash(sha256, [Chain, Bytes])}.

rp_finish(none, Counts, _) -> Counts;
rp_finish({_, Key, Versions, Value, Chain}, {N, P, D, L, F}, {_, _, _, Scope} = Copy) ->
    %% The synthetic writer commits to every original command including
    %% superseded receipts. It never impersonates an operator or a user.
    Actor = doc_hash([<<"repartition/history">>, Scope, Key, Chain]),
    rp_stage(copy, fun() ->
        {Docs, Links, Frames} = rp_project(Key, Value, Actor, Copy),
        {N + Versions, P + 1, D + Docs, L + Links, F + Frames}
    end).

rp_project(Key, Value, Actor, Copy) ->
    Metadata = maps:without(maps:keys(web_collections()), Value),
    Context = doc_context(Metadata),
    ok = related_capacity(Metadata, web_collections()),
    Vote = fun(Local) ->
        gate_vote(#{<<"key">> => Key, <<"id">> => Actor, <<"version">> => 0,
                    <<"value">> => maps:merge(Context, Local)}, #{})
    end,
    Save = fun(Physical, Body) -> rp_save(Physical, Body, Actor, Copy) end,
    ok = Vote(#{}),
    ok = Save(doc_project_key(Key), Metadata),
    Roots = web_documents(),
    Ids = maps:map(fun(Name, _) ->
        lists:sort([maps:get(<<"id">>, Row) || Row <- maps:get(Name, Value)])
    end, Roots),
    {Count, Catalogs, Indexes} = maps:fold(fun(Name, Members, {N, C, Buckets}) ->
        Items = maps:get(Name, Ids),
        Groups = maps:map(fun(Field, Within) ->
            Owner = case Within of <<>> -> <<"id">>; _ -> Within end,
            Group = maps:groups_from_list(fun(Row) -> maps:get(Owner, Row) end,
                                          maps:get(Field, Value)),
            0 = map_size(maps:without(Items, Group)),
            Group
        end, Members),
        Next = lists:foldl(fun(Id, Acc) ->
            Local = maps:map(fun(_, Group) -> maps:get(Id, Group, []) end, Groups),
            ok = doc_validate(Id, Members, Local),
            ok = Vote(Local),
            ok = Save(doc_key(Key, Name, Id), Local),
            Edges = doc_edges({Name, Id}, Local),
            true = map_size(Edges) =< web_doc_targets(),
            maps:fold(fun({To, Dest} = Target, Uses, Index) ->
                true = lists:member(Dest, maps:get(To, Ids)),
                Physical = doc_links(Key, Target, Name),
                All = Uses ++ maps:get(Physical, Index, []),
                true = length(All) =< web_doc_uses(),
                Index#{Physical => All}
            end, Acc, Edges)
        end, Buckets, Items),
        case Items of
            [] -> {N, C, Next};
            _ ->
                ok = Save(doc_catalog(Key, Name), #{<<"ids">> => Items}),
                {N + length(Items), C + 1, Next}
        end
    end, {0, 0, #{}}, Roots),
    Links = maps:fold(fun(Physical, Uses, Total) ->
        ok = Save(Physical, #{<<"uses">> => lists:sort(Uses)}),
        Total + length(Uses)
    end, 0, Indexes),
    {Count, Links, 1 + Count + Catalogs + map_size(Indexes)}.

%% Require an exact revision-one match for every expected entity, then
%% compare total row counts. This also catches an edit later undone, an
%% extra project, a tombstone or a rewritten reverse index.
rp_save(Physical, Value, Actor, {Mode, Conn, Storage, _}) ->
    Command = #{<<"key">> => Physical, <<"version">> => 0, <<"value">> => Value,
                <<"actor">> => Actor, <<"id">> => doc_hash([<<"repartition/row">>, Actor, Physical])},
    case Mode of
        split ->
            Bytes = iolist_to_binary(json:encode(Command)),
            true = byte_size(Bytes) =< ?MAX_FRAME,
            ok = pg_insert(Conn, Storage, Command, Bytes);
        rollback -> ok
    end,
    Command = pg_current_command(Conn, Storage, Physical),
    ok.
