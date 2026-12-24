%% Read bytes. Character I/O would transcode non-ASCII input twice.
%% One pure decision per JSON line on a private host pipe.
-module(aiv_entry).
-export([main/1]).

main($args) ->
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    ok = pipe_opened(),
    loop();
main(_) -> halt(64).

$invoke

$pipe

loop() ->
    case file:read_line(standard_io) of
        eof -> ok;
        {error, _} -> halt(1);
        {ok, Line} ->
            ok = pipe_written(file:write(standard_io, [decision(Line), $\n])),
            loop()
    end.

%% A blank frame denotes failure. The JSON literal null is valid data.
decision(Line) when byte_size(Line) =< 1048576 ->
    try
        {Input, _, Rest} = json:decode(Line, ok, #{
            object_start => fun(_) -> #{} end,
            object_push => fun field/3,
            object_finish => fun(M, Prev) -> {M, Prev} end
        }),
        <<>> = string:trim(Rest),
        Out = json:encode(invoke(Input)),
        true = iolist_size(Out) =< 1048576,
        Out
    catch _:_ -> <<>>
    end;
decision(_) -> <<>>.

%% Reject duplicate keys instead of choosing one interpretation.
field(Key, Value, Acc) ->
    false = maps:is_key(Key, Acc),
    Acc#{Key => Value}.
