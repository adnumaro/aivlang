-ifdef(AIV_SHARDS).
%% The sorted set of stable IDs and routing version are in aiv_shape().
%% Include this primary's identity in key derivation as well. Swapping two
%% URLs, aliasing primaries or opening a shard as a standalone service fails
%% the normal storage proof. A frame cannot be copied to another primary.
shard_keys(Ns, Policy, Id) ->
    true = lists:member(Id, ?AIV_SHARDS),
    seal_keys(<<"postgres/shards/v1", 0, Ns/binary, 0, Id/binary>>, Policy).

shard_env(Id) -> "AIV_DATABASE_URL_" ++ string:uppercase(binary_to_list(Id)).

shard_open(Ns) ->
    Nodes = maps:from_list([{Id, shard_connect(Ns, Id)} || Id <- ?AIV_SHARDS]),
    {shards, Ns, Nodes}.

shard_connect(Ns, Id) ->
    Env = shard_env(Id),
    Seal = shard_keys(Ns, aiv_storage(), Id),
    Storage = {pg_schema(Ns), Seal#{shard_env => Env}},
    Pool = pg_connect(Env, true),
    {ok, ok} = 'Elixir.Postgrex':transaction(Pool, fun(Conn) ->
        pg_start(Conn, Ns, Storage)
    end, [{timeout, 5000}]),
    {postgres, Pool, Storage}.

%% Rendezvous hashing over the complete contract. Availability, credentials,
%% grants and encryption key rotation cannot change the winning primary.
shard_owner(Ns, Key) ->
    {_, Winner} = lists:max([{crypto:hash(sha256,
        [<<"aiv/shards/v1">>, 0, Ns, 0, Key, 0, Id]), Id} || Id <- ?AIV_SHARDS]),
    Winner.

gate_route({{collection, Limit}, Page}, Context, {shards, Ns, Nodes}) ->
    {_, Ns, Digest, {_, Tokens, Records}} = Context,
    _ = gate_lookup(Digest, Tokens),
    Groups = maps:groups_from_list(fun({Key, _}) -> shard_owner(Ns, Key) end,
                                   maps:to_list(Records)),
    Pages = shard_pages(?AIV_SHARDS, Nodes, Context, Page, Groups),
    shard_merge(Pages, Limit);
gate_route({Key, Action}, Context, {shards, Ns, Nodes}) when is_binary(Key) ->
    gate_transaction(Action, Context, maps:get(shard_owner(Ns, Key), Nodes)).

%% Only project creation changes membership. A page acquires a shared lock
%% on each primary in stable order. Immutable metadata read on earlier
%% primaries remains current while we visit later ones. Document writes
%% never acquire this lock. Transactions are nested reads, never a distributed
%% commit. Failure or a stale directory on *any* node discards all pages.
shard_membership(Kind, {postgres, Conn, {Schema, _}}) ->
    Sql = case Kind of
        create -> <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325205, pg_catalog.hashtext($1))">>;
        list -> <<"SELECT pg_catalog.pg_advisory_xact_lock_shared(1095325205, pg_catalog.hashtext($1))">>
    end,
    pg_query(Conn, Sql, [Schema]),
    ok.

shard_pages([], _, _, _, _) -> [];
shard_pages([Id | Rest], Nodes, Context, Page, Groups) ->
    Read = fun({Fingerprint, Tokens, _}, Ns, Digest, Live) ->
        ok = shard_membership(list, Live),
        Local = maps:from_list(maps:get(Id, Groups, [])),
        {Part, read} = Page({Fingerprint, Tokens, Local}, Ns, Digest, Live),
        [Part | shard_pages(Rest, Nodes, Context, Page, Groups)]
    end,
    gate_transaction(Read, Context, maps:get(Id, Nodes)).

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
