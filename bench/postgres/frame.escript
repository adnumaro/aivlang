#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
-define(MAX_FRAME, 1048576).
-include("../../packages/server/seal.hrl").

%% Use the same small JSON decoder and equality assertion in all three arms.
%% This deliberately excludes ingress validation, SQL and the network.
aiv_shape() -> <<"raw">>.
parse(Bytes) -> {write, json:decode(Bytes)}.

main([]) ->
    Env = "AIV_DISPOSABLE_BENCH_KEY",
    true = os:putenv(Env, binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(32)))),
    Keys = fun(Cipher) -> seal_keys(<<"postgresbench">>, {Cipher, <<"v1">>, Env, undefined}) end,
    A = {aes, Keys(<<"aes-256-gcm">>)},
    B = {chacha, Keys(<<"chacha20-poly1305">>)},
    true = os:unsetenv(Env),
    C = {crc, crc},
    Orders = [[C,A,B], [A,B,C], [B,C,A], [B,A,C], [C,B,A], [A,C,B]],
    Results = [sample(N, Repeat, Orders) || {N,Repeat} <- [{1024,5000},{65536,256},{524288,32}]],
    io:put_chars([json:encode(#{otp => list_to_binary(erlang:system_info(otp_release)),
        unit => <<"nanoseconds per encode + decode">>, series => Results}), $\n]).

sample(Size, Repeat, Orders) ->
    Make = fun(Pad) -> iolist_to_binary(json:encode(#{id => <<"a">>, key => <<"k">>,
        version => 0, value => #{pad => binary:copy(<<"x">>, Pad)}})) end,
    Bytes = Make(Size - byte_size(Make(0))),
    Size = byte_size(Bytes),
    {write, Command} = parse(Bytes),
    Run = fun({Name, Policy}) ->
        loop(8, Policy, Bytes, Command),
        erlang:garbage_collect(),
        Start = erlang:monotonic_time(nanosecond),
        loop(Repeat, Policy, Bytes, Command),
        Ns = erlang:monotonic_time(nanosecond) - Start,
        #{arm => Name, ns => round(Ns / Repeat)}
    end,
    #{frame_bytes => Size, iterations => Repeat, rounds => [lists:map(Run, Order) || Order <- Orders]}.

loop(0, _, _, _) -> ok;
loop(N, Policy, Bytes, Command) ->
    case Policy of
        crc ->
            #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command,
            Saved = {Id, Key, V + 1, Bytes, erlang:crc32(Bytes)},
            {Command, Bytes} = legacy_read(Saved);
        _ ->
            Frame = seal_frame(Policy, 0, Command, Bytes),
            {Command, Bytes} = open_frame(Policy, 0, Frame)
    end,
    loop(N - 1, Policy, Bytes, Command).

legacy_read({Id, Key, Revision, Bytes, Checksum}) ->
    Checksum = erlang:crc32(Bytes),
    {write, Command} = parse(Bytes),
    #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command,
    Revision = V + 1,
    {Command, Bytes}.
