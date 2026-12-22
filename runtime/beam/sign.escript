#!/usr/bin/env escript
%%! -noshell
-mode(compile).

%% Ed25519 from OTP, for approvals and recordings. The request arrives on the
%% standard input, so a private key is never an argument, a variable or a file
%% that the Kit wrote. The answer to a check says yes or no and nothing else.
main([]) ->
    process_flag(sensitive, true),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    #{<<"task">> := Task} = Request = json:decode(read(<<>>)),
    io:put_chars(json:encode(run(Task, Request))).

read(Seen) ->
    case io:get_chars("", 65536) of
        eof -> Seen;
        Data -> read(<<Seen/binary, Data/binary>>)
    end.

run(<<"generate">>, _) ->
    {Public, Private} = crypto:generate_key(eddsa, ed25519),
    #{public => hex(Public), private => hex(Private)};
run(<<"sign">>, #{<<"private">> := Hex, <<"message">> := Message}) ->
    {Public, Private} = crypto:generate_key(eddsa, ed25519, binary:decode_hex(Hex)),
    Signature = crypto:sign(eddsa, none, Message, [Private, ed25519]),
    #{public => hex(Public), signature => hex(Signature)};
run(<<"verify">>, #{<<"items">> := Items}) ->
    [try crypto:verify(eddsa, none, Message, binary:decode_hex(Signature), [binary:decode_hex(Public), ed25519])
     catch _:_ -> false end || [Public, Message, Signature] <- Items].

hex(Bytes) -> binary:encode_hex(Bytes, lowercase).
