#!/usr/bin/env escript
%%! +S 2:2
%% write FILE        every pattern of up to three tokens and every group of two that
%%                   repeats from the start to the end, with the texts to try
%% judge FILE OUT    compare what ARM64 printed with aiv_json:matches on OTP
%% A record is its byte count, its bytes and zeros up to the next eight bytes,
%% which is the memory layout of an ARM64 String. The last token is no UTF-8.
-mode(compile).

tokens() ->
    ["a", "b", "z", "A", "1", "2", "é", " ", "_", "\n", ",", "-", ":", "=", "<", "&&",
     "^", "$", ".", "|", "(", ")", "(?:", "(?i)", "?", "*", "+", "\\", "\\d", "\\b", "\\A", "\\s",
     "{", "}", "{2}", "{1,2}", "{2,}", "{,2}", "[", "[^", "]", "[:", ":]", "[.", ".]",
     <<255>>].

texts() ->
    ["", "a", "b", "z", "A", "aa", "ab", "ba", "aab", "abab", "aaaa", "1", "2", "12", "é", "_", " ",
     "\n", "a\n", "a\nb", "\r", "[", "]", "a]", "{", "}", "a{2}", "a{,2}", "a-b", "-", ",", ":", "=",
     "<", "&&", "^", "$", ".", "|", "(", ")", "?", "*", "+", "a+", "\\", "s", "\u212a", "\u2028",
     lists:append(lists:duplicate(2048, "ab")), lists:duplicate(4095, $a) ++ "\n"].

main(["write", File]) ->
    One = tokens(),
    Two = [[A, B] || A <- One, B <- One],
    Patterns = [[] | One] ++ Two ++ [[A, B] || A <- One, B <- Two]
        ++ [["^(", Body, End] || Body <- Two, End <- [")+$", ")*$"]],
    Texts = texts(),
    ok = file:write_file(File, [<<(length(Texts)):64/little>>, [record(T) || T <- Texts],
                                [record(P) || P <- lists:usort([text(P) || P <- Patterns])]]);
main(["judge", File, Out]) ->
    [begin
        {ok, Name, Beam} = compile:file("packages/json/" ++ atom_to_list(Name), [binary]),
        {module, Name} = code:load_binary(Name, atom_to_list(Name) ++ ".beam", Beam)
    end || Name <- [aiv_json, aiv_search]],
    {ok, <<N:64/little, Rest/binary>>} = file:read_file(File),
    {Texts, Patterns} = lists:split(N, records(Rest)),
    {ok, Printed} = file:read_file(Out),
    Rows = binary:split(Printed, <<"\n">>, [global, trim]),
    true = length(Rows) =:= length(Patterns),
    Verdicts = [{verdict(Row, P, Texts), P} || {Row, P} <- lists:zip(Rows, Patterns)],
    Wrong = [V || {{wrong, _, _}, _} = V <- Verdicts],
    Refused = length([P || {refused, P} <- Verdicts]),
    io:format("~p patterns, ~p answered as on OTP, ~p refused, ~p wrong~n",
              [length(Patterns), length(Patterns) - Refused - length(Wrong), Refused, length(Wrong)]),
    [io:format("~tp~n  OTP   ~s~n  ARM64 ~s~n", [P, Otp, Arm]) || {{wrong, Otp, Arm}, P} <- lists:sublist(Wrong, 20)],
    halt(case Wrong of [] -> 0; _ -> 1 end).

verdict(<<"R">>, _, _) -> refused;
verdict(Row, Pattern, Texts) ->
    case << <<(case aiv_json:matches(T, Pattern) of true -> $1; false -> $0 end)>> || T <- Texts >> of
        Row -> same;
        Otp -> {wrong, Otp, Row}
    end.

text(Bin) when is_binary(Bin) -> Bin;
text([Token | Rest]) when is_list(Token); is_binary(Token) -> iolist_to_binary([text(Token), text(Rest)]);
text(Chars) -> unicode:characters_to_binary(Chars).
record(T) ->
    B = text(T),
    [<<(byte_size(B)):64/little>>, B, binary:copy(<<0>>, 8 - byte_size(B) rem 8)].
records(<<>>) -> [];
records(<<L:64/little, B:L/binary, Rest/binary>>) ->
    [B | records(binary:part(Rest, 8 - L rem 8, byte_size(Rest) - 8 + L rem 8))].
