%% Only the authenticated PostgreSQL host can expose these routes. Keys
%% come from exact paths or the host's private collection allocator.
-ifdef(AIV_WEB).
-ifndef(AIV_GATED).
-error("Web routes require guarded access").
-endif.

-ifdef(AIV_PAGES).
%% The first word of an address says whether the service or a page answers. No page has the
%% word of the service.
http_request(Socket, Owner, Host, {_, Path, _, _} = Request, Keep) ->
    Base = web_base(),
    N = byte_size(Base),
    Own = case Path of
        <<Base:N/binary>> -> true;
        <<Base:N/binary, Next, _/binary>> -> Next =:= $/ orelse Next =:= $?;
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

web_request(Socket, Owner, Request) ->
    Start = erlang:monotonic_time(microsecond),
    {Kind, Status, Reply, Head} = try web_api(Owner, Request)
        catch _:_ -> {invalid, 400, #{<<"error">> => <<"invalid">>}, false}
    end,
    %% An authorized read may still lead to a missing record, a malformed
    %% query or a failed worker. Only record the final HTTP status here.
    case Reply of
        {stream, _, _, _, _} ->
            web_admission(live_handoff(Socket, Reply), Kind, Start);
        _ ->
            Code = case Status of {405, _} -> 405; _ -> Status end,
            request_trace(http, route, Kind, Code, Start),
            web_respond(Socket, Status, Reply, Head)
    end.

web_admission(Result, Kind, Start) ->
    Admission = case Result of handed_off -> 200; _ -> 503 end,
    request_trace(http, route, Kind, Admission, Start),
    Result.

-ifdef(AIV_RECORDS).
-define(RESOURCE(Key,Rest), rec_route(Key,Rest)).
-define(RECORD_CALL(Action,Headers,Body,Call), rec_http(Action,Headers,Body,Call)).
-else.
-define(RESOURCE(Key,Rest), web_resource(Key,Rest)).
-define(RECORD_CALL(Action,Headers,Body,Call), web_missing()).
-endif.

web_api(Owner, {Method, Path, Headers, Bytes}) ->
    %% A link on another website never leads to the service.
    false = is_map_key(cross, Headers),
    Body = fun() -> decode(json_body(Headers, Bytes)) end,
    Call = fun
        ({record_op,_,_} = Action) -> dispatch(Owner, ?HTTP_BODY(Headers, Action));
        ({collection,_,_} = Page) -> dispatch(Owner, ?HTTP_BODY(Headers, Page));
        ({create,_,_} = Create) -> dispatch(Owner, ?HTTP_BODY(Headers, Create));
        ({people,_,_,_} = People) -> dispatch(Owner, ?HTTP_BODY(Headers, People));
        ({share,_,_,_} = Share) -> dispatch(Owner, ?HTTP_BODY(Headers, Share));
        ({changes,_,_,_,_} = Changes) -> dispatch(Owner, ?HTTP_BODY(Headers, Changes));
        ({document,_,_,_} = Operation) -> dispatch(Owner, ?HTTP_BODY(Headers, Operation));
        ({presence,_,_,_,_} = Presence) -> dispatch(Owner, ?HTTP_BODY(Headers, Presence));
        (Command) ->
            Json = iolist_to_binary(json:encode(Command)),
            true = byte_size(Json) =< ?MAX_FRAME,
            dispatch(Owner, ?HTTP_BODY(Headers, Json))
    end,
    Route = web_shared(web_route(Path), Owner),
    {Status, Result} = web_handle(Route, Method, Headers, Body, Call),
    Reply = case Result of
        {stream, Root, Room, Snapshot} ->
            {stream, Root, Room, Snapshot, live_reader(Owner, Headers, Route)};
        _ -> Result
    end,
    Kind = case Route of missing -> missing; _ -> element(1, Route) end,
    {Kind, Status, Reply, Method =:= 'HEAD'}.

web_route(Path) ->
    Base = web_base(),
    N = byte_size(Base),
    case Path of
        Base -> web_collection_route([]);
        <<Base:N/binary, "?", Query/binary>> ->
            web_collection_route(binary:split(Query, <<"&">>, [global]));
        <<Base:N/binary, "/", Tail/binary>> ->
            [Key|Rest] = binary:split(Tail, <<"/">>, [global]),
            try web_key(Key) of
                match ->
                    case Rest =:= [] orelse map_size(web_documents()) =:= 0 of
                        true -> ?RESOURCE(Key, Rest);
                        false -> doc_route(Key, Rest)
                    end
            catch error:_ -> missing end;
        _ -> missing
    end.

web_key(Key) when Key =/= <<".">>, Key =/= <<"..">> -> identifier(Key).

web_collection_route(Params) ->
    case web_collection() of
        true -> {collection, Params};
        false -> missing
    end.

%% Only literal web keys and canonical positive decimal limits. Reject
%% unknown or repeated parameters instead of decoding aliases.
web_param(<<"after=", Key/binary>>, Params) when not is_map_key('after', Params) ->
    match = web_key(Key),
    Params#{'after' => Key};
web_param(<<"limit=", Raw/binary>>, Params) when not is_map_key(limit, Params) ->
    Max = web_collection_max(),
    true = byte_size(Raw) =< byte_size(integer_to_binary(Max)),
    Limit = binary_to_integer(Raw),
    Raw = integer_to_binary(Limit),
    true = Limit >= 1 andalso Limit =< Max,
    Params#{limit => Limit}.

web_resource(Key, []) -> {record, Key};
web_resource(Key, [<<"publish">>]) ->
    case gate_policy() of
        {_, <<>>, _, _} -> missing;
        _ -> {publish, Key}
    end;
web_resource(Key, [<<"people">>]) -> web_people(Key, []);
web_resource(Key, [<<"people?", Query/binary>>]) ->
    web_people(Key, binary:split(Query, <<"&">>, [global]));
web_resource(Key, [Name]) ->
    case web_query_name(Name) of
        true -> {query, Key, Name};
        false -> related_route(Key, Name)
    end;
web_resource(Key, [Name, Id | Tail]) ->
    case is_map_key(Name, web_collections()) of
        true ->
            try web_key(Id) of
                match -> related_item(Key, Name, Id, Tail)
            catch error:_ -> missing end;
        false -> missing
    end;
web_resource(_, _) -> missing.

web_people(Key, Params) -> {people, Key, Params}.

%% The form says who may share. With the people in the database somebody can also
%% leave a record that an earlier form let others share.
web_shared({people, _, _} = Route, Owner) ->
    case web_share() =/= none orelse element(1, Owner) =:= people of
        true -> Route;
        false -> missing
    end;
web_shared(Route, _) -> Route.


web_handle(missing, _, _, _, _) -> web_missing();
web_handle({record_op, _Key, _Route}, _Method, _Headers, _Body, _Call) ->
    ?RECORD_CALL({_Key,_Route,_Method},_Headers,_Body,_Call);
web_handle({document, Key, Root, Op}, Method, Headers, Body, Call) ->
    doc_handle(Op, Method, Headers, Body, fun(Action) ->
        Call({document, Key, Root, Action})
    end);
web_handle({Kind, Key, Name, Id}, Method, Headers, Body, Call)
        when Kind =:= presence; Kind =:= events ->
    live_handle(Kind, Method, Headers, Body, fun(Action) ->
        Call({presence, Key, Name, Id, Action})
    end);
web_handle({changes, Key}, 'POST', _, Body, Call) ->
    #{<<"id">> := Id, <<"version">> := V, <<"changes">> := Changes} = Input = Body(),
    3 = map_size(Input),
    match = identifier(Id),
    true = is_integer(V) andalso V > 0 andalso V < 9223372036854775807,
    true = is_list(Changes) andalso Changes =/= [] andalso length(Changes) =< 64,
    Call({changes, Key, Id, V, Changes});
web_handle({Kind, Key, Name, Arg}, Method, Headers, _, Call)
        when Kind =:= item; Kind =:= items; Kind =:= references ->
    case Method of
        'GET' ->
            <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
            related_read(Key, Name, Kind, Arg, Call);
        _ -> {{405, <<"GET">>}, #{<<"error">> => <<"method">>}}
    end;
web_handle({people, Key, Args}, 'GET', Headers, _, Call) ->
    <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
    Params = lists:foldl(fun web_param/2, #{}, Args),
    Call({people, Key, maps:get('after', Params, <<>>),
          maps:get(limit, Params, web_collection_default())});
web_handle({people, Key, []}, 'POST', _, Body, Call) ->
    #{<<"person">> := Person, <<"role">> := Role} = Input = Body(),
    2 = map_size(Input),
    match = identifier(Person),
    true = lists:member(Role, [<<"none">>, <<"member">>, <<"editor">>]),
    Call({share, Key, Person, Role});
web_handle({people, _, _}, _, _, _, _) ->
    {{405, <<"GET, POST">>}, #{<<"error">> => <<"method">>}};
web_handle({collection, Args}, 'GET', Headers, _, Call) ->
    <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
    Params = lists:foldl(fun web_param/2, #{}, Args),
    Call({collection, maps:get('after', Params, <<>>),
          maps:get(limit, Params, web_collection_default())});
web_handle({collection, Args}, Method, _, Body, Call) ->
    case {web_owned(),Method} of
        {0,_} -> {{405, <<"GET">>}, #{<<"error">> => <<"method">>}};
        {_, 'POST'} ->
            [] = Args,
            #{<<"id">> := Id, <<"value">> := Value} = Input = Body(),
            2 = map_size(Input),
            match = identifier(Id),
            true = is_map(Value),
            Call({create, Id, Value});
        _ -> {{405, <<"GET, POST">>}, #{<<"error">> => <<"method">>}}
    end;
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

%% Resolve the bearer even for an empty page. The directory is bounded
%% by snapshot/1. Apply the same role check as a record read before SQL.
web_page({_,Tokens,Records}, Digest, After, Limit, Live) ->
    Actor = gate_lookup(Digest, Tokens),
    Keys = lists:sort([Key || Key := Grant <- Records, Key > After,
                      Key =/= <<".">>, Key =/= <<"..">>, gate_role(Actor,Grant) =/= denied]),
    web_page_keys(Keys, Limit, Live).

%% The same page with the value of each record, as far as this person may read it.
web_shown({_,Tokens,Records}, Digest, After, Limit, Live) ->
    Actor = gate_lookup(Digest, Tokens),
    Roles = #{Key => Role || Key := Grant <- Records, Key > After, Key =/= <<".">>, Key =/= <<"..">>,
                             Role <- [gate_role(Actor, Grant)], Role =/= denied},
    {#{<<"items">> := Items} = Page, read} =
        web_page_keys(lists:sort(maps:keys(Roles)), Limit, fun doc_project_key/1, Live, values),
    {Page#{<<"items">> := [Item#{<<"value">> := gate_read(maps:get(Key, Roles), Value)}
                           || #{<<"key">> := Key, <<"value">> := Value} = Item <- Items]}, read}.

web_page_keys(Keys, Limit, Live) ->
    web_page_keys(Keys, Limit, fun doc_project_key/1, Live).

-ifdef(AIV_DOCUMENTS).
%% Only the document profile can omit the body. Projected services still
%% compare every visible column with its authenticated source. Old document
%% rows travel in full and must pass the original frame and identity checks.
web_page_columns() ->
    <<"l.request_id, l.entity_key, l.revision, pg_catalog.octet_length(l.frame), "
      "CASE WHEN pg_catalog.substr(l.frame,1,8)='AIVDOC01'::bytea "
      "THEN pg_catalog.substr(l.frame,1,68) ELSE l.frame END">>.

web_page_revision({postgres, Conn, {Schema, Seal}}, Physical,
                  [Request, Entity, Revision, Size, <<"AIVDOC01", _/binary>> = Header]) ->
    68 = byte_size(Header),
    Entity = seal_index(Seal, <<"entity">>, Physical),
    AAD = seal_aad(Seal, 0, Request, Entity, Revision),
    case seal_header(Seal, AAD, Size, Header) of
        {indexed, _} -> Revision;
        unverified ->
            %% A legacy nonce may share the marker. Retrieve precisely
            %% the cursor's immutable request, never a newer revision.
            #{rows := [[Frame]]} = pg_cached(Conn, <<"aiv_legacy_header">>, <<
                "SELECT frame FROM ", Schema/binary,
                ".ledger WHERE request_id=$1 AND entity_key=$2 AND revision=$3"
            >>, [Request, Entity, Revision]),
            Size = byte_size(Frame),
            Header = binary:part(Frame, 0, 68),
            web_full_revision(Seal, Physical, [Request, Entity, Revision, Frame])
    end;
web_page_revision({postgres, _, {_, Seal}}, Physical, [Request, Entity, Revision, Size, Frame]) ->
    Size = byte_size(Frame),
    web_full_revision(Seal, Physical, [Request, Entity, Revision, Frame]).
-else.
web_page_columns() -> <<"l.*">>.
web_page_revision({postgres, _, {_, Seal}}, Physical, Frame) ->
    web_full_revision(Seal, Physical, Frame).
-endif.

web_full_revision(Seal, Physical, Frame) ->
    {Command, _} = pg_auth_frame(Seal, Frame),
    {Version, _} = pg_value(Physical, Command),
    Version.

web_page_keys(Keys, Limit, StorageKey, Live) -> web_page_keys(Keys, Limit, StorageKey, Live, keys).

web_page_keys(Keys, Limit, StorageKey, {postgres,Conn,{Schema,Seal}} = Live, What) ->
    {Name, Columns} = case What of
        keys -> {<<"aiv_page">>, web_page_columns()};
        values -> {<<"aiv_page_values">>, <<"l.*">>}
    end,
    Pairs = [{Key, StorageKey(Key)} || Key <- Keys],
    Indexes = [seal_index(Seal, <<"entity">>, Physical) || {_, Physical} <- Pairs],
    %% Send only keyed indexes in byte-sorted key order. Select the latest
    %% request per existing key in one snapshot, then load at most Limit+1
    %% frames. The catalog check binds ledger column order including visible.
    pg_cached(Conn, Name, <<
        "DECLARE aiv_web_page NO SCROLL CURSOR FOR "
        "WITH page AS MATERIALIZED ("
        "SELECT g.ord, latest.request_id FROM pg_catalog.unnest($1::bytea[]) "
        "WITH ORDINALITY AS g(entity,ord) CROSS JOIN LATERAL ("
        "SELECT request_id FROM ", Schema/binary, ".ledger "
        "WHERE entity_key=g.entity ORDER BY revision DESC LIMIT 1) AS latest "
        "ORDER BY g.ord LIMIT $2) "
        "SELECT page.ord, ", Columns/binary, " FROM page JOIN ", Schema/binary,
        ".ledger AS l USING (request_id) ORDER BY page.ord"
    >>, [Indexes, Limit + 1]),
    Rows = web_fetch(Live, list_to_tuple(Pairs), [], What),
    pg_cached(Conn, <<"aiv_page_close">>, <<"CLOSE aiv_web_page">>, []),
    {Items, Next} = case length(Rows) of
        Count when Count > Limit ->
            {Page, [_]} = lists:split(Limit, Rows),
            {Page, maps:get(<<"key">>, lists:last(Page))};
        _ -> {Rows, null}
    end,
    {#{<<"items">> => Items, <<"next">> => Next}, read}.

%% Keep a small batch of ciphertexts in memory. Authenticate the lookahead
%% too, since its existence determines whether we disclose a cursor.
web_fetch({postgres, Conn, {_, Seal}} = Live, Keys, Acc, What) ->
    case pg_cached(Conn, <<"aiv_page_rows">>, <<"FETCH FORWARD 8 FROM aiv_web_page">>, []) of
        #{rows := []} -> lists:reverse(Acc);
        #{rows := Rows} ->
            Next = lists:foldl(fun([Pos|Frame], Items) ->
                {Key, Physical} = element(Pos, Keys),
                Item = case What of
                    keys -> #{<<"version">> => web_page_revision(Live, Physical, Frame)};
                    values ->
                        {Command, _} = pg_auth_frame(Seal, Frame),
                        {Version, Value} = pg_value(Physical, Command),
                        #{<<"version">> => Version, <<"value">> => Value}
                end,
                [Item#{<<"key">> => Key}|Items]
            end, Acc, Rows),
            web_fetch(Live, Keys, Next, What)
    end.

%% Hold no database locks while running the pure query. Give the worker
%% only the filtered snapshot and ordinary input. Encode and bound the whole
%% reply before passing it back to the reader.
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
        409 -> {<<"409 Conflict">>, []};
        414 -> {<<"414 URI Too Long">>, []};
        431 -> {<<"431 Request Header Fields Too Large">>, []};
        422 -> {<<"422 Unprocessable Content">>, []};
        503 -> {<<"503 Service Unavailable">>, []}
    end,
    Json = case is_binary(Reply) of true -> Reply; false -> encode_reply(Reply) end,
    http_send(Socket, Status, [<<"Cache-Control: no-store\r\n">>, Extra], Json, Head).
-endif.
