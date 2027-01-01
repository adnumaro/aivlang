%% A transaction worker can also own one private, local, append-only ledger.
%% This host alone installs the exact value submitted to the pure Aiv voter.
%% Unguarded loopback clients are trusted even for reads. No remote or shared disk.
-include_lib("kernel/include/file.hrl").
-define(MAX_FRAME, 1048576).
-define(LOCAL, {127,0,0,1}).
-ifdef(AIV_GATED).
-define(INIT_GUARD(State), gate_start(State)).
-define(TRANSACT(Input,State), gate_transact(Input,State)).
-define(HTTP_BODY(Headers,Bytes), {http, maps:get(<<"authorization">>, Headers, <<>>), Bytes}).
-else.
-define(INIT_GUARD(State), State).
-define(TRANSACT(Input,State), transact(Input,State)).
-define(HTTP_BODY(Headers,Bytes), Bytes).
-endif.
-record(ledger, {dir, seal, ids = #{}, rows = #{}}).

ledger(Backend, [Location]) -> host(Backend, Location, pipe);
ledger(Backend, [Location, "--port", Number]) ->
    ledger_port(Backend, Location, Number, fun http_listener/3);
ledger(postgres, [Location, "--port", Number, "--https", File]) ->
    ledger_port(postgres, Location, Number, https_listener(File));
ledger(_, _) -> halt(64).

%% Only the checked wrapper of a web service includes the HTTPS implementation.
-ifndef(AIV_WEB).
https_listener(_) -> halt(64).
web_start(_, _) -> ok.
-endif.

ledger_port(Backend, Location, Number, Open) ->
    try list_to_integer(Number) of
        Port when Port >= 0, Port =< 65535 -> host(Backend, Location, {Port, Open});
        _ -> halt(64)
    catch error:badarg -> halt(64)
    end.

host(Backend, Location, Mode) ->
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    try
        case Backend of
            postgres -> run_host(Mode, pg_open(Location));
            files ->
                {Lease, Seal} = acquire(Location),
                try run_host(Mode, recover(Location, Seal))
                after gen_udp:close(Lease) end
        end
    catch
        throw:{aiv_storage_format, Message} ->
            io:format(standard_error, "Aiv ledger closed. ~s~n", [Message]),
            halt(74);
        throw:{aiv_refused, Why} ->
            {Env, _} = aiv_storage(),
            io:format(standard_error, "Aiv ledger closed. ~s~n", [seal_refusal(Why, Env)]),
            halt(74);
        _:_ ->
            %% Never continue with potentially stale memory after an I/O failure.
            io:format(standard_error, "Aiv ledger unavailable. Check ownership, integrity and storage.~n", []),
            halt(74)
    end.

-ifdef(AIV_PAGES).
-define(START_PAGES(Mode), case Mode of pipe -> ok; _ -> pages_ready() end).
-else.
-define(START_PAGES(Mode), ok).
-endif.

run_host(Mode, State) ->
    ok = ?START_PAGES(Mode),
    ok = web_start(Mode, State),
    %% The root is not needed after opening storage. This limits further
    %% inheritance and does not guarantee erasure from OS memory.
    {Env, _} = aiv_storage(),
    true = os:unsetenv(Env),
    ok = ledger_clear_database(),
    Ready = ?INIT_GUARD(State),
    case Mode of
        pipe -> pipe(Ready);
        {Port, Open} ->
            %% Files have one serialized owner. PostgreSQL serializes conflicting votes
            %% across all processes.
            Owner = case Ready of #ledger{} -> self(); _ -> Ready end,
            ok = listen(Port, Open, Ready, Owner),
            serve(Ready)
    end.

-ifdef(AIV_SHARDS).
ledger_clear_database() ->
    lists:foreach(fun(Id) -> true = os:unsetenv(shard_env(Id)) end, ?AIV_SHARDS),
    true = os:unsetenv("AIV_SHARD"),
    true = os:unsetenv("AIV_DATABASE_URL"),
    ok.
-else.
ledger_clear_database() ->
    true = os:unsetenv("AIV_DATABASE_URL"),
    ok.
-endif.

%% A persistent exclusive loopback binding is a process lease for one host.
%% The OS releases it on kill. An unrelated port collision fails closed.
%% Two processes racing to initialize the directory cannot both publish.
acquire(Dir) ->
    case file:make_dir(Dir) of
        ok -> ok = file:change_mode(Dir, 8#700);
        {error, eexist} -> {ok, #file_info{type = directory}} = file:read_link_info(Dir)
    end,
    Options = [{ip, ?LOCAL}, {active, false}, {reuseaddr, false}],
    case entries(Dir) of
        [] ->
            {ok, Socket} = gen_udp:open(0, Options),
            {ok, Port} = inet:port(Socket),
            Name = crypto:strong_rand_bytes(16),
            {Root, Scope, Keys} = {file_root(), file_scope(Name), seal_new()},
            [Mark, Sealed] = seal_wrap(Root, Scope, aiv_shape(), Keys),
            publish(Dir, "lease", <<"AIV3", Port:16, Name/binary, Mark/binary, Sealed/binary>>),
            {Socket, seal_keys(Scope, aiv_shape(), Keys)};
        _ ->
            %% The keys of the directory lie in its lease, as those of a namespace in a table.
            <<"AIV3", Port:16, Name:16/binary, Mark:8/binary, Sealed/binary>> =
                read_regular(filename:join(Dir, "lease"), 1024),
            {Root, Scope} = {file_root(), file_scope(Name)},
            Keys = seal_opened(Root, Scope, aiv_shape(), [Mark, Sealed]),
            true = Port > 0,
            {ok, Socket} = gen_udp:open(Port, Options),
            {Socket, seal_keys(Scope, aiv_shape(), Keys)}
    end.

file_root() -> {Env, _} = aiv_storage(), seal_root(Env).
%% The port is only the lease of this computer, so no value is bound to it.
file_scope(Name) -> seal_scope([<<"files">>, Name]).

entries(Dir) ->
    {ok, Names} = file:list_dir(Dir),
    [Name || Name <- Names, not lists:prefix(".pending.", Name)].

%% Only the hard link is the commit point. File sync precedes publication.
%% A kill may leave a temporary link, which recovery always ignores.
publish(Dir, Name, Bytes) ->
    Unique = os:getpid() ++ "." ++ integer_to_list(erlang:system_time(nanosecond)),
    Pending = filename:join(Dir, ".pending." ++ Unique),
    {ok, File} = file:open(Pending, [write, binary, raw, exclusive]),
    try
        ok = file:change_mode(Pending, 8#600),
        ok = file:write(File, Bytes),
        ok = file:sync(File)
    after ok = file:close(File) end,
    ok = file:make_link(Pending, filename:join(Dir, Name)),
    _ = file:delete(Pending),
    ok.

read_regular(Path, Limit) ->
    {ok, #file_info{type = regular, size = Size}} = file:read_link_info(Path),
    true = Size =< Limit,
    {ok, Bytes} = file:read_file(Path),
    Bytes.

record_name(N) -> integer_to_list(N) ++ ".commit".

%% Authenticate each frame at its position in this particular journal. Replay
%% committed facts, never re-run a possibly changed policy during recovery.
load(#ledger{dir = Dir, seal = Seal}, N) ->
    <<Request:32/binary, Entity:32/binary, Revision:64, Frame/binary>> =
        read_regular(filename:join(Dir, record_name(N)), 2 * ?MAX_FRAME),
    {Command, _} = open_frame(Seal, N, [Request, Entity, Revision, Frame]),
    Command.

recover(Dir, Seal) ->
    Entries = entries(Dir),
    true = lists:member("lease", Entries),
    lists:foldl(fun(N, State) ->
        Command = load(State, N),
        {new, _} = check(Command, State),
        install(Command, State)
    end, #ledger{dir = Dir, seal = Seal}, lists:seq(1, length(Entries) - 1)).

identifier(Name) when is_binary(Name), byte_size(Name) =< 128 ->
    match = re:run(Name, <<"\\A[A-Za-z0-9._:-]+\\z">>, [{capture, none}]).

parse(Bytes) when byte_size(Bytes) =< ?MAX_FRAME ->
    try
        {Input, _, Rest} = json:decode(Bytes, ok, #{
            object_start => fun(_) -> #{} end,
            object_push => fun field/3,
            object_finish => fun(M, Prev) -> {M, Prev} end,
            %% The same bound as decode in identity.hrl.
            integer => fun(Digits) when byte_size(Digits) =< 2468 -> binary_to_integer(Digits) end
        }),
        <<>> = string:trim(Rest, both, " \r\n\t"),
        case Input of
            #{<<"key">> := K} when map_size(Input) =:= 1 ->
                identifier(K), {read, K};
            _ -> validate_write(Input)
        end
    catch _:_ -> invalid end;
parse(_) -> invalid.

validate_write(#{<<"id">> := Id, <<"key">> := K, <<"version">> := V, <<"value">> := Value} = Input)
        when map_size(Input) =:= 4, is_map(Value), is_integer(V), V >= 0, V < 9223372036854775807 ->
    identifier(Id), identifier(K), {write, Input}.

stored(Command) -> {write, _} = validate_write(Command), ok.

row(Key, #ledger{rows = Rows}) -> maps:get(Key, Rows, {0, #{}});
row(Key, {postgres, Conn, Storage}) -> pg_row(Conn, Storage, Key).

%% Old receipts remain addressable even when a newer state exists. Keep only
%% file positions in the id index. Compare the entire original JSON value.
prior(Id, _, #ledger{ids = Ids} = State) ->
    case maps:find(Id, Ids) of
        {ok, N} -> load(State, N);
        error -> none
    end;
prior(Id, Key, {postgres, Conn, Storage}) -> pg_prior(Conn, Storage, Id, Key).

check(#{<<"id">> := Id, <<"key">> := K, <<"version">> := V} = Command, State) ->
    case prior(Id, K, State) of
        Command -> replay;
        none ->
            case row(K, State) of
                {V, Previous} -> {new, Previous};
                _ -> stale
            end;
        _ -> conflict
    end.

install(#{<<"id">> := Id, <<"key">> := K, <<"version">> := V, <<"value">> := Value},
        #ledger{rows = Rows, ids = Ids} = State) ->
    State#ledger{rows = Rows#{K => {V + 1, Value}}, ids = Ids#{Id => map_size(Ids) + 1}}.

receipt(#{<<"id">> := Id, <<"key">> := K, <<"version">> := V}) ->
    #{<<"commit">> => true, <<"id">> => Id, <<"key">> => K, <<"version">> => V + 1}.

%% Never let VM-specific map order change receipt bytes across restarts.
encode_reply(Reply) ->
    json:encode_key_value_list(lists:sort(maps:to_list(Reply)), fun json:encode_value/2).

-ifdef(AIV_REBALANCE).
-define(TRACK_REVISION(Command), move_note(Command)).
-else.
-define(TRACK_REVISION(Command), ok).
-endif.

persist(Command, #ledger{dir = Dir, ids = Ids, seal = Seal} = State) ->
    N = map_size(Ids) + 1,
    [Request, Entity, Revision, Frame] = seal_frame(Seal, N, Command),
    publish(Dir, record_name(N), [Request, Entity, <<Revision:64>>, Frame]),
    install(Command, State);
persist(Command, {postgres, Conn, Storage} = State) ->
    pg_insert(Conn, Storage, Command),
    ?TRACK_REVISION(Command),
    State.

request(Bytes, State) ->
    Start = erlang:monotonic_time(microsecond),
    {Code, Reply, Next, Outcome} = ?TRANSACT(Bytes, State),
    %% Report only after the driver returns. No key, id, fields or rejection text.
    request_trace(transaction, outcome, Outcome, Code, Start),
    {Code, Reply, Next}.

transact(Bytes, {postgres, Pool, Storage} = State) ->
    try
        case parse(Bytes) of
            {read, Key} ->
                read_reply(Key, pg_read(Pool, Storage, Key), State);
            Parsed ->
                %% Invalid requests retain the same availability and policy checks as writes.
                {ok, {Code, Reply, _, Outcome}} = pg_transaction(Pool, fun(Conn) ->
                    pg_authorize(Conn, Storage),
                    decide(Parsed, {postgres, Conn, Storage})
                end, [{timeout, 5000}]),
                {Code, Reply, State, Outcome}
        end
    catch _:_ -> {503, #{<<"error">> => <<"unavailable">>}, State, unavailable} end;
transact(Bytes, State) -> decide(parse(Bytes), State).

read_reply(Key, {V, Value}, State) ->
    {200, #{<<"key">> => Key, <<"version">> => V, <<"value">> => Value}, State, read}.

decide(Parsed, State) ->
    case Parsed of
        invalid -> {400, #{<<"error">> => <<"invalid">>}, State, invalid};
        {read, Key} -> read_reply(Key, row(Key, State), State);
        {write, Command} ->
            case check(Command, State) of
                replay -> {200, receipt(Command), State, replay};
                conflict -> {200, #{<<"error">> => <<"conflict">>}, State, conflict};
                stale -> {200, #{<<"error">> => <<"stale">>}, State, stale};
                {new, Previous} ->
                    case vote(Command, Previous) of
                        commit ->
                            {200, receipt(Command), persist(Command, State), commit};
                        {reject, Reason} -> {200, #{<<"reject">> => Reason}, State, reject};
                        failed -> {503, #{<<"error">> => <<"unavailable">>}, State, unavailable}
                    end
            end
    end.

%% Bad votes, excessive memory use and nontermination must not poison the
%% owner. Suppress application crash reports containing request data.
vote(Command, Previous) -> vote(Command, Previous, fun invoke/1).

vote(Command, Previous, Invoke) ->
    {Pid, Ref} = spawn_opt(fun() ->
        Result = try Invoke(#{<<"intent">> => Command, <<"state">> => Previous})
                 catch _:_ -> failed end,
        exit({vote, Result})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {vote, #{<<"commit">> := true}}} -> commit;
        {'DOWN', Ref, process, Pid, {vote, invalid_record}} -> invalid_record;
        {'DOWN', Ref, process, Pid, {vote, #{<<"reject">> := Reason}}}
                when is_binary(Reason), byte_size(Reason) =< ?MAX_FRAME -> {reject, Reason};
        {'DOWN', Ref, process, Pid, _} -> failed
    after 1000 ->
        exit(Pid, kill),
        receive {'DOWN', Ref, process, Pid, _} -> failed end
    end.

pipe(State) ->
    case file:read_line(standard_io) of
        eof -> ok;
        {ok, Bytes} ->
            {_, Reply, Next} = request(Bytes, State),
            ok = file:write(standard_io, [encode_reply(Reply), $\n]),
            pipe(Next)
    end.

dispatch(Owner, Bytes) when is_pid(Owner) ->
    Ref = make_ref(),
    Owner ! {post, self(), Ref, Bytes},
    receive {Ref, Code, Reply} -> {Code, Reply} end;
dispatch(Postgres, Bytes) ->
    {Code, Reply, _} = request(Bytes, Postgres),
    {Code, Reply}.

serve(State) ->
    receive
        {post, From, Ref, Bytes} ->
            {Code, Reply, Next} = request(Bytes, State),
            From ! {Ref, Code, Reply},
            serve(Next)
    end.

-ifndef(AIV_WEB).
http_request(Socket, Owner, _, {'POST', <<"/">>, Headers, Body}, _) ->
    {Code, Reply} = dispatch(Owner, ?HTTP_BODY(Headers, json_body(Headers, Body))),
    respond(Socket, Code, Reply).
-endif.

json_body(#{<<"content-type">> := Type}, Body) when Body =/= <<>> ->
    <<"application/json">> = string:lowercase(Type),
    Body.

-ifndef(AIV_WEB).
respond(Socket, Code, Reply) ->
    Status = case Code of
        200 -> <<"200 OK">>;
        400 -> <<"400 Bad Request">>;
        403 -> <<"403 Forbidden">>;
        414 -> <<"414 URI Too Long">>;
        431 -> <<"431 Request Header Fields Too Large">>;
        503 -> <<"503 Service Unavailable">>
    end,
    http_send(Socket, Status, [], encode_reply(Reply), false).
-endif.

http_send({Transport, Socket}, Status, Extra, Json, Head) ->
    Body = case Head of true -> <<>>; false -> Json end,
    Transport:send(Socket, [
        <<"HTTP/1.1 ">>, Status, <<"\r\nContent-Type: application/json\r\nContent-Length: ">>,
        integer_to_binary(iolist_size(Json)), <<"\r\nX-Content-Type-Options: nosniff\r\n"
        "Content-Security-Policy: default-src 'none'; frame-ancestors 'none'; base-uri 'none'\r\n"
        "Cross-Origin-Resource-Policy: same-origin\r\n">>, Extra, <<"Connection: close\r\n\r\n">>, Body
    ]).
