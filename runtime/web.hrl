%% Only the authenticated PostgreSQL host can expose these routes. The key
%% comes from the exact request path. No client chooses a module or function.
-ifdef(AIV_WEB).
-ifndef(AIV_GATED).
-error("Web routes require guarded access").
-endif.

http_request(Socket, Owner, Host, Deadline) ->
    Start = erlang:monotonic_time(microsecond),
    {Kind, Status, Reply, Head} = try web_dispatch(Socket, Owner, Host, Deadline)
        catch _:_ -> {invalid, 400, #{<<"error">> => <<"invalid">>}, false}
    end,
    %% An authorized read may still lead to a missing record, a malformed
    %% query or a failed worker. Only record the final HTTP status here.
    Code = case Status of {405, _} -> 405; _ -> Status end,
    request_trace(http, route, Kind, Code, Start),
    web_respond(Socket, Status, Reply, Head).

web_dispatch(Socket, Owner, Host, Deadline) ->
    {http_request, Method, {abs_path, Path}, {1,1}} = recv(Socket, 0, Deadline),
    Headers = http_headers(Socket, Host, Deadline),
    Body = fun() -> decode(json_body(Socket, Deadline, Headers)) end,
    Call = fun(Command) ->
        Bytes = iolist_to_binary(json:encode(Command)),
        true = byte_size(Bytes) =< ?MAX_FRAME,
        dispatch(Owner, ?HTTP_BODY(Headers, Bytes))
    end,
    Route = web_route(Path),
    {Status, Reply} = web_handle(Route, Method, Headers, Body, Call),
    Kind = case Route of missing -> missing; _ -> element(1, Route) end,
    {Kind, Status, Reply, Method =:= 'HEAD'}.

web_route(Path) ->
    Base = web_base(),
    N = byte_size(Base),
    case Path of
        <<Base:N/binary, "/", Tail/binary>> ->
            [Key|Rest] = binary:split(Tail, <<"/">>, [global]),
            case Key of
                <<".">> -> missing;
                <<"..">> -> missing;
                _ ->
                    try identifier(Key) of
                        match -> web_resource(Key, Rest)
                    catch error:_ -> missing end
            end;
        _ -> missing
    end.

web_resource(Key, []) -> {record, Key};
web_resource(Key, [<<"publish">>]) ->
    case gate_policy() of
        {_, <<>>, _, _} -> missing;
        _ -> {publish, Key}
    end;
web_resource(Key, [Name]) ->
    case web_query_name(Name) of
        true -> {query, Key, Name};
        false -> missing
    end;
web_resource(_, _) -> missing.

web_handle(missing, _, _, _, _) -> web_missing();
web_handle({record, Key}, 'GET', Headers, _, Call) ->
    <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
    web_read(Key, Call);
web_handle({record, Key}, 'PUT', _, Body, Call) ->
    #{<<"id">> := _, <<"version">> := _, <<"value">> := _} = Input = Body(),
    3 = map_size(Input),
    Call(Input#{<<"key">> => Key});
web_handle({publish, Key}, 'POST', _, Body, Call) ->
    #{<<"id">> := _, <<"version">> := _} = Input = Body(),
    2 = map_size(Input),
    Call(Input#{<<"key">> => Key, <<"publish">> => true});
web_handle({query, Key, Name}, 'POST', _, Body, Call) ->
    Request = Body(),
    true = is_map(Request),
    case web_read(Key, Call) of
        {200, #{<<"version">> := V, <<"value">> := Value}} ->
            %% Reduce the caller's read to the query's fields before spawn.
            web_evaluate(Name, Key, V, maps:with(web_query_fields(Name), Value), Request);
        Other -> Other
    end;
web_handle({record, _}, _, _, _, _) ->
    {{405, <<"GET, PUT">>}, #{<<"error">> => <<"method">>}};
web_handle(_, _, _, _, _) ->
    {{405, <<"POST">>}, #{<<"error">> => <<"method">>}}.

web_missing() -> {404, #{<<"error">> => <<"missing">>}}.

%% Never distinguish a missing record from a denied read until authorization
%% succeeds. The existing transaction applies gate_read and rechecks access.
web_read(Key, Call) ->
    case Call(#{<<"key">> => Key}) of
        {200, #{<<"version">> := 0}} -> web_missing();
        Other -> Other
    end.

%% Hold no database locks while running the pure query. Give the worker
%% only the filtered snapshot and ordinary input. Encode and bound the whole
%% reply before passing it back to the acceptor.
web_evaluate(Name, Key, V, Value, Request) ->
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        Result = try
            {Code, Field, Answer} = case web_query(Name, Value, Request) of
                {rejected, Error} when is_map(Error) -> {422, <<"error">>, Error};
                Success when is_map(Success) -> {200, <<"value">>, Success}
            end,
            Json = encode_reply(#{<<"key">> => Key, <<"version">> => V, Field => Answer}),
            true = iolist_size(Json) =< ?MAX_FRAME,
            {Code, iolist_to_binary(Json)}
        catch
            throw:bad_record -> invalid;
            _:_ -> failed
        end,
        exit({web, Result})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    Failure = {503, #{<<"error">> => <<"unavailable">>}},
    receive
        {'DOWN', Ref, process, Pid, {web, {Status, Bytes}}} -> {Status, Bytes};
        {'DOWN', Ref, process, Pid, {web, invalid}} -> {400, #{<<"error">> => <<"invalid">>}};
        {'DOWN', Ref, process, Pid, _} -> Failure
    after 1000 ->
        exit(Pid, kill),
        demonitor(Ref, [flush]),
        Failure
    end.

respond(Socket, Code, Reply) -> web_respond(Socket, Code, Reply, false).

web_respond(Socket, Code, Reply, Head) ->
    {Status, Extra} = case Code of
        200 -> {<<"200 OK">>, []};
        400 -> {<<"400 Bad Request">>, []};
        403 -> {<<"403 Forbidden">>, []};
        404 -> {<<"404 Not Found">>, []};
        {405, Allow} -> {<<"405 Method Not Allowed">>, [<<"Allow: ">>, Allow, <<"\r\n">>]};
        422 -> {<<"422 Unprocessable Content">>, []};
        503 -> {<<"503 Service Unavailable">>, []}
    end,
    Json = case is_binary(Reply) of true -> Reply; false -> encode_reply(Reply) end,
    http_send(Socket, Status, [<<"Cache-Control: no-store\r\n">>, Extra], Json, Head).
-endif.
