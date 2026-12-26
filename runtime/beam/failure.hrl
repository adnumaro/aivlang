%% The entry of a console program has this. One line says what failed, in the names of the
%% source. The rest of what Erlang knows is about Erlang.
failed(Reason, Stack) ->
    Text = case Reason of
        #{gleam_error := panic, message := Message, module := Module, function := Name, file := File, line := Line} ->
            Said = case Message of
                <<"`panic` expression evaluated.">> -> <<".">>;
                _ -> [<<": ">>, Message]
            end,
            [Module, $., Name, <<" stopped with panic in ">>, File, <<", line ">>, integer_to_binary(Line), Said];
        %% Only a Float makes arithmetic fail. The types exclude the rest, and a division
        %% by zero gives zero.
        badarith -> [place(Stack), <<" failed because a Float got too large.">>];
        system_limit -> [place(Stack), <<" failed because a value got too large.">>];
        _ -> [place(Stack), <<" failed.">>]
    end,
    try
        ok = io:setopts(standard_error, [{encoding, unicode}]),
        io:put_chars(standard_error, [Text, $\n])
    catch _:_ -> ok end,
    halt(1).

%% The first function of the program on the way to the failure.
place([{Module, Name, _, _} | Rest]) ->
    case atom_to_binary(Module) of
        %% A module with a very long path has a digest for a name, after a third @.
        <<"aivapp@@", First, Path/binary>> when First =/= $@ ->
            [binary:replace(<<First, Path/binary>>, <<"@">>, <<"/">>, [global]), $., written(atom_to_binary(Name))];
        _ -> place(Rest)
    end;
place(_) -> <<"The program">>.

%% Erlang names the code of a kept value `-high/0-fun-0-`.
written(<<"-inlined-", Name/binary>>) -> written(<<$-, Name/binary>>);
written(<<$-, Name/binary>>) -> hd(binary:split(Name, <<"/">>));
written(Name) -> Name.
