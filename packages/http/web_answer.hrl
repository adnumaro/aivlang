%% What every service with addresses in JSON has, whatever its layout.
-ifdef(AIV_WEB).
-ifdef(AIV_PAGES).
%% The first word of an address says whether the service or a page answers. No page has the
%% word of the service.
http_request(Socket, Owner, Host, {_, Path, _, _} = Request, Keep) ->
    Own = case binary:split(Path, [<<"/">>, <<"?">>], [global]) of
        [<<>>, First | _] -> web_owns(First);
        _ -> false
    end,
    case Own of
        true -> web_request(Socket, Owner, Request);
        false -> page_request(Socket, Owner, Host, Request, Keep)
    end;
http_request(Socket, Owner, _, Request, _) -> web_request(Socket, Owner, Request).
-else.
http_request(Socket, Owner, _, Request, _) -> web_request(Socket, Owner, Request).
-endif.

web_key(Key) when Key =/= <<".">>, Key =/= <<"..">> -> identifier(Key).

web_missing() -> {404, #{<<"error">> => <<"missing">>}}.

%% Hold no database locks while running the pure query. Give the worker
%% only the filtered snapshot and ordinary input. Encode and bound the whole
%% reply before passing it back to the reader.
web_evaluate(Ask, Key, V) ->
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        Result = try
            {Code, Field, Answer} = case Ask() of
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
        409 -> {<<"409 Conflict">>, []};
        414 -> {<<"414 URI Too Long">>, []};
        431 -> {<<"431 Request Header Fields Too Large">>, []};
        422 -> {<<"422 Unprocessable Content">>, []};
        503 -> {<<"503 Service Unavailable">>, []}
    end,
    Json = case is_binary(Reply) of true -> Reply; false -> encode_reply(Reply) end,
    http_send(Socket, Status, [<<"Cache-Control: no-store\r\n">>, Extra], Json, Head).
-endif.
