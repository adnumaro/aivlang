-ifdef(AIV_SHARDS).
%% The sorted set of stable IDs and routing version are in aiv_shape().
%% Each primary has keys of its own, bound to its identity as well. Swapping two
%% URLs, aliasing primaries or opening a shard as a standalone service opens no
%% keys. A frame cannot be copied to another primary.
shard_scope(Ns, Id) ->
    true = lists:member(Id, ?AIV_SHARDS),
    seal_scope([<<"postgres">>, Ns, Id]).

shard_env(Id) -> "AIV_DATABASE_URL_" ++ string:uppercase(binary_to_list(Id)).

%% A project moves with its history, and with the references to people in it. So
%% all primaries take the key for the references from the first one.
shard_open(Ns) ->
    [{_, {postgres, _, {_, #{refers := Refers}}}} | _] = Open = [{Id, shard_connect(Ns, Id)} || Id <- ?AIV_SHARDS],
    ok = shard_hints(),
    {shards, Ns, #{Id => {postgres, Pool, {Schema, Seal#{refers := Refers}}} || {Id, {postgres, Pool, {Schema, Seal}}} <- Open}}.

shard_connect(Ns, Id) ->
    Env = shard_env(Id),
    Pool = pg_connect(Env, true),
    {ok, {Schema, Seal}} = pg_transaction(Pool, fun(Conn) ->
        pg_begin(Conn, Ns, shard_scope(Ns, Id))
    end, [{timeout, 5000}]),
    {postgres, Pool, {Schema, Seal#{shard_env => Env}}}.

%% Rendezvous hashing over the complete contract. Availability, credentials,
%% grants and encryption key rotation cannot change the winning primary.
shard_owner(Ns, Key) ->
    {_, Winner} = lists:max([{crypto:hash(sha256,
        [<<"aiv/shards/v1">>, 0, Ns, 0, Key, 0, Id]), Id} || Id <- ?AIV_SHARDS]),
    Winner.

-ifdef(AIV_REBALANCE).
%% One bounded table per host. A collision evicts a hint, never a project.
%% Only a digest, primary ID and confirmed positive generation are retained.
shard_hints() ->
    aiv_owner_hints = ets:new(aiv_owner_hints, [named_table, public, {read_concurrency, true}]),
    ok.

%% A redirect is a hint, never a lease. Recheck the new primary inside
%% the same guarded transaction as the action. Never hold a connection
%% on one primary while following a project to another.
gate_route({{collection, Limit}, Page}, Context, {shards, _, Nodes}) ->
    {_, _, Digest, {_, Tokens, Records}} = Context,
    Actor = gate_lookup(Digest, Tokens),
    Visible = maps:filter(fun(Key, Grant) ->
        Key =/= <<".">> andalso Key =/= <<"..">> andalso gate_role(Actor, Grant) =/= denied
    end, Records),
    Read = fun() -> shard_pages(?AIV_SHARDS, Nodes, Context, Page, Visible) end,
    shard_complete(Read, maps:keys(Visible), Limit, 0);
gate_route({Key, Action}, {_, Ns, Digest, {_, _, Records} = Directory} = Context, {shards, Ns, Nodes})
        when is_binary(Key) ->
    %% Nobody makes the host look for a project that the file does not name. Where everybody may
    %% read a part of one, the action itself says who gets what.
    _ = gate_lookup(Key, Records),
    _ = gate_open() orelse gate_known(Directory, Digest, Key),
    Visit = fun(Id, Minimum) ->
        shard_attempt(Key, Id, Minimum, Action, Context, maps:get(Id, Nodes))
    end,
    <<Slot:12, _/bitstring>> = Hash = crypto:hash(sha256, [Ns, 0, Key]),
    {Start, Floor} = case ets:lookup(aiv_owner_hints, Slot) of
        [{_, Hash, Node, Generation}] -> {Node, Generation};
        _ -> {shard_owner(Ns, Key), 0}
    end,
    {served, Owner, G, Answer} = shard_follow(Visit, Start, Floor, 0),
    case G > Floor of
        true -> ets:insert(aiv_owner_hints, {Slot, Hash, Owner, G});
        false -> ok
    end,
    Answer.

shard_attempt(Key, Id, Minimum, Action, Context, Node) ->
    %% Only a failure to enter the guarded transaction permits discovery.
    %% This flag survives a throw, including a lost reply to COMMIT. Never
    %% repeat an action or hide a bad marker behind a second connection.
    Entered = atomics:new(1, []),
    Route = fun(Directory, Ns, Digest, {postgres, Conn, {Schema, Seal}} = Live) ->
        atomics:put(Entered, 1, 1),
        ok = move_lock(Key, shared, Live),
        case move_entry(Key, Ns, Id, Live) of
            {{active, G}, Capture} when G >= Minimum ->
                Active = {postgres, Conn, {Schema, Seal#{move_generation => G}}},
                {served, Id, G, move_capture(Capture, Active, fun() ->
                    Action(Directory, Ns, Digest, Active)
                end)};
            {{away, G, Target}, _} when G > Minimum -> {redirect, G, Target};
            _ -> pending
        end
    end,
    try gate_transaction(Route, Context, Node)
    catch Class:Reason:Stack ->
        case atomics:get(Entered, 1) of
            0 -> {unavailable, {Class, Reason, Stack}};
            1 -> erlang:raise(Class, Reason, Stack)
        end
    end.

%% An unavailable primary may have handed off this project. A different
%% primary must prove a strictly newer generation. An absent marker, a
%% staged copy or an old release cannot authorize an operation.
shard_discover([], _, _, {Class, Reason, Stack}) -> erlang:raise(Class, Reason, Stack);
shard_discover([Id | Rest], Visit, Minimum, Failure) ->
    case Visit(Id, Minimum + 1) of
        {served, _, _, _} = Done -> Done;
        {redirect, _, _} = Next -> Next;
        _ -> shard_discover(Rest, Visit, Minimum, Failure)
    end.

shard_follow(Visit, Id, Minimum, Attempt) when Attempt < 16 ->
    Result = case Visit(Id, Minimum) of
        {unavailable, Failure} -> shard_discover(?AIV_SHARDS -- [Id], Visit, Minimum, Failure);
        Other -> Other
    end,
    case Result of
        {served, _, _, _} -> Result;
        {redirect, G, Target} -> shard_follow(Visit, Target, G, Attempt + 1);
        pending ->
            shard_pause(Attempt),
            shard_follow(Visit, Id, Minimum, Attempt + 1)
    end;
shard_follow(_, _, _, _) -> error(unresolved_owner).

%% Release commits before activation. A page may see this gap even with
%% every membership lock held. Drop the whole observation before retrying.
shard_pause(Attempt) when Attempt < 10 -> timer:sleep(min(100, 5 bsl Attempt));
shard_pause(_) -> error(unresolved_owner).

shard_complete(Read, Keys, Limit, Attempt) ->
    Pages = Read(),
    case lists:all(fun(Key) -> shard_covered(Key, Pages) end, Keys) of
        true -> shard_merge([Part || {_, _, Part} <- Pages], Limit);
        false ->
            shard_pause(Attempt),
            shard_complete(Read, Keys, Limit, Attempt + 1)
    end.

shard_covered(Key, Pages) ->
    States = [{Id, maps:get(Key, Entries)} || {Id, Entries, _} <- Pages],
    case [{G, Id} || {Id, {active, G}} <- States] of
        [] -> false;
        [{G, Id}] ->
            Releases = [{V, Target} || {_, {away, V, Target}} <- States],
            lists:all(fun({V, Target}) -> V < G orelse {V, Target} =:= {G, Id} end, Releases)
                andalso (G =:= 0 orelse lists:member({G, Id}, Releases));
        _ -> error(duplicate_owner)
    end.

shard_pages([], _, _, _, _) -> [];
shard_pages([Id | Rest], Nodes, Context, Page, Visible) ->
    Read = fun({Fingerprint, Tokens, _}, Ns, Digest, Live) ->
        ok = shard_membership(list, Live),
        Entries = move_states(maps:keys(Visible), Ns, Id, Live),
        Local = maps:with([K || K := {active, _} <- Entries], Visible),
        {Part, read} = Page({Fingerprint, Tokens, Local}, Ns, Digest, Live),
        [{Id, Entries, Part} | shard_pages(Rest, Nodes, Context, Page, Visible)]
    end,
    gate_transaction(Read, Context, maps:get(Id, Nodes)).
-else.
shard_hints() -> ok.

gate_route({{collection, Limit}, Page}, Context, {shards, Ns, Nodes}) ->
    {_, Ns, Digest, {_, Tokens, Records}} = Context,
    _ = gate_lookup(Digest, Tokens),
    Groups = maps:groups_from_list(fun({Key, _}) -> shard_owner(Ns, Key) end,
                                   maps:to_list(Records)),
    Pages = shard_pages(?AIV_SHARDS, Nodes, Context, Page, Groups),
    shard_merge(Pages, Limit);
gate_route({Key, Action}, Context, {shards, Ns, Nodes}) when is_binary(Key) ->
    gate_transaction(Action, Context, maps:get(shard_owner(Ns, Key), Nodes)).

shard_pages([], _, _, _, _) -> [];
shard_pages([Id | Rest], Nodes, Context, Page, Groups) ->
    Read = fun({Fingerprint, Tokens, _}, Ns, Digest, Live) ->
        ok = shard_membership(list, Live),
        Local = maps:from_list(maps:get(Id, Groups, [])),
        {Part, read} = Page({Fingerprint, Tokens, Local}, Ns, Digest, Live),
        [Part | shard_pages(Rest, Nodes, Context, Page, Groups)]
    end,
    gate_transaction(Read, Context, maps:get(Id, Nodes)).
-endif.

%% Creation and ownership changes take the exclusive membership lock.
%% Pages acquire shared locks in stable order. Immutable metadata read on
%% earlier primaries remains current while we visit later ones. Document
%% edits never acquire this lock. Transactions are nested reads, never a
%% distributed commit. Failure or a stale directory discards every page.
shard_membership(Kind, {postgres, Conn, {Schema, _}}) ->
    Sql = case Kind of
        create -> <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325205, pg_catalog.hashtext($1))">>;
        list -> <<"SELECT pg_catalog.pg_advisory_xact_lock_shared(1095325205, pg_catalog.hashtext($1))">>
    end,
    pg_cached(Conn, <<"aiv_membership">>, Sql, [Schema]),
    ok.

%% Each local page authenticates its own lookahead. A full single-primary
%% page can still have a successor even when the merged count equals Limit.
shard_merge(Pages, Limit) ->
    Rows = lists:sort([{K, Row} || #{<<"items">> := Items} <- Pages,
                                  #{<<"key">> := K} = Row <- Items]),
    Items = [Row || {_, Row} <- lists:sublist(Rows, Limit)],
    More = length(Rows) > Limit orelse
        lists:any(fun(#{<<"next">> := Next}) -> Next =/= null end, Pages),
    Cursor = case More of
        true -> maps:get(<<"key">>, lists:last(Items));
        false -> null
    end,
    {#{<<"items">> => Items, <<"next">> => Cursor}, read}.
-endif.
