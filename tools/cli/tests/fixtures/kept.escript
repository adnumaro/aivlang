#!/usr/bin/env escript
%%! -noinput
%% Ask the module that keeps values directly. It is in the current directory.
-mode(compile).

main(_) ->
    {ok, _, Beam} = compile:file("aiv_value.erl", [binary]),
    {module, aiv_value} = code:load_binary(aiv_value, "", Beam),
    Key = {aiv_value, m, value},
    Runs = counters:new(1, []),
    Fails = fun() -> counters:add(Runs, 1, 1), error(stopped) end,
    %% A failure is the same each time, and so is a process that ends on the way.
    [stopped = try aiv_value:kept(Key, Fails) catch error:Why -> Why end || _ <- [1, 2]],
    2 = counters:get(Runs, 1),
    Endless = fun() -> aiv_value:kept(Key, fun() -> counters:add(Runs, 1, 1), lists:seq(1, 1000000) end) end,
    [begin
        {Pid, Ref} = spawn_opt(Endless, [monitor, {max_heap_size, #{size => 10000, kill => true, error_logger => false}}]),
        receive {'DOWN', Ref, process, Pid, killed} -> ok end
    end || _ <- [1, 2]],
    4 = counters:get(Runs, 1),
    none = persistent_term:get(Key, none),
    %% The next use computes the value, and the one after it finds it.
    Computes = fun() -> counters:add(Runs, 1, 1), lists:seq(1, 1000) end,
    First = aiv_value:kept(Key, Computes),
    true = erts_debug:same(First, aiv_value:kept(Key, Computes)),
    5 = counters:get(Runs, 1),
    %% OTP does nothing when an equal value arrives late.
    ok = persistent_term:put(Key, lists:seq(1, 1000)),
    true = erts_debug:same(First, persistent_term:get(Key)),
    %% What the host stores has a key of another shape.
    persistent_term:put(delivery_answers, secret),
    persistent_term:put({aiv_rt, once_owner}, secret),
    [refused = try aiv_value:kept(Other, fun() -> taken end) catch error:function_clause -> refused end
     || Other <- [delivery_answers, {aiv_rt, once_owner}, {aiv_value, m}, {aiv_value, "m", value}, {aiv_value, m, {value}}]],
    secret = persistent_term:get(delivery_answers),
    secret = persistent_term:get({aiv_rt, once_owner}),
    io:format("ok~n").
