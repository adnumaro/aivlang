#!/usr/bin/env escript
%% Inspect only a package built by this test. Recompile its debug forms in
%% a fresh VM without changing the shipped exports or starting the service.
-mode(compile).

main([File]) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    {_, Beam} = lists:keyfind("aiv_entry.beam", 1, Files),
    {ok, {aiv_entry, [{abstract_code, {raw_abstract_v1, Forms}}]}} =
        beam_lib:chunks(Beam, [abstract_code]),
    {ok, aiv_entry, Code} = compile:forms(Forms, [binary, export_all]),
    {module, aiv_entry} = code:load_binary(aiv_entry, File, Code),
    {Policy, <<"status">>, Minimum, _} = aiv_entry:gate_policy(),
    Doc = #{<<"title">> => <<"T">>, <<"content">> => <<"C">>, <<"status">> => <<"Draft">>},
    Reads = maps:from_list([{Role,aiv_entry:gate_read(Role, Doc)} || Role <- [owner,editor,member]]),
    Outcomes = [reviews(Row,Minimum) || Row <- lists:seq(0,255)],
    io:put_chars(json:encode(#{policy => Policy, minimum => Minimum, reads => Reads,
                               sql => projection(Doc), approvals => Outcomes})).

%% Bits 0..3 select ordinary editors. Bits 4..6 add the current owner,
%% original writer and a non-editor. Bit 7 makes the reviews stale.
reviews(Row, Minimum) ->
    Ns = <<"scope">>,
    Key = <<"chapter">>,
    Editors = [<<"a">>,<<"b">>,<<"c">>,<<"d">>,<<"owner">>,<<"writer">>],
    People = Editors ++ [<<"outsider">>],
    Votes = [P || {I,P} <- lists:enumerate(0,People), Row band (1 bsl I) =/= 0],
    Grant = #{<<"owner">> => <<"owner">>, <<"editors">> => Editors,
              <<"revision">> => 2 - (Row bsr 7), <<"approvals">> => Votes ++ Votes},
    Author = aiv_entry:gate_ref(Ns,Key,<<"writer">>),
    try aiv_entry:gate_reviews(Grant,Ns,Key,2,Minimum,Author) of
        ok -> true
    catch throw:aiv_denied -> false end.

%% Observe the actual optional plaintext parameter of the INSERT. The other
%% four parameters stay inside this VM. No driver, connection or file key.
projection(Doc) ->
    Command = #{<<"key">> => <<"chapter">>, <<"id">> => <<"save">>,
                <<"version">> => 0, <<"value">> => Doc},
    Seal = #{context => <<"scope">>, algorithm => aes_256_gcm,
             index => crypto:strong_rand_bytes(32), data => crypto:strong_rand_bytes(32)},
    Bytes = iolist_to_binary(json:encode(Command)),
    case aiv_entry:pg_parameters(Seal,Command,Bytes) of
        [_,_,1,_] -> #{};
        [_,_,1,_,Visible] -> json:decode(Visible)
    end.
