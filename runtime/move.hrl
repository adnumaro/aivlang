-ifdef(AIV_REBALANCE).
%% The ledger authenticates routing records just like ordinary revisions.
%% They occupy disjoint physical keys (64 bytes, versus 128 for data).
move_key(Key) -> doc_hash([<<"handoff">>, Key]).
move_log(Key, Next) -> doc_hash([<<"delta">>, Key, integer_to_binary(Next)]).

move_lock(Key, Mode, {postgres, Conn, {Schema, Seal}}) ->
    <<Lock:32/signed, _/binary>> = seal_index(Seal, <<"move">>, [Schema, 0, Key]),
    {Name, Sql} = case Mode of
        shared -> {<<"aiv_shared">>, <<"SELECT pg_catalog.pg_advisory_xact_lock_shared(1095325206,$1)">>};
        exclusive -> {<<"aiv_exclusive">>, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325206,$1)">>};
        journal -> {<<"aiv_journal">>, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325207,$1)">>}
    end,
    pg_cached(Conn, Name, Sql, [Lock]),
    ok.

move_local(Key, Ns, Id, Live) ->
    move_decode(Key, Ns, Id, row(move_key(Key), Live)).

move_decode(Key, Ns, Id, {0, _}) ->
    case shard_owner(Ns, Key) of Id -> {active, 0, Id}; _ -> absent end;
move_decode(_, _, Id, {_, #{<<"phase">> := Phase, <<"generation">> := G,
                             <<"peer">> := Peer} = Value})
        when map_size(Value) =:= 3, is_integer(G), G > 0 ->
    true = lists:member(Peer, ?AIV_SHARDS) andalso Peer =/= Id,
    case Phase of
        <<"copy">> -> {copy, G, Peer};
        <<"staged">> -> {staged, G, Peer};
        <<"away">> -> {away, G, Peer};
        <<"active">> -> {active, G, Peer}
    end.

%% Staging never confers authority. While the source is copying it retains
%% its previous generation. A release always refers to the next generation.
move_view(_, absent) -> {absent, none};
move_view(_, {active, G, _}) -> {{active, G}, none};
move_view(Key, {copy, G, _}) -> {{active, G - 1}, move_log(Key, G)};
move_view(_, {staged, G, Source}) -> {{away, G - 1, Source}, none};
move_view(_, {away, G, Target}) -> {{away, G, Target}, none}.

move_entry(Key, Ns, Id, Live) -> move_view(Key, move_local(Key, Ns, Id, Live)).

move_states(Keys, Ns, Id, Live) ->
    maps:map(fun(Key, State) -> element(1, move_view(Key, State)) end,
             move_locals(Keys, Ns, Id, Live)).

%% One indexed lookup per visible project, in a single round trip. Check
%% both the sealed entity and its exact mapping to the requested project.
move_locals([], _, _, _) -> #{};
move_locals(Keys, Ns, Id, {postgres, Conn, {Schema, Seal}}) ->
    Wanted = maps:from_list([{seal_index(Seal, <<"entity">>, move_key(K)), K} || K <- Keys]),
    true = map_size(Wanted) =:= length(Keys),
    #{rows := Rows} = pg_cached(Conn, <<"aiv_moves">>, <<
        "SELECT " ?AIV_LATEST " FROM pg_catalog.unnest($1::bytea[]) AS k(hash) "
        "CROSS JOIN LATERAL (SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
        ".ledger WHERE entity_key=k.hash ORDER BY revision DESC LIMIT 1) AS latest"
    >>, [maps:keys(Wanted)]),
    Found = maps:from_list([begin
        K = maps:get(Entity, Wanted),
        {Cmd, _} = pg_auth_frame(Seal, Frame),
        {K, pg_value(move_key(K), Cmd)}
    end || [_, Entity | _] = Frame <- Rows]),
    maps:from_list([{K, move_decode(K, Ns, Id, maps:get(K, Found, {0, #{}}))} || K <- Keys]).

move_append(Key, Value, {postgres, Conn, Storage} = Live) ->
    {V, _} = row(Key, Live),
    Cmd = #{<<"key">> => Key, <<"version">> => V, <<"value">> => Value,
            <<"id">> => doc_hash([<<"control">>, Key, integer_to_binary(V)]),
            <<"actor">> => doc_hash([<<"controller">>])},
    Bytes = iolist_to_binary(json:encode(Cmd)),
    true = byte_size(Bytes) =< ?MAX_FRAME,
    pg_insert(Conn, Storage, Cmd, Bytes).

%% Postgrex invokes the guarded callback synchronously on the request
%% process. Collect physical pointers only during warm copy. Write them
%% under one per-project sequence lock in the *same* transaction as data.
move_note(#{<<"key">> := Physical, <<"version">> := V}) ->
    case get(aiv_delta) of
        undefined -> ok;
        Pointers -> put(aiv_delta, [[Physical, V + 1] | Pointers]), ok
    end.

move_capture(none, _, Action) -> Action();
move_capture(Log, Live, Action) ->
    undefined = put(aiv_delta, []),
    try
        Answer = Action(),
        case get(aiv_delta) of
            [] -> ok;
            Pointers ->
                ok = move_lock(Log, journal, Live),
                ok = move_append(Log, #{<<"changes">> => lists:reverse(Pointers)}, Live)
        end,
        Answer
    after erase(aiv_delta) end.
-endif.
