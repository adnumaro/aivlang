#!/usr/bin/env escript
%% Exercise the exact operator planner without compiling a database host.
-mode(compile).
main([]) ->
    rand:seed(exsss, {31, 11, 9}),
    cold_routes(),
    lists:foreach(fun check/1, lists:seq(2, 8)).

server_file(Name) ->
    filename:join([filename:dirname(escript:script_name()), "../../../../packages/server", Name]).

cold_routes() ->
    Defs = ['AIV_REBALANCE', {'AIV_SHARDS', [a,b,c]}],
    {ok, Route} = epp:parse_file(server_file("shards.hrl"), [], Defs),
    {ok, Planner} = epp:parse_file(server_file("rebalance.hrl"), [], Defs),
    Functions = [shard_follow, shard_discover, shard_pause, placement],
    {ok, routes, Beam} = compile:forms([
        {attribute, 1, module, routes},
        {attribute, 2, export, [{shard_follow,4}, {placement,1}]} |
        [F || {function, _, Name, _, _} = F <- Route ++ Planner, lists:member(Name, Functions)]
    ]),
    {module, routes} = code:load_binary(routes, "routes", Beam),
    States = [{a, {away,1,b}}, {b, {away,2,c}}, {c, {active,2,b}}],
    {owner,c,2} = routes:placement(States),
    try routes:placement([{a,{active,0,a}}, {b,{staged,1,a}}, {c,absent}]) of
        _ -> error(accepted_mixed_observation)
    catch throw:overlapping_prepare -> ok end,
    Visit = fun
        (a, _) -> {unavailable, {error, down, []}};
        (b, Floor) when Floor < 2 -> {redirect,2,c};
        (c, Floor) when Floor =< 2 -> {served,c,2,ok};
        (_, _) -> pending
    end,
    {served,c,2,ok} = routes:shard_follow(Visit,a,0,0),
    {served,c,2,ok} = routes:shard_follow(Visit,b,1,0),
    try routes:shard_follow(Visit,a,2,0) of
        _ -> error(stale_generation)
    catch error:down -> ok end.

check(N) ->
    Ids = lists:seq(1, N),
    {ok, Forms} = epp:parse_file(server_file("rebalance.hrl"), [],
        ['AIV_REBALANCE', {'AIV_SHARDS', Ids}]),
    Module = list_to_atom("placement_" ++ integer_to_list(N)),
    {ok, Module, Beam} = compile:forms([
        {attribute, 1, module, Module}, {attribute, 2, export, [{balance, 1}]} |
        [F || {function, _, balance, 1, _} = F <- Forms]
    ]),
    {module, Module} = code:load_binary(Module, "planner", Beam),
    [begin
        Current = [{K, {owner, rand:uniform(Used), K}} || K <- lists:seq(1, Total)],
        Plan = Module:balance(Current),
        %% Every excess over the floor must move except for the available
        %% remainder slots, at most one per overloaded primary.
        Floor = Total div N,
        Extras = [C - Floor || C <- counts(Ids, Current), C > Floor],
        Minimum = lists:sum(Extras) - min(length(Extras), Total rem N),
        Minimum = length(Plan),
        Updated = lists:foldl(fun({K, From, To, G}, Map) ->
            {owner, From, K} = maps:get(K, Map),
            true = From =/= To andalso lists:member(To, Ids) andalso G =:= K + 1,
            Map#{K := {owner, To, G}}
        end, maps:from_list(Current), Plan),
        Final = lists:sort(maps:to_list(Updated)),
        [] = Module:balance(Final),
        Counts = counts(Ids, Final),
        true = lists:max(Counts) - lists:min(Counts) =< 1
    end || Used <- Ids, Total <- lists:seq(0, 64)].

counts(Ids, Assignments) ->
    [length([K || {K, {owner, Node, _}} <- Assignments, Node =:= Id]) || Id <- Ids].
