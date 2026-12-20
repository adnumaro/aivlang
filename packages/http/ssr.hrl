%% Linked only for a checked [web.ui] service. A single listener owns
%% its sessions. All form destinations and media types are host constants.
-define(SSR_LOGIN, <<"__Host-aiv-login">>).
-define(SSR_SESSION, <<"__Host-aiv-session">>).

ssr_start() ->
    persistent_term:put(aiv_login_key, crypto:strong_rand_bytes(32)),
    ssr_sessions_start().

ssr_route(Path) ->
    Base = web_base(),
    N = byte_size(Base),
    case Path of
        <<Base:N/binary, "/ui/style.css">> -> css;
        <<Base:N/binary, "/", Tail/binary>> ->
            case binary:split(Tail, <<"/">>) of
                [Key, <<"ui">>] -> {page, Key};
                [Key, <<"ui/login">>] -> {login, Key};
                [Key, <<"ui/logout">>] -> {logout, Key};
                _ -> api
            end;
        _ -> api
    end.

ssr_request(Route, {ssl, _} = Socket, Owner, Host, Deadline, Method, Headers) ->
    process_flag(sensitive, true),
    {Status, Reply} = try
        false = maps:is_key(<<"authorization">>, Headers),
        case Method of
            'GET' ->
                <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
                ssr_get(Route, Owner, Host, Headers);
            'POST' ->
                %% Do not trust a forwarded authority. The listener already
                %% checked Host and any supplied Origin against its identity.
                <<"https://",Host/binary>> = maps:get(<<"origin">>, Headers),
                <<"same-origin">> = maps:get(<<"sec-fetch-site">>, Headers, <<"same-origin">>),
                ssr_post(Route, Owner, Host, Headers, Socket, Deadline);
            _ -> ssr_error(405)
        end
    catch
        throw:{ui, Code} -> ssr_error(Code);
        _:_ -> ssr_error(400)
    end,
    {ui, Status, Reply, Method =:= 'HEAD'};
ssr_request(_, _, _, _, _, Method, _) ->
    {ui, 404, #{<<"error">> => <<"missing">>}, Method =:= 'HEAD'}.

ssr_get(css, _, _, _) -> {200, {ui, css, [], ssr_css()}};
ssr_get({page, Key}, Owner, Host, Headers) ->
    Path = ssr_path(Key),
    case ssr_session(Headers) of
        missing -> ssr_login(Host, Path);
        {_, Digest, Secret} ->
            SignOut = ssr_logout_form(Host, Path, Secret),
            try ssr_read(Owner, Digest, Key) of
                {Version, Stored} -> ssr_editor(Host, Path, Secret, Version, Stored, SignOut)
            catch throw:{ui, 403} ->
                %% A revoked user still needs to end the local session.
                Content = [<<"<h1>Page unavailable</h1>">>, SignOut],
                {403, {ui, html, [], ssr_document(Content)}}
            end
    end;
ssr_get(_, _, _, _) -> ssr_error(405).

ssr_logout_form(Host, Path, Secret) ->
    [<<"<footer><form method=\"post\" action=\"">>, Path, <<"/logout\">">>,
     ssr_hidden(<<"csrf">>, ssr_mac(Secret, Host, Path, <<"logout">>)),
     <<"<button type=\"submit\">Sign out</button></form></footer>">>].

ssr_editor(Host, Path, Secret, Version, Stored, SignOut) ->
    V = integer_to_binary(Version),
    Projection = maps:with(ssr_fields(), Stored),
    Editor = ssr_worker(fun() ->
        iolist_to_binary(ssr_html(ssr_view(Projection), ssr_inputs()))
    end),
    ssr_page([], [
        <<"<header>Aiv <span>Revision ">>, V, <<"</span></header>">>,
        <<"<form class=\"editor\" method=\"post\" action=\"">>, Path, <<"\">">>,
        ssr_hidden(<<"csrf">>, ssr_mac(Secret, Host, Path, V)),
        ssr_hidden(<<"version">>, V), Editor, <<"</form>">>,
        SignOut
    ]).

ssr_login(Host, Path) ->
    %% Pre-login POSTs must also come from a page issued by this listener.
    %% No server-side session slot is allocated to an anonymous request.
    Stamp = erlang:monotonic_time(second),
    Ticket = binary:encode_hex(<<Stamp:64/signed,(crypto:strong_rand_bytes(24))/binary>>,lowercase),
    Token = ssr_mac(persistent_term:get(aiv_login_key), Host, Path, Ticket),
    ssr_page(ssr_cookie(?SSR_LOGIN, Ticket, 300), [
        <<"<header>Aiv <span>Private workspace</span></header>">>,
        <<"<form class=\"login\" method=\"post\" action=\"">>, Path, <<"/login\">">>,
        ssr_hidden(<<"csrf">>, Token),
        <<"<h1>Sign in</h1><p>Use your access token to open this page.</p>"
          "<label>Access token<input type=\"password\" name=\"token\" required "
          "autocomplete=\"off\" spellcheck=\"false\" minlength=\"64\" maxlength=\"64\" "
          "pattern=\"[0-9a-f]{64}\"></label><button type=\"submit\">Continue</button></form>">>
    ]).

ssr_post({login, Key}, Owner, Host, Headers, Socket, Deadline) ->
    Path = ssr_path(Key),
    missing = ssr_session(Headers),
    Ticket = ssr_get_cookie(?SSR_LOGIN, Headers),
    <<Start:64/signed, _:24/binary>> = binary:decode_hex(Ticket),
    Age = erlang:monotonic_time(second) - Start,
    true = Age >= 0 andalso Age =< 300,
    Form = ssr_form(Headers, Socket, Deadline, [<<"token">>]),
    ssr_verify(Form, persistent_term:get(aiv_login_key), Host, Path, Ticket),
    Token = maps:get(<<"token">>, Form),
    match = hex(Token),
    Digest = binary:encode_hex(crypto:hash(sha256, Token), lowercase),
    _ = ssr_read(Owner, Digest, Key),
    case ssr_sessions_new(Digest) of
        {ok, Id, _} ->
            ssr_redirect(Path, [ssr_cookie(?SSR_SESSION, Id, 900), ssr_cookie(?SSR_LOGIN, <<>>, 0)]);
        full -> ssr_error(503)
    end;
ssr_post({logout, Key}, _, Host, Headers, Socket, Deadline) ->
    Path = ssr_path(Key),
    {Id, _, Secret} = ssr_require(Headers),
    Form = ssr_form(Headers, Socket, Deadline, []),
    ssr_verify(Form, Secret, Host, Path, <<"logout">>),
    ok = ssr_sessions_drop(Id),
    ssr_redirect(Path, ssr_cookie(?SSR_SESSION, <<>>, 0));
ssr_post({page, Key}, Owner, Host, Headers, Socket, Deadline) ->
    Path = ssr_path(Key),
    {Id, Digest, Secret} = ssr_require(Headers),
    Form = ssr_form(Headers, Socket, Deadline, [<<"version">>|ssr_inputs()]),
    Version = maps:get(<<"version">>, Form),
    true = byte_size(Version) =< 19,
    ssr_verify(Form, Secret, Host, Path, Version),
    {Current, Stored} = ssr_read(Owner, Digest, Key),
    case integer_to_binary(Current) of
        Version -> ok;
        _ -> throw({ui, 409})
    end,
    Projection = maps:with(ssr_fields(), Stored),
    Fields = maps:with(ssr_inputs(), Form),
    Edit = ssr_worker(fun() ->
        Updated = ssr_update(Projection, Fields),
        true = iolist_size(json:encode(Updated)) =< ?MAX_FRAME,
        Updated
    end),
    %% Neither hidden fields nor the application can supply a replacement
    %% for unselected data. The normal guarded transaction owns the vote.
    Value = maps:merge(Stored, maps:with(ssr_fields(), Edit)),
    Request = binary:encode_hex(crypto:strong_rand_bytes(32), lowercase),
    Write = #{<<"key">> => Key, <<"id">> => Request,
              <<"version">> => Current, <<"value">> => Value},
    {ok, Digest, Secret} = ssr_sessions_get(Id),
    case ssr_call(Owner, Digest, Write) of
        #{<<"commit">> := true, <<"id">> := Request, <<"key">> := Key,
          <<"version">> := Next} when Next =:= Current + 1 -> ssr_redirect(Path, []);
        _ -> ssr_error(403)
    end;
ssr_post(_, _, _, _, _, _) -> ssr_error(405).

ssr_read(Owner, Digest, Key) ->
    case ssr_call(Owner, Digest, #{<<"key">> => Key}) of
        #{<<"value">> := Value, <<"version">> := V} when V > 0 -> {V, Value};
        _ -> throw({ui, 403})
    end.

ssr_call(Owner, Digest, Command) ->
    Bytes = iolist_to_binary(json:encode(Command)),
    true = byte_size(Bytes) =< ?MAX_FRAME,
    Start = erlang:monotonic_time(microsecond),
    {Code, Result, _, Outcome} = gate_attempt(fun() -> {Digest, gate_action(Bytes)} end, Owner),
    request_trace(transaction, outcome, Outcome, Code, Start),
    case Code of
        200 -> Result;
        _ -> throw({ui, 403})
    end.

ssr_worker(Fun) ->
    %% No socket, credential, session or transaction is passed into Aiv.
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        Result = try {ok, Fun()} catch _:_ -> failed end,
        exit({ui, Result})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {ui, {ok, Value}}} -> Value;
        {'DOWN', Ref, process, Pid, _} -> throw({ui, 503})
    after 1000 ->
        exit(Pid, kill),
        demonitor(Ref, [flush]),
        throw({ui, 503})
    end.

ssr_form(Headers, Socket, Deadline, Names) ->
    #{<<"content-length">> := Size, <<"content-type">> := Type} = Headers,
    <<"application/x-www-form-urlencoded">> = string:lowercase(Type),
    true = byte_size(Size) =< 5,
    N = binary_to_integer(Size),
    Size = integer_to_binary(N),
    true = N > 0 andalso N =< 16384,
    ok = raw_body(Socket),
    ssr_decode(recv(Socket, N, Deadline), [<<"csrf">>|Names]).

ssr_path(Key) ->
    match = web_key(Key),
    <<(web_base())/binary,"/",Key/binary,"/ui">>.

ssr_mac(Secret, Host, Path, Purpose) ->
    binary:encode_hex(crypto:mac(hmac, sha256, Secret,
        [<<"aiv/ui/v1">>, 0, Host, 0, Path, 0, Purpose]), lowercase).

ssr_verify(#{<<"csrf">> := Token}, Secret, Host, Path, Purpose) ->
    case byte_size(Token) =:= 64 andalso
         crypto:hash_equals(Token, ssr_mac(Secret, Host, Path, Purpose)) of
        true -> ok;
        false -> throw({ui, 403})
    end.

ssr_session(Headers) ->
    Id = ssr_get_cookie(?SSR_SESSION, Headers),
    case ssr_sessions_get(Id) of
        missing -> missing;
        {ok, Digest, Secret} -> {Id, Digest, Secret}
    end.

ssr_require(Headers) ->
    case ssr_session(Headers) of
        missing -> throw({ui, 403});
        Session -> Session
    end.

ssr_get_cookie(Name, Headers) ->
    Raw = maps:get(<<"cookie">>, Headers, <<>>),
    Parts = [binary:split(string:trim(Pair), <<"=">>) ||
             Pair <- binary:split(Raw, <<";">>, [global])],
    case [Part || [K|_] = Part <- Parts, string:trim(K) =:= Name] of
        [] -> missing;
        [[Name, Value]] -> match = hex(Value), Value
    end.

ssr_cookie(Name, Value, Age) ->
    [<<"Set-Cookie: ">>, Name, <<"=">>, Value, <<"; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=">>,
     integer_to_binary(Age), <<"\r\n">>].

ssr_redirect(Path, Cookies) ->
    {303, {ui, html, [<<"Location: ">>, Path, <<"\r\n">>, Cookies], <<>>}}.

ssr_hidden(Name, Value) ->
    [<<"<input type=\"hidden\" name=\"">>, Name, <<"\" value=\"">>, ssr_escape(Value), <<"\">">>].

ssr_page(Cookies, Content) ->
    {200, {ui, html, Cookies, ssr_document(Content)}}.

ssr_document(Content) ->
    [<<"<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">"
       "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
       "<title>Aiv editor</title><link rel=\"stylesheet\" href=\"">>,
     web_base(), <<"/ui/style.css\"></head><body><main>">>, Content, <<"</main></body></html>">>].

ssr_error(Code) ->
    Message = case Code of
        400 -> <<"Check the form and try again.">>;
        403 -> <<"Unable to confirm this request. Check the latest revision before trying again.">>;
        405 -> <<"This page does not accept that method.">>;
        409 -> <<"This page has changed. Your edit was not saved. Go back to copy it before reloading.">>;
        503 -> <<"This page is temporarily unavailable.">>
    end,
    {Code, {ui, html, [], ssr_document([<<"<h1>">>, Message, <<"</h1>">>])}}.

ssr_send({ssl, Socket}, Code, {ui, Type, Extra, Content}, Head) ->
    Status = case Code of
        200 -> <<"200 OK">>;
        303 -> <<"303 See Other">>;
        400 -> <<"400 Bad Request">>;
        403 -> <<"403 Forbidden">>;
        405 -> <<"405 Method Not Allowed">>;
        409 -> <<"409 Conflict">>;
        503 -> <<"503 Service Unavailable">>
    end,
    Mime = case Type of html -> <<"text/html">>; css -> <<"text/css">> end,
    N = iolist_size(Content),
    true = N =< ?MAX_FRAME,
    Body = case Head of true -> <<>>; false -> Content end,
    ssl:send(Socket, [
        <<"HTTP/1.1 ">>, Status, <<"\r\nContent-Type: ">>, Mime, <<"; charset=utf-8\r\nContent-Length: ">>,
        integer_to_binary(N), <<"\r\nCache-Control: no-store\r\n"
        "Content-Security-Policy: default-src 'none'; script-src 'none'; style-src 'self'; "
        "base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'\r\n"
        "X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n"
        "Referrer-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\n"
        "Cross-Origin-Opener-Policy: same-origin\r\n">>,
        Extra, <<"Connection: close\r\n\r\n">>, Body
    ]).
