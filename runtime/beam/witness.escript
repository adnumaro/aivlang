#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% All inputs come from one private staging directory populated by the Kit.
%% Load only its just-built archive. Never invoke the entry wrapper.
main([]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("program.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files),
    {ok, Request} = file:read_file("request.json"),
    [Module, Function, Cases] = json:decode(Request),
    M = binary_to_existing_atom(Module, utf8),
    F = binary_to_existing_atom(Function, utf8),
    true = erlang:function_exported(M, F, length(hd(Cases))),
    Parent = self(),
    Heap = #{size => 1000000, kill => true, error_logger => false,
             include_shared_binaries => true},
    {Pid, Ref} = spawn_opt(fun() ->
        Votes = [case apply(M, F, [argument(V) || V <- Args]) of
                     true -> 1;
                     false -> 0
                 end || Args <- Cases],
        Parent ! {self(), list_to_binary(Votes)}
    end, [monitor, {max_heap_size, Heap}]),
    receive
        {Pid, Result} -> ok = file:write_file("votes", Result, [exclusive]);
        {'DOWN', Ref, process, Pid, _} -> halt(70)
    after 2000 -> halt(70)
    end.

%% Unused variants may be absent from the compiled atom table. Tags here
%% come only from the checked declarations in the Kit's bounded request.
argument(V) when is_boolean(V) -> V;
argument(Tag) when is_binary(Tag), byte_size(Tag) =< 255 -> binary_to_atom(Tag, utf8).
