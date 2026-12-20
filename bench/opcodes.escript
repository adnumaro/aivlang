#!/usr/bin/env escript
%%! -noinput
-mode(compile).
main([Archive, GleamDirectory]) ->
    {ok, Sections} = escript:extract(Archive, []),
    {archive, Bytes} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Bytes, [memory]),
    Reports = [begin
        Name = atom_to_list(M) ++ ".beam",
        AivName = case lists:keymember("aivapp@@" ++ Name, 1, Files) of
            true -> "aivapp@@" ++ Name;
            false -> Name
        end,
        {AivName, Code} = lists:keyfind(AivName, 1, Files),
        A = program(Code, list_to_atom(filename:rootname(AivName))),
        G = program(filename:join(GleamDirectory,Name), M),
        #{module => M, same_instructions => A =:= G, aiv => count(A), gleam => count(G)}
    end || M <- [fee,ledger]],
    io:put_chars([json:encode(Reports),"\n"]).

program(Input, M) ->
    {beam_file,M,_,_,_,Functions} = beam_disasm:file(Input),
    [{F,N,L,[I || I <- Ins, not is_line(I)]} || {function,F,N,L,Ins} <- Functions].

is_line({line,_}) -> true;
is_line(_) -> false.
count(Fns) -> lists:sum([length(Ops) || {_,_,_,Ops} <- Fns]).
