#!/usr/bin/env escript
%%! +S 2:2
-mode(compile).
%% One request in flight. No network or FFI. The receiver reads one byte.
main([]) ->
    io:format("otp,bytes,mode,batch,roundtrips,total_us~n", []),
    lists:foreach(fun bench/1, [128, 4096, 65536]).

bench(N) ->
    Bin = binary:copy(<<123>>, N),
    Data = binary_to_list(Bin),
    Modes = [{list, Data}, {binary, Bin}, {pack, Data}],
    Sink = spawn_link(fun sink/0),
    lists:foreach(fun({Mode, Value}) -> loop(30, Sink, Mode, Value) end, Modes),
    lists:foreach(fun(Index) ->
        {L, R} = lists:split(Index rem 3, Modes),
        lists:foreach(fun({Mode, Value}) ->
            Start = erlang:monotonic_time(microsecond),
            loop(100, Sink, Mode, Value),
            Elapsed = erlang:monotonic_time(microsecond) - Start,
            io:format("~s,~B,~s,~B,100,~B~n",
                      [erlang:system_info(otp_release), N, Mode, Index, Elapsed])
        end, R ++ L)
    end, lists:seq(1, 21)),
    Sink ! stop.

loop(0, _, _, _) -> ok;
loop(Left, Pid, Mode, Value) ->
    Pid ! {self(), case Mode of pack -> list_to_binary(Value); _ -> Value end},
    receive {Pid, 123} -> loop(Left-1, Pid, Mode, Value)
    after 5000 -> error(timeout)
    end.

sink() ->
    receive
        {From, [Byte|_]} -> From ! {self(), Byte}, sink();
        {From, <<Byte, _/binary>>} -> From ! {self(), Byte}, sink();
        stop -> ok
    end.
