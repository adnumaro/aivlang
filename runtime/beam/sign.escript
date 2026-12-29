#!/usr/bin/env escript
%%! -noshell
-mode(compile).
-define(SLH, slh_dsa_sha2_128s).

%% Approvals and recordings. Each has two signatures by OTP, one of Ed25519 and one of
%% SLH-DSA-SHA2-128s, which rests on a hash function alone. The request arrives on the
%% standard input, so a private key is never an argument, a variable or a file that the
%% Kit wrote. The answer to a check says of each of the two whether it holds and nothing else.
main([]) ->
    process_flag(sensitive, true),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    #{<<"task">> := Task} = Request = json:decode(read(<<>>)),
    Answer = case [eddsa, ?SLH] -- crypto:supports(public_keys) of
        [] -> run(Task, Request);
        _ -> #{without => iolist_to_binary(["Erlang/OTP ", erlang:system_info(otp_release),
            [[" with ", Library] || {_, _, Library} <- crypto:info_lib()]])}
    end,
    io:put_chars(json:encode(Answer)).

read(Seen) ->
    case io:get_chars("", 65536) of
        eof -> Seen;
        Data -> read(<<Seen/binary, Data/binary>>)
    end.

run(<<"generate">>, _) ->
    {_, Ed} = crypto:generate_key(eddsa, ed25519),
    {_, Slh} = crypto:generate_key(?SLH, []),
    Private = <<Ed/binary, Slh/binary>>,
    #{public => hex(public(Private)), private => hex(Private)};
run(<<"public">>, #{<<"private">> := Private}) ->
    #{public => hex(public(binary:decode_hex(Private)))};
run(<<"sign">>, #{<<"private">> := Hex, <<"message">> := Message, <<"old">> := Old}) ->
    Private = binary:decode_hex(Hex),
    Public = public(Private),
    %% SLH-DSA takes a random number, so a second signature of one text would be another file
    %% for git, and nothing else.
    Signature = case holds(Public, Message, binary:decode_hex(Old)) of
        [true, true] -> binary:decode_hex(Old);
        _ -> sign(Private, text(Public, Message))
    end,
    %% A damaged key of SLH-DSA still signs, and nothing that it signs holds.
    [true, true] = holds(Public, Message, Signature),
    #{public => hex(Public), signature => hex(Signature)};
run(<<"verify">>, #{<<"items">> := Items}) ->
    [holds(binary:decode_hex(Public), Message, binary:decode_hex(Signature)) || [Public, Message, Signature] <- Items].

%% Ed25519 is first in a key and in a signature. A reader sees the start of a public key, and
%% whoever makes one of SLH-DSA chooses how that begins.
public(<<Ed:32/binary, Slh:64/binary>>) ->
    {One, _} = crypto:generate_key(eddsa, ed25519, Ed),
    {Two, _} = crypto:generate_key(?SLH, [], Slh),
    <<One/binary, Two/binary>>.

sign(<<Ed:32/binary, Slh:64/binary>>, Text) ->
    One = crypto:sign(eddsa, none, Text, [Ed, ed25519]),
    Two = crypto:sign(?SLH, none, Text, Slh),
    <<One/binary, Two/binary>>.

holds(<<Ed:32/binary, Slh:32/binary>> = Public, Message, <<One:64/binary, Two/binary>>) ->
    Text = text(Public, Message),
    [good(eddsa, Text, One, [Ed, ed25519]), good(?SLH, Text, Two, Slh)];
holds(_, _, _) -> [false, false].

good(Algorithm, Text, Signature, Key) ->
    try crypto:verify(Algorithm, none, Text, Signature, Key) catch _:_ -> false end.

%% Both sign one text, which begins with the two algorithms and with both public keys. So
%% neither signature is good for anything without the other one, and not beside one of another
%% holder. OTP gives SLH-DSA no context, where a signature could say the same.
text(Public, Message) ->
    <<"aiv/two-signatures/v1 ed25519+slh-dsa-sha2-128s ", (hex(Public))/binary, "\n", Message/binary>>.

hex(Bytes) -> binary:encode_hex(Bytes, lowercase).
