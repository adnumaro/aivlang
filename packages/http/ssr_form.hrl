%% One closed browser encoding. No query string, nested keys, implicit
%% defaults, URL decoding of field names or last-value-wins behavior.
%% Only an optional name may be absent. The caller decides what that means.
ssr_decode(Body, Names, Areas, Optional) when is_binary(Body),
                             length(Names) >= 1, length(Names) =< 18 ->
    true = byte_size(Body) =< lists:sum([ssr_wire(Name, Areas) || Name <- Names]),
    ssr_pairs(Body, Names, Areas, Optional, #{}).

%% The longest form of a full value: three characters for each byte, and twice
%% that for a line break, which a browser sends as two.
ssr_wire(Name, Areas) ->
    Longest = case lists:member(Name, Areas) of true -> 6; false -> 3 end,
    byte_size(Name) + 2 + 4096 * Longest.

ssr_pairs(Bytes, Remaining, Areas, Optional, Acc) when Remaining =/= [] ->
    [Pair | Tail] = binary:split(Bytes, <<"&">>),
    [Name, Raw] = binary:split(Pair, <<"=">>),
    true = lists:member(Name, Remaining),
    Decoded = ssr_percent(Raw, <<>>),
    Value = case lists:member(Name, Areas) of
        true -> binary:replace(Decoded, <<"\r\n">>, <<"\n">>, [global]);
        false -> nomatch = binary:match(Decoded, <<"\n">>), Decoded
    end,
    nomatch = binary:match(Value, <<"\r">>),
    true = byte_size(Value) =< 4096,
    Value = unicode:characters_to_binary(Value, utf8, utf8),
    Next = Acc#{Name => Value},
    Left = lists:delete(Name, Remaining),
    case Tail of
        [] -> [] = Left -- Optional, Next;
        [Rest] -> ssr_pairs(Rest, Left, Areas, Optional, Next)
    end.

%% Bounded by decoded byte count, including bytes in multibyte characters.
ssr_percent(<<>>, Acc) -> Acc;
ssr_percent(<<$%, H, L, Rest/binary>>, Acc) ->
    ssr_byte((ssr_digit(H) bsl 4) bor ssr_digit(L), Rest, Acc);
ssr_percent(<<$+, Rest/binary>>, Acc) -> ssr_byte(32, Rest, Acc);
ssr_percent(<<C, Rest/binary>>, Acc) when C =/= $% -> ssr_byte(C, Rest, Acc).

ssr_byte(C, Rest, Acc) when (C >= 32 orelse C =:= 10 orelse C =:= 13),
                            C =/= 127, byte_size(Acc) < 8192 ->
    ssr_percent(Rest, <<Acc/binary, C>>).

ssr_digit(N) when N >= $0, N =< $9 -> N - $0;
ssr_digit(N) when N >= $A, N =< $F -> N - $A + 10;
ssr_digit(N) when N >= $a, N =< $f -> N - $a + 10.
