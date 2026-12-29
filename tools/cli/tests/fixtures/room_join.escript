#!/usr/bin/env escript
%% Drive the production broker, relay and stream workers without sockets.
%% Hold back the handoff of a snapshot until a newer reader has joined.
-mode(compile).
-compile(nowarn_unused_function).
-export([controlling_process/2, send/2, recv/3]).
-define(AIV_ROOMS, true).
-define(HTTP_BODY(Headers, Body), {Headers, Body}).
-include("../../../../packages/postgres/connect.hrl").
-include("../../../../packages/server/collaboration.hrl").

main([]) ->
    listener(),
    Broker = spawn_link(fun() ->
        [ets:new(T, [named_table]) || T <- [aiv_roster, aiv_seen, aiv_closed]],
        live_broker(#{}, #{}, #{})
    end),
    true = register(aiv_live, Broker),
    %% Both rooms have a new relay starting at 4. Only one disappeared at 3.
    open(fresh, reused, 4),
    open(normal, continuous, 4),
    open(delayed, reused, 2),
    open(valid, continuous, 2),
    open(adjacent, continuous, 3),
    Broker ! expire,
    expect(delayed, closed),
    [expect(Tag, 5) || Tag <- [fresh, normal, valid, adjacent]],
    share().

%% Four streams of the first token are left. It can hold eight.
share() ->
    open(other, {second, continuous}, 5),
    [open(Tag, continuous, 5) || Tag <- [five, six, seven, eight]],
    [true = is_process_alive(get(Tag)) || Tag <- [fresh, eight, other]],
    Ends = fun(Oldest, Newest) ->
        Ref = monitor(process, get(Oldest)),
        open(Newest, continuous, 5),
        receive {'DOWN', Ref, process, _, killed} -> ok after 1000 -> error({still_open, Oldest}) end
    end,
    %% It is the only one in its room, and the others share theirs.
    Ends(fresh, nine),
    Ends(normal, ten),
    [true = is_process_alive(get(Tag)) || Tag <- [valid, adjacent, five, six, seven, eight, nine, ten, other]].

%% The real listener must wait for the broker after one packet. It must
%% reject an oversized frame from its header, before asking for the body.
listener() ->
    Parent = self(),
    Ref = make_ref(),
    Channel = <<"aiv_", (binary:copy(<<"a">>,48))/binary>>,
    Packet = <<42:32,Channel/binary,0,"event",0>>,
    Size = byte_size(Packet),
    {Reader, Monitor} = spawn_monitor(fun() ->
        try live_receive(Parent, Ref, Channel, {?MODULE, Parent, infinity})
        catch error:_ -> ok end
    end),
    supply(Reader, <<$A,(Size+4):32>>),
    supply(Reader, Packet),
    receive
        {'$gen_call', {Reader, _} = From, {notification, Ref, <<"event">>}} ->
            receive {read, Reader, _} -> error(read_ahead) after 25 -> ok end,
            gen_server:reply(From, ok)
    after 1000 -> error(delivery_timeout) end,
    supply(Reader, <<$A,8197:32>>),
    receive
        {read, Reader, _} -> error(oversize_read);
        {'DOWN', Monitor, process, Reader, normal} -> ok
    after 1000 -> error(listener_timeout) end.

supply(Reader, Bytes) ->
    receive {read, Reader, Size} when Size =:= byte_size(Bytes) -> Reader ! {frame, Bytes}
    after 1000 -> error(missing_read) end.

recv(Parent, Size, _) ->
    Parent ! {read, self(), Size},
    receive {frame, Bytes} -> {ok, Bytes} after 1000 -> {error, timeout} end.

open(Tag, Room, Version) when is_atom(Room) -> open(Tag, {first, Room}, Version);
open(Tag, {Token, Room}, Version) ->
    Read = live_reader(Room, {Token, Room}, {events, project, flows, Room}),
    Snapshot = #{<<"version">> => Version, <<"self">> => Tag},
    handed_off = live_handoff({?MODULE, {self(), Tag}}, {stream, project, Room, Snapshot, Read}),
    expect(Tag, Version).

expect(Tag, Want) ->
    receive
        {Tag, Want} -> ok;
        {Tag, Other} -> error({Tag, expected, Want, got, Other})
    after 3000 -> error({timeout, Tag, Want}) end.

controlling_process({_, Tag}, Worker) -> put(Tag, Worker), ok.
send(_, <<"HTTP/1.1 ", _/binary>>) -> ok;
send({To, Tag}, [_, #{<<"version">> := V, <<"self">> := Tag}, _]) ->
    To ! {Tag, V}, ok.
encode_reply(Snapshot) -> Snapshot.
close_socket({_, {To, Tag}}) -> To ! {Tag, closed}, ok.

%% The real reader checks intervening revisions against this short history.
doc_room_key(_, _, Room) -> Room.
gate_input({{Token, Room}, {presence, project, flows, Room, read}}) ->
    {atom_to_binary(Token), {project, fun(_, _, _, _) ->
        {{project, Room, #{<<"version">> => 5, <<"self">> => reader}}, read}
    end}}.
gate_authorized(Digest, {project, Check}, Room) -> Check(unused, unused, Digest, Room).
gate_require(true) -> ok;
gate_require(false) -> throw(aiv_denied).
related_revision(reused, 3, reused) -> #{flows => []};
related_revision(Room, _, Room) -> #{flows => [#{<<"id">> => Room}]}.
web_edit_window() -> 16.
web_lease_us() -> 15000000.
request_trace(_, _, _, _, _) -> ok.

%% Unused host operations must stay off this offline path.
web_rooms() -> error(unexpected).
web_key(_) -> error(unexpected).
seal_index(_, _, _) -> error(unexpected).
seal_key(_) -> error(unexpected).
seal_row(_, _, _, _) -> error(unexpected).
seal_row_open(_, _, _, _) -> error(unexpected).
pg_cached(_, _, _, _) -> error(unexpected).
pg_options(_) -> error(unexpected).
row(_, _) -> error(unexpected).
gate_lookup(_, _) -> error(unexpected).
gate_read(_, _) -> error(unexpected).
web_peer_limit() -> error(unexpected).
web_respond(_, _, _, _) -> error(unexpected).
