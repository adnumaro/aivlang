#!/usr/bin/env escript
%%! -noinput +hmax 33554432 +hmaxk true
%% Load a packaged program and call its public operations, each with one reply.
%% The host's own client reads the bytes. Only the connection is not there: the
%% socket of `samples` stands in for it, as when `aivk check` reads a sample.
-mode(compile).

main([File, Sent]) ->
    %% The test holds the other end of this pipe. It closes when the test ends.
    spawn(fun() ->
        Test = open_port({fd, 0, 0}, [in, eof]),
        receive {Test, eof} -> halt(70) after 60000 -> halt(70) end
    end),
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    [{module, _} = code:load_binary(list_to_atom(filename:rootname(Path)), Path, Bytes)
     || {Path, Bytes} <- Files],
    {ok, _} = application:ensure_all_started(ssl),
    code:delete(ssl),
    code:purge(ssl),
    {ok, ssl, Socket} = compile:file("ssl.erl", [binary]),
    {module, ssl} = code:load_binary(ssl, "", Socket),
    ok = aiv_outbound:start(),
    {ok, Text} = file:read_file(Sent),
    Same = maps:map(fun(Name, [Path, Body]) ->
        persistent_term:put(reply, {Path, Body}),
        <<"t", Which/binary>> = Name,
        Call = fun(Own) -> apply('aivapp@@shop_test', binary_to_existing_atom(Own), []) end,
        Same = Call(<<"same", Which/binary>>),
        case Call(Name) of
            {answered, Same, _} -> true;
            Other -> iolist_to_binary(io_lib:format("~0tp and not ~0tp", [Other, Same]))
        end
    end, json:decode(Text)),
    io:put_chars(json:encode(Same)).
