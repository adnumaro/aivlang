#!/usr/bin/env escript
%%! +S 2:2 +A 1
-mode(compile).

%% Stand between the Kit and PostgreSQL, as a network would. Hold everything for MS
%% milliseconds in each direction, and count how often the Kit waits for an answer.
%% Usage: delay.escript PORT MS FILE. It prints its own port, and FILE gets a line for
%% each connection that has ended.
main([Port, Ms, File]) ->
    {ok, L} = gen_tcp:listen(0, [binary, {active, false}, {ip, {127,0,0,1}}, {nodelay, true}]),
    {ok, Own} = inet:port(L),
    io:format("~b~n", [Own]),
    accept(L, list_to_integer(Port), list_to_integer(Ms), File).

accept(L, Port, Ms, File) ->
    {ok, Kit} = gen_tcp:accept(L),
    Pid = spawn(fun() ->
        receive go -> ok end,
        {ok, Db} = gen_tcp:connect({127,0,0,1}, Port, [binary, {active, true}, {nodelay, true}]),
        ok = inet:setopts(Kit, [{active, true}]),
        Waits = pass({Kit, later(Kit, Ms)}, {Db, later(Db, Ms)}, 0, db),
        ok = file:write_file(File, [integer_to_binary(Waits), $\n], [append])
    end),
    ok = gen_tcp:controlling_process(Kit, Pid),
    Pid ! go,
    accept(L, Port, Ms, File).

%% A message of the Kit after one of PostgreSQL begins another wait.
pass({Kit, ToKit} = A, {Db, ToDb} = B, Waits, Last) ->
    receive
        {tcp, Kit, Data} ->
            ToDb ! {erlang:monotonic_time(millisecond), Data},
            pass(A, B, case Last of db -> Waits + 1; kit -> Waits end, kit);
        {tcp, Db, Data} ->
            ToKit ! {erlang:monotonic_time(millisecond), Data},
            pass(A, B, Waits, db);
        {tcp_closed, _} ->
            gen_tcp:close(Kit),
            gen_tcp:close(Db),
            Waits
    end.

%% One process for each direction keeps the order of what it holds.
later(To, Ms) -> spawn_link(fun() -> hold(To, Ms) end).

hold(To, Ms) ->
    receive {Came, Data} ->
        timer:sleep(max(0, Came + Ms - erlang:monotonic_time(millisecond))),
        _ = gen_tcp:send(To, Data),
        hold(To, Ms)
    end.
