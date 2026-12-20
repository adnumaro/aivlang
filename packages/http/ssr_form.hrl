%% One closed browser encoding. No query string, nested keys, implicit
%% defaults, URL decoding of field names or last-value-wins behavior.
ssr_decode(Body, Names) when is_binary(Body), byte_size(Body) =< 16384,
                             length(Names) >= 1, length(Names) =< 18 ->
    ssr_pairs(Body, Names, #{}).

ssr_pairs(Bytes, Remaining, Acc) when Remaining =/= [] ->
    [Pair | Tail] = binary:split(Bytes, <<"&">>),
    [Name, Raw] = binary:split(Pair, <<"=">>),
    true = lists:member(Name, Remaining),
    Value = ssr_percent(Raw, <<>>),
    Value = unicode:characters_to_binary(Value, utf8, utf8),
    Next = Acc#{Name => Value},
    case Tail of
        [] when Remaining =:= [Name] -> Next;
        [Rest] -> ssr_pairs(Rest, lists:delete(Name, Remaining), Next)
    end.

%% Bounded by decoded byte count, including bytes in multibyte characters.
ssr_percent(<<>>, Acc) -> Acc;
ssr_percent(<<$%, H, L, Rest/binary>>, Acc) ->
    ssr_byte((ssr_digit(H) bsl 4) bor ssr_digit(L), Rest, Acc);
ssr_percent(<<$+, Rest/binary>>, Acc) -> ssr_byte(32, Rest, Acc);
ssr_percent(<<C, Rest/binary>>, Acc) when C =/= $% -> ssr_byte(C, Rest, Acc).

ssr_byte(C, Rest, Acc) when C >= 32, C =/= 127, byte_size(Acc) < 4096 ->
    ssr_percent(Rest, <<Acc/binary, C>>).

ssr_digit(N) when N >= $0, N =< $9 -> N - $0;
ssr_digit(N) when N >= $A, N =< $F -> N - $A + 10;
ssr_digit(N) when N >= $a, N =< $f -> N - $a + 10.
