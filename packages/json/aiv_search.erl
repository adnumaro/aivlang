%% One pattern search with a budget of work. It starts processes, which the check
%% of a program's modules refuses (runtime/beam/apply.erl). So the Kit trusts this
%% module by name, and it holds nothing else. It takes data and no function.
-module(aiv_search).
-export([run/4]).

%% The search reports its own reductions, so the load of the machine decides
%% nothing. A second process looks at it, ends it past the budget and ends with
%% the caller. The caller has no link and gets one message.
run(Text, Pattern, Limits, Budget) ->
    Caller = self(),
    Search = fun() ->
        Fits = try re:run(Text, Pattern, Limits) =:= match catch error:_ -> false end,
        {_, Used} = process_info(self(), reductions),
        exit({Fits, Used})
    end,
    {_, Watch} = spawn_monitor(fun() ->
        process_flag(trap_exit, true),
        monitor(process, Caller),
        exit(watch(Search, spawn_link(Search), Budget, 0))
    end),
    receive {'DOWN', Watch, _, _, Fits} -> Fits =:= true end.
%% A look adds up to 20 reductions to the search. So the watch allows 100 for each,
%% and a search that fits thanks to them runs again and nobody looks.
watch(Search, Pid, Budget, Looks) ->
    Allowed = Budget + 100 * Looks,
    receive
        {'EXIT', Pid, {true, Used}} when Used > Budget, Used =< Allowed ->
            Again = spawn_link(Search),
            receive {'EXIT', Again, {true, Exact}} -> Exact =< Budget; _ -> false end;
        {'EXIT', Pid, {true, Used}} -> Used =< Budget;
        _ -> false
    after 5 + 5 * Looks ->
        case process_info(Pid, reductions) of
            {_, Used} when Used > Allowed -> false;
            _ -> watch(Search, Pid, Budget, Looks + 1)
        end
    end.
