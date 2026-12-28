#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
-include("../../packages/server/seal.hrl").

%% Seal one version of a record and open it again, with the functions of the service, at three
%% sizes. The arm crc writes and reads the same JSON with a check value that hides nothing. No
%% request, SQL or network is in here.
aiv_shape() -> <<"typed">>.
stored(#{<<"id">> := _, <<"key">> := _, <<"version">> := _, <<"value">> := _}) -> ok.

main([]) ->
    Seal = seal_keys(seal_scope([<<"bench">>]), aiv_shape(), seal_new()),
    Orders = [[crc, sealed], [sealed, crc], [sealed, crc], [crc, sealed], [crc, sealed], [sealed, crc]],
    Results = [sample(N, Repeat, Seal, Orders) || {N, Repeat} <- [{1024, 5000}, {65536, 256}, {524288, 32}]],
    io:put_chars([json:encode(#{otp => list_to_binary(erlang:system_info(otp_release)),
        unit => <<"nanoseconds per encode + decode">>, series => Results}), $\n]).

sample(Size, Repeat, Seal, Orders) ->
    Make = fun(Pad) -> #{<<"id">> => <<"a">>, <<"key">> => <<"k">>, <<"version">> => 0,
                         <<"value">> => #{<<"pad">> => binary:copy(<<"x">>, Pad)}} end,
    Command = Make(Size - iolist_size(json:encode(Make(0)))),
    Run = fun(Arm) ->
        loop(8, Arm, Seal, Command),
        erlang:garbage_collect(),
        Start = erlang:monotonic_time(nanosecond),
        loop(Repeat, Arm, Seal, Command),
        #{arm => Arm, ns => round((erlang:monotonic_time(nanosecond) - Start) / Repeat)}
    end,
    #{command_bytes => Size, stored_bytes => byte_size(lists:last(seal_frame(Seal, 0, Command))),
      iterations => Repeat, rounds => [lists:map(Run, Order) || Order <- Orders]}.

loop(0, _, _, _) -> ok;
loop(N, crc, Seal, Command) ->
    Bytes = iolist_to_binary(json:encode(Command)),
    Check = erlang:crc32(Bytes),
    {Check, Command} = {erlang:crc32(Bytes), json:decode(Bytes)},
    loop(N - 1, crc, Seal, Command);
loop(N, sealed, Seal, Command) ->
    {Command, _} = open_frame(Seal, 0, seal_frame(Seal, 0, Command)),
    loop(N - 1, sealed, Seal, Command).
