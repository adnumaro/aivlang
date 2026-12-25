%% Linked only for a checked service with a page. A single listener owns
%% its sessions. All form destinations and media types are host constants.
-define(SSR_LOGIN, <<"__Host-aiv-login">>).
-define(SSR_SESSION, <<"__Host-aiv-session">>).

ssr_start() ->
    persistent_term:put(aiv_login_key, crypto:strong_rand_bytes(32)),
    ok = ssr_sessions_start(),
    case ssr_shared() of
        true -> ssr_sync_start();
        false -> ok
    end.

ssr_route(Path) ->
    Base = web_base(),
    N = byte_size(Base),
    Rows = ssr_rows(),
    case Path of
        Base when Rows -> {list, <<>>};
        <<Base:N/binary, "?after=", Key/binary>> when Rows, Key =/= <<>> -> {list, Key};
        <<Base:N/binary, "/ui/login">> when Rows -> {login, {list, <<>>}};
        <<Base:N/binary, "/ui/login?after=", Key/binary>> when Rows, Key =/= <<>> ->
            {login, {list, Key}};
        <<Base:N/binary, "/ui/logout">> when Rows -> {logout, {list, <<>>}};
        <<Base:N/binary, "/ui/style.css">> -> css;
        <<Base:N/binary, "/ui/live.mjs">> -> browser;
        <<Base:N/binary, "/", Tail/binary>> ->
            case binary:split(Tail, <<"/">>) of
                [Key, <<"ui">>] -> {page, Key};
                [Key, <<"ui/login">>] -> {login, Key};
                [Key, <<"ui/logout">>] -> {logout, Key};
                [Key, <<"ui/live">>] -> {live, Key};
                [Key, <<"ui/cursor">>] -> {cursor, Key};
                _ -> api
            end;
        _ -> api
    end.

ssr_request(Route, {ssl, _}, Owner, Host, Method, Headers, Body) ->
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
                ssr_post(Route, Owner, Host, Headers, Body);
            _ -> ssr_error(405)
        end
    catch
        throw:{ui, Code} -> ssr_error(Code);
        _:_ -> ssr_error(400)
    end,
    {ui, Status, Reply, Method =:= 'HEAD'};
ssr_request(_, _, _, _, Method, _, _) ->
    {ui, 404, #{<<"error">> => <<"missing">>}, Method =:= 'HEAD'}.

ssr_get(browser, _, _, _) ->
    case ssr_shared() of
        true -> {200, {ui, script, [], persistent_term:get(aiv_browser)}};
        false -> ssr_error(404)
    end;
ssr_get(css, _, _, _) -> {200, {ui, css, [], ssr_css()}};
ssr_get({page, Key}, Owner, Host, Headers) ->
    Path = ssr_path(Key),
    case ssr_session(Headers) of
        missing -> ssr_login(Host, Key);
        {_, Digest, Secret} ->
            SignOut = ssr_logout_form(Host, Path, Secret),
            try ssr_read(Owner, Digest, Key) of
                {Version, Stored, Writable} ->
                    ssr_editor(Host, Path, Secret, Version, Stored, SignOut, Writable, [])
            catch throw:{ui, 403} -> ssr_closed([ssr_back(), SignOut])
            end
    end;
ssr_get({list, After} = List, Owner, Host, Headers) ->
    Path = ssr_path(List),
    case ssr_session(Headers) of
        missing -> ssr_login(Host, List);
        {_, Digest, Secret} ->
            SignOut = ssr_logout_form(Host, Path, Secret),
            try ssr_list(Owner, Digest, After) of
                {Rows, Next} -> {200, {ui, html, [], ssr_list_page(After, Rows, Next, SignOut)}}
            catch throw:{ui, 403} -> ssr_closed(SignOut)
            end
    end;
ssr_get(_, _, _, _) -> ssr_error(405).

%% A revoked user still needs to end the local session.
ssr_closed(Links) ->
    {403, {ui, html, [], ssr_document([<<"<h1>Page unavailable</h1>">>, Links])}}.

%% Select the page and read its rows under one directory and transaction.
%% The directory is filtered before any query, so a hidden record cannot
%% move a boundary. Only the checked member projection leaves the action.
ssr_list(Owner, Digest, After) ->
    Action = fun(Directory, _, Subject, Live) ->
        {#{<<"items">> := Items, <<"next">> := Next}, read} =
            web_page(Directory, Subject, After, web_collection_default(), Live),
        %% shortcut: one indexed read per row, return values from web_fetch if pages grow
        Rows = [begin
            {V, Value} = row(Key, Live),
            true = V > 0,
            {Key, maps:with(ssr_row_fields(), Value)}
        end || #{<<"key">> := Key} <- Items],
        {{Rows, Next}, read}
    end,
    case ssr_attempt(Owner, Digest, Action, read) of
        {200, Page} -> Page;
        _ -> throw({ui, 403})
    end.

%% The next link repeats the last key this reader has already received.
ssr_list_page(After, Rows, Next, SignOut) ->
    Base = web_base(),
    List = case Rows of
        [] -> <<"<p class=\"hint\">No records.</p>">>;
        _ ->
            Items = ssr_list_items(Rows, erlang:monotonic_time(millisecond) + 1000),
            [<<"<ul class=\"rows\" role=\"list\">">>, Items, <<"</ul>">>]
    end,
    First = case After of
        <<>> -> [];
        _ -> [<<"<a rel=\"first\" href=\"">>, Base, <<"\">First page</a>">>]
    end,
    More = case Next of
        null -> [];
        _ -> [<<"<a rel=\"next\" href=\"">>, Base, <<"?after=">>, Next, <<"\">Next page</a>">>]
    end,
    Nav = case {First, More} of
        {[], []} -> [];
        _ -> [<<"<nav aria-label=\"Pages\">">>, First, More, <<"</nav>">>]
    end,
    ssr_document(<<"Records">>, [<<"<header><h1>Records</h1></header>">>, List, Nav, SignOut],
                 [], false).

%% One row that cannot be rendered must not hide the rest of the page. Fall
%% back to its key, which the link already discloses. A worker per row also
%% contains the time and heap limits. Each row may use an equal part of the
%% time left, so slow rows cannot spend the share of the rows after them.
ssr_list_items([], _) -> [];
ssr_list_items([{Key, Value} | Rest] = Rows, Until) ->
    Left = max(0, Until - erlang:monotonic_time(millisecond)),
    Body = try ssr_worker(fun() -> iolist_to_binary(ssr_item(ssr_row(Value))) end, Left div length(Rows))
        catch throw:{ui, 503} -> [<<"<p class=\"hint\">">>, Key, <<"</p>">>] end,
    [[<<"<li><a class=\"panel\" href=\"">>, ssr_path(Key), <<"\">">>, Body, <<"</a></li>">>]
     | ssr_list_items(Rest, Until)].

ssr_back() ->
    case ssr_rows() of
        true -> [<<"<nav><a href=\"">>, web_base(), <<"\">All records</a></nav>">>];
        false -> []
    end.

ssr_logout_form(Host, Path, Secret) ->
    [<<"<footer><form method=\"post\" action=\"">>, Path, <<"/logout\">">>,
     ssr_hidden(<<"csrf">>, ssr_mac(Secret, Host, Path, <<"logout">>)),
     <<"<button type=\"submit\">Sign out</button></form></footer>">>].

ssr_editor(Host, Path, Secret, Version, Stored, SignOut, Writable, Notice) ->
    Form = ssr_controls(Host, Path, Secret, Version, Stored, Writable),
    Header = [<<"<header>Aiv <span>Revision ">>, integer_to_binary(Version), <<"</span></header>">>],
    {Type, Bar, Script} = case ssr_shared() of
        false -> {html, [], []};
        true ->
            {live_html, ssr_live_bar(Host, Path, Secret, Writable), ssr_browser_tag()}
    end,
    Page = ssr_document([Header, ssr_back(), Bar, Notice, Form, SignOut], Script, ssr_wide()),
    {200, {ui, Type, [], Page}}.

ssr_controls(Host, Path, Secret, Version, Stored, Writable) ->
    V = integer_to_binary(Version),
    Projection = maps:with(ssr_fields(), Stored),
    Editor = ssr_worker(fun() ->
        Values = case ssr_shared() of true -> Projection; false -> #{} end,
        iolist_to_binary(ssr_html(ssr_view(Projection), ssr_inputs(), ssr_multiline(),
                                  Values, Writable))
    end),
    Controls = case Writable of
        true -> Editor;
        false -> [<<"<p class=\"notice\">Read only</p><fieldset disabled>">>, Editor, <<"</fieldset>">>]
    end,
    [<<"<form class=\"editor\" method=\"post\" action=\"">>, Path, <<"\">">>,
     ssr_hidden(<<"csrf">>, ssr_mac(Secret, Host, Path, V)),
     ssr_hidden(<<"version">>, V), Controls, <<"</form>">>].

ssr_login(Host, Key) ->
    Path = ssr_path(Key),
    Query = case Key of
        {list, After} when After =/= <<>> -> [<<"?after=">>, After];
        _ -> []
    end,
    %% Pre-login POSTs must also come from a page issued by this listener.
    %% No server-side session slot is allocated to an anonymous request.
    Stamp = erlang:monotonic_time(second),
    Ticket = binary:encode_hex(<<Stamp:64/signed,(crypto:strong_rand_bytes(24))/binary>>,lowercase),
    Token = ssr_mac(persistent_term:get(aiv_login_key), Host, Path, Ticket),
    ssr_page(ssr_cookie(?SSR_LOGIN, Ticket, 300), [
        <<"<header>Aiv <span>Private workspace</span></header>">>,
        <<"<form class=\"login\" method=\"post\" action=\"">>, Path, <<"/login">>, Query, <<"\">">>,
        ssr_hidden(<<"csrf">>, Token),
        <<"<h1>Sign in</h1><p>Use your access token to open this page.</p>"
          "<label>Access token<input type=\"password\" name=\"token\" required "
          "autocomplete=\"off\" spellcheck=\"false\" minlength=\"64\" maxlength=\"64\" "
          "pattern=\"[0-9a-f]{64}\"></label><button type=\"submit\">Continue</button></form>">>
    ]).

ssr_post({login, Key}, Owner, Host, Headers, Body) ->
    Path = ssr_path(Key),
    missing = ssr_session(Headers),
    Ticket = ssr_get_cookie(?SSR_LOGIN, Headers),
    <<Start:64/signed, _:24/binary>> = binary:decode_hex(Ticket),
    Age = erlang:monotonic_time(second) - Start,
    true = Age >= 0 andalso Age =< 300,
    Form = ssr_form(Headers, Body, [<<"token">>]),
    ssr_verify(Form, persistent_term:get(aiv_login_key), Host, Path, Ticket),
    Token = maps:get(<<"token">>, Form),
    match = hex(Token),
    Digest = binary:encode_hex(crypto:hash(sha256, Token), lowercase),
    _ = case Key of
        {list, _} -> ssr_list(Owner, Digest, <<>>);
        _ -> ssr_read(Owner, Digest, Key)
    end,
    case ssr_sessions_new(Digest) of
        {ok, Id, _} ->
            ssr_redirect(ssr_home(Key), [ssr_cookie(?SSR_SESSION, Id, 900), ssr_cookie(?SSR_LOGIN, <<>>, 0)]);
        full -> ssr_error(503)
    end;
ssr_post({logout, Key}, _, Host, Headers, Body) ->
    Path = ssr_path(Key),
    {Id, _, Secret} = ssr_require(Headers),
    Form = ssr_form(Headers, Body, []),
    ssr_verify(Form, Secret, Host, Path, <<"logout">>),
    ok = ssr_sessions_drop(Id),
    case ssr_shared() of true -> ssr_presence_drop(Id); false -> ok end,
    ssr_redirect(ssr_home(Key), ssr_cookie(?SSR_SESSION, <<>>, 0));
ssr_post({Kind, Key}, Owner, Host, Headers, Body)
        when Kind =:= live orelse Kind =:= cursor ->
    true = ssr_shared(),
    ssr_sync(Kind, Key, Owner, Host, Headers, Body);
ssr_post({page, Key}, Owner, Host, Headers, Body) ->
    Path = ssr_path(Key),
    {Id, Digest, Secret} = ssr_require(Headers),
    Form = ssr_form(Headers, Body, [<<"version">>|ssr_inputs()], ssr_multiline(), ssr_inputs()),
    Version = maps:get(<<"version">>, Form),
    true = byte_size(Version) =< 19,
    ssr_verify(Form, Secret, Host, Path, Version),
    Base = binary_to_integer(Version),
    true = Base > 0,
    Version = integer_to_binary(Base),
    Request = binary:encode_hex(crypto:strong_rand_bytes(32), lowercase),
    Fields = maps:with(ssr_inputs(), Form),
    %% This action is internal to the checked form handler. There is no
    %% equivalent JSON command for elevating an editor to a record owner.
    Action = fun(Directory, Ns, Subject, Live) ->
        {Actor, Role, _} = gate_actor(Directory, Ns, Subject, Key),
        gate_require(ssr_writable(Role)),
        %% Lock the request and record before inspecting the current value.
        none = prior(Request, Key, Live),
        {Current, Stored} = row(Key, Live),
        gate_require(Current >= Base),
        gate_require(ssr_sessions_get(Id) =:= {ok, Subject, Secret}),
        ssr_change(Key, Request, Actor, Base, Current, Stored, Fields, Live)
    end,
    case ssr_attempt(Owner, Digest, Action) of
        {200, #{<<"commit">> := true, <<"id">> := Request, <<"key">> := Key}} ->
            ssr_redirect(Path, []);
        {409, {review, Latest, Original, Local, Saved, Proposal}} ->
            {ok, Digest, Secret} = ssr_sessions_get(Id),
            Notice = ssr_review(Path, Base, Latest, Original, Local, Saved),
            SignOut = ssr_logout_form(Host, Path, Secret),
            {200, Reply} = ssr_editor(Host, Path, Secret, Latest, Proposal, SignOut, true, Notice),
            {409, Reply};
        {409, _} -> ssr_error(409);
        _ -> ssr_error(403)
    end;
ssr_post(_, _, _, _, _) -> ssr_error(405).

ssr_writable(Role) -> Role =:= owner orelse (ssr_shared() andalso Role =:= editor).

%% A form has no control for a value that it cannot hold. Render the view of the
%% revision that the person saw, take those values from there and refuse a form
%% that lacks anything else.
ssr_complete(Original, Fields) ->
    case ssr_inputs() -- maps:keys(Fields) of
        [] -> {Fields, #{}};
        Missing ->
            Kept = ssr_worker(fun() -> maps:from_list(ssr_kept(ssr_view(Original))) end),
            gate_require(Missing -- maps:keys(Kept) =:= []),
            Left = maps:with(Missing, Kept),
            {maps:merge(Fields, Left), Left}
    end.

%% The update may trim or change its input. A field that nobody could edit stays.
%% An input can have another name than the field whose value it shows.
ssr_apply(Original, Fields, Kept) ->
    ssr_worker(fun() ->
        Updated = maps:with(ssr_fields(), ssr_update(Original, Fields)),
        Inputs = ssr_inputs(),
        Result = maps:map(fun(Name, Value) ->
            Stored = maps:get(Name, Original),
            Same = case Kept of
                #{Name := Stored} -> true;
                _ -> not lists:member(Name, Inputs) andalso lists:member(Stored, maps:values(Kept))
            end,
            case Same of true -> Stored; false -> Value end
        end, Updated),
        true = iolist_size(json:encode(Result)) =< ?MAX_FRAME,
        Result
    end).

ssr_changed(Original, Fields) ->
    maps:filter(fun(K,V) -> maps:get(K, Original) =/= V end, Fields).

ssr_change(Key, Request, Actor, Base, Current, Stored, Fields, Live) ->
    Shared = ssr_shared(),
    case Current =/= Base andalso not Shared of
        true -> {stale, conflict};
        false ->
            Names = ssr_fields(),
            Saved = maps:with(Names, Stored),
            Original = case Base =:= Current of
                true -> Saved;
                false -> maps:with(Names, pg_revision(Key, Base, Live))
            end,
            {Given, Kept} = ssr_complete(Original, Fields),
            Local = ssr_apply(Original, Given, Kept),
            Changed = ssr_changed(Original, Local),
            Proposal = maps:merge(Saved, Changed),
            %% Check intervening versions too. Changing a field and then
            %% undoing that edit must still trigger a review.
            Touched = maps:with(maps:keys(Changed), Original),
            Safe = Current =:= Base orelse
                (map_size(Changed) > 0 andalso Current - Base =< web_edit_window()
                 andalso Local =:= Given
                 andalso ssr_unchanged(Key, Base, Current, Touched, Saved, Live)
                 andalso ssr_apply(Saved, Proposal, Kept) =:= Proposal),
            case Safe of
                false ->
                    %% The next POST runs the application update. Preserve
                    %% raw input here so transformations never run twice.
                    Draft = maps:merge(Saved, ssr_changed(Original, Given)),
                    {{review, Current, Original, Given, Saved, Draft}, conflict};
                true ->
                    %% The latest full record stays inside the transaction.
                    %% Neither the submitted form nor the projection can
                    %% replace fields outside the member-visible selection.
                    Value = maps:merge(Stored, Proposal),
                    Command = #{<<"key">> => Key, <<"id">> => Request,
                                <<"version">> => Current, <<"value">> => Value},
                    {write, Command} = validate_write(Command),
                    gate_commit(Command, Command#{<<"actor">> => Actor}, Stored, Live)
            end
    end.

ssr_unchanged(Key, Base, V, Touched, Value, Live) ->
    Touched =:= maps:with(maps:keys(Touched), Value) andalso
        (V =:= Base + 1 orelse
         ssr_unchanged(Key, Base, V - 1, Touched, pg_revision(Key, V - 1, Live), Live)).

ssr_review(Path, Base, Latest, Original, Local, Saved) ->
    Tables = [[<<"<section><h3>">>, ssr_escape(Name), <<"</h3><div class=\"comparison\">">>,
               ssr_cell(<<"Original">>, maps:get(Name, Original)),
               ssr_cell(<<"Your edit">>, maps:get(Name, Local)),
               ssr_cell(<<"Saved">>, maps:get(Name, Saved)), <<"</div></section>">>]
              || Name <- ssr_fields(), maps:get(Name, Local) =/= maps:get(Name, Original)
                                      orelse maps:get(Name, Saved) =/= maps:get(Name, Original)],
    [<<"<aside class=\"conflict\" role=\"alert\"><h2>Review changes</h2>"
       "<p>Your edit started at revision ">>, integer_to_binary(Base),
     <<". Revision ">>, integer_to_binary(Latest),
     <<" is now saved. Nothing from this form has been written.</p>">>, Tables,
     <<"<p>Review the combined draft below before saving, or <a href=\"">>, Path,
     <<"\">discard your edits and reload</a>.</p></aside>">>].

ssr_cell(Label, Value) ->
    [<<"<div><strong>">>, Label, <<"</strong><pre dir=\"auto\">\n">>,
     ssr_escape(ssr_excerpt(Value, 4096, 4096)), <<"</pre></div>">>].

ssr_read(Owner, Digest, Key) ->
    Read = gate_action(iolist_to_binary(json:encode(#{<<"key">> => Key}))),
    Action = fun(Directory, Ns, Subject, Live) ->
        {Result, read} = Read(Directory, Ns, Subject, Live),
        {_, Role, _} = gate_actor(Directory, Ns, Subject, Key),
        {{Result, ssr_writable(Role)}, read}
    end,
    case ssr_attempt(Owner, Digest, Action, read) of
        {200, {#{<<"value">> := Value, <<"version">> := V}, Writable}} when V > 0 ->
            {V, Value, Writable};
        _ -> throw({ui, 403})
    end.

ssr_attempt(Owner, Digest, Action) -> ssr_attempt(Owner, Digest, Action, write).
ssr_attempt(Owner, Digest, Action, Mode) ->
    Start = erlang:monotonic_time(microsecond),
    {Code, Result, _, Outcome} = gate_attempt(fun() -> {Digest, Action} end, Owner),
    %% A temporary read failure cannot confirm that an existing writer
    %% lost access. Keep the form closed until a fresh read succeeds.
    case Mode =:= read andalso (Outcome =:= stale_directory orelse Outcome =:= unavailable) of
        true ->
            request_trace(transaction, outcome, Outcome, 503, Start),
            throw({ui, 503});
        false ->
            request_trace(transaction, outcome, Outcome, Code, Start),
            {Code, Result}
    end.

ssr_worker(Fun) -> ssr_worker(Fun, 1000).

ssr_worker(Fun, Limit) ->
    %% No socket, credential, session or transaction is passed into Aiv.
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        Result = try {ok, Fun()} catch _:_ -> failed end,
        exit({ui, Result})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {ui, {ok, Value}}} -> Value;
        {'DOWN', Ref, process, Pid, _} -> throw({ui, 503})
    after Limit ->
        exit(Pid, kill),
        demonitor(Ref, [flush]),
        throw({ui, 503})
    end.

ssr_form(Headers, Bytes, Names) -> ssr_form(Headers, Bytes, Names, [], []).

ssr_form(#{<<"content-type">> := Type}, Bytes, Names, Areas, Optional) ->
    <<"application/x-www-form-urlencoded">> = string:lowercase(Type),
    ssr_decode(Bytes, [<<"csrf">>|Names], Areas, Optional).

%% Forms on the list post below the ui segment. The page itself is the base.
ssr_home({list, <<>>}) -> web_base();
ssr_home({list, After}) -> <<(web_base())/binary, "?after=", After/binary>>;
ssr_home(Key) -> ssr_path(Key).

ssr_path({list, After}) ->
    true = After =:= <<>> orelse web_key(After) =:= match,
    <<(web_base())/binary, "/ui">>;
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

ssr_document(Content) -> ssr_document(Content, [], false).

ssr_document(Content, Script, Wide) -> ssr_document(<<"Aiv editor">>, Content, Script, Wide).

ssr_document(Title, Content, Script, Wide) ->
    Main = case Wide of true -> <<"<main class=\"workspace\">">>; false -> <<"<main>">> end,
    [<<"<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">"
       "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
       "<title>">>, Title, <<"</title><link rel=\"stylesheet\" href=\"">>,
     web_base(), <<"/ui/style.css\">">>, Script, <<"</head><body>">>, Main,
     Content, <<"</main></body></html>">>].

ssr_error(Code) ->
    Message = case Code of
        400 -> <<"Check the form and try again.">>;
        403 -> <<"Unable to confirm this request. Check the latest revision before trying again.">>;
        404 -> <<"Page unavailable.">>;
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
        404 -> <<"404 Not Found">>;
        405 -> <<"405 Method Not Allowed">>;
        409 -> <<"409 Conflict">>;
        503 -> <<"503 Service Unavailable">>
    end,
    Mime = case Type of
        html -> <<"text/html">>;
        live_html -> <<"text/html">>;
        css -> <<"text/css">>;
        script -> <<"text/javascript">>;
        json -> <<"application/json">>
    end,
    Scripts = case Type of
        live_html -> [<<"'sha256-">>, persistent_term:get(aiv_browser_hash), <<"'; connect-src 'self'">>];
        _ -> <<"'none'">>
    end,
    N = iolist_size(Content),
    true = N =< ?MAX_FRAME,
    Body = case Head of true -> <<>>; false -> Content end,
    ssl:send(Socket, [
        <<"HTTP/1.1 ">>, Status, <<"\r\nContent-Type: ">>, Mime, <<"; charset=utf-8\r\nContent-Length: ">>,
        integer_to_binary(N), <<"\r\nCache-Control: no-store\r\n"
        "Content-Security-Policy: default-src 'none'; script-src ">>, Scripts, <<"; style-src 'self'; "
        "base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'\r\n"
        "X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n"
        "Referrer-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\n"
        "Cross-Origin-Opener-Policy: same-origin\r\n">>,
        Extra, <<"Connection: close\r\n\r\n">>, Body
    ]).
