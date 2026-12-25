-ifdef(AIV_ROOMS).
%% Live streams of one host, and how many of them one token can hold.
-define(LIVE_STREAMS, 128).
-define(LIVE_SHARE, 8).

%% A room is one declared item within one guarded root. Nothing in a URL
%% or message body chooses an actor, tenant, epoch or notification channel.
live_route(Kind, Key, Name, Id) ->
    case is_map_key(Name, web_rooms()) of
        true -> {Kind, Key, Name, Id};
        false -> missing
    end.

live_handle(Kind, 'GET', Headers, _, Call) ->
    <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
    case {Kind, Call(read)} of
        {presence, {200, {_, _, Snapshot}}} -> {200, Snapshot};
        {events, {200, {Root, Room, Snapshot}}} ->
            {200, {stream, Root, Room, Snapshot}};
        {_, Error} -> Error
    end;
live_handle(presence, 'POST', _, Body, Call) ->
    Input = Body(),
    Session = case maps:find(<<"session">>, Input) of
        error -> <<>>;
        {ok, S} -> match = web_key(S), S
    end,
    Update = maps:remove(<<"session">>, Input),
    1 = map_size(Update),
    Motion = case Update of
        #{<<"cursor">> := null} -> <<1>>;
        #{<<"cursor">> := #{<<"x">> := X, <<"y">> := Y} = Point}
            when map_size(Point) =:= 2, is_integer(X), is_integer(Y),
                 abs(X) =< 1000000, abs(Y) =< 1000000 -> <<2, X:32/signed, Y:32/signed>>;
        #{<<"leave">> := true} -> <<0>>
    end,
    Call({update, Session, Motion});
live_handle(presence, _, _, _, _) ->
    {{405, <<"GET, POST">>}, #{<<"error">> => <<"method">>}};
live_handle(events, _, _, _, _) ->
    {{405, <<"GET">>}, #{<<"error">> => <<"method">>}}.

-ifdef(AIV_REBALANCE).
%% A round trip can return to the original primary before the next relay
%% refresh. Fence old streams, queued packets and cursor slots even then.
live_root(#{grant_epoch := Epoch, move_generation := Generation} = Seal, Key) ->
    seal_index(Seal, <<"live/root">>, <<Epoch:64, Generation:64, Key/binary>>).
-else.
live_root(#{grant_epoch := Epoch} = Seal, Key) ->
    seal_index(Seal, <<"live/root">>, <<Epoch:64, Key/binary>>).
-endif.

live_room(Seal, Root, Name, Id) ->
    seal_index(Seal, <<"live/room">>, <<Root/binary, Name/binary, 0, Id/binary>>).

live_action(Key, Name, Id, Action, Actor, Role, {postgres, Conn, {_, Seal}} = Live) ->
    gate_require(is_map_key(Name, web_rooms())),
    Physical = doc_room_key(Key, Name, Id),
    case Action of
        read -> ok;
        {update, _, _} ->
            %% Serialize cursor publication against item deletion and reuse.
            %% Readers and other cursor writers can still proceed together.
            <<Lock:32/signed, _/binary>> = seal_index(Seal, <<"entity">>, Physical),
            pg_cached(Conn, <<"aiv_live_shared">>,
                <<"SELECT pg_catalog.pg_advisory_xact_lock_shared(1095325202, $1)">>, [Lock])
    end,
    {V, State} = row(Physical, Live),
    Rows = gate_lookup(Name, gate_read(Role, State)),
    gate_require(lists:any(fun(#{<<"id">> := I}) -> I =:= Id end, Rows)),
    Root = live_root(Seal, Physical),
    Room = live_room(Seal, Root, Name, Id),
    Peer = seal_index(Seal, <<"live/peer">>, <<Room/binary, Actor/binary>>),
    Ref = binary:encode_hex(Peer, lowercase),
    Base = #{<<"key">> => Key, <<"version">> => V},
    case Action of
        read ->
            Snapshot = Base#{<<"self">> => Ref, <<"peers">> => live_peers(Root, Room, V)},
            {{Root, Room, Snapshot}, read};
        {update, Session, Motion} ->
            Slot = seal_index(Seal, <<"live/session">>, <<Peer/binary, Session/binary>>),
            case live_admit(Room, Peer, Slot, Motion) of
                false -> {#{<<"error">> => <<"unavailable">>}, capacity};
                true ->
                    ok = live_publish(Conn, Seal, <<1, V:64, Room/binary, Peer/binary, Slot/binary, Motion/binary>>),
                    {Base#{<<"peer">> => Ref}, presence}
            end
    end.

%% Publish in the same PostgreSQL transaction as the write, after the vote.
%% A rollback cancels delivery. A replay never gets here. Removing an ID
%% invalidates its ephemeral sessions and closes all its existing streams.
live_commit(#{<<"key">> := Key, <<"value">> := Value, <<"version">> := V}, Prior, {postgres, Conn, {_, Seal}}) ->
    Rooms = web_rooms(),
    case map_size(Rooms) of
        0 -> ok;
        _ ->
            Root = live_root(Seal, Key),
            Resets = lists:flatmap(fun(Name) ->
                Old = [I || #{<<"id">> := I} <- maps:get(Name, Prior, [])],
                New = [I || #{<<"id">> := I} <- maps:get(Name, Value, [])],
                [live_room(Seal, Root, Name, Id) || Id <- Old -- New]
            end, maps:keys(Rooms)),
            %% A split notification cannot prove delivery of all deletions.
            Complete = case length(Resets) =< 128 of true -> V + 1; false -> 0 end,
            live_invalidate(Conn, Seal, Root, Complete, Resets)
    end.

live_invalidate(Conn, Seal, Root, V, Rooms) ->
    {Batch, Rest} = lists:split(min(128, length(Rooms)), Rooms),
    ok = live_publish(Conn, Seal, <<0, V:64, Root/binary, (iolist_to_binary(Batch))/binary>>),
    case Rest of [] -> ok; _ -> live_invalidate(Conn, Seal, Root, V, Rest) end.

%% PostgreSQL notifications are visible to other database users. Use a
%% separate key and authenticated envelope, even for an invalidation.
live_channel(Seal) ->
    Hash = binary:encode_hex(seal_index(Seal, <<"live/channel">>, <<>>), lowercase),
    <<"aiv_", (binary:part(Hash, 0, 48))/binary>>.

live_publish(Conn, #{algorithm := Algorithm} = Seal, Event) ->
    Channel = live_channel(Seal),
    Key = seal_index(Seal, <<"live/transport/v1">>, <<>>),
    Nonce = crypto:strong_rand_bytes(12),
    Time = erlang:system_time(microsecond),
    {Cipher, Tag} = crypto:crypto_one_time_aead(Algorithm, Key, Nonce,
        <<Time:64, Event/binary>>, Channel, 16, true),
    Payload = base64:encode(<<Nonce/binary, Tag/binary, Cipher/binary>>),
    _ = pg_cached(Conn, <<"aiv_notify">>, <<"SELECT pg_catalog.pg_notify($1,$2)">>, [Channel, Payload]),
    ok.

%% One independent LISTEN connection per primary, shared by every room.
%% The broker owns the expiring cache. It never keeps credentials or rows.
web_start(pipe, _) -> ok;
web_start(_, {postgres, _, {_, Seal}}) ->
    live_start([{"AIV_DATABASE_URL", Seal}]);
web_start(_, {shards, _, Nodes}) ->
    live_start([{Env, Seal} || {_, {postgres, _, {_, #{shard_env := Env} = Seal}}}
                              <- maps:to_list(Nodes)]).

live_start(Sources) ->
    case map_size(web_rooms()) of
        0 -> ok;
        _ ->
            Listeners = [{Env, {maps:get(algorithm, Seal),
                                seal_index(Seal, <<"live/transport/v1">>, <<>>),
                                live_channel(Seal)}} || {Env, Seal} <- Sources],
            Parent = self(),
            Pid = spawn_link(fun() ->
                process_flag(sensitive, true),
                true = register(aiv_live, self()),
                aiv_roster = ets:new(aiv_roster, [named_table, protected, {read_concurrency, true}]),
                aiv_seen = ets:new(aiv_seen, [named_table, protected, {read_concurrency, true}]),
                aiv_closed = ets:new(aiv_closed, [named_table, private]),
                Channels = maps:from_list(lists:map(fun live_listen/1, Listeners)),
                erlang:send_after(1000, self(), expire),
                Parent ! {listening, self()},
                live_broker(Channels, #{}, #{})
            end),
            receive {listening, Pid} -> ok after 5000 * length(Listeners) -> error(listener_timeout) end
    end.

%% Only the listener reads the login and trust roots. Reuse that configuration
%% across reconnects. Announce the service only after LISTEN has committed.
live_listen({Env, {_, _, Channel} = Transport}) ->
    Broker = self(),
    Ref = make_ref(),
    Pid = spawn_link(fun() ->
        process_flag(sensitive, true),
        try
            Options = pg_options(Env),
            {ok, Conn, Pending} = live_subscribe(Options, Channel),
            Broker ! {listening, Ref},
            live_socket(Broker, Ref, Options, Channel, Conn, Pending)
        catch _:_ -> exit(listener_unavailable) end
    end),
    receive {listening, Ref} -> {{Pid, Ref}, Transport}
    after 5000 -> error(listener_timeout) end.

%% LISTEN takes an identifier. Its only source is the keyed live_channel/1
%% digest. Parse exactly one statement on this dedicated, unpooled socket.
live_subscribe(Options, Channel) ->
    match = re:run(Channel, <<"\\Aaiv_[0-9a-f]{48}\\z">>, [{capture,none}]),
    Deadline = erlang:monotonic_time(millisecond) + 4500,
    try aiv_pg_open(Options, Deadline) of
        Conn ->
            try
                Sql = <<"LISTEN ", Channel/binary>>,
                ok = aiv_pg_send(Conn, <<
                    $P,(byte_size(Sql)+8):32,0,Sql/binary,0,0:16,
                    $B,12:32,0,0,0:16,0:16,0:16,
                    $E,9:32,0,0:32,
                    $S,4:32>>),
                {$1, <<>>} = aiv_pg_recv(Conn, 8192),
                {$2, <<>>} = aiv_pg_recv(Conn, 8192),
                {$C, <<"LISTEN",0>>} = aiv_pg_recv(Conn, 8192),
                Pending = live_listen_ready(Conn, 16, []),
                {ok, setelement(3, Conn, infinity), Pending}
            catch _:_ -> aiv_pg_close(Conn), unavailable end
    catch _:_ -> unavailable end.

%% A notification can race ReadyForQuery. Bound this short startup queue.
live_listen_ready(Conn, Left, Pending) ->
    case aiv_pg_recv(Conn, 8192) of
        {$Z, <<"I">>} -> lists:reverse(Pending);
        {$A, Packet} when Left > 0 -> live_listen_ready(Conn, Left-1, [Packet|Pending])
    end.

live_socket(Broker, Ref, Options, Channel, Conn, Pending) ->
    try
        [live_notify(Broker, Ref, Channel, Packet) || Packet <- Pending],
        live_receive(Broker, Ref, Channel, Conn)
    catch _:_ -> ok
    after aiv_pg_close(Conn) end,
    live_reconnect(Broker, Ref, Options, Channel, 100).

live_reconnect(Broker, Ref, Options, Channel, Delay) ->
    timer:sleep(Delay),
    case is_process_alive(Broker) of
        false -> ok;
        true ->
            case live_subscribe(Options, Channel) of
                unavailable -> live_reconnect(Broker, Ref, Options, Channel, min(2000, Delay*2));
                {ok, Conn, Pending} -> live_socket(Broker, Ref, Options, Channel, Conn, Pending)
            end
    end.

%% The socket stays passive. Sync probes an idle connection without a
%% transaction or a change to the subscription. No other queries run here.
live_receive(Broker, Ref, Channel, {Transport, Socket, _} = Conn) ->
    true = is_process_alive(Broker),
    Message = case Transport:recv(Socket, 5, 15000) of
        {error, timeout} ->
            ok = aiv_pg_send(Conn, <<$S,4:32>>),
            aiv_pg_recv(Conn, 8192);
        {ok, <<Tag, Length:32>>} when Length > 4, Length =< 8196 ->
            {ok, Body} = Transport:recv(Socket, Length-4, 5000),
            {Tag, Body}
    end,
    case Message of
        {$A, Packet} -> live_notify(Broker, Ref, Channel, Packet);
        {$Z, <<"I">>} -> ok;
        {$N, _} -> ok;
        {$S, _} -> ok
    end,
    live_receive(Broker, Ref, Channel, Conn).

%% One outstanding delivery per primary. The broker still authenticates
%% the envelope before touching any roster or issuing an invalidation.
live_notify(Broker, Ref, Channel, Packet) ->
    <<_:32, Channel:52/binary, 0, Data/binary>> = Packet,
    [Payload, <<>>] = binary:split(Data, <<0>>),
    ok = gen_server:call(Broker, {notification, Ref, Payload}, infinity).

%% Each active room has one local relay. A movement schedules at most one
%% refresh per room per host, independent of the number of open streams.
live_broker(Channels, Streams, Rooms) ->
    {Next, Active} = receive
        {'$gen_call', {Listener, _} = From, {notification, Ref, Payload}}
                when is_map_key({Listener, Ref}, Channels) ->
            Transport = maps:get({Listener, Ref}, Channels),
            Safe = try live_deliver(Transport, Payload, Rooms) catch _:_ -> Rooms end,
            gen_server:reply(From, ok),
            {Streams, Safe};
        expire ->
            live_expire(),
            erlang:send_after(1000, self(), expire),
            {Streams, maps:map(fun live_wake/2, Rooms)};
        {'$gen_call', From, {watch, Pid, Digest, Root, Room, Read}} ->
            {Kept, Open} = live_share(Digest, Streams, Rooms),
            case map_size(Kept) < ?LIVE_STREAMS of
                true ->
                    Mon = monitor(process, Pid),
                    {Relay, Root, Since, Count, Status} = live_group(Root, Room, Read, Open),
                    Relay ! {join, Mon, Pid},
                    gen_server:reply(From, {ok, Mon, Relay, Since}),
                    Order = erlang:unique_integer([monotonic]),
                    {Kept#{Mon => {Room, Relay, Pid, Order, binary:copy(Digest)}},
                     Open#{Room => {Relay, Root, Since, Count + 1, Status}}};
                false ->
                    gen_server:reply(From, full),
                    {Kept, Open}
            end;
        {ready, Room, Relay} ->
            case maps:find(Room, Rooms) of
                {ok, {Relay, Root, Since, Count, _}} ->
                    {Streams, Rooms#{Room := {Relay, Root, Since, Count, ready}}};
                _ -> {Streams, Rooms}
            end;
        {'DOWN', Mon, process, _, _} -> live_left(Mon, Streams, Rooms)
    end,
    live_broker(Channels, Next, Active).

live_group(_, Room, _, Rooms) when is_map_key(Room, Rooms) -> maps:get(Room, Rooms);
live_group(Root, Room, {_, Opened} = Read, _) ->
    Relay = spawn(fun() ->
        process_flag(sensitive, true),
        live_relay(Root, Room, Read, #{})
    end),
    {Relay, Root, Opened, 0, ready}.

live_left(Mon, Streams, Rooms) ->
    {{Room, Relay, _, _, _}, Rest} = maps:take(Mon, Streams),
    case maps:find(Room, Rooms) of
        {ok, {Relay, _, _, 1, _}} ->
            Relay ! stop,
            {Rest, maps:remove(Room, Rooms)};
        {ok, {Relay, Root, Since, Count, Status}} ->
            Relay ! {leave, Mon},
            {Rest, Rooms#{Room := {Relay, Root, Since, Count - 1, Status}}};
        _ -> {Rest, Rooms}
    end.

%% Without a share, one person with a loop could take the streams of everybody.
%% One stream more than the share ends the oldest of the same token. Its worker
%% owns the socket, so the connection ends with it, also in the middle of a send.
live_share(Digest, Streams, Rooms) ->
    Own = [{Order, Mon, Pid} || Mon := {_, _, Pid, Order, D} <- Streams, D =:= Digest],
    case length(Own) < ?LIVE_SHARE of
        true -> {Streams, Rooms};
        false ->
            {_, Mon, Pid} = lists:min(Own),
            exit(Pid, kill),
            demonitor(Mon, [flush]),
            live_left(Mon, Streams, Rooms)
    end.

live_wake(_, {Relay, Root, Since, Count, ready}) ->
    Relay ! changed,
    {Relay, Root, Since, Count, pending};
live_wake(_, Entry) -> Entry.

live_deliver({Algorithm, Key, Channel}, Payload, Rooms) ->
    <<Nonce:12/binary, Tag:16/binary, Cipher/binary>> = base64:decode(Payload),
    <<Time:64, Event/binary>> = crypto:crypto_one_time_aead(Algorithm, Key, Nonce, Cipher, Channel, Tag, false),
    Now = erlang:system_time(microsecond),
    true = Time > Now - web_lease_us() andalso Time =< Now + 1000000,
    case Event of
        <<0, V:64, Root:32/binary, Resets/binary>> when byte_size(Resets) rem 32 =:= 0 ->
            Keep = lists:foldl(fun(Room, Acc) ->
                live_retire(Room, Time),
                ets:delete(aiv_roster, Room),
                case maps:take(Room, Acc) of
                    error -> Acc;
                    {{Relay, _, _, _, _}, Rest} -> Relay ! stop, Rest
                end
            end, Rooms, [Room || <<Room:32/binary>> <= Resets]),
            live_seen(Root, V, Time),
            maps:map(fun(Room, {_, Project, _, _, _} = Group) ->
                case Project =:= Root of true -> live_wake(Room, Group); false -> Group end
            end, Keep);
        <<1, V:64, Room:32/binary, Peer:32/binary, Slot:32/binary, Motion/binary>> ->
            live_update(Room, Peer, Slot, Time, V, Motion),
            case maps:find(Room, Rooms) of
                {ok, Group} -> Rooms#{Room := live_wake(Room, Group)};
                error -> Rooms
            end
    end.

%% Remember the contiguous range of complete invalidations per project.
%% Each deletion has already cleared the room before the range advances.
live_seen(_, 0, _) -> ok;
live_seen(Root, V, Time) ->
    Full = ets:info(aiv_seen, size) >= 1024,
    case ets:lookup(aiv_seen, Root) of
        [{_, _, Last, _}] when V =< Last -> ok;
        [{_, First, Last, _}] when V =:= Last + 1 ->
            ets:insert(aiv_seen, {Root, First, V, Time});
        [] when Full -> ok;
        _ -> ets:insert(aiv_seen, {Root, V, V, Time})
    end.

live_entries(Room) ->
    case ets:lookup(aiv_roster, Room) of
        [] -> #{};
        [{_, Entries}] -> Entries
    end.

live_admit(_, _, _, <<0>>) -> true;
live_admit(Room, Peer, Slot, _) ->
    Entries = live_entries(Room),
    Tabs = maps:get(Peer, Entries, #{}),
    (map_size(Entries) > 0 orelse ets:info(aiv_roster, size) < 1024) andalso
    (is_map_key(Peer, Entries) orelse map_size(Entries) < web_peer_limit()) andalso
    (is_map_key(Slot, Tabs) orelse map_size(Tabs) < 4).

%% Keep late-packet fences separate from live capacity. An unknown leave
%% allocates no session. The table is private to the notification broker.
live_retire(Key, Time) ->
    case ets:info(aiv_closed, size) < 65536 of
        true -> ets:insert(aiv_closed, {Key, Time});
        false -> ok
    end.

live_update(Room, Peer, Slot, Time, V, Motion) ->
    Entries = live_entries(Room),
    Tabs = maps:get(Peer, Entries, #{}),
    {Last, _, _} = maps:get(Slot, Tabs, {0, 0, <<>>}),
    true = Time > Last,
    true = Time > ets:lookup_element(aiv_closed, Room, 2, 0),
    true = Time > ets:lookup_element(aiv_closed, Slot, 2, 0),
    case Motion of
        <<0>> when not is_map_key(Slot, Tabs) -> ok;
        <<0>> ->
            live_retire(Slot, Time),
            Remaining = case map_size(Tabs) of
                1 -> maps:remove(Peer, Entries);
                _ -> Entries#{Peer := maps:remove(Slot, Tabs)}
            end,
            live_store(Room, Remaining);
        _ ->
            true = live_admit(Room, Peer, Slot, Motion),
            live_store(Room, Entries#{Peer => Tabs#{Slot => {Time, V, Motion}}})
    end.

live_store(Room, Active) when map_size(Active) =:= 0 -> ets:delete(aiv_roster, Room);
live_store(Room, Active) -> ets:insert(aiv_roster, {Room, Active}).

live_expire() ->
    Cutoff = erlang:system_time(microsecond) - web_lease_us(),
    ets:select_delete(aiv_seen, [{{'_', '_', '_', '$1'}, [{'<', '$1', Cutoff}], [true]}]),
    ets:select_delete(aiv_closed, [{{'_', '$1'}, [{'<', '$1', Cutoff}], [true]}]),
    ets:foldl(fun({Room, Entries}, ok) ->
        Active = maps:filtermap(fun(_, Tabs) ->
            Current = maps:filter(fun(_, {Time, _, _}) -> Time > Cutoff end, Tabs),
            case map_size(Current) of 0 -> false; _ -> {true, Current} end
        end, Entries),
        case Active =:= Entries of
            true -> ok;
            false -> live_store(Room, Active)
        end,
        ok
    end, ok, aiv_roster).

live_peers(Root, Room, V) ->
    %% A room present at adjacent revisions cannot have disappeared between
    %% them. Older cursors require proof of every intervening invalidation.
    %% Read the range before the roster so a reset cannot certify old slots.
    Minimum = case ets:lookup(aiv_seen, Root) of
        [{_, First, Last, _}] when Last >= V - 1 -> min(First, V) - 1;
        _ -> V - 1
    end,
    Cutoff = erlang:system_time(microsecond) - web_lease_us(),
    lists:filtermap(fun({Peer, Tabs}) ->
        case [{Time, Motion} || {Time, At, Motion} <- maps:values(Tabs),
                Time > Cutoff, At >= Minimum, At =< V] of
            [] -> false;
            Active ->
                Cursor = case lists:max(Active) of
                    {_, <<1>>} -> null;
                    {_, <<2, X:32/signed, Y:32/signed>>} -> #{<<"x">> => X, <<"y">> => Y}
                end,
                {true, #{<<"peer">> => binary:encode_hex(Peer, lowercase), <<"cursor">> => Cursor}}
        end
    end, lists:sort(maps:to_list(live_entries(Room)))).

%% Keep the credential digest of an admitted reader, never its raw bearer.
%% The root and room include the active grant epoch. All readers receive
%% identical public room data within that epoch. A change cuts the stream.
%% The digest also names whose share of the streams this one takes.
live_reader(Owner, Headers, {events, Key, Name, Id}) ->
    Physical = doc_room_key(Key, Name, Id),
    {Token, {Key, Action}} = gate_input(?HTTP_BODY(Headers, {presence, Key, Name, Id, read})),
    Digest = binary:encode_hex(crypto:hash(sha256, Token), lowercase),
    {Digest, fun(Previous) ->
        Start = erlang:monotonic_time(microsecond),
        Check = fun(Directory, Ns, TokenDigest, Live) ->
            {{_, _, #{<<"version">> := Current}}, read} = Result = Action(Directory, Ns, TokenDigest, Live),
            %% A missed NOTIFY must not silently carry an old subscriber
            %% across deletion and reuse. Reconnect if the gap is too large.
            gate_require(Current >= Previous andalso Current - Previous =< web_edit_window()),
            gate_require(lists:all(fun(V) ->
                Rows = maps:get(Name, related_revision(Physical, V, Live)),
                lists:any(fun(#{<<"id">> := I}) -> I =:= Id end, Rows)
            end, lists:seq(Previous + 1, max(Previous, Current - 1)))),
            Result
        end,
        try gate_authorized(Digest, {Key, Check}, Owner) of
            {Result, read} ->
                request_trace(transaction, outcome, refresh, 200, Start),
                Result
        catch _:_ -> denied end
    end}.

%% Authorization and decryption happen once per refresh. Replace the
%% initiating reader's identity with each recipient's own room identity.
%% Wait for each writer's acknowledgement before queuing another message.
live_relay(Root, Room, {Fetch, Version} = Read, Members) ->
    receive
        {join, Mon, Pid} ->
            live_relay(Root, Room, Read, Members#{Mon => {Pid, ready}});
        {leave, Mon} ->
            live_relay(Root, Room, Read, maps:remove(Mon, Members));
        {sent, Mon} ->
            Ready = case maps:find(Mon, Members) of
                {ok, {Pid, _}} -> Members#{Mon := {Pid, ready}};
                error -> Members
            end,
            live_relay(Root, Room, Read, Ready);
        changed ->
            timer:sleep(40),
            aiv_live ! {ready, Room, self()},
            case Fetch(Version) of
                {Root, Room, Snapshot} ->
                    Public = maps:remove(<<"self">>, Snapshot),
                    Next = maps:map(fun
                        (_, {Pid, ready}) ->
                            Pid ! {snapshot, Public},
                            {Pid, pending};
                        (_, Pending) -> Pending
                    end, Members),
                    live_relay(Root, Room, {Fetch, maps:get(<<"version">>, Snapshot)}, Next);
                _ -> ok
            end;
        stop -> ok
    end.

%% Transfer socket ownership to a monitored stream worker. A subscriber
%% never occupies an HTTP acceptor or holds a database connection while idle.
live_handoff({Transport, Handle} = Socket, {stream, Root, Room, Snapshot, {Digest, Read}}) ->
    Opened = maps:get(<<"version">>, Snapshot),
    Worker = spawn(fun() ->
        process_flag(sensitive, true),
        receive
            {start, Mon, Relay, Since} ->
                try
                    Ref = monitor(process, Relay),
                    ok = Transport:send(Handle, <<
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n"
                        "X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n"
                        "Cache-Control: no-store\r\nX-Accel-Buffering: no\r\nConnection: close\r\n\r\n">>),
                    ok = live_send(Socket, Snapshot),
                    %% A slow handoff can join a relay created after deletion
                    %% and reuse of the room ID. The relay checks continuity
                    %% from Since. Only an earlier, nonadjacent opening needs
                    %% its own history check before accepting relay updates.
                    case Opened + 1 < Since of
                        true -> {Root, Room, _} = Read(Opened);
                        false -> ok
                    end,
                    live_stream(Socket, Mon, Relay, Ref, Snapshot)
                catch _:_ -> ok
                after close_socket(Socket) end;
            cancel -> ok
        after 3000 -> ok end
    end),
    Reader = {Read, Opened},
    try gen_server:call(aiv_live, {watch, Worker, Digest, Root, Room, Reader}, 1000) of
        {ok, Mon, Relay, Since} ->
            case Transport:controlling_process(Handle, Worker) of
                ok -> Worker ! {start, Mon, Relay, Since}, handed_off;
                _ -> Worker ! cancel, close_socket(Socket)
            end;
        full ->
            Worker ! cancel,
            web_respond(Socket, 503, #{<<"error">> => <<"unavailable">>}, false)
    catch _:_ ->
        Worker ! cancel,
        web_respond(Socket, 503, #{<<"error">> => <<"unavailable">>}, false)
    end.

live_send({Transport, Handle}, Snapshot) ->
    Transport:send(Handle, [<<"event: snapshot\ndata: ">>, encode_reply(Snapshot), <<"\n\n">>]).

live_stream({Transport, Handle} = Socket, Mon, Relay, Ref, Last) ->
    receive
        {snapshot, Public} ->
            Snapshot = Public#{<<"self">> => maps:get(<<"self">>, Last)},
            ok = case Last of
                Snapshot -> Transport:send(Handle, <<": keepalive\n\n">>);
                _ -> live_send(Socket, Snapshot)
            end,
            Relay ! {sent, Mon},
            live_stream(Socket, Mon, Relay, Ref, Snapshot);
        {'DOWN', Ref, process, Relay, _} -> ok
    after 7000 -> ok end.
-else.
web_start(_, _) -> ok.
live_commit(_, _, _) -> ok.
live_route(_, _, _, _) -> missing.
live_handle(_, _, _, _, _) -> throw(aiv_denied).
live_action(_, _, _, _, _, _, _) -> throw(aiv_denied).
live_handoff(_, _) -> throw(aiv_denied).
live_reader(_, _, _) -> throw(aiv_denied).
-endif.
