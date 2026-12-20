#!/usr/bin/env escript
%% Compile only the two functions from a fresh test build. The packaged service
%% keeps its normal exports and never starts or connects to a database.
-mode(compile).

main([File]) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    {_, Beam} = lists:keyfind("aiv_entry.beam", 1, Files),
    {ok, {aiv_entry, [{abstract_code, {raw_abstract_v1, Forms}}]}} =
        beam_lib:chunks(Beam, [abstract_code]),
    Filter = [F || F = {function, _, Name, Arity, _} <- Forms,
                   lists:member({Name, Arity}, [{gate_read,2}, {gate_policy,0}])],
    {ok, probe, Code} = compile:forms([{attribute,1,module,probe},
                                       {attribute,1,export,[{gate_read,2}]} | Filter]),
    {module, probe} = code:load_binary(probe, File, Code),
    Doc = #{<<"title">> => <<"T">>, <<"content">> => <<"C">>, <<"status">> => <<"Draft">>},
    Doc = probe:gate_read(owner, Doc),
    Rows = #{member => probe:gate_read(member, Doc), editor => probe:gate_read(editor, Doc)},
    %% A retained key must carry the original value.
    [Doc = maps:merge(Doc, Visible) || Visible <- maps:values(Rows)],
    io:put_chars(json:encode(Rows)).
