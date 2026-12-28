%% The decoder is generated from the same nominal type as the Aiv entry.
%% No field defaults. No conversion of arbitrary input to atoms.
invoke(Input) -> typed_invoke(Input, aiv_schema(), fun aiv_vote/3).

typed_invoke(#{<<"intent">> := #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V, <<"value">> := Value} = Intent,
               <<"state">> := State} = Input, Shape, Vote) when map_size(Input) =:= 2,
        map_size(Intent) =:= 4, is_integer(V), V >= 0, V < 9223372036854775807 ->
    identifier(Id), identifier(Key),
    try
        Next = decode_record(Shape, Value),
        Prior = case {V, State} of
            {0, M} when is_map(M), map_size(M) =:= 0 -> {error, nil};
            {0, _} -> throw(bad_record);
            _ -> {ok, decode_record(Shape, State)}
        end,
        case Vote(Key, Next, Prior) of
            commit -> #{<<"commit">> => true};
            {reject, Reason} -> #{<<"reject">> => Reason}
        end
    catch throw:bad_record -> aiv_invalid_record()
    end.

decode_record({nullable, _}, null) -> {error, nil};
decode_record({nullable, T}, V) -> {ok, decode_record(T, V)};
%% Writing a number in decimal takes the square of its length. Take no longer
%% one than the queue does, see delivery_short.
decode_record({key, _}, Key) when is_binary(Key) ->
    %% The key of another record, which an address can hold.
    case re:run(Key, <<"\\A(?!\\.{1,2}\\z)[A-Za-z0-9._:-]{1,128}\\z">>, [{capture, none}]) of
        match -> {key, Key};
        nomatch -> throw(bad_record)
    end;
decode_record(int, N) when is_integer(N), (N bsr 8192 =:= 0 orelse N bsr 8192 =:= -1) -> N;
decode_record(string, S) when is_binary(S) -> S;
decode_record(bool, B) when is_boolean(B) -> B;
decode_record({list, T}, L) when is_list(L) -> [decode_record(T, E) || E <- L];
decode_record({enum, _, Variants}, V) when is_binary(V) ->
    case lists:keyfind(V, 1, Variants) of
        {V, Atom} -> Atom;
        false -> throw(bad_record)
    end;
decode_record({record, _, Tag, Fields}, M) when is_map(M), map_size(M) =:= length(Fields) ->
    list_to_tuple([Tag|[decode_record(T, maps:get(K, M, missing)) || {K,T} <- Fields]]);
decode_record(_, _) -> throw(bad_record).
