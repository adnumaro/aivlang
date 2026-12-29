%% The bytes of one recorded reply in place of a TLS connection. The Kit loads
%% this as `ssl` in the process that checks samples and nowhere else, so the
%% host client reads a sample with the code that reads a live reply. Packets
%% are cut by erlang:decode_packet/3, which OTP's own ssl calls for a socket
%% in these modes.
-module(ssl).
-export([send/2, recv/2, setopts/2]).

send(_, _) -> ok.

setopts(_, [{packet, Packet}]) ->
    {_, Bytes} = get(recorded),
    put(recorded, {Packet, Bytes}),
    ok.

%% A recording has nothing more to wait for. What is missing is a closed
%% connection, and a packet that the socket would refuse closes it too.
recv(_, Size) ->
    {Packet, Bytes} = get(recorded),
    case take(Packet, Size, Bytes) of
        {Data, Next, Rest} -> put(recorded, {Next, Rest}), {ok, Data};
        closed -> {error, closed}
    end.

take(raw, 0, <<>>) -> closed;
take(raw, 0, Bytes) -> {Bytes, raw, <<>>};
take(raw, Size, Bytes) when byte_size(Bytes) >= Size ->
    <<Data:Size/binary, Rest/binary>> = Bytes,
    {Data, raw, Rest};
take(raw, _, _) -> closed;
take(Packet, _, Bytes) ->
    Type = case Packet of {http_bin, headers} -> httph_bin; _ -> Packet end,
    %% shortcut: repeats the packet_size that out_open sets, change both together.
    case erlang:decode_packet(Type, Bytes, [{packet_size, 8192}]) of
        {ok, Data, Rest} -> {Data, next(Packet, Data), Rest};
        _ -> closed
    end.

%% After a status line the socket expects header lines until they end.
next(http_bin, {http_response, _, _, _}) -> {http_bin, headers};
next({http_bin, headers}, http_eoh) -> http_bin;
next(Packet, _) -> Packet.
