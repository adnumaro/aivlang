%% The host of the pages and files of a program. No author writes what is here: whether a page
%% may be kept follows from the effects of its view, and the headers follow from what a page
%% can hold. The Kit generates the functions that start with `own_` from the checked program.
%%
%% own_view(Page) is {ok, Html} or {error, nil}. own_page(Tag) is
%% {Name, Kind, Personal, State, Forms}: the name in the source, what holds for somebody who has
%% not signed in (closed, kept or asked), whether the page can differ for a person, whether its
%% address has a state, and whether it has a form that asks an act (packages/http/acts.hrl).
%% own_img() has the other sites that the contract lists for images, each after a blank.
%% own_missing(), own_failed() and own_sign_in(Page) are {ok, Html} or none, and Page is the one
%% that somebody asked for. own_files() is a list
%% of {Path, Entry, Type}: the path as bytes, the name in the archive and the media type.
%% own_session_minutes() says how long a browser stays signed in to a service (session.hrl).
%% A service with pages defines AIV_WEB and AIV_PAGES. For each kind of record own_shape(Kind) is
%% its type, own_open(Kind) says whether somebody who has not signed in reads a part of it, and
%% own_shown(Kind) has each field that a view gets, with whether everybody has it who reads the
%% record.

%% The milliseconds and the words of memory that a view has, as a query of a service.
-define(VIEW_TIME, 1000).
-define(VIEW_HEAP, 4000000).
%% The questions that one view may ask the service, including permission to offer an act.
%% An answer that the host has kept costs nothing.
-define(VIEW_ASKS, 32).
%% The records that one of them brings.
-define(VIEW_MANY, 100).
%% The bytes that a sent form may have.
-define(FORM_SIZE, 8192).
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
    Runs = <<"<script type=\"module\" src=\"/aiv/page.mjs?v=", Digest/binary, "\"></script>">>,
    %% aivk dev starts each version of the program in the place of the one before. The connection
    %% to this address ends then, and the script asks for the open page again.
    Watch = case os:getenv("AIV_DEV") of
        "1" -> <<"<link rel=\"alternate\" type=\"text/event-stream\" href=\"/aiv/changes\">", Runs/binary>>;
        _ -> none
    end,
    %% The pages that a browser may fetch before somebody opens them. While somebody develops,
    %% such a page could be the one of the version before.
    Ahead = case Files of
        #{<<"/aiv/ahead.json">> := {_, Rules, _, _}} when Watch =:= none ->
            [{<<"Speculation-Rules">>, <<"\"/aiv/ahead.json?v=", Rules/binary, "\"">>}];
        _ -> []
    end,
    Terms = #{
        files => Files,
        %% The archive holds the program, the files and this host. A text without effects
        %% depends on nothing else but its address and the origin.
        program => crypto:hash(sha256, Bytes),
        script => Runs,
        watch => Watch,
        ahead => Ahead
    },
    ok = persistent_term:put(aiv_pages, Terms#{failed => none}),
    %% When a view fails is no time to find out that this page fails too.
    case own_failed() of
        none -> ok;
        {ok, Html} ->
            %% It is made before anybody asks, so nobody knows whether to sign in or out there.
            Host = {fun(_) -> false end, fun(_, _, _) -> [] end, {error, nil}, <<>>},
            persistent_term:put(aiv_pages, Terms#{failed => 'aiv@pages':shown(Html, none, Host)})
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
page_text(<<"application/", Rest/binary>>) -> lists:member(Rest, [<<"json">>, <<"xml">>, <<"manifest+json">>, <<"speculationrules+json">>]);
page_text(_) -> false.

%% The answer to a request that has its turn. `kept` says that the connection stays open.
page_request(Socket, _, _, invalid, _) -> respond(Socket, 400, none);
page_request({gen_tcp, Handle} = Socket, _, _, {'GET', <<"/aiv/changes">>, _, _}, _) ->
    case persistent_term:get(aiv_pages) of
        #{watch := none} -> respond(Socket, 404, none);
        _ ->
            %% It waits without a turn, and ends with the browser or with this program.
            Wait = spawn(fun() -> receive go -> _ = gen_tcp:recv(Handle, 0) after 3000 -> ok end, close_socket(Socket) end),
            ok = gen_tcp:send(Handle, <<"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\nretry: 200\n\n">>),
            ok = gen_tcp:controlling_process(Handle, Wait),
            Wait ! go,
            handed_off
    end;
page_request(Socket, Owner, Host, {Method, Target, Headers, Given}, Keep) ->
    Start = erlang:monotonic_time(microsecond),
    Origin = case persistent_term:get(aiv_scheme) of <<"https://">> = Safe -> <<Safe/binary, Host/binary>>; _ -> <<>> end,
    {Kind, Status, Fields, Body} = case Method of
        _ when Method =:= 'GET'; Method =:= 'HEAD' -> page_answer(Target, Headers, Origin, Owner);
        'POST' -> page_post(Target, Headers, Given, Origin, Owner);
        _ -> page_refused()
    end,
    request_trace(http, route, Kind, Status, Start),
    page_send(Socket, Status, Fields, Body, Method =:= 'HEAD', Keep).

page_refused() -> {page, 405, [{<<"Allow">>, <<"GET, HEAD">>} | page_plain()], page_phrase(405)}.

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

page_found({error, nil}, _, Headers, Origin, Owner) ->
    page_lost(Headers, Origin, Owner, page_person(Headers, Origin, Owner));
page_found({ok, Page}, Path, Headers, Origin, Owner) ->
    {url, Address} = 'aiv@pages':address(Page),
    case binary:split(Address, <<"?">>) of
        [Path | _] -> page_shown(Page, Address, Headers, Origin, Owner, plain);
        %% A browser keeps a 308 for as long as it likes, unless it has to ask.
        _ -> {page, 308, [{<<"Location">>, Address}, {<<"Cache-Control">>, <<"no-cache">>}], <<>>}
    end.

%% A person gets a page of their own, which nobody else keeps. Whoever has not signed in, or
%% not any more, gets the same page as everybody, until the view reads what is for somebody.
%% Show is plain, or {Status, Refused} for the page that answers a form (page_refusal/2).
page_shown(Page, Address, Headers, Origin, Owner, Show) ->
    {Name, Kind, Personal, State, _} = own_page(page_tag_of(Page)),
    Who = case Personal orelse Show =/= plain of true -> page_person(Headers, Origin, Owner); false -> none end,
    Said = case Show =:= plain andalso is_binary(Who) of
        true -> page_said(Headers, Origin, Owner, Who, Address);
        false -> <<>>
    end,
    Give = fun(Own, Runs, Reader, Person) ->
        Offer = page_offer(Person, Owner, Address),
        page_given(Page, Address, Headers, Origin, {Own, Runs}, Reader, Offer, {Show, Said})
    end,
    Mine = case Who of
        none -> Give(Kind, State, none, nobody);
        nobody -> nobody;
        {failed, _, _} -> Who;
        %% The script asks again when a browser takes this page out of its memory.
        _ -> page_proved(Who, Owner, Give(private, true, page_reader(Who, Owner), Who))
    end,
    Open = case {Mine, Show} of
        {nobody, {503, _}} -> nobody;
        {nobody, _} when Kind =/= closed -> Give({visitor, Kind}, State, page_visitor(Owner), nobody);
        _ -> Mine
    end,
    case {Open, Show} of
        %% Losing the record or the session cannot tell us whether the write committed.
        {Missing, {503, _}} when Missing =:= lost; Missing =:= nobody -> page_unknown(Page, Headers, Origin);
        {{failed, Why, Place}, {503, _}} ->
            page_reported(Name, Why, Place),
            page_unknown(Page, Headers, Origin);
        {nobody, _} -> page_closed(Headers, Origin, Owner, Page, {error, nil});
        {lost, _} -> page_lost(Headers, Origin, Owner, case Mine of nobody -> nobody; _ -> Who end);
        {{failed, Why, Place}, _} -> page_failed(Name, Why, Place, Headers, Origin);
        _ -> Open
    end.

%% A page that somebody gets, if their token is still there. The view can have asked the service
%% nothing, which then never saw it. Whoever keeps the cookie of a session whose token is gone gets
%% what a visitor gets, or the page would say that the session was a real one.
page_proved(Who, Owner, Made) ->
    case Made =:= nobody orelse get(page_known) of
        true -> Made;
        %% An offer can be the last question in the view. Even the final identity
        %% check must fit its budget, after the view process has finished.
        false ->
            try page_view_knows(Who, Owner, Made, nobody)
            catch throw:page_asks -> {failed, asks, <<>>} end
    end.

page_tag_of(Value) when is_atom(Value) -> Value;
page_tag_of(Value) -> element(1, Value).

page_name(Page) -> element(1, own_page(page_tag_of(Page))).

page_given(Page, Address, Headers, Origin, {Kind, State}, Reader, Offer, {Show, Said}) ->
    #{program := Program} = persistent_term:get(aiv_pages),
    %% The text of a view without effects follows from what is in this digest. So the answer
    %% that nothing has changed needs no view.
    Kept = Show =:= plain andalso (Kind =:= kept orelse Kind =:= {visitor, kept}),
    Known = case Kept of true -> page_tag([Program, 0, Origin, 0, Address]); false -> none end,
    case page_same(Known, Headers) of
        true -> {page, 304, page_cache(Kind, Known), none};
        false ->
            Ran = page_run(fun() ->
                case own_view(Page) of
                    {ok, Html} ->
                        Host = {fun page_offers/1, fun page_adds/3, page_refusal(Show, Page), Said},
                        {ok, 'aiv@pages':document(Page, Html, Origin, Host)};
                    {error, _} -> lost
                end
            end, Reader, Offer),
            case {Ran, Show} of
                {{ok, Text}, {Status, _}} ->
                    page_whole(Status, page_alone(Kind), Text, State, Headers, Origin);
                {{ok, Text}, plain} ->
                    %% A form has values for one use, and the words about an act are said once.
                    case get(page_offered) orelse Said =/= <<>> of
                        true ->
                            Cache = page_alone(Kind) ++ [page_set_cookie(said, Headers, Origin, <<>>, <<"0">>) || Said =/= <<>>],
                            page_whole(200, Cache, Text, State, Headers, Origin);
                        false ->
                            %% The policy is in the tag, because a 304 leaves a browser the one that it has.
                            Tag = case Kept of true -> Known; false -> page_tag([page_policy(State), Text]) end,
                            case not Kept andalso page_same(Tag, Headers) of
                                true -> {page, 304, page_cache(Kind, Tag), none};
                                false -> page_whole(200, page_cache(Kind, Tag), Text, State, Headers, Origin)
                            end
                    end;
                {Other, _} -> Other
            end
    end.

%% The page that asks somebody to sign in, at the address that they asked for, which the form
%% carries as Back. It is the same whether or not the record exists. A client that is no browser
%% learns what to send. There is no Page only if a request by hand names none and / is none.
page_closed(Headers, Origin, Owner, Page, Refused) ->
    Fields = [{<<"WWW-Authenticate">>, <<"Bearer">>} | page_alone({visitor, closed})],
    Ran = Page =/= none andalso page_run(fun() ->
        case own_sign_in(Page) of
            none -> none;
            {ok, Html} -> {ok, 'aiv@pages':shown(Html, Page, {fun page_offers/1, fun page_adds/3, page_refusal(Refused, Page), <<>>})}
        end
    end, page_visitor(Owner), page_offer(nobody, Owner, page_address(Page))),
    case Ran of
        Alone when Alone =:= false; Alone =:= none ->
            {page, 401, [{<<"Content-Type">>, <<"text/plain; charset=utf-8">>} | Fields], page_phrase(401)};
        {ok, Text} -> page_whole(401, Fields, Text, false, Headers, Origin);
        {failed, Why, Place} -> page_failed(<<"sign_in">>, Why, Place, Headers, Origin)
    end.

page_address(Page) -> {url, Address} = 'aiv@pages':address(Page), Address.

%% A shared cache answers for a minute without asking. A browser always asks, so whoever
%% opens a page after a new version sees that one.
page_cache(kept, Tag) -> page_cache(<<"public, max-age=0, s-maxage=60">>, Tag);
page_cache(asked, Tag) -> page_cache(<<"no-cache">>, Tag);
%% No shared cache keeps what belongs to a person. A browser gives the page back without a
%% question on a step back, and with this Vary not after the session has ended.
page_cache(private, Tag) -> [{<<"ETag">>, Tag} | page_alone(private)];
page_cache({visitor, Kind}, Tag) ->
    [{<<"Vary">>, ?PERSONS} | proplists:delete(<<"Vary">>, page_cache(Kind, Tag))];
page_cache(Rule, Tag) ->
    [{<<"Cache-Control">>, Rule}, {<<"ETag">>, Tag}, {<<"Vary">>, <<"Accept-Encoding">>}].

page_lost(Headers, Origin, Owner, Who) ->
    %% Without an answer about the person this is the page of a visitor.
    Person = case Who of _ when is_binary(Who) -> Who; _ -> nobody end,
    Made = page_run(fun() ->
        case own_missing() of
            none -> none;
            {ok, Html} -> {ok, 'aiv@pages':shown(Html, none, {fun page_offers/1, fun page_adds/3, {error, nil}, <<>>})}
        end
    end, case Person of nobody -> page_visitor(Owner); _ -> page_reader(Person, Owner) end, page_offer(Person, Owner, none)),
    Ran = case Made of {ok, _} when Person =/= nobody -> page_proved(Person, Owner, Made); _ -> Made end,
    Kind = case Person of nobody -> {visitor, lost}; _ -> private end,
    case Ran of
        {ok, Text} -> page_whole(404, page_alone(Kind), Text, false, Headers, Origin);
        none -> {missing, 404, page_plain(), page_phrase(404)};
        nobody -> page_lost(Headers, Origin, Owner, nobody);
        {failed, Why, Place} -> page_failed(<<"missing">>, Why, Place, Headers, Origin)
    end.

%% What the person sees says nothing about the program. The operator learns where to look, and
%% nothing about who asked for what.
page_failed(Name, Why, Place, Headers, Origin) ->
    page_reported(Name, Why, Place),
    Status = case Why of error -> 500; asks -> 500; unread -> 500; _ -> 503 end,
    case persistent_term:get(aiv_pages) of
        #{failed := none} -> {failed, Status, page_plain(), page_phrase(Status)};
        #{failed := Text} ->
            page_whole(Status, [{<<"Cache-Control">>, <<"no-cache">>}], Text, false, Headers, Origin)
    end.

%% The act whose record the view did not read, or where a function stopped.
page_reported(Name, Why, Place) ->
    Event = #{event => page_failed, page => Name, why => Why},
    request_event(case {Why, Place} of
        {asks, _} -> Event#{limit => ?VIEW_ASKS};
        {_, <<>>} -> Event;
        {unread, _} -> Event#{act => Place};
        _ -> Event#{at => Place}
    end).

%% The host reads for this view alone. The connection can serve another person next.
-ifdef(AIV_KINDS).
-define(PAGE_TIME(Run), people_clock_scope(fun() -> Run end)).
-else.
-define(PAGE_TIME(Run), Run).
-endif.

%% A view runs alone, with the limits of a query. It gets no socket, header or address of a
%% person, and what it leaves behind goes with its process.
%% Reader answers what it reads, and Offer gives the hidden values of a form that it shows. The
%% host keeps which version of each record it has read, because a form carries that one, and what
%% the person may do with it.
page_run(View, Reader, Offer) ->
    Host = self(),
    [put(Name, #{}) || Name <- [page_read, page_kept, page_beside, page_rights]],
    put(page_offered, false),
    put(page_known, false),
    put(page_asks, ?VIEW_ASKS),
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        put(aiv_host, Host),
        exit({page, try View() catch _:Reason:Stack -> {failed, error, page_place(Reason, Stack)} end})
    end, [monitor, {max_heap_size, #{size => ?VIEW_HEAP, kill => true, error_logger => false}}]),
    ?PAGE_TIME(page_wait(Pid, Ref, Reader, Offer, ?VIEW_TIME)).

%% The time of a view is its own. The time of its questions belongs to the database, which has
%% limits for each of them.
page_wait(Pid, Ref, Reader, Offer, Time) ->
    Start = erlang:monotonic_time(millisecond),
    Rest = fun() -> max(0, Time - (erlang:monotonic_time(millisecond) - Start)) end,
    Stop = fun(Result) -> exit(Pid, kill), demonitor(Ref, [flush]), Result end,
    receive
        {'DOWN', Ref, process, Pid, {page, Result}} -> Result;
        {'DOWN', Ref, process, Pid, _} -> {failed, memory, <<>>};
        {aiv_asked, Pid, Tag, Question} ->
            Ask = case Question of
                {offers, _} -> Offer;
                {offer, _, _, _} -> Offer;
                _ -> Reader
            end,
            Before = get(page_asks),
            Left = Rest(),
            case try Ask(Question) catch throw:page_asks -> {failed, asks, <<>>} end of
                {ok, Answer} ->
                    %% Only questions that went to the service have a deadline of their own.
                    Next = case get(page_asks) of Before -> Rest(); _ -> Left end,
                    Pid ! {Tag, Answer},
                    page_wait(Pid, Ref, Reader, Offer, Next);
                Other -> Stop(Other)
            end
    after Time -> Stop({failed, time, <<>>})
    end.

%% The text of a panic can hold what a person wrote, so only its place is told.
page_place(#{gleam_error := panic, module := Module, function := Name, file := File, line := Line}, _) ->
    <<Module/binary, ".", Name/binary, " in ", File/binary, ", line ", (integer_to_binary(Line))/binary>>;
page_place(_, Stack) -> iolist_to_binary(place(Stack)).

page_whole(Status, Cache, Written, Acts, Headers, _) ->
    #{watch := Watch, script := Script, ahead := Ahead} = persistent_term:get(aiv_pages),
    %% The renderer escapes what comes from data, so what looks like a tag is one.
    Runs = Watch =/= none orelse Acts orelse binary:match(Written, <<"<form">>) =/= nomatch,
    More = case Watch of none -> Script; _ -> Watch end,
    Text = case Runs of
        true -> binary:replace(Written, <<"</head>">>, <<More/binary, "</head>">>);
        false -> Written
    end,
    Fields = [{<<"Content-Type">>, <<"text/html; charset=utf-8">>},
              {<<"Content-Security-Policy">>, page_policy(Runs)},
              %% No policy keeps a browser from looking up the name in a link before somebody presses it.
              {<<"X-DNS-Prefetch-Control">>, <<"off">>},
              {<<"Cross-Origin-Opener-Policy">>, <<"same-origin">>} | Ahead ++ Cache],
    case byte_size(Text) > ?SMALL andalso page_unzips(Headers) of
        true -> {page, Status, [{<<"Content-Encoding">>, <<"gzip">>} | Fields], zlib:gzip(Text)};
        false -> {page, Status, Fields, Text}
    end.

%% aiv/html has no element for a script, a style, a frame or a plugin, so this forbids nothing
%% that a page can hold, except an image of another site. A browser asks for one by itself, and
%% its address can say what only this person may read. So the contract lists each of those sites.
%% A page without the script of the Kit cannot run any.
page_policy(Acts) ->
    Runs = case Acts of
        true -> <<"; script-src 'self'; connect-src 'self'; require-trusted-types-for 'script'; trusted-types aiv-page">>;
        false -> <<>>
    end,
    <<"default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'", (own_img())/binary,
      "; form-action 'self'; base-uri 'none'; frame-ancestors 'none'", Runs/binary>>.

page_plain() ->
    [{<<"Content-Type">>, <<"text/plain; charset=utf-8">>}, {<<"Cache-Control">>, <<"no-cache">>}].

page_phrase(200) -> <<"200 OK">>;
page_phrase(303) -> <<"303 See Other">>;
page_phrase(304) -> <<"304 Not Modified">>;
page_phrase(308) -> <<"308 Permanent Redirect">>;
page_phrase(400) -> <<"400 Bad Request">>;
page_phrase(401) -> <<"401 Unauthorized">>;
page_phrase(404) -> <<"404 Not Found">>;
page_phrase(403) -> <<"403 Forbidden">>;
page_phrase(405) -> <<"405 Method Not Allowed">>;
page_phrase(409) -> <<"409 Conflict">>;
page_phrase(414) -> <<"414 URI Too Long">>;
page_phrase(422) -> <<"422 Unprocessable Content">>;
page_phrase(431) -> <<"431 Request Header Fields Too Large">>;
page_phrase(500) -> <<"500 Internal Server Error">>;
page_phrase(503) -> <<"503 Service Unavailable">>.

page_sent_to(Kind, Where, More) ->
    {Kind, 303, [{<<"Location">>, Where}, {<<"Cache-Control">>, <<"no-store">>} | More], <<>>}.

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
    Always = case persistent_term:get(aiv_scheme) of <<"https://">> -> <<"Strict-Transport-Security: max-age=31536000\r\n">>; _ -> <<>> end,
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

page_post(Target, Headers, Given, Origin, Owner) -> page_act(Target, Headers, Given, Origin, Owner).
page_person(_, _, _) -> nobody.
page_reader(_, _) -> none.
page_visitor(_) -> none.
page_view_knows(_, _, Known, _) -> Known.
page_alone(_) -> [{<<"Cache-Control">>, <<"no-cache">>}].
page_offer(_, _, _) -> fun({offers, _}) -> {ok, true}; (_) -> {ok, []} end.
page_said(_, _, _, _, _) -> <<>>.
page_set_cookie(_, _, _, _, _) -> error(no_service).
-else.
%% A page that nobody gets twice without a question to the service.
page_alone({visitor, _}) -> [{<<"Cache-Control">>, <<"no-cache">>}, {<<"Vary">>, ?PERSONS}];
page_alone(_) -> [{<<"Cache-Control">>, <<"private, no-cache">>}, {<<"Vary">>, ?PERSONS}].

%% Who asks, as the digest of their token. The service resolves it at each question, so a token
%% that somebody took away ends here at once.
%% A proxy can have an Authorization of its own, so only this kind says who asks.
page_person(#{<<"authorization">> := <<"Bearer ", Token/binary>>}, _, _) -> page_digest(Token);
page_person(Headers, Origin, Owner) ->
    case page_cookie(session, Headers, Origin) of
        none -> nobody;
        Session ->
            try session_person(Session, Owner)
            catch _:_ -> {failed, unavailable, <<>>} end
    end.

page_digest(Token) ->
    try match = hex(Token), binary:encode_hex(crypto:hash(sha256, Token), lowercase)
    catch error:_ -> nobody end.

%% A browser accepts the first name only with a certificate, for this host and for every path.
%% Without one, the services on one computer share their cookies, so the name has the port.
%% `said` is the other cookie, with the words about an act for the page after it.
page_cookie_name(Which, _, <<"https://", _/binary>>) -> <<"__Host-aiv-", (atom_to_binary(Which))/binary>>;
page_cookie_name(Which, #{<<"host">> := Host}, <<>>) ->
    [_, Port] = binary:split(Host, <<":">>),
    <<"aiv-", (atom_to_binary(Which))/binary, "-", Port/binary>>.

page_cookie(Which, Headers, Origin) ->
    Name = page_cookie_name(Which, Headers, Origin),
    Size = byte_size(Name),
    Pairs = binary:split(maps:get(<<"cookie">>, Headers, <<>>), <<";">>, [global]),
    case [Value || Pair <- Pairs, <<Own:Size/binary, "=", Value/binary>> <- [page_unspaced(Pair)], Own =:= Name] of
        [Value | _] -> Value;
        [] -> none
    end.

%% The cookie of another program can have bytes that are no text.
page_unspaced(<<" ", Rest/binary>>) -> page_unspaced(Rest);
page_unspaced(Pair) -> Pair.

%% No script needs the cookie. A form on another website does not send it, and a link there does.
page_set_cookie(Which, Headers, Origin, Value, Seconds) ->
    Secure = case Origin of <<>> -> <<>>; _ -> <<"; Secure">> end,
    {<<"Set-Cookie">>, <<(page_cookie_name(Which, Headers, Origin))/binary, "=", Value/binary, "; Path=/; Max-Age=",
                         Seconds/binary, "; HttpOnly; SameSite=Lax", Secure/binary>>}.

%% The two addresses for the sessions of a browser. The listener has refused every request that
%% comes from another website.
page_post(Target, Headers, Given, Origin, Owner)
        when Target =:= <<"/aiv/session">>; Target =:= <<"/aiv/session/end">> ->
    case page_form(Headers, Given) of
        invalid -> {page, 400, page_plain(), page_phrase(400)};
        Form when Target =:= <<"/aiv/session">> -> page_sign_in(Form, Headers, Origin, Owner);
        Form -> page_sign_out(Form, Headers, Origin, Owner)
    end;
page_post(Target, Headers, Given, Origin, Owner) -> page_act(Target, Headers, Given, Origin, Owner).

page_form(#{<<"content-type">> := <<"application/x-www-form-urlencoded", _/binary>>}, Given)
        when byte_size(Given) =< ?FORM_SIZE ->
    try maps:from_list([{Name, Value} || {Name, Value} <- uri_string:dissect_query(Given), is_binary(Value)])
    catch _:_ -> invalid end;
page_form(_, <<>>) -> #{};
page_form(_, _) -> invalid.

page_sign_in(Form, Headers, Origin, Owner) ->
    %% Whoever copies a token can take a space or a line end with it.
    Digest = try page_digest(string:trim(maps:get(<<"token">>, Form, <<>>))) catch _:_ -> nobody end,
    Known = case Digest of nobody -> nobody; _ -> page_knows(Digest, Owner, known, nobody) end,
    try Known =:= known andalso session_open(Digest, Owner) of
        %% The address of this answer is no page, so the form keeps the one that it had.
        false when Known =:= nobody -> page_closed(Headers, Origin, Owner, page_back(Form), {401, unknown_key});
        false -> page_unavailable(Known, Headers, Origin);
        Session ->
            %% A browser has one session. The one before ends here.
            try session_end(page_cookie(session, Headers, Origin), Owner) catch _:_ -> ok end,
            page_moved(Form, [page_set_cookie(session, Headers, Origin, Session, integer_to_binary(60 * own_session_minutes()))])
    catch _:_ -> page_unavailable({failed, unavailable, <<>>}, Headers, Origin) end.

%% The browser drops every page of the site that it has kept, also those in its memory.
page_sign_out(Form, Headers, Origin, Owner) ->
    try
        ok = session_end(page_cookie(session, Headers, Origin), Owner),
        page_moved(Form, [page_set_cookie(session, Headers, Origin, <<>>, <<"0">>), {<<"Clear-Site-Data">>, <<"\"cache\"">>}])
    catch
        %% The session is still there, and nobody should believe that it has ended.
        _:_ -> page_unavailable({failed, unavailable, <<>>}, Headers, Origin)
    end.

page_unavailable({failed, Why, Place}, Headers, Origin) -> page_failed(<<"session">>, Why, Place, Headers, Origin).

page_moved(Form, More) ->
    Where = case page_back(Form) of none -> <<"/">>; Page -> page_address(Page) end,
    page_sent_to(session, Where, More).

%% `Back` is the page where the form stood. Nothing else than a page of this site counts, and
%% without one it is the first page.
page_back(Form) ->
    Read = [Page || Address <- [maps:get(<<"Back">>, Form, <<"/">>), <<"/">>], {ok, Page} <- ['aiv@pages':read(Address)]],
    case Read of [Page | _] -> Page; [] -> none end.

%% The questions of a view have the rights of the person, as GET /tasks/KEY has them, and get
%% what is public besides. Each is a transaction of its own, and no connection waits while the
%% view computes.
page_reader(Digest, Owner) ->
    fun({<<"signed_in">>, _, _}) ->
            case get(page_known) of
                true -> {ok, true};
                false -> page_view_knows(Digest, Owner, {ok, true}, {ok, false})
            end;
       ({<<"get">>, Kind, {key, Key}}) -> page_get(Kind, Key, Digest, Owner);
       ({<<"named">>, Kind, {Above, Name}}) -> page_named(Kind, Above, Name, Digest, Owner);
       ({<<"many">>, Kind, Keys}) -> page_many(Kind, [Key || {key, Key} <- Keys], Digest, Owner);
       ({What, Kind, {Above, After}}) -> page_list(binary_to_existing_atom(What), Kind, Above, After, Digest, Owner)
    end.

%% Somebody who has not signed in. A list holds what is for a person, but for the public one.
page_visitor(Owner) ->
    fun({<<"signed_in">>, _, _}) -> {ok, false};
       ({What, Kind, Key}) when What =:= <<"get">>; What =:= <<"many">>; What =:= <<"named">>; What =:= <<"public">> ->
            case own_open(Kind) of true -> (page_reader(none, Owner))({What, Kind, Key}); false -> nobody end;
       (_) -> nobody
    end.

page_spend(Many) ->
    case get(page_asks) - Many of
        Left when Left >= 0 -> put(page_asks, Left), ok;
        _ -> throw(page_asks)
    end.

%% One page sees one version of a record, however often it asks. The first question for a key
%% that another record named brings every such record of that kind, so a view that goes
%% through a list and asks for each one needs one statement and not one for each.
page_get(Kind, Key, Digest, Owner) ->
    case get(page_kept) of
        #{{Kind, Key} := Answer} -> {ok, Answer};
        Kept ->
            Named = maps:get(Kind, get(page_beside), #{}),
            Others = case Named of
                #{Key := _} -> [Other || Other <- maps:keys(Named), Other =/= Key, not is_map_key({Kind, Other}, Kept)];
                _ -> []
            end,
            case page_fetch(Kind, [Key | lists:sublist(Others, ?VIEW_MANY - 1)], Digest, Owner) of
                ok -> {ok, maps:get({Kind, Key}, get(page_kept))};
                Other -> Other
            end
    end.

%% The record with this name among those in the same one. A page asks once for each name.
page_named(Kind, Above, Name, Digest, Owner) ->
    Place = case Above of {ok, {key, Key}} -> {ok, Key}; {error, nil} -> none end,
    case get(page_kept) of
        #{{Kind, Place, Name} := Answer} -> {ok, Answer};
        _ ->
            case page_record({named, Kind, Place, Name}, Digest, Owner, [], fun(Raws) -> Raws end) of
                {ok, Raws} ->
                    Answer = case [page_read(Kind, Raw) || Raw <- Raws] of [Found] -> Found; [] -> {error, nil} end,
                    put(page_kept, maps:put({Kind, Place, Name}, Answer, get(page_kept))),
                    {ok, Answer};
                Other -> Other
            end
    end.

page_many(Kind, Keys, Digest, Owner) ->
    Kept = get(page_kept),
    Missing = lists:uniq([Key || Key <- Keys, not is_map_key({Kind, Key}, Kept)]),
    length(Missing) =< ?VIEW_MANY * ?VIEW_ASKS orelse throw(page_asks),
    case page_fetches(Kind, Missing, Digest, Owner) of
        ok -> {ok, [Found || Now <- [get(page_kept)], Key <- Keys, {ok, Found} <- [maps:get({Kind, Key}, Now)]]};
        Other -> Other
    end.

page_fetches(_, [], _, _) -> ok;
page_fetches(Kind, Keys, Digest, Owner) ->
    {Now, Later} = lists:split(min(length(Keys), ?VIEW_MANY), Keys),
    case page_fetch(Kind, Now, Digest, Owner) of ok -> page_fetches(Kind, Later, Digest, Owner); Other -> Other end.

%% Every key has an answer afterwards. The key of a record cannot be every text, and an
%% address can.
page_fetch(Kind, Keys, Digest, Owner) ->
    Good = [Key || Key <- Keys, try web_key(Key) of match -> true catch error:_ -> false end],
    Asked = case Good of
        [] -> {ok, []};
        _ -> page_record({get, Kind, Good}, Digest, Owner, [], fun(Raw) when is_map(Raw) -> [Raw]; (Raws) -> Raws end)
    end,
    case Asked of
        {ok, Raws} ->
            [page_read(Kind, Raw) || Raw <- Raws],
            Nothing = #{{Kind, Key} => {error, nil} || Key <- Keys},
            put(page_kept, maps:merge(Nothing, get(page_kept))),
            ok;
        Other -> Other
    end.

%% A record for the view, while the host keeps what a form for it needs.
page_read(Kind, #{<<"key">> := Key} = Raw) ->
    Typed = page_typed(Kind, Raw),
    Typed =:= {error, nil} orelse page_noted(Kind, Raw),
    Kept = get(page_kept),
    is_map_key({Kind, Key}, Kept) orelse put(page_kept, Kept#{{Kind, Key} => Typed}),
    maps:get({Kind, Key}, get(page_kept)).

%% An address can hold any place in a list. One that nobody gave out leads to the start.
page_list(What, Kind, Above, After, Digest, Owner) ->
    Nothing = {listed, [], {error, nil}},
    Place = case Above of {ok, {key, Key}} -> {ok, Key}; {error, nil} -> none end,
    From = case After of {ok, Text} -> Text; _ -> <<>> end,
    case page_record({What, Kind, Place, From, web_collection_default()}, Digest, Owner, unknown,
                     fun(#{<<"items">> := Items, <<"next">> := Next}) ->
                         All = [Found || Item <- Items, {ok, Found} <- [page_read(Kind, Item)]],
                         {listed, All, case Next of null -> {error, nil}; _ -> {ok, Next} end}
                     end) of
        {ok, unknown} when From =:= <<>> -> {ok, Nothing};
        {ok, unknown} -> page_list(What, Kind, Above, {error, nil}, Digest, Owner);
        Answer -> Answer
    end.

%% `None` is the answer for a record that is not there or not for this person.
page_record(Intent, Digest, Owner, None, Typed) ->
    page_spend(1),
    Start = erlang:monotonic_time(microsecond),
    {Outcome, Answer} = try
        {Result, read} = page_service(Intent, Digest, Owner),
        %% The service refuses a token that nobody has.
        Digest =:= none orelse put(page_known, true),
        {read, {ok, Typed(Result)}}
    catch
        throw:aiv_denied -> {denied, page_view_knows(Digest, Owner, {ok, None}, nobody)};
        throw:aiv_invalid -> {invalid, {ok, None}};
        throw:aiv_position -> {invalid, {ok, None}};
        _:_ -> {unavailable, {failed, unavailable, <<>>}}
    end,
    %% Somebody without a token any more is a visitor, whose own question comes next.
    Answer =:= nobody orelse request_trace(transaction, outcome, Outcome, case Answer of {ok, _} -> 200; _ -> 503 end, Start),
    Answer.

%% Everything that a page asks of the service, with the rights of this person.
page_service(Intent, Digest, Owner) -> gate_authorized(Digest, record_action(Intent), Owner).

%% The same identity check also runs outside a view, for example when signing in.
page_view_knows(none, _, Known, _) -> Known;
page_view_knows(Digest, Owner, Known, Unknown) ->
    page_spend(1),
    page_knows(Digest, Owner, Known, Unknown).

%% The service refuses an unknown token and somebody else's record in the same words. The
%% person has to sign in again only for the first.
page_knows(none, _, Known, _) -> Known;
page_knows(Digest, Owner, Known, Unknown) ->
    try page_token(Digest, Owner) of true -> put(page_known, true), Known; false -> Unknown
    catch _:_ -> {failed, unavailable, <<>>} end.

-ifdef(AIV_KINDS).
page_token(Digest, {people, _, Db}) -> people_knows(Digest, Db).
-else.
page_token(Digest, {guarded, Source, Ns, _}) ->
    {_, Tokens, _} = gate_directory(Source, Ns),
    is_map_key(Digest, Tokens).
-endif.

%% The value as a view gets it. A field that this person may not read is an Error, and a record
%% without a field that everybody reads is none for this program.
page_typed(_, #{<<"version">> := 0}) -> {error, nil};
page_typed(Kind, #{<<"key">> := Key, <<"version">> := Version, <<"value">> := Value}) ->
    {record, _, _, Fields} = own_shape(Kind),
    Own = own_shown(Kind),
    try {ok, {found, {key, Key}, Version, list_to_tuple([shown | [
        case {maps:get(Field, Own), Value} of
            {true, #{Field := Given}} -> decode_record(Shape, Given);
            {false, #{Field := Given}} -> {ok, decode_record(Shape, Given)};
            {false, _} -> {error, nil}
        end || {Field, Shape} <- Fields, is_map_key(Field, Own)]])}}
    catch error:{case_clause, _} -> {error, nil} end.
-endif.
