%% The addresses in JSON of a service whose kinds of record are rows of the database. Each kind
%% with a form in contracts/web/ has one. A request needs a token, except for what everybody may
%% read. That is the same as on the pages (packages/http/pages.hrl).
%%
%% GET  /orders?after=&limit=          the keys of what the person owns, or of what they have a role on
%% GET  /orders?within=main            the same of one record above
%% GET  /posts?within=main&public=true the keys of what everybody may see there
%% POST /orders                        create one, from a value or from what the operation takes
%% GET  /orders/KEY, PUT /orders/KEY   read one, replace one
%% POST /orders/KEY/send               an operation of the program
%% POST /orders/KEY/estimate           a question about it
%% GET, POST /orders/KEY/people        who has a role on it
web_start(_, _) -> ok.

web_owns(First) -> web_kind(First) =/= none.

web_kind(First) ->
    Base = <<"/", First/binary>>,
    case [Kind || Kind <- kinds(), maps:get(base, kind(Kind)) =:= Base] of [Kind] -> Kind; [] -> none end.

web_request(Socket, Owner, {Method, Path, Headers, Bytes}) ->
    Start = erlang:monotonic_time(microsecond),
    {Kind, Status, Reply} = try web_api(Owner, Method, Path, Headers, Bytes)
        catch _:_ -> {invalid, 400, #{<<"error">> => <<"invalid">>}}
    end,
    Code = case Status of {405, _} -> 405; _ -> Status end,
    request_trace(http, route, Kind, Code, Start),
    web_respond(Socket, Status, Reply, Method =:= 'HEAD').

web_api(Owner, Method, Path, Headers, Bytes) ->
    %% A link on another website never leads to the service.
    false = is_map_key(cross, Headers),
    [<<>>, First | Rest] = binary:split(Path, <<"/">>, [global]),
    [Word | Query] = binary:split(case Rest of [] -> First; _ -> lists:last(Rest) end, <<"?">>),
    Parts = case Rest of [] -> []; _ -> lists:droplast(Rest) ++ [Word] end,
    Kind = web_kind(case Rest of [] -> Word; _ -> First end),
    {Route, Allowed, Act} = web_route(Kind, Parts, Query),
    case lists:keyfind(Method, 1, Allowed) of
        _ when Route =:= missing -> {missing, 404, #{<<"error">> => <<"missing">>}};
        false ->
            Names = lists:join(<<", ">>, [atom_to_binary(Name) || {Name, _} <- Allowed]),
            {Route, {405, iolist_to_binary(Names)}, #{<<"error">> => <<"method">>}};
        {_, What} ->
            Body = case Method of
                'GET' -> <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>), none;
                _ -> [] = Query, decode(json_body(Headers, Bytes))
            end,
            Ask = fun(Intent) -> dispatch(Owner, ?HTTP_BODY(Headers, Intent)) end,
            {Status, Reply} = Act(What, Body, Ask),
            {Route, Status, Reply}
    end.

web_route(none, _, _) -> web_nowhere();
web_route(Kind, [], Query) ->
    #{list := List, within := Within, owned := Most} = K = kind(Kind),
    Allowed = [{'GET', list} || List] ++ [{'POST', create} || Within =/= none orelse Most > 0],
    {case Allowed of [] -> missing; _ -> collection end, Allowed, fun
        (list, _, Ask) -> Ask(web_listed(K, web_params(Query)));
        (create, #{<<"id">> := Id} = Body, Ask) ->
            match = identifier(Id),
            Given = case {maps:get(created, K), Body} of
                {false, #{<<"value">> := Value}} when map_size(Body) =:= 2, is_map(Value) -> {value, Value};
                {true, #{<<"input">> := Input}} when map_size(Body) =:= 2 -> {input, Input};
                {true, _} when map_size(Body) =:= 1 -> {input, none}
            end,
            Ask({create, Kind, Id, Given})
    end};
web_route(Kind, [Key | Rest], Query) ->
    try web_key(Key) of match -> web_one(kind(Kind), Key, Rest, Query)
    catch error:_ -> web_nowhere() end.

web_nowhere() -> {missing, [], none}.

web_one(#{name := Kind, base := Base, operated := Operated, within := Within, owned := Most}, Key, [], [])
        when Base =/= none ->
    %% The first value of a record that an operator has started has no other way in.
    Starts = Within =:= none andalso Most =:= 0,
    {record, [{'GET', read}] ++ [{'PUT', write} || not Operated orelse Starts], fun
        %% A record that is not there is refused as one that is not for this person.
        (read, _, Ask) -> Ask({read, Kind, Key});
        (write, #{<<"id">> := Id, <<"version">> := V, <<"value">> := Value} = Body, Ask) when is_map(Value) ->
            3 = map_size(Body),
            match = identifier(Id),
            Ask({write, Kind, Key, Id, web_version(V, 0), Value})
    end};
web_one(#{name := Kind}, Key, [<<"people">>], Query) ->
    {people, [{'GET', list}, {'POST', share}], fun
        (list, _, Ask) ->
            #{within := none} = Params = web_params(Query),
            Ask({people, Kind, Key, maps:get('after', Params), maps:get(limit, Params)});
        (share, #{<<"person">> := Person, <<"role">> := Role} = Body, Ask) ->
            2 = map_size(Body),
            match = identifier(Person),
            true = lists:member(Role, [<<"none">>, <<"member">>, <<"editor">>]),
            Ask({share, Kind, Key, Person, Role})
    end};
web_one(#{name := Kind}, Key, [Name], []) when Name =/= <<"create">> ->
    case {kind_ask(Kind, Name), kind_query(Kind, Name)} of
        {none, none} -> web_nowhere();
        {none, Fields} ->
            {query, [{'POST', ask}], fun(ask, Request, Ask) when is_map(Request) ->
                case Ask({held, Kind, Key}) of
                    {200, #{<<"version">> := V, <<"value">> := Value}} ->
                        Given = maps:with(Fields, Value),
                        web_evaluate(fun() -> kind_answer(Kind, Name, Given, Request) end, Key, V);
                    Other -> Other
                end
            end};
        _ ->
            {operation, [{'POST', act}], fun(act, #{<<"id">> := Id, <<"version">> := V} = Body, Ask) ->
                match = identifier(Id),
                Input = case Body of
                    #{<<"input">> := Sent} when map_size(Body) =:= 3 -> Sent;
                    _ when map_size(Body) =:= 2 -> none
                end,
                Ask({operation, Kind, Name, Key, Id, web_version(V, 1), Input})
            end}
    end;
web_one(_, _, _, _) -> web_nowhere().

%% A client must be able to return the exact number it read, also in JavaScript.
web_version(V, Least) when is_integer(V), V >= Least, V < (1 bsl 53) -> V.

%% Without a record above, a person gets what they own of a kind that lies in others.
web_listed(#{name := Kind, reads := Most}, #{public := true, within := Place, 'after' := After, limit := Limit}) ->
    public = Most,
    {keys, public, Kind, Place, After, Limit};
web_listed(#{name := Kind, within := Within, owned := Most}, #{within := Place, 'after' := After, limit := Limit}) ->
    What = case {Within, Place} of
        {none, none} -> list;
        {_, none} when Most > 0 -> mine;
        {_, {ok, _}} when Within =/= none -> list
    end,
    {keys, What, Kind, Place, After, Limit}.

%% Only literal keys and canonical positive decimal limits. Reject unknown or repeated
%% parameters instead of decoding aliases.
web_params(Query) ->
    Pairs = lists:append([binary:split(Text, <<"&">>, [global]) || Text <- Query]),
    Given = [list_to_tuple(binary:split(Pair, <<"=">>)) || Pair <- Pairs],
    true = length(lists:ukeysort(1, Given)) =:= length(Given),
    lists:foldl(fun
        ({<<"after">>, Place}, Params) -> match = web_key(Place), Params#{'after' := Place};
        ({<<"within">>, Key}, Params) -> match = web_key(Key), Params#{within := {ok, Key}};
        ({<<"public">>, <<"true">>}, Params) -> Params#{public := true};
        ({<<"limit">>, Raw}, Params) ->
            true = byte_size(Raw) =< 3,
            Limit = binary_to_integer(Raw),
            Raw = integer_to_binary(Limit),
            true = Limit >= 1 andalso Limit =< web_collection_max(),
            Params#{limit := Limit}
    end, #{'after' => <<>>, within => none, public => false, limit => web_collection_default()}, Given).
