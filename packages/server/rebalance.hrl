-ifdef(AIV_REBALANCE).
%% Only compiled into the operator worker. No directory, keys or project
%% names appear on stdout. Losing the worker is safe at any commit boundary.
rebalance(Name, Mode) ->
    process_flag(sensitive, true),
    try
        Ns = pg_namespace(Name),
        Source = gate_source(),
        Directory = {_, _, Records} = gate_directory(Source, Ns),
        gate_validate(Records),
        {shards, Ns, Nodes} = shard_open(Ns),
        Context = {Ns, Source, Directory, Nodes},
        Keys = lists:sort(maps:keys(Records)),
        Result = case Mode of
            audit -> owner_audit(move_observe(Keys, Context));
            move -> move_plan(Keys, Nodes, Context)
        end,
        io:put_chars([json:encode(Result), $\n])
    catch throw:{aiv_refused, Why} -> seal_stops(seal_refusal(Why, Name));
          _:_ -> halt(74) end.

owner_audit(Current) ->
    Owners = [case State of
        {owner, Id, _} -> Id;
        {resume, From, _, _} -> From
    end || {_, State} <- Current],
    #{projects => length(Owners),
      copying => length([ok || {_, {resume, _, _, _}} <- Current]),
      counts => maps:from_list([{Id, length([ok || Node <- Owners, Node =:= Id])}
                               || Id <- ?AIV_SHARDS])}.

move_plan(Keys, Nodes, Context) ->
    {postgres, Pool, {Schema, _}} = maps:get(hd(?AIV_SHARDS), Nodes),
    %% One planner per namespace. Correctness still depends on the
    %% local generation checks, even if this connection disappears.
    {ok, Result} = pg_transaction(Pool, fun(Conn) ->
        #{rows := [[true]]} = pg_query(Conn, <<
            "SELECT pg_catalog.pg_try_advisory_xact_lock(1095325208,pg_catalog.hashtext($1))"
        >>, [Schema]),
        reconcile(Keys, Context)
    end, [{timeout, infinity}]),
    Result.

move_tx(Id, {Ns, Source, {Fingerprint, _, _}, Nodes}, Action) ->
    {postgres, Pool, Storage} = maps:get(Id, Nodes),
    {ok, Result} = pg_transaction(Pool, fun(Conn) ->
        {ok, _} = pg_authorize(Conn, Storage, Fingerprint),
        Answer = Action({postgres, Conn, Storage}),
        {Fingerprint, _, _} = gate_directory(Source, Ns),
        Answer
    end, [{timeout, 300000}]),
    Result.

move_observe(Keys, Ctx) ->
    %% A reader can see the normal source immediately before preparation
    %% and a later stage on the destination. Refresh exactly once. Never
    %% infer a release from this mixed view.
    try move_view_once(Keys, Ctx)
    catch throw:overlapping_prepare -> move_view_once(Keys, Ctx) end.

move_view_once(Keys, Ctx) ->
    Views = move_views(?AIV_SHARDS, Keys, Ctx),
    [{K, placement([{Id, maps:get(K, View)} || {Id, View} <- Views])} || K <- Keys].

%% Keep a common membership interval like a global HTTP page. A failed
%% observation never repairs data or activates a project as a side effect.
move_views([], _, _) -> [];
move_views([Id | Rest], Keys, {Ns, _, _, _} = Ctx) ->
    move_tx(Id, Ctx, fun(Live) ->
        ok = shard_membership(list, Live),
        [{Id, move_locals(Keys, Ns, Id, Live)} | move_views(Rest, Keys, Ctx)]
    end).

%% A staged receiver may coexist with a copying source or a confirmed
%% release. A staged record alone is never permission to activate.
placement(States) ->
    Owners = [{Id, State} || {Id, State} <- States, State =/= absent,
                              element(1, State) =/= away, element(1, State) =/= staged],
    Stages = [{Id, G, Peer} || {Id, {staged, G, Peer}} <- States],
    Releases = [{G, Peer} || {_, {away, G, Peer}} <- States],
    case {Owners, Stages} of
        {[{Id, {active, G, _}}], []} ->
            true = lists:all(fun({V, To}) -> V < G orelse {V, To} =:= {G, Id} end, Releases),
            true = G =:= 0 orelse lists:member({G, Id}, Releases),
            {owner, Id, G};
        {[{From, {active, G, _}}], [{_, Next, From}]} when Next =:= G + 1 ->
            throw(overlapping_prepare);
        {[{From, {copy, G, To}}], Staged} when Staged =:= []; Staged =:= [{To, G, From}] ->
            true = lists:all(fun({V, _}) -> V < G end, Releases),
            {resume, From, To, G};
        {[], [{To, G, From}]} ->
            {From, {away, G, To}} = lists:keyfind(From, 1, States),
            true = lists:all(fun({V, T}) -> V < G orelse {V, T} =:= {G, To} end, Releases),
            {activate, From, To, G}
    end.

reconcile(Keys, Ctx) ->
    Before = move_observe(Keys, Ctx),
    Pending = [{Key, State} || {Key, State} <- Before, element(1, State) =/= owner],
    Repairs = [case State of
        {resume, From, To, G} -> move_copy(Key, From, To, G, Ctx);
        {activate, From, To, G} -> move_activate(Key, From, To, G, Ctx), {0, 0, 0}
    end || {Key, State} <- Pending],
    Current = case Pending of [] -> Before; _ -> move_observe(Keys, Ctx) end,
    Plans = balance(Current),
    Completed = [begin
        move_prepare(Key, From, To, G, Ctx),
        move_copy(Key, From, To, G, Ctx)
    end || {Key, From, To, G} <- Plans],
    Final = case Plans of [] -> Current; _ -> move_observe(Keys, Ctx) end,
    [] = balance(Final),
    Counts = maps:from_list([{Id, length([ok || {_, {owner, Node, _}} <- Final, Node =:= Id])}
                             || Id <- ?AIV_SHARDS]),
    Stats = Repairs ++ Completed,
    #{projects => length(Keys), moved => length(Plans), resumed => length(Pending),
      counts => Counts, frames => lists:sum([N || {N, _, _} <- Stats]),
      journal => lists:sum([N || {_, N, _} <- Stats]),
      max_handoff_us => lists:max([0 | [T || {_, _, T} <- Stats]])}.

%% Assign the remainder to the busiest primaries. Keep every placement
%% within quota. Break both ties by stable ID and move the first excess
%% keys in lexical order. This minimizes transfers for equal project cost.
balance(Current) ->
    Groups = maps:groups_from_list(fun({_, {owner, Id, _}}) -> Id end, Current),
    Size = length(?AIV_SHARDS),
    Base = length(Current) div Size,
    Ranked = lists:sort([{-length(maps:get(Id, Groups, [])), Id} || Id <- ?AIV_SHARDS]),
    Quotas = [{Id, -Neg - Base - Extra} || {{Neg, Id}, I} <- lists:zip(Ranked, lists:seq(1, Size)),
        Extra <- [case I =< length(Current) rem Size of true -> 1; false -> 0 end]],
    Give = lists:append([lists:sublist(maps:get(Id, Groups), N) || {Id, N} <- Quotas, N > 0]),
    Need = lists:append([lists:duplicate(-N, Id) || {Id, N} <- Quotas, N < 0]),
    [{Key, From, To, G + 1} || {{Key, {owner, From, G}}, To} <- lists:zip(Give, Need)].

move_mark(Key, Phase, G, Peer, Live) ->
    move_append(move_key(Key), #{<<"phase">> => Phase, <<"generation">> => G,
                                 <<"peer">> => Peer}, Live).

move_prepare(Key, From, To, G, {Ns, _, _, _} = Ctx) ->
    move_tx(From, Ctx, fun(Src) ->
        ok = move_lock(Key, exclusive, Src),
        {active, Prior, _} = move_local(Key, Ns, From, Src),
        G = Prior + 1,
        move_mark(Key, <<"copy">>, G, To, Src)
    end).

%% Copy a stable cursor while users keep writing. Their transaction
%% pointers are ordered by commit. Drain most of them before fencing.
%% The target commits its entire verified history and dormant stage FIRST.
%% If the source transaction then aborts, its journal stays open for retry.
move_copy(Key, From, To, G, {Ns, _, _, _} = Ctx) ->
    Log = move_log(Key, G),
    {Count, Tail, Fence} = move_tx(From, Ctx, fun(Src) ->
        {copy, G, To} = move_local(Key, Ns, From, Src),
        {First, _} = row(Log, Src),
        Stats = move_tx(To, Ctx, fun(Dst) ->
            Allowed = move_local(Key, Ns, To, Dst),
            case Allowed of
                absent -> ok;
                {away, V, _} when V < G -> ok;
                {staged, G, From} -> ok
            end,
            N = transfer_copy(Key, Src, Dst),
            {Caught, Drained} = move_catch_up(Key, Log, First, Src, Dst, 3),
            Start = erlang:monotonic_time(microsecond),
            ok = move_lock(Key, exclusive, Src),
            {copy, G, To} = move_local(Key, Ns, From, Src),
            ok = move_lock(Key, exclusive, Dst),
            Allowed = move_local(Key, Ns, To, Dst),
            {_, Last} = move_drain(Key, Log, Caught, Src, Dst),
            ok = move_mark(Key, <<"staged">>, G, From, Dst),
            {N, Drained + Last, Start}
        end),
        ok = shard_membership(create, Src),
        ok = move_mark(Key, <<"away">>, G, To, Src),
        Stats
    end),
    ok = move_activate(Key, From, To, G, Ctx),
    {Count, Tail, erlang:monotonic_time(microsecond) - Fence}.

%% Avoid waiting for a hot stream to go idle forever.
move_catch_up(Key, Log, Start, Src, Dst, Budget) ->
    case move_drain(Key, Log, Start, Src, Dst) of
        {End, N} when N > 1, Budget > 1 ->
            {Caught, Rest} = move_catch_up(Key, Log, End, Src, Dst, Budget - 1),
            {Caught, N + Rest};
        Result -> Result
    end.

move_drain(Key, Log, Start, Src, Dst) ->
    {End, _} = row(Log, Src),
    true = End >= Start,
    {End, move_slice(Key, Log, Start, End, Src, Dst, 0)}.

move_slice(_, _, End, End, _, _, Total) -> Total;
move_slice(Key, Log, Start, End, Src, Dst, Total) ->
    Next = min(Start + 16, End),
    Logs = transfer_read_many(Src, [{Log, V} || V <- lists:seq(Start + 1, Next)]),
    Pairs = lists:flatmap(fun({#{<<"value">> := #{<<"changes">> := Delta}}, _}) ->
        lists:map(fun([Physical, R]) when is_integer(R), R > 0 -> {Physical, R} end, Delta)
    end, Logs),
    ok = transfer_tail(Key, Src, Dst, Pairs),
    move_slice(Key, Log, Next, End, Src, Dst, Total + length(Pairs)).

%% Confirm a committed release on the source, then consume exactly the
%% matching stage. A late retry cannot activate an older generation.
move_activate(Key, From, To, G, {Ns, _, _, _} = Ctx) ->
    move_tx(From, Ctx, fun(Src) ->
        {away, G, To} = move_local(Key, Ns, From, Src),
        move_tx(To, Ctx, fun(Dst) ->
            ok = move_lock(Key, exclusive, Dst),
            {staged, G, From} = move_local(Key, Ns, To, Dst),
            ok = shard_membership(create, Dst),
            move_mark(Key, <<"active">>, G, From, Dst)
        end)
    end).
-endif.
