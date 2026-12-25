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
        [Namespace, Shape, Hex, Pairs] = json:decode(io:get_line(standard_io, "")),
        <<Root:32/binary>> = binary:decode_hex(Hex),
        64 = byte_size(Shape),
        Scope = <<"postgres", Namespace/binary>>,
        Info = <<"lookup", 0, "AIV2", (byte_size(Scope)):16/big, Scope/binary,
                 Shape/binary, 0, "aes-256-gcm", 0, "v1", 1>>,
        Lookup = crypto:mac(hmac, sha256, Root, Info),
        %% Two fixed-size bytea values per pair in the original order.
        %% The ledger knows a person by their reference on one record, and a
        %% request by that reference and the ID that the person chose.
        Hash = fun(Parts) -> binary:encode_hex(crypto:hash(sha256, Parts), lowercase) end,
        Encode = fun([Id, Key, Person]) ->
            Actor = Hash([<<"aiv/access/2/actor">>, 0, Namespace, 0, Key, 0, Person]),
            Request = Hash([<<"aiv/access/2/request">>, 0, Actor, 0, Id]),
            [crypto:mac(hmac, sha256, Lookup, [<<"request">>, 0, Request]),
             crypto:mac(hmac, sha256, Lookup, [<<"entity">>, 0, Key])]
        end,
        ok = file:write(standard_io, lists:map(Encode, Pairs))
    catch _:_ -> halt(74) end.
