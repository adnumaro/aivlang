%% The browser adapter is immutable compiler output. Only a shared, authenticated
%% editor document admits its exact hash. Assets carry no session material.
ssr_sync_start() ->
    Browser = ssr_browser(),
    true = byte_size(Browser) > 0 andalso byte_size(Browser) < 262144,
    persistent_term:put(aiv_browser, Browser),
    persistent_term:put(aiv_browser_hash, base64:encode(crypto:hash(sha256, Browser))),
    ok = ssr_presence_start(),
    ok = ssr_stream_start().

ssr_browser_tag() ->
    [<<"<script type=\"module\" src=\"">>, web_base(),
     <<"/ui/live.mjs\" integrity=\"sha256-">>, persistent_term:get(aiv_browser_hash),
     <<"\"></script>">>].

ssr_live_bar(Host, Path, Secret, Writable) ->
    Writes = case Writable of
        true -> [<<" data-cursor=\"">>, ssr_mac(Secret, Host, Path, <<"cursor">>),
                 <<"\" data-draft=\"">>, ssr_mac(Secret, Host, Path, <<"draft-key">>), <<"\"">>];
        false -> []
    end,
    [<<"<div class=\"aiv-live\" hidden data-live=\"">>, ssr_mac(Secret, Host, Path, <<"live">>),
     <<"\"">>, Writes, <<"><span id=\"aiv-status\" role=\"status\" aria-live=\"polite\"></span>"
       "<button type=\"button\" id=\"aiv-autosave\" aria-pressed=\"false\" hidden>Autosave off</button>"
       "<button type=\"button\" id=\"aiv-discard\" hidden>Discard draft</button></div>">>].

%% Stream and cursor commands are separate POSTs. No bearer credential,
%% grant identifier, session token or CSRF token is accepted in a URL.
ssr_sync(Kind, Key, Owner, Host, Headers, Socket, Deadline) ->
    Path = ssr_path(Key),
    {Id, Digest, Secret} = Session = ssr_require(Headers),
    Names = case Kind of
        live -> [];
        cursor -> [<<"version">>, <<"field">>, <<"start">>, <<"end">>]
    end,
    Form = ssr_form(Headers, Socket, Deadline, Names),
    ssr_verify(Form, Secret, Host, Path, atom_to_binary(Kind)),
    Read = ssr_live_reader(Owner, Id, Digest, Secret, Key),
    case {Kind, Read()} of
        {_, unavailable} -> ssr_error(503);
        {_, denied} -> ssr_error(403);
        {live, {ok, _, _, _, _}} ->
            %% Never retain the socket, headers, form or the first database
            %% result in the polling closure. Each poll rechecks authority.
            Poll = fun(Last) -> ssr_poll(Read, Session, Host, Path, Key, Last) end,
            {200, {ssr_stream, Poll}};
        {cursor, {ok, Version, Projection, true, Epoch}} ->
            ssr_cursor(Form, Id, Key, Epoch, Version, Projection);
        {cursor, _} -> ssr_error(403)
    end.

ssr_live_reader(Owner, Id, Digest, Secret, Key) ->
    Read = gate_action(iolist_to_binary(json:encode(#{<<"key">> => Key}))),
    Action = fun(Directory, Ns, Subject, {postgres, _, {_, Seal}} = Live) ->
        {#{<<"value">> := Value, <<"version">> := V}, read} = Read(Directory, Ns, Subject, Live),
        gate_require(V > 0),
        {_, Role, _} = gate_actor(Directory, Ns, Subject, Key),
        {{ok, V, maps:with(ssr_fields(), Value), ssr_writable(Role), maps:get(grant_epoch, Seal)}, read}
    end,
    fun() ->
        case ssr_sessions_get(Id) of
            {ok, Digest, Secret} ->
                case gate_attempt(fun() -> {Digest, Action} end, Owner) of
                    {200, Result, _, read} ->
                        case ssr_sessions_get(Id) of
                            {ok, Digest, Secret} -> Result;
                            _ -> denied
                        end;
                    %% The directory file and its activation can change in
                    %% separate steps. Withhold data and retry authorization.
                    {_, _, _, stale_directory} -> unavailable;
                    {_, _, _, unavailable} -> unavailable;
                    _ -> denied
                end;
            _ -> denied
        end
    end.

ssr_poll(Read, {Id, Digest, Secret}, Host, Path, Key, Last) ->
    case Read() of
        {ok, V, Projection, Writable, Epoch} ->
            %% A role change can invalidate the controls without a new row.
            Mark = V * 2 + case Writable of true -> 1; false -> 0 end,
            Peers = ssr_presence_list(Id, Key, Epoch, V),
            Snapshot = #{<<"version">> => integer_to_binary(V), <<"writable">> => Writable,
                         <<"peers">> => Peers},
            Reply = case Last =:= Mark of
                true -> Snapshot;
                false ->
                    Html = ssr_controls(Host, Path, Secret, V, Projection, Writable),
                    Snapshot#{<<"html">> => iolist_to_binary(Html)}
            end,
            case ssr_sessions_get(Id) of
                {ok, Digest, Secret} -> {ok, Mark, Reply};
                _ -> denied
            end;
        Failure -> Failure
    end.

ssr_cursor(#{<<"version">> := Raw, <<"field">> := Field,
             <<"start">> := A, <<"end">> := B}, Id, Key, Epoch, Version, Projection) ->
    Start = ssr_offset(A),
    End = ssr_offset(B),
    true = Start =< End,
    case integer_to_binary(Version) of
        Raw ->
            case Field of
                <<>> -> 0 = End;
                _ ->
                    Text = maps:get(Field, Projection),
                    %% Browser selections count UTF-16 code units. Never
                    %% accept offsets inside a surrogate pair.
                    Utf16 = unicode:characters_to_binary(Text, utf8, {utf16, big}),
                    true = ssr_boundary(Utf16, Start) andalso ssr_boundary(Utf16, End)
            end,
            case ssr_presence_put(Id, Key, Epoch, Version, Field, Start, End) of
                ok -> {200, {ui, json, [], <<"{\"ok\":true}">>}};
                full -> ssr_error(503)
            end;
        _ -> ssr_error(409)
    end.

ssr_offset(Raw) when byte_size(Raw) =< 4 ->
    N = binary_to_integer(Raw),
    Raw = integer_to_binary(N),
    true = N >= 0 andalso N =< 4096,
    N.

ssr_boundary(Bytes, N) ->
    case Bytes of
        <<_:N/unit:16>> -> true;
        <<_:N/unit:16, Unit:16, _/binary>> -> Unit < 16#DC00 orelse Unit > 16#DFFF;
        _ -> false
    end.
