#!/usr/bin/env escript
%% Force a valid original nonce to start with the new marker. No namespace,
%% storage credentials or deployment inputs are used.
-mode(compile).
-define(AIV_DOCUMENTS, true).
-define(MAX_FRAME, 1048576).
-include("../../../../packages/server/seal.hrl").

aiv_shape() -> <<"document-test">>.
parse(Bytes) -> {write, json:decode(Bytes)}.

main([]) ->
    process_flag(sensitive, true),
    lists:foreach(fun check/1, [<<"aes-256-gcm">>, <<"chacha20-poly1305">>]).

check(Cipher) ->
    Env = "AIV_DOCUMENT_FRAME_TEST",
    true = os:putenv(Env, binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(32)))),
    Policy = {Cipher, <<"v1">>, Env, unused},
    #{data := Key, algorithm := Algorithm} = Seal = seal_keys(<<"one">>, Policy),
    Other = seal_keys(<<"two">>, Policy),
    true = os:unsetenv(Env),
    Command = #{<<"key">> => <<"flow">>, <<"id">> => <<"request">>,
                <<"version">> => 1, <<"value">> => #{<<"name">> => <<"Welcome">>}},
    Bytes = iolist_to_binary(json:encode(Command)),
    [I,K,V] = seal_metadata(Seal, Command),
    AAD = seal_aad(Seal, 0, I, K, V),
    Nonce = <<"AIVDOC01", 0:32>>,
    {Body, Tag} = crypto:crypto_one_time_aead(Algorithm, Key, Nonce, Bytes, AAD, 16, true),
    Original = <<Nonce/binary, Tag/binary, Body/binary>>,
    unverified = seal_header(Seal, AAD, byte_size(Original), binary:part(Original, 0, 68)),
    {Command, Bytes} = open_frame(Seal, 0, [I,K,V,Original]),
    [I,K,V,New] = seal_frame(Seal, 0, Command, Bytes),
    Header = binary:part(New, 0, 68),
    {indexed, _} = seal_header(Seal, AAD, byte_size(New), Header),
    unverified = seal_header(Other, seal_aad(Other, 0, I, K, V), byte_size(New), Header),
    {Command, Bytes} = open_frame(Seal, 0, [I,K,V,New]),
    <<Marker:8/binary, First, Tail/binary>> = New,
    Damaged = <<Marker/binary, (First bxor 1), Tail/binary>>,
    try open_frame(Seal, 0, [I,K,V,Damaged]) of
        _ -> error(accepted_bad_proof)
    catch error:{badmatch,false} -> ok end.
