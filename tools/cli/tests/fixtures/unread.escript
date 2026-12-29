#!/usr/bin/env escript
%%! -noinput
%% Print as a service would, without the entry of a console program. Nobody reads the
%% output. The module is in the current directory, and the answer goes to a file.
-mode(compile).

main([]) ->
    {ok, _, Beam} = compile:file("aiv_rt.erl", [binary]),
    {module, aiv_rt} = code:load_binary(aiv_rt, "", Beam),
    nil = aiv_rt:println(<<"one">>),
    %% A request has a process of its own.
    {Pid, Ref} = spawn_monitor(fun() ->
        exit([aiv_rt:println(<<"two">>) || _ <- lists:seq(1, 100)])
    end),
    receive {'DOWN', Ref, process, Pid, All} -> 100 = length([nil || nil <- All]) end,
    ok = file:write_file("answer", <<"went on">>).
