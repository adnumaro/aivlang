%% The host of the pages and files of a program. No author writes what is here: whether a page
%% may be kept follows from the effects of its view, and the headers follow from what a page
%% can hold. The Kit generates the functions that start with `own_` from the checked program.
%%
%% own_view(Page) is {ok, Html} or {error, nil}. own_page(Tag) is {Name, Kind, Personal, Acts}:
%% the name in the source, what holds for somebody who has not signed in (closed, kept or
%% asked), whether the page can differ for a person, and whether the script has something to do.
%% own_missing(), own_failed() and own_sign_in() are {ok, Html} or none. own_files() is a list
%% of {Path, Entry, Type}: the path as bytes, the name in the archive and the media type.
%% A service with pages defines AIV_WEB and AIV_PAGES. own_shown() has each field of its
%% record that a view gets, with whether everybody has it who reads the record.

%% The milliseconds and the words of memory that a view has, as a query of a service.
-define(VIEW_TIME, 1000).
-define(VIEW_HEAP, 4000000).
%% The questions that one page may ask the service. Each one is a transaction of its own.
-define(VIEW_ASKS, 32).
%% What a page can depend on besides its address, if it differs for a person.
-define(PERSONS, <<"Accept-Encoding, Authorization, Cookie">>).
%% Below this a compressed answer fills as many packets as a plain one.
-define(SMALL, 1400).

-ifndef(AIV_WEB).
%% A program with pages and without a service. It has no database and no secret but the key
%% of its certificate.
site(["--port", Number]) -> site(Number, fun http_listener/3);
site(["--port", Number, "--https", File]) -> site(Number, https_listener(File));
site(_) -> halt(64).

site(Number, Open) ->
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    Port = try list_to_integer(Number) catch error:badarg -> halt(64) end,
    Port >= 0 andalso Port =< 65535 orelse halt(64),
    ok = pages_ready(),
    %% The listener for HTTPS says itself what it misses.
    try ok = listen(Port, Open, site, site)
    catch _:_ -> pages_stop("The port is taken, or this user may not open it.")
    end,
    receive after infinity -> ok end.

-endif.

pages_ready() ->
    try pages_start()
    catch _:_ -> pages_stop("The page that contracts/pages/ names in failed cannot be built, or this file is damaged.")
    end.

pages_stop(Why) ->
    io:format(standard_error, "The pages cannot start. ~s~n", [Why]),
    halt(74).

%% Everything that does not change while the program runs. A persistent term is read without
%% a copy, and no module of the program can reach one (runtime/beam/apply.erl).
pages_start() ->
    Script = escript:script_name(),
    {ok, Bytes} = file:read_file(Script),
    {ok, Sections} = escript:extract(Script, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Entries} = zip:unzip(Archive, [memory]),
    Contents = maps:from_list(Entries),
    Files = #{Path => page_entry(Type, maps:get(Entry, Contents)) || {Path, Entry, Type} <- own_files()},
    #{<<"/aiv/page.mjs">> := {_, Digest, _, _}} = Files,
    Terms = #{
        files => Files,
        %% The archive holds the program, the files and this host. A text without effects
        %% depends on nothing else but its address and the origin.
        program => crypto:hash(sha256, Bytes),
        script => <<"<script type=\"module\" src=\"/aiv/page.mjs?v=", Digest/binary, "\"></script>">>
    },
    ok = persistent_term:put(aiv_pages, Terms#{failed => none}),
    %% When a view fails is no time to find out that this page fails too.
    case own_failed() of
        none -> ok;
        {ok, Html} -> persistent_term:put(aiv_pages, Terms#{failed => 'aiv@html':render(Html)})
    end.

page_entry(Type, Bytes) ->
    Digest = binary:encode_hex(binary:part(crypto:hash(sha256, Bytes), 0, 6), lowercase),
    Zipped = case page_text(Type) andalso zlib:gzip(Bytes) of
        Small when is_binary(Small), byte_size(Small) < byte_size(Bytes) -> Small;
        _ -> none
    end,
    {Type, Digest, Bytes, Zipped}.

%% An image or a font is compressed already.
page_text(<<"text/", _/binary>>) -> true;
page_text(<<"image/svg+xml">>) -> true;
page_text(<<"application/", Rest/binary>>) -> lists:member(Rest, [<<"json">>, <<"xml">>, <<"manifest+json">>]);
page_text(_) -> false.

%% The answer to a request that has its turn. `kept` says that the connection stays open.
page_request(Socket, _, _, invalid, _) -> respond(Socket, 400, none);
page_request(Socket, Owner, Host, {Method, Target, Headers, _}, Keep) ->
    Start = erlang:monotonic_time(microsecond),
    Origin = case Socket of {ssl, _} -> <<"https://", Host/binary>>; _ -> <<>> end,
    {Kind, Status, Fields, Body} = case Method of
        _ when Method =:= 'GET'; Method =:= 'HEAD' -> page_answer(Target, Headers, Origin, Owner);
        _ -> {page, 405, [{<<"Allow">>, <<"GET, HEAD">>} | page_plain()], page_phrase(405)}
    end,
    request_trace(http, route, Kind, Status, Start),
    page_send(Socket, Status, Fields, Body, Method =:= 'HEAD', Keep).

page_answer(Target, Headers, Origin, Owner) ->
    [Path | Query] = binary:split(Target, <<"?">>),
    #{files := Files} = persistent_term:get(aiv_pages),
    case Files of
        #{Path := File} -> page_file(File, Query, Headers);
        _ ->
            %% A stylesheet writes the name of a file in its own way.
            case uri_string:percent_decode(Path) of
                Name when is_map_key(Name, Files) -> page_file(maps:get(Name, Files), Query, Headers);
                _ -> page_found('aiv@pages':read(Target), Path, Headers, Origin, Owner)
            end
    end.

%% The address of a file holds its digest. Only with the digest of the file that is here may a
%% browser keep it for ever: while a new version starts, the old host can get the new address.
page_file({Type, Digest, Bytes, Zipped}, Query, Headers) ->
    Cache = case Query of
        [<<"v=", Digest/binary>>] -> <<"public, max-age=31536000, immutable">>;
        _ -> <<"no-cache">>
    end,
    Tag = <<"W/\"", Digest/binary, "\"">>,
    Fields = [{<<"Cache-Control">>, Cache}, {<<"ETag">>, Tag}
              | [{<<"Vary">>, <<"Accept-Encoding">>} || Zipped =/= none]],
    case page_same(Tag, Headers) of
        true -> {file, 304, Fields, none};
        false ->
            More = [{<<"Content-Type">>, Type} | page_drawing(Type)] ++ Fields,
            case Zipped =/= none andalso page_unzips(Headers) of
                true -> {file, 200, [{<<"Content-Encoding">>, <<"gzip">>} | More], Zipped};
                false -> {file, 200, More, Bytes}
            end
    end.

%% These can hold a script, and somebody can open one by itself.
page_drawing(Type) when Type =:= <<"image/svg+xml">>; Type =:= <<"application/xml">>; Type =:= <<"text/html; charset=utf-8">> ->
    [{<<"Content-Security-Policy">>, <<"default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:; sandbox">>}];
page_drawing(_) -> [].

page_found({error, nil}, _, Headers, Origin, Owner) -> page_lost(Headers, Origin, Owner);
page_found({ok, Page}, Path, Headers, Origin, Owner) ->
    {url, Address} = 'aiv@pages':address(Page),
    case binary:split(Address, <<"?">>) of
        [Path | _] -> page_shown(Page, Address, Headers, Origin, Owner);
        %% A browser keeps a 308 for as long as it likes, unless it has to ask.
        _ -> {page, 308, [{<<"Location">>, Address}, {<<"Cache-Control">>, <<"no-cache">>}], <<>>}
    end.

%% A person gets a page of their own, which nobody else keeps. Whoever has not signed in, or
%% not any more, gets the same page as everybody, until the view reads what is for somebody.
page_shown(Page, Address, Headers, Origin, Owner) ->
    {Name, Kind, Personal, Acts} = own_page(case Page of _ when is_atom(Page) -> Page; _ -> element(1, Page) end),
    Give = fun(Own, Runs, Reader) ->
        page_given(Page, Address, Headers, Origin, {Name, Own, Runs}, Reader)
    end,
    put(page_asked, false),
    Mine = case Personal andalso page_person(Headers) of
        false -> Give(Kind, Acts, none);
        nobody -> nobody;
        %% The script asks again when a browser takes this page out of its memory.
        Person -> Give(private, true, page_reader(Person, Owner))
    end,
    Open = case get(page_asked) of
        _ when Mine =:= nobody, Kind =/= closed -> Give({visitor, Kind}, Acts, page_visitor(Owner));
        %% The view asked the service nothing, which then never saw this token.
        false when Kind =:= closed, Mine =/= nobody -> page_knows(page_person(Headers), Owner, Mine, nobody);
        _ -> Mine
    end,
    case Open of
        nobody -> page_closed(Headers, Origin, Owner);
        lost -> page_lost(Headers, Origin, Owner);
        {failed, Why, Place} -> page_failed(Name, Why, Place, Headers, Origin);
        _ -> Open
    end.

page_given(Page, Address, Headers, Origin, {Name, Kind, Acts}, Reader) ->
    #{program := Program, script := Script} = persistent_term:get(aiv_pages),
    %% The text of a view without effects follows from what is in this digest. So the answer
    %% that nothing has changed needs no view.
    Kept = Kind =:= kept orelse Kind =:= {visitor, kept},
    Known = case Kept of true -> page_tag([Program, 0, Origin, 0, Address]); false -> none end,
    case page_same(Known, Headers) of
        true -> {page, 304, page_cache(Kind, Known), none};
        false ->
            Own = case Acts of true -> Script; false -> <<>> end,
            Ran = page_run(fun() ->
                case own_view(Page) of
                    {ok, Html} -> {ok, 'aiv@pages':document(Page, Html, Origin, Own)};
                    {error, _} -> lost
                end
            end, Reader),
            case Ran of
                {ok, Text} ->
                    Tag = case Kept of true -> Known; false -> page_tag(Text) end,
                    case not Kept andalso page_same(Tag, Headers) of
                        true -> {page, 304, page_cache(Kind, Tag), none};
                        false -> page_whole(200, page_cache(Kind, Tag), Text, Acts, Headers, Origin)
                    end;
                Other -> Other
            end
    end.

%% The page that asks somebody to sign in, at the address that they asked for. It is the same
%% whether or not the record exists. A client that is no browser learns what to send.
page_closed(Headers, Origin, Owner) ->
    Fields = [{<<"WWW-Authenticate">>, <<"Bearer">>} | page_alone(nobody)],
    Ran = page_run(fun() -> {ok, Html} = own_sign_in(), {ok, 'aiv@html':render(Html)} end, page_visitor(Owner)),
    case Ran of
        {ok, Text} -> page_whole(401, Fields, Text, false, Headers, Origin);
        {failed, Why, Place} -> page_failed(<<"sign_in">>, Why, Place, Headers, Origin)
    end.

%% A shared cache answers for a minute without asking. A browser always asks, so whoever
%% opens a page after a new version sees that one.
page_cache(kept, Tag) -> page_cache(<<"public, max-age=0, s-maxage=60">>, Tag);
page_cache(asked, Tag) -> page_cache(<<"no-cache">>, Tag);
%% No shared cache keeps what belongs to a person. A browser gives the page back without a
%% question on a step back, and with this Vary not after the session has ended.
page_cache(private, Tag) -> [{<<"ETag">>, Tag} | page_alone(person)];
page_cache({visitor, Kind}, Tag) ->
    [{<<"Vary">>, ?PERSONS} | proplists:delete(<<"Vary">>, page_cache(Kind, Tag))];
page_cache(Rule, Tag) ->
    [{<<"Cache-Control">>, Rule}, {<<"ETag">>, Tag}, {<<"Vary">>, <<"Accept-Encoding">>}].

page_lost(Headers, Origin, Owner) ->
    Person = page_person(Headers),
    Ran = page_run(fun() ->
        case own_missing() of
            none -> none;
            {ok, Html} -> {ok, 'aiv@html':render(Html)}
        end
    end, case Person of nobody -> page_visitor(Owner); _ -> page_reader(Person, Owner) end),
    case Ran of
        {ok, Text} -> page_whole(404, page_alone(Person), Text, false, Headers, Origin);
        none -> {missing, 404, page_plain(), page_phrase(404)};
        {failed, Why, Place} -> page_failed(<<"missing">>, Why, Place, Headers, Origin)
    end.

%% What the person sees says nothing about the program. The operator learns where to look, and
%% nothing about who asked for what.
page_failed(Name, Why, Place, Headers, Origin) ->
    Event = #{event => page_failed, page => Name, why => Why},
    request_event(case Place of <<>> -> Event; _ -> Event#{at => Place} end),
    Status = case Why of error -> 500; asks -> 500; _ -> 503 end,
    case persistent_term:get(aiv_pages) of
        #{failed := none} -> {failed, Status, page_plain(), page_phrase(Status)};
        #{failed := Text} ->
            page_whole(Status, [{<<"Cache-Control">>, <<"no-cache">>}], Text, false, Headers, Origin)
    end.

%% A view runs alone, with the limits of a query. It gets no socket, header or address of a
%% person, and what it leaves behind goes with its process.
page_run(View, Reader) ->
    Host = self(),
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        put(aiv_host, Host),
        exit({page, try View() catch _:Reason:Stack -> {failed, error, page_place(Reason, Stack)} end})
    end, [monitor, {max_heap_size, #{size => ?VIEW_HEAP, kill => true, error_logger => false}}]),
    page_wait(Pid, Ref, Reader, ?VIEW_TIME, ?VIEW_ASKS).

%% The time of a view is its own. The time of its questions belongs to the database, which has
%% limits for each of them.
page_wait(Pid, Ref, Reader, Time, Asks) ->
    Start = erlang:monotonic_time(millisecond),
    Stop = fun(Result) -> exit(Pid, kill), demonitor(Ref, [flush]), Result end,
    receive
        {'DOWN', Ref, process, Pid, {page, Result}} -> Result;
        {'DOWN', Ref, process, Pid, _} -> {failed, memory, <<>>};
        {aiv_asked, Pid, _, _} when Asks =:= 0 -> Stop({failed, asks, <<>>});
        {aiv_asked, Pid, Tag, Question} ->
            put(page_asked, true),
            Left = Time - (erlang:monotonic_time(millisecond) - Start),
            case Reader(Question) of
                {ok, Answer} ->
                    Pid ! {Tag, Answer},
                    page_wait(Pid, Ref, Reader, max(0, Left), Asks - 1);
                Other -> Stop(Other)
            end
    after Time -> Stop({failed, time, <<>>})
    end.

%% The text of a panic can hold what a person wrote, so only its place is told.
page_place(#{gleam_error := panic, module := Module, function := Name, file := File, line := Line}, _) ->
    <<Module/binary, ".", Name/binary, " in ", File/binary, ", line ", (integer_to_binary(Line))/binary>>;
page_place(_, Stack) -> iolist_to_binary(place(Stack)).

page_whole(Status, Cache, Text, Acts, Headers, Origin) ->
    Fields = [{<<"Content-Type">>, <<"text/html; charset=utf-8">>},
              {<<"Content-Security-Policy">>, page_policy(Acts, Origin)},
              {<<"Cross-Origin-Opener-Policy">>, <<"same-origin">>} | Cache],
    case byte_size(Text) > ?SMALL andalso page_unzips(Headers) of
        true -> {page, Status, [{<<"Content-Encoding">>, <<"gzip">>} | Fields], zlib:gzip(Text)};
        false -> {page, Status, Fields, Text}
    end.

%% aiv/html has no element for a script, a style, a frame or a plugin, so this forbids nothing
%% that a page can hold. A page without the script of the Kit cannot run any.
page_policy(Acts, Origin) ->
    Images = case Origin of <<>> -> <<"'self' https: http:">>; _ -> <<"'self' https:">> end,
    Runs = case Acts of
        true -> <<"; script-src 'self'; connect-src 'self'; require-trusted-types-for 'script'; trusted-types aiv-page">>;
        false -> <<>>
    end,
    <<"default-src 'none'; style-src 'self'; font-src 'self'; img-src ", Images/binary,
      "; form-action 'self'; base-uri 'none'; frame-ancestors 'none'", Runs/binary>>.

page_plain() ->
    [{<<"Content-Type">>, <<"text/plain; charset=utf-8">>}, {<<"Cache-Control">>, <<"no-cache">>}].

page_phrase(200) -> <<"200 OK">>;
page_phrase(304) -> <<"304 Not Modified">>;
page_phrase(308) -> <<"308 Permanent Redirect">>;
page_phrase(400) -> <<"400 Bad Request">>;
page_phrase(401) -> <<"401 Unauthorized">>;
page_phrase(404) -> <<"404 Not Found">>;
page_phrase(405) -> <<"405 Method Not Allowed">>;
page_phrase(500) -> <<"500 Internal Server Error">>;
page_phrase(503) -> <<"503 Service Unavailable">>.

%% Weak, because the compressed text and the plain one have the same.
page_tag(Bytes) ->
    <<"W/\"", (binary:encode_hex(binary:part(crypto:hash(sha256, Bytes), 0, 16), lowercase))/binary, "\"">>.

page_same(Tag, #{<<"if-none-match">> := Given}) when is_binary(Tag) ->
    Bare = fun(Text) -> case string:trim(Text, both, " \t") of <<"W/", Rest/binary>> -> Rest; Own -> Own end end,
    Own = Bare(Tag),
    lists:any(fun(One) -> Bare(One) =:= Own end, binary:split(Given, <<",">>, [global]));
page_same(_, _) -> false.

page_unzips(#{<<"accept-encoding">> := Given}) ->
    re:run(Given, <<"(?:^|[,\\s])gzip\\s*(?:$|,|;\\s*q=(?!0(?:\\.0*)?\\s*(?:$|,)))">>, [caseless, {capture, none}]) =:= match;
page_unzips(_) -> false.

page_send({Transport, Handle}, Status, Fields, Body, Head, Keep) ->
    Length = case Body of
        none -> [];
        _ -> [<<"Content-Length: ">>, integer_to_binary(byte_size(Body)), <<"\r\n">>]
    end,
    %% Whoever has a certificate wants no request without it.
    Always = case Transport of ssl -> <<"Strict-Transport-Security: max-age=31536000\r\n">>; _ -> <<>> end,
    Sent = Transport:send(Handle, [
        <<"HTTP/1.1 ">>, page_phrase(Status), <<"\r\nDate: ">>, httpd_util:rfc1123_date(), <<"\r\n">>, Length,
        [[Name, <<": ">>, Value, <<"\r\n">>] || {Name, Value} <- Fields],
        <<"X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n">>, Always,
        case Keep of true -> <<"\r\n">>; false -> <<"Connection: close\r\n\r\n">> end,
        case Head orelse Body =:= none of true -> <<>>; false -> Body end
    ]),
    case Sent of ok when Keep -> kept; _ -> closed end.

-ifndef(AIV_WEB).
http_request(Socket, Owner, Host, Request, Keep) -> page_request(Socket, Owner, Host, Request, Keep).

respond(Socket, Status, _) -> page_send(Socket, Status, page_plain(), page_phrase(Status), false, false).

page_person(_) -> nobody.
page_reader(_, _) -> none.
page_visitor(_) -> none.
page_knows(_, _, Known, _) -> Known.
page_alone(_) -> [{<<"Cache-Control">>, <<"no-cache">>}].
-else.
%% A page that nobody gets twice without a question to the service.
page_alone(nobody) -> [{<<"Cache-Control">>, <<"no-cache">>}, {<<"Vary">>, ?PERSONS}];
page_alone(_) -> [{<<"Cache-Control">>, <<"private, no-cache">>}, {<<"Vary">>, ?PERSONS}].

%% Who asks, as the digest of their token. The service resolves it at each question, so a token
%% that somebody took away ends here at once.
page_person(#{<<"authorization">> := <<"Bearer ", Token/binary>>}) ->
    try match = hex(Token), binary:encode_hex(crypto:hash(sha256, Token), lowercase)
    catch error:_ -> nobody end;
page_person(_) -> nobody.

%% The questions of a view have the rights of the person, as GET /tasks/KEY has them, and get
%% what is public besides. Each is a transaction of its own, and no connection waits while the
%% view computes.
page_reader(Digest, Owner) ->
    fun({<<"signed_in">>, _, _}) -> page_knows(Digest, Owner, {ok, true}, {ok, false});
       ({<<"get">>, _, Key}) -> page_get(Key, Digest, Owner);
       ({<<"list">>, Record, After}) ->
            From = case After of {ok, Text} -> Text; _ -> <<>> end,
            page_list(Record, From, Digest, Owner)
    end.

%% Somebody who has not signed in. A list holds what is for a person.
page_visitor(Owner) ->
    fun({<<"signed_in">>, _, _}) -> {ok, false};
       ({<<"get">>, _, Key}) ->
            case gate_open() of true -> page_get(Key, none, Owner); false -> nobody end;
       ({<<"list">>, _, _}) -> nobody
    end.

%% The key of a record cannot be every text, and an address can.
page_get(Key, Digest, Owner) ->
    page_record(fun() ->
        try match = web_key(Key) catch error:_ -> throw(aiv_invalid) end,
        gate_action({seen, Key})
    end, Digest, Owner, {error, nil}, fun page_typed/1).

%% An address can hold any place in a list. One that nobody gave out leads to the start.
page_list(Record, From, Digest, Owner) ->
    Nothing = {listed, [], {error, nil}},
    case page_record(fun() -> gate_action({shown, From, web_collection_default()}) end, Digest, Owner, unknown,
                     fun(#{<<"items">> := Items, <<"next">> := Next}) ->
                         All = [Found || Item <- Items, {ok, Found} <- [page_typed(Item)]],
                         {listed, All, case Next of null -> {error, nil}; _ -> {ok, Next} end}
                     end) of
        {ok, unknown} when From =:= <<>> -> {ok, Nothing};
        {ok, unknown} -> page_list(Record, <<>>, Digest, Owner);
        Answer -> Answer
    end.

%% `None` is the answer for a record that is not there or not for this person.
page_record(Intent, Digest, Owner, None, Typed) ->
    Start = erlang:monotonic_time(microsecond),
    {Outcome, Answer} = try
        {Result, read} = gate_authorized(Digest, Intent(), Owner),
        {read, {ok, Typed(Result)}}
    catch
        throw:aiv_denied -> {denied, page_knows(Digest, Owner, {ok, None}, nobody)};
        throw:aiv_invalid -> {invalid, {ok, None}};
        throw:aiv_position -> {invalid, {ok, None}};
        _:_ -> {unavailable, {failed, unavailable, <<>>}}
    end,
    request_trace(transaction, outcome, Outcome, case Answer of {ok, _} -> 200; _ -> 503 end, Start),
    Answer.

%% The service refuses an unknown token and somebody else's record in the same words. The
%% person has to sign in again only for the first.
page_knows(none, _, Known, _) -> Known;
page_knows(Digest, Owner, Known, Unknown) ->
    try page_token(Digest, Owner) of true -> Known; false -> Unknown
    catch _:_ -> {failed, unavailable, <<>>} end.

page_token(Digest, {guarded, Source, Ns, _}) ->
    {_, Tokens, _} = gate_directory(Source, Ns),
    is_map_key(Digest, Tokens);
page_token(Digest, {people, _, Db}) -> people_knows(Digest, Db).

%% The value as a view gets it. A field that this person may not read is an Error, and a record
%% without a field that everybody reads is none for this program.
page_typed(#{<<"version">> := 0}) -> {error, nil};
page_typed(#{<<"key">> := Key, <<"version">> := Version, <<"value">> := Value}) ->
    {record, _, _, Fields} = aiv_schema(),
    Own = own_shown(),
    try {ok, {found, {key, Key}, Version, list_to_tuple([shown | [
        case {maps:get(Field, Own), Value} of
            {true, #{Field := Given}} -> decode_record(Shape, Given);
            {false, #{Field := Given}} -> {ok, decode_record(Shape, Given)};
            {false, _} -> {error, nil}
        end || {Field, Shape} <- Fields, is_map_key(Field, Own)]])}}
    catch error:{case_clause, _} -> {error, nil} end.
-endif.
