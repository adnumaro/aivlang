#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Compute one pure application operation for the dispatcher. The dispatcher
%% starts this process without a credential, a database address or a key. The
%% file request holds the operation and its arguments. The file result is the
%% only answer. Never load the host, the client or the entry wrapper.
main([Program]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract(Program, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        case {filename:extension(Path), filename:rootname(Path)} of
            {".beam", Name} when Name =/= "aiv_entry", Name =/= "aiv_outbound" ->
                {module, _} = code:load_binary(list_to_atom(Name), Path, Bytes);
            _ -> ok
        end
    end, Files),
    {ok, Request} = file:read_file("request"),
    {Module, Function, Arguments} = binary_to_term(Request),
    Parent = self(),
    Heap = #{size => 4000000, kill => true, error_logger => false},
    {Pid, Ref} = spawn_opt(fun() ->
        Parent ! {self(), apply(Module, Function, Arguments)}
    end, [monitor, {max_heap_size, Heap}]),
    %% An operation that fails or never returns is the program's own answer.
    receive
        {Pid, Result} -> ok = file:write_file("result", term_to_binary(Result), [exclusive]);
        {'DOWN', Ref, process, Pid, _} -> halt(70)
    after 1000 -> halt(70)
    end.
