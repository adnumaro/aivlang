#!/usr/bin/env escript
%% Independent equality-index reference for examples/review only. No host code,
%% document bodies or database connection are needed by this tool.
%% Read the ephemeral root key only from the caller's input pipe.
-mode(compile).

main([]) ->
    process_flag(sensitive, true),
    ok = logger:set_primary_config(level, none),
    try
        ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
        [Namespace, Shape, Hex, Row, Pairs] = json:decode(io:get_line(standard_io, "")),
        <<Root:32/binary>> = binary:decode_hex(Hex),
        64 = byte_size(Shape),
        #{2 := Index, 3 := Refers} = keys(Root, bound([<<"postgres">>, Namespace]), Shape, binary:decode_hex(Row)),
        %% Two fixed-size bytea values per pair in the original order.
        %% The ledger knows a person by their reference on one record, and a
        %% request by that reference and the ID that the person chose.
        Encode = fun([Id, Key, Person]) ->
            Actor = hex(mac(Refers, [<<"actor">>, Namespace, Key, Person])),
            Request = hex(crypto:hash(sha256, [<<"aiv/access/2/request">>, 0, Actor, 0, Id])),
            [mac(Index, [<<"request">>, Request]), mac(Index, [<<"entity">>, Key])]
        end,
        ok = file:write(standard_io, lists:map(Encode, Pairs))
    catch _:_ -> halt(74) end.

%% The random keys of the service, by what each is for. The table `keys` has them, encrypted with the
%% root key by XAES-256-GCM (https://c2sp.org/XAES-256-GCM), which is CMAC twice and then AES-256-GCM.
%% The row begins with the number of the key that encrypts the rows of people. This service has its
%% people in a file, and its row looks the same.
keys(Root, Scope, Shape, <<Number, First:12/binary, Last:12/binary, Rest/binary>>) ->
    Wrapping = mac(Root, [<<"aiv/root/wrap/1">>, Scope]),
    [One, Two] = [crypto:mac(cmac, aes_256_cbc, Wrapping, <<N:16, $X, 0, First/binary>>) || N <- [1, 2]],
    Size = byte_size(Rest) - 16,
    <<Body:Size/binary, Tag:16/binary>> = Rest,
    Bound = bound([<<"keys">>, [Scope, Shape], <<Number:64>>, <<1, 0:128>>]),
    <<Length:32, Text:Length/binary, _/binary>> =
        crypto:crypto_one_time_aead(aes_256_gcm, <<One/binary, Two/binary>>, Last, Body, Bound, Tag, false),
    #{Use => Key || <<Use, _, Long:16, Key:Long/binary>> <= Text}.

mac(Key, Parts) -> crypto:mac(hmac, sha256, Key, bound(Parts)).
hex(Bytes) -> binary:encode_hex(Bytes, lowercase).

bound(Bytes) when is_binary(Bytes) -> <<$b, (byte_size(Bytes)):64, Bytes/binary>>;
bound(List) -> iolist_to_binary([<<$l, (length(List)):64>> | [bound(One) || One <- List]]).
