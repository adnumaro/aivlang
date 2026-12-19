#!/usr/bin/env escript
%%! -noinput
main([]) ->
    %% Exclude the staging directory while resolving OTP module names.
    code:del_path("."),
    Files = lists:sort(filelib:wildcard("*.beam")),
    lists:foreach(fun(File) ->
        Name = list_to_atom(filename:rootname(File)),
        case code:which(Name) of
            non_existing -> ok;
            _ -> io:format(standard_error, "Module name reserved by OTP: ~s~n", [Name]), halt(1)
        end
    end, Files),
    ok = escript:create("program.escript",
        [shebang, {comment, "generated"}, {emu_args, "-escript main aiv_entry"},
         {archive, Files, []}]).
