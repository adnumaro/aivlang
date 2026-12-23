#!/usr/bin/env escript
%% Print the modules of an archive, and each call from them to a module that
%% neither the archive nor OTP has.
main([Path]) ->
    {ok, Sections} = escript:extract(Path, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    Beams = [{filename:rootname(Name), Bytes} || {Name, Bytes} <- Files, filename:extension(Name) =:= ".beam"],
    io:format("~s~n", [lists:join(" ", ["modules" | lists:sort([Name || {Name, _} <- Beams])])]),
    Calls = lists:usort([atom_to_list(Module) || {_, Bytes} <- Beams,
        {ok, {_, [{imports, Imports}]}} <- [beam_lib:chunks(Bytes, [imports])],
        {Module, _, _} <- Imports,
        not lists:keymember(atom_to_list(Module), 1, Beams),
        code:which(Module) =:= non_existing]),
    io:format("~s~n", [lists:join(" ", ["calls into the program" | Calls])]).
