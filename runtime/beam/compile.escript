#!/usr/bin/env escript
%%! -noinput

%% Compile the Erlang files that the arguments name, as `erlc +deterministic` does, but as
%% many at a time as the VM has schedulers. One process for each file would need the memory
%% of all of them at once.
main(Files) ->
    %% A file that is already compiled is no module of the compiler.
    code:del_path("."),
    case pool(Files, erlang:system_info(schedulers_online), 0, true) of
        true -> ok;
        false -> in_order(Files)
    end.

%% No process prints anything, because their texts would come in any order.
pool([File | Files], Free, Busy, true) when Free > 0 ->
    spawn_monitor(fun() -> exit(compile:file(File, [deterministic])) end),
    pool(Files, Free - 1, Busy + 1, true);
pool(_, _, 0, Good) -> Good;
pool(Files, Free, Busy, Good) ->
    receive
        {'DOWN', _, process, _, {ok, _}} -> pool(Files, Free + 1, Busy - 1, Good);
        {'DOWN', _, process, _, _} -> pool(Files, Free + 1, Busy - 1, false)
    end.

%% Something failed. Do what erlc does with the same files, one after another up to the
%% first that fails, so that its text is the same each time.
in_order(Files) ->
    group_leader(whereis(standard_error), self()),
    {ok, Folder} = file:get_cwd(),
    case erl_compile:compile(["+deterministic" | Files], Folder) of
        ok -> ok;
        {error, Said} -> io:put_chars(standard_error, Said), halt(1);
        {crash, {Class, Reason, Stack}} ->
            io:format(standard_error, "Crash: ~p:~tp\n~tp\n", [Class, Reason, Stack]), halt(2)
    end.
