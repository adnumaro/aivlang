-ifdef(AIV_REBALANCE).
%% The caller owns both transactions, reserves the destination and captures
%% concurrent commits on the source. Never discover membership from a live
%% catalog alone. Deleted documents and empty reverse indexes own receipts.
transfer_copy(Key, Source, Target) ->
    {Archived, 0} = transfer_scan(Key, Target, check),
    %% Every old target frame must be encountered exactly once on the source.
    %% This rejects surplus entities and suffixes as well as divergent bytes.
    {Count, Archived} = transfer_scan(Key, Source, Target),
    Count.

transfer_scan(Key, {postgres, Conn, {Schema, Seal}}, Destination) ->
    pg_cursor(Conn, Schema),
    Scope = {doc_prefix(Key), doc_project_key(Key)},
    {Count, Existing, Root} = transfer_batches(Conn, Seal, Scope, Destination,
        {none, 0, false}, {0, 0}),
    pg_query(Conn, <<"CLOSE aiv_history">>, []),
    %% A grant may precede project creation. A nonempty history always
    %% contains exactly one immutable project metadata revision.
    true = Root orelse Count =:= 0,
    {Count, Existing}.

%% Check contiguous revisions before inserting anything on the destination
%% and again while consuming a single source cursor snapshot. Keep only a
%% bounded batch of opened frames, regardless of the number of receipts.
transfer_batches(Conn, Seal, {Prefix, Project} = Scope, Destination,
                 {_, _, HasRoot} = State, {Count, Existing}) ->
    case pg_query(Conn, <<"FETCH FORWARD 16 FROM aiv_history">>, []) of
        #{rows := []} -> {Count, Existing, HasRoot};
        #{rows := Rows} ->
            {Batch, Next} = lists:foldl(fun([_, Entity, V | _] = Row, {Acc, {Last, Rev, Root}}) ->
                V = case Entity of Last -> Rev + 1; _ -> 1 end,
                {#{<<"key">> := Physical}, _} = Pair = pg_auth_frame(Seal, Row),
                case Physical of
                    <<Prefix:64/binary, _:64/binary>> ->
                        true = Physical =/= Project orelse V =:= 1,
                        {[Pair | Acc], {Entity, V, Root orelse Physical =:= Project}};
                    <<_:64/binary>> -> {Acc, {Entity, V, Root}}; %% routing ledger
                    <<_:128/binary>> -> {Acc, {Entity, V, Root}}
                end
            end, {[], State}, Rows),
            Reused = transfer_save(Destination, lists:reverse(Batch)),
            transfer_batches(Conn, Seal, Scope, Destination, Next,
                             {Count + length(Batch), Existing + Reused})
    end.

%% INSERT RETURNING supplies this statement's new frames. A second branch
%% reads only preexisting rows in the same PostgreSQL statement snapshot.
%% Authenticate both and match the original texts of the command, with actor,
%% request and receipt. No application key or value is sent to PostgreSQL.
transfer_save(check, _) -> 0;
transfer_save(_, []) -> 0;
transfer_save({postgres, Conn, {Schema, Seal}}, Batch) ->
    Frames = [pg_parameters(Seal, Command, Texts) || {Command, Texts} <- Batch],
    Columns = [[lists:nth(I, Frame) || Frame <- Frames] || I <- lists:seq(1, 4)],
    #{rows := Saved} = pg_cached(Conn, <<"aiv_transfer">>, <<
        "WITH added AS (INSERT INTO ", Schema/binary, ".ledger(" ?AIV_COLUMNS ") "
        "SELECT pg_catalog.unnest($1::bytea[]), pg_catalog.unnest($2::bytea[]), "
        "pg_catalog.unnest($3::bigint[]), pg_catalog.unnest($4::bytea[]) "
        "ON CONFLICT DO NOTHING RETURNING " ?AIV_COLUMNS ") "
        "SELECT false, " ?AIV_COLUMNS " FROM added UNION ALL "
        "SELECT true, " ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE request_id=ANY($1)"
    >>, Columns),
    Expected = maps:from_list(lists:zip(hd(Columns), Batch)),
    true = map_size(Expected) =:= length(Batch),
    {Missing, Reused} = lists:foldl(fun([Old, Id | Rest], {Pending, N}) ->
        {Pair, Next} = maps:take(Id, Pending),
        Pair = pg_auth_frame(Seal, [Id | Rest]),
        {Next, case Old of true -> N + 1; false -> N end}
    end, {Expected, 0}, Saved),
    0 = map_size(Missing),
    Reused.

%% The final source fence is now held. The capture window may overlap the
%% cursor snapshot. A repeated pair must still have byte-identical content.
transfer_tail(_, _, _, []) -> ok;
transfer_tail(Key, Source, Target, Pairs) ->
    Project = doc_project_key(Key),
    transfer_delta({doc_prefix(Key), Project}, Source, Target, lists:uniq(Pairs)),
    {1, _} = row(Project, Target),
    ok.

%% Check each dependency in journal order. Its predecessor must either
%% appear earlier in the batch or already be authenticated on the target.
transfer_delta(_, _, _, []) -> ok;
transfer_delta({Prefix, Project} = Scope, Source, Target, Pairs) ->
    Batch = lists:sublist(Pairs, 16),
    {Required, _} = lists:foldl(fun({Physical, V} = Pair, {Acc, Seen}) ->
        <<Prefix:64/binary, _:64/binary>> = Physical,
        true = Physical =/= Project orelse V =:= 1,
        Previous = {Physical, V - 1},
        Need = case V =:= 1 orelse is_map_key(Previous, Seen) of
            true -> Acc;
            false -> [Previous | Acc]
        end,
        {Need, Seen#{Pair => true}}
    end, {[], #{}}, Batch),
    _ = transfer_read_many(Target, Required),
    _ = transfer_save(Target, transfer_read_many(Source, Batch)),
    transfer_delta(Scope, Source, Target, lists:nthtail(length(Batch), Pairs)).

%% The same indexed read fetches journal entries and the frames they name.
%% Preserve input order and reject a missing or misidentified revision.
transfer_read_many(_, []) -> [];
transfer_read_many({postgres, Conn, {Schema, Seal}}, Pairs) when length(Pairs) =< 16 ->
    Entities = [seal_index(Seal, <<"entity">>, K) || {K, _} <- Pairs],
    Versions = [V || {_, V} <- Pairs],
    #{rows := Rows} = pg_cached(Conn, <<"aiv_transfer_revisions">>, <<
        "SELECT " ?AIV_COLUMNS " FROM ROWS FROM ("
        "pg_catalog.unnest($1::bytea[]), pg_catalog.unnest($2::bigint[])) "
        "WITH ORDINALITY AS wanted(k,v,i) JOIN ", Schema/binary,
        ".ledger ON entity_key=k AND revision=v ORDER BY i"
    >>, [Entities, Versions]),
    true = length(Rows) =:= length(Pairs),
    lists:zipwith(fun({Physical, Revision}, Frame) ->
        {Command, _} = Pair = pg_auth_frame(Seal, Frame),
        {Revision, _} = pg_value(Physical, Command),
        Pair
    end, Pairs, Rows).
-endif.
