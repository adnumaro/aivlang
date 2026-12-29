#!/usr/bin/env escript
%% Authenticate synthetic rows without consulting dispatch or its inbox.
%% Only opaque references and the public request metadata leave this process.
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
-include("../../../../../packages/server/seal.hrl").

main([]) ->
    process_flag(sensitive, true),
    try
        true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
        ok = logger:set_primary_config(level, none),
        ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
        #{<<"ns">> := Ns, <<"shape">> := Shape, <<"keys">> := Wrapped, <<"ledger">> := Rows,
          <<"readers">> := Readers, <<"requests">> := Requests} = decode(io:get_line(standard_io, "")),
        Place = seal_scope([<<"postgres">>, Ns]),
        Keys = seal_unwrap(seal_root("AIV_SECRET"), Place, Shape, [binary:decode_hex(Hex) || Hex <- Wrapped]),
        Seal = seal_keys(Place, Shape, Keys),
        <<Key:32/binary>> = binary:decode_hex(list_to_binary(os:getenv("AIV_FOLLOWERS_KEY"))),
        true = os:unsetenv("AIV_SECRET"),
        true = os:unsetenv("AIV_FOLLOWERS_KEY"),
        Scope = [<<"aiv/followers/1">>, 0, Ns, 0, Shape, 0, <<"status">>, 0, <<"Published">>, 0],
        Ref = fun(Label, Data) ->
            binary:encode_hex(crypto:mac(hmac, sha256, Key, [Scope, Label, 0, Data]), lowercase)
        end,
        Events = lists:foldl(fun([I, K, V, F], Acc) ->
            Row = [binary:decode_hex(I), binary:decode_hex(K), V, binary:decode_hex(F)],
            {Command, [Head, _]} = open_frame(Seal, 0, Row),
            #{<<"key">> := Chapter, <<"id">> := Stored, <<"actor">> := Actor,
              <<"value">> := #{<<"status">> := Status}} = Command,
            %% The ledger has a digest of the editor and the ID that they chose.
            Chosen = maps:get(Chapter, Requests),
            Digest = crypto:hash(sha256, [<<"aiv/access/2/request">>, 0, Actor, 0, Chosen]),
            Request = case binary:encode_hex(Digest, lowercase) of Stored -> Chosen; _ -> Stored end,
            unique(Chapter, #{chapter => Ref(<<"chapter">>, Chapter),
                              publication => Ref(<<"event">>, Head),
                              request => Request, revision => V, status => Status,
                              field => maps:get(<<"publication">>, Command, <<>>)}, Acc)
        end, #{}, Rows),
        Recipients = maps:map(fun(_, Hex) ->
            <<Digest:32/binary>> = binary:decode_hex(Hex),
            Ref(<<"recipient">>, Digest)
        end, Readers),
        ok = file:write(standard_io, [json:encode(#{events => Events, readers => Recipients}), $\n])
    catch _:_ -> halt(74) end.

%% The program has a type, so the head names the fields. The test says which shape binds the keys.
aiv_shape() -> <<"typed">>.
stored(#{<<"actor">> := _}) -> ok.

decode(Bytes) ->
    {Value, _, Rest} = json:decode(Bytes, ok, #{
        object_start => fun(_) -> #{} end,
        object_push => fun unique/3,
        object_finish => fun(Map, Prev) -> {Map, Prev} end
    }),
    <<>> = string:trim(Rest, both, " \r\n\t"),
    Value.

unique(Key, Value, Map) when not is_map_key(Key, Map) -> Map#{Key => Value}.
