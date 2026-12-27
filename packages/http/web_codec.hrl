%% Project only the outer record. The closed decoder still requires every
%% selected key (including nullable ones) and exact nested record shapes.
web_project({record, _, _, Fields} = Shape, Map) when is_map(Map) ->
    decode_record(Shape, maps:with([K || {K, _} <- Fields], Map));
web_project(_, _) -> throw(bad_record).

%% Only tags from the compiler's schema can supply enum spellings.
web_encode({nullable, _}, {error, nil}) -> null;
web_encode({nullable, T}, {ok, V}) -> web_encode(T, V);
web_encode(int, N) when is_integer(N) -> N;
web_encode(bool, B) when is_boolean(B) -> B;
web_encode(string, S) when is_binary(S) ->
    case unicode:characters_to_binary(S) of
        S -> S;
        _ -> throw(bad_record)
    end;
web_encode({key, _}, {key, Key}) when is_binary(Key) ->
    try match = web_key(Key), Key catch error:_ -> throw(bad_record) end;
web_encode({list, T}, L) when is_list(L) -> [web_encode(T, E) || E <- L];
web_encode({enum, _, Variants}, Atom) when is_atom(Atom) ->
    case [Name || {Name, Tag} <- Variants, Tag =:= Atom] of
        [Name] -> Name;
        _ -> throw(bad_record)
    end;
web_encode({record, _, Tag, Fields}, Row)
        when tuple_size(Row) =:= length(Fields) + 1, element(1, Row) =:= Tag ->
    [_ | Values] = tuple_to_list(Row),
    maps:from_list(lists:zipwith(fun({K, T}, V) -> {K, web_encode(T, V)} end, Fields, Values));
web_encode(_, _) -> throw(bad_record).
