#!/usr/bin/env escript
%%! -noinput
%% Ask the module that keeps values directly. It is in the current directory.
-mode(compile).

main(_) ->
    {ok, _, Beam} = compile:file("aiv_value.erl", [binary]),
    {module, aiv_value} = code:load_binary(aiv_value, "", Beam),
    [begin
        [persistent_term:erase(Key) || {{aiv_value, _, _} = Key, _} <- persistent_term:get()],
        Test(counters:new(1, [])),
        [] = working()
    end || Test <- [fun once/1, fun quick/1, fun failure/1, fun ended/1, fun limit/1, fun left/1, fun cycles/1, fun keys/1]],
    io:format("ok~n").

-define(KEY, {aiv_value, m, value}).

value(Compute) -> aiv_value:kept(?KEY, Compute).

%% A value that counts how often somebody computes it. The computation goes on until
%% the test releases it, so no test depends on how fast the computer is.
held(Runs) -> held(Runs, fun() -> lists:seq(1, 1000) end).
held(Runs, Ends) -> fun() -> counters:add(Runs, 1, 1), receive release -> Ends() end end.

%% Let the computation end when N processes wait for it. Each of them monitors it.
release(N) ->
    Worker = worker(),
    case process_info(Worker, monitored_by) of
        {monitored_by, All} when length(All) =:= N -> Worker ! release;
        _ -> erlang:yield(), release(N)
    end.

%% N processes that use the value at the same moment, each with its answer or its failure.
together(N, Compute) ->
    use([fun() -> receive go -> ok end, value(Compute) end || _ <- lists:seq(1, N)]).

use(Uses) ->
    Parent = self(),
    Pids = [spawn(fun() -> Parent ! {self(), try {value, Use()} catch C:R -> {C, R} end} end) || Use <- Uses],
    [Pid ! go || Pid <- Pids],
    Pids.

%% A message copies a value, but not one that the program keeps.
answers(Pids) -> [receive {Pid, Answer} -> Answer end || Pid <- Pids].

%% The processes that compute a value now.
working() -> [whereis(Name) || Name <- registered(), lists:prefix("aiv_value ", atom_to_list(Name))].

worker() -> case working() of [Pid] -> Pid; [] -> erlang:yield(), worker() end.

%% A thousand processes, one computation and one term.
once(Runs) ->
    Uses = together(1000, held(Runs)),
    release(1000),
    Answers = answers(Uses),
    1 = counters:get(Runs, 1),
    Kept = persistent_term:get(?KEY),
    true = lists:all(fun({value, Value}) -> erts_debug:same(Value, Kept) end, Answers),
    true = erts_debug:same(Kept, value(held(Runs))),
    1 = counters:get(Runs, 1).

%% A value that is ready at once can be there before the last process asks for the lock.
quick(Runs) ->
    [begin
        Quick = fun() -> counters:add(Runs, 1, 1), N end,
        Expected = lists:duplicate(50, {value, N}),
        Use = fun() -> receive go -> ok end, aiv_value:kept({aiv_value, m, list_to_atom("v" ++ integer_to_list(N))}, Quick) end,
        Expected = answers(use(lists:duplicate(50, Use))),
        N = counters:get(Runs, 1)
    end || N <- lists:seq(1, 500)].

%% Each waiting process gets the failure as it was. Nothing is kept, so the next use starts again.
failure(Runs) ->
    [begin
        Before = counters:get(Runs, 1),
        Fails = held(Runs, fun() -> erlang:Class({stopped, "here"}) end),
        Expected = lists:duplicate(100, {Class, {stopped, "here"}}),
        Uses = together(100, Fails),
        release(100),
        Expected = answers(Uses),
        Computed = counters:get(Runs, 1) - Before,
        1 = Computed,
        Next = together(1, Fails),
        release(1),
        [{Class, {stopped, "here"}}] = answers(Next),
        2 = counters:get(Runs, 1) - Before,
        none = persistent_term:get(?KEY, none)
    end || Class <- [error, exit, throw]],
    Fails = fun() -> error(stopped) end,
    %% The stack is the one of the computation.
    [{?MODULE, _, _, _} | _] = try value(Fails) catch error:stopped:Stack -> Stack end,
    [1 | _] = value(fun() -> lists:seq(1, 1000) end).

%% Somebody ends the process that computes. Another one takes over, and all get the value.
ended(Runs) ->
    Uses = together(100, held(Runs)),
    First = worker(),
    Ref = monitor(process, First),
    exit(First, kill),
    receive {'DOWN', Ref, process, First, killed} -> ok end,
    release(100),
    Answers = answers(Uses),
    true = lists:all(fun({value, [1 | _]}) -> true; (_) -> false end, Answers),
    2 = counters:get(Runs, 1).

%% The value has to fit in the heap of the first caller. One with more room gets it.
limit(Runs) ->
    Large = fun() -> counters:add(Runs, 1, 1), lists:seq(1, 1000000) end,
    Small = #{size => 10000, kill => true, error_logger => false},
    {Pid, Ref} = spawn_opt(fun() -> value(Large) end, [monitor, {max_heap_size, Small}]),
    receive {'DOWN', Ref, process, Pid, killed} -> ok end,
    2 = counters:get(Runs, 1),
    none = persistent_term:get(?KEY, none),
    [1 | _] = value(Large),
    3 = counters:get(Runs, 1).

%% A service ends a request after a second. The value belongs to the program, so its
%% computation goes on, and a later use finds it.
left(Runs) ->
    [Pid] = together(1, held(Runs)),
    Ref = monitor(process, Pid),
    Worker = worker(),
    exit(Pid, kill),
    receive {'DOWN', Ref, process, Pid, killed} -> ok end,
    true = is_process_alive(Worker),
    End = monitor(process, Worker),
    Worker ! release,
    receive {'DOWN', End, process, Worker, normal} -> ok end,
    [1 | _] = value(held(Runs)),
    1 = counters:get(Runs, 1).

%% Values that need each other fail, whichever processes meet, and none of them waits for ever.
cycles(_) ->
    Need = fun(Names) ->
        Ring = lists:zip(Names, tl(Names) ++ [hd(Names)]),
        fun Use(Name) ->
            {_, Next} = lists:keyfind(Name, 1, Ring),
            aiv_value:kept({aiv_value, m, Name}, fun() -> Use(Next) end)
        end
    end,
    [begin
        Use = Need(Names),
        Uses = use([fun() -> Use(Name) end || _ <- [1, 2, 3], Name <- Names]),
        %% Any value of the circle can be the one that finds it. The sentence starts there.
        Says = [sentence(Tail ++ Head) || N <- lists:seq(1, length(Names)), {Head, Tail} <- [lists:split(N - 1, Names)]],
        true = lists:all(fun({error, {needs_itself, Text}}) -> lists:member(Text, Says) end, answers(Uses))
    end || _ <- lists:seq(1, 300), Names <- [[a], [a, b], [a, b, c, d]]],
    %% Two values that need the same third one are no cycle.
    Both = fun(Name) -> aiv_value:kept({aiv_value, m, Name}, fun() -> value(fun() -> timer:sleep(5), 7 end) end) end,
    Sevens = lists:duplicate(6, {value, 7}),
    Sevens = answers(use([fun() -> Both(Name) end || Name <- [e, f, g, e, f, g]])).

sentence([a]) -> <<"m.a needs itself, so it cannot be computed. Remove this use.">>;
sentence([A, B]) ->
    iolist_to_binary(io_lib:format("m.~s needs m.~s, and m.~s needs m.~s, so neither can be computed. Remove one of these uses.", [A, B, B, A]));
sentence([A, B, C, D]) ->
    iolist_to_binary(io_lib:format("m.~s needs m.~s, m.~s needs m.~s, m.~s needs m.~s, and m.~s needs m.~s, so none of them can be computed. Remove one of these uses.",
        [A, B, B, C, C, D, D, A])).

%% What the host stores has a key of another shape.
keys(_) ->
    persistent_term:put(delivery_answers, secret),
    persistent_term:put({aiv_rt, once_owner}, secret),
    [refused = try aiv_value:kept(Other, fun() -> taken end) catch error:function_clause -> refused end
     || Other <- [delivery_answers, {aiv_rt, once_owner}, {aiv_value, m}, {aiv_value, "m", value}, {aiv_value, m, {value}}]],
    secret = persistent_term:get(delivery_answers),
    secret = persistent_term:get({aiv_rt, once_owner}),
    %% The longest names that Erlang takes.
    Long = {aiv_value, list_to_atom(lists:duplicate(255, $m)), list_to_atom(lists:duplicate(255, $n))},
    7 = aiv_value:kept(Long, fun() -> 7 end).
