%% The listener of every host: it accepts connections, reads requests and gives turns.
%% The host brings http_request/5 and respond/3, and says what a request means.
%% Connections that the host reads at once, and requests that it answers at once.
-define(READERS, 128).
-define(TURNS, 16).
%% Connections that stay open after an answer, and the milliseconds that one of them waits
%% for its next request. They take no reader and no turn while they wait.
-define(KEPT, 512).
-define(IDLE_TIME, 15000).
%% Milliseconds from the accept to the end of the head, with the TLS handshake,
%% and to the end of the body.
-define(HEAD_TIME, 3000).
-define(BODY_TIME, 5000).
%% The longest target, and the longest header. RFC 9112 asks for request lines of at least 8000
%% bytes. Erlang closes the socket after a line that is longer than the second number, so
%% nobody can answer that one. The readers hold 16 MB of such lines at most.
-define(LINE_SIZE, 8192).
-define(LINE_READ, 131072).
%% The headers that one request can have.
-define(HEADERS, 32).

%% A client that sends nothing holds a reader, never one of the few turns. The backlog
%% holds whoever finds every reader taken.
listen(Port, Open, State, Owner) ->
    Options = [
        binary, {active, false}, {reuseaddr, true}, {backlog, 128}, {nodelay, true},
        {packet, http_bin}, {packet_size, ?LINE_READ}, {send_timeout, 5000}
    ],
    {L, Scheme, Host} = Open(Port, Options, State),
    %% How people reach this host. Behind a proxy the socket does not say it.
    persistent_term:put(aiv_scheme, Scheme),
    Main = self(),
    spawn_link(fun() ->
        process_flag(trap_exit, true),
        Pool = self(),
        Reader = fun() -> spawn_link(fun() -> accept(L, Owner, Host, Pool) end) end,
        [Reader() || _ <- lists:seq(1, ?READERS)],
        readers(Main, Reader, #{}, #{}, queue:new())
    end),
    case file:write(standard_io, [Scheme, Host, <<"/\n">>]) of
        ok -> ok;
        %% Whoever fixed the port knows the address. Nobody could find another one.
        {error, _} when Port > 0 -> ok
    end.

-ifdef(AIV_HTTPS_ONLY).
http_listener(_, _, _) -> halt(64).
-else.
http_listener(Port, Options, _) ->
    {ok, L} = gen_tcp:listen(Port, [{ip, ?LOCAL} | Options]),
    {ok, Actual} = inet:port(L),
    {{gen_tcp, L}, <<"http://">>, <<"127.0.0.1:", (integer_to_binary(Actual))/binary>>}.
-endif.

%% Each reader takes one connection and ends with it. The end of a reader returns its turn,
%% however it ended, and starts the next one. A connection that stays open has started its
%% successor before, so it starts no other one.
readers(Main, Reader, Busy, Kept, Waiting) ->
    {Working, Open, Queue} = receive
        {turn, Pid} -> {Busy, Kept, queue:in(Pid, Waiting)};
        {idle, Pid} ->
            is_map_key(Pid, Kept) orelse Reader(),
            {maps:remove(Pid, Busy), Kept#{Pid => true}, Waiting};
        {'EXIT', Main, Reason} -> exit(Reason);
        {'EXIT', _, listener_unavailable} -> exit(listener_unavailable);
        {'EXIT', Pid, _} ->
            is_map_key(Pid, Kept) orelse Reader(),
            {maps:remove(Pid, Busy), maps:remove(Pid, Kept), queue:delete(Pid, Waiting)}
    end,
    {Next, Left} = turns(Working, Open, Queue),
    readers(Main, Reader, Next, Open, Left).

%% A turn also says whether there is room for this connection to stay open.
turns(Busy, Kept, Waiting) when map_size(Busy) < ?TURNS ->
    case queue:out(Waiting) of
        {empty, _} -> {Busy, Waiting};
        {{value, Pid}, Rest} ->
            Room = is_map_key(Pid, Kept) orelse map_size(Kept) + map_size(Busy) < ?KEPT,
            Pid ! {turn, self(), Room},
            turns(Busy#{Pid => true}, Kept, Rest)
    end;
turns(Busy, _, Waiting) -> {Busy, Waiting}.

accept(L, Owner, Host, Pool) ->
    case accept_socket(L) of
        {ok, Socket, Start} ->
            connection(Socket, Owner, Host, Pool, fun() -> http_read(Socket, Host, Start) end);
        rejected -> ok
    end.

connection(Socket, Owner, Host, Pool, Read) ->
    try
        case try Read() catch throw:{long, _, _} = Long -> Long; _:_ -> invalid end of
            {long, Status, What} -> http_long(Socket, Status, What);
            Request ->
                Keep = case Request of
                    invalid -> false;
                    _ ->
                        Pool ! {turn, self()},
                        receive {turn, Pool, Room} -> Room andalso http_stays(Request) end
                end,
                http_request(Socket, Owner, Host, Request, Keep)
        end
    of
        handed_off -> ok;
        kept ->
            Pool ! {idle, self()},
            {Transport, Handle} = Socket,
            case Transport:recv(Handle, 0, ?IDLE_TIME) of
                {ok, Line} ->
                    Start = erlang:monotonic_time(millisecond),
                    connection(Socket, Owner, Host, Pool, fun() -> http_read(Socket, Host, Start, Line) end);
                {error, _} -> close_socket(Socket)
            end;
        _ -> close_socket(Socket)
    catch _:_ ->
        %% The peer may have disappeared while we were reading.
        try respond(Socket, 400, #{<<"error">> => <<"invalid">>})
        catch _:_ -> ok end,
        close_socket(Socket)
    end.

accept_socket({Transport, L}) ->
    Accepted = case Transport of
        gen_tcp -> gen_tcp:accept(L);
        ssl -> ssl:transport_accept(L)
    end,
    Start = erlang:monotonic_time(millisecond),
    case Accepted of
        {ok, S} when Transport =:= gen_tcp -> {ok, {gen_tcp, S}, Start};
        {ok, S} -> handshake(S, Start);
        {error, econnaborted} -> rejected;
        {error, econnreset} -> rejected;
        {error, _} -> exit(listener_unavailable)
    end.

handshake(S, Start) ->
    %% A failed handshake is never an HTTP connection, even for an error reply.
    try ssl:handshake(S, ?HEAD_TIME) of
        {ok, Tls} -> {ok, {ssl, Tls}, Start};
        {error, _} -> close_socket({ssl, S}), rejected
    catch _:_ -> close_socket({ssl, S}), rejected end.

close_socket({gen_tcp, S}) -> gen_tcp:close(S);
close_socket({ssl, S}) ->
    try ssl:close(S, 1000) catch _:_ -> ok end.

recv({Transport, Socket}, Count, Deadline) ->
    Remaining = Deadline - erlang:monotonic_time(millisecond),
    true = Remaining > 0,
    {ok, Packet} = Transport:recv(Socket, Count, Remaining),
    Packet.

%% The whole request, before it has a turn. A route decides later whether it
%% wants this method, type and size.
http_read(Socket, Host, Start) ->
    http_read(Socket, Host, Start, recv(Socket, 0, Start + ?HEAD_TIME)).

http_read(_, _, _, {http_request, _, {abs_path, Path}, _}) when byte_size(Path) > ?LINE_SIZE ->
    throw({long, 414, <<"target">>});
http_read(Socket, Host, Start, {http_request, Method, {abs_path, Path}, {1,1}}) ->
    Headers = http_headers(Method, Socket, Host, Start + ?HEAD_TIME),
    {Method, Path, Headers, http_body(Socket, Headers, Start + ?BODY_TIME)}.

%% Answer, and take what the client still sends. Whoever closes before that resets the
%% connection, and the answer goes with it.
http_long({Transport, Handle} = Socket, Status, What) ->
    _ = respond(Socket, Status, #{<<"error">> => What}),
    _ = raw_body(Socket),
    _ = Transport:shutdown(Handle, write),
    http_rest(Socket, ?LINE_READ, erlang:monotonic_time(millisecond) + 1000).

http_rest({Transport, Handle} = Socket, Left, Deadline) ->
    Wait = Deadline - erlang:monotonic_time(millisecond),
    case Left > 0 andalso Wait > 0 andalso Transport:recv(Handle, 0, Wait) of
        {ok, Bytes} -> http_rest(Socket, Left - byte_size(Bytes), Deadline);
        _ -> closed
    end.

http_body(Socket, #{<<"content-length">> := Size}, Deadline) when Size =/= <<"0">> ->
    true = byte_size(Size) =< 7,
    N = binary_to_integer(Size),
    Size = integer_to_binary(N),
    true = N > 0 andalso N =< ?MAX_FRAME,
    ok = raw_body(Socket),
    recv(Socket, N, Deadline);
http_body(_, _, _) -> <<>>.

%% A request with a body has changed how the socket is read, so its connection ends.
http_stays({Method, _, Headers, <<>>}) when Method =:= 'GET'; Method =:= 'HEAD' ->
    Said = string:lowercase(maps:get(<<"connection">>, Headers, <<>>)),
    binary:match(Said, <<"close">>) =:= nomatch;
http_stays(_) -> false.

http_headers(Method, Socket, Host, Deadline) ->
    Headers = headers(Socket, Deadline, #{}),
    #{<<"host">> := Host} = Headers,
    false = maps:is_key(<<"transfer-encoding">>, Headers),
    false = maps:is_key(<<"content-encoding">>, Headers),
    %% Native clients need no browser headers. When present they must
    %% describe this listener, even for requests with an explicit bearer.
    Origin = <<(persistent_term:get(aiv_scheme))/binary,Host/binary>>,
    Origin = maps:get(<<"origin">>, Headers, Origin),
    case maps:get(<<"sec-fetch-site">>, Headers, <<"none">>) of
        Own when Own =:= <<"none">>; Own =:= <<"same-origin">> -> Headers;
        _ ->
            %% Somebody follows a link on another website. A page answers that, and a
            %% service never does. The mark is an atom, so no header can have its name.
            #{<<"sec-fetch-mode">> := <<"navigate">>, <<"sec-fetch-dest">> := <<"document">>} = Headers,
            true = Method =:= 'GET' orelse Method =:= 'HEAD',
            Headers#{cross => true}
    end.

raw_body({gen_tcp, S}) -> inet:setopts(S, [{packet, raw}]);
raw_body({ssl, S}) -> ssl:setopts(S, [{packet, raw}]).

headers(Socket, Deadline, Acc) ->
    case recv(Socket, 0, Deadline) of
        http_eoh -> Acc;
        {http_header, _, _, _, Value} when byte_size(Value) > ?LINE_SIZE; map_size(Acc) =:= ?HEADERS ->
            throw({long, 431, <<"headers">>});
        {http_header, _, _, Name, Value} ->
            %% http_bin retains folded lines inside the preceding value.
            %% No second authority or credential may hide in a continuation.
            nomatch = binary:match(Value, [<<"\r">>, <<"\n">>, <<0>>]),
            Key = string:lowercase(Name),
            false = maps:is_key(Key, Acc),
            headers(Socket, Deadline, Acc#{Key => Value})
    end.

request_trace(Type, Field, Label, Code, Start) when is_atom(Label) ->
    case os:getenv("AIV_TRACE") of
        "1" ->
            request_event(#{event => Type, status => Code, Field => Label,
                            duration_us => erlang:monotonic_time(microsecond) - Start});
        _ -> ok
    end.

%% One line for the operator. No key, id, field or text of a person belongs here.
request_event(Event) ->
    try file:write(standard_error, [json:encode(Event), $\n])
    catch _:_ -> ok end.
